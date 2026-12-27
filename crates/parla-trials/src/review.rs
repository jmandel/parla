//! Which trials a person should look at, why, and which of them can be settled together.
use crate::{
    free_speech::{median, CheckError},
    order::{self, OrderSuggestion},
    quality::ratio,
    session::{Session, Settings, TrialSettings, Voice},
    trial::{Measurement, Summary},
    wave_viewer::LOWEST_ORDER,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DoubtKind {
    Missing,
    Jump,
    Short,
    Long,
    Early,
    Late,
    Range,
    Edges,
    Order,
    Unlike,
    Clipped,
    Noise,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Doubt {
    pub kind: DoubtKind,
    pub reason: String,
    pub confidence: f64,
}

/// What the speaker's other repetitions of the word lead one to expect in this trial.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Expected {
    pub f1: Option<f64>,
    pub f2: Option<f64>,
    /// Of the logarithms, robust.
    pub spread_f1: f64,
    pub spread_f2: f64,
    pub duration: Option<f64>,
    pub spread_duration: f64,
    pub voicing: Option<f64>,
    pub spread_voicing: f64,
    /// Median estimated probability that the values of these repetitions are right. Where it is low, as at a wrong LPC order,
    /// their agreement proves nothing.
    pub believable: f64,
    /// Whether most of them have a second voiced sound, as when a held vowel is broken off and taken up again.
    pub second_voice: bool,
    pub voice: Option<Voice>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    pub trial: usize,
    pub doubts: Vec<Doubt>,
    pub weight: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub id: String,
    pub kind: DoubtKind,
    pub vowel: Option<String>,
    pub title: String,
    pub trials: Vec<usize>,
    pub remedy: Option<Remedy>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Remedy {
    Vowel {
        vowel: String,
        settings: PartialVowel,
        reason: String,
    },
    Trials {
        settings: BTreeMap<usize, TrialSettings>,
        reason: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartialVowel {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nlpc: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub measurements: Vec<Option<Measurement>>,
    pub queue: Vec<QueueItem>,
    pub groups: Vec<Group>,
    pub checks: BTreeMap<CheckError, usize>,
}

/// A session with the results that have arrived.
#[derive(Debug, Clone, Default)]
pub struct Desk {
    pub session: Session,
    summaries: Vec<Option<Summary>>,
    measurements: Vec<Option<Measurement>>,
}

/// Repetitions of a word on each side that a trial is compared with: near enough in time that adaptation, which
/// is what these experiments are about, does not count as a difference.
const NEIGHBOURS: usize = 10;
/// Fewer than this say nothing about what is usual.
const ENOUGH: usize = 6;

/// Trials are in the queue from this probability that something is wrong with them.
const QUEUED: f64 = 0.2;

impl Desk {
    pub fn new(session: Session) -> Desk {
        let n = session.trials.len();
        Desk {
            session,
            summaries: vec![None; n],
            measurements: vec![None; n],
        }
    }

    fn index(&self, trial: usize) -> Option<usize> {
        self.session
            .trials
            .binary_search_by_key(&trial, |t| t.number)
            .ok()
    }

    pub fn add_summary(&mut self, summary: Summary) {
        if let Some(i) = self.index(summary.trial) {
            self.summaries[i] = Some(summary);
        }
    }

    pub fn add_measurement(&mut self, measurement: Measurement) {
        if let Some(i) = self.index(measurement.trial) {
            self.measurements[i] = Some(measurement);
        }
    }

    /// Of the trial at position `i`.
    pub fn measurement(&self, i: usize) -> Option<&Measurement> {
        self.measurements.get(i)?.as_ref()
    }

    pub fn suggest_order(&self, vowel: &str, settings: &Settings) -> Option<OrderSuggestion> {
        let used: Vec<order::Seen> = (0..self.session.trials.len())
            .filter(|i| {
                let t = &self.session.trials[*i];
                t.vowel == vowel && settings.trial(t.number).bad != Some(true)
            })
            .filter_map(|i| Some((self.summaries[i].as_ref()?, self.measurements[i].as_ref())))
            .collect();
        order::suggest(vowel, &used, settings.voice)
    }

    /// What is usual around trial `i` (a position, not a number).
    fn expected(&self, i: usize, voice: Option<Voice>) -> Expected {
        let own = &self.session.trials[i];
        let good = |j: usize| {
            self.measurements[j]
                .as_ref()
                .filter(|m| !m.bad && m.f1.is_some())
        };
        let same =
            |j: &usize| *j != i && good(*j).is_some() && self.session.trials[*j].word == own.word;
        let before = (0..i).rev().filter(same).take(NEIGHBOURS);
        let after = (i + 1..self.session.trials.len())
            .filter(same)
            .take(NEIGHBOURS);
        let near: Vec<&Measurement> = before.chain(after).filter_map(good).collect();
        let mut expected = Expected {
            voice,
            ..Default::default()
        };
        if near.len() < ENOUGH {
            return expected;
        }
        // Differences smaller than these are never remarkable.
        let usual = |f: &dyn Fn(&Measurement) -> Option<f64>, least: f64| {
            let mut all: Vec<f64> = near.iter().filter_map(|m| f(m)).collect();
            let middle = median(&mut all)?;
            let mut distances: Vec<f64> = all.iter().map(|x| (x - middle).abs()).collect();
            Some((middle, (1.4826 * median(&mut distances)?).max(least)))
        };
        if let Some((m, s)) = usual(&|m| m.f1.map(f64::ln), 0.03) {
            (expected.f1, expected.spread_f1) = (Some(m.exp()), s);
        }
        if let Some((m, s)) = usual(&|m| m.f2.map(f64::ln), 0.02) {
            (expected.f2, expected.spread_f2) = (Some(m.exp()), s);
        }
        if let Some((m, s)) = usual(&|m| m.duration.filter(|d| *d > 0.0).map(f64::ln), 0.12) {
            (expected.duration, expected.spread_duration) = (Some(m.exp()), s);
        }
        let mut believable: Vec<f64> = near
            .iter()
            .map(|m| order::believable(&m.evidence.quality, m.used.nlpc, voice))
            .collect();
        expected.believable = median(&mut believable).unwrap_or(0.0);
        let second = near
            .iter()
            .filter(|m| m.evidence.second_voice.is_some())
            .count();
        expected.second_voice = 2 * second > near.len();
        if let Some((m, s)) = usual(&|m| Some(m.evidence.voicing), 0.04) {
            (expected.voicing, expected.spread_voicing) = (Some(m), s);
        }
        expected
    }

    /// For `fixes::propose`.
    pub fn expected_of(&self, trial: usize, settings: &Settings) -> Expected {
        self.index(trial)
            .map_or_else(Expected::default, |i| self.expected(i, settings.voice))
    }

    pub fn doubts_of(&self, trial: usize, settings: &Settings) -> Vec<Doubt> {
        self.index(trial)
            .map_or_else(Vec::new, |i| self.doubts(i, settings))
    }

    fn doubts(&self, i: usize, settings: &Settings) -> Vec<Doubt> {
        let Some(m) = &self.measurements[i] else {
            return Vec::new();
        };
        let expected = self.expected(i, settings.voice);
        let mut doubts = judge(m, &expected, self.session.stimulus_duration);
        doubts.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
        doubts
    }

    pub fn review(&self, settings: &Settings) -> Review {
        let mut queue = Vec::new();
        let mut checks = BTreeMap::new();
        for (i, trial) in self.session.trials.iter().enumerate() {
            let Some(m) = &self.measurements[i] else {
                continue;
            };
            if let Some(check) = m.check {
                *checks.entry(check).or_insert(0) += 1;
            }
            if m.bad || settings.trial(trial.number).checked == Some(true) {
                continue;
            }
            let doubts = self.doubts(i, settings);
            let wrong = 1.0 - doubts.iter().map(|d| 1.0 - d.confidence).product::<f64>();
            if wrong < QUEUED {
                continue;
            }
            let weight = wrong * self.possible_error(i, m, settings);
            queue.push(QueueItem {
                trial: trial.number,
                doubts,
                weight,
            });
        }
        queue.sort_by(|a, b| b.weight.total_cmp(&a.weight));
        Review {
            measurements: self.measurements.clone(),
            groups: self.groups(&queue, settings),
            queue,
            checks,
        }
    }

    /// How far the value may be off, in per cent.
    fn possible_error(&self, i: usize, m: &Measurement, settings: &Settings) -> f64 {
        let expected = self.expected(i, settings.voice);
        let mut largest: f64 = 0.0;
        for (own, others) in [
            (m.f1, [expected.f1, m.evidence.at_suggested_edges[0]]),
            (m.f2, [expected.f2, m.evidence.at_suggested_edges[1]]),
        ] {
            if own.is_none() {
                return 100.0;
            }
            for other in others {
                largest = largest.max(ratio(own, other).unwrap_or(0.0));
            }
        }
        (100.0 * largest).clamp(2.0, 100.0)
    }

    fn groups(&self, queue: &[QueueItem], settings: &Settings) -> Vec<Group> {
        let vowel_of = |trial: usize| {
            self.index(trial)
                .map(|i| self.session.trials[i].vowel.clone())
        };
        let mut members: BTreeMap<(DoubtKind, String), Vec<(usize, f64)>> = BTreeMap::new();
        for item in queue {
            for d in &item.doubts {
                let vowel = vowel_of(item.trial).unwrap_or_default();
                members
                    .entry((d.kind, vowel))
                    .or_default()
                    .push((item.trial, item.weight * d.confidence));
            }
        }
        let mut groups: Vec<(f64, Group)> = members
            .into_iter()
            .map(|((kind, vowel), trials)| {
                let effect = trials.iter().map(|t| t.1).sum();
                let trials: Vec<usize> = trials.into_iter().map(|t| t.0).collect();
                let remedy = self.remedy(kind, &vowel, &trials, settings);
                let group = Group {
                    id: format!("{kind:?} {vowel}").to_lowercase(),
                    kind,
                    title: title(kind, &vowel, trials.len()),
                    vowel: Some(vowel),
                    trials,
                    remedy,
                };
                (effect, group)
            })
            .collect();
        groups.sort_by(|a, b| b.0.total_cmp(&a.0));
        groups.into_iter().map(|g| g.1).collect()
    }

    fn remedy(
        &self,
        kind: DoubtKind,
        vowel: &str,
        trials: &[usize],
        settings: &Settings,
    ) -> Option<Remedy> {
        let current = settings.vowels.get(vowel).copied().unwrap_or_default();
        let suggestion = || self.suggest_order(vowel, settings);
        match kind {
            DoubtKind::Jump | DoubtKind::Order | DoubtKind::Range if trials.len() > 1 => {
                let s = suggestion()?;
                (s.nlpc != current.nlpc && s.confidence > 0.5).then(|| Remedy::Vowel {
                    vowel: vowel.to_string(),
                    settings: PartialVowel {
                        nlpc: Some(s.nlpc),
                        threshold: None,
                    },
                    reason: format!(
                        "Order {} instead of {} for all of {vowel}: {}",
                        s.nlpc, current.nlpc, s.reason
                    ),
                })
            }
            DoubtKind::Missing | DoubtKind::Short if trials.len() > 1 => {
                let s = suggestion()?;
                (s.threshold < current.threshold).then(|| Remedy::Vowel {
                    vowel: vowel.to_string(),
                    settings: PartialVowel {
                        nlpc: None,
                        threshold: Some(s.threshold),
                    },
                    reason: format!(
                        "Threshold {} instead of {}: these vowels are quieter than the threshold",
                        s.threshold, current.threshold
                    ),
                })
            }
            DoubtKind::Edges => {
                // For every trial of the vowel, so that all are measured in the same way.
                let mut marked = BTreeMap::new();
                for (t, summary) in self.session.trials.iter().zip(&self.summaries) {
                    let own = settings.trial(t.number);
                    if t.vowel != vowel
                        || own.onset.is_some()
                        || own.bad == Some(true)
                        || own.checked == Some(true)
                    {
                        continue;
                    }
                    if let Some((onset, offset)) = summary.as_ref().and_then(|s| s.edges.vowel()) {
                        let new = TrialSettings {
                            onset: Some(onset),
                            offset: Some(offset),
                            ..own
                        };
                        marked.insert(t.number, new);
                    }
                }
                let moved = trials.iter().filter(|t| marked.contains_key(t)).count();
                (!marked.is_empty()).then(|| Remedy::Trials {
                    reason: format!(
                        "Set the edges where the formants begin and end, in all {} trials of {vowel} without marks; that moves the value in {moved} of them by more than 5 %",
                        marked.len()
                    ),
                    settings: marked,
                })
            }
            _ => None,
        }
    }
}

fn title(kind: DoubtKind, vowel: &str, n: usize) -> String {
    let trials = if n == 1 { "trial" } else { "trials" };
    let what = match kind {
        DoubtKind::Missing => "no speech or no formants were found",
        DoubtKind::Jump => "a formant jumps",
        DoubtKind::Short => "the vowel is very short",
        DoubtKind::Long => "the vowel is very long",
        DoubtKind::Early => "the beginning may be missing",
        DoubtKind::Late => "the end may be missing",
        DoubtKind::Range => "F1 is outside 200 to 1100 Hz",
        DoubtKind::Edges => "the value depends on the edges",
        DoubtKind::Order => "the track does not follow the formants well",
        DoubtKind::Unlike => "the vowel is unlike the other repetitions",
        DoubtKind::Clipped => "the recording is too loud",
        DoubtKind::Noise => "there is a noise or another voice",
    };
    format!("In {n} {trials} of {vowel} {what}")
}

fn hertz(f: f64) -> f64 {
    f.round()
}

/// Two sizes of a value differ by this much (|ln|): the lab's own trial-to-trial spread is 2 to 5 per cent, and an error of
/// more than 10 per cent counts as a wrong value here.
const MATTERS: f64 = 0.05;

/// The probability that a value is wrong, if an independent way to get it gives one that is `apart` (|ln|) away.
fn wrong_if_apart(apart: f64) -> f64 {
    // Half at 10 per cent, nearly certain at 20.
    1.0 / (1.0 + (-(apart - 0.10) / 0.025).exp())
}

/// How far (|ln|) the value is from that at the suggested edges.
fn moved_by_edges(m: &Measurement) -> f64 {
    let one = |a, b| ratio(a, b).unwrap_or(0.0);
    let [f1, f2] = m.evidence.at_suggested_edges;
    one(m.f1, f1).max(one(m.f2, f2))
}

/// Whether the doubt about the edges is that the suggested ones give another value, rather than that no edges are sure.
pub fn asks_for_edges(m: &Measurement) -> bool {
    moved_by_edges(m) > MATTERS
}

/// Everything that can be said against a trial. Each reason says first what it means for the trial, in the words of somebody who
/// looks at it, and then the number. Only what probably changes its value, or may be a reason to leave it out,
/// has a confidence that puts it into the queue; the rest are notes.
pub fn judge(m: &Measurement, expected: &Expected, stimulus: Option<f64>) -> Vec<Doubt> {
    let mut doubts = Vec::new();
    let mut add = |kind, confidence: f64, reason: String| {
        doubts.push(Doubt {
            kind,
            reason,
            confidence: confidence.clamp(0.01, 0.99),
        });
    };
    let e = &m.evidence;
    let (Some(f1), Some(f2), Some(duration)) = (m.f1, m.f2, m.duration) else {
        let reason = match (m.onset, e.too_quiet) {
            (None, true) => "Too quiet for the amplitude threshold, so no vowel was found",
            (None, false) => "No speech found; probably no response",
            _ => "No formants found in the middle of the vowel, so there is no value",
        };
        add(DoubtKind::Missing, 0.98, reason.to_string());
        return doubts;
    };
    if e.clipped > 10 {
        add(
            DoubtKind::Clipped,
            0.7,
            format!("Recorded too loud: {} samples are cut off", e.clipped),
        );
    }
    if e.room[0] < 0.02 || m.check == Some(CheckError::Early) {
        add(
            DoubtKind::Early,
            0.9,
            "The beginning may be missing: the vowel starts with the recording".to_string(),
        );
    }
    if e.room[1] < 0.02 {
        add(
            DoubtKind::Late,
            0.9,
            "The end may be missing: the recording stops in the vowel".to_string(),
        );
    } else if m.check == Some(CheckError::Late) {
        let limit = stimulus.map_or(1.5, |s| 0.96 * s);
        add(
            DoubtKind::Late,
            0.1,
            format!("The end may be missing: the vowel goes on after {limit:.2} s"),
        );
    }
    if e.blank > 0.0 {
        let share = (100.0 * e.blank).round().max(1.0);
        let reason = format!(
            "The value rests on a part of the vowel: {share} % of its middle half has no formants"
        );
        add(DoubtKind::Missing, 0.05 + 0.7 * e.blank, reason);
    }

    // The value with better edges, and at the ends of what is plausible for them.
    let moved = moved_by_edges(m);
    if moved > MATTERS {
        let reason = format!(
            "The vowel's edges seem wrong: where the formants begin and end, {}",
            change(m, e.at_suggested_edges)
        );
        add(DoubtKind::Edges, wrong_if_apart(moved), reason);
    } else if e.edge_effect > MATTERS {
        let reason = "It is not clear where the vowel begins or ends, and the value depends on it"
            .to_string();
        add(
            DoubtKind::Edges,
            0.5 * wrong_if_apart(e.edge_effect),
            reason,
        );
    }

    // The other repetitions.
    let spreads =
        |own: f64, usual: Option<f64>, spread: f64| usual.map_or(0.0, |u| (own / u).ln() / spread);
    let away = [
        spreads(f1, expected.f1, expected.spread_f1),
        spreads(f2, expected.f2, expected.spread_f2),
    ];
    for (n, own, usual) in [(0, f1, expected.f1), (1, f2, expected.f2)] {
        let Some(usual) = usual else { continue };
        if away[n].abs() > UNLIKE {
            let reason = format!(
                "Unlike the nearby repetitions: F{} is {} Hz, in the others about {}",
                n + 1,
                hertz(own),
                hertz(usual)
            );
            let apart = (own / usual).ln().abs();
            add(DoubtKind::Unlike, wrong_if_apart(apart).max(0.2), reason);
        }
    }
    if let Some(usual) = expected.duration {
        let away = (duration / usual).ln() / expected.spread_duration;
        if away.abs() > UNLIKE {
            let ms = |s: f64| (1000.0 * s).round();
            let reason = format!(
                "Much {} than the nearby repetitions: {} ms, the others about {}",
                if duration < usual {
                    "shorter"
                } else {
                    "longer"
                },
                ms(duration),
                ms(usual)
            );
            add(
                DoubtKind::Unlike,
                if away.abs() > 1.5 * UNLIKE { 0.2 } else { 0.05 },
                reason,
            );
        }
    }
    if let Some(usual) = expected.voicing {
        if (usual - e.voicing) / expected.spread_voicing > UNLIKE {
            add(
                DoubtKind::Noise,
                0.3,
                "A noise or a creaky voice: less periodic than the nearby repetitions".to_string(),
            );
        }
    }

    if let Some(after) = e.second_voice {
        let side = if after < 0.0 { "before" } else { "after" };
        let reason = format!(
            "A second attempt or another voice: a voiced sound {:.1} s {side} the vowel",
            after.abs()
        );
        add(
            DoubtKind::Noise,
            if expected.second_voice { 0.05 } else { 0.3 },
            reason,
        );
    }
    for (n, own, over) in [(1, f1, e.over_room[0]), (2, f2, e.over_room[1])] {
        if over < FAINT {
            let reason = format!("Perhaps a hum in the recording instead of F{n}: at {} Hz the vowel hardly stands out from the room", hertz(own));
            add(DoubtKind::Noise, 0.5, reason);
        }
    }

    // What can be seen in the track. It matters if it is where the value comes from.
    for (n, step) in e.steps.iter().enumerate() {
        if *step > crate::free_speech::LARGEST_STEP {
            let inside = e.middle_steps[n] > crate::free_speech::LARGEST_STEP;
            let meaning = if inside {
                "The track breaks in the middle of the vowel"
            } else {
                "The track breaks near an edge, which does not change the value"
            };
            let reason = format!("{meaning}: F{} jumps by {} Hz", n + 1, hertz(*step));
            // One break in a long vowel does not move a median.
            let harm = if inside {
                (2.0 * e.stray).clamp(0.05, 0.6)
            } else {
                0.03
            };
            add(DoubtKind::Jump, harm, reason);
        }
    }
    match m.check {
        Some(CheckError::Short) => {
            let reason = format!("Very short for a vowel: {} ms", (1000.0 * duration).round());
            add(DoubtKind::Short, 0.4, reason);
        }
        Some(CheckError::Long) => {
            // Some experiments are about held vowels.
            let usual = expected.duration.is_some_and(|d| d > 1.0);
            let confidence = if usual { 0.03 } else { 0.2 };
            add(
                DoubtKind::Long,
                confidence,
                format!("Very long for a vowel: {duration:.1} s"),
            );
        }
        Some(CheckError::Range) => {
            let (confidence, reason) = if (200.0..=1100.0).contains(&f1) {
                (
                    0.03,
                    "F1 leaves the usual range for a moment: 200 to 1100 Hz".to_string(),
                )
            } else {
                (
                    0.8,
                    format!("Unusual for any vowel: F1 is {} Hz", hertz(f1)),
                )
            };
            add(DoubtKind::Range, confidence, reason);
        }
        _ => {}
    }
    let doubt = 1.0 - order::believable(&e.quality, m.used.nlpc.max(LOWEST_ORDER), expected.voice);
    if doubt > 0.5 {
        // Where the other repetitions agree with the value, a rough track is not a wrong one.
        let confirmed = expected.believable > 0.3
            && expected.f1.is_some()
            && away.iter().all(|a| a.abs() < UNLIKE);
        let reason =
            "The track does not follow the formants well: it is rough, or beside the dark bands"
                .to_string();
        add(
            DoubtKind::Order,
            if confirmed { 0.1 * doubt } else { 0.8 * doubt },
            reason,
        );
    }
    doubts
}

/// Where the recording is less than this louder during the vowel than without it (dB), at least a quarter of the energy is the
/// room's, and a formant found there cannot be believed.
const FAINT: f64 = 6.0;

/// Robust standard deviations from the nearby repetitions of the word that are remarkable.
const UNLIKE: f64 = 4.0;

/// "F1 is 512 instead of 640 Hz", for the formant that differs more.
fn change(m: &Measurement, other: [Option<f64>; 2]) -> String {
    let (one, two) = (
        ratio(m.f1, other[0]).unwrap_or(0.0),
        ratio(m.f2, other[1]).unwrap_or(0.0),
    );
    let (n, old, new) = if one >= two {
        (1, m.f1, other[0])
    } else {
        (2, m.f2, other[1])
    };
    format!(
        "F{n} is {} instead of {} Hz",
        hertz(new.unwrap_or(0.0)),
        hertz(old.unwrap_or(0.0))
    )
}
