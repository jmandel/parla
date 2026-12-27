//! Pitch analysis: `Sound_to_Pitch.cpp`, `Pitch.cpp` and `NUMear.cpp`, by Paul Boersma.
use crate::candidates::{Candidates, Search};
use crate::long_fft::{filter, reserve, Filtered};
use crate::parallel::{map_ranges, JobReader};
use crate::track::{Accumulator, Track};
use crate::{Error, Result, Sampled, Sound};
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PitchMethod {
    FilteredAc,
    RawAc,
    FilteredCc,
    RawCc,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PitchSettings {
    pub method: PitchMethod,
    /// Seconds; `None` = automatic (a quarter of the window).
    pub time_step: Option<f64>,
    pub floor: f64,
    /// Ceiling for the raw methods, "top" for the filtered ones.
    pub ceiling: f64,
    pub max_candidates: usize,
    pub very_accurate: bool,
    /// Filtered methods only.
    pub attenuation_at_top: f64,
    pub silence_threshold: f64,
    pub voicing_threshold: f64,
    pub octave_cost: f64,
    pub octave_jump_cost: f64,
    pub voiced_unvoiced_cost: f64,
}

impl PitchSettings {
    /// Praat 7's standard settings for each method.
    pub fn standard(method: PitchMethod) -> Self {
        let filtered = matches!(method, PitchMethod::FilteredAc | PitchMethod::FilteredCc);
        PitchSettings {
            method,
            time_step: None,
            floor: if filtered { 50.0 } else { 75.0 },
            ceiling: if filtered { 800.0 } else { 600.0 },
            max_candidates: 15,
            very_accurate: false,
            attenuation_at_top: 0.03,
            silence_threshold: if filtered { 0.09 } else { 0.03 },
            voicing_threshold: if filtered { 0.50 } else { 0.45 },
            octave_cost: if filtered { 0.055 } else { 0.01 },
            octave_jump_cost: 0.35,
            voiced_unvoiced_cost: 0.14,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Candidate {
    /** 0 = voiceless. */
    pub frequency: f64,
    pub strength: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PitchFrame {
    pub intensity: f64,
    /// The chosen candidate comes first.
    pub candidates: Vec<Candidate>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pitch {
    pub axis: Sampled,
    pub ceiling: f64,
    pub frames: Vec<PitchFrame>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PitchUnit {
    Hertz,
    Mel,
    /** re 100 Hz */
    Semitones,
    Erb,
}

pub fn analyse(sound: &Sound, settings: &PitchSettings) -> Result<Pitch> {
    let plan = Plan::new(sound, settings)?;
    plan.0.analyse(sound)
}

/// An analysis divided into jobs; see docs/SPEC.md, "Several cores". It includes the filtered recording.
pub struct Plan(AnalysisPlan);

impl Plan {
    pub fn new(sound: &Sound, settings: &PitchSettings) -> Result<Plan> {
        let s = settings;
        let cross = matches!(s.method, PitchMethod::FilteredCc | PitchMethod::RawCc);
        let analysis = Analysis {
            cross,
            accurate: s.very_accurate,
            periods_per_window: if cross { 1.0 } else { 3.0 },
            time_step: s.time_step,
            floor: s.floor,
            ceiling: s.ceiling,
            max_candidates: s.max_candidates,
            silence_threshold: s.silence_threshold,
            voicing_threshold: s.voicing_threshold,
            octave_cost: s.octave_cost,
            octave_jump_cost: s.octave_jump_cost,
            voiced_unvoiced_cost: s.voiced_unvoiced_cost,
            strongest_only: false,
        };
        let top = matches!(s.method, PitchMethod::FilteredAc | PitchMethod::FilteredCc)
            .then_some((s.ceiling, s.attenuation_at_top));
        AnalysisPlan::new(sound, analysis, top).map(Plan)
    }

    /// Times of all frames.
    pub fn axis(&self) -> &Sampled {
        &self.0.axis
    }

    /// Everything that [`compute`] needs for some frames of the recording that the plan was made for.
    pub fn job(&self, sound: &Sound, frames: Range<usize>) -> Result<Vec<f64>> {
        self.0.job(sound, frames)
    }

    /// The result, from the parts that [`compute`] gave for consecutive ranges of all frames, in order of time.
    pub fn finish(&self, parts: &[Vec<f64>]) -> Result<Pitch> {
        self.0.finish(parts)
    }
}

/// The costly part of the analysis for some frames, from a job made by [`Plan::job`].
///
/// A job is a flat list of numbers: the fields of `Search` in the order of `Search::write`; the number of the first
/// frame, the number of frames, the time of the first frame of the recording and the time step; the number of the
/// first sample and the number of channels; then the samples of each channel in turn.
///
/// The result has for each frame in turn: its intensity, its number of candidates, and the frequency and strength of
/// each. The first candidate is always the voiceless one, with zeros.
pub fn compute(job: &[f64]) -> Result<Vec<f64>> {
    let mut job = JobReader(job);
    let search = Search::read(&mut job)?;
    let (first, count) = (job.count()?, job.count()?);
    let (x1, dx) = (job.number()?, job.number()?);
    let (offset, channels) = (job.count()?, job.count()?);
    let samples = job.0;
    if channels == 0 || !samples.len().is_multiple_of(channels) || samples.is_empty() {
        return if count == 0 {
            Ok(Vec::new())
        } else {
            Err(JobReader::malformed())
        };
    }
    let channels: Vec<&[f64]> = samples.chunks(samples.len() / channels).collect();
    let mut candidates = Candidates::new(&search, &channels, offset)?;
    let mut part = Vec::new();
    for frame in first..first + count {
        candidates.add_frame(x1 + frame as f64 * dx, &mut part)?;
    }
    Ok(part)
}

/// Filters each channel with a Gaussian that passes `attenuation` of the amplitude at `top` Hz.
fn low_pass(sound: &Sound, top: f64, attenuation: f64) -> Result<Vec<Filtered>> {
    if !(attenuation > 0.0 && attenuation < 1.0) {
        return Err(Error::Setting(
            "The attenuation at the top must be between 0 and 1.".into(),
        ));
    }
    let cutoff = top / (-2.0 * attenuation.ln()).sqrt();
    let n = sound.axis.nx.next_power_of_two();
    let bin_width = 1.0 / (sound.axis.dx * n as f64);
    let change = |place: usize, bin: &mut [f64]| {
        let ratio = place.div_ceil(2) as f64 * bin_width / cutoff;
        let exponent = -0.5 * ratio * ratio;
        // Below this it is 0, as for about half of the bins.
        let gain = if exponent > -750.0 {
            crate::elementary::exp(exponent)
        } else {
            0.0
        };
        for x in bin {
            // In Praat's steps, for the same rounding.
            *x = *x * sound.axis.dx * gain * bin_width;
        }
    };
    let filtered = sound.channels.iter().map(|c| filter(c, 0, n, change));
    filtered.collect()
}

/// `Sound_to_Pitch_any`: pitch candidates from auto- or cross-correlation, and the best path through them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Analysis {
    pub cross: bool,
    /// A Gaussian window of twice the length (autocorrelation only) and deeper interpolation.
    pub accurate: bool,
    pub periods_per_window: f64,
    pub time_step: Option<f64>,
    pub floor: f64,
    pub ceiling: f64,
    pub max_candidates: usize,
    pub silence_threshold: f64,
    pub voicing_threshold: f64,
    pub octave_cost: f64,
    pub octave_jump_cost: f64,
    pub voiced_unvoiced_cost: f64,
    /// If all costs are 0 and only the chosen candidates matter: leaves out others.
    pub strongest_only: bool,
}

/// Enough for a day at 1 ms; beyond that, a mistyped time step would only exhaust the memory.
const MAX_FRAMES: usize = 86_400_000;

impl Analysis {
    fn check(&self, sound: &Sound) -> Result<()> {
        let setting = |message: &str| Err(Error::Setting(message.into()));
        let positive = |x: f64| x > 0.0 && x.is_finite();
        if !positive(self.floor) || !positive(self.ceiling) {
            return setting("The pitch floor and ceiling must be positive.");
        }
        if self.max_candidates < 2 {
            return setting("The number of candidates must be at least 2.");
        }
        if self.time_step.is_some_and(|t| !t.is_finite()) {
            return setting("The time step must be a number.");
        }
        // With less, the frames would not leave room for a full period on either side of their centre.
        if !(self.periods_per_window >= 1.0 && self.periods_per_window.is_finite()) {
            return setting("There must be at least 1 period per window.");
        }
        let rest = [
            self.silence_threshold,
            self.voicing_threshold,
            self.octave_cost,
            self.octave_jump_cost,
            self.voiced_unvoiced_cost,
        ];
        if rest.iter().any(|x| !x.is_finite()) {
            return setting("Thresholds and costs must be numbers.");
        }
        if sound.axis.nx == 0 || sound.channels.is_empty() {
            return Err(Error::Analysis("The recording is empty.".into()));
        }
        Ok(())
    }
}

fn highest_peak(filtered: &Filtered) -> f64 {
    let mut some = Vec::new();
    highest_peak_of(filtered.len(), |look| {
        for start in (0..filtered.len()).step_by(4096) {
            some.clear();
            filtered.copy(start..filtered.len().min(start + 4096), &mut some);
            look(&some);
        }
    })
}

/// Highest absolute value after subtracting the mean, for `len` samples that `show` shows in order, a stretch at a time.
fn highest_peak_of(len: usize, mut show: impl FnMut(&mut dyn FnMut(&[f64]))) -> f64 {
    let mut sum = Accumulator::default();
    show(&mut |samples| sum.extend(samples.iter().copied()));
    let mean = sum.value() / len as f64;
    let (mut lowest, mut highest) = (f64::INFINITY, f64::NEG_INFINITY);
    show(&mut |samples| {
        for &x in samples {
            lowest = if x < lowest { x } else { lowest };
            highest = if x > highest { x } else { highest };
        }
    });
    (highest - mean).abs().max((lowest - mean).abs())
}

pub(crate) struct AnalysisPlan {
    pub axis: Sampled,
    analysis: Analysis,
    search: Search,
    /// Each channel, unless the method takes the recording as it is.
    filtered: Option<Vec<Filtered>>,
}

impl AnalysisPlan {
    /// `low_pass`: the top frequency and the attenuation there.
    pub fn new(sound: &Sound, analysis: Analysis, low_pass: Option<(f64, f64)>) -> Result<Self> {
        analysis.check(sound)?;
        let time_step = analysis
            .time_step
            .filter(|&t| t > 0.0)
            .unwrap_or(analysis.periods_per_window / analysis.floor / 4.0);
        let mut search = Search::new(&analysis, &sound.axis)?;
        let axis = sound
            .axis
            .short_term_frames(search.needed_duration(), time_step)?;
        if axis.nx > MAX_FRAMES {
            return Err(Error::Setting("The time step is too small.".into()));
        }
        let filtered = match low_pass {
            Some((top, attenuation)) => Some(self::low_pass(sound, top, attenuation)?),
            None => None,
        };
        search.global_peak = match &filtered {
            Some(channels) => channels.iter().map(highest_peak).fold(0.0, f64::max),
            None => {
                let peak = |c: &Vec<f64>| highest_peak_of(c.len(), |look| look(c));
                sound.channels.iter().map(peak).fold(0.0, f64::max)
            }
        };
        Ok(AnalysisPlan {
            axis,
            analysis,
            search,
            filtered,
        })
    }

    pub fn job(&self, sound: &Sound, frames: Range<usize>) -> Result<Vec<f64>> {
        if frames.start > frames.end || frames.end > self.axis.nx {
            return Err(Error::Setting(format!(
                "The recording has only {} pitch frames.",
                self.axis.nx
            )));
        }
        let samples = if frames.is_empty() {
            0..0
        } else {
            let first = self.search.samples(self.axis.x(frames.start));
            first.start..self.search.samples(self.axis.x(frames.end - 1)).end
        };
        let mut job = reserve(32 + samples.len() * sound.channels.len())?;
        self.search.write(&mut job);
        job.extend([frames.start as f64, frames.len() as f64]);
        job.extend([self.axis.x1, self.axis.dx]);
        job.extend([samples.start as f64, sound.channels.len() as f64]);
        match &self.filtered {
            Some(channels) => {
                for channel in channels {
                    channel.copy(samples.clone(), &mut job);
                }
            }
            None => {
                for channel in &sound.channels {
                    job.extend_from_slice(&channel[samples.clone()]);
                }
            }
        }
        Ok(job)
    }

    pub fn analyse(&self, sound: &Sound) -> Result<Pitch> {
        // Worth a thread: about 10 ms. Copying the samples takes less than 1% of that.
        let parts = map_ranges(self.axis.nx, 128, |frames| {
            compute(&self.job(sound, frames)?)
        })?;
        self.finish(&parts)
    }

    pub fn finish(&self, parts: &[Vec<f64>]) -> Result<Pitch> {
        let mut frames = Vec::with_capacity(self.axis.nx);
        for part in parts {
            let mut part = JobReader(part);
            while !part.0.is_empty() {
                let intensity = part.number()?;
                let count = part.count()?;
                let candidates = part.numbers(2 * count)?;
                let candidates = candidates.as_chunks().0.iter();
                let candidate = |&[frequency, strength]: &[f64; 2]| Candidate {
                    frequency,
                    strength,
                };
                frames.push(PitchFrame {
                    intensity,
                    candidates: candidates.map(candidate).collect(),
                });
            }
        }
        if frames.len() != self.axis.nx || frames.iter().any(|f| f.candidates.is_empty()) {
            return Err(JobReader::malformed());
        }
        let mut pitch = Pitch {
            axis: self.axis,
            ceiling: self.search.ceiling,
            frames,
        };
        self.find_path(&mut pitch);
        Ok(pitch)
    }

    /// Puts the winning candidate of each frame first: `Pitch_pathFinder`.
    fn find_path(&self, pitch: &mut Pitch) {
        let ceiling = pitch.ceiling;
        let voiced = |c: &Candidate| c.frequency > 0.0 && c.frequency < ceiling;
        let time_step_correction = 0.01 / pitch.axis.dx;
        let octave_jump_cost = self.analysis.octave_jump_cost * time_step_correction;
        let voicing_change_cost = self.analysis.voiced_unvoiced_cost * time_step_correction;

        let transition_cost = |from: &Candidate, to: &Candidate| match (voiced(from), voiced(to)) {
            (false, false) => 0.0,
            (true, true) if octave_jump_cost == 0.0 => 0.0,
            (true, true) => octave_jump_cost * log2(from.frequency / to.frequency).abs(),
            _ => voicing_change_cost,
        };

        // Best score of a path ending at each candidate of the current and the previous frame.
        let mut scores: Vec<f64> = Vec::new();
        let mut previous_scores: Vec<f64> = Vec::new();
        // For each candidate of each frame, the candidate that precedes it on that path.
        let mut origins: Vec<u32> = Vec::new();
        let mut previous: &[Candidate] = &[];
        for frame in &pitch.frames {
            let unvoiced = self.search.unvoiced_strength(frame.intensity);
            std::mem::swap(&mut scores, &mut previous_scores);
            scores.clear();
            for candidate in &frame.candidates {
                let local = if voiced(candidate) {
                    candidate.strength
                        - self.analysis.octave_cost * log2(ceiling / candidate.frequency)
                } else {
                    unvoiced
                };
                let mut best = (0, if previous.is_empty() { local } else { -1e30 });
                for (i, (from, score)) in previous.iter().zip(&previous_scores).enumerate() {
                    let value = score - transition_cost(from, candidate) + local;
                    if value > best.1 {
                        best = (i as u32, value);
                    }
                }
                origins.push(best.0);
                scores.push(best.1);
            }
            previous = &frame.candidates;
        }

        let mut place = 0;
        for (i, &score) in scores.iter().enumerate() {
            if score > scores[place] {
                place = i;
            }
        }
        for frame in pitch.frames.iter_mut().rev() {
            let origins_of_frame = origins.len() - frame.candidates.len();
            let origin = origins[origins_of_frame + place] as usize;
            origins.truncate(origins_of_frame);
            frame.candidates.swap(0, place);
            place = origin;
        }
    }
}

/// With Praat's rounding: `NUMlog2`.
pub(crate) fn log2(x: f64) -> f64 {
    x.ln() * std::f64::consts::LOG2_E
}

impl PitchUnit {
    /// `hertz` must be positive.
    pub fn from_hertz(self, hertz: f64) -> f64 {
        match self {
            PitchUnit::Hertz => hertz,
            PitchUnit::Mel => 550.0 * (1.0 + hertz / 550.0).ln(),
            PitchUnit::Semitones => 12.0 / std::f64::consts::LN_2 * (hertz / 100.0).ln(),
            PitchUnit::Erb => 11.17 * ((hertz + 312.0) / (hertz + 14680.0)).ln() + 43.0,
        }
    }
}

/// Times in seconds; `from >= to` means the whole recording. Voiceless frames do not count.
impl Pitch {
    /// Chosen frequency of a frame, `None` if voiceless or above the ceiling.
    pub fn hertz(&self, frame: usize) -> Option<f64> {
        let f = self.frames.get(frame)?.candidates.first()?.frequency;
        (f > 0.0 && f < self.ceiling).then_some(f)
    }

    fn track(&self, unit: PitchUnit) -> Track<'_, impl Fn(usize) -> Option<f64> + '_> {
        Track {
            axis: &self.axis,
            value: move |i| Some(unit.from_hertz(self.hertz(i)?)),
        }
    }

    /// Nearest frame, or interpolated linearly between two voiced frames.
    pub fn value_at_time(&self, t: f64, unit: PitchUnit, interpolate: bool) -> Option<f64> {
        self.track(unit).value_at(t, interpolate)
    }

    pub fn mean(&self, from: f64, to: f64, unit: PitchUnit) -> Option<f64> {
        self.track(unit).mean(from, to, true)
    }

    pub fn standard_deviation(&self, from: f64, to: f64, unit: PitchUnit) -> Option<f64> {
        self.track(unit).standard_deviation(from, to, true)
    }

    pub fn quantile(&self, from: f64, to: f64, q: f64, unit: PitchUnit) -> Option<f64> {
        self.track(unit).quantile(from, to, q)
    }

    /// With parabolic interpolation between frames, as in Praat's voice report.
    pub fn minimum(&self, from: f64, to: f64, unit: PitchUnit) -> Option<f64> {
        self.track(unit).minimum(from, to, true)
    }

    /// With parabolic interpolation between frames, as in Praat's voice report.
    pub fn maximum(&self, from: f64, to: f64, unit: PitchUnit) -> Option<f64> {
        self.track(unit).maximum(from, to, true)
    }
}
