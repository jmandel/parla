//! Voice report, jitter and shimmer: `VoiceAnalysis.cpp`, `AmplitudeTier.cpp`, `H1minusH2Tier.cpp`
//! (Paul Boersma).
use crate::{
    pitch::{self, Pitch, PitchMethod, PitchSettings, PitchUnit},
    pulses::{self, mean_of_two, ratio, PeriodLimits, Pulses},
    tier::{Tier, TierPoint},
    track::Track,
    Result, Sound,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};
use std::ops::Range;

/// For the pitch analysis (raw cross-correlation) and for the periods and amplitudes found with it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceSettings {
    pub floor: f64,
    pub ceiling: f64,
    pub max_period_factor: f64,
    pub max_amplitude_factor: f64,
    pub silence_threshold: f64,
    pub voicing_threshold: f64,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        VoiceSettings {
            floor: 75.0,
            ceiling: 600.0,
            max_period_factor: 1.3,
            max_amplitude_factor: 1.6,
            silence_threshold: 0.03,
            voicing_threshold: 0.45,
        }
    }
}

impl VoiceSettings {
    /// The pitch analysis on which the report rests.
    pub fn pitch(&self) -> PitchSettings {
        PitchSettings {
            floor: self.floor,
            ceiling: self.ceiling,
            silence_threshold: self.silence_threshold,
            voicing_threshold: self.voicing_threshold,
            ..PitchSettings::standard(PitchMethod::RawCc)
        }
    }

    /// The intervals that the voice report regards as periods.
    pub fn period_limits(&self) -> PeriodLimits {
        PeriodLimits {
            shortest: 0.8 / self.ceiling,
            longest: 1.25 / self.floor,
            max_factor: self.max_period_factor,
        }
    }
}

/// The analysis from which all measures of voice quality come. The pitch, the pulses and the
/// limits for the report belong together, so they are made and kept together.
#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    pitch: Pitch,
    pulses: Pulses,
    settings: VoiceSettings,
}

/// Raw cross-correlation, which Praat recommends for voice research, and the pulses that follow from it.
pub fn analyse(sound: &Sound, settings: &VoiceSettings) -> Result<Voice> {
    let pitch = pitch::analyse(sound, &settings.pitch())?;
    Ok(Voice::new(sound, pitch, settings))
}

impl Voice {
    /// `pitch` must be the analysis of `sound` with `settings.pitch()`.
    pub(crate) fn new(sound: &Sound, pitch: Pitch, settings: &VoiceSettings) -> Voice {
        Voice {
            pulses: pulses::from_sound_and_pitch(sound, &pitch),
            pitch,
            settings: *settings,
        }
    }

    pub fn pitch(&self) -> &Pitch {
        &self.pitch
    }

    pub fn pulses(&self) -> &Pulses {
        &self.pulses
    }

    /// Of part of the recording that was analysed; `from >= to` means all of it.
    pub fn report(&self, sound: &Sound, from: f64, to: f64) -> VoiceReport {
        self.report_with(sound, &self.pulses, from, to)
    }

    /// The same with other pulses, that a person corrected.
    pub fn report_with(&self, sound: &Sound, pulses: &Pulses, from: f64, to: f64) -> VoiceReport {
        report(sound, &self.pitch, pulses, from, to, &self.settings)
    }
}

/// Fractions are 0..1, not percentages.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceReport {
    pub median_pitch: Option<f64>,
    pub mean_pitch: Option<f64>,
    pub sd_pitch: Option<f64>,
    pub min_pitch: Option<f64>,
    pub max_pitch: Option<f64>,
    pub pulses: usize,
    pub periods: usize,
    pub mean_period: Option<f64>,
    pub sd_period: Option<f64>,
    pub unvoiced_fraction: Option<f64>,
    pub voice_breaks: usize,
    pub voice_break_fraction: Option<f64>,
    pub jitter_local: Option<f64>,
    pub jitter_local_absolute: Option<f64>,
    pub jitter_rap: Option<f64>,
    pub jitter_ppq5: Option<f64>,
    pub jitter_ddp: Option<f64>,
    pub shimmer_local: Option<f64>,
    pub shimmer_local_db: Option<f64>,
    pub shimmer_apq3: Option<f64>,
    pub shimmer_apq5: Option<f64>,
    pub shimmer_apq11: Option<f64>,
    pub shimmer_dda: Option<f64>,
    pub mean_autocorrelation: Option<f64>,
    pub mean_nhr: Option<f64>,
    pub mean_hnr_db: Option<f64>,
    pub h1_minus_h2_points: Option<f64>,
    pub h1_minus_h2_curve: Option<f64>,
}

/// The report with Praat's freedom to combine any pitch, pulses and settings, for comparison with
/// Praat. Use [`analyse`]. `from >= to` means the whole recording.
#[doc(hidden)]
pub fn report(
    sound: &Sound,
    pitch: &Pitch,
    pulses: &Pulses,
    from: f64,
    to: f64,
    s: &VoiceSettings,
) -> VoiceReport {
    let (from, to) = if from >= to {
        (sound.axis.xmin, sound.axis.xmax)
    } else {
        (from, to)
    };
    let limits = s.period_limits();
    let pulse_count = pulses.window(from, to).len();
    let periods = pulses.period_statistics(from, to, &limits);
    let (voice_breaks, break_duration) = pulses.voice_breaks(from, to, limits.longest);
    let jitter = pulses.jitter(from, to, &limits);
    let shimmer = shimmer(sound, pulses, from, to, &limits, s.max_amplitude_factor);
    let h1_minus_h2 = h1_minus_h2(sound, pulses, from, to, &limits);
    let strength = |convert: fn(f64) -> f64| {
        Track {
            axis: &pitch.axis,
            value: |i| {
                pitch
                    .hertz(i)
                    .map(|_| convert(pitch.frames[i].candidates[0].strength))
            },
        }
        .mean(from, to, true)
    };
    VoiceReport {
        median_pitch: pitch.quantile(from, to, 0.5, PitchUnit::Hertz),
        mean_pitch: pitch.mean(from, to, PitchUnit::Hertz),
        sd_pitch: pitch.standard_deviation(from, to, PitchUnit::Hertz),
        min_pitch: pitch.minimum(from, to, PitchUnit::Hertz),
        max_pitch: pitch.maximum(from, to, PitchUnit::Hertz),
        pulses: pulse_count,
        periods: periods.count,
        mean_period: periods.mean,
        sd_period: periods.standard_deviation,
        unvoiced_fraction: unvoiced_fraction(pitch, from, to, s),
        voice_breaks,
        voice_break_fraction: (pulse_count > 1).then(|| break_duration / (to - from)),
        jitter_local: jitter.local,
        jitter_local_absolute: jitter.local_absolute,
        jitter_rap: jitter.rap,
        jitter_ppq5: jitter.ppq5,
        jitter_ddp: jitter.ddp,
        shimmer_local: shimmer.local,
        shimmer_local_db: shimmer.local_db,
        shimmer_apq3: shimmer.apq3,
        shimmer_apq5: shimmer.apq5,
        shimmer_apq11: shimmer.apq11,
        shimmer_dda: shimmer.dda,
        mean_autocorrelation: strength(|r| r),
        mean_nhr: strength(noise_to_harmonics),
        mean_hnr_db: strength(harmonics_to_noise_db),
        h1_minus_h2_points: h1_minus_h2.mean_of_points(from, to),
        h1_minus_h2_curve: h1_minus_h2.mean_of_curve(from, to),
    }
}

fn noise_to_harmonics(r: f64) -> f64 {
    if r <= 1e-15 {
        1e15
    } else if r > 1.0 - 1e-15 {
        1e-15
    } else {
        (1.0 - r) / r
    }
}

fn harmonics_to_noise_db(r: f64) -> f64 {
    if r <= 1e-15 {
        -150.0
    } else if r > 1.0 - 1e-15 {
        150.0
    } else {
        10.0 * (r / (1.0 - r)).log10()
    }
}

/// Fraction of frames that are too soft or have no strong enough candidate, whatever the path
/// finder decided about them.
fn unvoiced_fraction(pitch: &Pitch, from: f64, to: f64, s: &VoiceSettings) -> Option<f64> {
    let frames = pitch.frames.get(pitch.axis.window(from, to))?;
    let unvoiced = frames.iter().filter(|f| {
        f.intensity < s.silence_threshold
            || !f.candidates.iter().any(|c| {
                c.frequency > 0.0 && c.frequency < s.ceiling && c.strength >= s.voicing_threshold
            })
    });
    (!frames.is_empty()).then(|| unvoiced.count() as f64 / frames.len() as f64)
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shimmer {
    pub local: Option<f64>,
    pub local_db: Option<f64>,
    pub apq3: Option<f64>,
    pub apq5: Option<f64>,
    pub apq11: Option<f64>,
    pub dda: Option<f64>,
}

pub fn shimmer(
    sound: &Sound,
    pulses: &Pulses,
    from: f64,
    to: f64,
    limits: &PeriodLimits,
    max_amplitude_factor: f64,
) -> Shimmer {
    let peaks = period_amplitudes(sound, pulses, from, to, limits);
    let Some((_, all_but_last)) = peaks.split_last().filter(|(_, rest)| !rest.is_empty()) else {
        return Shimmer::default();
    };
    // Mean of a measure over all stretches of `n` peaks that are a regular distance apart and
    // similar in amplitude.
    let mean = |n: usize, measure: fn(&[TierPoint]) -> f64| {
        let (mut sum, mut count) = (0.0, 0);
        for w in peaks.windows(n) {
            let regular = w.windows(2).all(|p| {
                (limits.accept_all() || limits.contains(p[1].time - p[0].time))
                    && ratio(p[0].value, p[1].value) <= max_amplitude_factor
            });
            if regular {
                sum += measure(w);
                count += 1;
            }
        }
        (count > 0).then(|| sum / count as f64)
    };
    // Praat leaves the last peak out of the mean amplitude.
    let mean_amplitude =
        all_but_last.iter().map(|p| p.value).sum::<f64>() / all_but_last.len() as f64;
    let relative = |x: Option<f64>| x.map(|x| x / mean_amplitude);
    let from_average = |w: &[TierPoint]| {
        let average = w.iter().map(|p| p.value).sum::<f64>() / w.len() as f64;
        (w[w.len() / 2].value - average).abs()
    };
    let apq3 = relative(mean(3, from_average));
    Shimmer {
        local: relative(mean(2, |w| (w[0].value - w[1].value).abs())),
        local_db: mean(2, |w| (w[0].value / w[1].value).log10().abs()).map(|x| 20.0 * x),
        apq3,
        apq5: relative(mean(5, from_average)),
        apq11: relative(mean(11, from_average)),
        dda: apq3.map(|x| 3.0 * x),
    }
}

/// Amplitude around each pulse that lies between two similar periods:
/// `PointProcess_Sound_to_AmplitudeTier_period`.
fn period_amplitudes(
    sound: &Sound,
    pulses: &Pulses,
    from: f64,
    to: f64,
    limits: &PeriodLimits,
) -> Vec<TierPoint> {
    pulses.times[pulses.window(from, to)]
        .windows(3)
        .filter_map(|t| {
            let (p1, p2) = (t[1] - t[0], t[2] - t[1]);
            let regular = limits.accept_all()
                || (limits.contains(p1)
                    && limits.contains(p2)
                    && ratio(p1, p2) <= limits.max_factor);
            let value = regular
                .then(|| hann_windowed_rms(sound, t[1], 0.2 * p1, 0.2 * p2))?
                .filter(|&v| v > 0.0)?;
            Some(TierPoint { time: t[1], value })
        })
        .collect()
}

fn hann_windowed_rms(sound: &Sound, middle: f64, left: f64, right: f64) -> Option<f64> {
    let samples = sound.axis.window(middle - left, middle + right);
    if samples.len() < 3 {
        return None;
    }
    let (mut squares, mut weights) = (0.0, 0.0);
    for i in samples {
        let t = sound.axis.x(i) - middle;
        let window = 0.5 + 0.5 * (PI * t / if t < 0.0 { left } else { right }).cos();
        squares += (mean_of_two(sound, i) * window).powi(2);
        weights += window * window;
    }
    Some((squares / weights).sqrt())
}

/// Level of the first harmonic above the second, in dB, for every period:
/// `PointProcess_Sound_to_H1minusH2Tier_u`.
pub fn h1_minus_h2(
    sound: &Sound,
    pulses: &Pulses,
    from: f64,
    to: f64,
    limits: &PeriodLimits,
) -> Tier {
    let periods: Vec<(f64, f64)> = pulses.times[pulses.window(from, to)]
        .windows(2)
        .map(|t| (t[0], t[1]))
        .filter(|(start, end)| limits.accept_all() || limits.contains(end - start))
        .collect();
    // Periods of the same number of samples have the same sines and cosines, so take those together.
    let mut by_length: Vec<(usize, usize)> = periods
        .iter()
        .map(|&(start, end)| sound.axis.window(start, end).len())
        .enumerate()
        .map(|(i, length)| (length, i))
        .filter(|&(length, _)| length >= 3)
        .collect();
    by_length.sort_unstable();
    let mut levels = vec![f64::NAN; periods.len()];
    for same in by_length.chunk_by(|a, b| a.0 == b.0) {
        let waves = [1.0, 2.0].map(|harmonic| wave(harmonic, same[0].0));
        for &(_, i) in same {
            let samples = sound.axis.window(periods[i].0, periods[i].1);
            let [h1, h2] = [0, 1].map(|j| strength(sound, &samples, &waves[j]));
            levels[i] = 10.0 * (h1 / h2).log10();
        }
    }
    let points = periods
        .iter()
        .zip(levels)
        .filter(|(_, value)| value.is_finite())
        .map(|((start, end), value)| TierPoint {
            time: 0.5 * (start + end),
            value,
        })
        .collect();
    Tier {
        xmin: from,
        xmax: to,
        points,
    }
}

/// Cosine and sine of `harmonic` periods in `n` samples.
fn wave(harmonic: f64, n: usize) -> Vec<[f64; 2]> {
    let angle = |k: usize| harmonic * TAU * (k as f64 + 0.5) / n as f64;
    let pair = |(sin, cos)| [cos, sin];
    (0..n).map(|k| pair(angle(k).sin_cos())).collect()
}

/// Energy of the samples at the frequency of `wave`, not normalised.
fn strength(sound: &Sound, samples: &Range<usize>, wave: &[[f64; 2]]) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for channel in &sound.channels {
        for (x, [cos, sin]) in channel[samples.clone()].iter().zip(wave) {
            re += x * cos;
            im += x * sin;
        }
    }
    re * re + im * im
}
