//! The steps as a document stores them. Times are in the sound as it is before the step.
use crate::{
    formant::FormantSettings,
    pitch::{PitchEdits, PitchSettings},
    tier::TierPoint,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Cut {
        from: f64,
        to: f64,
    },
    /// Cuts everything else.
    Keep {
        from: f64,
        to: f64,
    },
    /// In place of a stretch; with `from == to`, at the cursor.
    Paste {
        from: f64,
        to: f64,
        source: String,
    },
    InsertSilence {
        at: f64,
        duration: f64,
    },
    Silence {
        from: f64,
        to: f64,
    },
    Reverse {
        from: f64,
        to: f64,
    },
    FadeIn {
        from: f64,
        to: f64,
    },
    FadeOut {
        from: f64,
        to: f64,
    },
    Level {
        from: f64,
        to: f64,
        db: f64,
    },
    Multiply {
        from: f64,
        to: f64,
        factor: f64,
    },
    Filter {
        from: f64,
        to: f64,
        filter: Filter,
        scale: FilterScale,
    },
    /// Of the whole recording, of which this stretch is taken.
    ReduceNoise {
        from: f64,
        to: f64,
        settings: NoiseSettings,
    },
    ScalePeak {
        peak: f64,
    },
    ScaleIntensity {
        db: f64,
    },
    SubtractMean,
    Resample {
        sample_rate: f64,
        precision: usize,
    },
    Lengthen {
        factor: f64,
        floor: f64,
        ceiling: f64,
    },
    /// Joins another sound to the start or the end; in `overlap` seconds one fades into the other.
    Append {
        at: End,
        source: String,
        overlap: f64,
    },
    ExtractChannel {
        channel: usize,
    },
    Mono,
    AddChannels {
        source: String,
    },
    /// New pitch and durations, as `Analyses::resynthesise` makes them. No duration points: as it was.
    Manipulation {
        settings: PitchSettings,
        edits: Option<PitchEdits>,
        pitch: Vec<TierPoint>,
        duration: Vec<TierPoint>,
    },
    /// Moves formants from where the analysis with these settings finds them. `None` = as it finds them.
    Formants {
        settings: FormantSettings,
        lines: Vec<Option<Vec<TierPoint>>>,
    },
}

impl Step {
    /// The name of the sound that it inserts.
    pub fn source(&self) -> Option<&str> {
        match self {
            Step::Paste { source, .. }
            | Step::Append { source, .. }
            | Step::AddChannels { source } => Some(source),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Start,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Filter {
    PassBand(Band),
    StopBand(Band),
    OneFormant { frequency: f64, bandwidth: f64 },
    PreEmphasis { from: f64 },
    DeEmphasis { from: f64 },
}

/// Hz. `to == 0` means up to the highest frequency.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Band {
    pub from: f64,
    pub to: f64,
    pub smoothing: f64,
}

/// What happens to the level of what was filtered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterScale {
    None,
    /// The largest value becomes 0.99, as Praat does after its filters in the time domain.
    Peak,
    /// As loud as before.
    Intensity,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Span {
    pub from: f64,
    pub to: f64,
}

/// Praat's "Reduce noise", with its standard values.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoiseSettings {
    /// Where there is only noise. `from >= to`: the softest stretch of twice the window length, in each channel.
    pub noise: Span,
    pub window_length: f64,
    pub band: Band,
    /// Below 0: about how much softer the noise gets. 0 only filters the band, as Praat's "Remove noise" does.
    #[serde(rename = "dB")]
    pub db: f64,
}

impl Default for NoiseSettings {
    fn default() -> Self {
        NoiseSettings {
            noise: Span { from: 0.0, to: 0.0 },
            window_length: 0.025,
            band: Band {
                from: 80.0,
                to: 10_000.0,
                smoothing: 40.0,
            },
            db: -20.0,
        }
    }
}

/// What `paste`, `append` and `addChannels` take, by the names that the steps use.
pub type Sources = BTreeMap<String, Source>;

#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub origin: Origin,
    /// Whether it gets the sampling frequency and the channels of the recording.
    pub convert: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Origin {
    Copy(Copied),
    /// Another file, by the number that the caller knows it by.
    Recording {
        recording: u32,
    },
}

/// A stretch of what the opened recording, or another one, was after some steps.
#[derive(Debug, Clone, PartialEq)]
pub struct Copied {
    pub recording: Option<u32>,
    pub steps: Vec<Step>,
    pub from: f64,
    pub to: f64,
}

/// What a step did to time: `[from, to)` lasts `duration` after it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TimeChange {
    pub from: f64,
    pub to: f64,
    pub duration: f64,
    pub content: Content,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Content {
    /// What was there is gone.
    New,
    /// It is there, longer or shorter.
    Stretched,
}

/// What Praat's forms start with.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Defaults {
    pub pass_band: Band,
    pub one_formant: OneFormant,
    pub emphasis_from: f64,
    pub noise: NoiseSettings,
    pub peak: f64,
    pub intensity: f64,
    pub resample_precision: usize,
    pub lengthen: Lengthen,
    pub overlap: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct OneFormant {
    pub frequency: f64,
    pub bandwidth: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Lengthen {
    pub factor: f64,
    pub floor: f64,
    pub ceiling: f64,
}

impl Default for Defaults {
    fn default() -> Self {
        Defaults {
            pass_band: Band {
                from: 500.0,
                to: 1000.0,
                smoothing: 100.0,
            },
            one_formant: OneFormant {
                frequency: 1000.0,
                bandwidth: 100.0,
            },
            emphasis_from: 50.0,
            noise: NoiseSettings::default(),
            peak: 0.99,
            intensity: 70.0,
            resample_precision: 50,
            lengthen: Lengthen {
                factor: 1.5,
                floor: 75.0,
                ceiling: 600.0,
            },
            overlap: 0.01,
        }
    }
}
