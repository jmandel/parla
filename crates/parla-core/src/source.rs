//! Sounds made from pulses, as a voice source for [`crate::formant_grid`]: `PointProcess_and_Sound.cpp`,
//! `PitchTier_to_Sound.cpp` and `Sound_filterWithFormants` in `Sound.cpp` (Paul Boersma).
//!
//! No random numbers are used. The pulses of a pitch curve come from
//! [`crate::manipulation::pitch_tier_pulses`].
use crate::{formant_grid, pulses::Pulses, tier::Tier, Error, Result, Sound};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// A glottal flow derivative: "To Sound (phonation)".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PhonationSettings {
    pub sample_rate: f64,
    /// The first period after a pause is softened twice by this factor, the second once.
    pub adaptation_factor: f64,
    /// Pulses further apart than this, in seconds, belong to different voiced stretches.
    pub maximum_period: f64,
    /// The part of the period in which the glottis is open.
    pub open_phase: f64,
    /// How fast the flow dies out after closure, as part of the period.
    pub collision_phase: f64,
    /// The flow is x^power1 - x^power2 while the glottis is open, with x from 0 to 1.
    pub power1: f64,
    pub power2: f64,
}

impl Default for PhonationSettings {
    fn default() -> Self {
        PhonationSettings {
            sample_rate: 44100.0,
            adaptation_factor: 1.0,
            maximum_period: 0.05,
            open_phase: 0.7,
            collision_phase: 0.03,
            power1: 3.0,
            power2: 4.0,
        }
    }
}

/// Clicks with a flat spectrum: "To Sound (pulse train)".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PulseTrainSettings {
    pub sample_rate: f64,
    /// The first pulse after a pause is softened twice by this factor, the second once.
    pub adaptation_factor: f64,
    /// A pause is longer than this, in seconds.
    pub adaptation_time: f64,
    /// Samples on each side that a pulse between two samples is spread over.
    pub interpolation_depth: usize,
}

impl Default for PulseTrainSettings {
    fn default() -> Self {
        PulseTrainSettings {
            sample_rate: 44100.0,
            adaptation_factor: 1.0,
            adaptation_time: 0.05,
            interpolation_depth: 2000,
        }
    }
}

impl PulseTrainSettings {
    /// What Praat plays pulses with, and the source of its hum and of its vowel editor.
    pub const SHORT: Self = PulseTrainSettings {
        sample_rate: 44100.0,
        adaptation_factor: 0.7,
        adaptation_time: 0.05,
        interpolation_depth: 30,
    };
}

fn positive(value: f64, name: &str) -> Result<()> {
    if value > 0.0 && value.is_finite() {
        Ok(())
    } else {
        Err(Error::Setting(format!(
            "The {name} must be a positive number."
        )))
    }
}

/// An empty sound with room for the pulses.
fn room_for(pulses: &Pulses, sample_rate: f64) -> Result<Sound> {
    let range = pulses.xmin..=pulses.xmax;
    if !pulses.times.iter().all(|t| range.contains(t)) {
        return Err(Error::Setting(
            "Pulses must lie within the time range.".into(),
        ));
    }
    Sound::silence(pulses.xmin, pulses.xmax, sample_rate)
}

/// `PointProcess_to_Sound_phonation`; the peak is 0.9.
pub fn phonation(pulses: &Pulses, settings: &PhonationSettings) -> Result<Sound> {
    let &PhonationSettings {
        sample_rate,
        adaptation_factor: adaptation,
        maximum_period,
        open_phase,
        collision_phase,
        power1,
        power2,
    } = settings;
    positive(adaptation, "adaptation factor")?;
    positive(maximum_period, "maximum period")?;
    positive(open_phase, "open phase")?;
    positive(power1, "first power")?;
    positive(power2, "second power")?;
    if power1 == power2 {
        return Err(Error::Setting("The two powers must differ.".into()));
    }
    if !collision_phase.is_finite() {
        return Err(Error::Setting(
            "The collision phase must be a number.".into(),
        ));
    }
    let mut sound = room_for(pulses, sample_rate)?;
    let axis = sound.axis;
    let Some(samples) = sound.channels.first_mut() else {
        return Ok(sound);
    };
    let flow = |phase: f64| phase.powf(power1) - phase.powf(power2);
    let derivative =
        |phase: f64| power1 * phase.powf(power1 - 1.0) - power2 * phase.powf(power2 - 1.0);
    let a = (power1 + power2 + 1.0) / (power2 - power1);

    // The flow follows its curve until the pulse, `closure` periods after it opened, and then
    // dies out from there without a jump.
    let mut closure = open_phase;
    if collision_phase > 0.0 {
        let mut left = (power1 / power2).powf(1.0 / (power2 - power1));
        let mut right = 1.0;
        for _ in 0..50 {
            let middle = 0.5 * (left + right);
            if -flow(middle) / derivative(middle) > collision_phase / open_phase {
                left = middle;
            } else {
                right = middle;
            }
            closure = middle * open_phase;
        }
    }

    let times = &pulses.times;
    let last = samples.len() as i64 - 1;
    for (i, &t) in times.iter().enumerate() {
        let before = i.checked_sub(1).and_then(|i| times.get(i));
        let second_before = i.checked_sub(2).and_then(|i| times.get(i));
        // First look left, because that is where the open phase is.
        let near = |period: &f64| *period <= maximum_period;
        let period = before
            .map(|b| t - b)
            .filter(near)
            .or_else(|| times.get(i + 1).map(|n| n - t).filter(near))
            .unwrap_or(0.5 * maximum_period);
        let open = period * open_phase;
        let te = closure * period;
        let amplitude = a / open
            * match (before, second_before) {
                (None, _) => adaptation * adaptation,
                (Some(b), _) if *b < t - maximum_period => adaptation * adaptation,
                (Some(_), None) => adaptation,
                (Some(b), Some(s)) if *s < b - maximum_period => adaptation,
                _ => 1.0,
            };

        let middle = axis.nearest_index(t) as i64;
        let from = middle.saturating_sub((te / axis.dx).floor() as i64).max(0);
        for j in from..=middle.min(last) {
            let phase = (axis.x(j as usize) - (t - te)) / open;
            if phase > 0.0 {
                samples[j as usize] += amplitude * derivative(phase);
            }
        }

        let phase = te / open;
        let flow = amplitude * open * flow(phase);
        if flow > 0.0 {
            let slope = amplitude * derivative(phase);
            let ta = -flow / slope;
            let factor = (-axis.dx / ta).exp();
            let mut value = slope * factor;
            let to = middle.saturating_add((20.0 * ta / axis.dx).floor() as i64);
            for j in (middle + 1).max(0)..=to.min(last) {
                samples[j as usize] += value;
                value *= factor;
            }
        }
    }
    sound.scale_peak(0.9)?;
    Ok(sound)
}

/// `PointProcess_to_Sound_pulseTrain`. Not scaled: a pulse is 0.9 high.
pub fn pulse_train(pulses: &Pulses, settings: &PulseTrainSettings) -> Result<Sound> {
    positive(settings.adaptation_factor, "adaptation factor")?;
    positive(settings.adaptation_time, "adaptation time")?;
    if settings.interpolation_depth == 0 {
        return Err(Error::Setting(
            "The interpolation depth must be at least 1 sample.".into(),
        ));
    }
    let mut sound = room_for(pulses, settings.sample_rate)?;
    let axis = sound.axis;
    let Some(samples) = sound.channels.first_mut() else {
        return Ok(sound);
    };
    let last = samples.len() as i64 - 1;
    let depth = i64::try_from(settings.interpolation_depth).unwrap_or(i64::MAX);
    let times = &pulses.times;
    for (i, &t) in times.iter().enumerate() {
        let follows = |back: usize| {
            i.checked_sub(back)
                .and_then(|i| times.get(i))
                .is_some_and(|&b| b >= t - settings.adaptation_time)
        };
        let mut amplitude = 0.9;
        if !follows(2) {
            amplitude *= settings.adaptation_factor;
            if !follows(1) {
                amplitude *= settings.adaptation_factor;
            }
        }
        let middle = axis.nearest_index(t) as i64;
        let from = middle.saturating_sub(depth).max(0);
        let to = middle.saturating_add(depth).min(last);
        let left = (middle - from + 1) as f64;
        let right = (to - middle + 1) as f64;
        let mut angle = PI * (axis.x(from as usize) - t) / axis.dx;
        let mut half = 0.5 * amplitude * angle.sin();
        for j in from..=to {
            samples[j as usize] += if angle.abs() < 1e-6 {
                amplitude
            } else {
                let width = if angle < 0.0 { left } else { right };
                half * (1.0 + (angle / width).cos()) / angle
            };
            angle += PI;
            half = -half;
        }
    }
    Ok(sound)
}

/// Six fixed formants over pulses, to hear a pitch curve: "To Sound (hum)". The peak is 0.99.
pub fn hum(pulses: &Pulses) -> Result<Sound> {
    let mut sound = pulse_train(pulses, &PulseTrainSettings::SHORT)?;
    add_hum(&mut sound)?;
    Ok(sound)
}

/// `Sound_filterWithFormants`, with the formants of the hum: also Praat's "Hum" option for the
/// other sounds of a pitch curve.
pub fn add_hum(sound: &mut Sound) -> Result<()> {
    // Praat leaves out a first sample that rounding puts just before the start.
    let samples = sound.axis.window(sound.axis.xmin, sound.axis.xmax);
    if samples.len() < 3 {
        return Err(Error::Analysis("The sound is too short.".into()));
    }
    let emphasis = (-2.0 * PI * 50.0 * sound.axis.dx).exp();
    let dx = sound.axis.dx;
    for channel in &mut sound.channels {
        let channel = channel.get_mut(samples.clone()).unwrap_or_default();
        let mut last = 0.0;
        for x in &mut *channel {
            *x += emphasis * last;
            last = *x;
        }
        for (frequency, bandwidth) in [
            (600.0, 50.0),
            (1400.0, 100.0),
            (2400.0, 200.0),
            (3400.0, 300.0),
            (4500.0, 400.0),
            (5500.0, 500.0),
        ] {
            formant_grid::resonate(channel, dx, frequency, bandwidth);
        }
    }
    sound.scale_peak(0.99)
}

/// A pure tone that follows a pitch curve: `PitchTier_to_Sound_sine`.
pub fn sine(pitch: &Tier, sample_rate: f64) -> Result<Sound> {
    let mut sound = Sound::silence(pitch.xmin, pitch.xmax, sample_rate)?;
    let axis = sound.axis;
    let mut phase = 0.0;
    for (i, x) in sound.channels.iter_mut().flatten().enumerate().skip(1) {
        let time = axis.x1 + (i as f64 - 0.5) * axis.dx;
        let Some(frequency) = pitch.value_at(time) else {
            return Err(Error::Setting("The pitch curve has no points.".into()));
        };
        phase += frequency * axis.dx;
        *x = 0.5 * (2.0 * PI * phase).sin();
    }
    Ok(sound)
}
