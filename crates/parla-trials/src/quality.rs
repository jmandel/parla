//! How far a formant track can be believed, from the track itself and the sound's spectrum.
use crate::{
    contour::Envelope,
    free_speech,
    wave_viewer::{self, Tracks},
};
use serde::{Deserialize, Serialize};
use std::ops::{Range, RangeInclusive};

/// One vowel at one order.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quality {
    pub f1: Option<f64>,
    pub f2: Option<f64>,
    pub features: [f64; FEATURES],
}

pub const FEATURES: usize = 12;
/// In the order of `Quality::features`.
pub const FEATURE_NAMES: [&str; FEATURES] = [
    "roughness of F1",
    "roughness of F2",
    "bandwidth of F1",
    "bandwidth of F2",
    "jump",
    "F1 changes at the next order",
    "F2 changes at the next order",
    "F1 misses the spectral peak",
    "F2 misses the spectral peak",
    "F1 and F2 close",
    "missing frames",
    "a peak between F1 and F2",
];

/// At orders that are computed, over the vowel's frames. The first and last can only be compared with one neighbour.
pub fn by_order(
    tracks: &Tracks,
    orders: RangeInclusive<usize>,
    amplitudes: &[f64],
    threshold: f64,
    frames: Range<usize>,
    envelope: &Envelope,
) -> Vec<Quality> {
    let mut all: Vec<Quality> = orders
        .map(|order| {
            one(
                tracks,
                order,
                amplitudes,
                threshold,
                frames.clone(),
                envelope,
            )
        })
        .collect();
    let values: Vec<[Option<f64>; 2]> = all.iter().map(|q| [q.f1, q.f2]).collect();
    for (k, q) in all.iter_mut().enumerate() {
        for n in 0..2 {
            let to = |other: Option<usize>| ratio(values[k][n], values.get(other?)?[n]);
            let (below, above) = (to(k.checked_sub(1)), to(Some(k + 1)));
            // In the middle of a range of orders that agree, both are small.
            let change = match (below, above) {
                (Some(a), Some(b)) => a.max(b),
                (a, b) => a.or(b).unwrap_or(0.5),
            };
            q.features[5 + n] = change.min(0.5);
        }
    }
    all
}

/// |ln(a / b)|
pub fn ratio(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    Some((a? / b?).ln().abs())
}

fn one(
    tracks: &Tracks,
    order: usize,
    amplitudes: &[f64],
    threshold: f64,
    range: Range<usize>,
    envelope: &Envelope,
) -> Quality {
    let frames = &tracks.at(order)[range.clone()];
    let open = |i: usize| !wave_viewer::is_blank(amplitudes[range.start + i], threshold);
    let track = |n: usize| -> Vec<f64> {
        let value = |(i, f): (usize, &wave_viewer::Frame)| {
            if open(i) {
                f.frequency[n]
            } else {
                f64::NAN
            }
        };
        frames.iter().enumerate().map(value).collect()
    };
    let tracks = [track(0), track(1)];
    let middle = free_speech::middle_half(frames.len());
    let mut q = Quality {
        f1: free_speech::summary(&tracks[0]),
        f2: free_speech::summary(&tracks[1]),
        features: [0.0; FEATURES],
    };
    let mut jump: f64 = 0.0;
    for n in 0..2 {
        // Movement from frame to frame beyond the overall movement, per cent.
        let logs: Vec<f64> = tracks[n][middle.clone()]
            .iter()
            .map(|f| f.ln())
            .filter(|f| f.is_finite())
            .collect();
        let path: f64 = logs.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
        let (low, high) = logs
            .iter()
            .fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
        let excess = if logs.len() > 2 {
            path - (high - low)
        } else {
            0.5
        };
        q.features[n] = (100.0 * excess / logs.len().max(1) as f64).max(0.0).ln_1p();
        let mut widths: Vec<f64> = frames[middle.clone()]
            .iter()
            .map(|f| f64::from(f.bandwidth[n]))
            .filter(|b| b.is_finite())
            .collect();
        let width = free_speech::median(&mut widths).unwrap_or(1000.0);
        q.features[2 + n] = (width.clamp(10.0, 2000.0) / 100.0).ln();
        jump = jump.max(free_speech::largest_step(&tracks[n]) / free_speech::LARGEST_STEP);
    }
    q.features[4] = jump.min(3.0);
    if let (Some(f1), Some(f2)) = (q.f1, q.f2) {
        // Too many formants put F2 into the valley before the real one; too few merge two.
        q.features[7] = (envelope.highest(200.0, (f1 + 300.0).min(f2)) - envelope.tilted(f1))
            .clamp(0.0, 30.0)
            / 10.0;
        q.features[8] =
            (envelope.highest(f1 + 300.0, 3000.0) - envelope.tilted(f2)).clamp(0.0, 30.0) / 10.0;
        q.features[9] = (1.0 - (f2 / f1).ln()).clamp(0.0, 1.0);
        q.features[11] = envelope.peak_between(f1, f2).clamp(0.0, 20.0) / 10.0;
    } else {
        q.features[7] = 3.0;
        q.features[8] = 3.0;
        q.features[9] = 1.0;
    }
    let missing = tracks[0][middle.clone()]
        .iter()
        .filter(|f| f.is_nan())
        .count();
    q.features[10] = missing as f64 / middle.len().max(1) as f64;
    q
}

/// A step between neighbouring frames that the eye sees as a break: 3 ms apart and with windows of 72 ms, the formants of
/// speech move by one or two per cent.
const BREAK: f64 = 0.08;

/// Whether a drawn track breaks: by the rule of check_dataVals, or by a step that is large for this formant.
pub fn jumps(track: &[f64]) -> bool {
    track.windows(2).any(|w| {
        let step = (w[1] - w[0]).abs();
        step > free_speech::LARGEST_STEP || (step > 40.0 && (w[1] / w[0]).ln().abs() > BREAK)
    })
}
