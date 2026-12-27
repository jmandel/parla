//! Settings that may repair a trial, tried out.
use crate::{
    order,
    quality::ratio,
    review::{asks_for_edges, judge, Doubt, DoubtKind, Expected},
    session::{TrialSettings, VowelSettings},
    trial::{Measurement, Trial},
};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FixKind {
    Preemph,
    Edges,
    Threshold,
    Bad,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fix {
    pub kind: FixKind,
    pub reason: String,
    /// It takes away the doubt that is stated first, and the value is then as in the speaker's other repetitions.
    pub resolves: bool,
    pub settings: TrialSettings,
    pub measurement: Measurement,
    pub score: f64,
}

/// Pre-emphasis values that are tried. Beyond these, F1 or F2 begins to be lost.
const PRE_EMPHASIS: [f64; 5] = [-0.6, -0.3, 0.3, 0.6, 0.9];
const MOST: usize = 5;
/// Amounts of pre-emphasis that are measured in full.
const PROMISING: usize = 2;

/// From the speaker's other repetitions, in units of their spread; 0 if there are too few to say.
fn distance(f1: Option<f64>, f2: Option<f64>, expected: &Expected) -> f64 {
    let away = |own: Option<f64>, usual: Option<f64>, spread: f64| match (own, usual) {
        (None, _) => 9.0,
        (_, None) => 0.0,
        (own, usual) => ratio(own, usual).unwrap_or(9.0) / spread.max(0.02),
    };
    let first = away(f1, expected.f1, expected.spread_f1);
    first.max(away(f2, expected.f2, expected.spread_f2))
}

/// How well a measurement agrees with a real vowel and with the speaker's other repetitions.
pub fn score(m: &Measurement, expected: &Expected) -> f64 {
    let believable = order::believable(&m.evidence.quality, m.used.nlpc, expected.voice);
    // Near the others is good; farther than 6 spreads away, it does not matter how far.
    let near = 0.1 + 0.9 / (1.0 + (distance(m.f1, m.f2, expected) / 3.0).powi(4));
    let complete = 1.0 - m.evidence.blank;
    believable * near * complete
}

/// Enough to type it elsewhere.
fn two_digits(x: f64) -> f64 {
    if x <= 0.0 || !x.is_finite() {
        return 0.0;
    }
    let power = 10f64.powf(1.0 - x.log10().floor());
    (x * power).round() / power
}

/// Up to five settings that are better than the present ones, best first.
pub fn propose(
    trial: &mut Trial,
    used: &VowelSettings,
    own: &TrialSettings,
    expected: &Expected,
    doubts: &[Doubt],
) -> Vec<Fix> {
    let Ok(now) = trial.measure(used, own) else {
        return Vec::new();
    };
    let base = score(&now, expected);
    let mut tried: Vec<(FixKind, TrialSettings, String)> = Vec::new();
    let suggested = trial.edges.vowel();
    if let Some((onset, offset)) = suggested {
        let edges = TrialSettings {
            onset: Some(onset),
            offset: Some(offset),
            ..*own
        };
        tried.push((FixKind::Edges, edges, "Suggested edges".into()));
    }
    let lower = two_digits(used.threshold / 3.0);
    let quiet = TrialSettings {
        threshold: Some(lower),
        ..*own
    };
    if doubts.iter().any(|d| {
        matches!(
            d.kind,
            DoubtKind::Missing | DoubtKind::Short | DoubtKind::Edges
        )
    }) {
        tried.push((FixKind::Threshold, quiet, format!("Threshold {lower}")));
        let higher = two_digits(used.threshold * 3.0);
        let above = TrialSettings {
            threshold: Some(higher),
            ..*own
        };
        tried.push((FixKind::Threshold, above, format!("Threshold {higher}")));
    }
    // Pre-emphasis needs a new analysis for each amount. So first look at a few frames of each, at the best edges known, and
    // go on with the amounts that come nearest to the other repetitions.
    let edges = [own.onset.or(now.onset), own.offset.or(now.offset)];
    if let [Some(onset), Some(offset)] = edges {
        let mut amounts: Vec<(f64, f64)> = PRE_EMPHASIS
            .into_iter()
            .filter(|amount| *amount != used.preemph)
            .filter_map(|amount| {
                let with = VowelSettings {
                    preemph: amount,
                    ..*used
                };
                let [f1, f2] = trial.glance(&with, [onset, offset]).ok()?;
                Some((distance(f1, f2, expected), amount))
            })
            .collect();
        amounts.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, amount) in amounts.into_iter().take(PROMISING) {
            let settings = TrialSettings {
                preemph: Some(amount),
                ..*own
            };
            tried.push((FixKind::Preemph, settings, format!("Pre-emphasis {amount}")));
        }
    }
    // The doubt that is stated first: of equals the first, as after sorting.
    let main = doubts
        .iter()
        .filter(|d| notable(d))
        .min_by(|a, b| b.confidence.total_cmp(&a.confidence))
        .map(|d| d.kind);
    let mut fixes: Vec<Fix> = Vec::new();
    for (kind, settings, name) in tried {
        let mut with = *used;
        with.threshold = settings.threshold.unwrap_or(with.threshold);
        with.preemph = settings.preemph.unwrap_or(with.preemph);
        let Ok(measurement) = trial.measure(&with, &settings) else {
            continue;
        };
        let left = judge(&measurement, expected, trial.stimulus);
        let score = score(&measurement, expected);
        if score <= base && left.len() >= doubts.len() {
            continue;
        }
        fixes.push(Fix {
            kind,
            resolves: main.is_some_and(|main| {
                // The suggested edges are what this doubt asks for, even if they are not quite sure.
                let asked_for =
                    main == DoubtKind::Edges && kind == FixKind::Edges && asks_for_edges(&now);
                let gone = !left.iter().any(|d| d.kind == main && notable(d));
                alike(&measurement, expected) && (asked_for || gone)
            }),
            reason: format!("{name}: {}", outcome(&measurement, expected, &left)),
            settings,
            measurement,
            score,
        });
    }
    fixes.sort_by(|a, b| b.score.total_cmp(&a.score));
    // One of several that come to the same.
    let mut distinct: Vec<Fix> = Vec::new();
    for fix in fixes {
        let same = |f: &Fix| {
            let near = |a, b| ratio(a, b).is_some_and(|r| r < 0.01);
            near(f.measurement.f1, fix.measurement.f1) && near(f.measurement.f2, fix.measurement.f2)
        };
        if distinct.len() < MOST && !distinct.iter().any(same) {
            distinct.push(fix);
        }
    }
    distinct
}

/// What the fix achieves: the values, and whether they are as in the speaker's other repetitions; or what is still wrong.
fn outcome(m: &Measurement, expected: &Expected, left: &[Doubt]) -> String {
    let (Some(f1), Some(f2)) = (m.f1, m.f2) else {
        return "no value".to_string();
    };
    let values = format!("F1 {}, F2 {} Hz", f1.round(), f2.round());
    if alike(m, expected) {
        return format!("{values}, as in the other trials");
    }
    let strongest = left.iter().filter(|d| notable(d));
    match strongest.max_by(|a, b| a.confidence.total_cmp(&b.confidence)) {
        None => values,
        Some(d) => format!("{values}, still {}", name(d.kind)),
    }
}

fn alike(m: &Measurement, expected: &Expected) -> bool {
    m.f1.is_some() && expected.f1.is_some() && distance(m.f1, m.f2, expected) < ALIKE
}

fn notable(d: &Doubt) -> bool {
    d.confidence >= NOTABLE
}

/// Spreads from the other repetitions within which a value is like them.
const ALIKE: f64 = 2.5;
/// Doubts weaker than this are notes.
const NOTABLE: f64 = 0.1;

fn name(kind: DoubtKind) -> &'static str {
    match kind {
        DoubtKind::Missing => "formants missing",
        DoubtKind::Jump => "a jump",
        DoubtKind::Short => "very short",
        DoubtKind::Long => "very long",
        DoubtKind::Early => "cut off at the start",
        DoubtKind::Late => "cut off at the end",
        DoubtKind::Range => "F1 out of range",
        DoubtKind::Edges => "unclear edges",
        DoubtKind::Order => "a rough track",
        DoubtKind::Unlike => "unlike the others",
        DoubtKind::Clipped => "too loud",
        DoubtKind::Noise => "a noise or another voice",
    }
}
