//! `Sound_and_Spectrum.cpp`, `Spectrum.cpp`, `Ltas.cpp`, by Paul Boersma.
use crate::fft::{RealFft, C64};
use crate::fftpack::Fftpack;
use crate::interpolate::{improve_maximum, PeakInterpolation};
use crate::long_fft::{self, reserve};
use crate::ltas::Band;
use crate::track::{Accumulator, Track};
use crate::{Error, Result, Sampled, Sound};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq)]
pub struct Spectrum {
    pub axis: Sampled,
    pub bins: Vec<C64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpectralMoments {
    pub centre_of_gravity: f64,
    pub standard_deviation: f64,
    pub skewness: f64,
    pub kurtosis: f64,
}

/// Of the mean of the channels, in Pa/Hz, zero-padded to a power of two: Praat's "fast".
pub fn from_sound(sound: &Sound) -> Result<Spectrum> {
    let nx = sound.axis.nx;
    check(sound)?;
    let n = nx.next_power_of_two();
    let mut bins = reserve(n / 2 + 1)?;
    bins.resize(n / 2 + 1, C64::default());
    let value = |i: usize| if i < nx { sound.mono(i) } else { 0.0 };
    long_fft::spectrum(n, value, |place, values| {
        let im = values.get(1).copied().unwrap_or(0.0);
        bins[place.div_ceil(2)] = C64::new(values[0], im);
    })?;
    Ok(scaled(bins, sound.axis.dx, n))
}

/// As `from_sound`, without zeros. The web app does not use it, and so does without `rustfft`, a fifth of the code.
pub fn exact(sound: &Sound) -> Result<Spectrum> {
    let nx = sound.axis.nx;
    if nx.is_power_of_two() {
        return from_sound(sound);
    }
    check(sound)?;
    let samples: Vec<f64> = (0..nx).map(|i| sound.mono(i)).collect();
    Ok(scaled(
        RealFft::new(nx).forward(&samples),
        sound.axis.dx,
        nx,
    ))
}

fn check(sound: &Sound) -> Result<()> {
    if sound.axis.nx == 0 || sound.channels.is_empty() {
        return Err(Error::Analysis("The recording is empty.".into()));
    }
    Ok(())
}

/// From the transform of `n` samples.
fn scaled(mut bins: Vec<C64>, dx: f64, n: usize) -> Spectrum {
    for bin in &mut bins {
        *bin *= dx;
    }
    Spectrum {
        axis: Sampled {
            xmin: 0.0,
            xmax: 0.5 / dx,
            nx: bins.len(),
            dx: 1.0 / (dx * n as f64),
            x1: 0.0,
        },
        bins,
    }
}

impl Spectrum {
    /// The sound this is the spectrum of, starting at time 0.
    pub fn to_sound(&self) -> Sound {
        self.sound_by(|n| match n.is_power_of_two() {
            true => Fftpack::new(n).samples(&self.bins),
            false => RealFft::new(n).inverse(&self.bins),
        })
    }

    /// The same for what `from_sound` gave, whose number of samples is a power of two. It does without `rustfft`: see `exact`.
    pub(crate) fn to_padded_sound(&self) -> Sound {
        self.sound_by(|n| Fftpack::new(n.next_power_of_two()).samples(&self.bins))
    }

    fn sound_by(&self, inverse: impl Fn(usize) -> Vec<f64>) -> Sound {
        let Some(last) = self.bins.last() else {
            return Sound::new(1.0, vec![Vec::new()]);
        };
        // With an even number of samples, the last bin lies at the Nyquist frequency and is real.
        let last_frequency = self.axis.x(self.bins.len() - 1);
        let odd = last.im != 0.0 || self.axis.xmax - last_frequency > 0.25 * self.axis.dx;
        let n = match (self.bins.len(), odd) {
            (1, _) => 1,
            (len, true) => 2 * len - 1,
            (len, false) => 2 * len - 2,
        };
        let mut samples = inverse(n);
        for x in &mut samples {
            *x *= self.axis.dx;
        }
        Sound::new(n as f64 * self.axis.dx, vec![samples])
    }

    /// Pa²/Hz², over positive and negative frequencies together.
    fn energy_density(&self, bin: usize) -> f64 {
        2.0 * self.bins[bin].norm_sqr()
    }

    /// dB/Hz re 20 µPa; -300 for an empty bin, as in Praat.
    pub fn db(&self, bin: usize) -> f64 {
        let power = self.energy_density(bin) * self.axis.dx;
        if power == 0.0 {
            -300.0
        } else {
            10.0 * (power / 4.0e-10).log10()
        }
    }

    /// Weighted by amplitude to the given power (Praat's standard is 2). `None` if the spectrum is empty.
    pub fn moments(&self, power: f64) -> Option<SpectralMoments> {
        let weights: Vec<f64> = self
            .bins
            .iter()
            .map(|b| match b.norm_sqr() {
                energy if power == 2.0 => energy,
                energy => energy.powf(0.5 * power),
            })
            .collect();
        let sum = |f: &dyn Fn(f64) -> f64| {
            let terms = weights.iter().enumerate();
            terms
                .map(|(i, w)| f(self.axis.x(i)) * w)
                .collect::<Accumulator>()
                .value()
        };
        let total = sum(&|_| 1.0);
        if total == 0.0 || !total.is_finite() {
            return None;
        }
        let centre = sum(&|f| f) / total;
        let central = |k: i32| sum(&|f| (f - centre).powi(k)) / total;
        let variance = central(2);
        if variance == 0.0 {
            return None;
        }
        Some(SpectralMoments {
            centre_of_gravity: centre,
            standard_deviation: variance.sqrt(),
            skewness: central(3) / (variance * variance.sqrt()),
            kurtosis: central(4) / (variance * variance) - 3.0,
        })
    }

    /// Pa² s. `from >= to` means all frequencies.
    pub fn band_energy(&self, from: f64, to: f64) -> f64 {
        Track {
            axis: &self.axis,
            value: |i| Some(self.energy_density(i)),
        }
        .integral(from, to, false)
    }

    /// Pa²/Hz². `from >= to` means all frequencies. `None` if there are none in the band.
    pub fn band_density(&self, from: f64, to: f64) -> Option<f64> {
        Track {
            axis: &self.axis,
            value: |i| Some(self.energy_density(i)),
        }
        .mean(from, to, false)
    }

    /// dB, `high` minus `low`. `None` if one of them is empty.
    pub fn band_energy_difference(&self, low: Band, high: Band) -> Option<f64> {
        decibels(
            self.band_energy(high.from, high.to),
            self.band_energy(low.from, low.to),
        )
    }

    pub fn band_density_difference(&self, low: Band, high: Band) -> Option<f64> {
        decibels(
            self.band_density(high.from, high.to)?,
            self.band_density(low.from, low.to)?,
        )
    }

    /// The frequency and the level (dB/Hz) of the peak that is nearest to a frequency: "Get frequency of nearest
    /// maximum" and "Get sound pressure level of nearest maximum". Between bins it lies on a parabola.
    pub fn nearest_peak(&self, frequency: f64) -> Option<(f64, f64)> {
        let db: Vec<f64> = (0..self.bins.len()).map(|i| self.db(i)).collect();
        let peak = |i: usize| {
            // The highest of these three and of the parabolas through peaks among them, as `Vector_getMaximumAndX`.
            let mut best = (i as f64 - 1.0, db[i - 1]);
            if db[i + 1] > best.1 {
                best = (i as f64 + 1.0, db[i + 1]);
            }
            for j in (i - 1).max(1)..=(i + 1).min(db.len() - 2) {
                if db[j] > db[j - 1] && db[j] >= db[j + 1] {
                    let top = improve_maximum(&db, j, PeakInterpolation::Parabolic);
                    best = top.filter(|top| top.1 > best.1).unwrap_or(best);
                }
            }
            (self.axis.x1 + best.0 * self.axis.dx, best.1)
        };
        let inner = 1..db.len().saturating_sub(1);
        let peaks = inner.filter(|&i| db[i - 1] <= db[i] && db[i + 1] < db[i]);
        let distance = |peak: &(f64, f64)| (peak.0 - frequency).abs();
        peaks
            .map(peak)
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
    }
}

fn decibels(high: f64, low: f64) -> Option<f64> {
    (high > 0.0 && low > 0.0).then(|| 10.0 * (high / low).log10())
}

/// Long-term average spectrum in dB/Hz.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ltas {
    pub axis: Sampled,
    pub db: Vec<f64>,
}

/// Praat's standard bandwidth for `ltas`, Hz.
pub const LTAS_BANDWIDTH: f64 = 100.0;

/// Mean power density in bands of `bandwidth` Hz: `Sound_to_Ltas`.
pub fn ltas(sound: &Sound, bandwidth: f64) -> Result<Ltas> {
    let spectrum = from_sound(sound)?;
    let axis = spectrum.axis;
    if !(bandwidth > axis.dx && bandwidth.is_finite()) {
        return Err(Error::Setting(format!(
            "The bandwidth should be greater than {:.4} Hz for this recording.",
            axis.dx
        )));
    }
    let density = Track {
        axis: &axis,
        value: |i| Some(spectrum.energy_density(i)),
    };
    // The spectrum's own bin width stood in for the duration; this puts the duration back.
    let correction = -10.0 * (axis.dx * sound.axis.duration()).log10();
    let bands = (axis.xmax / bandwidth).ceil() as usize;
    let level = |i: usize| {
        let from = i as f64 * bandwidth;
        let power = density.mean(from, from + bandwidth, false).unwrap_or(0.0) * axis.dx;
        let db = if power == 0.0 {
            -300.0
        } else {
            10.0 * (power / 4.0e-10).log10()
        };
        db + correction
    };
    Ok(Ltas {
        axis: Sampled {
            nx: bands,
            dx: bandwidth,
            x1: 0.5 * bandwidth,
            ..axis
        },
        db: (0..bands).map(level).collect(),
    })
}

#[cfg(test)]
mod ltas_tests {
    use super::*;

    #[test]
    fn unusual_input_gives_a_result_or_an_error() {
        for n in [0, 1, 2, 3, 1000] {
            let sound = Sound::new(8000.0, vec![vec![0.0; n]; 2]);
            for bandwidth in [f64::NAN, -1.0, 0.0, 1e-300, 100.0, 5000.0, f64::INFINITY] {
                if let Ok(ltas) = ltas(&sound, bandwidth) {
                    assert_eq!(ltas.db.len(), ltas.axis.nx);
                }
            }
        }
    }
}
