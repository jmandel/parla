//! Measurements that few people need, so they are made only when asked for.
use super::{part, Analyses};
use crate::{
    gne::{self, GneSettings},
    ltas::{self, Band, LtasMeasureSettings, Trend, TrendSettings, VoicedLtasSettings},
    spectrum::{self, Ltas},
    Result,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpectrumBands {
    /// For its energy and density.
    pub band: Band,
    /// For the differences between two bands.
    pub low: Band,
    pub high: Band,
}

impl Default for SpectrumBands {
    /// Of the forms of Praat's commands.
    fn default() -> Self {
        SpectrumBands {
            band: Band::new(200.0, 1000.0),
            low: Band::new(0.0, 500.0),
            high: Band::new(500.0, 4000.0),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoreSettings {
    pub spectrum: SpectrumBands,
    pub ltas: LtasMeasureSettings,
    pub voiced_ltas: VoicedLtasSettings,
    pub gne: GneSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MoreQuantity {
    Spectrum,
    Ltas,
    Gne,
}

/// `None` where it is undefined, and for a quantity that was not asked for or that failed.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MoreMeasurements {
    pub from: f64,
    pub to: f64,
    pub spectrum: Option<SpectrumMeasurement>,
    pub ltas: Option<LtasMeasurement>,
    pub gne: Option<f64>,
    pub problems: MoreProblems,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpectrumMeasurement {
    /// Pa² s
    pub band_energy: f64,
    /// Pa²/Hz²
    pub band_density: Option<f64>,
    /// dB
    pub energy_difference: Option<f64>,
    pub density_difference: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LtasMeasurement {
    /// dB
    pub slope: Option<f64>,
    pub peak_height: Option<f64>,
    pub trend: Option<Trend>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MoreProblems {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spectrum: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ltas: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gne: Option<String>,
}

impl Analyses {
    /// Of part of the recording. The times are clipped to it.
    pub fn measure_more(
        &mut self,
        settings: &MoreSettings,
        from: f64,
        to: f64,
        what: &[MoreQuantity],
    ) -> MoreMeasurements {
        let axis = self.sound.axis;
        let clip = |t: f64| t.max(axis.xmin).min(axis.xmax);
        let (from, to) = (clip(from.min(to)), clip(from.max(to)));
        let mut result = MoreMeasurements {
            from,
            to,
            ..Default::default()
        };
        let note = |e: crate::Error| Some(e.to_string());
        if what.contains(&MoreQuantity::Spectrum) {
            match self.spectrum_bands(&settings.spectrum, from, to) {
                Ok(bands) => result.spectrum = Some(bands),
                Err(e) => result.problems.spectrum = note(e),
            }
        }
        if what.contains(&MoreQuantity::Ltas) {
            let s = &settings.ltas;
            match self.ltas_of(settings, from, to) {
                Ok(ltas) => {
                    result.ltas = Some(LtasMeasurement {
                        slope: ltas.slope(s.low, s.high, s.averaging),
                        peak_height: ltas.local_peak_height(s.environment, s.peak, s.averaging),
                        trend: ltas.trend(&s.trend).ok(),
                    });
                }
                Err(e) => result.problems.ltas = note(e),
            }
        }
        if what.contains(&MoreQuantity::Gne) {
            let gne = self.gne.get(&(settings.gne, from, to), || {
                gne::analyse(&part(&self.sound, from, to)?, &settings.gne)
            });
            match gne {
                Ok(gne) => result.gne = Some(*gne),
                Err(e) => result.problems.gne = note(e),
            }
        }
        result
    }

    fn spectrum_bands(
        &self,
        settings: &SpectrumBands,
        from: f64,
        to: f64,
    ) -> Result<SpectrumMeasurement> {
        let spectrum = spectrum::from_sound(&part(&self.sound, from, to)?)?;
        let SpectrumBands { band, low, high } = *settings;
        Ok(SpectrumMeasurement {
            band_energy: spectrum.band_energy(band.from, band.to),
            band_density: spectrum.band_density(band.from, band.to),
            energy_difference: spectrum.band_energy_difference(low, high),
            density_difference: spectrum.band_density_difference(low, high),
        })
    }

    /// Of everything or of the voice, as the settings say.
    fn ltas_of(&mut self, settings: &MoreSettings, from: f64, to: f64) -> Result<Ltas> {
        if settings.ltas.voiced {
            self.voiced_ltas(&settings.voiced_ltas, from, to)
        } else {
            let part = part(&self.sound, from, to)?;
            spectrum::ltas(&part, settings.ltas.bandwidth)
        }
    }

    /// The pitch-corrected LTAS of part of the recording.
    pub fn voiced_ltas(
        &mut self,
        settings: &VoicedLtasSettings,
        from: f64,
        to: f64,
    ) -> Result<Ltas> {
        let ltas = self.voiced_ltas.get(&(*settings, from, to), || {
            ltas::voiced(&part(&self.sound, from, to)?, settings)
        })?;
        Ok(Ltas::clone(&ltas))
    }

    /// The levels of the harmonics in part of the recording.
    pub fn harmonic_ltas(&self, settings: &VoicedLtasSettings, from: f64, to: f64) -> Result<Ltas> {
        ltas::harmonics(&part(&self.sound, from, to)?, settings)
    }

    /// The trend to draw over the LTAS that `measure_more` measures.
    pub fn trend_line(
        &mut self,
        trend: &TrendSettings,
        settings: &MoreSettings,
        from: f64,
        to: f64,
    ) -> Result<Ltas> {
        self.ltas_of(settings, from, to)?.trend_line(trend)
    }

    /// Frequency and level (dB/Hz) of the peak nearest to a frequency in the spectrum of part of the recording.
    pub fn nearest_peak(&self, from: f64, to: f64, frequency: f64) -> Result<Option<(f64, f64)>> {
        let spectrum = spectrum::from_sound(&part(&self.sound, from, to)?)?;
        Ok(spectrum.nearest_peak(frequency))
    }
}
