//! Values and peaks of a sampled curve between its samples: `NUMinterpol.cpp` by Paul Boersma,
//! and Brent's minimiser as in `NUM2.cpp` by David Weenink, after Oleg Kiselyov's netlib code.
//!
//! Positions are real-valued 0-based sample indices.
use crate::elementary::{cos, sin, sin_cos};
use crate::pair::Pair;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// How to refine a peak: Praat's `NUM_PEAK_INTERPOLATE_*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PeakInterpolation {
    /// The highest sample.
    None,
    Parabolic,
    Cubic,
    Sinc70,
    Sinc700,
}

const MAX_DEPTH: usize = 700;

/// The curve at `x`, by sinc interpolation over `max_depth` samples on either side (at most 700, and fewer near
/// the ends); depth 0 is the nearest sample, 1 linear, 2 cubic. Constant beyond the ends. `None` without samples.
pub fn value_at(y: &[f64], x: f64, max_depth: usize) -> Option<f64> {
    let (&first, &last) = (y.first()?, y.last()?);
    if x.is_nan() {
        return None;
    }
    if x < 0.0 {
        return Some(first);
    }
    if x >= (y.len() - 1) as f64 {
        return Some(last);
    }
    let left = x.floor() as usize;
    let phase = x - left as f64;
    if phase == 0.0 {
        return Some(y[left]);
    }
    let right = left + 1;
    Some(
        match max_depth.min(MAX_DEPTH).min(right).min(y.len() - right) {
            0 => y[(x + 0.5).floor() as usize],
            1 => y[left] + phase * (y[right] - y[left]),
            2 => {
                let (yl, yr) = (y[left], y[right]);
                let (dyl, dyr) = (0.5 * (yr - y[left - 1]), 0.5 * (y[right + 1] - yl));
                let (fil, fir) = (phase, right as f64 - x);
                let bend = 0.5 * (dyr - dyl) + (fil - 0.5) * (dyl + dyr - 2.0 * (yr - yl));
                yl * fir + yr * fil - fil * fir * bend
            }
            depth => {
                let before = y[right - depth..right].iter().rev();
                let after = &y[right..right + depth];
                sinc_sum(before, after, [phase, right as f64 - x])
            }
        },
    )
}

/// Samples on both sides of a point, nearest first, weighted with a sinc under a raised cosine.
/// `start`: the distances to the nearest ones; from there it is 1 per sample.
///
/// Computing the weights of both sides at once is half the work; most of the time of a pitch analysis is spent here.
/// But harmonicities above 100 dB depend on the last bits of the sum, so the addition is in Praat's order.
fn sinc_sum<'a>(before: impl Iterator<Item = &'a f64>, after: &[f64], start: [f64; 2]) -> f64 {
    let width = after.len() as f64 + 0.5;
    let (sin_step, cos_step) = sin_cos(PI / width);
    let mut phase = start.map(|x| PI * x);
    let mut half_sin = phase.map(|x| 0.5 * sin(x));
    let mut sin = phase.map(|x| sin(x / width));
    let mut cos = phase.map(|x| cos(x / width));
    let mut sum = 0.0;
    let mut weighted = [0.0; MAX_DEPTH];
    for ((before, after), weighted) in before.zip(after).zip(&mut weighted) {
        let mut weight = [0.0; 2];
        for side in 0..2 {
            weight[side] = half_sin[side] / phase[side] * (1.0 + cos[side]);
            phase[side] += PI;
            half_sin[side] = -half_sin[side];
            (sin[side], cos[side]) = (
                cos[side] * sin_step + sin[side] * cos_step,
                cos[side] * cos_step - sin[side] * sin_step,
            );
        }
        sum += before * weight[0];
        *weighted = after * weight[1];
    }
    weighted[..after.len()].iter().fold(sum, |sum, x| sum + x)
}

/// Position and height of the peak near sample `i`, which must be a local maximum: `NUMimproveMaximum`.
pub fn improve_maximum(y: &[f64], i: usize, method: PeakInterpolation) -> Option<(f64, f64)> {
    let &mid = y.get(i)?;
    if i == 0 || i + 1 == y.len() {
        return Some((i as f64, mid));
    }
    let depth = match method {
        PeakInterpolation::None => return Some((i as f64, mid)),
        PeakInterpolation::Parabolic => {
            let dy = 0.5 * (y[i + 1] - y[i - 1]);
            // Not 2 mid - left - right, whose rounding errors can make it negative.
            let d2y = (mid - y[i - 1]) + (mid - y[i + 1]);
            return Some(if d2y > 0.0 {
                (i as f64 + dy / d2y, mid + 0.5 * dy * dy / d2y)
            } else {
                (i as f64, mid)
            });
        }
        PeakInterpolation::Cubic => 2,
        PeakInterpolation::Sinc70 => 70,
        PeakInterpolation::Sinc700 => MAX_DEPTH,
    };
    Some(search_peak(i, |x| {
        value_at(y, x, depth).unwrap_or(f64::NAN)
    }))
}

/// `improve_maximum` by sinc interpolation, to within rounding errors. The position is then within the tolerance of
/// the search, about 3e-8 of the position itself.
pub fn improve_maximum_fast(y: &[f64], i: usize, method: PeakInterpolation) -> Option<(f64, f64)> {
    let depth = match method {
        PeakInterpolation::Sinc70 => 70,
        PeakInterpolation::Sinc700 => MAX_DEPTH,
        _ => return improve_maximum(y, i, method),
    };
    if i < 3 || i + 3 >= y.len() {
        return improve_maximum(y, i, method);
    }
    let mut intervals = [None, None];
    Some(search_peak(i, |x| {
        let left = x.floor() as usize;
        intervals[usize::from(left >= i)]
            .get_or_insert_with(|| SincInterval::new(y, left, depth))
            .value_at(x)
    }))
}

fn search_peak(i: usize, mut value: impl FnMut(f64) -> f64) -> (f64, f64) {
    // The search's tolerance grows with the position, so give it Praat's positions, which start at 1.
    let (x, negative) = minimise(|x| -value(x - 1.0), i as f64, i as f64 + 2.0, 1e-10);
    (x - 1.0, -negative)
}

/// `value_at` for many points between the same two samples, to within rounding errors.
///
/// With `u` the distance from the middle of the interval, the `k`th samples to the left and right lie at the distances
/// `c + u` and `c - u`, where `c = k + 1/2`. Their weights are `sin(πd) / (πd) * (1 + cos(πd / width)) / 2`.
/// For all but the nearest samples, `1 / (c ± u)` is a short power series in `u / c`, and the cosine is
/// `cos(πc / width) cos(πu / width) ∓ sin(πc / width) sin(πu / width)`. So one pass over the samples gives
/// three polynomials in `u`, and each point then costs only those and the nearest samples.
struct SincInterval {
    left: usize,
    step: f64,
    /// Value at the left end, where the formula has no value.
    first: f64,
    /// The nearest samples to the left and right, with alternating signs; what to multiply with the cosine and with
    /// the sine of `πu / width`.
    near: [[Pair; 3]; NEAR],
    /// Coefficients of `u^2m` and `u^(2m+1)` in the polynomials without a cosine, with the cosine and with the sine
    /// of `πu / width`.
    far: [[Pair; 3]; HALF_ORDER],
}

/// Samples on either side that are summed for each point.
const NEAR: usize = 16;
/// Terms left out are below (0.5 / 16.5)^10 = 6e-16.
const HALF_ORDER: usize = 5;

impl SincInterval {
    /// Between samples `left` and `left + 1`. There must be more than 2 samples on either side.
    fn new(y: &[f64], left: usize, depth: usize) -> Self {
        let right = left + 1;
        let depth = depth.min(right).min(y.len() - right);
        let step = PI / (depth as f64 + 0.5);
        let (sin_step, cos_step) = sin_cos(step);
        let (mut sin, mut cos) = sin_cos(0.5 * step);
        let mut near = [[Pair::default(); 3]; NEAR];
        let mut far = [[Pair::default(); 3]; HALF_ORDER];
        let mut sign = 1.0;
        let before = y[right - depth..right].iter().rev();
        for (k, (before, after)) in before.zip(&y[right..right + depth]).enumerate() {
            let (before, after) = (sign * before, sign * after);
            if let Some(near) = near.get_mut(k) {
                let samples = Pair::new(before, after);
                *near = [samples, Pair::both(cos), Pair::new(-sin, sin)];
            } else {
                let inverse = 1.0 / (k as f64 + 0.5);
                let square = inverse * inverse;
                let (sum, difference) = (before + after, before - after);
                let powers = Pair::new(inverse, -square);
                let mut terms = [
                    Pair::new(sum, difference) * powers,
                    Pair::new(sum, difference) * powers * cos,
                    Pair::new(difference, sum) * powers * -sin,
                ];
                for coefficients in &mut far {
                    for (coefficient, term) in coefficients.iter_mut().zip(&mut terms) {
                        *coefficient = *coefficient + *term;
                        *term = *term * square;
                    }
                }
            }
            sign = -sign;
            (sin, cos) = (
                cos * sin_step + sin * cos_step,
                cos * cos_step - sin * sin_step,
            );
        }
        SincInterval {
            left,
            step,
            first: y[left],
            near,
            far,
        }
    }

    fn value_at(&self, x: f64) -> f64 {
        let phase = x - self.left as f64;
        if phase == 0.0 {
            return self.first;
        }
        let u = phase - 0.5;
        let (sin, cos) = (small_sin(self.step * u), small_cos(self.step * u));
        let one = Pair::both(1.0);
        let mut near = Pair::default();
        let mut distances = Pair::new(phase, 1.0 - phase);
        for &[samples, cosines, sines] in &self.near {
            near = near + samples * (one + cosines * cos + sines * sin) / distances;
            distances = distances + one;
        }
        let mut far = [Pair::default(); 3];
        for coefficients in self.far.iter().rev() {
            for (sum, coefficient) in far.iter_mut().zip(coefficients) {
                *sum = *sum * (u * u) + *coefficient;
            }
        }
        let [plain, with_cos, with_sin] = far.map(|sum| sum.first() + u * sum.second());
        let sum = near.first() + near.second() + plain + cos * with_cos + sin * with_sin;
        0.5 / PI * small_sin(PI * phase.min(1.0 - phase)) * sum
    }
}

/// `1 / (k (k + 1))` for the power series of the sine and cosine.
const RATIOS: [f64; 22] = {
    let mut ratios = [0.0; 22];
    let mut k = 1;
    while k < 22 {
        ratios[k] = 1.0 / (k * (k + 1)) as f64;
        k += 1;
    }
    ratios
};

/// To within rounding errors for `|x| <= π/2`: the terms left out are below 1e-17. Faster than the library function,
/// which has to deal with any angle.
fn small_sin(x: f64) -> f64 {
    let series = |sum: f64, k: usize| 1.0 - x * x * RATIOS[2 * k] * sum;
    x * (1..=10).rev().fold(1.0, series)
}

/// As `small_sin`.
fn small_cos(x: f64) -> f64 {
    let series = |sum: f64, k: usize| 1.0 - x * x * RATIOS[2 * k - 1] * sum;
    (1..=11).rev().fold(1.0, series)
}

/// A quick upper bound of what `improve_maximum` can find, for skipping peaks that cannot be the highest.
///
/// It samples the interpolated curve at `1 / STEPS` intervals, with weights `sin(πd) / (πd)` for the nearest `REACH`
/// samples on either side. The true curve can be higher than those points for two reasons:
/// - It has a wider, tapering window. The difference between the weights, apart from the sine and alternating signs, is
///   a function of the distance with a total variation below `2 / (REACH - 1)`. By Abel's summation, the difference
///   is then less than that times half the range of the partial alternating sums of `y`, over π, on either side.
/// - It can peak between the points. Its spectrum ends at half the sampling rate, so by Bernstein's inequality its second
///   derivative is below π² times its maximum, which is less than 3.5 times that of `y`.
pub struct PeakBound {
    /// For each point up to the middle: weights of the sum and of the difference of the samples to the left and right.
    weights: [[[f64; REACH]; 2]; STEPS / 2],
}

const REACH: usize = 32;
const STEPS: usize = 16;

impl Default for PeakBound {
    fn default() -> Self {
        let sinc = |k: usize, start: f64| {
            let d = k as f64 + start;
            let sign = if k.is_multiple_of(2) { 1.0 } else { -1.0 };
            sign * sin(PI * start) / (PI * d)
        };
        PeakBound {
            weights: std::array::from_fn(|step| {
                let phase = (step + 1) as f64 / STEPS as f64;
                [1.0, -1.0].map(|sign| {
                    std::array::from_fn(|k| 0.5 * (sinc(k, phase) + sign * sinc(k, 1.0 - phase)))
                })
            }),
        }
    }
}

impl PeakBound {
    /// How far the peaks of `y` can be above the points.
    pub fn margin(y: &[f64]) -> f64 {
        let (mut sum, mut lowest, mut highest, mut largest) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
        for pair in y.chunks(2) {
            for x in [pair[0], -pair.get(1).copied().unwrap_or(0.0)] {
                sum += x;
                lowest = lowest.min(sum);
                highest = highest.max(sum);
                largest = largest.max(x.abs());
            }
        }
        let window = 2.0 * (highest - lowest) / (PI * (REACH - 1) as f64);
        let between = (PI / STEPS as f64).powi(2) / 8.0 * 3.5 * largest;
        window + between
    }

    /// The highest point between samples `i - 1` and `i + 1`, a local maximum. Infinite near the ends of `y`.
    pub fn highest_point(&self, y: &[f64], i: usize) -> f64 {
        // The argument about the window needs twice the reach.
        if i <= 2 * REACH || i + 2 * REACH >= y.len() {
            return f64::INFINITY;
        }
        let mut highest = y[i];
        for right in [i, i + 1] {
            let (mut sums, mut differences) = ([0.0; REACH], [0.0; REACH]);
            for k in 0..REACH {
                let (before, after) = (y[right - 1 - k], y[right + k]);
                sums[k] = before + after;
                differences[k] = before - after;
            }
            for [even, odd] in &self.weights {
                let (even, odd) = (dot(even, &sums), dot(odd, &differences));
                highest = highest.max(even + odd.abs());
            }
        }
        highest
    }
}

fn dot(a: &[f64; REACH], b: &[f64; REACH]) -> f64 {
    let mut sums = [Pair::default(); 2];
    for (&[a, b, c, d], &[e, f, g, h]) in a.as_chunks().0.iter().zip(b.as_chunks().0) {
        sums[0] = sums[0] + Pair::new(a, b) * Pair::new(e, f);
        sums[1] = sums[1] + Pair::new(c, d) * Pair::new(g, h);
    }
    let sum = sums[0] + sums[1];
    sum.first() + sum.second()
}

/// Position and value of a minimum of `f` between `a` and `b`: `NUMminimize_brent`.
pub fn minimise(
    mut f: impl FnMut(f64) -> f64,
    mut a: f64,
    mut b: f64,
    tolerance: f64,
) -> (f64, f64) {
    const GOLDEN: f64 = 1.0 - 0.618_033_988_749_894_8;
    // The square root of the unit roundoff, 2^-53.
    let sqrt_epsilon = (0.5 * f64::EPSILON).sqrt();
    // x is the best position so far, w the second best, v the previous w.
    let mut x = a + GOLDEN * (b - a);
    let mut fx = f(x);
    let (mut v, mut fv, mut w, mut fw) = (x, fx, x, fx);
    for _ in 0..60 {
        let middle = (a + b) / 2.0;
        let tolerance = sqrt_epsilon * x.abs() + tolerance / 3.0;
        if (x - middle).abs() + (b - a) / 2.0 <= 2.0 * tolerance {
            break;
        }
        let mut step = GOLDEN * if x < middle { b - x } else { a - x };
        if (x - w).abs() >= tolerance {
            // The parabola through the three points, unless it leads outside [a, b] or shrinks too slowly.
            let t = (x - w) * (fx - fv);
            let mut q = (x - v) * (fx - fw);
            let mut p = (x - v) * q - (x - w) * t;
            q = 2.0 * (q - t);
            if q > 0.0 {
                p = -p;
            } else {
                q = -q;
            }
            if p.abs() < (step * q).abs()
                && p > q * (a - x + 2.0 * tolerance)
                && p < q * (b - x - 2.0 * tolerance)
            {
                step = p / q;
            }
        }
        if step.abs() < tolerance {
            step = if step > 0.0 { tolerance } else { -tolerance };
        }
        let t = x + step;
        let ft = f(t);
        if ft <= fx {
            if t < x {
                b = x;
            } else {
                a = x;
            }
            (v, fv, w, fw, x, fx) = (w, fw, x, fx, t, ft);
        } else {
            if t < x {
                a = t;
            } else {
                b = t;
            }
            if ft <= fw || w == x {
                (v, fv, w, fw) = (w, fw, t, ft);
            } else if ft <= fv || v == x || v == w {
                (v, fv) = (t, ft);
            }
        }
    }
    (x, fx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_interval_agrees_with_single_values() {
        let y: Vec<f64> = (0..1500).map(|i| ((i * i) as f64 * 0.37).sin()).collect();
        for left in [2, 5, 20, 100, 740, 1400, 1490, 1496] {
            for depth in [3, 16, 17, 70, 700] {
                let interval = SincInterval::new(&y, left, depth);
                if depth.min(left + 1).min(y.len() - left - 1) < 3 {
                    continue;
                }
                for phase in [0.0, 1e-9, 0.1, 0.5, 0.77, 1.0 - 1e-9] {
                    let x = left as f64 + phase;
                    let single = value_at(&y, x, depth).unwrap();
                    let error = (interval.value_at(x) - single).abs();
                    assert!(error < 3e-14, "{left} {depth} {phase}: {error}");
                }
            }
        }
    }

    #[test]
    fn small_angles() {
        for i in -100..=100 {
            let x = PI / 2.0 * i as f64 / 100.0;
            assert!((small_sin(x) - x.sin()).abs() < 3e-16);
            assert!((small_cos(x) - x.cos()).abs() < 3e-16);
        }
    }

    #[test]
    fn no_peak_is_above_its_bound() {
        let bound = PeakBound::default();
        let mut closest = f64::INFINITY;
        for step in [0.0, 0.37, 1.1, 2.5, 3.0, 3.1] {
            // From smooth curves to ones that alternate, with some irregularity.
            let y: Vec<f64> = (0..1500)
                .map(|i| ((step * i as f64).sin() + 0.5 * ((i * i) as f64 * 0.37).sin()) / 1.5)
                .collect();
            let margin = PeakBound::margin(&y);
            for i in 65..1435 {
                if y[i] > y[i - 1] && y[i] >= y[i + 1] {
                    for method in [PeakInterpolation::Sinc70, PeakInterpolation::Sinc700] {
                        let (_, height) = improve_maximum(&y, i, method).unwrap();
                        let room = bound.highest_point(&y, i) + margin - height;
                        assert!(room >= 0.0, "{step} {i}: {room}");
                        closest = closest.min(room);
                    }
                }
            }
        }
        assert!(closest < 0.25, "the bound is loose: {closest}");
    }
}
