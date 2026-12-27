//! Formant analysis by linear prediction: fon/Sound_to_Formant.cpp, fon/Formant.cpp and `NUM_viterbi_multi`
//! (melder/NUMinterpol.cpp), by Paul Boersma; `VECburg` (dwsys/NUM2.cpp), by David Weenink.
use crate::{
    fft::C64,
    longdouble::LongSums,
    parallel::{map_ranges, JobReader},
    resample::{resample, PRECISION},
    roots::RootFinder,
    track::{Accumulator, Track},
    Error, Result, Sampled, Sound,
};
use serde::{Deserialize, Serialize};
use std::{f64::consts::PI, ops::Range};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormantSettings {
    /// Seconds; `None` = automatic (a quarter of the window length).
    pub time_step: Option<f64>,
    /// Multiple of 0.5; half formants give an odd number of poles.
    pub max_formants: f64,
    /// Hz; the sound is resampled to twice this. 0 = the recording's own Nyquist frequency.
    pub ceiling: f64,
    /// Effective length; the Gaussian window itself is twice as long.
    pub window_length: f64,
    pub pre_emphasis_from: f64,
    /// `None` = the formants of each frame are numbered from low to high.
    #[serde(default)]
    pub tracking: Option<Tracking>,
}

/// Praat's "Track": the formants that together stay closest to the reference frequencies, are narrow, and change
/// little from frame to frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tracking {
    /// 1 to 5.
    pub tracks: usize,
    /// Hz; the first `tracks` are used.
    pub references: [f64; MAX_TRACKS],
    /// Per kHz from the reference.
    pub frequency_cost: f64,
    /// Times bandwidth / frequency.
    pub bandwidth_cost: f64,
    /// Per octave from the previous frame.
    pub transition_cost: f64,
}

pub const MAX_TRACKS: usize = 5;

impl Default for Tracking {
    fn default() -> Self {
        Tracking {
            tracks: 3,
            references: [550.0, 1650.0, 2750.0, 3850.0, 4950.0],
            frequency_cost: 1.0,
            bandwidth_cost: 1.0,
            transition_cost: 1.0,
        }
    }
}

impl Default for FormantSettings {
    fn default() -> Self {
        FormantSettings {
            time_step: None,
            max_formants: 5.0,
            ceiling: 5500.0,
            window_length: 0.025,
            pre_emphasis_from: 50.0,
            tracking: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FormantPoint {
    pub frequency: f64,
    pub bandwidth: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FormantFrame {
    /// Largest squared sample in the frame, after resampling and pre-emphasis.
    pub intensity: f64,
    /// In order of frequency. Their number varies from frame to frame.
    pub formants: Vec<FormantPoint>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Formant {
    pub axis: Sampled,
    pub frames: Vec<FormantFrame>,
}

/// Resonances closer than this (Hz) to 0 or to the ceiling are not formants.
const SAFETY_MARGIN: f64 = 50.0;

/// More would take very long and has no use; Praat has no limit.
const MAX_POLES: usize = 200;

/// Protects against exhausting memory with a tiny time step.
const MAX_FRAMES: f64 = 1e7;

/// 2 GB of results.
const MAX_VALUES: usize = 1 << 28;

/// Frames done by a thread at a time, about 5 ms.
const FRAMES_PER_PIECE: usize = 128;

/// Burg's method.
pub fn analyse(sound: &Sound, settings: &FormantSettings) -> Result<Formant> {
    let plan = Plan::new(sound, settings)?;
    let frames = plan.all_frames(|_| true)?.pop();
    plan.tracked(Formant {
        axis: plan.axis,
        frames: frames.unwrap_or_default(),
    })
}

/// The costly part of the analysis for a range of frames, from a job made by [`Plan::job`]. For each frame
/// `1 + 2 * plan.formants_per_frame()` numbers: the intensity, then frequency and bandwidth of each formant,
/// with NaN for those that the frame does not have.
pub fn compute(job: &[f64]) -> Result<Vec<f64>> {
    let mut job = JobReader(job);
    let axis = |job: &mut JobReader| -> Result<Sampled> {
        Ok(Sampled {
            xmin: 0.0, // not needed
            xmax: 0.0,
            nx: job.count()?,
            x1: job.number()?,
            dx: job.number()?,
        })
    };
    let range = job.count()?..job.count()?;
    let frames = Frames {
        axis: axis(&mut job)?,
        samples_axis: axis(&mut job)?,
        half_window: job.count()?,
        window_samples: job.count()?,
        poles: vec![job.count()?],
    };
    let first_sample = job.count()?;
    let samples = job.0;
    let poles = frames.poles[0];
    let most = poles.div_ceil(2);
    let possible = range.start <= range.end
        && range.end <= frames.axis.nx
        && (1..=MAX_POLES).contains(&poles)
        && range.len().saturating_mul(1 + 2 * most) <= MAX_VALUES
        && (range.is_empty() || frames.window_samples <= samples.len() + 1);
    if !possible {
        return Err(JobReader::malformed());
    }
    let results = frames.compute(range, samples, first_sample, &|_| true)?;
    let mut values = Vec::new();
    for frame in results.iter().flatten() {
        values.push(frame.intensity);
        let formants = frame.formants.iter().map(|f| [f.frequency, f.bandwidth]);
        let absent = std::iter::repeat([f64::NAN; 2]);
        values.extend(formants.chain(absent).take(most).flatten());
    }
    Ok(values)
}

/// The analysis with several numbers of poles, for about the price of the root finding: element `k` equals `analyse`
/// with `max_formants` = `poles[k] / 2`, whatever `settings.max_formants` is. Frames at times that are not `wanted`
/// are left empty, with intensity 0. An order that `analyse` refuses gives the same error. Without tracking.
pub fn analyse_orders(
    sound: &Sound,
    settings: &FormantSettings,
    poles: &[usize],
    wanted: &dyn Fn(f64) -> bool,
) -> Result<Vec<Formant>> {
    for &n in poles {
        number_of_poles(&FormantSettings {
            max_formants: n as f64 / 2.0,
            ..*settings
        })?;
    }
    if poles.is_empty() {
        return Ok(Vec::new());
    }
    let mut orders = poles.to_vec();
    orders.sort_unstable();
    orders.dedup();
    let plan = Plan::for_orders(sound, settings, &orders)?;
    let wanted: Vec<bool> = (0..plan.axis.nx).map(|i| wanted(plan.axis.x(i))).collect();
    let results = plan.all_frames(|i| wanted[i])?;
    let formant = |n: &usize| Formant {
        axis: plan.axis,
        frames: orders
            .binary_search(n)
            .map_or_else(|_| Vec::new(), |i| results[i].clone()),
    };
    Ok(poles.iter().map(formant).collect())
}

/// What the analysis of a recording has in common for all frames.
pub struct Plan {
    /// Of all frames.
    pub axis: Sampled,
    frames: Frames,
    /// Resampled, pre-emphasised, and averaged over the channels.
    samples: Vec<f64>,
    tracking: Option<Tracking>,
}

impl Plan {
    pub fn new(sound: &Sound, settings: &FormantSettings) -> Result<Plan> {
        Plan::for_orders(sound, settings, &[number_of_poles(settings)?])
    }

    /// `poles` in ascending order.
    fn for_orders(sound: &Sound, settings: &FormantSettings, poles: &[usize]) -> Result<Plan> {
        let resampled = match Plan::sample_rate(sound, settings)? {
            Some(rate) => resample(sound, rate, PRECISION)?,
            None => sound.clone(),
        };
        Plan::for_resampled(resampled, settings, poles)
    }

    /// The rate to which the recording has to be resampled, unless it has that already.
    pub(crate) fn sample_rate(sound: &Sound, settings: &FormantSettings) -> Result<Option<f64>> {
        if sound.axis.nx == 0 || sound.channels.is_empty() {
            return Err(Error::Analysis("The recording is empty.".into()));
        }
        let nyquist = 0.5 / sound.axis.dx;
        let own_rate = (settings.ceiling / nyquist - 1.0).abs() < 1e-12;
        Ok((settings.ceiling > 0.0 && !own_rate).then_some(2.0 * settings.ceiling))
    }

    /// As `new`, from the recording at the rate that `sample_rate` says.
    pub(crate) fn from_resampled(sound: Sound, settings: &FormantSettings) -> Result<Plan> {
        Plan::for_resampled(sound, settings, &[number_of_poles(settings)?])
    }

    fn for_resampled(
        mut sound: Sound,
        settings: &FormantSettings,
        poles: &[usize],
    ) -> Result<Plan> {
        let samples_axis = sound.axis;
        let Sampled { nx, dx, x1, .. } = samples_axis;
        if nx == 0 {
            return Err(Error::Analysis(
                "The recording cannot be analysed with this formant ceiling.".into(),
            ));
        }

        let duration = samples_axis.duration();
        let step = settings
            .time_step
            .filter(|&t| t > 0.0)
            .unwrap_or(settings.window_length / 4.0);
        let window_duration = 2.0 * settings.window_length;
        let mut window_samples = (window_duration / dx).floor() as usize;
        if let Some(poles) = poles.iter().find(|&&n| window_samples < n + 1) {
            return Err(Error::Setting(format!(
                "The window is too short: {poles} poles need at least {} samples, but it has only {window_samples}.",
                poles + 1
            )));
        }
        let half_window = window_samples / 2;
        let frames = 1.0 + ((duration - window_duration) / step).floor();
        if frames > MAX_FRAMES {
            return Err(Error::Setting("The time step is too small.".into()));
        }
        let (frames, first) = if frames < 1.0 {
            // A short sound is one frame.
            window_samples = nx;
            (1, x1 + 0.5 * duration)
        } else {
            let first = x1 + 0.5 * (duration - dx - (frames - 1.0) * step);
            (frames as usize, first)
        };

        for channel in &mut sound.channels {
            pre_emphasise(channel, settings.pre_emphasis_from, dx);
        }
        if sound.channels.len() > 1 {
            sound = sound.to_mono();
        }
        let axis = Sampled {
            nx: frames,
            dx: step,
            x1: first,
            ..samples_axis
        };
        Ok(Plan {
            axis,
            frames: Frames {
                axis,
                samples_axis,
                half_window,
                window_samples,
                poles: poles.to_vec(),
            },
            samples: sound.channels.swap_remove(0),
            tracking: settings.tracking,
        })
    }

    /// The most formants that a frame can have.
    pub fn formants_per_frame(&self) -> usize {
        self.frames.poles.last().map_or(0, |n| n.div_ceil(2))
    }

    /// Everything that [`compute`] needs for these frames: the numbers of the first frame and of the one after the
    /// last; number, first position and step of all frames, and of all samples; the fields of `Frames`; the number of
    /// the first sample here; and the samples.
    pub fn job(&self, range: Range<usize>) -> Result<Vec<f64>> {
        if range.start > range.end || range.end > self.axis.nx {
            return Err(Error::Setting(format!(
                "The recording has only {} formant frames.",
                self.axis.nx
            )));
        }
        let frames = &self.frames;
        let samples = if range.is_empty() {
            0..0
        } else {
            frames.window(range.start).start..frames.window(range.end - 1).end
        };
        let mut job = vec![range.start as f64, range.end as f64];
        for axis in [&frames.axis, &frames.samples_axis] {
            job.extend([axis.nx as f64, axis.x1, axis.dx]);
        }
        let poles = frames.poles.last().copied().unwrap_or(0);
        let counts = [
            frames.half_window,
            frames.window_samples,
            poles,
            samples.start,
        ];
        job.extend(counts.map(|n| n as f64));
        job.extend_from_slice(&self.samples[samples]);
        Ok(job)
    }

    /// The result, from the parts that [`compute`] gave for all frames, in order of time.
    pub fn finish(&self, parts: &[Vec<f64>]) -> Result<Formant> {
        let size = 1 + 2 * self.formants_per_frame();
        let whole = parts.iter().all(|part| part.len().is_multiple_of(size));
        if !whole || parts.iter().map(Vec::len).sum::<usize>() != self.axis.nx * size {
            return Err(JobReader::malformed());
        }
        let values = parts.iter().flat_map(|part| part.chunks_exact(size));
        let frame = |values: &[f64]| FormantFrame {
            intensity: values[0],
            formants: values[1..]
                .as_chunks()
                .0
                .iter()
                .take_while(|[frequency, _]| !frequency.is_nan())
                .map(|&[frequency, bandwidth]| FormantPoint {
                    frequency,
                    bandwidth,
                })
                .collect(),
        };
        self.tracked(Formant {
            axis: self.axis,
            frames: values.map(frame).collect(),
        })
    }

    fn tracked(&self, formant: Formant) -> Result<Formant> {
        match &self.tracking {
            Some(tracking) => formant.track(tracking),
            None => Ok(formant),
        }
    }

    /// For each number of poles, all frames.
    fn all_frames(&self, wanted: impl Fn(usize) -> bool + Sync) -> Result<Vec<Vec<FormantFrame>>> {
        let parts = map_ranges(self.axis.nx, FRAMES_PER_PIECE, |range| {
            self.frames.compute(range, &self.samples, 0, &wanted)
        })?;
        let mut all = vec![Vec::with_capacity(self.axis.nx); self.frames.poles.len()];
        for part in parts {
            for (all, part) in all.iter_mut().zip(part) {
                all.extend(part);
            }
        }
        Ok(all)
    }
}

/// How to analyse the frames of a recording, without its samples.
struct Frames {
    /// Of all frames, so that one does not depend on which others are asked for.
    axis: Sampled,
    /// Of all samples, after resampling.
    samples_axis: Sampled,
    half_window: usize,
    window_samples: usize,
    /// Ascending.
    poles: Vec<usize>,
}

impl Frames {
    /// For each number of poles, the frames in `range`. `samples` begins with sample `first_sample` of the recording.
    fn compute(
        &self,
        range: Range<usize>,
        samples: &[f64],
        first_sample: usize,
        wanted: &dyn Fn(usize) -> bool,
    ) -> Result<Vec<Vec<FormantFrame>>> {
        let window = gaussian_window(self.window_samples);
        let mut results = vec![Vec::with_capacity(range.len()); self.poles.len()];
        let mut batch = Batch::new(&self.poles, 0.5 / self.samples_axis.dx);
        for (place, frame) in range.enumerate() {
            let part = if wanted(frame) {
                let part = self.window(frame);
                let start = part.start.checked_sub(first_sample);
                start
                    .and_then(|start| samples.get(start..)?.get(..part.len()))
                    .ok_or_else(JobReader::malformed)?
            } else {
                &[]
            };
            let intensity = part.iter().map(|v| v * v).fold(0.0, f64::max);
            for frames in &mut results {
                frames.push(FormantFrame {
                    intensity,
                    formants: Vec::new(),
                });
            }
            if intensity > 0.0 {
                if !batch.has_room_for(part.len()) {
                    batch.finish(&mut results);
                }
                batch.add(place, part.iter().zip(&window).map(|(a, b)| a * b));
            }
        }
        batch.finish(&mut results);
        Ok(results)
    }

    /// The samples of a frame.
    fn window(&self, frame: usize) -> Range<usize> {
        let left = self.samples_axis.index(self.axis.x(frame)) + 1.0; // 1-based, as the rounding matters
        let left = left.floor() as usize;
        let start = left
            .saturating_add(1)
            .saturating_sub(self.half_window)
            .max(1)
            - 1;
        start
            ..left
                .saturating_add(self.half_window)
                .min(self.samples_axis.nx)
    }
}

fn number_of_poles(settings: &FormantSettings) -> Result<usize> {
    let positive = |value: f64, name: &str| {
        if value > 0.0 && value.is_finite() {
            Ok(())
        } else {
            Err(Error::Setting(format!(
                "The {name} should be greater than 0."
            )))
        }
    };
    positive(settings.max_formants, "number of formants")?;
    positive(settings.window_length, "window length")?;
    positive(settings.pre_emphasis_from, "pre-emphasis frequency")?;
    if !settings.ceiling.is_finite() {
        return Err(Error::Setting(
            "The formant ceiling should be a number.".into(),
        ));
    }
    // The sound is resampled to twice the ceiling.
    if settings.ceiling > 200_000.0 {
        return Err(Error::Setting(
            "The formant ceiling should be at most 200000 Hz.".into(),
        ));
    }
    let poles = (2.0 * settings.max_formants + 0.5).floor();
    if !(1.0..=MAX_POLES as f64).contains(&poles) {
        return Err(Error::Setting(
            "The number of formants should be between 0.5 and 100.".into(),
        ));
    }
    Ok(poles as usize)
}

fn pre_emphasise(samples: &mut [f64], from: f64, dx: f64) {
    let factor = (-2.0 * PI * from * dx).exp();
    for i in (1..samples.len()).rev() {
        samples[i] -= factor * samples[i - 1];
    }
}

/// Reaches zero one sample beyond both ends.
fn gaussian_window(n: usize) -> Vec<f64> {
    let (middle, width, edge) = (0.5 * (n + 1) as f64, (n + 1) as f64, (-12f64).exp());
    (1..=n)
        .map(|i| {
            let x = i as f64 - middle;
            ((-48.0 * x * x / width / width).exp() - edge) / (1.0 - edge)
        })
        .collect()
}

/// Frames analysed at the same time. One frame's sums depend on each other, so only this can use vector instructions.
const LANES: usize = 4;

/// Up to `LANES` frames of equal length, and workspace that is kept between batches.
struct Batch {
    nyquist: f64,
    /// Numbers of the frames.
    frames: Vec<usize>,
    /// Prediction errors, at first the samples themselves. A lane without a frame contains zeroes.
    forward: Vec<[f64; LANES]>,
    backward: Vec<[f64; LANES]>,
    coefficients: Vec<[f64; LANES]>,
    previous: Vec<[f64; LANES]>,
    /// Numbers of poles, ascending.
    poles: Vec<usize>,
    polynomial: Vec<f64>,
    roots: RootFinder,
}

impl Batch {
    fn new(poles: &[usize], nyquist: f64) -> Self {
        let most = poles.last().copied().unwrap_or(0);
        Batch {
            nyquist,
            frames: Vec::with_capacity(LANES),
            forward: Vec::new(),
            backward: Vec::new(),
            coefficients: vec![[0.0; LANES]; most],
            previous: vec![[0.0; LANES]; most],
            poles: poles.to_vec(),
            polynomial: Vec::with_capacity(most + 1),
            roots: RootFinder::default(),
        }
    }

    fn has_room_for(&self, length: usize) -> bool {
        self.frames.is_empty() || (self.frames.len() < LANES && self.forward.len() == length)
    }

    fn add(&mut self, frame: usize, samples: impl ExactSizeIterator<Item = f64>) {
        if self.frames.is_empty() {
            self.forward.clear();
            self.forward.resize(samples.len(), [0.0; LANES]);
        }
        let lane = self.frames.len();
        for (row, sample) in self.forward.iter_mut().zip(samples) {
            row[lane] = sample;
        }
        self.frames.push(frame);
    }

    /// Computes the formants of the frames in the batch, for each number of poles, and empties it. `VECburg`: the
    /// recursion for the most poles passes the coefficients for fewer on its way.
    fn finish(&mut self, results: &mut [Vec<FormantFrame>]) {
        let (n, most) = (self.forward.len(), self.coefficients.len());
        self.coefficients.fill([0.0; LANES]);
        self.backward.clone_from(&self.forward);
        let mut results = results.iter_mut();
        for i in 0..most {
            if n <= 2 {
                self.coefficients[0] = [-1.0; LANES];
            } else if i + 1 < n {
                self.step(i, i + 1 < most);
            }
            if self.poles.contains(&(i + 1)) {
                if let Some(frames) = results.next() {
                    self.find_formants(i + 1, frames);
                }
            }
        }
        self.frames.clear();
    }

    /// From `i` to `i + 1` coefficients.
    fn step(&mut self, i: usize, more: bool) {
        // Prediction errors of order i; the backward ones are delayed by a sample.
        let length = self.forward.len() - 1 - i;
        let forward = &mut self.forward[..length];
        let backward = &mut self.backward[i + 1..];
        let reflection = reflections(forward, backward);
        self.previous[..i].copy_from_slice(&self.coefficients[..i]);
        for j in 0..i {
            let (a, b) = (self.previous[j], self.previous[i - 1 - j]);
            self.coefficients[j] = std::array::from_fn(|l| a[l] - reflection[l] * b[l]);
        }
        self.coefficients[i] = reflection;
        if more {
            for (f, b) in forward.iter_mut().zip(backward) {
                for l in 0..LANES {
                    (f[l], b[l]) = (f[l] - reflection[l] * b[l], b[l] - reflection[l] * f[l]);
                }
            }
        }
    }

    fn find_formants(&mut self, poles: usize, results: &mut [FormantFrame]) {
        for (lane, &frame) in self.frames.iter().enumerate() {
            // The poles are the roots of this polynomial, constant term first.
            let coefficients = self.coefficients[..poles].iter().rev().map(|c| -c[lane]);
            self.polynomial.clear();
            self.polynomial.extend(coefficients.chain([1.0]));
            let roots = self.roots.find(&self.polynomial);
            results[frame].formants = formants_from_roots(roots, self.nyquist);
        }
    }
}

/// `2 * (sum of a * b) / (sum of a² + b²)`; 0 where nothing is left to predict.
fn reflections(a: &[[f64; LANES]], b: &[[f64; LANES]]) -> [f64; LANES] {
    let (mut product, mut energy) = (LongSums::<LANES>::new(), LongSums::<LANES>::new());
    for (a, b) in a.iter().zip(b) {
        product.add(std::array::from_fn(|l| a[l] * b[l]));
        energy.add(std::array::from_fn(|l| a[l] * a[l] + b[l] * b[l]));
    }
    std::array::from_fn(|l| {
        let energy = energy.total(l);
        if f64::from(energy) > 0.0 {
            2.0 * f64::from(product.total(l) / energy)
        } else {
            0.0
        }
    })
}

fn formants_from_roots(roots: &[C64], nyquist: f64) -> Vec<FormantPoint> {
    let mut formants: Vec<FormantPoint> = roots
        .iter()
        .map(|&root| {
            // Unstable poles are mirrored into the unit circle.
            let root = if root.norm() > 1.0 {
                root.conj().inv()
            } else {
                root
            };
            FormantPoint {
                frequency: root.im.atan2(root.re).abs() * nyquist / PI,
                bandwidth: -root.norm_sqr().ln() * nyquist / PI,
            }
        })
        .filter(|f| (SAFETY_MARGIN..=nyquist - SAFETY_MARGIN).contains(&f.frequency))
        .collect();
    formants.sort_by(|a, b| a.frequency.total_cmp(&b.frequency));
    formants
}

/// `n` is the formant number, from 1. In range queries, `from >= to` means the whole recording.
impl Formant {
    fn frequencies(&self, n: usize) -> Track<'_, impl Fn(usize) -> Option<f64> + '_> {
        self.curve(n, |f| f.frequency)
    }

    fn curve<'a>(
        &'a self,
        n: usize,
        quantity: impl Fn(&FormantPoint) -> f64 + 'a,
    ) -> Track<'a, impl Fn(usize) -> Option<f64> + 'a> {
        Track {
            axis: &self.axis,
            value: move |frame: usize| {
                let formants = &self.frames.get(frame)?.formants;
                formants.get(n.checked_sub(1)?).map(&quantity)
            },
        }
    }

    pub fn value_at_time(&self, n: usize, t: f64) -> Option<f64> {
        self.frequencies(n).value_at(t, true)
    }

    pub fn bandwidth_at_time(&self, n: usize, t: f64) -> Option<f64> {
        self.curve(n, |f| f.bandwidth).value_at(t, true)
    }

    pub fn mean(&self, n: usize, from: f64, to: f64) -> Option<f64> {
        self.frequencies(n).mean(from, to, true)
    }

    /// Of the values in the frames, but around the mean of the interpolated curve, as in Praat.
    pub fn standard_deviation(&self, n: usize, from: f64, to: f64) -> Option<f64> {
        let mean = self.mean(n, from, to)?;
        let values = self.frequencies(n).sorted(from, to);
        let sum: Accumulator = values.iter().map(|f| (f - mean) * (f - mean)).collect();
        (values.len() > 1).then(|| (sum.value() / (values.len() - 1) as f64).sqrt())
    }

    pub fn quantile(&self, n: usize, from: f64, to: f64, q: f64) -> Option<f64> {
        self.frequencies(n).quantile(from, to, q)
    }

    /// `Formant_tracker`. Refuses what Praat refuses, and numbers of combinations that would take minutes.
    pub fn track(&self, tracking: &Tracking) -> Result<Formant> {
        let Tracking {
            tracks,
            references,
            frequency_cost,
            bandwidth_cost,
            transition_cost,
        } = *tracking;
        if !(1..=MAX_TRACKS).contains(&tracks) {
            return Err(Error::Setting(format!(
                "The number of tracks should be from 1 to {MAX_TRACKS}."
            )));
        }
        let costs = [frequency_cost, bandwidth_cost, transition_cost];
        if !references.iter().chain(&costs).all(|x| x.is_finite()) {
            return Err(Error::Setting(
                "The reference frequencies and the costs of tracking should be numbers.".into(),
            ));
        }
        let counts = self.frames.iter().map(|f| f.formants.len());
        let (fewest, most) = (counts.clone().min().unwrap_or(0), counts.max().unwrap_or(0));
        if tracks > fewest {
            return Err(Error::Analysis(format!(
                "{tracks} formants cannot be tracked: every frame should have at least that many, but some have only {fewest}."
            )));
        }
        // All pairs of choices are compared in every frame.
        let choices = (0..tracks).fold(1.0, |n, k| n * (most - k) as f64 / (k + 1) as f64);
        if choices * choices * self.frames.len() as f64 > 1e10 {
            return Err(Error::Setting(format!(
                "Tracking {tracks} of up to {most} formants would take too long: choose fewer tracks or fewer formants."
            )));
        }
        let choices = combinations(most, tracks);
        let absent = 1e30;
        let local_cost = |frame: &FormantFrame, choice: &[usize]| -> f64 {
            choice
                .iter()
                .zip(&references)
                .map(|(&c, reference)| {
                    frame.formants.get(c).map_or(absent, |f| {
                        frequency_cost / 1000.0 * (f.frequency - reference).abs()
                            + bandwidth_cost * f.bandwidth / f.frequency
                    })
                })
                .sum()
        };

        // Best total (negated cost) of the paths ending in each choice, and where each path came from.
        let mut totals: Vec<f64> = Vec::new();
        let mut origins: Vec<Vec<usize>> = Vec::with_capacity(self.frames.len());
        let mut step_costs = vec![0.0; most * most];
        for (i, frame) in self.frames.iter().enumerate() {
            let own = choices.iter().map(|c| -local_cost(frame, c));
            if i == 0 {
                totals = own.collect();
                origins.push(Vec::new());
                continue;
            }
            let previous = &self.frames[i - 1];
            for a in 0..most {
                for b in 0..most {
                    step_costs[a * most + b] =
                        match (previous.formants.get(a), frame.formants.get(b)) {
                            (Some(a), Some(b)) => {
                                transition_cost * (a.frequency / b.frequency).log2().abs()
                            }
                            _ => absent,
                        };
                }
            }
            let (next, origin): (Vec<f64>, Vec<usize>) = own
                .zip(&choices)
                .map(|(own, choice)| {
                    let mut best = (-1e308, 0);
                    for (j, before) in choices.iter().enumerate() {
                        let step: f64 = before
                            .iter()
                            .zip(choice)
                            .map(|(a, b)| step_costs[a * most + b])
                            .sum();
                        let value = totals[j] + own - step;
                        if value > best.0 {
                            best = (value, j);
                        }
                    }
                    best
                })
                .unzip();
            totals = next;
            origins.push(origin);
        }

        let mut place = 0;
        for (i, total) in totals.iter().enumerate() {
            if *total > totals[place] {
                place = i;
            }
        }
        let mut frames = Vec::with_capacity(self.frames.len());
        for (frame, origin) in self.frames.iter().zip(&origins).rev() {
            frames.push(FormantFrame {
                intensity: frame.intensity,
                formants: choices[place]
                    .iter()
                    .filter_map(|&c| frame.formants.get(c).copied())
                    .collect(),
            });
            place = origin.get(place).copied().unwrap_or(0);
        }
        frames.reverse();
        Ok(Formant {
            axis: self.axis,
            frames,
        })
    }
}

/// All ways to choose `k` of `0..n`, ascending and in lexicographic order (which decides ties).
fn combinations(n: usize, k: usize) -> Vec<Vec<usize>> {
    let mut all = vec![vec![]];
    for chosen in 0..k {
        all = all
            .iter()
            .flat_map(|c: &Vec<usize>| {
                let from = c.last().map_or(0, |l| l + 1);
                (from..=n + chosen - k).map(move |next| [&c[..], &[next]].concat())
            })
            .collect();
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combinations_are_in_praats_order() {
        assert_eq!(
            combinations(4, 3),
            [[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]]
        );
        assert_eq!(combinations(5, 2).len(), 10);
        assert_eq!(combinations(3, 3), [[0, 1, 2]]);
    }

    #[test]
    fn unusual_input_gives_a_result_or_an_error() {
        let impulse = |n: usize| {
            let mut x = vec![0.0; n];
            if let Some(v) = x.get_mut(n / 2) {
                *v = 1.0;
            }
            x
        };
        for n in [0, 1, 2, 3, 12, 500, 5000] {
            for channels in [
                vec![impulse(n)],
                vec![vec![0.0; n]; 2],
                vec![vec![1.0; n]; 3],
            ] {
                let sound = Sound::new(16000.0, channels);
                for ceiling in [f64::NAN, -1.0, 0.0, 1e-3, 40.0, 5000.0, 8000.0, 1e300] {
                    for max_formants in [-1.0, 0.2, 0.5, 5.5, 1e9] {
                        for time_step in [None, Some(0.0), Some(1e-300), Some(0.01), Some(f64::NAN)]
                        {
                            let settings = FormantSettings {
                                time_step,
                                max_formants,
                                ceiling,
                                ..Default::default()
                            };
                            if let Ok(formant) = analyse(&sound, &settings) {
                                assert_eq!(formant.frames.len(), formant.axis.nx);
                                formant.mean(1, 0.0, 0.0);
                                formant.quantile(0, 0.0, 0.0, 0.5);
                                let _ = formant.track(&Tracking::default());
                            }
                        }
                    }
                }
            }
        }
    }
}
