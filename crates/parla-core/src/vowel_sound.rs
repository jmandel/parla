//! The sound of a place in the plane of F1 and F2, or of a glide through it: `VowelEditor.cpp`
//! (David Weenink). Pulses at the pitch, filtered with the formants; no random numbers.
use crate::{
    formant_grid::FormantGrid,
    manipulation::pitch_tier_pulses,
    source::{self, PulseTrainSettings},
    tier::{add_point, Tier},
    Error, Result, Sound,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Praat's shortest trajectory, in seconds.
pub const SHORTEST: f64 = 0.05;

/// In seconds. Praat has no such limit, but nobody can wait for a vowel of an hour.
pub const LONGEST: f64 = 60.0;

/// In seconds, at the start and at the end.
const FADE: f64 = 0.005;

/// The standard values are those of VowelEditor_prefs.h.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VowelSoundSettings {
    pub sample_rate: f64,
    /// Hz at the start.
    pub pitch: f64,
    /// Octaves per second.
    pub pitch_slope: f64,
    pub pitch_minimum: f64,
    pub pitch_maximum: f64,
    /// Bandwidths of F1 and F2 are the frequency divided by these.
    pub q1: f64,
    pub q2: f64,
    /// F3 and higher. Praat has a third pair, 4500 and 450 Hz, but with its standard 4 formants does not use it.
    pub higher: Vec<HigherFormant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HigherFormant {
    pub frequency: f64,
    pub bandwidth: f64,
}

impl Default for VowelSoundSettings {
    fn default() -> Self {
        let higher = [(2500.0, 250.0), (3500.0, 350.0)];
        VowelSoundSettings {
            sample_rate: 44100.0,
            pitch: 140.0,
            pitch_slope: 0.0,
            pitch_minimum: 20.0,
            pitch_maximum: 2000.0,
            q1: 10.0,
            q2: 10.0,
            higher: higher
                .map(|(frequency, bandwidth)| HigherFormant {
                    frequency,
                    bandwidth,
                })
                .to_vec(),
        }
    }
}

/// One place of a glide through the plane of F1 and F2.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VowelPlace {
    /// Seconds from the start.
    pub time: f64,
    pub f1: f64,
    pub f2: f64,
}

/// The part of the plane that new places are kept in: Praat's "F1 & F2 range".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VowelLimits {
    pub f1_minimum: f64,
    pub f1_maximum: f64,
    pub f2_minimum: f64,
    pub f2_maximum: f64,
}

impl Default for VowelLimits {
    fn default() -> Self {
        VowelLimits {
            f1_minimum: 200.0,
            f1_maximum: 1200.0,
            f2_minimum: 500.0,
            f2_maximum: 3500.0,
        }
    }
}

impl VowelLimits {
    /// The nearest place inside.
    pub fn nearest(&self, place: VowelPlace) -> VowelPlace {
        VowelPlace {
            time: place.time,
            f1: place.f1.min(self.f1_maximum).max(self.f1_minimum),
            f2: place.f2.min(self.f2_maximum).max(self.f2_minimum),
        }
    }
}

/// "Reverse trajectory".
pub fn reverse(path: &mut [VowelPlace]) {
    let end = path.last().map_or(0.0, |p| p.time);
    path.reverse();
    path.iter_mut().for_each(|p| p.time = end - p.time);
}

/// "Shift trajectory", in semitones; Praat's form starts at 0.5 and 0.5. Praat does not keep the
/// result within [`VowelLimits`].
pub fn shift(path: &mut [VowelPlace], f1_semitones: f64, f2_semitones: f64) {
    for place in path {
        place.f1 *= 2.0f64.powf(f1_semitones / 12.0);
        place.f2 *= 2.0f64.powf(f2_semitones / 12.0);
    }
}

/// "Extend trajectory": on to another place in this many seconds; Praat's form starts at 500 Hz,
/// 1500 Hz and 0.1 s.
pub fn extend(path: &mut Vec<VowelPlace>, f1: f64, f2: f64, seconds: f64, limits: &VowelLimits) {
    let time = path.last().map_or(0.0, |p| p.time + seconds);
    path.push(limits.nearest(VowelPlace { time, f1, f2 }));
}

/// "Modify trajectory duration": the same glide, faster or slower.
pub fn change_duration(path: &mut [VowelPlace], seconds: f64) {
    let end = path.last().map_or(0.0, |p| p.time);
    if end > 0.0 && end != seconds {
        path.iter_mut().for_each(|p| p.time *= seconds / end);
    }
}

/// The path that is heard. A single place is held for `duration`, at least [`SHORTEST`], as when it
/// is clicked in Praat, which then moves F2 by a hundred-thousandth. Otherwise the last place gives
/// the duration. Of places at the same time only the first counts.
fn heard(path: &[VowelPlace], duration: f64) -> Result<Vec<VowelPlace>> {
    let path = match *path {
        [] => return Err(Error::Setting("Choose a place in the vowel plane.".into())),
        [place] => vec![
            VowelPlace { time: 0.0, ..place },
            VowelPlace {
                time: duration.max(SHORTEST),
                f1: place.f1,
                f2: 1.00001 * place.f2,
            },
        ],
        _ => path.to_vec(),
    };
    let sorted = path.is_sorted_by(|a, b| a.time <= b.time);
    if !(sorted && path.iter().all(|p| p.time >= 0.0 && p.time.is_finite())) {
        return Err(Error::Setting(
            "The places of a glide must be in order of time, from 0.".into(),
        ));
    }
    if path.last().is_none_or(|p| p.time <= 0.0) {
        return Err(Error::Setting("A glide must take some time.".into()));
    }
    if path.last().is_some_and(|p| p.time > LONGEST) {
        return Err(Error::Setting(format!(
            "A vowel can last {LONGEST} s at most."
        )));
    }
    if !path.iter().all(|p| p.f1 > 0.0 && p.f2 > 0.0) {
        return Err(Error::Setting("F1 and F2 must be positive.".into()));
    }
    Ok(path)
}

/// Pitch at the times of the places: "Extract PitchTier". Between them it changes linearly, also if
/// the slope is not 0, so a glide of two places follows a straight line in Hz.
pub fn pitch_tier(
    settings: &VowelSoundSettings,
    path: &[VowelPlace],
    duration: f64,
) -> Result<Tier> {
    let path = heard(path, duration)?;
    let mut tier = Tier::new(0.0, path.last().map_or(0.0, |p| p.time));
    for place in &path {
        let pitch = settings.pitch * 2.0f64.powf(settings.pitch_slope * place.time);
        let pitch = pitch.min(settings.pitch_maximum);
        tier.add(place.time, pitch.max(settings.pitch_minimum));
    }
    Ok(tier)
}

/// "Extract FormantGrid".
pub fn formant_grid(
    settings: &VowelSoundSettings,
    path: &[VowelPlace],
    duration: f64,
) -> Result<FormantGrid> {
    if !(settings.q1 > 0.0 && settings.q2 > 0.0) {
        return Err(Error::Setting(
            "The factors for the bandwidths must be positive.".into(),
        ));
    }
    let path = heard(path, duration)?;
    let end = path.last().map_or(0.0, |p| p.time);
    let mut grid = FormantGrid::empty(0.0, end, 2 + settings.higher.len());
    for place in &path {
        let first = [
            (place.f1, place.f1 / settings.q1),
            (place.f2, place.f2 / settings.q2),
        ];
        let higher = settings.higher.iter().map(|h| (h.frequency, h.bandwidth));
        let values = first.into_iter().chain(higher);
        for (formant, (frequency, bandwidth)) in grid.formants.iter_mut().zip(values) {
            add_point(&mut formant.frequency, place.time, frequency);
            add_point(&mut formant.bandwidth, place.time, bandwidth);
        }
    }
    Ok(grid)
}

/// The sound that Praat plays and publishes: 0.99 at its peak, with 5 ms of fading in and out.
/// `duration`, in seconds, counts only if the path is a single place.
pub fn vowel_sound(
    settings: &VowelSoundSettings,
    path: &[VowelPlace],
    duration: f64,
) -> Result<Sound> {
    let grid = formant_grid(settings, path, duration)?;
    let pitch = pitch_tier(settings, path, duration)?;
    let pulses = pitch_tier_pulses(&pitch, 0.5 * settings.sample_rate)?;
    let train = PulseTrainSettings {
        sample_rate: settings.sample_rate,
        ..PulseTrainSettings::SHORT
    };
    let mut sound = grid.filter(&source::pulse_train(&pulses, &train)?)?;
    let samples = (FADE / sound.axis.dx).floor() as usize;
    if samples >= 2 {
        for channel in &mut sound.channels {
            fade(channel, samples);
        }
    }
    Ok(sound)
}

/// `Sound_fadeIn`, from the first sample that is not 0 in 16 bits, and `Sound_fadeOut`.
fn fade(channel: &mut [f64], samples: usize) {
    let last = channel.len().saturating_sub(1);
    let heard = |x: &f64| x.abs() >= 0.5 / 65536.0;
    let start = channel.iter().position(heard).unwrap_or(last).min(last);
    let (silent, rest) = channel.split_at_mut(start);
    silent.fill(0.0);
    let n = samples.min(rest.len());
    if n >= 2 {
        for (i, x) in rest.iter_mut().take(n).enumerate() {
            *x *= 0.5 * (1.0 - (PI * i as f64 / (n - 1) as f64).cos());
        }
    }
    let n = samples.min(channel.len());
    if n >= 2 {
        for (i, x) in channel.iter_mut().rev().take(n).rev().enumerate() {
            *x *= 0.5 * (1.0 + (PI * i as f64 / (n - 1) as f64).cos());
        }
    }
}
