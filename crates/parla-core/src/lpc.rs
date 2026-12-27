//! Linear prediction: LPC/Sound_and_LPC.cpp and LPC/LPC_and_Formant.cpp, by David Weenink. The five methods are in
//! `methods.rs` and `robust.rs`.
use crate::{
    formant::{formants_from_roots, Formant, FormantFrame, RobustSettings, MAX_FRAMES, MAX_VALUES},
    parallel::{map_ranges, JobReader},
    resample::{resample, PRECISION},
    roots::RootFinder,
    Error, Result, Sampled, Sound,
};
pub use slice::{Damping, SliceSettings, VocalTract, TRACT_LENGTH};

pub(crate) use frames::Windows;
pub(crate) use robust::erfc;
use robust::Refiner;
use serde::{Deserialize, Serialize};
use std::ops::Range;

mod filter;
mod frames;
mod methods;
mod robust;
mod slice;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LpcMethod {
    Autocorrelation,
    Covariance,
    Burg,
    Marple,
    Robust,
}

/// Praat's "To LPC" forms.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LpcSettings {
    pub method: LpcMethod,
    pub order: usize,
    /// Effective length; the Gaussian window itself is twice as long.
    pub window_length: f64,
    pub time_step: f64,
    pub pre_emphasis_from: f64,
    /// The recording is resampled to twice this first, as Praat's manual advises. `None` = it is taken as it is.
    pub max_frequency: Option<f64>,
    /// For Marple's method.
    pub tolerance1: f64,
    pub tolerance2: f64,
    pub robust: RobustSettings,
}

impl Default for LpcSettings {
    fn default() -> Self {
        LpcSettings {
            method: LpcMethod::Burg,
            order: 10,
            window_length: 0.025,
            time_step: 0.005,
            pre_emphasis_from: 50.0,
            max_frequency: Some(5500.0),
            tolerance1: 1e-6,
            tolerance2: 1e-6,
            robust: RobustSettings::default(),
        }
    }
}

/// For higher orders Praat's own results for the robust method come from other code (LAPACK's for large matrices),
/// and it finds no formants.
const MAX_ORDER: usize = 99;

/// Frames done by a thread at a time.
const FRAMES_PER_PIECE: usize = 64;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LpcFrame {
    /// Energy of the prediction error.
    pub gain: f64,
    /// Each sample is predicted as minus the sum of coefficient `k` (from 0) times the sample `k + 1` earlier.
    /// Usually `Lpc::order` of them, but none in silence.
    pub coefficients: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lpc {
    pub axis: Sampled,
    /// Of the sound that was analysed, after resampling.
    pub sampling_period: f64,
    /// The most coefficients that a frame can have.
    pub order: usize,
    pub frames: Vec<LpcFrame>,
}

pub fn analyse(sound: &Sound, settings: &LpcSettings) -> Result<Lpc> {
    let plan = Plan::new(sound, settings)?;
    let parts = map_ranges(plan.axis.nx, FRAMES_PER_PIECE, |range| {
        compute(&plan.job(range)?)
    })?;
    plan.finish(&parts)
}

/// The sound that is analysed, but before pre-emphasis: for [`Lpc::filter_inverse`].
pub fn resampled(sound: &Sound, settings: &LpcSettings) -> Result<Sound> {
    settings.check()?;
    if sound.axis.nx == 0 || sound.channels.is_empty() {
        return Err(Error::Analysis("The recording is empty.".into()));
    }
    match settings.max_frequency {
        Some(highest) => resample(sound, 2.0 * highest, PRECISION),
        None => Ok(sound.clone()),
    }
}

/// The costly part of the analysis for a range of frames, from a job made by [`Plan::job`]. For each frame
/// `2 + order` numbers: the gain, the number of coefficients, and the coefficients, followed by zeroes.
pub fn compute(job: &[f64]) -> Result<Vec<f64>> {
    let job = Job::read(job)?;
    let mut values = Vec::with_capacity(job.range.len() * (2 + job.order));
    let mut analyser = Analyser::new(&job);
    for i in job.range.clone() {
        let frame = analyser.frame(i);
        let n = frame.coefficients.len();
        values.extend([frame.gain, n as f64]);
        values.extend(frame.coefficients);
        values.resize(values.len() + job.order - n, 0.0);
    }
    Ok(values)
}

/// As `compute`, but for each frame the values that `formant::compute` gives.
pub(crate) fn compute_formants(job: &[f64], margin: f64) -> Result<Vec<f64>> {
    let job = Job::read(job)?;
    let nyquist = 0.5 / job.windows.samples_axis.dx;
    let mut roots = RootFinder::default();
    let mut values = Vec::new();
    let mut analyser = Analyser::new(&job);
    for i in job.range.clone() {
        let frame = analyser.frame(i).formants(nyquist, margin, &mut roots);
        frame.write(most_formants(job.order, margin), &mut values);
    }
    Ok(values)
}

/// Without a margin, real roots count as formants at 0 or the highest frequency.
pub(crate) fn most_formants(order: usize, margin: f64) -> usize {
    if margin == 0.0 {
        order
    } else {
        order.div_ceil(2)
    }
}

/// What the analysis of a recording has in common for all frames.
pub struct Plan {
    /// Of all frames.
    pub axis: Sampled,
    sound: Sound,
    /// What the robust method uses for its second step; `None` = `sound`.
    refined_on: Option<Sound>,
    settings: LpcSettings,
}

impl Plan {
    pub fn new(sound: &Sound, settings: &LpcSettings) -> Result<Plan> {
        let mut sound = resampled(sound, settings)?;
        if settings.pre_emphasis_from > 0.0 {
            sound.pre_emphasise(settings.pre_emphasis_from);
        }
        let window = 2.0 * settings.window_length;
        if sound.axis.duration() / settings.time_step > MAX_FRAMES {
            return Err(Error::Setting("The time step is too small.".into()));
        }
        let axis = sound.axis.short_term_frames(window, settings.time_step)?;
        Plan::prepared(sound, None, axis, settings)
    }

    /// For a sound that is already resampled and pre-emphasised, with these frames. Of `settings`, only `method`,
    /// `order`, `window_length` and what belongs to the method count.
    pub(crate) fn prepared(
        sound: Sound,
        refined_on: Option<Sound>,
        axis: Sampled,
        settings: &LpcSettings,
    ) -> Result<Plan> {
        settings.check()?;
        let samples = (2.0 * settings.window_length / sound.axis.dx).floor();
        if samples <= settings.order as f64 {
            return Err(Error::Setting(format!(
                "The window is too short: {} coefficients need more than {0} samples, but it has only {samples}.",
                settings.order
            )));
        }
        if samples > sound.axis.nx as f64 + 1.0 {
            return Err(Error::Analysis(
                "The recording is shorter than the window.".into(),
            ));
        }
        Ok(Plan {
            axis,
            sound,
            refined_on,
            settings: *settings,
        })
    }

    pub(crate) fn order(&self) -> usize {
        self.settings.order
    }

    pub(crate) fn sampling_period(&self) -> f64 {
        self.sound.axis.dx
    }

    fn windows(&self) -> Windows {
        Windows::new(
            self.axis,
            self.sound.axis,
            2.0 * self.settings.window_length,
        )
    }

    /// Everything that [`compute`] needs for these frames.
    pub fn job(&self, range: Range<usize>) -> Result<Vec<f64>> {
        if range.start > range.end || range.end > self.axis.nx {
            return Err(Error::Setting(format!(
                "The recording has only {} frames.",
                self.axis.nx
            )));
        }
        let samples = self.windows().needed(range.clone());
        let mut job = vec![range.start as f64, range.end as f64];
        for axis in [&self.axis, &self.sound.axis] {
            job.extend([axis.nx as f64, axis.x1, axis.dx]);
        }
        let LpcSettings {
            method,
            order,
            window_length,
            tolerance1,
            tolerance2,
            robust,
            ..
        } = self.settings;
        let sounds = [Some(&self.sound), self.refined_on.as_ref()];
        job.extend([
            2.0 * window_length,
            METHODS.iter().position(|&m| m == method).unwrap_or(0) as f64,
            order as f64,
            tolerance1,
            tolerance2,
            robust.deviations,
            robust.max_iterations as f64,
            robust.tolerance,
            samples.start as f64,
            samples.len() as f64,
            self.sound.channels.len() as f64,
            sounds.iter().flatten().count() as f64,
        ]);
        for channel in sounds.iter().flatten().flat_map(|sound| &sound.channels) {
            let samples = channel.get(samples.clone());
            job.extend(samples.ok_or_else(JobReader::malformed)?);
        }
        Ok(job)
    }

    /// The result, from the parts that [`compute`] gave for all frames, in order of time.
    pub fn finish(&self, parts: &[Vec<f64>]) -> Result<Lpc> {
        let order = self.settings.order;
        let size = 2 + order;
        let whole = parts.iter().all(|part| part.len().is_multiple_of(size));
        if !whole || parts.iter().map(Vec::len).sum::<usize>() != self.axis.nx * size {
            return Err(JobReader::malformed());
        }
        let frames = parts.iter().flat_map(|part| part.chunks_exact(size));
        let frame = |values: &[f64]| LpcFrame {
            gain: values[0],
            coefficients: values[2..]
                .iter()
                .copied()
                .take(values[1] as usize)
                .collect(),
        };
        Ok(Lpc {
            axis: self.axis,
            sampling_period: self.sampling_period(),
            order,
            frames: frames.map(frame).collect(),
        })
    }
}

const METHODS: [LpcMethod; 5] = [
    LpcMethod::Autocorrelation,
    LpcMethod::Covariance,
    LpcMethod::Burg,
    LpcMethod::Marple,
    LpcMethod::Robust,
];

impl LpcSettings {
    fn check(&self) -> Result<()> {
        let mut positive = vec![
            (self.window_length, "window length"),
            (self.time_step, "time step"),
        ];
        if let Some(highest) = self.max_frequency {
            positive.push((highest, "highest frequency"));
            if highest > 200_000.0 {
                return Err(Error::Setting(
                    "The highest frequency should be at most 200000 Hz.".into(),
                ));
            }
        }
        if self.method == LpcMethod::Marple {
            positive.push((self.tolerance1, "first tolerance"));
            positive.push((self.tolerance2, "second tolerance"));
        }
        for (value, name) in positive {
            if !(value > 0.0 && value.is_finite()) {
                return Err(Error::Setting(format!(
                    "The {name} should be greater than 0."
                )));
            }
        }
        if !self.pre_emphasis_from.is_finite() {
            return Err(Error::Setting(
                "The pre-emphasis frequency should be a number.".into(),
            ));
        }
        if !(1..=MAX_ORDER).contains(&self.order) {
            return Err(Error::Setting(format!(
                "The prediction order should be from 1 to {MAX_ORDER}."
            )));
        }
        if self.method == LpcMethod::Robust {
            self.robust.check()?;
        }
        Ok(())
    }
}

impl RobustSettings {
    pub(crate) fn check(&self) -> Result<()> {
        if !(self.deviations > 0.0 && self.deviations.is_finite()) {
            return Err(Error::Setting(
                "The number of standard deviations should be greater than 0.".into(),
            ));
        }
        if !(1..=1000).contains(&self.max_iterations) {
            return Err(Error::Setting(
                "The number of iterations should be from 1 to 1000.".into(),
            ));
        }
        if !self.tolerance.is_finite() {
            return Err(Error::Setting("The tolerance should be a number.".into()));
        }
        Ok(())
    }
}

struct Job<'a> {
    range: Range<usize>,
    windows: Windows,
    method: LpcMethod,
    order: usize,
    tolerance1: f64,
    tolerance2: f64,
    robust: RobustSettings,
    /// Number in the recording of the first sample here.
    first_sample: usize,
    channels: Vec<&'a [f64]>,
    refined_on: Vec<&'a [f64]>,
}

impl<'a> Job<'a> {
    fn read(job: &'a [f64]) -> Result<Self> {
        let mut job = JobReader(job);
        let range = job.count()?..job.count()?;
        let axis = |job: &mut JobReader| -> Result<Sampled> {
            Ok(Sampled {
                xmin: 0.0, // not needed
                xmax: 0.0,
                nx: job.count()?,
                x1: job.number()?,
                dx: job.number()?,
            })
        };
        let (axis, samples_axis) = (axis(&mut job)?, axis(&mut job)?);
        let length = job.number()?;
        let method = METHODS.get(job.count()?).copied();
        let order = job.count()?;
        let (tolerance1, tolerance2) = (job.number()?, job.number()?);
        let robust = RobustSettings {
            deviations: job.number()?,
            max_iterations: job.count()?.min(1000),
            tolerance: job.number()?,
        };
        let first_sample = job.count()?;
        let samples = job.count()?;
        let (channels, sounds) = (job.count()?, job.count()?);
        let complete = channels > 0
            && (1..=2).contains(&sounds)
            && channels
                .checked_mul(sounds)
                .and_then(|n| n.checked_mul(samples))
                == Some(job.0.len());
        let window = length / samples_axis.dx;
        let possible = complete
            && range.start <= range.end
            && range.end <= axis.nx
            && (1..=MAX_ORDER).contains(&order)
            && range.len().saturating_mul(2 + 2 * order) <= MAX_VALUES
            // The window is not longer than the recording; if there are frames, most of it is here.
            && window <= samples_axis.nx as f64 + 1.0
            && (range.is_empty() || window <= 4.0 * samples as f64 + 4.0);
        let (Some(method), true) = (method, possible) else {
            return Err(JobReader::malformed());
        };
        let mut each =
            |n: usize| -> Result<Vec<&'a [f64]>> { (0..n).map(|_| job.numbers(samples)).collect() };
        Ok(Job {
            range,
            windows: Windows::new(axis, samples_axis, length),
            method,
            order,
            tolerance1,
            tolerance2,
            robust,
            first_sample,
            channels: each(channels)?,
            refined_on: each(channels * (sounds - 1))?,
        })
    }
}

struct Analyser<'a> {
    job: &'a Job<'a>,
    refiner: Refiner,
}

impl<'a> Analyser<'a> {
    fn new(job: &'a Job<'a>) -> Self {
        Analyser {
            job,
            refiner: Refiner::new(&job.robust),
        }
    }

    fn frame(&mut self, i: usize) -> LpcFrame {
        let job = self.job;
        let read = |channels| job.windows.read(channels, job.first_sample, i);
        let (x, order) = (read(&job.channels), job.order);
        match job.method {
            LpcMethod::Autocorrelation => methods::autocorrelation(&x, order),
            LpcMethod::Covariance => methods::covariance(&x, order),
            LpcMethod::Burg => methods::burg(&x, order),
            LpcMethod::Marple => methods::marple(&x, order, job.tolerance1, job.tolerance2),
            LpcMethod::Robust => {
                let mut frame = methods::autocorrelation(&x, order);
                if job.refined_on.is_empty() {
                    self.refiner.refine(&x, &mut frame);
                } else {
                    self.refiner.refine(&read(&job.refined_on), &mut frame);
                }
                frame
            }
        }
    }
}

impl LpcFrame {
    /// The resonances of the filter that has this error signal as its input.
    fn formants(&self, nyquist: f64, margin: f64, roots: &mut RootFinder) -> FormantFrame {
        let mut polynomial: Vec<f64> = self.coefficients.iter().rev().copied().collect();
        let formants = if polynomial.is_empty() {
            Vec::new()
        } else {
            polynomial.push(1.0);
            formants_from_roots(roots, &polynomial, nyquist, margin)
        };
        FormantFrame {
            intensity: self.gain,
            formants,
        }
    }
}

impl Lpc {
    /// `margin`: resonances closer than this (Hz) to 0 or to the highest frequency are left out. 50 in Praat's
    /// "To Formant", 0 in "To Formant (keep all)". The intensity of a frame is the gain.
    pub fn formants(&self, margin: f64) -> Formant {
        let nyquist = 0.5 / self.sampling_period;
        let mut roots = RootFinder::default();
        let frames = self.frames.iter();
        Formant {
            axis: self.axis,
            frames: frames
                .map(|frame| frame.formants(nyquist, margin, &mut roots))
                .collect(),
        }
    }

    /// The frame nearest to a time, as in Praat's slices. `None` only if there are no frames.
    pub fn frame_at(&self, time: f64) -> Option<&LpcFrame> {
        let last = self.frames.len().checked_sub(1)?;
        let nearest = self.axis.nearest_index(time).max(0) as usize;
        self.frames.get(nearest.min(last))
    }
}
