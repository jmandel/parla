//! Speech analysis engine. Algorithms are ported from Praat (GPL-3.0-or-later),
//! copyright Paul Boersma, David Weenink and contributors.
//!
//! Times are in seconds, frequencies in Hz, sound pressure in Pa. Undefined
//! results are `None`, never NaN. Indices are 0-based (Praat's are 1-based).

pub mod analyses;
pub mod audio;
mod candidates;
pub mod cepstrum;
mod correlation;
mod correlators;
pub mod error;
pub mod fft;
mod fftpack;
pub mod formant;
pub mod harmonicity;
pub mod intensity;
pub mod interpolate;
mod long_fft;
mod longdouble;
pub mod manipulation;
mod pair;
pub mod parallel;
pub mod pitch;
pub mod pulses;
pub mod resample;
mod roots;
pub mod sampled;
pub mod sound;
pub mod spectrogram;
pub mod spectrum;
pub mod textgrid;
mod theil;
pub mod tier;
pub mod track;
pub mod voice;

pub use error::{Error, Result};
pub use sampled::Sampled;
pub use sound::Sound;
