//! `parla align`: words and phones of a text, as Praat's "Align interval".
use crate::read;
use clap::{Arg, ArgAction, ArgMatches, Command};
use parla_core::{
    align::{self, Alignment, Recording},
    audio,
    textgrid::{self, AnnotationTier, Interval, TextGrid},
    Sound,
};
use parla_espeak::{languages, Choice, Synthesiser, Voice};
use std::io::Write;
use std::path::PathBuf;

const STANDARD_LANGUAGE: &str = "gmw/en-US";

pub fn command() -> Command {
    let option = |name: &'static str, value: &'static str, help: &'static str| {
        Arg::new(name).long(name).value_name(value).help(help)
    };
    Command::new("align")
        .about("Finds the words and phones of a given text in a recording; writes a TextGrid")
        .after_help(
            "The method of Praat's \"Align interval\": the synthesiser eSpeak NG speaks the text, and its sound is warped onto\n\
             the recording. The results are those that Praat gives if it has just been started; later in a session they\n\
             differ a little there, because eSpeak never speaks a text twice in exactly the same way.\n\
             As in Praat, silence belongs to the words around it; see --separate-silence.\n\
             The words go to a tier \"NAME/word\" and the phones to \"NAME/phon\", where NAME is the tier with the text.\n\n\
             Examples:\n  \
             parla align speech.wav --text \"They were following the shore.\" > speech.TextGrid\n  \
             parla align speech.wav --grid sentences.TextGrid --tier 1 -o words.TextGrid\n  \
             parla align speech.wav --text \"Buenos días\" --language \"Spanish (Spain)\" -o words.TextGrid",
        )
        .arg(
            Arg::new("file")
                .value_name("FILE")
                .required_unless_present("languages")
                .value_parser(clap::value_parser!(PathBuf)),
        )
        .arg(option("text", "TEXT", "The words that are spoken").conflicts_with("grid"))
        .arg(
            option("grid", "TEXTGRID", "Take the texts from the labels of a tier; intervals without a label are left out")
                .value_parser(clap::value_parser!(PathBuf)),
        )
        .arg(
            option("tier", "NUMBER|NAME", "The tier with the texts, counting from 1 [standard: 1]")
                .requires("grid"),
        )
        .arg(
            option("interval", "NUMBER", "Only this interval of the tier, counting from 1")
                .requires("grid")
                .value_parser(clap::value_parser!(usize)),
        )
        .arg(option(
            "language",
            "NAME|CODE",
            "Such as \"English (Great Britain)\", or a code from --languages [standard: gmw/en-US]",
        ))
        .arg(
            Arg::new("separate-silence")
                .long("separate-silence")
                .action(ArgAction::SetTrue)
                .help("Unlike Praat: intervals without a label for the silence before the first and after the last word"),
        )
        .arg(
            Arg::new("languages")
                .long("languages")
                .action(ArgAction::SetTrue)
                .help("List the languages"),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .value_name("TEXTGRID")
                .value_parser(clap::value_parser!(PathBuf))
                .help("File to write [standard: standard output]"),
        )
}

pub fn run(matches: &ArgMatches) -> Result<(), String> {
    if matches.get_flag("languages") {
        let list: String = languages()
            .iter()
            .filter(|l| parla_espeak::can_speak(l))
            .map(|l| format!("{}\t{}\n", l.code, l.name))
            .collect();
        return write(matches, &list);
    }
    let path = matches
        .get_one::<PathBuf>("file")
        .ok_or("no recording was given")?;
    let in_file = |message: String| format!("{}: {message}", path.display());
    let bytes = read(path).map_err(in_file)?;
    let sound = audio::decode(&bytes).map_err(|e| in_file(e.to_string()))?;
    let language = language(matches.get_one::<String>("language"))?;

    let (mut grid, tier) = texts(matches, &sound)?;
    let only = matches.get_one::<usize>("interval");
    let intervals: Vec<(usize, Interval)> = match &grid.tiers[tier] {
        AnnotationTier::Intervals { intervals, .. } => {
            if let Some(n) = only.filter(|&&n| n == 0 || n > intervals.len()) {
                return Err(format!(
                    "the tier has {} intervals, no number {n}",
                    intervals.len()
                ));
            }
            let numbered = intervals.iter().cloned().enumerate();
            numbered
                .filter(|(i, _)| only.is_none_or(|n| n - 1 == *i))
                .filter(|(_, interval)| !interval.text.trim().is_empty())
                .collect()
        }
        AnnotationTier::Points { .. } => {
            return Err("the tier has points; it should have intervals with the texts".into())
        }
    };
    if intervals.is_empty() {
        return Err("there is no text to align".into());
    }
    let mut failed = 0;
    for (i, interval) in intervals {
        let aligned = align_interval(&sound, &interval, &language).and_then(|alignment| {
            let alignment = if matches.get_flag("separate-silence") {
                alignment.without_outer_silence()
            } else {
                alignment
            };
            align::insert(&mut grid, tier, i, Some(&alignment)).map_err(|e| e.to_string())
        });
        if let Err(message) = aligned {
            eprintln!(
                "parla: interval {} at {:.3} s: {message}",
                i + 1,
                interval.start
            );
            failed += 1;
        }
    }
    write(matches, &textgrid::write(&grid))?;
    match failed {
        0 => Ok(()),
        n => Err(format!("{n} of the texts could not be aligned")),
    }
}

/// Each interval as if it were the first in Praat, so that the order does not matter.
fn align_interval(
    sound: &Sound,
    interval: &Interval,
    language: &Choice,
) -> Result<Alignment, String> {
    let voice = Voice::new(&language.code);
    let mut synthesiser = Synthesiser::new();
    let aligned = align::job(sound, interval.start, interval.end)
        .and_then(|job| Recording::from_job(&job))
        .and_then(|recording| {
            align::align(&recording, &interval.text, |text, rate| {
                synthesiser.speak(&voice, text, rate)
            })
        });
    aligned.map_err(|e| e.to_string())
}

/// The TextGrid with the texts, and which tier has them.
fn texts(matches: &ArgMatches, sound: &Sound) -> Result<(TextGrid, usize), String> {
    let Some(path) = matches.get_one::<PathBuf>("grid") else {
        let text = matches
            .get_one::<String>("text")
            .ok_or("give the words with --text, or a TextGrid with --grid")?;
        let (xmin, xmax) = (sound.axis.xmin, sound.axis.xmax);
        let interval = Interval {
            start: xmin,
            end: xmax,
            text: text.clone(),
        };
        let tier = AnnotationTier::Intervals {
            name: "text".into(),
            intervals: vec![interval],
        };
        let tiers = vec![tier];
        return Ok((TextGrid { xmin, xmax, tiers }, 0));
    };
    let in_file = |message: String| format!("{}: {message}", path.display());
    let bytes = read(path).map_err(in_file)?;
    let grid = textgrid::parse(&bytes).map_err(|e| in_file(e.to_string()))?;
    let wanted = matches.get_one::<String>("tier").map_or("1", |t| t);
    let has_name = |t: &AnnotationTier| match t {
        AnnotationTier::Intervals { name, .. } | AnnotationTier::Points { name, .. } => {
            name == wanted
        }
    };
    let number = wanted.parse::<usize>().ok();
    let tier = number
        .and_then(|n| n.checked_sub(1))
        .filter(|&i| i < grid.tiers.len())
        .or_else(|| grid.tiers.iter().position(has_name))
        .ok_or_else(|| in_file(format!("there is no tier {wanted}")))?;
    Ok((grid, tier))
}

fn language(wanted: Option<&String>) -> Result<Choice, String> {
    let wanted = wanted.map_or(STANDARD_LANGUAGE, |w| w);
    let short = |code: &str| code.rsplit('/').next().map(str::to_lowercase);
    languages()
        .into_iter()
        .find(|l| {
            l.name.eq_ignore_ascii_case(wanted)
                || l.code == wanted
                || short(&l.code) == Some(wanted.to_lowercase())
        })
        .ok_or_else(|| format!("unknown language {wanted}; see parla align --languages"))
}

fn write(matches: &ArgMatches, text: &str) -> Result<(), String> {
    match matches.get_one::<PathBuf>("output") {
        Some(path) => std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display())),
        None => std::io::stdout()
            .write_all(text.as_bytes())
            .map_err(|e| e.to_string()),
    }
}
