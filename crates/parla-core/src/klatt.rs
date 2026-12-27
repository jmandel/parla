//! The same vowel by Klatt's synthesis, as far as Praat's "Create KlattGrid from vowel" and "To
//! Sound" need it: `KlattGrid.cpp` and `Resonator.cpp` (David Weenink).
//!
//! The sound has only voicing and oral formants in cascade. Praat adds noise of zero amplitude to it,
//! so nothing is random. Without the other tiers of a KlattGrid, the glottis closes at once
//! (collision phase 0) and its flow is x^3 - x^4 during 0.7 of each period.
use crate::{
    formant_grid::{FormantGrid, Resonance},
    manipulation::pitch_tier_pulses,
    tier::{add_point, Tier},
    Error, Result, Sound,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

const OPEN_PHASE: f64 = 0.7;
const POWER1: f64 = 3.0;
const POWER2: f64 = 4.0;
const FORMANTS: usize = 15;

/// Praat's "Create KlattGrid from vowel". Frequencies and bandwidths are in Hz.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct KlattVowelSettings {
    pub duration: f64,
    pub pitch: f64,
    /// A formant at 0 is left out; so are F2, F3 and F4.
    pub f1: f64,
    pub b1: f64,
    pub f2: f64,
    pub b2: f64,
    pub f3: f64,
    pub b3: f64,
    pub f4: f64,
    /// Bandwidth of F4 and higher, as part of the frequency.
    pub bandwidth_fraction: f64,
    /// Between F5, F6 and so on to F15, which start above the highest of the others; 0 = none of them.
    pub interval: f64,
}

impl Default for KlattVowelSettings {
    fn default() -> Self {
        KlattVowelSettings {
            duration: 0.4,
            pitch: 125.0,
            f1: 800.0,
            b1: 50.0,
            f2: 1200.0,
            b2: 50.0,
            f3: 2300.0,
            b3: 100.0,
            f4: 2800.0,
            bandwidth_fraction: 0.05,
            interval: 1000.0,
        }
    }
}

/// `KlattGrid_createFromVowel`, then [`synthesise`]. Praat's sampling frequency is 44100 Hz.
pub fn vowel(settings: &KlattVowelSettings, sample_rate: f64) -> Result<Sound> {
    let s = settings;
    let positive = [s.duration, s.pitch, s.b1, s.b2, s.b3, s.bandwidth_fraction];
    if !positive.iter().all(|x| *x > 0.0 && x.is_finite()) {
        return Err(Error::Setting(
            "The duration, the pitch and the bandwidths must be positive.".into(),
        ));
    }
    if ![s.f1, s.f2, s.f3, s.f4, s.interval]
        .iter()
        .all(|x| x.is_finite())
    {
        return Err(Error::Setting("The formants must be numbers.".into()));
    }
    let mut pitch = Tier::new(0.0, s.duration);
    pitch.add(0.0, s.pitch);
    let mut grid = FormantGrid::empty(0.0, s.duration, FORMANTS);
    let highest = s.f1.max(s.f2).max(s.f3).max(s.f4);
    let fraction = s.bandwidth_fraction;
    let named = [
        (s.f1, s.b1),
        (s.f2, s.b2),
        (s.f3, s.b3),
        (s.f4, s.f4 * fraction),
    ];
    let higher = (1..).map(|i| {
        let frequency = highest + i as f64 * s.interval;
        (
            if s.interval > 0.0 { frequency } else { 0.0 },
            frequency * fraction,
        )
    });
    for (formant, (f, b)) in grid
        .formants
        .iter_mut()
        .zip(named.into_iter().chain(higher))
    {
        if f > 0.0 {
            add_point(&mut formant.frequency, 0.0, f);
            add_point(&mut formant.bandwidth, 0.0, b);
        }
    }
    synthesise(&pitch, &grid, sample_rate)
}

/// `KlattGrid_to_Sound` for a KlattGrid with only pitch, oral formants, and a constant amplitude of
/// voicing, which does not matter because the peak becomes 0.99. The vowel editor's "Extract
/// KlattGrid" makes such a grid.
pub fn synthesise(pitch: &Tier, formants: &FormantGrid, sample_rate: f64) -> Result<Sound> {
    if pitch.points.is_empty() {
        return Err(Error::Setting("The pitch curve has no points.".into()));
    }
    let mut sound = glottal_flow(pitch, sample_rate)?;
    let dx = sound.axis.dx;
    for formant in &formants.formants {
        formant.filter(&mut sound, |f, b| {
            // A formant above half the sampling frequency does nothing, or stays where it was.
            (f <= 0.5 / dx).then(|| {
                let r = (-PI * dx * b).exp();
                let before = r * r;
                let last = -2.0 * r * (2.0 * PI * f * dx).cos();
                let resonance = Resonance {
                    gain: 1.0,
                    last,
                    before,
                };
                Resonance {
                    gain: resonance.level_at_zero(),
                    ..resonance
                }
            })
        });
    }
    sound.scale_peak(0.99)?;
    Ok(sound)
}

/// `PhonationGrid_PhonationTier_to_Sound_voiced`: the derivative of the flow, on no particular scale.
fn glottal_flow(pitch: &Tier, sample_rate: f64) -> Result<Sound> {
    let pulses = pitch_tier_pulses(pitch, 0.5 * sample_rate)?;
    let size = ((pitch.xmax - pitch.xmin) * sample_rate).ceil();
    let mut sound = Sound::silence_of(pitch.xmin, pitch.xmax, sample_rate, size)?;
    let axis = sound.axis;
    let Some(samples) = sound.channels.first_mut() else {
        return Ok(sound);
    };
    let lowest = pitch
        .points
        .iter()
        .fold(f64::INFINITY, |m, p| m.min(p.value));
    let longest = 2.0 / lowest;
    let last = samples.len() as i64 - 1;
    // The flow one sample before the first, for the difference.
    let mut before_first = 0.0;
    for (i, &t) in pulses.times.iter().enumerate() {
        let before = i.checked_sub(1).and_then(|i| pulses.times.get(i));
        let next = pulses.times.get(i + 1);
        let near = |period: &f64| *period <= longest;
        let period = before
            .map(|b| t - b)
            .filter(near)
            .or_else(|| next.map(|n| n - t).filter(near))
            .unwrap_or(0.5 * longest);
        let open = period * OPEN_PHASE;
        let middle = axis.low_index(t) as i64;
        let from = middle
            .saturating_sub((open / axis.dx).floor() as i64)
            .max(-1);
        for j in from..=middle.min(last) {
            let phase = (axis.x1 + j as f64 * axis.dx - (t - open)) / open;
            if phase > 0.0 {
                let flow = phase.powf(POWER1) - phase.powf(POWER2);
                match samples.get_mut(j as usize) {
                    Some(x) if j >= 0 => *x += flow,
                    _ => before_first = flow,
                }
            }
        }
    }
    let mut previous = before_first;
    for x in samples {
        (*x, previous) = (*x - previous, *x);
    }
    Ok(sound)
}
