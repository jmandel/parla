//! A person's corrections of the pulses: Praat's "Add point at cursor", "Remove point(s)" and "Remove points between"
//! (PointProcess.cpp, by Paul Boersma), kept as data apart from the analysis.
use super::Pulses;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};

/// What counts are the measured pulses without `removed` and with `added`. Seconds, ascending.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PulseEdits {
    pub removed: Vec<f64>,
    pub added: Vec<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PulseChange {
    Add(f64),
    /// The pulse that is nearest to a time.
    RemoveNear(f64),
    /// Including pulses at the very ends.
    Remove {
        from: f64,
        to: f64,
    },
    /// Takes the changes back.
    Measured {
        from: f64,
        to: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChangedPulses {
    pub edits: PulseEdits,
    /// Pulses added or gone.
    pub changed: usize,
}

/// Times closer than this are the same. The analysis gives the same numbers each time; a period is longer than 10^4 times
/// this.
const SAME: f64 = 1e-9;

/// Of a voice, in seconds.
const LONGEST_PERIOD: f64 = 0.02;

/// Whether one of the ascending times is this one.
fn holds(times: &[f64], t: f64) -> bool {
    let next = times.partition_point(|&x| x < t - SAME);
    times.get(next).is_some_and(|&x| x <= t + SAME)
}

fn sort(times: &mut Vec<f64>) {
    times.sort_by(f64::total_cmp);
    times.dedup_by(|a, b| *a - *b <= SAME);
}

impl Pulses {
    /// The pulse nearest to a time, if it is within a quarter of the shorter period beside it.
    fn near(&self, t: f64) -> Option<f64> {
        let i = self.nearest_index(t)?;
        let pulse = self.times[i];
        let neighbours = [i.checked_sub(1), Some(i + 1)].into_iter().flatten();
        let periods = neighbours.filter_map(|k| Some((self.times.get(k)? - pulse).abs()));
        let period = periods.fold(LONGEST_PERIOD, f64::min);
        ((pulse - t).abs() <= 0.25 * period).then_some(pulse)
    }

    /// For edits that were made in another analysis, or whose times were moved: the edits for this one, and the removed
    /// pulses that it does not have.
    pub fn fitting(&self, edits: &PulseEdits) -> (PulseEdits, Vec<f64>) {
        let mut fitting = PulseEdits::default();
        let mut lost = Vec::new();
        for &t in &edits.removed {
            match self.near(t) {
                Some(pulse) => fitting.removed.push(pulse),
                None => lost.push(t),
            }
        }
        sort(&mut fitting.removed);
        // One that the analysis finds itself now does not have to be added.
        let kept = self.with(&fitting);
        let added = edits.added.iter().copied();
        fitting.added = added
            .filter(|&t| t.is_finite() && kept.near(t).is_none())
            .collect();
        for times in [&mut fitting.added, &mut lost] {
            sort(times);
        }
        (fitting, lost)
    }

    /// The edits in order, without removed pulses that this analysis does not have, and those apart.
    fn exactly(&self, edits: &PulseEdits) -> (PulseEdits, Vec<f64>) {
        let (mut removed, mut lost): (Vec<f64>, Vec<f64>) =
            edits.removed.iter().partition(|&&t| holds(&self.times, t));
        let mut added: Vec<f64> = edits
            .added
            .iter()
            .copied()
            .filter(|t| t.is_finite())
            .collect();
        for times in [&mut removed, &mut lost, &mut added] {
            sort(times);
        }
        (PulseEdits { removed, added }, lost)
    }

    fn checked(&self, edits: &PulseEdits) -> Result<PulseEdits> {
        let (fitting, lost) = self.exactly(edits);
        if lost.is_empty() {
            return Ok(fitting);
        }
        Err(Error::Setting(format!(
            "{} of {} removed pulses are not in this voice analysis. The recording or the voice settings are not those with \
             which they were removed.",
            lost.len(),
            edits.removed.len()
        )))
    }

    /// The pulses with a person's edits. An error if one belongs to another analysis.
    pub fn edited(&self, edits: &PulseEdits) -> Result<Pulses> {
        let edits = self.checked(edits)?;
        Ok(self.with(&edits))
    }

    fn with(&self, edits: &PulseEdits) -> Pulses {
        let kept = self.times.iter().copied();
        let mut times: Vec<f64> = kept.filter(|&t| !holds(&edits.removed, t)).collect();
        let added = edits.added.iter().filter(|&&t| !holds(&times, t));
        let added: Vec<f64> = added.copied().collect();
        times.extend(added);
        times.sort_by(f64::total_cmp);
        Pulses { times, ..*self }
    }

    pub fn change(&self, edits: &PulseEdits, change: PulseChange) -> Result<ChangedPulses> {
        let mut edits = self.checked(edits)?;
        let before = self.with(&edits).times;
        let mut changed = 0;
        let numbers = match change {
            PulseChange::Add(t) | PulseChange::RemoveNear(t) => [t, t],
            PulseChange::Remove { from, to } | PulseChange::Measured { from, to } => [from, to],
        };
        if !numbers.iter().all(|t| t.is_finite()) {
            return Err(Error::Setting(
                "The time of a pulse must be a number.".into(),
            ));
        }
        let mut remove = |gone: &[f64]| {
            for &t in gone {
                edits.added.retain(|&x| (x - t).abs() > SAME);
                if holds(&self.times, t) {
                    edits.removed.push(t);
                }
            }
            gone.len()
        };
        match change {
            PulseChange::Add(t) if holds(&before, t) => {}
            PulseChange::Add(t) => {
                if holds(&edits.removed, t) {
                    edits.removed.retain(|&x| (x - t).abs() > SAME);
                } else {
                    edits.added.push(t);
                }
                changed = 1;
            }
            PulseChange::RemoveNear(t) => {
                let pulses = Pulses {
                    times: before,
                    ..*self
                };
                if let Some(i) = pulses.nearest_index(t) {
                    changed = remove(&pulses.times[i..=i]);
                }
            }
            PulseChange::Remove { from, to } => {
                let begin = before.partition_point(|&x| x < from);
                let end = before.partition_point(|&x| x <= to);
                changed = remove(&before[begin..end.max(begin)]);
            }
            PulseChange::Measured { from, to } => {
                let outside = |t: &f64| !(from..=to).contains(t);
                let all = edits.removed.len() + edits.added.len();
                edits.removed.retain(outside);
                edits.added.retain(outside);
                changed = all - edits.removed.len() - edits.added.len();
            }
        }
        sort(&mut edits.removed);
        sort(&mut edits.added);
        Ok(ChangedPulses { edits, changed })
    }
}
