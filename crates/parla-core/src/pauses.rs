//! Pauses and speech as labelled intervals: "To TextGrid (silences)" and "To TextGrid (speech activity, LTSF)",
//! from Sound_and_TextGrid_extensions.cpp, Intensity_extensions.cpp, Sound_extensions.cpp, Spectrogram_extensions.cpp
//! and TextGrid_extensions.cpp, by David Weenink.
use serde::{Deserialize, Serialize};

/// By loudness.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SilenceSettings {
    /// Lowest pitch in the recording, Hz; determines the window of the intensity.
    pub pitch_floor: f64,
    /// Seconds; `None` = automatic (0.8 periods of the floor).
    pub time_step: Option<f64>,
    /// dB; how far below the loudest moment a silence begins. Negative.
    pub threshold: f64,
    pub shortest_silence: f64,
    pub shortest_sounding: f64,
    pub silent_label: String,
    pub sounding_label: String,
    /// Praat's command for a Sound first keeps only 80 to 8000 Hz; the one for an Intensity cannot.
    pub band_filter: bool,
}

impl Default for SilenceSettings {
    fn default() -> Self {
        SilenceSettings {
            pitch_floor: 100.0,
            time_step: None,
            threshold: -25.0,
            shortest_silence: 0.1,
            shortest_sounding: 0.1,
            silent_label: "silent".into(),
            sounding_label: "sounding".into(),
            band_filter: true,
        }
    }
}

/// By the shape of the spectrum: that of noise is flat over a longer time, that of speech is not.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechActivitySettings {
    /// Seconds; `None` = automatic (0.01).
    pub time_step: Option<f64>,
    /// Seconds over which the flatness is measured.
    pub long_term_window: f64,
    /// Seconds over which the spectrum is averaged first.
    pub short_term_window: f64,
    pub min_frequency: f64,
    pub max_frequency: f64,
    /// Speech is where the flatness is lower than this.
    pub flatness_threshold: f64,
    /// dB below the loudest moment; what is softer is no speech either. At -50 or lower it does not count.
    pub silence_threshold: f64,
    pub shortest_non_speech: f64,
    pub shortest_speech: f64,
    pub non_speech_label: String,
    pub speech_label: String,
}

impl Default for SpeechActivitySettings {
    fn default() -> Self {
        SpeechActivitySettings {
            time_step: None,
            long_term_window: 0.3,
            short_term_window: 0.1,
            min_frequency: 70.0,
            max_frequency: 6000.0,
            flatness_threshold: -10.0,
            silence_threshold: -35.0,
            shortest_non_speech: 0.1,
            shortest_speech: 0.1,
            non_speech_label: "non-speech".into(),
            speech_label: "speech".into(),
        }
    }
}
