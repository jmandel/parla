//! The long-term average spectrum of a voice, and measurements of any: Ltas.cpp, by Paul Boersma, and
//! Ltas_extensions.cpp, by David Weenink.
use serde::{Deserialize, Serialize};

/// Hz.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub from: f64,
    pub to: f64,
}

impl Band {
    pub const fn new(from: f64, to: f64) -> Self {
        Band { from, to }
    }
}

/// "To Ltas (pitch-corrected)": from the spectra of single periods, so that the harmonics do not show.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoicedLtasSettings {
    pub pitch_floor: f64,
    pub pitch_ceiling: f64,
    pub max_frequency: f64,
    pub bandwidth: f64,
    pub shortest_period: f64,
    pub longest_period: f64,
    pub max_period_factor: f64,
    /// For "To Ltas (only harmonics)": how many.
    pub harmonics: usize,
}

impl Default for VoicedLtasSettings {
    fn default() -> Self {
        VoicedLtasSettings {
            pitch_floor: 75.0,
            pitch_ceiling: 600.0,
            max_frequency: 5000.0,
            bandwidth: 100.0,
            shortest_period: 0.0001,
            longest_period: 0.02,
            max_period_factor: 1.3,
            harmonics: 20,
        }
    }
}

/// How the levels of several bands are averaged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LtasAveraging {
    Energy,
    Sones,
    Db,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LineFit {
    LeastSquares,
    /// Theil's: the median of slopes.
    Robust,
}

/// A line through the levels: "Report spectral trend", which once was "Report spectral tilt".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendSettings {
    pub band: Band,
    /// The line is straight over the logarithm of the frequency.
    pub logarithmic: bool,
    pub fit: LineFit,
}

impl Default for TrendSettings {
    fn default() -> Self {
        TrendSettings {
            band: Band::new(100.0, 5000.0),
            logarithmic: false,
            fit: LineFit::Robust,
        }
    }
}

impl TrendSettings {
    /// "Compute trend line".
    pub const LINE: Self = TrendSettings {
        band: Band::new(600.0, 4000.0),
        logarithmic: false,
        fit: LineFit::LeastSquares,
    };
}

/// "Get slope", "Get local peak height" and "Report spectral trend".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LtasMeasureSettings {
    /// Pitch-corrected, as `VoicedLtasSettings` say; otherwise of everything, with `bandwidth`.
    pub voiced: bool,
    pub bandwidth: f64,
    pub averaging: LtasAveraging,
    pub low: Band,
    pub high: Band,
    pub environment: Band,
    pub peak: Band,
    pub trend: TrendSettings,
}

impl Default for LtasMeasureSettings {
    fn default() -> Self {
        LtasMeasureSettings {
            voiced: false,
            bandwidth: crate::spectrum::LTAS_BANDWIDTH,
            averaging: LtasAveraging::Energy,
            low: Band::new(0.0, 1000.0),
            high: Band::new(1000.0, 4000.0),
            environment: Band::new(1700.0, 4200.0),
            peak: Band::new(2400.0, 3200.0),
            trend: TrendSettings::default(),
        }
    }
}
