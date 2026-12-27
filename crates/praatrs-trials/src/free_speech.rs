//! The steps after the tracks, ported from free-speech (https://github.com/carrien/free-speech, MIT licence,
//! copyright (c) 2015 Carrie Niziolek): `gen_dataVals_from_wave_viewer`, `get_dataValsTrial_fromEvents`,
//! `check_dataVals`, `midnperc` and the summary in `calc_vowelMeans`. Their oddities decide which frames
//! count, so they are kept, and marked.
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// Names that mark the start of a vowel when user events have names (`vowel_list_default`).
const VOWELS: [&str; 23] = [
    "IY", "IH", "EY", "EH", "AE", "AA", "AH", "AO", "OW", "UH", "UW", "ER", "OY", "AY", "AW",
    "EYStart", "AHStart", "UWStart", "IYStart", "EHStart", "AEStart", "UHStart", "spnStart",
];

/// Whether an event starts a vowel. A session in which the first good trial has such an event uses names throughout.
pub fn names_a_vowel(name: &str) -> bool {
    VOWELS.contains(&name)
}

/// What decides the edges of a trial's vowel.
pub struct EdgeInput<'a> {
    pub amplitude: &'a [f64],
    pub rate: f64,
    /// Of the formant frames.
    pub times: &'a [f64],
    /// Amplitude at `times`.
    pub frame_amplitude: &'a [f64],
    pub threshold: f64,
}

/// `get_onset_from_ampl`: the sample after the first one above the threshold, and whether there is one.
/// Only samples between the first and the last formant frame count.
pub fn onset_from_amplitude(input: &EdgeInput) -> Option<(f64, bool)> {
    let (first, last) = (*input.times.first()?, *input.times.last()?);
    let time = |i: usize| i as f64 / input.rate;
    let start = (0..input.amplitude.len()).find(|&i| time(i) >= first)?;
    // Without a sample after the last frame, the search is empty.
    let after = (0..input.amplitude.len()).rfind(|&i| time(i) <= last)? + 1;
    let searched = if after < input.amplitude.len() {
        &input.amplitude[start..after.max(start)]
    } else {
        &[]
    };
    Some(match searched.iter().position(|a| *a > input.threshold) {
        Some(i) => (time((start + i + 1).min(input.amplitude.len() - 1)), true),
        None => (0.0, false),
    })
}

/// `get_offset_from_ampl`: the sample after the last formant frame before the amplitude at the frames falls below the
/// threshold; the end of the trial if it does not.
pub fn offset_from_amplitude(input: &EdgeInput, onset: f64) -> Option<f64> {
    let samples = input.amplitude.len();
    let end = samples.checked_sub(1)? as f64 / input.rate;
    // The nearest sample; the earlier of two.
    let onset = ((onset * input.rate - 0.5).ceil().max(0.0)).min(samples as f64 - 1.0) / input.rate;
    let Some(first) = input.times.iter().position(|t| t - onset > 0.0) else {
        return Some(end);
    };
    let below = input.frame_amplitude[first..]
        .iter()
        .position(|a| *a < input.threshold);
    // If the first frame is below already, this is the frame before the onset.
    let Some(last) = below.and_then(|k| (first + k).checked_sub(1)) else {
        return Some(end);
    };
    let time = |i: usize| i as f64 / input.rate;
    let near = (input.times[last] * input.rate) as usize; // a sample or two too early or late by rounding
    (near.saturating_sub(1)..samples)
        .map(time)
        .find(|t| *t > input.times[last])
        .or(Some(end))
}

/// `get_index_at_time` inside `get_dataValsTrial_fromEvents`: a binary search, whose last step compares the time with
/// indices, so that it gives the frame before `t`, except near the start of the axis.
fn index_at_time(length: usize, time: impl Fn(usize) -> f64, t: f64) -> Option<usize> {
    let (mut low, mut high) = (1usize, length);
    if high == 0 {
        return None;
    }
    while high > low + 1 {
        let middle = (high + low).div_ceil(2);
        if t < time(middle - 1) {
            high = middle;
        } else {
            low = middle;
        }
    }
    let nearer_low = (high as f64 - t).abs() > (low as f64 - t).abs();
    Some(if nearer_low { low } else { high } - 1)
}

/// The frames that belong to a vowel.
pub fn frames_between(
    length: usize,
    time: impl Fn(usize) -> f64,
    onset: f64,
    offset: f64,
) -> Range<usize> {
    match (
        index_at_time(length, &time, onset),
        index_at_time(length, &time, offset),
    ) {
        (Some(a), Some(b)) if a <= b => a..b + 1,
        _ => 0..0,
    }
}

/// `midnperc(signal, 50)`: the middle half of `n` values.
pub fn middle_half(n: usize) -> Range<usize> {
    let length = n.div_ceil(2);
    let start = (n - length).div_ceil(2);
    start..start + length
}

/// The lab's value for a trial: the median over the middle half of the vowel's frames, without the blank ones.
pub fn summary(track: &[f64]) -> Option<f64> {
    let mut values: Vec<f64> = track[middle_half(track.len())]
        .iter()
        .copied()
        .filter(|v| !v.is_nan())
        .collect();
    median(&mut values)
}

pub fn median(values: &mut [f64]) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(values[n / 2]),
        _ => Some((values[n / 2 - 1] + values[n / 2]) / 2.0),
    }
}

/// The kinds of error that `check_dataVals` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CheckError {
    #[serde(rename = "bad")]
    Bad,
    #[serde(rename = "nanF")]
    MissingFormants,
    #[serde(rename = "early")]
    Early,
    #[serde(rename = "short")]
    Short,
    #[serde(rename = "long")]
    Long,
    #[serde(rename = "jumpF1")]
    JumpF1,
    #[serde(rename = "jumpF2")]
    JumpF2,
    #[serde(rename = "fishy")]
    Range,
    #[serde(rename = "late")]
    Late,
}

const SHORTEST: f64 = 0.1;
const LONGEST: f64 = 1.0;
/// Between neighbouring frames.
pub const LARGEST_STEP: f64 = 200.0;
pub const F1_RANGE: [f64; 2] = [200.0, 1100.0];

/// One trial as in dataVals.
pub struct Checked<'a> {
    pub bad: bool,
    pub f1: &'a [f64],
    pub f2: &'a [f64],
    /// First and last time of the amplitude between the vowel's edges.
    pub first: f64,
    pub last: f64,
    pub duration: f64,
    /// `expt.timing.stimdur`
    pub stimulus: Option<f64>,
}

pub fn largest_step(track: &[f64]) -> f64 {
    let steps = track.windows(2).map(|w| (w[1] - w[0]).abs());
    // Steps to and from blank frames do not count.
    steps.filter(|d| !d.is_nan()).fold(0.0, f64::max)
}

/// `get_dataVals_errors`: the first rule that applies, in its order. A jump in both formants is listed under both there;
/// here it is F1's.
pub fn check(t: &Checked) -> Option<CheckError> {
    let late = match t.stimulus {
        Some(d) => t.last > 0.96 * d,
        None => t.last > 1.5,
    };
    if t.bad {
        Some(CheckError::Bad)
    } else if t.f1.iter().all(|f| f.is_nan()) {
        Some(CheckError::MissingFormants)
    } else if t.first < 0.01 {
        Some(CheckError::Early)
    } else if t.duration < SHORTEST {
        Some(CheckError::Short)
    } else if t.duration > LONGEST {
        Some(CheckError::Long)
    } else if largest_step(t.f1) > LARGEST_STEP {
        Some(CheckError::JumpF1)
    } else if largest_step(t.f2) > LARGEST_STEP {
        Some(CheckError::JumpF2)
    } else if t.f1.iter().skip(1).any(|f| f.is_nan()) {
        Some(CheckError::MissingFormants)
    } else if t.f1.iter().any(|f| *f < F1_RANGE[0] || *f > F1_RANGE[1]) {
        Some(CheckError::Range)
    } else if late {
        Some(CheckError::Late)
    } else {
        None
    }
}
