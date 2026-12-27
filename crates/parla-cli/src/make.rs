//! The commands that make a sound: `parla vowel` and `parla filter`.
use crate::{
    read,
    settings::{self, FORMANT},
};
use clap::{Arg, ArgAction, ArgMatches, Command};
use parla_core::{
    audio, formant,
    formant_grid::{self, FormantGrid, OneFormantSettings, Shift},
    klatt,
    lpc::{self, LpcSettings},
    vowel_sound::{self, HigherFormant, VowelPlace, VowelSoundSettings},
    Sound,
};
use std::io::Write;
use std::path::{Path, PathBuf};

const MOVES: [&str; 5] = ["move-f1", "move-f2", "move-f3", "move-f4", "move-f5"];

fn value(name: &'static str, value_name: &'static str, help: String) -> Arg {
    Arg::new(name)
        .long(name)
        .value_name(value_name)
        .allow_negative_numbers(true)
        .help(help)
}

fn hertz(name: &'static str, help: &str) -> Arg {
    number(name, "HZ", help.to_owned())
}

fn number(name: &'static str, value_name: &'static str, help: String) -> Arg {
    value(name, value_name, help).value_parser(clap::value_parser!(f64))
}

pub fn output() -> Arg {
    Arg::new("output")
        .long("output")
        .short('o')
        .value_name("WAV")
        .required(true)
        .value_parser(clap::value_parser!(PathBuf))
        .help("File to write, 16-bit WAV; - = standard output")
}

pub fn commands() -> [Command; 2] {
    let s = VowelSoundSettings::default();
    let higher: Vec<String> = s
        .higher
        .iter()
        .map(|h| format!("{}/{}", h.frequency, h.bandwidth))
        .collect();
    let standard = |x: f64, text: &str| format!("{text} [standard: {x}]");
    let vowel = Command::new("vowel")
        .about("Makes a vowel, or a glide between two, from F1 and F2")
        .after_help(
            "The sound of Praat's VowelEditor: pulses at the pitch, filtered with the formants.\n\n\
             Examples:\n  \
             parla vowel --f1 730 --f2 1100 -o a.wav\n  \
             parla vowel --f1 750 --f2 1300 --to-f1 350 --to-f2 2200 --duration 0.4 -o ai.wav",
        )
        .arg(hertz("f1", "F1, at the start").required(true))
        .arg(hertz("f2", "F2, at the start").required(true))
        .arg(hertz("to-f1", "F1 at the end [standard: as at the start]"))
        .arg(hertz("to-f2", "F2 at the end [standard: as at the start]"))
        .arg(number("duration", "SECONDS", standard(0.3, "At least 0.05 for a steady vowel")))
        .arg(hertz("pitch", &standard(s.pitch, "At the start")))
        .arg(number("pitch-slope", "OCTAVES", standard(s.pitch_slope, "Change per second")))
        .arg(value(
            "higher",
            "HZ/HZ,...",
            format!("Frequency and bandwidth of F3, F4 and so on [standard: {}]", higher.join(",")),
        ))
        .arg(number("q1", "NUMBER", standard(s.q1, "F1 divided by its bandwidth")))
        .arg(number("q2", "NUMBER", standard(s.q2, "F2 divided by its bandwidth")))
        .arg(hertz("sample-rate", &standard(s.sample_rate, "Samples per second")))
        .arg(
            Arg::new("klatt")
                .long("klatt")
                .action(ArgAction::SetTrue)
                .help("Klatt's synthesis instead, as Praat's \"Extract KlattGrid\" and then \"To Sound\""),
        )
        .arg(output());

    let one = OneFormantSettings::default();
    let mut filter = Command::new("filter")
        .about("Moves the formants of a recording and keeps the rest of the voice")
        .after_help(
            "The formants are measured (see the settings), their filter is undone, and the filter with the moved\n\
             formants is applied; Praat has no such command. Outside the range nothing changes, once the sound has died\n\
             out. At its edges the change grows and fades over 25 ms.\n\
             With --voice-source its formants are taken away: Praat's \"Filter (inverse)\" after linear prediction, which\n\
             leaves about the sound of the vocal folds, up to --ceiling.\n\
             With --formant the whole recording passes through one resonance instead: Praat's \"Filter (one formant)\".\n\n\
             Examples:\n  \
             parla filter --move-f1 100 --from 0.5 --to 0.7 speech.wav -o raised.wav\n  \
             parla filter --move-f2 -10% speech.wav -o back.wav\n  \
             parla filter --voice-source speech.wav -o source.wav\n  \
             parla filter --formant 1000/100 speech.wav -o ringing.wav",
        )
        .arg(
            Arg::new("file")
                .value_name("FILE")
                .required(true)
                .value_parser(clap::value_parser!(PathBuf)),
        )
        .arg(output());
    for name in MOVES {
        let formant = name.trim_start_matches("move-").to_uppercase();
        filter = filter.arg(
            value(
                name,
                "HZ|PERCENT",
                format!("How far to move {formant}: 100, -50, 10% or -10%"),
            )
            .allow_hyphen_values(true),
        );
    }
    let filter = filter
        .arg(
            Arg::new("voice-source")
                .long("voice-source")
                .action(ArgAction::SetTrue)
                .conflicts_with_all(MOVES)
                .conflicts_with_all(["as-praat", "formant", "from", "to"])
                .help("The recording without its formants instead"),
        )
        .arg(
            Arg::new("as-praat")
                .long("as-praat")
                .action(ArgAction::SetTrue)
                .conflicts_with("formant")
                .help(
                    "Follow Praat's manual instead: voice source by linear prediction up to --ceiling, then \"Filter\". \
                     Parts that were not moved change too, and nothing above the ceiling is left",
                ),
        )
        .arg(
            value(
                "formant",
                "HZ/HZ",
                format!(
                    "Frequency and bandwidth of one resonance; Praat's form has {}/{}",
                    one.frequency, one.bandwidth
                ),
            )
            .conflicts_with_all(MOVES)
            .conflicts_with_all(["from", "to"]),
        )
        .arg(
            number(
                "from",
                "SECONDS",
                "Start of the range [standard: start of the file]".into(),
            )
            .help_heading("Range"),
        )
        .arg(
            number(
                "to",
                "SECONDS",
                "End of the range [standard: end of the file]".into(),
            )
            .help_heading("Range"),
        )
        .args(settings::arguments(&[FORMANT]));
    [vowel, filter]
}

/// Runs the command, if it is one of these.
pub fn run(name: &str, matches: &ArgMatches) -> Option<Result<(), String>> {
    let sound = match name {
        "vowel" => vowel(matches),
        "filter" => filter(matches),
        _ => return None,
    };
    Some(sound.and_then(|sound| write(sound, matches)))
}

fn vowel(matches: &ArgMatches) -> Result<Sound, String> {
    let get = |name| matches.get_one::<f64>(name).copied();
    let mut s = VowelSoundSettings::default();
    for (name, setting) in [
        ("pitch", &mut s.pitch),
        ("pitch-slope", &mut s.pitch_slope),
        ("q1", &mut s.q1),
        ("q2", &mut s.q2),
        ("sample-rate", &mut s.sample_rate),
    ] {
        *setting = get(name).unwrap_or(*setting);
    }
    if let Some(text) = matches.get_one::<String>("higher") {
        let texts = text.split(',').filter(|t| !t.is_empty());
        let pairs: Result<_, _> = texts.map(|t| pair("higher", t)).collect();
        s.higher = pairs?;
    }
    let duration = get("duration").unwrap_or(0.3);
    let (f1, f2) = (get("f1").unwrap_or(0.0), get("f2").unwrap_or(0.0));
    let mut path = vec![VowelPlace { time: 0.0, f1, f2 }];
    if matches.contains_id("to-f1") || matches.contains_id("to-f2") {
        path.push(VowelPlace {
            time: duration,
            f1: get("to-f1").unwrap_or(f1),
            f2: get("to-f2").unwrap_or(f2),
        });
    }
    let sound = if matches.get_flag("klatt") {
        vowel_sound::pitch_tier(&s, &path, duration).and_then(|pitch| {
            let grid = vowel_sound::formant_grid(&s, &path, duration)?;
            klatt::synthesise(&pitch, &grid, s.sample_rate)
        })
    } else {
        vowel_sound::vowel_sound(&s, &path, duration)
    };
    sound.map_err(|e| e.to_string())
}

/// Frequency and bandwidth, as in 2500/250.
fn pair(flag: &str, text: &str) -> Result<HigherFormant, String> {
    let numbers = text.split_once('/').and_then(|(f, b)| {
        Some(HigherFormant {
            frequency: f.trim().parse().ok()?,
            bandwidth: b.trim().parse().ok()?,
        })
    });
    numbers.ok_or_else(|| {
        format!("\"{text}\" is not a possible value for --{flag}: a frequency and a bandwidth, such as 2500/250")
    })
}

fn filter(matches: &ArgMatches) -> Result<Sound, String> {
    let settings = settings::read(&[FORMANT], matches)?.analyses;
    let file = matches.get_one::<PathBuf>("file").ok_or("no file")?;
    let named = |message: String| format!("{}: {message}", file.display());
    let wrong = |e: parla_core::Error| named(e.to_string());
    let open = || audio::decode(&read(file).map_err(named)?).map_err(wrong);
    if let Some(text) = matches.get_one::<String>("formant") {
        let HigherFormant {
            frequency,
            bandwidth,
        } = pair("formant", text)?;
        let settings = OneFormantSettings {
            frequency,
            bandwidth,
        };
        return formant_grid::filter_one_formant(&open()?, &settings).map_err(wrong);
    }
    if matches.get_flag("voice-source") {
        let settings = LpcSettings {
            order: (2.0 * settings.formant.max_formants).round() as usize,
            max_frequency: Some(settings.formant.ceiling).filter(|&f| f > 0.0),
            window_length: settings.formant.window_length,
            pre_emphasis_from: settings.formant.pre_emphasis_from,
            ..LpcSettings::default()
        };
        let sound = lpc::resampled(&open()?, &settings).map_err(wrong)?;
        let lpc = lpc::analyse(&open()?, &settings).map_err(wrong)?;
        return lpc.filter_inverse(&sound).map_err(wrong);
    }
    let mut moves = Vec::new();
    for (formant, name) in MOVES.into_iter().enumerate() {
        let Some(text) = matches.get_one::<String>(name) else {
            continue;
        };
        let (digits, percent) = match text.strip_suffix('%') {
            Some(digits) => (digits, true),
            None => (text.as_str(), false),
        };
        let number: f64 = digits
            .parse()
            .ok()
            .filter(|x: &f64| x.is_finite())
            .ok_or_else(|| {
                format!("\"{text}\" is not a possible value for --{name}: Hz, or a percentage such as 10%")
            })?;
        moves.push((formant, number, percent));
    }
    if moves.is_empty() {
        return Err("say what to change, for instance --move-f1 100".into());
    }
    let sound = open()?;
    let time = |name| matches.get_one::<f64>(name).copied();
    let from = time("from").unwrap_or(sound.axis.xmin);
    let to = time("to").unwrap_or(sound.axis.xmax);
    let formants = formant::analyse(&sound, &settings.formant).map_err(wrong)?;
    let before = FormantGrid::from_formant(&formants, MOVES.len());
    let mut after = before.clone();
    for (formant, number, percent) in moves {
        let shift = match percent {
            true => Shift::Factor(1.0 + number / 100.0),
            false => Shift::Hertz(number),
        };
        after.shift(formant, shift, from, to).map_err(wrong)?;
    }
    if matches.get_flag("as-praat") {
        let settings = LpcSettings {
            max_frequency: Some(settings.formant.ceiling),
            ..LpcSettings::default()
        };
        let result = formant_grid::change_formants_as_praat(&sound, &settings, &after);
        return result
            .and_then(|mut sound| {
                sound.scale_peak(0.99)?;
                Ok(sound)
            })
            .map_err(wrong);
    }
    let result = formant_grid::move_formants(&sound, &before, &after).map_err(wrong)?;
    let again = formant::analyse(&result, &settings.formant).map_err(wrong)?;
    let show = |x: Option<f64>| x.map_or("not found".into(), |x| format!("{x:.0}"));
    let found = formant_grid::moved_formants(&after, &formants, &again, from, to);
    for (i, f) in found.iter().enumerate() {
        eprintln!(
            "F{}: was {}, asked {}, measured {} Hz (medians)",
            i + 1,
            show(f.before),
            show(f.asked),
            show(f.measured)
        );
    }
    Ok(result)
}

pub fn write(mut sound: Sound, matches: &ArgMatches) -> Result<(), String> {
    let peak = sound.peak();
    if peak > 1.0 {
        sound.scale_peak(0.99).map_err(|e| e.to_string())?;
        eprintln!(
            "parla: the result is too loud for a WAV file; all of it was made {:.1} dB softer",
            20.0 * (peak / 0.99).log10()
        );
    }
    let (bytes, _) = audio::encode_wav(&sound);
    let path = matches.get_one::<PathBuf>("output").ok_or("no output")?;
    let done = if path == Path::new("-") {
        std::io::stdout().lock().write_all(&bytes)
    } else {
        std::fs::write(path, bytes)
    };
    done.map_err(|e| format!("{}: cannot write: {e}", path.display()))
}
