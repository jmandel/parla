//! What one frame of a linear prediction says about the vocal tract: LPC/LPC_to_Spectrum.cpp, LPC/LPC_and_Tube.cpp
//! and `VECrc_from_lpc`, `VECarea_from_rc` (dwsys/NUM2.cpp), by David Weenink; fon/VocalTract_to_Spectrum.cpp,
//! by Paul Boersma.
use super::{Lpc, LpcFrame};
use crate::{fft::C64, spectrum::Spectrum, Error, Result, Sampled};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Praat's "LPC: To Spectrum (slice)".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SliceSettings {
    /// The bins are at most so far apart, in Hz; 0 = 512 points for the whole transform.
    pub resolution: f64,
    /// Hz; makes the peaks narrower.
    pub bandwidth_reduction: f64,
    /// Undoes pre-emphasis; not below the highest frequency = no.
    pub de_emphasis_from: f64,
}

impl Default for SliceSettings {
    fn default() -> Self {
        SliceSettings {
            resolution: 20.0,
            bandwidth_reduction: 0.0,
            de_emphasis_from: 50.0,
        }
    }
}

/// Praat's length, in m.
pub const TRACT_LENGTH: f64 = 0.17;

/// Tubes of equal length that would have the resonances of a linear prediction, from the glottis to the lips.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VocalTract {
    /// m
    pub axis: Sampled,
    /// m²; the tube before the first one, the glottis, is taken as 1 cm².
    pub areas: Vec<f64>,
}

/// How the energy of a vocal tract gets lost, for [`Lpc::vocal_tract_with_length`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Damping {
    pub glottal: f64,
    pub radiation: bool,
    pub internal: bool,
}

impl Default for Damping {
    fn default() -> Self {
        Damping {
            glottal: 0.1,
            radiation: true,
            internal: true,
        }
    }
}

/// Longer transforms have no use.
const MAX_POINTS: usize = 1 << 24;

impl Lpc {
    fn slice(&self, time: f64) -> Result<&LpcFrame> {
        let frame = self.frame_at(time).filter(|_| !time.is_nan());
        frame.ok_or_else(|| Error::Analysis("There is no frame at that time.".into()))
    }

    /// The spectrum of the filter in the nearest frame. About 20 dB above that of the sound, as Praat's.
    pub fn spectrum_at(&self, time: f64, settings: &SliceSettings) -> Result<Spectrum> {
        let frame = self.slice(time)?;
        let rate = 1.0 / self.sampling_period;
        let mut points = 2;
        let mut resolution = settings.resolution;
        if resolution <= 0.0 {
            points = 512;
            resolution = rate / 512.0;
        }
        while rate / points as f64 > resolution || points <= frame.coefficients.len() {
            points *= 2;
            if points > MAX_POINTS {
                return Err(Error::Setting(
                    "The frequency resolution is too fine.".into(),
                ));
            }
        }
        if !resolution.is_finite() {
            return Err(Error::Setting(
                "The frequency resolution should be a number.".into(),
            ));
        }
        frame.spectrum(rate / 2.0, points / 2 + 1, settings)
    }

    /// Resonances with their bandwidths in the nearest frame, as [`Lpc::formants`] gives them.
    pub fn formants_at(&self, time: f64, margin: f64) -> Result<crate::formant::FormantFrame> {
        let mut roots = Default::default();
        let nyquist = 0.5 / self.sampling_period;
        Ok(self.slice(time)?.formants(nyquist, margin, &mut roots))
    }

    /// The vocal tract in the nearest frame, if it has this length (m).
    pub fn vocal_tract(&self, time: f64, length: f64) -> Result<VocalTract> {
        if !(length > 0.0 && length.is_finite()) {
            return Err(Error::Setting(
                "The length of the vocal tract should be greater than 0.".into(),
            ));
        }
        self.slice(time)?.vocal_tract(length)
    }

    /// Praat's "special" vocal tract: with the length at which its first two resonances lie, on average, where the
    /// spectrum of the linear prediction has its first two peaks.
    pub fn vocal_tract_with_length(&self, time: f64, damping: &Damping) -> Result<VocalTract> {
        if !damping.glottal.is_finite() {
            return Err(Error::Setting(
                "The glottal damping should be a number.".into(),
            ));
        }
        let frame = self.slice(time)?;
        let mut tract = frame.vocal_tract(TRACT_LENGTH)?;
        let length = frame.matching_length(&tract, damping)?;
        let n = tract.areas.len();
        let dx = length / n as f64;
        tract.axis = Sampled {
            xmin: 0.0,
            xmax: length,
            nx: n,
            dx,
            x1: 0.5 * dx,
        };
        Ok(tract)
    }
}

fn empty_spectrum(highest: f64, bins: usize) -> Spectrum {
    Spectrum {
        axis: Sampled {
            xmin: 0.0,
            xmax: highest,
            nx: bins,
            dx: highest / (bins - 1) as f64,
            x1: 0.0,
        },
        bins: vec![C64::default(); bins],
    }
}

impl LpcFrame {
    /// `LPC_Frame_into_Spectrum`; `bins` is at least 2.
    fn spectrum(&self, highest: f64, bins: usize, settings: &SliceSettings) -> Result<Spectrum> {
        let mut spectrum = empty_spectrum(highest, bins);
        if self.coefficients.is_empty() {
            return Ok(spectrum);
        }
        let points = 2 * (bins - 1);
        let de_emphasis = settings.de_emphasis_from < highest;
        let terms = self.coefficients.len() + 1;
        if terms >= points - 1 && (de_emphasis || terms > points) {
            return Err(Error::Setting(
                "The frequency resolution is too coarse for so many coefficients.".into(),
            ));
        }
        let mut filter = vec![1.0];
        filter.extend(&self.coefficients);
        if de_emphasis {
            let b = (-2.0 * PI * settings.de_emphasis_from / highest).exp();
            filter.push(0.0);
            for i in (1..filter.len()).rev() {
                filter[i] -= b * filter[i - 1];
            }
        }
        // The spectrum on a circle that lies nearer to the poles.
        let dx = spectrum.axis.dx;
        let g = (PI * settings.bandwidth_reduction / (dx * points as f64)).exp();
        for (i, x) in filter.iter_mut().enumerate().skip(1) {
            *x *= g.powi(i as i32);
        }
        let mut scale = 1.0 / (2.0 * highest * dx).sqrt();
        if self.gain > 0.0 {
            scale *= self.gain.sqrt();
        }
        // Summed as a polynomial: it has few terms, and the number of points need not be a power of two.
        for (k, bin) in spectrum.bins.iter_mut().enumerate() {
            let z = C64::cis(-2.0 * PI * k as f64 / points as f64);
            let sum = filter
                .iter()
                .rev()
                .fold(C64::default(), |sum, &x| sum * z + x);
            *bin = sum.conj() * (scale / sum.norm_sqr());
        }
        if let Some(last) = spectrum.bins.last_mut() {
            // At half the sampling rate, the transform of a real signal is real.
            last.im = 0.0;
        }
        Ok(spectrum)
    }

    fn vocal_tract(&self, length: f64) -> Result<VocalTract> {
        let n = self.coefficients.len();
        if n == 0 {
            return Err(Error::Analysis(
                "There is only silence here, which has no vocal tract.".into(),
            ));
        }
        // From the lips to the glottis, and then the other way around.
        let mut areas = vec![0.0; n];
        let mut area = 0.0001;
        for (place, r) in areas.iter_mut().zip(self.reflections()?).rev() {
            area *= (1.0 + r) / (1.0 - r);
            *place = area;
        }
        areas.reverse();
        let dx = length / n as f64;
        Ok(VocalTract {
            axis: Sampled {
                xmin: 0.0,
                xmax: n as f64 * dx,
                nx: n,
                dx,
                x1: 0.5 * dx,
            },
            areas,
        })
    }

    /// The reflection coefficients between the tubes, that nearest to the glottis last.
    pub fn reflections(&self) -> Result<Vec<f64>> {
        let mut a = self.coefficients.clone();
        let mut reflections = vec![0.0; a.len()];
        for m in (0..a.len()).rev() {
            let r = a[m];
            if r.is_nan() || r.abs() > 1.0 {
                return Err(Error::Analysis(
                    "This filter is not stable, so that no vocal tract can have it. Another method or time may help."
                        .into(),
                ));
            }
            reflections[m] = r;
            let b = a[..m].to_vec();
            for i in 0..m {
                a[i] = (b[i] - r * b[m - 1 - i]) / (1.0 - r * r);
            }
        }
        Ok(reflections)
    }

    /// `VocalTract_LPC_Frame_getMatchingLength`.
    fn matching_length(&self, tract: &VocalTract, damping: &Damping) -> Result<f64> {
        const BINS: usize = 1000;
        const HIGHEST: f64 = 5000.0;
        let n = tract.areas.len() as f64;
        let own = self.spectrum(
            500.0 * n,
            BINS,
            &SliceSettings {
                bandwidth_reduction: 0.0,
                de_emphasis_from: 50.0,
                resolution: 0.0,
            },
        )?;
        let wanted = first_two_peaks(&own);
        let found = first_two_peaks(&tract.spectrum(BINS, HIGHEST, damping));
        let (Some(wanted), Some(found)) = (wanted, found) else {
            return Err(Error::Analysis(
                "The length of the vocal tract cannot be determined here: there are no two peaks."
                    .into(),
            ));
        };
        let difference = 0.5 * ((wanted[0] - found[0]) + (wanted[1] - found[1]));
        let length = tract.axis.dx * n * (1.0 - difference / wanted[1]);
        if length > 0.0 && length.is_finite() {
            Ok(length)
        } else {
            Err(Error::Analysis(
                "The length of the vocal tract cannot be determined here.".into(),
            ))
        }
    }
}

/// Frequencies, from the parabola through three values in dB.
fn first_two_peaks(spectrum: &Spectrum) -> Option<[f64; 2]> {
    let db: Vec<f64> = (0..spectrum.bins.len()).map(|i| spectrum.db(i)).collect();
    let peaks = db
        .array_windows()
        .enumerate()
        .filter(|(_, [left, mid, right])| left <= mid && right < mid);
    let mut peaks = peaks.map(|(i, &[left, mid, right])| {
        let phase = 0.5 * (right - left) / (2.0 * mid - left - right);
        spectrum.axis.x1 + ((i + 1) as f64 + phase) * spectrum.axis.dx
    });
    Some([peaks.next()?, peaks.next()?])
}

impl VocalTract {
    /// Of the air stream at the lips, for the same stream at the glottis at all frequencies.
    pub fn spectrum(&self, bins: usize, highest: f64, damping: &Damping) -> Spectrum {
        let bins = bins.clamp(2, MAX_POINTS);
        let mut spectrum = empty_spectrum(highest, bins);
        for (i, bin) in spectrum.bins.iter_mut().enumerate() {
            let frequency = (i as f64 + 0.0001) * highest / (bins - 1) as f64;
            *bin = self.transfer(frequency, damping) * 0.02;
        }
        spectrum
    }

    /// `TUBE_transfer`.
    fn transfer(&self, frequency: f64, damping: &Damping) -> C64 {
        /// Speed of sound, density of air, its viscosity, heat conduction, specific heat, and ratio of specific heats.
        const C: f64 = 353.0;
        const RHO: f64 = 1.14;
        const MU: f64 = 1.86e-5;
        const LAMBDA: f64 = 0.0055;
        const CP: f64 = 240.0;
        const ETA: f64 = 1.4;
        const SHAPE_FACTOR: f64 = 2.0;
        let (Some(&first), Some(&last)) = (self.areas.first(), self.areas.last()) else {
            return C64::default();
        };
        let omega = 2.0 * PI * frequency;
        let ka = omega * (last / PI).sqrt() / C;
        // At the lips energy leaves the tract.
        let radiation = match damping.radiation {
            true => C64::new(ka * ka / 2.0, 8.0 * ka / 3.0 / PI),
            false => C64::default(),
        };
        let result = if damping.internal {
            let resistance = (MU * RHO / 2.0).sqrt() * omega.sqrt();
            let conductance =
                (ETA - 1.0) / (RHO * C * C) * (LAMBDA / (2.0 * CP * RHO)).sqrt() * omega.sqrt();
            let mut c = C64::new(damping.glottal * first / (RHO * C), 0.0);
            let mut d = C64::new(1.0, 0.0);
            for &area in &self.areas {
                let perimeter = SHAPE_FACTOR * 2.0 * (PI * area).sqrt();
                let loss = perimeter / (area * area) * resistance;
                let cascade = C64::new(loss, omega * (RHO / area) + loss);
                let parallel = C64::new(perimeter * conductance, omega * (area / (RHO * C * C)));
                let gamma = (cascade * parallel).sqrt();
                let impedance = gamma / parallel;
                let gamma = gamma * self.axis.dx;
                let (sinh, cosh) = (gamma.sinh(), gamma.cosh());
                (c, d) = (
                    c * cosh + d * sinh / impedance,
                    d * cosh + impedance * c * sinh,
                );
            }
            d + c * radiation * (RHO * C / last)
        } else {
            let (sin, cos) = (omega * self.axis.dx / C).sin_cos();
            let mut c = C64::new(damping.glottal * cos, sin);
            let mut d = C64::new(cos, damping.glottal * sin);
            for pair in self.areas.array_windows::<2>() {
                let k = pair[0] / pair[1];
                let i = C64::i();
                (c, d) = (c * k * cos + i * d * sin, d * cos + i * c * k * sin);
            }
            d + c * radiation
        };
        let power = result.norm_sqr();
        if power == 0.0 {
            result
        } else {
            result / power
        }
    }
}
