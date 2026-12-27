//! Harmonics-to-noise ratio: `Sound_to_Harmonicity.cpp`, `Harmonicity.cpp`, by Paul Boersma.
use crate::pitch::{Analysis, AnalysisPlan, Pitch};
use crate::track::{Accumulator, Track};
use crate::{Error, Result, Sampled, Sound};
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarmonicitySettings {
    /// Otherwise autocorrelation, for which Praat's standard is 4.5 periods per window (at least 3).
    pub cross_correlation: bool,
    pub time_step: f64,
    pub floor: f64,
    pub silence_threshold: f64,
    pub periods_per_window: f64,
}

impl Default for HarmonicitySettings {
    fn default() -> Self {
        HarmonicitySettings {
            cross_correlation: true,
            time_step: 0.01,
            floor: 75.0,
            silence_threshold: 0.1,
            periods_per_window: 1.0,
        }
    }
}

/// `None` = silent frame (Praat's -200 dB).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Harmonicity {
    pub axis: Sampled,
    pub db: Vec<Option<f64>>,
}

pub fn analyse(sound: &Sound, settings: &HarmonicitySettings) -> Result<Harmonicity> {
    let plan = Plan::new(sound, settings)?;
    plan.0.analyse(sound).map(Harmonicity::from_pitch)
}

/// An analysis divided into jobs, as `pitch::Plan`. Its jobs are for [`compute`], which is that of pitch.
pub struct Plan(AnalysisPlan);

pub use crate::pitch::compute;

impl Plan {
    pub fn new(sound: &Sound, settings: &HarmonicitySettings) -> Result<Plan> {
        let s = settings;
        if s.time_step <= 0.0 {
            return Err(Error::Setting("The time step must be positive.".into()));
        }
        if !s.cross_correlation && s.periods_per_window < 3.0 {
            return Err(Error::Setting(
                "There must be at least 3 periods per window.".into(),
            ));
        }
        let analysis = Analysis {
            cross: s.cross_correlation,
            accurate: true,
            periods_per_window: s.periods_per_window,
            time_step: Some(s.time_step),
            floor: s.floor,
            ceiling: 0.5 / sound.axis.dx,
            max_candidates: 15,
            silence_threshold: s.silence_threshold,
            voicing_threshold: 0.0,
            octave_cost: 0.0,
            octave_jump_cost: 0.0,
            voiced_unvoiced_cost: 0.0,
            strongest_only: true,
        };
        AnalysisPlan::new(sound, analysis, None).map(Plan)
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
    pub fn finish(&self, parts: &[Vec<f64>]) -> Result<Harmonicity> {
        self.0.finish(parts).map(Harmonicity::from_pitch)
    }
}

/// `r` is the part of the energy that is periodic. Within ±150 dB.
fn from_correlation(r: f64) -> f64 {
    if r <= 1e-15 {
        -150.0
    } else if r > 1.0 - 1e-15 {
        150.0
    } else {
        10.0 * (r / (1.0 - r)).log10()
    }
}

impl Harmonicity {
    fn from_pitch(pitch: Pitch) -> Self {
        let db = pitch.frames.iter().map(|frame| {
            let best = frame.candidates[0];
            (best.frequency > 0.0).then(|| from_correlation(best.strength))
        });
        Harmonicity {
            axis: pitch.axis,
            db: db.collect(),
        }
    }

    /// Over the frames with centres in the range that are not silent. `from >= to` means the whole recording.
    pub fn mean(&self, from: f64, to: f64) -> Option<f64> {
        let track = Track {
            axis: &self.axis,
            value: |i| self.db.get(i).copied().flatten(),
        };
        let values = track.sorted(from, to);
        let sum: Accumulator = values.iter().copied().collect();
        (!values.is_empty()).then(|| sum.value() / values.len() as f64)
    }
}
