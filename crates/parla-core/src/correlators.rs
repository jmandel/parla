//! Correlation functions of single frames, for pitch: part of `Sound_into_PitchFrame` in `Sound_to_Pitch.cpp`,
//! by Paul Boersma.
use crate::correlation::Correlation;
use crate::elementary::{cos, exp};
use crate::pair::Pair;
use crate::track::Accumulator;
use std::ops::Range;

/// In samples. Praat finds the position of a peak to within about 3e-8 of the window, which at shorter lags than this
/// is more than 1e-6 of the lag.
pub(crate) const SHORT_LAG: usize = 10;

/// Correlation of the first `window` samples with those up to `max_lag` later.
pub(crate) struct CrossCorrelator {
    window: usize,
    /// Smaller correlations cannot become candidates.
    threshold: f64,
    for_harmonicity: bool,
    correlation: Correlation,
    /// Sums of squares of the shifted window.
    energies: Vec<f64>,
    /// Lags whose correlation is already an accurate sum.
    accurate: Vec<bool>,
}

impl CrossCorrelator {
    pub fn new(window: usize, max_lag: usize, threshold: f64, for_harmonicity: bool) -> Self {
        CrossCorrelator {
            window,
            threshold,
            for_harmonicity,
            correlation: Correlation::new((window + max_lag).max(8).next_power_of_two()),
            energies: Vec::new(),
            accurate: Vec::new(),
        }
    }

    /// Of all channels together. `r` is centred on lag 0; lags beyond the segments get 0.
    pub fn correlate(&mut self, segments: &[Vec<f64>], r: &mut [f64]) {
        let window = self.window;
        let max_lag = segments[0].len() - window;
        let mut energy = Accumulator::default();
        energy.extend(segments.iter().flat_map(|s| sums_of_squares(&s[..window])));
        self.energies.clear();
        self.energies.push(energy.value());
        for lag in 0..max_lag {
            for s in segments {
                let (leaves, enters) = (s[lag], s[lag + window]);
                energy.add(enters * enters - leaves * leaves);
            }
            self.energies.push(energy.value());
        }
        let energies = &self.energies[..];
        let normalised = |product: Pair, energy: Pair| {
            let squares = energy * energies[0];
            let r = product / squares.sqrt();
            let checked = |r: f64, square: f64| if square > 0.0 { r } else { 0.0 };
            [
                checked(r.first(), squares.first()),
                checked(r.second(), squares.second()),
            ]
        };

        let products = self
            .correlation
            .cross(segments.iter().map(|s| (&s[..window], &s[..])));
        let scale = 1.0 / products.len() as f64;
        let (left, r) = r.split_at_mut(r.len() / 2);
        r.fill(0.0);
        let known = energies.chunks(2).zip(products.chunks(2));
        for (r, (energies, products)) in r.chunks_mut(2).zip(known) {
            let two = |x: &[f64]| Pair::new(x[0], x.get(1).copied().unwrap_or(0.0));
            let both = normalised(two(products) * scale, two(energies));
            r.copy_from_slice(&both[..r.len()]);
        }
        r[0] = 1.0;

        // Some lags need sums as accurate as Praat's 80-bit ones instead of the Fourier transform's.
        // The first and the last window overlap or touch, so this is at least the energy of the whole.
        let total = energies[0] + energies[max_lag];
        let mut largest = None;
        let mut accurate = |lag: usize| {
            let squares = || segments.iter().flatten().map(|x| x * x);
            let largest = *largest.get_or_insert_with(|| squares().fold(0.0, f64::max));
            let product = accurate_product(segments, window, lag, largest);
            normalised(Pair::both(product), Pair::both(energies[lag]))[0]
        };
        self.accurate.clear();
        self.accurate.resize(max_lag + 1, false);
        let done = &mut self.accurate[..];
        let mut improve = |r: &mut [f64], lags: Range<usize>| {
            for lag in lags {
                if !std::mem::replace(&mut done[lag], true) {
                    r[lag] = accurate(lag);
                }
            }
        };
        // Around digital silence the correlation can be exactly level over many lags; rounding errors would add
        // peaks there. So wherever neighbours are too close to tell apart. The noise is less than a tenth of
        // 1e-14 * sqrt(total / smallest).
        let close = |r: [f64; 2], energies: [f64; 2]| {
            let smallest = if energies[0] < energies[1] {
                energies[0]
            } else {
                energies[1]
            };
            let step = r[1] - r[0];
            step * step * smallest <= 1e-28 * total
        };
        // Most frames have none. Without a branch for each lag, that is quick to see.
        let steps = r[1..].array_windows().zip(energies[1..].array_windows());
        if steps.fold(false, |any, (&r, &energies)| any | close(r, energies)) {
            for lag in 1..max_lag {
                let (pair, energies) = ([r[lag], r[lag + 1]], [energies[lag], energies[lag + 1]]);
                let noise = 1e-14 * (total / energies[0].min(energies[1])).sqrt();
                if close(pair, energies) && pair[0].max(pair[1]) + noise > self.threshold {
                    improve(r, lag..lag + 2);
                }
            }
        }
        // The last digits of 1 - r decide the harmonicity of an almost perfectly periodic sound, and at short lags
        // also the position of a flat peak. For the latter, the nearest lags are enough.
        let some_near_one = r[1..].iter().fold(false, |any, &r| any | (r > 1.0 - 1e-5));
        for lag in if some_near_one { 2..max_lag } else { 0..0 } {
            if r[lag] > 1.0 - 1e-5 && r[lag] > r[lag - 1] && r[lag] >= r[lag + 1] {
                if self.for_harmonicity && r[lag] > 1.0 - 1e-8 {
                    improve(r, 1..max_lag + 1);
                } else if lag < SHORT_LAG {
                    improve(r, 1..(lag + 70).min(max_lag + 1));
                }
            }
        }
        for (left, right) in left.iter_mut().rev().zip(&r[1..]) {
            *left = *right;
        }
    }
}

/// Numbers that add up to the sum of the squares, as exactly as `Accumulator` would.
fn sums_of_squares(samples: &[f64]) -> [f64; 16] {
    let mut sums = [Pair::default(); 4];
    let mut lost = [Pair::default(); 4];
    let mut add = |i: usize, x: Pair| {
        let square = x * x;
        let sum = sums[i] + square;
        let added = sum - sums[i];
        lost[i] = lost[i] + ((sums[i] - (sum - added)) + (square - added));
        sums[i] = sum;
    };
    let (eights, rest) = samples.as_chunks::<8>();
    for x in eights {
        for i in 0..4 {
            add(i, Pair::new(x[2 * i], x[2 * i + 1]));
        }
    }
    for &x in rest {
        add(0, Pair::new(x, 0.0));
    }
    std::array::from_fn(|i| {
        let pair = if i < 8 { sums[i / 2] } else { lost[i / 2 - 4] };
        if i % 2 == 0 {
            pair.first()
        } else {
            pair.second()
        }
    })
}

/// Sum of products, none of which exceeds `largest`, as if added with about 40 extra bits.
fn accurate_product(segments: &[Vec<f64>], window: usize, lag: usize, largest: f64) -> f64 {
    // Adding to a large number cuts each product at the same binary place, so those sums are exact.
    let terms = (window * segments.len()).next_power_of_two() as f64;
    let offset = Pair::both(1.5 * 2.0_f64.powi((terms * largest).log2().ceil() as i32 + 1));
    let mut sums = [offset; 4];
    let mut cut_off = [Pair::default(); 4];
    let mut add = |i: usize, product: Pair| {
        let sum = sums[i] + product;
        cut_off[i] = cut_off[i] + (product - (sum - sums[i]));
        sums[i] = sum;
    };
    for s in segments {
        let (a, a_rest) = s[..window].as_chunks::<8>();
        let (b, b_rest) = s[lag..lag + window].as_chunks::<8>();
        for (a, b) in a.iter().zip(b) {
            for i in 0..4 {
                let two = |x: &[f64; 8]| Pair::new(x[2 * i], x[2 * i + 1]);
                add(i, two(a) * two(b));
            }
        }
        for (a, b) in a_rest.iter().zip(b_rest) {
            add(0, Pair::new(a * b, 0.0));
        }
    }
    let total = |pairs: [Pair; 4]| {
        let sum = (pairs[0] + pairs[1]) + (pairs[2] + pairs[3]);
        sum.first() + sum.second()
    };
    total(sums.map(|sum| sum - offset)) + total(cut_off)
}

/// Autocorrelation of a windowed signal, divided by that of the window.
pub(crate) struct Autocorrelator {
    window: Vec<f64>,
    /// 1 / its own autocorrelation, from lag 0 to the last one needed; 1 at lag 0.
    correction: Vec<f64>,
    correlation: Correlation,
}

impl Autocorrelator {
    pub fn new(length: usize, max_lag: usize, gaussian: bool) -> Self {
        let n = length as f64 + 1.0;
        let window: Vec<f64> = (1..=length)
            .map(|i| i as f64)
            .map(|i| {
                if gaussian {
                    let edge = exp(-12.0);
                    let distance = i - 0.5 * n;
                    (exp(-48.0 * distance * distance / n / n) - edge) / (1.0 - edge)
                } else {
                    0.5 - 0.5 * cos(std::f64::consts::TAU * i / n)
                }
            })
            .collect();
        // Zeros after the window keep the correlation from wrapping around.
        let mut auto = Autocorrelator {
            correlation: Correlation::new((length + max_lag).max(8).next_power_of_two()),
            window,
            correction: vec![1.0; max_lag + 1],
        };
        let mut r = vec![0.0; 2 * max_lag + 1];
        auto.correlate(&[auto.window.clone()], &mut r);
        auto.correction = r[max_lag..].iter().map(|r| 1.0 / r).collect();
        auto
    }

    pub fn apply_window(&self, samples: &mut [f64]) {
        for (x, w) in samples.iter_mut().zip(&self.window) {
            *x *= w;
        }
    }

    /// Of windowed channels together. `r` gets the lags from `-max_lag` to `max_lag`.
    pub fn correlate(&mut self, channels: &[Vec<f64>], r: &mut [f64]) {
        let correlation = self.correlation.auto(channels);
        let scale = 1.0 / correlation[0];
        let (left, right) = r.split_at_mut(r.len() / 2);
        for ((r, x), correction) in right.iter_mut().zip(correlation).zip(&self.correction) {
            *r = x * scale * correction;
        }
        right[0] = 1.0;
        for (left, right) in left.iter_mut().rev().zip(&right[1..]) {
            *left = *right;
        }
    }
}
