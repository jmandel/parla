//! Glottal-to-noise excitation ratio: Sound_to_Harmonicity_GNE.cpp, by Paul Boersma.
use crate::{
    elementary::{cos, sin_cos},
    fft::C64,
    fftpack::Fftpack,
    lpc::{self, LpcMethod, LpcSettings},
    pairwise,
    parallel::{map_ranges, JobReader},
    resample::resample,
    spectrum::{self, Spectrum},
    track::Accumulator,
    Error, Result, Sampled, Sound,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// "To Harmonicity (gne)", in Hz.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GneSettings {
    /// Centre of the lowest band.
    pub min_frequency: f64,
    /// Centre of the highest band.
    pub max_frequency: f64,
    pub bandwidth: f64,
    /// Between the centres.
    pub step: f64,
}

impl Default for GneSettings {
    fn default() -> Self {
        GneSettings {
            min_frequency: 500.0,
            max_frequency: 4500.0,
            bandwidth: 1000.0,
            step: 80.0,
        }
    }
}

/// As in Praat, more would not fit; a step of 80 Hz makes 51.
const MOST_BANDS: usize = 100;

/// In units of the sampling period, 0.1 ms.
const LARGEST_LAG: usize = 3;

/// Samples of all bands that are correlated at a time, so that they stay in the cache.
const BLOCK: usize = 1024;

/// The largest correlation between the envelopes of two frequency bands that are at least half a bandwidth apart:
/// "To Harmonicity (gne)", "Get maximum". Pulses excite all bands at the same moments, noise does not. Of the mean of
/// the channels; Praat mixes one flattened channel with one that is not.
pub fn analyse(sound: &Sound, settings: &GneSettings) -> Result<f64> {
    let GneSettings {
        min_frequency,
        max_frequency,
        bandwidth,
        step,
    } = *settings;
    if ![min_frequency, max_frequency, bandwidth, step]
        .iter()
        .all(|x| *x > 0.0 && x.is_finite())
    {
        return Err(Error::Setting(
            "The frequencies, the bandwidth and the step should be greater than 0.".into(),
        ));
    }
    // Added up one by one, as Praat does.
    let middles = std::iter::successors(Some(min_frequency), |f| Some(f + step));
    let middles: Vec<f64> = middles
        .take_while(|f| *f <= max_frequency)
        .take(MOST_BANDS + 1)
        .collect();
    if middles.len() > MOST_BANDS {
        return Err(Error::Setting(
            "There can be 100 bands at most: use a larger step.".into(),
        ));
    }

    // The voice has little above 5 kHz.
    let mut low = resample(&sound.to_mono(), 10000.0, 500)?;
    for channel in &mut low.channels {
        centre(channel);
    }
    // Without pre-emphasis, which would leave the high frequencies too weak.
    let flattening = LpcSettings {
        method: LpcMethod::Autocorrelation,
        order: 13,
        window_length: 0.03,
        time_step: 0.01,
        pre_emphasis_from: 1e9,
        max_frequency: None,
        ..LpcSettings::default()
    };
    let flat = lpc::analyse(&low, &flattening)?.filter_inverse(&low)?;
    let spectrum = spectrum::from_sound(&flat)?;
    let samples = Sampled {
        x1: 0.5 * low.axis.dx,
        ..low.axis
    }
    .index(sound.axis.xmax - sound.axis.xmin)
    .floor()
        + 1.0;

    // Several at a time, because preparing the transform takes as long as doing it.
    let envelopes = map_ranges(middles.len(), 8, |range| {
        let mut fft = Fftpack::new(2 * (spectrum.bins.len() - 1).max(1));
        let envelopes = middles[range].iter();
        let samples = samples.max(0.0) as usize;
        let envelope = |f: &f64| envelope(&spectrum, &mut fft, *f, bandwidth, samples);
        Ok(envelopes.map(envelope).collect::<Vec<_>>())
    })?;
    let envelopes: Vec<Vec<f64>> = envelopes.into_iter().flatten().collect();
    let apart = |a: usize, b: usize| (a - b) as f64 >= bandwidth / 2.0 / step;
    let pairs: Vec<(usize, usize)> = (1..envelopes.len())
        .flat_map(|a| (0..a).filter(move |&b| apart(a, b)).map(move |b| (a, b)))
        .collect();
    let power = |x: &Vec<f64>| x.iter().map(|x| x * x).collect::<Accumulator>().value();
    let powers: Vec<f64> = envelopes.iter().map(power).collect();
    let parts = map_ranges(pairs.len(), 64, |range| {
        Ok(correlations(&envelopes, &pairs[range]))
    })?;
    let correlations = parts
        .into_iter()
        .flatten()
        .zip(&pairs)
        .map(
            |(sum, &(a, b))| match powers[a] != 0.0 && powers[b] != 0.0 {
                true => sum / (powers[a].sqrt() * powers[b].sqrt()),
                false => sum,
            },
        );
    Ok(correlations.fold(0.0, f64::max))
}

/// With Praat's rounding, because in digital silence next to sound the prediction amplifies any difference.
fn centre(x: &mut [f64]) {
    let mean = pairwise::mean(x);
    x.iter_mut().for_each(|x| *x -= mean);
}

/// Everything that [`compute`] needs: the settings, the axis of the sound, and its samples.
pub fn job(sound: &Sound, settings: &GneSettings) -> Vec<f64> {
    let (s, axis) = (settings, &sound.axis);
    let mut job = vec![s.min_frequency, s.max_frequency, s.bandwidth, s.step];
    job.extend([axis.xmin, axis.xmax, axis.dx, axis.x1]);
    job.extend(sound.to_mono().channels.into_iter().flatten());
    job
}

/// As [`analyse`], from a job made by [`job`]: one number.
pub fn compute(job: &[f64]) -> Result<Vec<f64>> {
    let mut job = JobReader(job);
    let settings = GneSettings {
        min_frequency: job.number()?,
        max_frequency: job.number()?,
        bandwidth: job.number()?,
        step: job.number()?,
    };
    let axis = Sampled {
        xmin: job.number()?,
        xmax: job.number()?,
        dx: job.number()?,
        x1: job.number()?,
        nx: job.0.len(),
    };
    let sound = Sound {
        axis,
        channels: vec![job.0.to_vec()],
    };
    Ok(vec![analyse(&sound, &settings)?])
}

/// The Hilbert envelope of the sound in a band with the shape of a Hann window, without its mean.
fn envelope(
    spectrum: &Spectrum,
    fft: &mut Fftpack,
    middle: f64,
    bandwidth: f64,
    samples: usize,
) -> Vec<f64> {
    let axis = spectrum.axis;
    let (low, high) = (middle - bandwidth / 2.0, middle + bandwidth / 2.0);
    let per_hz = TAU / bandwidth;
    let mut band = Spectrum {
        axis,
        bins: vec![C64::default(); axis.nx],
    };
    for (i, bin) in spectrum.bins.iter().enumerate() {
        let f = axis.x(i);
        if f >= low && f <= high {
            band.bins[i] = bin * (0.5 + 0.5 * cos(per_hz * (f - middle)));
        }
    }
    let scale = axis.dx;
    let mut inverse = |band: &Spectrum| -> Vec<f64> {
        let mut samples = fft.samples(&band.bins);
        samples.iter_mut().for_each(|x| *x *= scale);
        samples
    };
    let mut envelope = inverse(&band);
    for bin in &mut band.bins {
        *bin = C64::new(bin.im, -bin.re);
    }
    // The turned band can have an imaginary part at half the sampling frequency. Then Praat takes it for the spectrum
    // of an odd number of samples, so that it becomes one sample longer than the other.
    let turned = match band.bins.last() {
        Some(last) if last.im != 0.0 && band.bins.len() > 1 => odd_inverse(&band),
        _ => inverse(&band),
    };
    envelope.truncate(samples);
    for (x, y) in envelope.iter_mut().zip(&turned) {
        *x = (*x * *x + y * y).sqrt();
    }
    centre(&mut envelope);
    envelope
}

/// The sound of `2 n - 1` samples whose spectrum has these `n` bins, by Bluestein's method: with
/// `k m = (k² + m² - (m - k)²) / 2`, the sum over the bins `k` for sample `m` is a convolution.
fn odd_inverse(spectrum: &Spectrum) -> Vec<f64> {
    let bins = &spectrum.bins;
    let n = 2 * bins.len() - 1;
    // Exact also for long sounds, because a whole number of turns is left out first.
    let turn = |k: usize| {
        let halves = (k as u64 * k as u64) % (2 * n as u64);
        let (sin, cos) = sin_cos(TAU * halves as f64 / (2 * n) as f64);
        C64::new(cos, sin)
    };
    let size = (n + bins.len()).next_power_of_two();
    let mut fft = Fftpack::new(size);
    let mut transform = |value: &dyn Fn(usize) -> f64| {
        let mut data: Vec<f64> = (0..size).map(value).collect();
        fft.forward(&mut data);
        data
    };
    // Bins above 0 also stand for the negative frequencies.
    let signal: Vec<C64> = bins
        .iter()
        .enumerate()
        .map(|(k, bin)| bin * turn(k) * if k == 0 { 1.0 } else { 2.0 })
        .collect();
    let kernel = |i: usize| match i {
        _ if i < n => turn(i).conj(),
        _ if size - i < bins.len() => turn(size - i).conj(),
        _ => C64::default(),
    };
    let kernel: Vec<C64> = (0..size).map(kernel).collect();
    let a = [
        transform(&|i| signal.get(i).map_or(0.0, |x| x.re)),
        transform(&|i| signal.get(i).map_or(0.0, |x| x.im)),
    ];
    let b = [transform(&|i| kernel[i].re), transform(&|i| kernel[i].im)];
    // Products of the transforms of real signals, in the order of `Fftpack`: [re 0, re 1, im 1, ..., re size/2].
    let product = |a: &[f64], b: &[f64]| {
        let mut c = vec![0.0; size];
        c[0] = a[0] * b[0];
        c[size - 1] = a[size - 1] * b[size - 1];
        for i in (1..size - 1).step_by(2) {
            c[i] = a[i] * b[i] - a[i + 1] * b[i + 1];
            c[i + 1] = a[i] * b[i + 1] + a[i + 1] * b[i];
        }
        c
    };
    let combine = |x: Vec<f64>, y: Vec<f64>, sign: f64| -> Vec<f64> {
        x.iter().zip(&y).map(|(x, y)| x + sign * y).collect()
    };
    let mut re = combine(product(&a[0], &b[0]), product(&a[1], &b[1]), -1.0);
    let mut im = combine(product(&a[0], &b[1]), product(&a[1], &b[0]), 1.0);
    fft.backward(&mut re);
    fft.backward(&mut im);
    let scale = spectrum.axis.dx / size as f64;
    (0..n)
        .map(|m| (C64::new(re[m], im[m]) * turn(m)).re * scale)
        .collect()
}

/// For each pair, the largest sum of products with a lag.
fn correlations(envelopes: &[Vec<f64>], pairs: &[(usize, usize)]) -> Vec<f64> {
    const LAGS: usize = 2 * LARGEST_LAG + 1;
    let n = envelopes.first().map_or(0, Vec::len);
    let mut sums = vec![[0.0; LAGS]; pairs.len()];
    for start in (0..n).step_by(BLOCK) {
        let end = (start + BLOCK).min(n);
        for (sums, &(a, b)) in sums.iter_mut().zip(pairs) {
            for (lag, sum) in sums.iter_mut().enumerate() {
                // `a[i] * b[i + lag - LARGEST_LAG]`, where both exist.
                let first = start.max(LARGEST_LAG.saturating_sub(lag));
                let last = end.min((n + LARGEST_LAG).saturating_sub(lag));
                if first < last {
                    let other = first + lag - LARGEST_LAG;
                    *sum += product(
                        &envelopes[a][first..last],
                        &envelopes[b][other..other + last - first],
                    );
                }
            }
        }
    }
    let largest = |sums: [f64; LAGS]| sums.into_iter().fold(f64::MIN, f64::max);
    sums.into_iter().map(largest).collect()
}

fn product(a: &[f64], b: &[f64]) -> f64 {
    let ((a, a_rest), (b, b_rest)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    let mut sums = [0.0; 8];
    for (a, b) in a.iter().zip(b) {
        for i in 0..8 {
            sums[i] += a[i] * b[i];
        }
    }
    let rest: f64 = a_rest.iter().zip(b_rest).map(|(a, b)| a * b).sum();
    sums.iter().sum::<f64>() + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_inverse_is_that_of_the_general_transform() {
        for n in [2, 3, 17, 1025] {
            let bin =
                |k: usize| C64::new((k as f64 * 1.7).sin(), (k as f64).cos() * k.min(1) as f64);
            let spectrum = Spectrum {
                axis: Sampled {
                    xmin: 0.0,
                    xmax: n as f64,
                    nx: n,
                    dx: 1.0,
                    x1: 0.0,
                },
                bins: (0..n).map(bin).collect(),
            };
            let expected = &spectrum.to_sound().channels[0];
            let ours = odd_inverse(&spectrum);
            assert_eq!(ours.len(), expected.len());
            for (a, b) in ours.iter().zip(expected) {
                assert!((a - b).abs() < 1e-11 * n as f64, "{n}: {a} {b}");
            }
        }
    }
}
