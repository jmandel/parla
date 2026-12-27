//! Praat's "Track": fon/Formant.cpp, and `NUM_viterbi_multi` (melder/NUMinterpol.cpp), by Paul Boersma.
use super::{Formant, FormantFrame};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};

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

impl Formant {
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
}
