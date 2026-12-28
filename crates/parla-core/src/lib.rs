//! Speech analysis engine. Algorithms are ported from Praat (GPL-3.0-or-later),
//! copyright Paul Boersma, David Weenink and contributors.
//!
//! Times are in seconds, frequencies in Hz, sound pressure in Pa. Undefined
//! results are `None`, never NaN. Indices are 0-based (Praat's are 1-based).

pub mod align;
pub mod analyses;
pub mod audio;
pub mod auditory;
mod candidates;
pub mod cepstrum;
mod correlation;
mod correlators;
mod dft;
pub mod edit;
pub mod elementary;
pub mod error;
pub mod fft;
mod fftpack;
pub mod formant;
pub mod formant_filter;
pub mod formant_grid;
pub mod formant_interval;
pub mod formant_modeler;
pub mod formant_path;
pub mod gne;
pub mod harmonicity;
pub mod intensity;
pub mod interpolate;
pub mod klatt;
mod long_fft;
mod longdouble;
pub mod lpc;
pub mod ltas;
pub mod manipulation;
mod pair;
mod pairwise;
pub mod parallel;
pub mod pauses;
pub mod pitch;
pub mod pulses;
pub mod resample;
mod roots;
pub mod sampled;
pub mod sound;
pub mod source;
pub mod spectrogram;
pub mod spectrum;
mod svd;
pub mod textgrid;
mod theil;
pub mod tier;
pub mod track;
pub mod voice;
pub mod vowel_sound;
pub mod vowels;

pub use error::{Error, Result};
pub use sampled::Sampled;
pub use sound::Sound;
