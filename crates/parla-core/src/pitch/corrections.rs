//! A person's corrections of the contour: what Praat's PitchEditor does (PitchArea.cpp and `Pitch_step`, by Paul
//! Boersma), kept as data apart from the analysis.
use super::{log2, Candidate, Pitch};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};

/// The candidate that a person chose in one frame. With times instead of its number, so that it can move with the sound
/// and go to an analysis with other frames.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Correction {
    /// What the frame stands for: half a time step on each side of its centre.
    pub from: f64,
    pub to: f64,
    /// 0 = the voiceless one.
    pub frequency: f64,
}

/// A change of the whole contour. The frequencies are no candidates any more.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Step {
    KillOctaveJumps,
    Interpolate,
    /// Hz
    Smooth {
        bandwidth: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PitchEdits {
    /// In order of time, one for each corrected frame.
    pub corrections: Vec<Correction>,
    /// Made after the corrections, in this order.
    #[serde(default)]
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Move {
    OctaveUp,
    OctaveDown,
    FifthUp,
    FifthDown,
    Unvoice,
    /// Gives voiceless frames their best voiced candidate. Not in Praat.
    Voice,
    /// Takes the corrections back. Not in Praat.
    Measured,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PitchChange {
    /// `candidate` is its place in the frame of the analysis, from 0.
    Choose { frame: usize, candidate: usize },
    #[serde(untagged)]
    Move {
        #[serde(rename = "move")]
        by: Move,
        from: f64,
        to: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChangedPitch {
    pub edits: PitchEdits,
    /// Frames that have another candidate now.
    pub changed: usize,
    /// Frames that the move was for, but without a candidate there.
    pub without: usize,
}

/// Where the value of a frame comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Measured = 0,
    /// Chosen by a person.
    Corrected = 1,
    /// Changed by a step.
    Computed = 2,
}

/// A stored frequency is that of a candidate if it differs by less than this, relative. Candidates are much further
/// apart; the analysis itself gives the same number each time.
const SAME: f64 = 1e-6;

/// The times of a frame differ by less than this from those in its correction, in seconds.
const SAME_TIME: f64 = 1e-6;

/// In another analysis, the same candidate differs by less than this, relative: more than settings or a changed sound
/// nearby make of it, and far from a fifth or an octave.
const SIMILAR: f64 = 0.05;

/// `Pitch_step` in the PitchEditor looks for candidates at most so far from the frequency it wants, relative.
const NEAR: f64 = 0.1;

impl Pitch {
    fn correction(&self, frame: usize, candidate: usize) -> Correction {
        let (t, half) = (self.axis.x(frame), 0.5 * self.axis.dx);
        Correction {
            from: t - half,
            to: t + half,
            frequency: self.frames[frame].candidates[candidate].frequency,
        }
    }

    /// The candidate of a frame that is nearest to a frequency, if one is so near, relative.
    fn nearest_candidate(&self, frame: usize, frequency: f64, near: f64) -> Option<usize> {
        let candidates = &self.frames.get(frame)?.candidates;
        let distance = |c: &Candidate| (c.frequency - frequency).abs();
        let near = |c: &Candidate| distance(c) <= near * frequency.abs();
        let all = candidates.iter().enumerate().filter(|(_, c)| near(c));
        all.min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)))
            .map(|(i, _)| i)
    }

    fn nearest_frame(&self, t: f64) -> Option<usize> {
        let frame = usize::try_from(self.axis.nearest_index(t)).ok()?;
        (frame < self.frames.len()).then_some(frame)
    }

    /// For corrections that were made in another analysis, or whose times were moved: the corrections for this one, and
    /// those that found no candidate anywhere.
    pub fn fitting(&self, corrections: &[Correction]) -> (Vec<Correction>, Vec<Correction>) {
        let mut ordered = corrections.to_vec();
        ordered.sort_by(|a, b| a.from.total_cmp(&b.from));
        let mut choices: Vec<Option<usize>> = vec![None; self.frames.len()];
        let mut lost = Vec::new();
        let mut between = Vec::new();
        for correction in ordered {
            let Correction {
                from,
                to,
                frequency,
            } = correction;
            // Nothing is left of a frame that was cut out.
            let stretch = from.is_finite() && to.is_finite() && from < to;
            if !stretch {
                lost.push(correction);
                continue;
            }
            // The end belongs to the next one.
            let frames = self.axis.window(from, to);
            let frames = frames.start..frames.end - usize::from(self.ends_at(&frames, to));
            if frames.is_empty() {
                between.push(correction);
                continue;
            }
            let mut fits = false;
            for frame in frames {
                if let Some(candidate) = self.nearest_candidate(frame, frequency, SIMILAR) {
                    choices[frame] = Some(candidate);
                    fits = true;
                }
            }
            if !fits {
                lost.push(correction);
            }
        }
        for correction in between {
            let middle = 0.5 * (correction.from + correction.to);
            match self.nearest_frame(middle) {
                Some(frame) if choices[frame].is_some() => {}
                Some(frame) => match self.nearest_candidate(frame, correction.frequency, SIMILAR) {
                    Some(candidate) => choices[frame] = Some(candidate),
                    None => lost.push(correction),
                },
                None => lost.push(correction),
            }
        }
        lost.sort_by(|a, b| a.from.total_cmp(&b.from));
        let choices = choices.iter().map(|c| c.unwrap_or(0));
        (self.corrections(choices), lost)
    }

    fn ends_at(&self, frames: &std::ops::Range<usize>, t: f64) -> bool {
        !frames.is_empty() && (self.axis.x(frames.end - 1) - t).abs() < SAME_TIME
    }

    fn corrections(&self, choices: impl Iterator<Item = usize>) -> Vec<Correction> {
        let chosen = choices.enumerate().filter(|&(_, choice)| choice > 0);
        chosen
            .map(|(frame, choice)| self.correction(frame, choice))
            .collect()
    }

    /// For each frame the place of the candidate that is chosen with these corrections; 0 where there is none. An error
    /// if one was made in another analysis.
    pub fn choices(&self, corrections: &[Correction]) -> Result<Vec<usize>> {
        let mut choices = vec![0; self.frames.len()];
        let mut lost = 0;
        for correction in corrections {
            let frame = self.nearest_frame(0.5 * (correction.from + correction.to));
            let same = frame.and_then(|frame| {
                let candidate = self.nearest_candidate(frame, correction.frequency, SAME)?;
                let here = self.correction(frame, candidate);
                let near = |a: f64, b: f64| (a - b).abs() < SAME_TIME;
                let same = near(here.from, correction.from) && near(here.to, correction.to);
                same.then_some((frame, candidate))
            });
            match same {
                Some((frame, candidate)) => choices[frame] = candidate,
                None => lost += 1,
            }
        }
        if lost > 0 {
            return Err(Error::Setting(format!(
                "{lost} of {} pitch corrections do not fit this pitch analysis. The recording or the pitch settings are not \
                 those with which they were made.",
                corrections.len()
            )));
        }
        Ok(choices)
    }

    /// The contour with a person's edits, and for each frame where its value comes from.
    pub fn edited(&self, edits: &PitchEdits) -> Result<(Pitch, Vec<Origin>)> {
        let choices = self.choices(&edits.corrections)?;
        let mut pitch = self.clone();
        for (frame, &choice) in pitch.frames.iter_mut().zip(&choices) {
            if choice > 0 {
                frame.candidates.swap(0, choice);
            }
        }
        let corrected = |&choice: &usize| match choice {
            0 => Origin::Measured,
            _ => Origin::Corrected,
        };
        let mut origins: Vec<Origin> = choices.iter().map(corrected).collect();
        for step in &edits.steps {
            let next = match step {
                Step::KillOctaveJumps => pitch.without_octave_jumps(),
                Step::Interpolate => pitch.interpolated(),
                Step::Smooth { bandwidth } => pitch.smooth(*bandwidth)?,
            };
            for (i, origin) in origins.iter_mut().enumerate() {
                if next.hertz(i) != pitch.hertz(i) {
                    *origin = Origin::Computed;
                }
            }
            pitch = next;
        }
        Ok((pitch, origins))
    }

    /// The edits after another change. `octave_cost` is that of the analysis; `Move::Voice` needs it.
    pub fn change(
        &self,
        edits: &PitchEdits,
        change: PitchChange,
        octave_cost: f64,
    ) -> Result<ChangedPitch> {
        let mut choices = self.choices(&edits.corrections)?;
        let (mut changed, mut without) = (0, 0);
        match change {
            PitchChange::Choose { frame, candidate } => {
                let candidates = self.frames.get(frame).map_or(0, |f| f.candidates.len());
                if candidate >= candidates {
                    return Err(Error::Setting(format!(
                        "The pitch analysis has no candidate {} in frame {}.",
                        candidate.saturating_add(1),
                        frame.saturating_add(1)
                    )));
                }
                if choices[frame] != candidate {
                    choices[frame] = candidate;
                    changed = 1;
                }
            }
            PitchChange::Move { by, from, to } => {
                for i in self.axis.window(from, to) {
                    match self.moved(i, choices[i], by, octave_cost) {
                        Some(choice) if choice != choices[i] => {
                            choices[i] = choice;
                            changed += 1;
                        }
                        Some(_) => {}
                        None => without += 1,
                    }
                }
            }
        }
        Ok(ChangedPitch {
            edits: PitchEdits {
                corrections: self.corrections(choices.into_iter()),
                steps: edits.steps.clone(),
            },
            changed,
            without,
        })
    }

    /// Which candidate a frame has after a move; the same if the move is not for it. `None` if there is none to move to.
    fn moved(&self, frame: usize, choice: usize, by: Move, octave_cost: f64) -> Option<usize> {
        let candidates = &self.frames[frame].candidates;
        let voiced = |c: &Candidate| c.frequency > 0.0 && c.frequency < self.ceiling;
        let current = candidates[choice];
        let factor = match by {
            Move::Measured => return Some(0),
            Move::Unvoice if current.frequency == 0.0 => return Some(choice),
            // Every frame has the voiceless candidate.
            Move::Unvoice => return candidates.iter().rposition(|c| c.frequency == 0.0),
            Move::Voice if voiced(&current) => return Some(choice),
            Move::Voice => {
                // As the path finder judges a candidate by itself.
                let score =
                    |c: &Candidate| c.strength - octave_cost * log2(self.ceiling / c.frequency);
                let voiced = candidates.iter().enumerate().filter(|(_, c)| voiced(c));
                return voiced
                    .max_by(|a, b| score(a.1).total_cmp(&score(b.1)))
                    .map(|(i, _)| i);
            }
            Move::OctaveUp => 2.0,
            Move::OctaveDown => 0.5,
            Move::FifthUp => 1.5,
            Move::FifthDown => 1.0 / 1.5,
        };
        if !voiced(&current) {
            return Some(choice);
        }
        // `Pitch_step`
        let target = current.frequency * factor;
        let lowest = (1.0 - NEAR) * target;
        let highest = ((1.0 + NEAR) * target).min(self.ceiling);
        let mut nearest = None;
        let mut nearest_distance = self.ceiling;
        for (i, candidate) in candidates.iter().enumerate() {
            let f = candidate.frequency;
            let distance = (f - target).abs();
            if i != choice && f > lowest && f < highest && distance < nearest_distance {
                nearest = Some(i);
                nearest_distance = distance;
            }
        }
        nearest
    }
}
