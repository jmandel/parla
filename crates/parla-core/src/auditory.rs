//! Spectrograms as the ear divides them: Sound_and_Spectrogram_extensions.cpp and Spectrogram_extensions.cpp, by
//! David Weenink; Sound_to_Cochleagram.cpp and Spectrum_to_Excitation.cpp, by Paul Boersma.
use serde::{Deserialize, Serialize};

/// Filters for "To BarkSpectrogram" (in bark) and "To MelSpectrogram" (in mel).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterBankSettings {
    /// The effective length: the Gaussian window itself is twice as long.
    pub window_length: f64,
    pub time_step: f64,
    /// Centre of the first filter.
    pub first: f64,
    /// Between the centres.
    pub spacing: f64,
    /// `None` = half the sampling frequency.
    pub highest: Option<f64>,
}

impl FilterBankSettings {
    pub const BARK: Self = FilterBankSettings {
        window_length: 0.015,
        time_step: 0.005,
        first: 1.0,
        spacing: 1.0,
        highest: None,
    };
    pub const MEL: Self = FilterBankSettings {
        first: 100.0,
        spacing: 100.0,
        ..Self::BARK
    };
}

/// "To Cochleagram".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CochleagramSettings {
    pub time_step: f64,
    /// Width of a band in bark.
    pub resolution: f64,
    /// Of the Hann window.
    pub window_length: f64,
    /// Seconds in which the ear recovers from a sound; 0 = at once.
    pub forward_masking: f64,
}

impl Default for CochleagramSettings {
    fn default() -> Self {
        CochleagramSettings {
            time_step: 0.01,
            resolution: 0.1,
            window_length: 0.03,
            forward_masking: 0.03,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AuditorySettings {
    Bark(FilterBankSettings),
    Mel(FilterBankSettings),
    Cochleagram(CochleagramSettings),
}

/// The standard settings of each kind.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct AuditoryDefaults {
    pub bark: AuditorySettings,
    pub mel: AuditorySettings,
    pub cochleagram: AuditorySettings,
}

impl Default for AuditoryDefaults {
    fn default() -> Self {
        AuditoryDefaults {
            bark: AuditorySettings::Bark(FilterBankSettings::BARK),
            mel: AuditorySettings::Mel(FilterBankSettings::MEL),
            cochleagram: AuditorySettings::Cochleagram(Default::default()),
        }
    }
}
