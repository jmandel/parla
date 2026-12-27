//! Smoothed cepstral peak prominence: `Sound_to_PowerCepstrogram.cpp`, `PowerCepstrogram.cpp`,
//! `PowerCepstrum.cpp`, `SoundFrames.cpp`, `SlopeSelector.cpp` (David Weenink, Paul Boersma).
use crate::elementary::exp;
use crate::{
    fftpack::Fftpack,
    interpolate::{improve_maximum_fast, PeakInterpolation},
    parallel::{map_ranges, JobReader},
    resample::{resample, PRECISION},
    theil::{least_squares, Median, MedianSlope, Scale},
    track::{Accumulator, Track},
    Error, Result, Sampled, Sound,
};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::VecDeque,
    f64::consts::{LN_10, TAU},
    ops::Range,
};

/// Squared cepstrum of the log power spectrum, `power[frame * quefrency.nx + bin]`.
#[derive(Debug, Clone, PartialEq)]
pub struct PowerCepstrogram {
    pub time: Sampled,
    pub quefrency: Sampled,
    pub power: Vec<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrendLine {
    Straight,
    ExponentialDecay,
}

/// How the trend line is fitted, with Praat's names. In the robust methods, the slope is a median of
/// slopes between points, and the intercept the median of what remains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrendFit {
    /// Only pairs of points that are half the range apart: Theil's incomplete method. Praat used this
    /// name for it up to 6.4.38 and does again; in between, it meant `RobustSiegel`.
    Robust,
    LeastSquares,
    /// All pairs of points: Theil's complete method, Praat's standard.
    RobustSlow,
    /// "Robust (Siegel)": the median over the points of their median slopes.
    RobustSiegel,
}

/// Praat's forms "Sound: To PowerCepstrogram" and "PowerCepstrogram: Get CPPS", with their defaults.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CppsSettings {
    /// Pitch floor of the analysis: a window has six periods of this frequency.
    pub floor: f64,
    pub time_step: f64,
    pub max_frequency: f64,
    pub pre_emphasis_from: f64,
    pub subtract_trend_before_smoothing: bool,
    /// Seconds; less than two time steps means no averaging.
    pub time_averaging: f64,
    /// Seconds; less than two quefrency steps means no averaging.
    pub quefrency_averaging: f64,
    pub peak_floor: f64,
    pub peak_ceiling: f64,
    /// Praat asks for this but does not use it for CPPS.
    pub tolerance: f64,
    /// Quefrency range of the trend line, in seconds. If `trend_from >= trend_to`, as in Praat's
    /// standard settings, the line is fitted to all quefrencies except 0.
    pub trend_from: f64,
    pub trend_to: f64,
    pub trend: TrendLine,
    pub fit: TrendFit,
    pub interpolation: PeakInterpolation,
}

impl Default for CppsSettings {
    fn default() -> Self {
        CppsSettings {
            floor: 60.0,
            time_step: 0.002,
            max_frequency: 5000.0,
            pre_emphasis_from: 50.0,
            subtract_trend_before_smoothing: true,
            time_averaging: 0.02,
            quefrency_averaging: 0.0005,
            peak_floor: 60.0,
            peak_ceiling: 330.0,
            tolerance: 0.05,
            trend_from: 0.001,
            trend_to: 0.0,
            trend: TrendLine::Straight,
            fit: TrendFit::RobustSlow,
            interpolation: PeakInterpolation::Parabolic,
        }
    }
}

/// The cepstral peak in one frame, after smoothing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CepstralPeak {
    /// Of the trend line, in dB/s, or in dB per unit of ln(s) for an exponential decay.
    pub slope: f64,
    pub intercept: f64,
    pub db: f64,
    pub quefrency: f64,
    /// Height above the trend line in dB.
    pub prominence: f64,
}

/// `Sound_to_PowerCepstrogram`.
pub fn power_cepstrogram(sound: &Sound, s: &CppsSettings) -> Result<PowerCepstrogram> {
    let plan = Plan::new(sound, s)?;
    let channels = plan.channels();
    let parts = map_ranges(plan.time.nx, 512, |frames| {
        let mut cepstra = plan.cepstra(&channels, 0);
        let mut power = Vec::with_capacity(frames.len() * plan.quefrency.nx);
        let mut frame = Vec::new();
        for i in frames {
            cepstra.power(i, &mut frame);
            power.extend_from_slice(&frame);
        }
        Ok(power)
    })?;
    Ok(PowerCepstrogram {
        time: plan.time,
        quefrency: plan.quefrency,
        power: parts.concat(),
    })
}

/// Mean over all frames, silent and voiceless ones included, of the cepstral peak prominence in the
/// smoothed cepstrogram: `PowerCepstrogram_getCPPS`.
pub fn cpps(sound: &Sound, s: &CppsSettings) -> Result<f64> {
    Ok(mean_prominence(&peaks(sound, s)?.1))
}

/// CPPS from the peaks in all frames.
pub fn mean_prominence(peaks: &[CepstralPeak]) -> f64 {
    peaks.iter().map(|p| p.prominence).sum::<f64>() / peaks.len() as f64
}

/// The peak in every frame of the smoothed cepstrogram.
pub fn peaks(sound: &Sound, s: &CppsSettings) -> Result<(Sampled, Vec<CepstralPeak>)> {
    let plan = Plan::new(sound, s)?;
    let channels = plan.channels();
    let parts = map_ranges(plan.time.nx, 512, |frames| plan.peaks(frames, &channels, 0))?;
    plan.finish(&parts)
}

/// The costly part of the analysis for a range of frames, from a job made by [`Plan::job`]: the five
/// numbers of each `CepstralPeak`, frame after frame.
pub fn compute(job: &[f64]) -> Result<Vec<f64>> {
    let mut job = JobReader(job);
    let frames = job.count()?;
    let frames = frames..frames.saturating_add(job.count()?);
    let settings = CppsSettings {
        floor: job.number()?,
        time_step: job.number()?,
        max_frequency: job.number()?,
        pre_emphasis_from: job.number()?,
        subtract_trend_before_smoothing: job.count()? == 1,
        time_averaging: job.number()?,
        quefrency_averaging: job.number()?,
        peak_floor: job.number()?,
        peak_ceiling: job.number()?,
        tolerance: job.number()?,
        trend_from: job.number()?,
        trend_to: job.number()?,
        trend: match job.count()? {
            0 => TrendLine::Straight,
            _ => TrendLine::ExponentialDecay,
        },
        fit: *[
            TrendFit::Robust,
            TrendFit::LeastSquares,
            TrendFit::RobustSlow,
            TrendFit::RobustSiegel,
        ]
        .get(job.count()?)
        .ok_or_else(JobReader::malformed)?,
        interpolation: *[
            PeakInterpolation::None,
            PeakInterpolation::Parabolic,
            PeakInterpolation::Cubic,
            PeakInterpolation::Sinc70,
            PeakInterpolation::Sinc700,
        ]
        .get(job.count()?)
        .ok_or_else(JobReader::malformed)?,
    };
    let domain = (job.number()?, job.number()?);
    let axis = Sampled {
        xmin: job.number()?,
        xmax: job.number()?,
        nx: job.count()?,
        dx: job.number()?,
        x1: job.number()?,
    };
    let channels = job.count()?;
    let plan = Plan::for_axis(axis, domain, &settings)?;
    let samples = plan.samples(&frames);
    let expected = samples.len().saturating_mul(channels);
    if frames.end > plan.time.nx || channels == 0 || job.0.len() != expected {
        return Err(JobReader::malformed());
    }
    if samples.is_empty() {
        return Ok(Vec::new());
    }
    let channels: Vec<&[f64]> = job.0.chunks(samples.len()).collect();
    plan.peaks(frames, &channels, samples.start)
}

/// What the analysis of a recording has in common for all frames.
pub struct Plan {
    /// Axes of the whole recording.
    pub time: Sampled,
    pub quefrency: Sampled,
    settings: CppsSettings,
    /// Length of the window in seconds and in samples.
    window_length: f64,
    window_size: usize,
    /// The recording after resampling and pre-emphasis. In `compute`, `channels` is empty.
    input: Sound,
}

impl Plan {
    pub fn new(sound: &Sound, s: &CppsSettings) -> Result<Self> {
        let input = match Self::sample_rate(sound, s)? {
            Some(rate) => resample(sound, rate, PRECISION)?,
            None => sound.clone(),
        };
        Self::from_resampled(input, s)
    }

    /// The rate to which the recording has to be resampled, unless it has that already.
    pub(crate) fn sample_rate(sound: &Sound, s: &CppsSettings) -> Result<Option<f64>> {
        let domain = (sound.axis.xmin, sound.axis.xmax);
        // Before resampling, because this refuses unusable settings and recordings that are too short.
        let sample_rate = 2.0 * s.max_frequency;
        let resampled = Sampled {
            nx: ((sound.axis.duration() * sample_rate).ceil() as usize).saturating_add(1),
            dx: 1.0 / sample_rate,
            ..sound.axis
        };
        Self::for_axis(resampled, domain, s)?;
        if s.time_step < sound.axis.dx {
            return Err(Error::Setting(
                "The time step must not be shorter than one sample.".into(),
            ));
        }
        sound
            .axis
            .short_term_frames(window_length(s), s.time_step)?;

        let nyquist = 0.5 / sound.axis.dx;
        let own_rate = (s.max_frequency / nyquist - 1.0).abs() < 1e-12;
        Ok((!own_rate).then_some(sample_rate))
    }

    /// As `new`, from the recording at the rate that `sample_rate` says.
    pub(crate) fn from_resampled(mut input: Sound, s: &CppsSettings) -> Result<Self> {
        let domain = (input.axis.xmin, input.axis.xmax);
        let emphasis = exp(-TAU * s.pre_emphasis_from * input.axis.dx);
        for channel in &mut input.channels {
            let mut previous = 0.0;
            for x in channel {
                (previous, *x) = (*x, *x - emphasis * previous);
            }
        }
        let mut plan = Self::for_axis(input.axis, domain, s)?;
        plan.input = input;
        Ok(plan)
    }

    /// All but the samples. `axis` is that of the resampled recording, `domain` its time range.
    fn for_axis(axis: Sampled, domain: (f64, f64), s: &CppsSettings) -> Result<Self> {
        for (value, name) in [
            (s.floor, "pitch floor"),
            (s.time_step, "time step"),
            (s.max_frequency, "maximum frequency"),
            (s.pre_emphasis_from, "pre-emphasis frequency"),
        ] {
            if !(value > 0.0 && value.is_finite()) {
                return Err(Error::Setting(format!("The {name} must be above 0.")));
            }
        }
        if !(s.peak_floor > 0.0 && s.peak_floor < s.peak_ceiling && s.peak_ceiling.is_finite()) {
            return Err(Error::Setting(
                "The peak search needs a pitch floor above 0 Hz and below its ceiling.".into(),
            ));
        }
        if !(axis.dx > 0.0 && axis.x1.is_finite()) {
            return Err(JobReader::malformed());
        }
        if s.time_step < axis.dx {
            return Err(Error::Setting(
                "The time step must not be shorter than one sample.".into(),
            ));
        }
        let window_length = window_length(s);
        let window_size = (window_length / axis.dx + 0.5).floor() as usize;
        if window_size > 2 << Scale::INDEX_BITS {
            return Err(Error::Setting("The pitch floor is too low.".into()));
        }
        let n = window_size.next_power_of_two().max(2);
        let longest = 0.5 * n as f64 / (2.0 * s.max_frequency);
        let quefrency = Sampled {
            xmin: 0.0,
            xmax: longest,
            nx: n / 2 + 1,
            dx: longest / (n / 2) as f64,
            x1: 0.0,
        };
        Trend::new(&quefrency, s)?;
        let time = axis.short_term_frames(window_length, s.time_step)?;
        Ok(Plan {
            time: Sampled {
                xmin: domain.0,
                xmax: domain.1,
                ..time
            },
            quefrency,
            settings: *s,
            window_length,
            window_size,
            input: Sound {
                axis,
                channels: Vec::new(),
            },
        })
    }

    /// Everything that [`compute`] needs for these frames.
    pub fn job(&self, frames: Range<usize>) -> Result<Vec<f64>> {
        if frames.start > frames.end || frames.end > self.time.nx {
            return Err(Error::Setting(format!(
                "The recording has only {} frames.",
                self.time.nx
            )));
        }
        let (s, axis) = (&self.settings, &self.input.axis);
        let mut job = vec![
            frames.start as f64,
            frames.len() as f64,
            s.floor,
            s.time_step,
            s.max_frequency,
            s.pre_emphasis_from,
            f64::from(u8::from(s.subtract_trend_before_smoothing)),
            s.time_averaging,
            s.quefrency_averaging,
            s.peak_floor,
            s.peak_ceiling,
            s.tolerance,
            s.trend_from,
            s.trend_to,
            f64::from(u8::from(s.trend == TrendLine::ExponentialDecay)),
            f64::from(s.fit as u8),
            f64::from(s.interpolation as u8),
            self.time.xmin,
            self.time.xmax,
            axis.xmin,
            axis.xmax,
            axis.nx as f64,
            axis.dx,
            axis.x1,
            self.input.channels.len() as f64,
        ];
        let samples = self.samples(&frames);
        for channel in &self.input.channels {
            job.extend_from_slice(&channel[samples.clone()]);
        }
        Ok(job)
    }

    /// The peaks in all frames, from the parts that [`compute`] gave, in order of time.
    pub fn finish(&self, parts: &[Vec<f64>]) -> Result<(Sampled, Vec<CepstralPeak>)> {
        let peaks: Vec<CepstralPeak> = parts
            .iter()
            .flat_map(|part| part.as_chunks().0)
            .map(
                |&[slope, intercept, db, quefrency, prominence]| CepstralPeak {
                    slope,
                    intercept,
                    db,
                    quefrency,
                    prominence,
                },
            )
            .collect();
        if peaks.len() != self.time.nx {
            return Err(JobReader::malformed());
        }
        Ok((self.time, peaks))
    }

    fn channels(&self) -> Vec<&[f64]> {
        self.input.channels.iter().map(Vec::as_slice).collect()
    }

    /// The samples that these frames depend on, with those they are averaged with.
    fn samples(&self, frames: &Range<usize>) -> Range<usize> {
        if frames.is_empty() || frames.end > self.time.nx {
            return 0..0;
        }
        let averaging = Averaging::new(&self.time, self.settings.time_averaging);
        let last = averaging.window(frames.end - 1);
        let first = self.first_sample(averaging.window(frames.start).first);
        let end =
            self.first_sample(last.first + last.weights.len() - 1) + self.window_size as isize;
        let clip = |i: isize| i.clamp(0, self.input.axis.nx as isize) as usize;
        clip(first)..clip(end)
    }

    /// First sample of the window of a frame. By rounding, it may lie just outside the recording.
    fn first_sample(&self, frame: usize) -> isize {
        let start = self.time.x(frame) - 0.5 * self.window_length;
        self.input.axis.nearest_index(start)
    }

    fn cepstra<'a>(&'a self, channels: &'a [&'a [f64]], offset: usize) -> Cepstra<'a> {
        let fft_size = 2 * (self.quefrency.nx - 1);
        Cepstra {
            plan: self,
            channels,
            offset,
            window: gaussian_window(self.window_size),
            fft_size,
            fft: Fftpack::new(fft_size),
            buffer: Vec::new(),
        }
    }

    /// `channels` hold the samples of the recording from number `offset` on.
    fn peaks(&self, frames: Range<usize>, channels: &[&[f64]], offset: usize) -> Result<Vec<f64>> {
        let s = &self.settings;
        let mut cepstra = self.cepstra(channels, offset);
        let mut trend_before = Trend::new(&self.quefrency, s)?;
        let mut trend = Trend::new(&self.quefrency, s)?;
        let over_time = Averaging::new(&self.time, s.time_averaging);
        let over_quefrency = Smoother::new(&self.quefrency, s.quefrency_averaging);

        // Only the frames within the averaging window are kept.
        let mut recent: VecDeque<Vec<f64>> = VecDeque::new();
        let mut spare = Vec::new();
        let mut next = over_time.window(frames.start).first;
        let (mut db, mut averaged, mut smooth) = (Vec::new(), Vec::new(), Vec::new());
        let mut result = Vec::with_capacity(5 * frames.len());
        for i in frames {
            let window = over_time.window(i);
            while next < window.first + window.weights.len() {
                let mut frame = std::mem::take(&mut spare);
                cepstra.power(next, &mut frame);
                if s.subtract_trend_before_smoothing {
                    decibels(&frame, &mut db);
                    trend_before.fit(&db);
                    trend_before.subtract(&mut frame);
                }
                recent.push_back(frame);
                next += 1;
            }
            while next - recent.len() < window.first {
                spare = recent.pop_front().unwrap_or_default();
            }
            let frames: Vec<&[f64]> = recent.iter().map(Vec::as_slice).collect();
            averaged.clear();
            averaged.resize(self.quefrency.nx, 0.0);
            weighted_mean(&mut averaged, &frames, &window.weights, window.total);
            over_quefrency.smooth(&averaged, &mut smooth);
            decibels(&smooth, &mut db);
            trend.fit(&db);
            let range = (1.0 / s.peak_ceiling, 1.0 / s.peak_floor);
            let (peak, at) = highest_peak(&self.quefrency, &db, range, s.interpolation);
            let prominence = peak - trend.at(at);
            result.extend([trend.slope, trend.intercept, peak, at, prominence]);
        }
        Ok(result)
    }
}

/// Mean of curves of the length of `mean`, which starts as zeros. Taking four curves at a time saves
/// reading and writing the sums; the order of the additions is the same.
fn weighted_mean(mean: &mut [f64], curves: &[&[f64]], weights: &[f64], total: f64) {
    let (curves, last_curves) = curves[..weights.len()].as_chunks::<4>();
    let (weights, last_weights) = weights.as_chunks::<4>();
    for ([a, b, c, d], w) in curves.iter().zip(weights) {
        for ((((m, a), b), c), d) in mean.iter_mut().zip(*a).zip(*b).zip(*c).zip(*d) {
            *m = *m + w[0] * a + w[1] * b + w[2] * c + w[3] * d;
        }
    }
    for (curve, w) in last_curves.iter().zip(last_weights) {
        for (m, x) in mean.iter_mut().zip(*curve) {
            *m += w * x;
        }
    }
    mean.iter_mut().for_each(|m| *m /= total);
}

/// Three periods, doubled because the window is Gaussian.
fn window_length(s: &CppsSettings) -> f64 {
    2.0 * (3.0 / s.floor)
}

/// `10 log10 (power + 1e-30)`
fn decibels(power: &[f64], db: &mut Vec<f64>) {
    db.clear();
    db.extend(power.iter().map(|x| (10.0 / LN_10) * ln(x + 1e-30)));
}

/// Natural logarithm of a normal positive number, within one unit in the last place. A third of the
/// time went to logarithms; this one has no branches, tables or calls.
///
/// The method and constants are those of FreeBSD's e_log.c, Copyright (C) 1993 by Sun Microsystems, Inc.:
/// "Developed at SunPro, a Sun Microsystems, Inc. business. Permission to use, copy, modify, and
/// distribute this software is freely granted, provided that this notice is preserved."
#[inline]
fn ln(x: f64) -> f64 {
    const ROOT_HALF: u64 = 0x3FE6_A09E_667F_3BCD;
    const ONE: u64 = 0x3FF0_0000_0000_0000;
    const TWO_52: u64 = 0x4330_0000_0000_0000;
    // x = m * 2^k, with m between sqrt (1/2) and sqrt (2).
    let bits = x.to_bits().wrapping_add(ONE - ROOT_HALF);
    let k = f64::from_bits(TWO_52 | bits >> 52) - (4503599627370496.0 + 1023.0);
    let m = f64::from_bits((bits & 0x000F_FFFF_FFFF_FFFF) + ROOT_HALF);
    let f = m - 1.0;
    let s = f / (2.0 + f);
    let z = s * s;
    let w = z * z;
    let odd = w * (0.3999999999940942 + w * (0.22222198432149784 + w * 0.15313837699209373));
    let even = z
        * (0.6666666666666735
            + w * (0.2857142874366239 + w * (0.1818357216161805 + w * 0.14798198605116586)));
    let half_square = 0.5 * f * f;
    let low = s * (half_square + odd + even) + k * 1.9082149292705877e-10;
    // Not a number for infinity and for what is not a number.
    k * 0.6931471803691238 - ((half_square - low) - f) + x * 0.0
}

/// Computes one frame at a time.
struct Cepstra<'a> {
    plan: &'a Plan,
    /// The samples from number `offset` on.
    channels: &'a [&'a [f64]],
    offset: usize,
    window: Vec<f64>,
    fft_size: usize,
    /// The logarithm magnifies rounding errors in digital silence beside sound, so this has to be
    /// Praat's own transform.
    fft: Fftpack,
    buffer: Vec<f64>,
}

impl Cepstra<'_> {
    fn power(&mut self, frame: usize, power: &mut Vec<f64>) {
        let dx = self.plan.input.axis.dx;
        let start = self.plan.first_sample(frame) - self.offset as isize;
        // The window reaches beyond the recording by one sample at most, but settings may be odd.
        let silent = start.min(0).unsigned_abs().min(self.window.len());
        let last = self.fft_size / 2;
        power.clear();
        power.resize(last + 1, 0.0);
        for channel in self.channels {
            self.buffer.clear();
            self.buffer.resize(silent, 0.0);
            let from = (start.max(0) as usize).min(channel.len());
            let samples = &channel[from..];
            let count = samples.len().min(self.window.len() - silent);
            self.buffer.extend_from_slice(&samples[..count]);
            self.buffer.resize(self.window.len(), 0.0);
            let mean = precise_sum(&self.buffer) / self.buffer.len() as f64;
            for (x, w) in self.buffer.iter_mut().zip(&self.window) {
                *x = (*x - mean) * w;
            }
            self.buffer.resize(self.fft_size, 0.0);
            self.fft.forward(&mut self.buffer);
            power[0] += self.buffer[0] * self.buffer[0];
            let bins = self.buffer[1..].as_chunks().0;
            for (sum, [re, im]) in power[1..last].iter_mut().zip(bins) {
                *sum += re * re + im * im;
            }
            power[last] += self.buffer[self.fft_size - 1] * self.buffer[self.fft_size - 1];
        }
        let scale = 2.0 * dx * dx / self.channels.len() as f64;
        for x in power.iter_mut() {
            *x = ln(*x * scale + 1e-300);
        }
        self.buffer[0] = power[0];
        let bins = self.buffer[1..].as_chunks_mut().0;
        for (bin, &level) in bins.iter_mut().zip(&power[1..last]) {
            *bin = [level, 0.0];
        }
        self.buffer[self.fft_size - 1] = power[last];
        self.fft.backward(&mut self.buffer);
        let scale = 1.0 / (dx * self.fft_size as f64);
        for (y, x) in power.iter_mut().zip(&self.buffer) {
            *y = (x * scale) * (x * scale);
        }
    }
}

/// Four compensated sums (Knuth's), which the processor can do at the same time.
fn precise_sum(values: &[f64]) -> f64 {
    let (mut sums, mut lost) = ([0.0; 4], [0.0; 4]);
    let (chunks, rest) = values.as_chunks::<4>();
    for chunk in chunks {
        for i in 0..4 {
            let sum = sums[i] + chunk[i];
            let added = sum - sums[i];
            lost[i] += (sums[i] - (sum - added)) + (chunk[i] - added);
            sums[i] = sum;
        }
    }
    let all: Accumulator = sums.iter().chain(rest).chain(&lost).copied().collect();
    all.value()
}

/// Praat's "Gaussian2": zero at the edges.
fn gaussian_window(size: usize) -> Vec<f64> {
    let edge = exp(-12.0);
    let scale = 1.0 / (1.0 - edge);
    let middle = 0.5 * (size + 1) as f64;
    (1..=size)
        .map(|i| {
            let phase = (i as f64 - middle) / size as f64;
            (exp(-48.0 * phase * phase) - edge) * scale
        })
        .collect()
}

/// Which samples count, and how much, in the mean of an interpolated curve over a range.
struct Window<'a> {
    first: usize,
    weights: Cow<'a, [f64]>,
    /// Sum of the weights: 1 but for rounding. Dividing by it makes the mean of equal values exact.
    total: f64,
}

impl Window<'_> {
    /// Around sample `i`, `half` to either side, which is less than `reach` steps.
    fn new(axis: &Sampled, i: usize, half: f64, reach: usize) -> Self {
        let first = i.saturating_sub(reach);
        let end = (i + reach + 1).min(axis.nx);
        let weight = |k: usize| {
            let value = |j| Some(f64::from(u8::from(j == k)));
            let track = Track { axis, value };
            let mean = track.mean(axis.x(i) - half, axis.x(i) + half, true);
            mean.unwrap_or(0.0)
        };
        // All samples but the outermost three at either side count for a whole step.
        let whole = (first + 3..end.saturating_sub(3)).next().map(weight);
        let weights: Vec<f64> = (first..end)
            .map(|k| match whole {
                Some(whole) if k >= first + 3 && k + 3 < end => whole,
                _ => weight(k),
            })
            .collect();
        // The outermost usually have no weight.
        let used = |w: &f64| w.abs() > 1e-15;
        let begin = weights.iter().position(used).unwrap_or(0);
        let end = weights
            .iter()
            .rposition(used)
            .map_or(weights.len(), |i| i + 1);
        let weights = weights[begin..end].to_vec();
        Window {
            first: first + begin,
            total: weights.iter().sum(),
            weights: weights.into(),
        }
    }
}

/// Averaging windows around the samples of an axis.
struct Averaging {
    axis: Sampled,
    half: f64,
    /// A window reaches less than this number of steps to either side.
    reach: usize,
    /// The weights in all windows that do not touch an edge, and their sum.
    weights: Vec<f64>,
    total: f64,
    /// Number of samples before the middle one that have a weight.
    before: usize,
}

impl Averaging {
    fn new(axis: &Sampled, width: f64) -> Self {
        let mut averaging = Averaging {
            axis: *axis,
            half: 0.5 * width,
            reach: 0,
            weights: vec![1.0],
            total: 1.0,
            before: 0,
        };
        // Praat does not average over less than two steps.
        if (width / axis.dx).floor() > 1.0 {
            // The curve beyond the outermost samples in the window depends on one more sample.
            let reach = (averaging.half / axis.dx).ceil().min(axis.nx as f64) as usize + 1;
            let long = Sampled {
                xmin: -axis.dx,
                xmax: (2 * reach + 1) as f64 * axis.dx,
                nx: 2 * reach + 1,
                dx: axis.dx,
                x1: 0.0,
            };
            let window = Window::new(&long, reach, averaging.half, reach);
            averaging.before = reach - window.first;
            averaging.total = window.total;
            averaging.weights = window.weights.into_owned();
            averaging.reach = reach;
        }
        averaging
    }

    /// The samples whose windows do not touch an edge.
    fn inner(&self) -> Range<usize> {
        let end = self.axis.nx.saturating_sub(self.reach);
        self.reach.min(end)..end
    }

    fn window(&self, i: usize) -> Window<'_> {
        if !self.inner().contains(&i) {
            return Window::new(&self.axis, i, self.half, self.reach);
        }
        Window {
            first: i - self.before,
            weights: self.weights.as_slice().into(),
            total: self.total,
        }
    }
}

/// Averaging of whole curves.
struct Smoother {
    averaging: Averaging,
    /// The windows that touch an edge.
    edges: Vec<(usize, Window<'static>)>,
}

impl Smoother {
    fn new(axis: &Sampled, width: f64) -> Self {
        let averaging = Averaging::new(axis, width);
        let inner = averaging.inner();
        let edge = |i| {
            let (half, reach) = (averaging.half, averaging.reach);
            (i, Window::new(axis, i, half, reach))
        };
        let edges = (0..inner.start)
            .chain(inner.end..axis.nx)
            .map(edge)
            .collect();
        Smoother { averaging, edges }
    }

    fn smooth(&self, values: &[f64], smooth: &mut Vec<f64>) {
        smooth.clear();
        smooth.resize(values.len(), 0.0);
        let Averaging { before, total, .. } = self.averaging;
        let inner = self.averaging.inner();
        if !inner.is_empty() {
            let weights = &self.averaging.weights;
            let shifted = (0..weights.len()).map(|k| &values[inner.start - before + k..]);
            let shifted: Vec<&[f64]> = shifted.map(|part| &part[..inner.len()]).collect();
            weighted_mean(&mut smooth[inner], &shifted, weights, total);
        }
        for (i, window) in &self.edges {
            let part = values[window.first..].iter();
            let sum: f64 = part.zip(window.weights.iter()).map(|(x, w)| w * x).sum();
            smooth[*i] = sum / window.total;
        }
    }
}

/// A line fitted to part of a cepstrum in dB.
struct Trend {
    kind: TrendLine,
    fit: TrendFit,
    first: usize,
    /// Quefrency or its logarithm, for all quefrencies.
    all: Vec<f64>,
    /// Between quefrencies.
    step: f64,
    slope: f64,
    intercept: f64,
    median: MedianSlope,
}

impl Trend {
    fn new(quefrency: &Sampled, s: &CppsSettings) -> Result<Self> {
        let (from, to) = if s.trend_from >= s.trend_to {
            (quefrency.xmin, quefrency.xmax)
        } else {
            (s.trend_from, s.trend_to)
        };
        if !(from >= quefrency.xmin && to <= quefrency.xmax) {
            return Err(Error::Setting(format!(
                "The trend line must lie between 0 and {} s, the longest quefrency.",
                quefrency.xmax
            )));
        }
        // The logarithm of 0 is undefined; Praat never uses this point.
        let range = quefrency.window(from, to);
        let range = range.start.max(1)..range.end;
        if range.len() <= 2 {
            return Err(Error::Setting(
                "The quefrency range of the trend line is too short.".into(),
            ));
        }
        let abscissa = |q: f64| match s.trend {
            TrendLine::Straight => q,
            TrendLine::ExponentialDecay => q.ln(),
        };
        let mut all: Vec<f64> = (0..quefrency.nx)
            .map(|i| abscissa(i as f64 * quefrency.dx))
            .collect();
        if s.trend == TrendLine::ExponentialDecay {
            all[0] = abscissa(0.5 * quefrency.dx);
        }
        Ok(Trend {
            kind: s.trend,
            fit: s.fit,
            first: range.start,
            all,
            step: quefrency.dx,
            slope: 0.0,
            intercept: 0.0,
            median: MedianSlope::new(range.map(|i| abscissa(quefrency.x(i))).collect()),
        })
    }

    fn fit(&mut self, db: &[f64]) {
        let y = &db[self.first..self.first + self.median.x.len()];
        let mut median = |which| self.median.fit(y, which);
        (self.slope, self.intercept) = match self.fit {
            TrendFit::Robust => median(Median::HalfRange),
            TrendFit::LeastSquares => least_squares(&self.median.x, y),
            TrendFit::RobustSlow => median(Median::AllPairs),
            TrendFit::RobustSiegel => median(Median::OfMedians),
        };
    }

    fn at(&self, quefrency: f64) -> f64 {
        let x = match self.kind {
            TrendLine::Straight => quefrency,
            TrendLine::ExponentialDecay => quefrency.ln(),
        };
        self.slope * x + self.intercept
    }

    /// Makes the power relative to the trend; what lies below the trend becomes 1, or 0 dB.
    fn subtract(&self, power: &mut [f64]) {
        let trend = |x: f64| (-(self.slope * x + self.intercept) * (LN_10 / 10.0)).exp();
        match self.kind {
            TrendLine::Straight => {
                // The factors for equal steps form a geometric series. Starting anew after each few
                // keeps it exact.
                let ratio = (-self.slope * self.step * (LN_10 / 10.0)).exp();
                let mut steps = [1.0; 16];
                for i in 1..16 {
                    steps[i] = steps[i - 1] * ratio;
                }
                for (part, x) in power.chunks_mut(16).zip(self.all.iter().step_by(16)) {
                    let start = trend(*x);
                    for (p, step) in part.iter_mut().zip(steps) {
                        let relative = (*p + 1e-30) * (start * step);
                        *p = if relative > 1.0 { relative } else { 1.0 };
                    }
                }
            }
            TrendLine::ExponentialDecay => {
                for (p, &x) in power.iter_mut().zip(&self.all) {
                    *p = ((*p + 1e-30) * trend(x)).max(1.0);
                }
            }
        }
    }
}

/// Height and quefrency of the highest peak between two quefrencies:
/// `structPowerCepstrumWorkspace :: getPeakAndPosition`.
#[doc(hidden)]
pub fn highest_peak(
    axis: &Sampled,
    db: &[f64],
    range: (f64, f64),
    interpolation: PeakInterpolation,
) -> (f64, f64) {
    // Both searches meet mostly the same peaks.
    let mut known: Vec<(usize, (f64, f64))> = Vec::new();
    let mut improve = |i: usize| {
        if let Some((_, peak)) = known.iter().find(|(k, _)| *k == i) {
            return *peak;
        }
        let peak = improve_maximum_fast(db, i, interpolation).unwrap_or((i as f64, db[i]));
        known.push((i, peak));
        peak
    };
    let (peak, at) = first_highest(axis, db, range, &mut improve, interpolation, false);
    let (_, at_reverse) = first_highest(axis, db, range, &mut improve, interpolation, true);
    // If two nearby points are equally high, take the middle.
    let index = (axis.index(at) + 1.0) as isize - 1;
    let reverse = (axis.index(at_reverse) + 1.0) as isize - 1;
    if index != reverse && reverse - index <= 5 {
        let height = usize::try_from(index).ok().and_then(|i| db.get(i));
        let middle = axis.x1 + 0.5 * (index + reverse) as f64 * axis.dx;
        return (height.copied().unwrap_or(peak), middle);
    }
    (peak, at)
}

/// The first of the highest peaks, coming from either side; `improve` gives the position and height of a peak:
/// `Vector_getMaximumAndX_twoSideApproach`.
fn first_highest(
    axis: &Sampled,
    db: &[f64],
    (from, to): (f64, f64),
    improve: &mut impl FnMut(usize) -> (f64, f64),
    interpolation: PeakInterpolation,
    reverse: bool,
) -> (f64, f64) {
    let range = axis.window(from, to);
    if range.is_empty() {
        // Too narrow to contain a sample: take the higher end.
        let value = |q| {
            Track {
                axis,
                value: |i| Some(db[i]),
            }
            .value_at(q, interpolation != PeakInterpolation::None)
        };
        let (l, r) = (
            value(from).unwrap_or(f64::NAN),
            value(to).unwrap_or(f64::NAN),
        );
        return if l > r {
            (l, from)
        } else if r > l {
            (r, to)
        } else {
            (l.max(r), 0.5 * (from + to))
        };
    }
    let last = range.end - 1;
    let (mut highest, mut position) = (db[range.start], range.start as f64);
    if db[last] > highest {
        (highest, position) = (db[last], last as f64);
    }
    let inner = range.start.max(1)..range.end.min(axis.nx - 1);
    let mut consider = |i: usize| {
        let (l, m, r) = (db[i - 1], db[i], db[i + 1]);
        let (before, after) = if reverse { (r, l) } else { (l, r) };
        // Praat treats values that differ by a rounding error as equal.
        let excess = |a: f64, b: f64| {
            if a == 0.0 || b == 0.0 {
                a - b
            } else {
                (a - b) / a.abs()
            }
        };
        if excess(m, before) > 1e-12 && excess(m, after) > -1e-12 {
            let (at, height) = improve(i);
            if height > highest {
                (highest, position) = (height, at);
            }
        }
    };
    if reverse {
        inner.rev().for_each(&mut consider);
    } else {
        inner.for_each(&mut consider);
    }
    (highest, (axis.x1 + position * axis.dx).clamp(from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logarithm_agrees_with_the_standard_library() {
        let mut x = 1e-300;
        while x < 1e300 {
            let error = (ln(x) - f64::ln(x)).abs() / f64::ln(x).abs();
            assert!(error < 3e-16, "{x}: {error}");
            x *= 1.0123;
        }
        assert_eq!(ln(1.0), 0.0);
        assert!(ln(f64::NAN).is_nan() && ln(f64::INFINITY).is_nan());
    }

    #[test]
    fn unusable_settings_are_refused() {
        let sound = Sound::new(16000.0, vec![vec![0.1; 8000]]);
        let good = CppsSettings::default();
        assert!(cpps(&sound, &good).is_ok());
        for bad in [
            CppsSettings { floor: 0.0, ..good },
            CppsSettings { floor: 5.0, ..good },
            CppsSettings {
                time_step: 0.0,
                ..good
            },
            CppsSettings {
                max_frequency: f64::NAN,
                ..good
            },
            CppsSettings {
                pre_emphasis_from: -1.0,
                ..good
            },
            CppsSettings {
                peak_floor: 400.0,
                ..good
            },
            CppsSettings {
                trend_from: 0.01,
                trend_to: 1.0,
                ..good
            },
            CppsSettings {
                trend_from: 0.01,
                trend_to: 0.0101,
                ..good
            },
        ] {
            assert!(cpps(&sound, &bad).is_err(), "{bad:?}");
        }
        assert!(cpps(&Sound::new(16000.0, vec![vec![]]), &good).is_err());
        assert!(cpps(&Sound::new(16000.0, vec![vec![0.1; 1000]]), &good).is_err());
    }
}
