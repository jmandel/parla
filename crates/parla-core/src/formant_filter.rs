//! A spectrogram through filters that each let one resonance pass, with bandwidths that follow the pitch, so that it
//! shows formants and not harmonics: `Sound_Pitch_to_FormantFilter` (dwtools/FilterBank.cpp), by David Weenink. In
//! Praat's menus it is now "To Spectrogram (pitch-dependent)", which gives the same without decibels.
use crate::elementary::exp;
use crate::{
    lpc::{erfc, Windows},
    parallel::map_ranges,
    pitch::{Pitch, PitchUnit},
    spectrogram::Spectrogram,
    spectrum,
    track::Accumulator,
    Error, Result, Sampled, Sound,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, SQRT_2};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormantFilterSettings {
    /// Effective length, s; the Gaussian window itself is twice as long.
    pub window_length: f64,
    pub time_step: f64,
    /// Hz
    pub first_frequency: f64,
    /// Between the filters.
    pub frequency_step: f64,
    /// Hz; at most (and if 0, exactly) the Nyquist frequency.
    pub max_frequency: f64,
    /// Bandwidth of the filters as a multiple of the pitch, or in voiceless frames, of the median pitch.
    pub relative_bandwidth: f64,
}

impl Default for FormantFilterSettings {
    fn default() -> Self {
        FormantFilterSettings {
            window_length: 0.015,
            time_step: 0.005,
            first_frequency: 100.0,
            frequency_step: 50.0,
            max_frequency: 0.0,
            relative_bandwidth: 1.1,
        }
    }
}

/// Hz; for the bandwidths if there is no pitch at all.
const STANDARD_PITCH: f64 = 100.0;

/// More would only take long.
const MAX_FILTERS: f64 = 5000.0;

/// 1 GB of results.
const MAX_CELLS: f64 = (1 << 27) as f64;

/// dB re 20 µPa; what Praat gives for less.
const FLOOR: f64 = -20.0;

/// Power densities in Pa²/Hz. Of the first channel only, as in Praat.
pub fn analyse(
    sound: &Sound,
    pitch: &Pitch,
    settings: &FormantFilterSettings,
) -> Result<Spectrogram> {
    let FormantFilterSettings {
        window_length,
        time_step,
        first_frequency,
        frequency_step,
        max_frequency,
        relative_bandwidth,
    } = *settings;
    for (value, name) in [
        (window_length, "window length"),
        (time_step, "time step"),
        (first_frequency, "frequency of the first filter"),
        (frequency_step, "distance between the filters"),
        (relative_bandwidth, "relative bandwidth"),
    ] {
        if !(value > 0.0 && value.is_finite()) {
            return Err(Error::Setting(format!(
                "The {name} should be greater than 0."
            )));
        }
    }
    let Some(samples) = sound.channels.first().filter(|_| sound.axis.nx > 0) else {
        return Err(Error::Analysis("The recording is empty.".into()));
    };
    let nyquist = 0.5 / sound.axis.dx;
    let highest = match max_frequency {
        f if f > 0.0 => f.min(nyquist),
        _ => nyquist,
    };
    let filters = ((highest - first_frequency) / frequency_step + 0.5).floor();
    if filters < 1.0 {
        return Err(Error::Setting(
            "There is no room for a filter below the maximum frequency.".into(),
        ));
    }
    if filters > MAX_FILTERS || filters * (sound.axis.duration() / time_step) > MAX_CELLS {
        return Err(Error::Setting(
            "The time step or the distance between the filters is too small.".into(),
        ));
    }
    let length = 2.0 * window_length;
    let time = sound.axis.short_term_frames(length, time_step)?;
    let windows = Windows::new(time, sound.axis, length);
    let size = Windows::samples(length, sound.axis.dx);
    if size < 2 {
        return Err(Error::Setting("The window is too short.".into()));
    }
    let frequency = Sampled {
        xmin: 0.0,
        xmax: highest,
        nx: filters as usize,
        dx: frequency_step,
        x1: first_frequency,
    };
    let median = pitch.quantile(0.0, 0.0, 0.5, PitchUnit::Hertz);
    let median = median.unwrap_or(STANDARD_PITCH);
    let correction = 1.0 / power_of_window(size);

    let parts = map_ranges(time.nx, 16, |frames| {
        let mut power = Vec::with_capacity(frames.len() * frequency.nx);
        for frame in frames {
            let f0 = pitch.value_at_time(time.x(frame), PitchUnit::Hertz, false);
            let bandwidth = relative_bandwidth * f0.unwrap_or(median);
            let part = Sound::new(
                1.0 / sound.axis.dx,
                vec![windows.windowed(samples, 0, frame, 0.0)],
            );
            let spectrum = spectrum::from_sound(&part)?;
            // Positive and negative frequencies together, except at both ends.
            let scale = 2.0 * spectrum.axis.dx / length;
            let last = spectrum.bins.len() - 1;
            let bins: Vec<(f64, f64)> = (1..=last)
                .map(|i| {
                    let half = if i == last { 0.5 } else { 1.0 };
                    (
                        spectrum.axis.x(i),
                        spectrum.bins[i].norm_sqr() * scale * half * correction,
                    )
                })
                .collect();
            power.extend(
                (0..frequency.nx).map(|k| through_filter(&bins, frequency.x(k), bandwidth)),
            );
        }
        Ok(power)
    })?;
    Ok(Spectrogram {
        time,
        frequency,
        power: parts.concat(),
    })
}

/// Of pairs of frequency and power. The filter's response to frequency `f` is `ifB / (centre² - f² + ifB)`.
fn through_filter(bins: &[(f64, f64)], centre: f64, bandwidth: f64) -> f64 {
    const LANES: usize = 4;
    let response = |&(f, power): &(f64, f64)| {
        let distance = (centre * centre - f * f) / (bandwidth * f);
        power / (distance * distance + 1.0)
    };
    let (blocks, rest) = bins.as_chunks::<LANES>();
    let mut sums = [0.0; LANES];
    for block in blocks {
        for (sum, bin) in sums.iter_mut().zip(block) {
            *sum += response(bin);
        }
    }
    let all = sums.into_iter().chain(rest.iter().map(response));
    all.collect::<Accumulator>().value()
}

/// The decibels of Praat's FormantFilter object.
pub fn db(power: f64) -> f64 {
    let db = 10.0 * power.log10() - 10.0 * 4e-10f64.log10();
    db.max(FLOOR)
}

/// Mean square of the Gaussian window of `n` samples.
fn power_of_window(n: usize) -> f64 {
    let (more, less) = (n as f64 + 1.0, n as f64 - 1.0);
    let edge = exp(-12.0);
    let (sqrt_pi, sqrt3) = (PI.sqrt(), 3f64.sqrt());
    let x = 2.0 * sqrt3 * less / more;
    let whole = sqrt_pi * sqrt3 * SQRT_2 * (1.0 - erfc(x * SQRT_2)) * more;
    let edges = 4.0 * sqrt_pi * sqrt3 * edge * (1.0 - erfc(x)) * more;
    (whole - edges + 24.0 * less * edge * edge) / ((edge - 1.0) * (edge - 1.0) * 24.0 * less)
}
