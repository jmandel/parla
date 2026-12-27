//! Formant analysis of whole experiment sessions, as the Speech Motor Neuroscience Group at UW-Madison does it with
//! its MATLAB tools (docs/TRIALS.md).
pub mod contour;
pub mod edges;
pub mod export;
pub mod fixes;
pub mod free_speech;
pub mod mat;
pub mod order;
pub mod quality;
pub mod review;
pub mod session;
pub mod trial;
pub mod wave_viewer;

pub use praatrs_core::{Error, Result};
