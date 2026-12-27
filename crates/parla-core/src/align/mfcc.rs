//! Mel-frequency cepstral coefficients as alignment uses them: `Sound_to_MFCC` with 12 coefficients and filters that
//! are 100 mel apart. See `auditory`.
//!
//! The results have Praat's bits, because the best path through the distances between two sounds may depend on them:
//! in digital silence many paths are equally long, except for rounding errors.
use crate::{
    auditory::{self, FilterBankSettings, MfccSettings},
    Result, Sampled, Sound,
};

/// Coefficients per frame; the energy is not among them. At a very low sampling frequency there are fewer, and the rest
/// is 0.
pub const COEFFICIENTS: usize = 12;

/// The frames one after the other.
#[derive(Debug, Clone, PartialEq)]
pub struct Mfcc {
    pub axis: Sampled,
    pub frames: Vec<[f64; COEFFICIENTS]>,
}

/// Of the first channel. `width` is the effective length of the Gaussian window; the window itself is twice as long.
pub fn analyse(sound: &Sound, width: f64, step: f64) -> Result<Mfcc> {
    let mfcc = auditory::mfcc(
        sound,
        &MfccSettings {
            coefficients: COEFFICIENTS,
            filters: FilterBankSettings {
                window_length: width,
                time_step: step,
                ..FilterBankSettings::MEL
            },
        },
    )?;
    let frame = |values: &[f64]| {
        let mut frame = [0.0; COEFFICIENTS];
        frame
            .iter_mut()
            .zip(&values[1..])
            .for_each(|(to, from)| *to = *from);
        frame
    };
    Ok(Mfcc {
        axis: mfcc.axis,
        frames: mfcc.frames().map(frame).collect(),
    })
}
