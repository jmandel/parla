//! Intensity: fon/Sound_to_Intensity.cpp, fon/Intensity.cpp and fon/Vector.cpp, by Paul Boersma.
use crate::{
    interpolate::value_at,
    track::{Accumulator, Track},
    Error, Result, Sampled, Sound,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntensitySettings {
    /// Lowest pitch in the recording, Hz; the window lasts 6.4 periods of it.
    pub floor: f64,
    /// Seconds; `None` = automatic (0.8 periods of the floor).
    pub time_step: Option<f64>,
    /// Remove any constant pressure offset, frame by frame.
    pub subtract_mean: bool,
}

impl Default for IntensitySettings {
    fn default() -> Self {
        IntensitySettings {
            floor: 100.0,
            time_step: None,
            subtract_mean: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Averaging {
    Energy,
    Sones,
    Db,
    Median,
}

/// dB re 20 µPa; -300 where there is no sound at all.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Intensity {
    pub axis: Sampled,
    pub db: Vec<f64>,
}

/// Protects against exhausting memory with a tiny time step.
const MAX_FRAMES: f64 = 1e7;

/// Half the length of the window, and the frames; or why there cannot be any.
pub(crate) fn plan(sound: &Sound, settings: &IntensitySettings) -> Result<(f64, Sampled)> {
    let floor = settings.floor;
    if !(floor > 0.0 && floor.is_finite()) {
        return Err(Error::Setting(
            "The pitch floor should be greater than 0.".into(),
        ));
    }
    // Not 3.2 / floor: the last bit decides how many samples and frames there are.
    let half_window = 3.2 * (1.0 / floor);
    let step = settings
        .time_step
        .filter(|&t| t > 0.0)
        .unwrap_or(half_window / 4.0);
    let sound_axis = &sound.axis;
    let duration = sound_axis.duration();
    if sound_axis.nx == 0 || 2.0 * half_window > duration {
        return Err(Error::Analysis(format!(
            "The recording is too short: for a pitch floor of {floor} Hz it should last at least {:.4} s, but it lasts {duration:.4} s.",
            2.0 * half_window
        )));
    }
    if duration / step > MAX_FRAMES {
        return Err(Error::Setting("The time step is too small.".into()));
    }
    Ok((
        half_window,
        sound_axis.short_term_frames(2.0 * half_window, step)?,
    ))
}

pub fn analyse(sound: &Sound, settings: &IntensitySettings) -> Result<Intensity> {
    let (half_window, axis) = plan(sound, settings)?;
    let sound_axis = &sound.axis;
    let half_samples = (half_window / sound_axis.dx).floor() as i64;
    let window: Vec<f64> = (-half_samples..=half_samples)
        .map(|i| {
            let x = i as f64 * sound_axis.dx / half_window;
            bessel_i0((2.0 * PI * PI + 0.5) * (1.0 - x * x).max(0.0).sqrt())
        })
        .collect();
    let db = (0..axis.nx)
        .map(|i| {
            // Nearest sample; the window is cut off at the ends, which should be a matter of a sample.
            let centre = (sound_axis.index(axis.x(i)) + 1.0 + 0.5).floor() as i64 - 1;
            let first = (centre - half_samples).max(0);
            let end = (centre + half_samples + 1).min(sound_axis.nx as i64);
            let offset = first - (centre - half_samples);
            let part = first as usize..end.max(first) as usize;
            let window = &window[offset as usize..][..part.len()];
            let mut energy = 0.0;
            for channel in &sound.channels {
                let samples = &channel[part.clone()];
                let mean = if settings.subtract_mean {
                    mean(samples)
                } else {
                    0.0
                };
                energy += weighted_energy(samples, window, mean);
            }
            let weight = window.iter().sum::<f64>() * sound.channels.len() as f64;
            decibels(energy / weight)
        })
        .collect();
    Ok(Intensity { axis, db })
}

fn decibels(square_pressure: f64) -> f64 {
    let relative = square_pressure / (2.0e-5 * 2.0e-5);
    // Also if the ratio is undefined, which cannot be told from silence.
    if relative >= 1e-30 {
        10.0 * relative.log10()
    } else {
        -300.0
    }
}

/// Summed so precisely that a constant signal has no energy left.
fn mean(samples: &[f64]) -> f64 {
    let sum: Accumulator = samples.iter().copied().collect();
    sum.value() / samples.len() as f64
}

fn weighted_energy(samples: &[f64], window: &[f64], mean: f64) -> f64 {
    let ((x, x_rest), (w, w_rest)) = (samples.as_chunks::<4>(), window.as_chunks::<4>());
    let term = |x: f64, w: f64| (x - mean) * (x - mean) * w;
    let mut sums = [0.0; 4];
    for (x, w) in x.iter().zip(w) {
        for i in 0..4 {
            sums[i] += term(x[i], w[i]);
        }
    }
    let rest: f64 = x_rest.iter().zip(w_rest).map(|(&x, &w)| term(x, w)).sum();
    sums.iter().sum::<f64>() + rest
}

/// `NUMbessel_i0_f`: Abramowitz & Stegun 9.8.1 and 9.8.2.
fn bessel_i0(x: f64) -> f64 {
    let polynomial = |t: f64, c: &[f64]| c.iter().rev().fold(0.0, |sum, c| sum * t + c);
    if x < 3.75 {
        let t = (x / 3.75) * (x / 3.75);
        polynomial(
            t,
            &[
                1.0, 3.5156229, 3.0899424, 1.2067492, 0.2659732, 0.0360768, 0.0045813,
            ],
        )
    } else {
        x.exp() / x.sqrt()
            * polynomial(
                3.75 / x,
                &[
                    0.39894228,
                    0.01328592,
                    0.00225319,
                    -0.00157565,
                    0.00916281,
                    -0.02057706,
                    0.02635537,
                    -0.01647633,
                    0.00392377,
                ],
            )
    }
}

/// In range queries, `from >= to` means the whole recording.
impl Intensity {
    /// Cubic interpolation, Praat's standard for this query. `None` outside the analysed frames.
    pub fn value_at_time(&self, t: f64) -> Option<f64> {
        self.interpolated(t, 2)
    }

    /// `Vector_getValueAtX`.
    fn interpolated(&self, t: f64, depth: usize) -> Option<f64> {
        let left_edge = self.axis.x1 - 0.5 * self.axis.dx;
        let right_edge = left_edge + self.axis.duration();
        (left_edge..=right_edge)
            .contains(&t)
            .then(|| value_at(&self.db, self.axis.index(t), depth))?
    }

    pub fn mean(&self, from: f64, to: f64, how: Averaging) -> Option<f64> {
        let mean_of = |convert: fn(f64) -> f64| {
            Track {
                axis: &self.axis,
                value: |i: usize| self.db.get(i).copied().map(convert),
            }
            .mean(from, to, true)
        };
        match how {
            Averaging::Energy => Some(10.0 * mean_of(|db| 10f64.powf(0.1 * db))?.log10()),
            Averaging::Sones => Some(10.0 * mean_of(|db| 2f64.powf(0.1 * db))?.log2()),
            Averaging::Db => mean_of(|db| db),
            Averaging::Median => self.quantile(from, to, 0.5),
        }
    }

    pub fn quantile(&self, from: f64, to: f64, q: f64) -> Option<f64> {
        Track {
            axis: &self.axis,
            value: |i: usize| self.db.get(i).copied(),
        }
        .quantile(from, to, q)
    }

    /// Parabolically interpolated.
    pub fn minimum(&self, from: f64, to: f64) -> Option<f64> {
        Some(self.extremum(from, to, -1.0)?.1)
    }

    /// When it is softest: `Vector_getXOfMinimum`.
    pub(crate) fn time_of_minimum(&self) -> Option<f64> {
        let time = self.extremum(0.0, 0.0, -1.0)?.0;
        Some(time.clamp(self.axis.xmin, self.axis.xmax))
    }

    pub fn maximum(&self, from: f64, to: f64) -> Option<f64> {
        Some(self.extremum(from, to, 1.0)?.1)
    }

    /// Time and value: `Vector_getMaximumAndX` for `sign` 1, `Vector_getMinimumAndX` for -1. Unlike `Track::maximum`, it reads the
    /// outer frames themselves rather than the curve at the edges of the range.
    fn extremum(&self, from: f64, to: f64, sign: f64) -> Option<(f64, f64)> {
        if from.is_nan() || to.is_nan() {
            return None;
        }
        let (from, to) = if from >= to {
            (self.axis.xmin, self.axis.xmax)
        } else {
            (from, to)
        };
        let frames = self.axis.window(from, to);
        if frames.is_empty() {
            // Between two frames: the larger of the values at the ends of the range.
            let left = (from, self.interpolated(from, 1)?);
            let right = self.interpolated(to, 1).map(|right| (to, right));
            let right = right.filter(|right| sign * right.1 > sign * left.1);
            return Some(right.unwrap_or(left));
        }
        let (first, last) = (frames.start, frames.end - 1);
        let y = |i: usize| sign * self.db[i];
        let inner = first.max(1)..=last.min(self.axis.nx.saturating_sub(2));
        let peaks = inner
            .filter(|&i| y(i) > y(i - 1) && y(i) >= y(i + 1))
            .map(|i| {
                let slope = 0.5 * (y(i + 1) - y(i - 1));
                let bend = (y(i) - y(i - 1)) + (y(i) - y(i + 1));
                let peak = y(i) + 0.5 * slope * slope / bend;
                (
                    self.axis.x1 + (i as f64 + slope / bend) * self.axis.dx,
                    peak,
                )
            });
        let edges = [first, last].map(|i| (self.axis.x(i), y(i)));
        let (time, highest) =
            edges
                .into_iter()
                .chain(peaks)
                .reduce(|a, b| if b.1 > a.1 { b } else { a })?;
        Some((time, sign * highest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unusual_input_gives_a_result_or_an_error() {
        for n in [0, 1, 100, 1023, 1024, 3000] {
            for channels in [vec![vec![0.0; n]], vec![vec![0.7; n]; 2]] {
                let sound = Sound::new(16000.0, channels);
                for floor in [f64::NAN, -1.0, 0.0, 1e-300, 100.0, 7000.0, 1e300] {
                    for time_step in [None, Some(0.0), Some(1e-300), Some(f64::NAN), Some(9.0)] {
                        let settings = IntensitySettings {
                            floor,
                            time_step,
                            subtract_mean: true,
                        };
                        if let Ok(intensity) = analyse(&sound, &settings) {
                            assert!(intensity.db.iter().all(|&db| db == -300.0));
                            for (from, to) in
                                [(0.0, 0.0), (0.05, 0.0501), (-3.0, -2.0), (f64::NAN, 1.0)]
                            {
                                intensity.minimum(from, to);
                                intensity.maximum(from, to);
                                intensity.mean(from, to, Averaging::Energy);
                                intensity.value_at_time(from);
                            }
                        }
                    }
                }
            }
        }
    }
}
