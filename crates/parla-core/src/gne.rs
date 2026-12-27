//! Glottal-to-noise excitation ratio: Sound_to_Harmonicity_GNE.cpp, by Paul Boersma.
use serde::{Deserialize, Serialize};

/// "To Harmonicity (gne)", in Hz.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GneSettings {
    /// Centre of the lowest band.
    pub min_frequency: f64,
    /// Centre of the highest band.
    pub max_frequency: f64,
    pub bandwidth: f64,
    /// Between the centres.
    pub step: f64,
}

impl Default for GneSettings {
    fn default() -> Self {
        GneSettings {
            min_frequency: 500.0,
            max_frequency: 4500.0,
            bandwidth: 1000.0,
            step: 80.0,
        }
    }
}
