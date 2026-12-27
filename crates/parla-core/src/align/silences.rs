//! Cutting the silences at the start and the end of a sound: dwtools/Sound_extensions.cpp, by David Weenink.
use crate::{pauses, textgrid::Interval, Result, Sampled, Sound};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SilenceSettings {
    /// Below the maximum intensity, dB; negative.
    pub threshold: f64,
    pub min_silence: f64,
    pub min_sounding: f64,
}

const SILENT: &str = "silent";

/// `Sound_to_TextGrid_detectSilences` with the settings that alignment has.
fn detect(sound: &Sound, settings: &SilenceSettings) -> Result<Vec<Interval>> {
    let settings = pauses::SilenceSettings {
        pitch_floor: 200.0,
        time_step: Some(0.005),
        threshold: settings.threshold,
        shortest_silence: settings.min_silence,
        shortest_sounding: settings.min_sounding,
        silent_label: SILENT.into(),
        ..Default::default()
    };
    Ok(pauses::silences(sound, &settings)?.intervals)
}

/// A sound without the silences at its start and end.
#[derive(Debug, Clone, PartialEq)]
pub struct Trimmed {
    pub sound: Sound,
    /// Where the first silence ended and the last one began, or the start and the end of the original.
    pub from: f64,
    pub to: f64,
}

impl Trimmed {
    /// By more than one sample.
    pub(super) fn is_shorter_than(&self, sound: &Sound) -> bool {
        let axis = &sound.axis;
        (self.from - axis.xmin).abs() > axis.dx || (self.to - axis.xmax).abs() > axis.dx
    }

    /// The trimmed sound, or if it is not shorter, the original, whose times may differ by a rounding error.
    pub(super) fn or<'a>(&'a self, sound: &'a Sound) -> &'a Sound {
        if self.is_shorter_than(sound) {
            &self.sound
        } else {
            sound
        }
    }
}

/// `Sound_trimSilencesAtStartAndEnd`; the times stay. If all is silent, nothing is cut.
pub fn trim(sound: &Sound, settings: &SilenceSettings) -> Result<Trimmed> {
    let intervals = detect(sound, settings)?;
    let axis = &sound.axis;
    let (mut from, mut to) = (axis.xmin, axis.xmax);
    if let [first, .., last] = &intervals[..] {
        if first.text == SILENT {
            from = first.end;
        }
        if last.text == SILENT {
            to = last.start;
        }
    }
    let samples = axis.window(from, to);
    let nx = samples.len();
    Ok(Trimmed {
        sound: Sound {
            axis: Sampled {
                xmin: from,
                xmax: from + nx as f64 * axis.dx,
                nx,
                dx: axis.dx,
                x1: from + 0.5 * axis.dx,
            },
            channels: sound
                .channels
                .iter()
                .map(|c| c[samples.clone()].to_vec())
                .collect(),
        },
        from,
        to,
    })
}
