//! Measurements that few people need, so they are made only when asked for.
use crate::{
    gne::GneSettings,
    ltas::{Band, LtasMeasureSettings, VoicedLtasSettings},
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
