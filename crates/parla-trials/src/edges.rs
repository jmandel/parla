//! Finds the sound in a recording and the vowel in the sound.
use crate::contour::{Contour, STEP};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edges {
    /// Everything that is louder than the background, with a little air around it; the whole recording if nothing is.
    pub from: f64,
    pub to: f64,
    /// The suggested vowel.
    pub onset: Option<Edge>,
    pub offset: Option<Edge>,
}

/// Where the vowel begins or ends.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub time: f64,
    /// Estimated probability that it is right to within 10 ms.
    pub sure: f64,
    /// It is earlier than the first, or later than the second, with a probability of one in ten each.
    pub range: [f64; 2],
}

impl Edges {
    pub fn vowel(&self) -> Option<(f64, f64)> {
        Some((self.onset?.time, self.offset?.time))
    }
}

/// Air around the sound (s).
const AIR: f64 = 0.12;
/// Frames on each side of the nucleus in which an edge is looked for, or more if the sound goes on for longer; and the nearest.
const REACH: usize = 250;
const NEAREST: usize = 5;
/// Stretches of frames beside a candidate, outside and inside the vowel, whose means are the features.
const PARTS: [(isize, isize); 6] = [(-25, -10), (-10, -3), (-3, 0), (0, 3), (3, 10), (10, 25)];
const LEVELS: usize = 5;
/// Farthest that `PARTS` reach.
const AROUND: usize = 25;
/// Levels lower than this (dB re the vowel's peak) all count the same.
const LOWEST: f64 = -25.0;
/// Level, in units of 10 dB re the peak, at which the sound around the nucleus has ended.
const FADED: f64 = -2.0;
const FEATURES: usize = PARTS.len() * LEVELS + 2;

/// Fitted by fit/edges.py on vowels whose edges were marked by hand. For each of `PARTS`: levels in four bands (relative
/// to the vowel's, in units of 10 dB) and voicing; then the deepest dip up to the nucleus, and the distance from it (up to 0.1 s).
const ONSET: [f64; FEATURES] = [
    -0.361, -0.756, 0.528, 1.040, -0.678, -0.432, -1.838, -0.129, 0.021, -1.125, -0.139, -1.446,
    -0.158, -0.137, -0.305, -0.047, -0.501, 0.032, 0.090, 0.215, 1.380, 0.927, 0.445, 0.041, 0.489,
    0.419, 0.843, 1.242, 0.029, 0.821, 0.395, 0.016,
];
const OFFSET: [f64; FEATURES] = [
    -0.583, -2.989, -2.161, -0.315, 0.252, -0.351, 0.665, -0.095, -0.014, -0.994, 0.601, 0.837,
    0.408, 0.111, 0.808, 0.319, -0.012, 0.152, 0.016, 0.167, 0.721, 0.236, 0.129, 0.196, 0.276,
    0.728, 0.840, 0.589, 0.032, 0.555, 0.367, 1.256,
];

pub fn find(c: &Contour, duration: f64) -> Edges {
    let mut edges = Edges {
        to: duration,
        ..Default::default()
    };
    if c.frames() < 4 * NEAREST {
        return edges;
    }
    let mut sorted = c.level.clone();
    sorted.sort_by(f32::total_cmp);
    let at = |q: f64| sorted[((sorted.len() - 1) as f64 * q) as usize];
    let (background, peak) = (at(0.1), at(1.0));
    let limit = (background + 12.0).min(peak - 10.0).max(peak - 50.0);
    let first = c.level.iter().position(|l| *l > limit).unwrap_or(0);
    let last = c
        .level
        .iter()
        .rposition(|l| *l > limit)
        .unwrap_or(c.frames() - 1);
    edges.from = (c.time(first) - AIR).max(0.0);
    edges.to = (c.time(last) + AIR).min(duration);

    // A vowel stands out from the background. Without one, everything found would be noise.
    if let Some(top) = nucleus(c).filter(|top| c.level[*top] > background + 10.0) {
        let levels = Levels::new(c, top);
        edges.onset = levels.outermost(c, top, true);
        edges.offset = levels.outermost(c, top, false);
    }
    edges
}

/// A held vowel swells and fades. If voicing goes on beyond an edge for this many frames, and hardly softer, it was not the end.
/// The closure of a /d/ is shorter.
const GOES_ON: usize = 75;
const HARDLY_SOFTER: f32 = 10.0;

/// Another voiced sound as loud as a word, away from the vowel: how long after its beginning it starts (s; negative = before).
pub fn second_voice(c: &Contour, onset: f64, offset: f64) -> Option<f64> {
    /// Shorter ones are clicks and the ends of the word itself.
    const LEAST: f64 = 0.06;
    const APART: f64 = 0.08;
    let level = |i: usize| c.middle[i].max(c.upper[i]);
    let peak = c.range(onset, offset).map(level).fold(f32::MIN, f32::max);
    let loud = |i: &usize| c.voicing[*i] > 0.0 && level(*i) > peak - 15.0;
    let elsewhere = [
        c.range(0.0, onset - APART),
        c.range(offset + APART, f64::MAX),
    ];
    elsewhere.into_iter().find_map(|part| {
        let mut run = 0;
        for i in part {
            run = if loud(&i) { run + 1 } else { 0 };
            if run as f64 * STEP >= LEAST {
                return Some(c.time(i + 1 - run) - onset);
            }
        }
        None
    })
}

/// The loudest voiced moment above 400 Hz, over 50 ms. Voicing must last that long, as it does in a vowel but not in a click.
fn nucleus(c: &Contour) -> Option<usize> {
    const HALF: usize = 12;
    let level = |i: usize| c.middle[i].max(c.upper[i]);
    let around = |i: usize| i.saturating_sub(HALF)..(i + HALF + 1).min(c.frames());
    let voiced = |i: usize| around(i).filter(|j| c.voicing[*j] > 0.0).count() > HALF * 3 / 2;
    let mean = |i: usize| around(i).map(level).sum::<f32>() / around(i).len() as f32;
    (0..c.frames())
        .filter(|i| voiced(*i))
        .map(|i| (i, mean(i)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|m| m.0)
}

/// Features of all frames, summed up so that means over any stretch are quick.
struct Levels {
    sums: Vec<[f64; LEVELS]>,
    /// Above 400 Hz.
    level: Vec<f64>,
}

impl Levels {
    fn new(c: &Contour, top: usize) -> Levels {
        let around = top.saturating_sub(25)..(top + 25).min(c.frames());
        let relative = |band: &[f32]| -> Vec<f64> {
            let peak = band[around.clone()]
                .iter()
                .copied()
                .fold(f32::MIN, f32::max);
            band.iter()
                .map(|l| f64::from(l - peak).clamp(LOWEST, 5.0) / 10.0)
                .collect()
        };
        let bands = [&c.low, &c.middle, &c.upper, &c.high].map(|b| relative(b));
        let mut sums = vec![[0.0; LEVELS]];
        let mut add = |values: [f64; LEVELS]| {
            let last = sums[sums.len() - 1];
            sums.push(std::array::from_fn(|k| last[k] + values[k]));
        };
        // Quiet before and after the recording, so that a vowel cut off by its end has an edge there.
        const QUIET: [f64; LEVELS] = [
            LOWEST / 10.0,
            LOWEST / 10.0,
            LOWEST / 10.0,
            LOWEST / 10.0,
            0.0,
        ];
        (0..AROUND).for_each(|_| add(QUIET));
        for i in 0..c.frames() {
            add([
                bands[0][i],
                bands[1][i],
                bands[2][i],
                bands[3][i],
                f64::from(c.voicing[i]),
            ]);
        }
        (0..AROUND).for_each(|_| add(QUIET));
        let level = bands[1]
            .iter()
            .zip(&bands[2])
            .map(|(a, b)| a.max(*b))
            .collect();
        Levels { sums, level }
    }

    /// The edge nearest to the nucleus beyond which the vowel does not go on.
    fn outermost(&self, c: &Contour, top: usize, before: bool) -> Option<Edge> {
        let weights = if before { &ONSET } else { &OFFSET };
        let mut edge = self.edge(top, before, weights)?;
        let level = c.level[top];
        let vowel = |i: &usize| c.voicing[*i] > 0.0 && c.level[*i] > level - HARDLY_SOFTER;
        // Each step goes on by at least `GOES_ON`, so there are few.
        for _ in 0..c.frames() / GOES_ON {
            let at = ((edge.time / STEP).round() as usize).min(c.frames() - 1);
            let more = if before {
                (0..at).rev().take_while(vowel).count()
            } else {
                (at..c.frames()).take_while(vowel).count()
            };
            if more < GOES_ON {
                break;
            }
            let inside = more - NEAREST;
            let from = if before { at - inside } else { at + inside };
            match self.edge(from, before, weights) {
                Some(next) if (next.time < edge.time) == before && next.time != edge.time => {
                    edge = next
                }
                _ => break,
            }
        }
        Some(edge)
    }

    fn edge(&self, top: usize, before: bool, weights: &[f64; FEATURES]) -> Option<Edge> {
        let n = self.level.len();
        // A held vowel can last for seconds.
        let faded = |i: &usize| self.level[*i] < FADED;
        let end = if before {
            (0..top).rev().find(faded).unwrap_or(0)
        } else {
            (top..n).find(faded).unwrap_or(n)
        };
        let reach = REACH.max(end.abs_diff(top) + AROUND);
        let (from, to) = if before {
            (top.saturating_sub(reach), top.saturating_sub(NEAREST))
        } else {
            (top + NEAREST, n.min(top + reach))
        };
        if from + 2 >= to {
            return None;
        }
        let mut dip = f64::MAX;
        let mut dips = vec![0.0; to - from];
        if before {
            for i in (from..=top).rev() {
                dip = dip.min(self.level[i]);
                if i < to {
                    dips[i - from] = dip;
                }
            }
        } else {
            for i in top..to {
                dip = dip.min(self.level[i]);
                if i >= from {
                    dips[i - from] = dip;
                }
            }
        }
        let mut scores: Vec<f64> = (from..to)
            .map(|i| {
                let mut score = 0.0;
                for (p, (a, b)) in PARTS.iter().enumerate() {
                    let (a, b) = if before { (*a, *b) } else { (-b, -a) };
                    let lo = (i + AROUND).saturating_add_signed(a);
                    let hi = (i + AROUND).saturating_add_signed(b);
                    for k in 0..LEVELS {
                        let mean = (self.sums[hi][k] - self.sums[lo][k]) / (hi - lo) as f64;
                        score += weights[p * LEVELS + k] * mean;
                    }
                }
                let distance = 10.0 * (i.abs_diff(top) as f64 * STEP).min(0.1);
                score + weights[FEATURES - 2] * dips[i - from] + weights[FEATURES - 1] * distance
            })
            .collect();
        let highest = scores.iter().copied().fold(f64::MIN, f64::max);
        scores.iter_mut().for_each(|s| *s = (*s - highest).exp());
        let total: f64 = scores.iter().sum();
        scores.iter_mut().for_each(|s| *s /= total);

        let near = |i: usize, reach: usize| -> f64 {
            scores[i.saturating_sub(reach)..(i + reach + 1).min(scores.len())]
                .iter()
                .sum()
        };
        let best = (0..scores.len()).max_by(|a, b| near(*a, 1).total_cmp(&near(*b, 1)))?;
        let mut sum = 0.0;
        let mut range = [None; 2];
        for (i, p) in scores.iter().enumerate() {
            sum += p;
            if sum >= 0.1 {
                range[0].get_or_insert(i);
            }
            if sum >= 0.9 {
                range[1].get_or_insert(i);
            }
        }
        let time = |i: usize| (from + i) as f64 * STEP;
        Some(Edge {
            time: time(best),
            sure: near(best, 5),
            range: range.map(|i| time(i.unwrap_or(best))),
        })
    }
}
