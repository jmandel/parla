//! Glottal pulses: `PointProcess.cpp`, `Pitch_to_PointProcess.cpp` (Paul Boersma).
use crate::{
    correlation::Correlation,
    pair::Pair,
    pitch::{Pitch, PitchUnit},
    Sound,
};
use serde::Serialize;
use std::ops::Range;

mod edits;
pub use edits::{ChangedPulses, PulseChange, PulseEdits};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pulses {
    pub xmin: f64,
    pub xmax: f64,
    /** Ascending. */
    pub times: Vec<f64>,
}

/// Which intervals between pulses count as periods.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PeriodLimits {
    /// Seconds.
    pub shortest: f64,
    /// Seconds. Equal to `shortest`: every interval counts.
    pub longest: f64,
    /// Largest ratio between neighbouring periods.
    pub max_factor: f64,
}

impl PeriodLimits {
    pub(crate) fn accept_all(&self) -> bool {
        self.shortest == self.longest
    }

    pub(crate) fn contains(&self, period: f64) -> bool {
        period >= self.shortest && period <= self.longest
    }

    /// Whether all periods are within the limits and each is similar to the next.
    fn regular(&self, periods: &[f64]) -> bool {
        self.accept_all()
            || (periods.iter().all(|&p| self.contains(p))
                && periods
                    .windows(2)
                    .all(|w| ratio(w[0], w[1]) <= self.max_factor))
    }
}

/// The larger divided by the smaller.
pub(crate) fn ratio(a: f64, b: f64) -> f64 {
    if a > b {
        a / b
    } else {
        b / a
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Jitter {
    pub local: Option<f64>,
    pub local_absolute: Option<f64>,
    pub rap: Option<f64>,
    pub ppq5: Option<f64>,
    pub ddp: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PeriodStatistics {
    pub count: usize,
    pub mean: Option<f64>,
    pub standard_deviation: Option<f64>,
}

impl Pulses {
    /// Keeps the times in order. Like Praat, ignores a repeated time unless it is the last one.
    fn insert(&mut self, t: f64) {
        if self.times.last().is_none_or(|&last| t >= last) {
            self.times.push(t);
            return;
        }
        let i = self.times.partition_point(|&x| x < t);
        if self.times.get(i) != Some(&t) {
            self.times.insert(i, t);
        }
    }

    /// Indices of the pulses in `[from, to]`; the whole time domain if the range is empty.
    pub fn window(&self, from: f64, to: f64) -> Range<usize> {
        let (from, to) = if from >= to {
            (self.xmin, self.xmax)
        } else {
            (from, to)
        };
        let begin = self.times.partition_point(|&x| x < from);
        let end = self.times.partition_point(|&x| x <= to);
        begin..end.max(begin)
    }

    pub(crate) fn nearest_index(&self, t: f64) -> Option<usize> {
        let right = self.times.partition_point(|&x| x <= t);
        if right == 0 || right == self.times.len() {
            return self.times.len().checked_sub(1).map(|last| right.min(last));
        }
        let left = right - 1;
        Some(if t - self.times[left] < self.times[right] - t {
            left
        } else {
            right
        })
    }

    /// Whether the interval from pulse `i` to the next is a period: within the limits, and not very
    /// different from both of its neighbours. `PointProcess_isPeriod`.
    fn is_period(&self, i: usize, limits: &PeriodLimits) -> bool {
        let t = &self.times;
        if i + 1 >= t.len() {
            return false;
        }
        if limits.accept_all() {
            return true;
        }
        let interval = t[i + 1] - t[i];
        if interval <= 0.0 || !limits.contains(interval) {
            return false;
        }
        if limits.max_factor.is_nan() || limits.max_factor < 1.0 {
            return true;
        }
        let previous = i.checked_sub(1).map(|h| t[i] - t[h]);
        let next = t.get(i + 2).map(|&t2| t2 - t[i + 1]);
        // Only two neighbours that both differ too much disqualify an interval, so the first and the
        // last interval of all are periods whatever their one neighbour is like.
        let differs = |neighbour: Option<f64>| {
            neighbour.is_some_and(|d| d > 0.0 && ratio(interval, d) > limits.max_factor)
        };
        !(differs(previous) && differs(next))
    }

    pub fn period_statistics(&self, from: f64, to: f64, limits: &PeriodLimits) -> PeriodStatistics {
        let window = self.window(from, to);
        let periods: Vec<f64> = (window.start..window.end.saturating_sub(1))
            .filter(|&i| self.is_period(i, limits))
            .map(|i| self.times[i + 1] - self.times[i])
            .collect();
        let count = periods.len();
        let mean = (count > 0).then(|| periods.iter().sum::<f64>() / count as f64);
        let standard_deviation = mean.filter(|_| count > 1).map(|m| {
            let squares: f64 = periods.iter().map(|p| (p - m).powi(2)).sum();
            (squares / (count - 1) as f64).sqrt()
        });
        PeriodStatistics {
            count,
            mean,
            standard_deviation,
        }
    }

    pub fn jitter(&self, from: f64, to: f64, limits: &PeriodLimits) -> Jitter {
        let window = self.window(from, to);
        let periods: Vec<f64> = self.times[window].windows(2).map(|w| w[1] - w[0]).collect();
        // Mean of a measure over all stretches of `n` regular periods. Like Praat, count the
        // periods, less one for each irregular stretch, and require at least `minimum`.
        let mean = |n: usize, minimum: usize, measure: fn(&[f64]) -> f64| {
            if periods.len() < minimum {
                return None;
            }
            let (mut sum, mut count) = (0.0, periods.len());
            for w in periods.windows(n) {
                if limits.regular(w) {
                    sum += measure(w);
                } else {
                    count -= 1;
                }
            }
            (count >= minimum).then(|| sum / (count + 1 - n) as f64)
        };
        let mean_period = self.period_statistics(from, to, limits).mean;
        let relative = |x: Option<f64>| Some(x? / mean_period?);
        let local_absolute = mean(2, 2, |p| (p[0] - p[1]).abs());
        let rap = relative(mean(3, 3, |p| (p[1] - (p[0] + p[1] + p[2]) / 3.0).abs()));
        Jitter {
            local: relative(local_absolute),
            local_absolute,
            rap,
            ppq5: relative(mean(5, 5, |p| {
                (p[2] - (p[0] + p[1] + p[2] + p[3] + p[4]) / 5.0).abs()
            })),
            ddp: rap.map(|r| 3.0 * r),
        }
    }

    /// Number of voice breaks (stretches without a period shorter than `longest`), and their
    /// total duration.
    pub fn voice_breaks(&self, from: f64, to: f64, longest: f64) -> (usize, f64) {
        let times = &self.times[self.window(from, to)];
        let (mut count, mut duration, mut voiced) = (0, 0.0, true);
        // Praat leaves out the last interval.
        let considered = &times[..times.len().saturating_sub(1)];
        for w in considered.windows(2) {
            let period = w[1] - w[0];
            if period > longest {
                duration += period;
                count += usize::from(voiced);
                voiced = false;
            } else {
                voiced = true;
            }
        }
        (count, duration)
    }
}

/// `Sound_Pitch_to_PointProcess_cc`: from the middle of each voiced stretch, step one period at a
/// time in both directions to where the waveform correlates best with itself.
pub fn from_sound_and_pitch(sound: &Sound, pitch: &Pitch) -> Pulses {
    let mut pulses = Pulses {
        xmin: sound.axis.xmin,
        xmax: sound.axis.xmax,
        times: Vec::new(),
    };
    if sound.axis.nx == 0 || sound.channels.is_empty() {
        return pulses;
    }
    let f0_at = |t| pitch.value_at_time(t, PitchUnit::Hertz, true);
    let global_peak = absolute_extremum(sound);
    let mut transforms = Transforms::default();
    let mut added_right = f64::NEG_INFINITY;
    let mut t = pitch.axis.xmin;
    while let Some((left, right)) = voiced_interval_after(pitch, t) {
        t = right;
        let middle = 0.5 * (left + right);
        let Some(f0_middle) = f0_at(middle) else {
            continue;
        };
        let start = find_extremum(sound, middle - 0.5 / f0_middle, middle + 0.5 / f0_middle);
        pulses.insert(start);

        let mut time = start;
        while let Some(f0) = f0_at(time) {
            let best = best_correlation(
                sound,
                &mut transforms,
                time,
                1.0 / f0,
                time - 1.25 / f0,
                time - 0.8 / f0,
            );
            time = best.time.unwrap_or(time - 1.0 / f0);
            // Do not fill a short stretch twice that was originally voiceless.
            let is_new = time - added_right > 0.8 / f0;
            if time < left {
                if best.correlation > 0.7 && best.peak > 0.023333 * global_peak && is_new {
                    pulses.insert(time);
                }
                break;
            }
            if best.correlation > 0.3
                && (best.peak == 0.0 || best.peak > 0.01 * global_peak)
                && is_new
            {
                pulses.insert(time);
            }
        }

        let mut time = start;
        while let Some(f0) = f0_at(time) {
            let best = best_correlation(
                sound,
                &mut transforms,
                time,
                1.0 / f0,
                time + 0.8 / f0,
                time + 1.25 / f0,
            );
            time = best.time.unwrap_or(time + 1.0 / f0);
            if time > right {
                if best.correlation > 0.7 && best.peak > 0.023333 * global_peak {
                    pulses.insert(time);
                    added_right = time;
                }
                break;
            }
            if best.correlation > 0.3 && (best.peak == 0.0 || best.peak > 0.01 * global_peak) {
                pulses.insert(time);
                added_right = time;
            }
        }
    }
    pulses
}

/// The first stretch of voiced frames that ends after `after`, including half a frame on each side.
fn voiced_interval_after(pitch: &Pitch, after: f64) -> Option<(f64, f64)> {
    let axis = &pitch.axis;
    let start = axis.high_index(after).max(0) as usize;
    let first = (start..axis.nx).find(|&i| pitch.hertz(i).is_some())?;
    let end = (first..axis.nx)
        .find(|&i| pitch.hertz(i).is_none())
        .unwrap_or(axis.nx);
    let left = axis.x(first) - 0.5 * axis.dx;
    let right = (axis.x(end - 1) + 0.5 * axis.dx).min(axis.xmax);
    if left >= axis.xmax - 0.5 * axis.dx || right <= after {
        return None;
    }
    Some((left.max(axis.xmin), right))
}

/// Largest absolute amplitude in any channel.
fn absolute_extremum(sound: &Sound) -> f64 {
    sound
        .channels
        .iter()
        .flatten()
        .fold(0.0, |max: f64, x| max.max(x.abs()))
}

/// Sample `i`, averaged over the first two channels: Praat ignores any others here and in shimmer.
pub(crate) fn mean_of_two(sound: &Sound, i: usize) -> f64 {
    match sound.channels.as_slice() {
        [a, b, ..] => 0.5 * (a[i] + b[i]),
        [a] => a[i],
        [] => 0.0,
    }
}

/// Time of the largest deviation from zero, interpolated by a parabola.
fn find_extremum(sound: &Sound, from: f64, to: f64) -> f64 {
    let axis = &sound.axis;
    let begin = axis.low_index(from).max(0) as usize;
    let end = (axis.high_index(to) + 1).clamp(0, axis.nx as isize) as usize;
    if begin >= end {
        return 0.5 * (from + to);
    }
    let value = |i| mean_of_two(sound, i);
    let (mut lowest, mut highest) = (begin, begin);
    for i in begin + 1..end {
        if value(i) < value(lowest) {
            lowest = i;
        }
        if value(i) > value(highest) {
            highest = i;
        }
    }
    let position = if end - begin == 2 {
        let (l, r) = (value(begin).abs(), value(begin + 1).abs());
        if l > r {
            begin as f64
        } else if l < r {
            (begin + 1) as f64
        } else {
            begin as f64 + 0.5
        }
    } else if value(lowest) == value(highest) {
        0.5 * (begin + end - 1) as f64
    } else {
        let i = if value(lowest).abs() > value(highest).abs() {
            lowest
        } else {
            highest
        };
        if i == begin || i == end - 1 {
            i as f64
        } else {
            let (l, m, r) = (value(i - 1), value(i), value(i + 1));
            i as f64 + 0.5 * (r - l) / (2.0 * m - l - r)
        }
    };
    axis.x1 + position * axis.dx
}

struct Match {
    /// `None` if no lag had a correlation peak.
    time: Option<f64>,
    correlation: f64,
    /// Largest absolute amplitude in the matching window.
    peak: f64,
}

/// `Sound_findMaximumCorrelation`: when, between `from` and `to`, does the signal most resemble
/// itself in a window around `t`?
fn best_correlation(
    sound: &Sound,
    transforms: &mut Transforms,
    t: f64,
    window: f64,
    from: f64,
    to: f64,
) -> Match {
    let axis = &sound.axis;
    let half = 0.5 * window;
    let begin = axis.nearest_index(t - half);
    let end = axis.nearest_index(t + half);
    let first_lag = axis.low_index(from - half);
    let last_lag = axis.high_index(to - half);

    // The highest local maximum. Quick estimates tell where it is, unless there are two that they
    // cannot tell apart; that happens in a constant signal, where it must be the first.
    let exact = |other| correlate(sound, begin, end, other).0;
    let estimate = Estimator::new(sound, transforms, begin, end, first_lag, last_lag);
    let candidate = highest_maximum(first_lag..=last_lag, |other| estimate.at(other), UNCERTAIN);
    let top = match candidate {
        Highest::At(lag) => Some(lag),
        Highest::None => None,
        Highest::Uncertain => match highest_maximum(first_lag..=last_lag, exact, 0.0) {
            Highest::At(lag) => Some(lag),
            _ => None,
        },
    };
    let mut position = top.map_or(0.0, |lag| lag as f64);
    let value = |lag| if lag < first_lag { 0.0 } else { exact(lag) };
    let best = top.map_or((f64::NAN, -1.0, f64::NAN, 0.0), |lag| {
        // As in Praat, the peak is that of the stretch one sample after the best one.
        let (right, peak) = correlate(sound, begin, end, lag + 1);
        let right = if lag + 1 < first_lag { 0.0 } else { right };
        (value(lag - 1), value(lag), right, peak)
    });
    let (left, mut correlation, right, peak) = best;
    if correlation <= -1.0 {
        return Match {
            time: None,
            correlation,
            peak,
        };
    }
    let curvature = (correlation - left) + (correlation - right);
    let mut interpolated = correlation;
    if curvature != 0.0 {
        let slope = 0.5 * (right - left);
        interpolated += 0.5 * slope * slope / curvature;
        position += slope / curvature;
    }
    let peak_time = t + (position - begin as f64) * axis.dx;
    let time = if peak_time >= from && peak_time <= to {
        correlation = interpolated;
        peak_time
    } else {
        correlation = correlation.max(exact(last_lag));
        let distance = ((from - t) * (to - t)).max(0.0).sqrt();
        if from < t {
            t - distance
        } else {
            t + distance
        }
    };
    Match {
        time: Some(time),
        correlation,
        peak,
    }
}

/// Estimates differ from exact correlations by much less than this.
const UNCERTAIN: f64 = 1e-9;

enum Highest {
    At(isize),
    None,
    Uncertain,
}

/// The lag with the highest correlation of those that are no lower than their neighbours; the first
/// if there are several. As in Praat, the correlations at the two lags before the first count as 0,
/// so that the nearer of them can be the highest, and the last lag cannot be.
/// Differences smaller than `margin` are uncertain.
fn highest_maximum(
    lags: std::ops::RangeInclusive<isize>,
    correlation: impl Fn(isize) -> f64,
    margin: f64,
) -> Highest {
    let (mut before, mut here) = (0.0, 0.0);
    let (mut best, mut second) = ((-1.0, None), -1.0);
    for lag in lags {
        let after = correlation(lag);
        if here >= before - margin && here >= after - margin {
            if here > best.0 {
                second = best.0;
                best = (here, Some(lag - 1));
            } else if here > second {
                second = here;
            }
        }
        (before, here) = (here, after);
    }
    match best {
        (_, None) => Highest::None,
        (top, Some(_)) if margin > 0.0 && second > top - margin => Highest::Uncertain,
        (_, Some(lag)) => Highest::At(lag),
    }
}

/// Correlation transforms by length, kept for the next pulse, and room for what they correlate.
#[derive(Default)]
struct Transforms {
    kept: Vec<(usize, Correlation)>,
    segments: Vec<[Vec<f64>; 2]>,
}

impl Transforms {
    /// Sums of products of samples `begin..=end` with the stretches that start at `first..=last`, or `None` if it is
    /// quicker to add them up one by one.
    fn products(
        &mut self,
        sound: &Sound,
        begin: isize,
        end: isize,
        first: isize,
        last: isize,
    ) -> Option<Vec<f64>> {
        let window = usize::try_from(end - begin + 1).ok()?;
        let lags = usize::try_from(last - first + 1).ok()?;
        let n = (window + lags).max(8).next_power_of_two();
        if window * lags < 30 * n {
            return None;
        }
        let place = self.kept.iter().position(|(length, _)| *length == n);
        let place = place.unwrap_or_else(|| {
            self.kept.push((n, Correlation::new(n)));
            self.kept.len() - 1
        });
        let count = sound.channels.len();
        self.segments.resize_with(count, Default::default);
        for (channel, [own, others]) in sound.channels.iter().zip(&mut self.segments) {
            // Zeros outside the sound leave those pairs of samples out.
            let sample = |i: isize| usize::try_from(i).ok().and_then(|i| channel.get(i));
            let copy = |to: &mut Vec<f64>, from: isize, length: usize| {
                to.clear();
                to.extend(
                    (from..)
                        .take(length)
                        .map(|i| sample(i).copied().unwrap_or(0.0)),
                );
            };
            copy(own, begin, window);
            copy(others, first, window + lags - 1);
        }
        let pairs = self.segments.iter().map(|[a, b]| (&a[..], &b[..]));
        let products = self.kept[place].1.cross(pairs);
        Some(products[..lags].iter().map(|x| x / n as f64).collect())
    }
}

/// Correlations of samples `begin..=end` with equally long stretches of the same sound, as
/// `correlate` but quickly, from running sums of squares.
struct Estimator<'a> {
    sound: &'a Sound,
    /// For each channel: of the samples `begin..=end`, and of the others.
    energies: Vec<[RunningEnergy; 2]>,
    /// Of all the others, in all channels.
    total: f64,
    begin: isize,
    end: isize,
    first: isize,
    products: Option<Vec<f64>>,
}

struct RunningEnergy {
    /// `sums[i]` is the energy of the samples from `start` up to but not including `start + i`.
    sums: Vec<f64>,
    start: usize,
}

impl RunningEnergy {
    fn new(samples: &[f64], start: isize, end: isize) -> Self {
        let start = start.clamp(0, samples.len() as isize) as usize;
        let end = end.clamp(start as isize, samples.len() as isize) as usize;
        let mut sum = 0.0;
        let mut sums = Vec::with_capacity(end - start + 1);
        sums.push(0.0);
        sums.extend(samples[start..end].iter().map(|x| {
            sum += x * x;
            sum
        }));
        RunningEnergy { sums, start }
    }

    fn of(&self, stretch: &Range<usize>) -> f64 {
        self.sums[stretch.end - self.start] - self.sums[stretch.start - self.start]
    }
}

impl<'a> Estimator<'a> {
    fn new(
        sound: &'a Sound,
        transforms: &mut Transforms,
        begin: isize,
        end: isize,
        first: isize,
        last: isize,
    ) -> Self {
        let energies: Vec<[RunningEnergy; 2]> = sound
            .channels
            .iter()
            .map(|samples| {
                [
                    RunningEnergy::new(samples, begin, end + 1),
                    RunningEnergy::new(samples, first, last + end - begin + 1),
                ]
            })
            .collect();
        let all = |[_, others]: &[RunningEnergy; 2]| others.sums.last().copied();
        Estimator {
            sound,
            total: energies.iter().filter_map(all).sum(),
            energies,
            begin,
            end,
            first,
            products: transforms.products(sound, begin, end, first, last),
        }
    }

    /// The parts of both stretches for which there are samples in both.
    fn stretches(&self, other: isize) -> Option<(Range<usize>, Range<usize>)> {
        let nx = self.sound.axis.nx as isize;
        let shift = other - self.begin;
        let lo = self.begin.max(-shift).max(0);
        let hi = (self.end + 1).min(nx).min(nx - shift);
        (lo < hi).then(|| {
            (
                lo as usize..hi as usize,
                (lo + shift) as usize..(hi + shift) as usize,
            )
        })
    }

    /// Correlation with the stretch that starts at `other`.
    fn at(&self, other: isize) -> f64 {
        let Some((own, others)) = self.stretches(other) else {
            return 0.0;
        };
        let (mut norm1, mut norm2) = (0.0, 0.0);
        for [first, second] in &self.energies {
            norm1 += first.of(&own);
            norm2 += second.of(&others);
        }
        // Beside much louder samples, rounding errors from those would be too large for a soft stretch.
        if norm2 < 1e-5 * self.total {
            return correlate(self.sound, self.begin, self.end, other).0;
        }
        if norm1 == 0.0 || norm2 == 0.0 {
            return 0.0;
        }
        let product = match &self.products {
            Some(products) => products[(other - self.first) as usize],
            None => {
                let channels = self.sound.channels.iter();
                channels
                    .map(|c| dot(&c[own.clone()], &c[others.clone()]))
                    .sum()
            }
        };
        product / f64::sqrt(norm1 * norm2)
    }
}

/// Correlation of samples `begin..=end` with the equally long stretch that starts at `other`,
/// leaving out pairs that are partly outside the sound; also the peak of that other stretch.
fn correlate(sound: &Sound, begin: isize, end: isize, other: isize) -> (f64, f64) {
    let n = sound.axis.nx as isize;
    let lo = begin.max(begin - other).max(0);
    let hi = (end + 1).min(n).min(n + begin - other);
    if lo >= hi {
        return (0.0, 0.0);
    }
    let (mut norm1, mut norm2, mut product, mut peak) = (0.0, 0.0, 0.0, 0.0_f64);
    let shift = other - begin;
    for channel in &sound.channels {
        let a = &channel[lo as usize..hi as usize];
        let b = &channel[(lo + shift) as usize..(hi + shift) as usize];
        // Four parallel sums, so that the compiler can vectorise.
        let (mut n1, mut n2, mut p) = ([0.0; 4], [0.0; 4], [0.0; 4]);
        let mut m = [0.0_f64; 4];
        let ((a4, a_rest), (b4, b_rest)) = (a.as_chunks::<4>(), b.as_chunks::<4>());
        for (x, y) in a4.iter().zip(b4) {
            for k in 0..4 {
                n1[k] += x[k] * x[k];
                n2[k] += y[k] * y[k];
                p[k] += x[k] * y[k];
                m[k] = if y[k].abs() > m[k] { y[k].abs() } else { m[k] };
            }
        }
        for (x, y) in a_rest.iter().zip(b_rest) {
            n1[0] += x * x;
            n2[0] += y * y;
            p[0] += x * y;
            m[0] = m[0].max(y.abs());
        }
        norm1 += n1.iter().sum::<f64>();
        norm2 += n2.iter().sum::<f64>();
        product += p.iter().sum::<f64>();
        peak = m.iter().fold(peak, |a, &b| a.max(b));
    }
    if norm1 == 0.0 || norm2 == 0.0 {
        (0.0, peak)
    } else {
        (product / f64::sqrt(norm1 * norm2), peak)
    }
}

/// Eight parallel sums, two in each `Pair`.
fn dot(a: &[f64], b: &[f64]) -> f64 {
    let mut sums = [Pair::default(); 4];
    let ((a8, a_rest), (b8, b_rest)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    for (x, y) in a8.iter().zip(b8) {
        for (k, sum) in sums.iter_mut().enumerate() {
            let two = |x: &[f64; 8]| Pair::new(x[2 * k], x[2 * k + 1]);
            *sum = *sum + two(x) * two(y);
        }
    }
    let sum = (sums[0] + sums[1]) + (sums[2] + sums[3]);
    let rest: f64 = a_rest.iter().zip(b_rest).map(|(x, y)| x * y).sum();
    sum.first() + sum.second() + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimates_find_the_same_lag_as_exact_correlations() {
        let signals: [fn(usize) -> f64; 6] = [
            |i| (i as f64 * 0.05).sin() + 0.3 * (i as f64 * 0.151).sin(),
            |i| ((i * i % 7919) as f64 * 0.37).sin(),
            |_| 0.01,
            |i| {
                if i < 1000 {
                    0.0
                } else {
                    (i as f64 * 0.05).sin()
                }
            },
            |i| [1.0, -1.0, 0.5, 0.0][i % 4],
            // A loud sound after a soft one.
            |i| (i as f64 * 0.05).sin() * if i < 1000 { 1e-6 } else { 1.0 },
        ];
        let mut transforms = Transforms::default();
        for (signal, length) in signals.into_iter().flat_map(|s| [(s, 160), (s, 500)]) {
            let sound = Sound::new(8000.0, vec![(0..3000).map(signal).collect()]);
            for begin in (-50..3050).step_by(37) {
                let shortest = length * 3 / 4;
                let (end, lags) = (begin + length, begin - 5 * length / 4..=begin - shortest);
                let exact = |lag| correlate(&sound, begin, end, lag).0;
                let estimate = Estimator::new(
                    &sound,
                    &mut transforms,
                    begin,
                    end,
                    *lags.start(),
                    *lags.end(),
                );
                for lag in lags.clone() {
                    assert!((estimate.at(lag) - exact(lag)).abs() < 0.01 * UNCERTAIN);
                }
                let found = highest_maximum(lags.clone(), |lag| estimate.at(lag), UNCERTAIN);
                let truth = highest_maximum(lags, exact, 0.0);
                match (found, truth) {
                    (Highest::At(a), Highest::At(b)) => assert_eq!(a, b),
                    (Highest::At(_), _) => panic!("begin {begin}"),
                    _ => {}
                }
            }
        }
    }
}
