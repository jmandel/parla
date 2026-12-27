//! `parla pauses` and `speech`; the measurements of `parla measure` that are made only if asked for; and the
//! spectrograms of hearing.
use crate::{
    frames,
    output::{number, text, Row},
    settings::All,
    Range,
};
use clap::{Arg, ArgMatches};
use parla_core::{
    analyses::{Analyses, MoreMeasurements, MoreQuantity, MoreSettings},
    auditory::AuditorySettings,
    pauses::Pauses,
    textgrid::{self, AnnotationTier, Interval, TextGrid},
    Result,
};
use serde_json::{json, Value};
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

pub fn pauses_arguments() -> [Arg; 1] {
    [Arg::new("output")
        .long("output")
        .short('o')
        .value_name("FOLDER")
        .value_parser(clap::value_parser!(PathBuf))
        .help("Also save the intervals as a TextGrid for each recording in this folder; existing files are not replaced")]
}

/// As Praat names the tiers.
fn tiers(
    analyses: &mut Analyses,
    command: &str,
    settings: &All,
) -> Result<Vec<(&'static str, Pauses)>> {
    if command == "pauses" {
        return Ok(vec![("silences", analyses.silences(&settings.silences)?)]);
    }
    let speech = analyses.speech_activity(&settings.speech_activity)?;
    let tier = |intervals: Vec<Interval>| Pauses {
        intervals,
        loudness_range: None,
    };
    Ok(match speech.silences {
        Some(silences) => vec![
            ("union", speech.both),
            ("silences", tier(silences)),
            ("VAD", tier(speech.activity)),
        ],
        None => vec![("VAD", speech.both)],
    })
}

/// The intervals that lie in the range at least partly.
pub fn pauses(
    analyses: &mut Analyses,
    command: &str,
    settings: &All,
    range: &Range,
) -> Result<(Vec<Row>, Value)> {
    let mut tiers = tiers(analyses, command, settings)?;
    let Pauses {
        mut intervals,
        loudness_range,
    } = tiers.swap_remove(0).1;
    intervals.retain(|i| i.end > range.from && i.start < range.to);
    let row = |i: &Interval| {
        vec![
            number("start", i.start),
            number("end", i.end),
            text("text", &i.text),
        ]
    };
    let rows = intervals.iter().map(row).collect();
    Ok((
        rows,
        json!({ "intervals": intervals, "loudnessRange": loudness_range }),
    ))
}

/// Writes the TextGrid, with the tiers that Praat gives.
pub fn save(
    analyses: &mut Analyses,
    command: &str,
    settings: &All,
    matches: &ArgMatches,
    file: &Path,
) -> std::result::Result<(), String> {
    let folder = match matches.try_get_one::<PathBuf>("output") {
        Ok(Some(folder)) => folder,
        _ => return Ok(()),
    };
    let tiers = tiers(analyses, command, settings).map_err(|e| e.to_string())?;
    let axis = analyses.sound().axis;
    let grid = TextGrid {
        xmin: axis.xmin,
        xmax: axis.xmax,
        tiers: tiers
            .into_iter()
            .map(|(name, pauses)| AnnotationTier::Intervals {
                name: name.into(),
                intervals: pauses.intervals,
            })
            .collect(),
    };
    let path = folder.join(
        file.with_extension("TextGrid")
            .file_name()
            .unwrap_or_default(),
    );
    let mut to = File::create_new(&path).map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => {
            format!("{} exists already; it was not replaced", path.display())
        }
        _ => format!("{}: {e}", path.display()),
    })?;
    let text = textgrid::write(&grid);
    to.write_all(text.as_bytes())
        .map_err(|e| format!("{}: {e}", path.display()))
}

pub fn measure_arguments() -> [Arg; 1] {
    [Arg::new("more")
        .long("more")
        .value_name("LIST")
        .value_delimiter(',')
        .value_parser(["spectrum", "ltas", "gne"])
        .help(
            "More columns: spectrum = energy and density of bands; ltas = slope, peak height and trend of the \
             long-term average spectrum; gne = glottal-to-noise excitation ratio, which takes long. Their settings \
             are --bands-..., --ltas-... (and --voiced-ltas-... with --ltas-voiced true) and --gne-...",
        )]
}

/// The columns for `--more`, if there are any.
pub fn measure(
    analyses: &mut Analyses,
    settings: &All,
    matches: &ArgMatches,
    range: &Range,
    complain: &mut impl FnMut(&str),
) -> Option<(Row, Value)> {
    let names = matches.get_many::<String>("more")?;
    let what: Vec<MoreQuantity> = names
        .map(|name| match name.as_str() {
            "spectrum" => MoreQuantity::Spectrum,
            "ltas" => MoreQuantity::Ltas,
            _ => MoreQuantity::Gne,
        })
        .collect();
    let more = MoreSettings {
        spectrum: settings.bands,
        ltas: settings.ltas,
        voiced_ltas: settings.voiced_ltas,
        gne: settings.gne,
    };
    // At one moment there is nothing to measure, as for the other columns that need a range.
    let m = if range.from == range.to {
        MoreMeasurements::default()
    } else {
        analyses.measure_more(&more, range.from, range.to, &what)
    };
    let p = &m.problems;
    for (name, problem) in [
        ("spectrum", &p.spectrum),
        ("ltas", &p.ltas),
        ("gne", &p.gne),
    ] {
        if let Some(problem) = problem {
            complain(&format!("{name}: {problem}"));
        }
    }
    let mut row = Row::new();
    if what.contains(&MoreQuantity::Spectrum) {
        let s = m.spectrum;
        row.push(number("band_energy", s.map(|s| s.band_energy)));
        row.push(number("band_density", s.and_then(|s| s.band_density)));
        row.push(number(
            "band_energy_difference",
            s.and_then(|s| s.energy_difference),
        ));
        row.push(number(
            "band_density_difference",
            s.and_then(|s| s.density_difference),
        ));
    }
    if what.contains(&MoreQuantity::Ltas) {
        let l = m.ltas;
        row.push(number("ltas_slope", l.and_then(|l| l.slope)));
        row.push(number("ltas_peak_height", l.and_then(|l| l.peak_height)));
        row.push(number(
            "ltas_trend_slope",
            l.and_then(|l| Some(l.trend?.slope)),
        ));
        row.push(number(
            "ltas_trend_offset",
            l.and_then(|l| Some(l.trend?.offset)),
        ));
    }
    if what.contains(&MoreQuantity::Gne) {
        row.push(number("gne", m.gne));
    }
    let value = json!({ "spectrum": m.spectrum, "ltas": m.ltas, "gne": m.gne });
    Some((row, value))
}

/// Bark and mel spectrograms and cochleagrams: a column for each band, named by its centre in Hz.
pub fn auditory(
    analyses: &mut Analyses,
    command: &str,
    settings: &All,
    range: &Range,
) -> Result<(Vec<Row>, Value)> {
    let settings = match command {
        "bark" => AuditorySettings::Bark(settings.bark),
        "mel" => AuditorySettings::Mel(settings.mel),
        _ => AuditorySettings::Cochleagram(settings.cochleagram),
    };
    let spectrogram = analyses.auditory(&settings)?;
    let names: Vec<String> = spectrogram
        .hertz
        .iter()
        .map(|f| format!("hz_{f:.1}"))
        .collect();
    let (rows, mut value) = frames(&spectrogram.time, range, |frame| {
        let named = names.iter().enumerate();
        named
            .map(|(band, name)| number(name, spectrogram.level(frame, band)))
            .collect()
    });
    value["centres"] = json!(spectrogram.hertz);
    Ok((rows, value))
}

pub fn mfcc(analyses: &mut Analyses, settings: &All, range: &Range) -> Result<(Vec<Row>, Value)> {
    let mfcc = analyses.mfcc(&settings.mfcc)?;
    let all: Vec<&[f64]> = mfcc.frames().collect();
    Ok(frames(&mfcc.axis, range, |frame| {
        let named = all[frame].iter().enumerate();
        named
            .map(|(k, value)| number(format!("c{k}"), *value))
            .collect()
    }))
}
