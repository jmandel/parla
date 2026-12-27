//! Which candidate wins in each frame: `Pitch_pathFinder` (Pitch.cpp), by Paul Boersma.
use super::{log2, Candidate, Pitch};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};

/// Praat's form "Path finder...", with its standard values.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathFinder {
    pub silence_threshold: f64,
    pub voicing_threshold: f64,
    pub octave_cost: f64,
    pub octave_jump_cost: f64,
    pub voiced_unvoiced_cost: f64,
    pub ceiling: f64,
    /// Also finds paths through candidates up to twice the ceiling; the frames where one of them wins become voiceless.
    pub pull_formants: bool,
}

impl Default for PathFinder {
    fn default() -> Self {
        PathFinder {
            silence_threshold: 0.03,
            voicing_threshold: 0.45,
            octave_cost: 0.01,
            octave_jump_cost: 0.35,
            voiced_unvoiced_cost: 0.14,
            ceiling: 600.0,
            pull_formants: false,
        }
    }
}

/// Strength of the voiceless candidate.
pub(crate) fn unvoiced_strength(
    intensity: f64,
    silence_threshold: f64,
    voicing_threshold: f64,
) -> f64 {
    let silence = if silence_threshold <= 0.0 {
        0.0
    } else {
        2.0 - intensity / (silence_threshold / (1.0 + voicing_threshold))
    };
    voicing_threshold + silence.max(0.0)
}

impl PathFinder {
    fn check(&self) -> Result<()> {
        let costs = [
            self.silence_threshold,
            self.voicing_threshold,
            self.octave_cost,
            self.octave_jump_cost,
            self.voiced_unvoiced_cost,
        ];
        if !costs.iter().all(|x| x.is_finite()) {
            return Err(Error::Setting(
                "Thresholds and costs must be numbers.".into(),
            ));
        }
        check_ceiling(self.ceiling)
    }
}

fn check_ceiling(ceiling: f64) -> Result<()> {
    if ceiling > 0.0 && ceiling.is_finite() {
        Ok(())
    } else {
        Err(Error::Setting("The pitch ceiling must be positive.".into()))
    }
}

impl Pitch {
    /// Chosen frequencies from the ceiling on count as voiceless; candidates and choices stay.
    pub fn set_ceiling(&mut self, ceiling: f64) -> Result<()> {
        check_ceiling(ceiling)?;
        self.ceiling = ceiling;
        Ok(())
    }

    /// Chooses anew among the candidates that are there. In a new analysis with these settings there can be others.
    pub fn find_path(&mut self, finder: &PathFinder) -> Result<()> {
        finder.check()?;
        self.follow(finder);
        Ok(())
    }

    pub(super) fn follow(&mut self, finder: &PathFinder) {
        let ceiling = finder.ceiling;
        self.ceiling = ceiling;
        let highest = if finder.pull_formants {
            2.0 * ceiling
        } else {
            ceiling
        };
        let voiced = |c: &Candidate| c.frequency > 0.0 && c.frequency < highest;
        let time_step_correction = 0.01 / self.axis.dx;
        let octave_jump_cost = finder.octave_jump_cost * time_step_correction;
        let voicing_change_cost = finder.voiced_unvoiced_cost * time_step_correction;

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
        for frame in &self.frames {
            let unvoiced = unvoiced_strength(
                frame.intensity,
                finder.silence_threshold,
                finder.voicing_threshold,
            );
            std::mem::swap(&mut scores, &mut previous_scores);
            scores.clear();
            for candidate in &frame.candidates {
                let local = if voiced(candidate) {
                    candidate.strength - finder.octave_cost * log2(ceiling / candidate.frequency)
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
        for frame in self.frames.iter_mut().rev() {
            let Some(origins_of_frame) = origins.len().checked_sub(frame.candidates.len()) else {
                return;
            };
            let origin = origins.get(origins_of_frame + place).copied().unwrap_or(0);
            origins.truncate(origins_of_frame);
            if place < frame.candidates.len() {
                frame.candidates.swap(0, place);
            }
            place = origin as usize;
        }

        if finder.pull_formants {
            for frame in &mut self.frames {
                let above = |c: &Candidate| c.frequency > ceiling && c.frequency < highest;
                if frame.candidates.first().is_some_and(above) {
                    let voiceless = frame.candidates.iter().position(|c| c.frequency == 0.0);
                    if let Some(i) = voiceless {
                        frame.candidates.swap(0, i);
                    }
                }
            }
        }
    }
}
