//! Which LPC order suits a vowel, from all its trials.
use crate::{
    free_speech::median,
    quality::{self, Quality, FEATURES},
    session::Voice,
    trial::{Measurement, Summary},
    wave_viewer::{LOWEST_ORDER, STANDARD_THRESHOLD},
};
use serde::Serialize;
use std::ops::RangeInclusive;

/// Weights of a logistic model of "the value is within 10 % of the hand-measured one", fitted by fit/orders.py on
/// vowels measured by hand; for talkers left out of the fit, values said to be right with p = 0.5, 0.75 and 0.95 are so in 53, 80 and 97 %.
/// Intercept, the features of `Quality`, then the distance from the usual order for the voice, and its square.
pub const WEIGHTS: [f64; FEATURES + 3] = [
    4.270, -0.565, -0.256, -0.897, -0.978, -0.039, 0.011, -0.770, -0.543, -2.658, -1.580, 0.000,
    -0.313, -0.055, -0.152,
];

/// The middle of what the lab's manual calls typical: 13 or 11 for men, 11 or 9 for women.
pub fn usual_order(voice: Option<Voice>) -> f64 {
    match voice {
        Some(Voice::Male) => 12.0,
        Some(Voice::Female) => 10.0,
        Some(Voice::Child) => 9.0,
        None => 11.0,
    }
}

/// Orders that are considered: two beyond the typical ones on either side.
pub fn considered(voice: Option<Voice>) -> RangeInclusive<usize> {
    match voice {
        Some(Voice::Male) => 9..=15,
        Some(Voice::Female) => 7..=13,
        Some(Voice::Child) => 7..=12,
        None => 7..=15,
    }
}

/// Estimated probability that the value at this order is within 10 % of the truth.
pub fn believable(q: &Quality, order: usize, voice: Option<Voice>) -> f64 {
    if q.f1.is_none() || q.f2.is_none() {
        return 0.0;
    }
    let away = order as f64 - usual_order(voice);
    let inputs = std::iter::once(1.0)
        .chain(q.features)
        .chain([away, away * away]);
    let z: f64 = inputs.zip(WEIGHTS).map(|(x, w)| x * w).sum();
    1.0 / (1.0 + (-z).exp())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub nlpc: usize,
    #[serde(skip)]
    believed: f64,
    pub score: f64,
    /// Share of trials in which F1 or F2 breaks somewhere in the vowel, as drawn; the same for F3.
    pub jumps: f64,
    pub jumps_f3: f64,
    pub f1: Option<f64>,
    pub f2: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderSuggestion {
    pub vowel: String,
    pub nlpc: usize,
    pub threshold: f64,
    pub reason: String,
    pub confidence: f64,
    pub candidates: Vec<Candidate>,
    pub examples: Vec<usize>,
    pub based_on: usize,
}

const EXAMPLES: usize = 9;

/// A trial as the choice sees it: by itself, and between the edges in use.
pub type Seen<'a> = (&'a Summary, Option<&'a Measurement>);

/// `None` without a trial that has a vowel.
pub fn suggest(vowel: &str, trials: &[Seen], voice: Option<Voice>) -> Option<OrderSuggestion> {
    let usable: Vec<Seen> = trials
        .iter()
        .copied()
        .filter(|t| t.0.edges.vowel().is_some())
        .collect();
    if usable.is_empty() {
        return None;
    }
    let n = usable.len() as f64;
    let mut candidates: Vec<Candidate> = considered(voice)
        .map(|order| {
            let place = order - LOWEST_ORDER;
            let column = || usable.iter().filter_map(|t| t.0.orders.get(place));
            let middle = |f: fn(&Quality) -> Option<f64>| {
                let mut all: Vec<f64> = column().filter_map(f).collect();
                median(&mut all)
            };
            let (f1, f2) = (middle(|q| q.f1), middle(|q| q.f2));
            // Repetitions of one vowel by one speaker agree, if the tracks are right.
            let far = |a, b| quality::ratio(a, b).is_none_or(|r| r > 0.15);
            let stray = column().filter(|q| far(q.f1, f1) || far(q.f2, f2)).count() as f64 / n;
            let drawn = |breaks: fn(&[bool; 3]) -> bool| {
                let shown = usable
                    .iter()
                    .filter_map(|t| t.1?.evidence.orders.get(place));
                let (all, broken) = shown.fold((0, 0), |(a, b), d| {
                    (a + 1, b + usize::from(breaks(&d.jumps)))
                });
                broken as f64 / f64::from(all.max(1))
            };
            let jumps = drawn(|j| j[0] || j[1]);
            let believed = column().map(|q| believable(q, order, voice)).sum::<f64>() / n;
            Candidate {
                nlpc: order,
                believed,
                score: believed - STRAY * stray - BROKEN * jumps,
                jumps,
                jumps_f3: drawn(|j| j[2]),
                f1,
                f2,
            }
        })
        .collect();
    // An order whose values no neighbour confirms is probably on the wrong peaks.
    let near = |a: Option<f64>, b: Option<f64>| quality::ratio(a, b).is_some_and(|r| r < 0.05);
    let same = |a: &Candidate, b: &Candidate| near(a.f1, b.f1) && near(a.f2, b.f2);
    let alone: Vec<bool> = (0..candidates.len())
        .map(|i| {
            let beside = [i.checked_sub(1), Some(i + 1)];
            let mut beside = beside.into_iter().filter_map(|j| candidates.get(j?));
            !beside.any(|c| same(c, &candidates[i]))
        })
        .collect();
    for (c, alone) in candidates.iter_mut().zip(alone) {
        c.score = (c.score - if alone { ALONE } else { 0.0 }).max(0.0);
    }
    let mut ranked: Vec<&Candidate> = candidates.iter().collect();
    ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
    let best = ranked[0].clone();
    let second = ranked.get(1).copied().unwrap_or(ranked[0]);
    let agree = |a: Option<f64>, b: Option<f64>| quality::ratio(a, b).is_some_and(|r| r < 0.03);
    let alike = |c: &Candidate| agree(c.f1, best.f1) && agree(c.f2, best.f2);

    let mut quiet: Vec<f64> = usable.iter().map(|t| t.0.quiet).collect();
    Some(OrderSuggestion {
        vowel: vowel.to_string(),
        nlpc: best.nlpc,
        threshold: threshold(&mut quiet),
        reason: reason(&best, second, alike(second), usable.len()),
        confidence: best.believed,
        examples: examples(&usable, best.nlpc, second.nlpc, &best),
        candidates,
        based_on: usable.len(),
    })
}

/// What counts against an order, beside the tracks' own quality: the shares of trials that disagree with the others, and of
/// those in which F1 or F2 breaks.
const STRAY: f64 = 0.5;
const BROKEN: f64 = 0.5;
const ALONE: f64 = 0.3;

/// Only what can be seen in the tracks.
fn reason(best: &Candidate, second: &Candidate, alike: bool, trials: usize) -> String {
    let count = |share: f64| (share * trials as f64).round() as usize;
    let broken = |c: &Candidate| match (count(c.jumps), trials) {
        (0, 1) => "F1 and F2 have no break in the vowel of the only trial".to_string(),
        (0, _) => format!("F1 and F2 have no break in the vowel in any of {trials} trials"),
        (n, _) => format!("F1 or F2 breaks in the vowel in {n} of {trials} trials"),
    };
    let mut text = broken(best);
    if count(best.jumps_f3) > 0 {
        text += &format!(", F3 in {}", count(best.jumps_f3));
    }
    text += &format!(" (order {}: {})", second.nlpc, count(second.jumps));
    if alike {
        text += &format!("; order {} gives nearly the same values", second.nlpc);
    } else if let (Some(a), Some(b), Some(c), Some(d)) = (best.f1, second.f1, best.f2, second.f2) {
        let change = |x: f64, y: f64| (100.0 * (y / x - 1.0)).round();
        text += &format!(
            "; order {} moves F1 by {:+} % and F2 by {:+} %",
            second.nlpc,
            change(a, b),
            change(c, d)
        );
    }
    text
}

/// The standard threshold, unless it would cut into the vowels of a quiet voice.
fn threshold(quiet: &mut [f64]) -> f64 {
    quiet.sort_by(f64::total_cmp);
    // Nine in ten trials should keep their quietest tenth. But pauses in many of them are not a reason to go down to the noise.
    let at = |share: f64| quiet.get((quiet.len() as f64 * share) as usize).copied();
    let low = at(0.1).zip(at(0.5));
    let low = low.map_or(STANDARD_THRESHOLD, |(low, middle)| low.max(middle / 10.0));
    if low >= STANDARD_THRESHOLD || low <= 0.0 {
        return STANDARD_THRESHOLD;
    }
    // Two digits are enough to type it elsewhere.
    let digits = 10f64.powf(1.0 - (0.7 * low).log10().floor());
    (0.7 * low * digits).floor() / digits
}

fn at(s: &Summary, order: usize) -> &Quality {
    const NONE: &Quality = &Quality {
        f1: None,
        f2: None,
        features: [0.0; FEATURES],
    };
    s.orders.get(order - LOWEST_ORDER).unwrap_or(NONE)
}

/// Trials that show what the numbers say: broken tracks in the share in which they occur, first among them those that the two
/// best orders disagree on; the others spread from typical to unusual.
fn examples(usable: &[Seen], best: usize, second: usize, typical: &Candidate) -> Vec<usize> {
    let distance = |a: &Quality, f1: Option<f64>, f2: Option<f64>| {
        quality::ratio(a.f1, f1).unwrap_or(9.0) + quality::ratio(a.f2, f2).unwrap_or(9.0)
    };
    let broken = |t: &Seen, order: usize| {
        let drawn =
            t.1.and_then(|m| m.evidence.orders.get(order - LOWEST_ORDER));
        drawn.is_some_and(|d| d.jumps[0] || d.jumps[1])
    };
    let sorted = |mut list: Vec<(f64, usize)>| -> Vec<usize> {
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        list.into_iter().map(|t| t.1).collect()
    };
    let (damaged, intact): (Vec<&Seen>, Vec<&Seen>) = usable.iter().partition(|t| broken(t, best));
    let apart = |t: &Seen| {
        let other = at(t.0, second);
        distance(at(t.0, best), other.f1, other.f2)
    };
    let damaged = sorted(damaged.iter().map(|t| (-apart(t), t.0.trial)).collect());
    let intact = sorted(
        intact
            .iter()
            .map(|t| (distance(at(t.0, best), typical.f1, typical.f2), t.0.trial))
            .collect(),
    );
    let share = damaged.len() as f64 / usable.len().max(1) as f64;
    let wanted = ((share * EXAMPLES as f64).round() as usize).max(usize::from(!damaged.is_empty()));
    let bad = wanted.min(damaged.len());
    let good = (EXAMPLES - bad).min(intact.len());
    let spread = (0..good).map(|i| intact[i * intact.len() / good]);
    let mut chosen: Vec<usize> = spread.chain(damaged.iter().copied().take(bad)).collect();
    chosen.sort_unstable();
    chosen
}
