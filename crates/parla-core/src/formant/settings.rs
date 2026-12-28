//! Settings for everything about formants; the standard values are those of Praat's forms.
use super::{AudapterSettings, Tracking};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormantSettings {
    /// Seconds; `None` = automatic (a quarter of the window length).
    pub time_step: Option<f64>,
    /// Multiple of 0.5; half formants give an odd number of poles.
    pub max_formants: f64,
    /// Hz; the sound is resampled to twice this. 0 = the recording's own Nyquist frequency.
    pub ceiling: f64,
    /// Effective length; the Gaussian window itself is twice as long.
    pub window_length: f64,
    pub pre_emphasis_from: f64,
    #[serde(default)]
    pub method: FormantMethod,
    /// For the robust method.
    #[serde(default)]
    pub robust: RobustSettings,
    /// `None` = the ceiling is fixed.
    #[serde(default)]
    pub automatic_ceiling: Option<AutomaticCeiling>,
    /// `None` = the formants of each frame are numbered from low to high.
    #[serde(default)]
    pub tracking: Option<Tracking>,
    /// The method of Audapter in place of all this; of the other settings, only the ceiling counts, as the kind of speaker.
    #[serde(default)]
    pub audapter: Option<AudapterSettings>,
}

impl Default for FormantSettings {
    fn default() -> Self {
        FormantSettings {
            time_step: None,
            max_formants: 5.0,
            ceiling: 5500.0,
            window_length: 0.025,
            pre_emphasis_from: 50.0,
            method: FormantMethod::Burg,
            robust: RobustSettings::default(),
            automatic_ceiling: None,
            tracking: None,
            audapter: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FormantMethod {
    /// Without formants within 50 Hz of 0 or of the ceiling.
    #[default]
    Burg,
    /// Burg's method with all formants: Praat's "keep all".
    BurgKeepAll,
    /// Praat's "sl".
    SplitLevinson,
    /// Autocorrelation, then with less weight for samples that it predicts badly.
    Robust,
}

/// Selective weighting of samples (Lee 1988).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RobustSettings {
    /// Errors beyond this many standard deviations get less weight.
    pub deviations: f64,
    pub max_iterations: usize,
    pub tolerance: f64,
}

impl Default for RobustSettings {
    fn default() -> Self {
        RobustSettings {
            deviations: 1.5,
            max_iterations: 5,
            tolerance: 1e-6,
        }
    }
}

/// Praat's FormantPath: the analysis is made with several ceilings, `ceiling * exp(k * step)` for `k` from
/// `-steps` to `steps`, and in each frame one of them is chosen. `FormantSettings::ceiling` is the middle one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomaticCeiling {
    pub step: f64,
    pub steps: usize,
    /// For the stress of a range, and the best ceiling there.
    pub fit: TrackFit,
    /// `None` = the middle ceiling wherever a person did not choose.
    pub finder: Option<PathFinder>,
    /// Made by a person; they overrule the path finder. A later one overrules an earlier one.
    #[serde(default)]
    pub choices: Vec<CeilingChoice>,
}

impl Default for AutomaticCeiling {
    fn default() -> Self {
        AutomaticCeiling {
            step: 0.05,
            steps: 4,
            fit: TrackFit::default(),
            finder: Some(PathFinder::default()),
            choices: Vec::new(),
        }
    }
}

/// How smooth formant tracks are: the misfit ("stress") of polynomials through them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackFit {
    /// Number of coefficients for F1, F2, ...: 1 = constant, 2 = straight line, 3 = parabola. Formants beyond
    /// the end of the list do not count.
    pub coefficients: Vec<usize>,
    /// Exponent of the weight of the variance.
    pub power: f64,
}

impl Default for TrackFit {
    fn default() -> Self {
        TrackFit {
            coefficients: vec![3, 3, 3],
            power: 1.25,
        }
    }
}

/// Weights are from 0 to 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathFinder {
    /// Of narrow formants.
    pub q_weight: f64,
    pub frequency_change_weight: f64,
    pub stress_weight: f64,
    pub ceiling_change_weight: f64,
    /// dB
    pub intensity_modulation_step: f64,
    /// Of the stretches of which the stress is computed, in seconds.
    pub window_length: f64,
    pub fit: TrackFit,
}

impl Default for PathFinder {
    fn default() -> Self {
        PathFinder {
            q_weight: 1.0,
            frequency_change_weight: 1.0,
            stress_weight: 1.0,
            ceiling_change_weight: 1.0,
            intensity_modulation_step: 5.0,
            window_length: 0.035,
            fit: TrackFit {
                coefficients: vec![3, 3, 3, 3],
                ..TrackFit::default()
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CeilingChoice {
    /// Seconds.
    pub from: f64,
    pub to: f64,
    /// Index of the ceiling, from 0 for the lowest.
    pub candidate: usize,
}
