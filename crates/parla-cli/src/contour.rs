//! What `parla pitch` and `parla measure` do with a contour after the analysis, and Pitch files.
use clap::{Arg, ArgAction, ArgMatches};
use parla_core::{
    analyses::{Analyses, Edits},
    audio,
    pitch::{Pitch, PitchEdits, PitchSettings, Step, SMOOTHING_BANDWIDTH},
};
use std::path::PathBuf;

const HEADING: &str = "Contour, in this order";

pub fn arguments() -> Vec<Arg> {
    let switch = |name: &'static str, help: &'static str| {
        Arg::new(name)
            .long(name)
            .action(ArgAction::SetTrue)
            .help(help)
            .help_heading(HEADING)
    };
    vec![
        switch(
            "kill-octave-jumps",
            "Moves frames by octaves until none is more than half an octave from the one before it",
        ),
        switch(
            "interpolate",
            "Gives voiceless stretches between voiced ones a pitch on a straight line",
        ),
        Arg::new("smooth")
            .long("smooth")
            .value_name("HZ")
            .value_parser(clap::value_parser!(f64))
            .allow_negative_numbers(true)
            .help(format!(
                "Smooths the contour with this bandwidth; less is smoother; Praat's standard is {SMOOTHING_BANDWIDTH}"
            ))
            .help_heading(HEADING),
    ]
}

fn edits(matches: &ArgMatches) -> PitchEdits {
    let step = |name: &str, step| matches.get_flag(name).then_some(step);
    let smooth = matches.get_one::<f64>("smooth");
    let steps = [
        step("kill-octave-jumps", Step::KillOctaveJumps),
        step("interpolate", Step::Interpolate),
        smooth.map(|&bandwidth| Step::Smooth { bandwidth }),
    ];
    PitchEdits {
        steps: steps.into_iter().flatten().collect(),
        ..PitchEdits::default()
    }
}

/// For `Analyses::measure_with`.
pub fn all_edits(matches: &ArgMatches) -> Edits {
    Edits {
        pitch_edits: Some(edits(matches)),
        pulse_edits: None,
    }
}

/// The contour of a sound file, or of a Pitch file from Praat or `--format praat`.
pub enum Source {
    Sound(Box<Analyses>),
    Pitch(Pitch),
}

pub fn open(bytes: &[u8]) -> Result<Source, String> {
    // The first word of Praat's text files is "File"; old ones have the quoted type only.
    let start = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).replace('\0', "");
    if start.contains("ooTextFile") || start.contains("ooBinaryFile") {
        let pitch = Pitch::from_praat(bytes).map_err(|e| e.to_string())?;
        return Ok(Source::Pitch(pitch));
    }
    let sound = audio::decode(bytes).map_err(|e| e.to_string())?;
    Ok(Source::Sound(Box::new(Analyses::new(sound))))
}

impl Source {
    /// With what the options say.
    pub fn pitch(
        &mut self,
        settings: &PitchSettings,
        matches: &ArgMatches,
    ) -> parla_core::Result<Pitch> {
        let edits = edits(matches);
        Ok(match self {
            Source::Sound(analyses) => {
                Pitch::clone(&analyses.edited_pitch(settings, &edits)?.pitch)
            }
            Source::Pitch(pitch) => pitch.edited(&edits)?.0,
        })
    }
}

/// `--format praat`: the whole Pitch, with all candidates, for Praat's "Read from file".
pub fn as_praat(settings: &PitchSettings, matches: &ArgMatches) -> Result<String, String> {
    let files: Vec<&PathBuf> = matches.get_many("files").into_iter().flatten().collect();
    let [file] = files[..] else {
        return Err("--format praat takes one file at a time".into());
    };
    if ["from", "to", "tier"]
        .iter()
        .any(|name| matches.contains_id(name))
    {
        return Err("--format praat gives the whole contour, without a range".into());
    }
    let named = |e: String| format!("{}: {e}", file.display());
    let mut source = open(&crate::read(file).map_err(named)?).map_err(named)?;
    let pitch = source.pitch(settings, matches);
    Ok(pitch.map_err(|e| named(e.to_string()))?.to_praat(false))
}
