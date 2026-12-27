//! `parla edit` and `parla split`.
use crate::{make, read};
use clap::{Arg, ArgAction, ArgMatches, Command};
use parla_core::{
    audio,
    edit::{
        extract_part, follow, Band, Copied, Defaults, Edited, End, Filter, FilterScale, Missing,
        NoiseSettings, Origin, Source, Sources, Step,
    },
    textgrid::{self, AnnotationTier, TextGrid},
    Sound,
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
};

const STEPS: &str = "\
Steps, each in quotes, are done in this order. Times are in seconds, in the sound as the steps before left it. Where
[A B] is in brackets, the step is for everything without them.

  cut A B                       removes a stretch
  keep A B                      removes everything else
  copy A B                      remembers a stretch for \"paste\"; so does \"cut\"
  paste AT                      inserts it
  insert AT FILE                inserts another recording
  replace A B FILE              puts it in place of a stretch
  insert-silence AT SECONDS
  silence A B
  reverse [A B]
  fade-in A B, fade-out A B
  level [A B] DB                louder or softer
  multiply [A B] FACTOR
  pass-band [A B] LOW HIGH SMOOTHING, stop-band [A B] LOW HIGH SMOOTHING
  one-formant [A B] HZ BANDWIDTH
  pre-emphasis [A B] HZ, de-emphasis [A B] HZ
  reduce-noise [A B] DB         finds the softest stretch and takes its spectrum away; Praat's standard is -20
  scale-peak PEAK               the largest sample; 1 is full scale
  scale-intensity DB
  subtract-mean
  resample HZ
  lengthen FACTOR [FLOOR CEILING]   keeps the pitch, which is looked for between floor and ceiling
  append FILE [OVERLAP], prepend FILE [OVERLAP]
  channel N, mono, add-channels FILE

As in Praat, one-formant and the two kinds of emphasis make the peak of what they filtered 0.99. With \"intensity\" as
the last word of any filter it stays as loud as it was, and with \"none\" it gets no scaling.
Other recordings are resampled and get the same number of channels if they differ.

Examples:
  parla edit speech.wav \"cut 1.2 1.5\" \"scale-peak 0.99\" -o shorter.wav
  parla edit a.wav \"append b.wav 0.01\" \"pass-band 100 8000 100\" -o both.wav
  parla edit speech.wav \"cut 0.4 0.6\" \"paste 0.1\" --textgrid speech.TextGrid -o moved.wav";

fn path(name: &'static str, value_name: &'static str) -> Arg {
    Arg::new(name)
        .value_name(value_name)
        .value_parser(clap::value_parser!(PathBuf))
}

pub fn commands() -> [Command; 2] {
    let edit = Command::new("edit")
        .about("Cuts, joins, filters and otherwise changes a recording, and its TextGrid with it")
        .after_help(STEPS)
        .arg(path("file", "FILE").required(true))
        .arg(
            Arg::new("steps")
                .value_name("STEP")
                .required(true)
                .num_args(1..)
                .action(ArgAction::Append),
        )
        .arg(make::output())
        .arg(
            path("textgrid", "FILE")
                .long("textgrid")
                .help("Annotation to change with the sound; the result is written beside the WAV file"),
        )
        .arg(
            Arg::new("zero-crossings")
                .long("zero-crossings")
                .action(ArgAction::SetTrue)
                .help("Moves the times of cuts and insertions to where the first channel goes through zero"),
        );
    let split = Command::new("split")
        .about("Writes each labelled part of a tier as a WAV file with its TextGrid")
        .after_help(
            "The files are named after the recording, the number of the interval in the tier and the label. A list of them goes to\n\
             standard output as CSV.\n\n\
             Example:\n  \
             parla split --tier words --folder words speech.wav",
        )
        .arg(path("files", "FILE").required(true).num_args(1..))
        .arg(
            Arg::new("tier")
                .long("tier")
                .value_name("NAME")
                .required(true)
                .help("Interval tier of FILE.TextGrid beside each recording"),
        )
        .arg(
            Arg::new("label")
                .long("label")
                .value_name("TEXT")
                .action(ArgAction::Append)
                .help("Only intervals with this label; may be repeated [standard: all that are not empty]"),
        )
        .arg(
            path("folder", "FOLDER")
                .long("folder")
                .default_value(".")
                .help("Where to write; made if it is not there"),
        );
    [edit, split]
}

/// Runs the command, if it is one of these.
pub fn run(name: &str, matches: &ArgMatches) -> Option<Result<(), String>> {
    match name {
        "edit" => Some(edit(matches)),
        "split" => Some(split(matches)),
        _ => None,
    }
}

fn open(path: &Path) -> Result<Sound, String> {
    let sound = read(path).and_then(|bytes| audio::decode(&bytes).map_err(|e| e.to_string()));
    sound.map_err(|e| format!("{}: {e}", path.display()))
}

fn annotation(path: &Path) -> Result<TextGrid, String> {
    let grid = read(path).and_then(|bytes| textgrid::parse(&bytes).map_err(|e| e.to_string()));
    grid.map_err(|e| format!("{}: {e}", path.display()))
}

/// The steps of a command line, with the sounds that they insert.
#[derive(Default)]
struct Script {
    steps: Vec<Step>,
    sources: Sources,
    files: BTreeMap<u32, Rc<Sound>>,
    /// The source for "paste".
    copied: Option<String>,
}

impl Script {
    fn name(&mut self, source: Source) -> String {
        let name = (self.sources.len() + 1).to_string();
        self.sources.insert(name.clone(), source);
        name
    }

    fn file(&mut self, path: &str) -> Result<String, String> {
        let sound = open(Path::new(path))?;
        let recording = self.files.len() as u32;
        self.files.insert(recording, Rc::new(sound));
        let origin = Origin::Recording { recording };
        Ok(self.name(Source {
            origin,
            convert: true,
        }))
    }

    fn copy(&mut self, from: f64, to: f64) {
        let origin = Origin::Copy(Copied {
            recording: None,
            steps: self.steps.clone(),
            from,
            to,
        });
        let name = self.name(Source {
            origin,
            // The recording may have been resampled since.
            convert: true,
        });
        self.copied = Some(name);
    }

    /// The step in one argument; "copy" gives none. `duration` is that of the sound now, and `place` moves the time of a cut.
    fn read(
        &mut self,
        text: &str,
        duration: f64,
        place: &dyn Fn(f64) -> f64,
    ) -> Result<Option<Step>, String> {
        let mut words: Vec<&str> = text.split_whitespace().collect();
        if words.is_empty() {
            return Err("a step is empty".into());
        }
        let kind = words.remove(0);
        let wrong = || format!("\"{text}\" is not a step; see parla edit --help");
        let scale = match words.last() {
            Some(&"intensity") => Some(FilterScale::Intensity),
            Some(&"none") => Some(FilterScale::None),
            Some(&"peak") => Some(FilterScale::Peak),
            _ => None,
        };
        if scale.is_some() {
            words.pop();
        }
        // The name of a file is all that is no number, and may have spaces.
        let is_number = |w: &&str| w.parse::<f64>().is_ok();
        let before = words.iter().take_while(|w| is_number(w)).count();
        let after = words[before..]
            .iter()
            .rev()
            .take_while(|w| is_number(w))
            .count();
        let file = words[before..words.len() - after].join(" ");
        let numbers = words[..before].iter().chain(&words[words.len() - after..]);
        let numbers: Vec<f64> = numbers.filter_map(|w| w.parse().ok()).collect();
        // Those that a step needs, after a stretch or for everything.
        let stretch = |more: usize| match &numbers[..] {
            [from, to, rest @ ..] if rest.len() == more => Ok((*from, *to, rest)),
            rest if rest.len() == more => Ok((0.0, duration, rest)),
            _ => Err(wrong()),
        };
        let filter = |filter: Filter, from: f64, to: f64, standard: FilterScale| Step::Filter {
            from,
            to,
            filter,
            scale: scale.unwrap_or(standard),
        };
        let needs_file = ["insert", "replace", "append", "prepend", "add-channels"].contains(&kind);
        let is_filter =
            kind.ends_with("-band") || kind.ends_with("-emphasis") || kind == "one-formant";
        if needs_file == file.is_empty() || (scale.is_some() && !is_filter) {
            return Err(wrong());
        }
        let source = if needs_file {
            self.file(&file)?
        } else {
            String::new()
        };
        let defaults = Defaults::default();
        Ok(Some(match (kind, &numbers[..]) {
            ("cut", &[from, to]) => {
                let (from, to) = (place(from), place(to));
                self.copy(from, to);
                Step::Cut { from, to }
            }
            ("keep", &[from, to]) => Step::Keep {
                from: place(from),
                to: place(to),
            },
            ("copy", &[from, to]) => {
                self.copy(place(from), place(to));
                return Ok(None);
            }
            ("paste", &[at]) => {
                let source = self.copied.clone();
                let source = source.ok_or("\"paste\" needs a \"copy\" or \"cut\" before it")?;
                let at = place(at);
                Step::Paste {
                    from: at,
                    to: at,
                    source,
                }
            }
            ("insert", &[at]) => Step::Paste {
                from: place(at),
                to: place(at),
                source,
            },
            ("replace", &[from, to]) => Step::Paste {
                from: place(from),
                to: place(to),
                source,
            },
            ("insert-silence", &[at, duration]) => Step::InsertSilence {
                at: place(at),
                duration,
            },
            ("silence", &[from, to]) => Step::Silence { from, to },
            ("fade-in", &[from, to]) => Step::FadeIn { from, to },
            ("fade-out", &[from, to]) => Step::FadeOut { from, to },
            ("reverse", _) => {
                let (from, to, _) = stretch(0)?;
                Step::Reverse { from, to }
            }
            ("level", _) => {
                let (from, to, rest) = stretch(1)?;
                Step::Level {
                    from,
                    to,
                    db: rest[0],
                }
            }
            ("multiply", _) => {
                let (from, to, rest) = stretch(1)?;
                Step::Multiply {
                    from,
                    to,
                    factor: rest[0],
                }
            }
            ("pass-band" | "stop-band", _) => {
                let (from, to, rest) = stretch(3)?;
                let band = Band {
                    from: rest[0],
                    to: rest[1],
                    smoothing: rest[2],
                };
                let band = match kind {
                    "pass-band" => Filter::PassBand(band),
                    _ => Filter::StopBand(band),
                };
                filter(band, from, to, FilterScale::None)
            }
            ("one-formant", _) => {
                let (from, to, rest) = stretch(2)?;
                let formant = Filter::OneFormant {
                    frequency: rest[0],
                    bandwidth: rest[1],
                };
                filter(formant, from, to, FilterScale::Peak)
            }
            ("pre-emphasis" | "de-emphasis", _) => {
                let (start, end, rest) = stretch(1)?;
                let from = rest[0];
                let emphasis = match kind {
                    "pre-emphasis" => Filter::PreEmphasis { from },
                    _ => Filter::DeEmphasis { from },
                };
                filter(emphasis, start, end, FilterScale::Peak)
            }
            ("reduce-noise", _) => {
                let (from, to, rest) = stretch(1)?;
                let settings = NoiseSettings {
                    db: rest[0],
                    ..defaults.noise
                };
                Step::ReduceNoise { from, to, settings }
            }
            ("scale-peak", &[peak]) => Step::ScalePeak { peak },
            ("scale-intensity", &[db]) => Step::ScaleIntensity { db },
            ("subtract-mean", []) => Step::SubtractMean,
            ("resample", &[sample_rate]) => Step::Resample {
                sample_rate,
                precision: defaults.resample_precision,
            },
            ("lengthen", &[factor]) => Step::Lengthen {
                factor,
                floor: defaults.lengthen.floor,
                ceiling: defaults.lengthen.ceiling,
            },
            ("lengthen", &[factor, floor, ceiling]) => Step::Lengthen {
                factor,
                floor,
                ceiling,
            },
            ("append" | "prepend", [] | [_]) => Step::Append {
                at: if kind == "append" {
                    End::End
                } else {
                    End::Start
                },
                source,
                overlap: numbers.first().copied().unwrap_or(0.0),
            },
            ("channel", &[n]) if n >= 1.0 && n.fract() == 0.0 => Step::ExtractChannel {
                channel: n as usize - 1,
            },
            ("mono", []) => Step::Mono,
            ("add-channels", []) => Step::AddChannels { source },
            _ => return Err(wrong()),
        }))
    }
}

fn edit(matches: &ArgMatches) -> Result<(), String> {
    let file = matches.get_one::<PathBuf>("file").ok_or("no file")?;
    let output = matches.get_one::<PathBuf>("output").ok_or("no output")?;
    let opened = Rc::new(open(file)?);
    let mut grid = match matches.get_one::<PathBuf>("textgrid") {
        Some(_) if output == Path::new("-") => {
            return Err("--textgrid needs a file for the sound, beside which it can write".into())
        }
        Some(path) => Some(annotation(path)?),
        None => None,
    };
    // What was copied from the annotation.
    let mut labels = BTreeMap::new();
    let mut script = Script::default();
    let mut edited = Edited::new(Sound::clone(&opened));
    for text in matches.get_many::<String>("steps").into_iter().flatten() {
        let wrong = |e: String| format!("{text}: {e}");
        let sound = edited.sound();
        let place = |t: f64| match matches.get_flag("zero-crossings") {
            true => sound.nearest_zero_crossing(0, t).unwrap_or(t),
            false => t,
        };
        let step = script.read(text, sound.axis.xmax, &place)?;
        if let (Some(name), Some(grid)) = (&script.copied, &grid) {
            if let (false, Some(source)) = (labels.contains_key(name), script.sources.get(name)) {
                if let Origin::Copy(part) = &source.origin {
                    labels.insert(name.clone(), extract_part(grid, part.from, part.to).ok());
                }
            }
        }
        let Some(step) = step else { continue };
        let inserted = step.source().and_then(|name| labels.get(name)?.clone());
        script.steps.push(step);
        let recordings = |n: u32| script.files.get(&n).cloned();
        let opened = Some(Rc::clone(&opened));
        let missing: Option<Missing> = edited
            .go_to(&script.steps, &script.sources, &recordings, opened)
            .map_err(|e| wrong(e.to_string()))?;
        if missing.is_some() {
            return Err(wrong("something is missing for this".into()));
        }
        if let (Some(own), Some(changes)) = (&mut grid, edited.history().changes().last()) {
            let (new, lost) =
                follow(own, changes, inserted.as_ref()).map_err(|e| wrong(e.to_string()))?;
            *own = new;
            if !lost.is_empty() {
                let texts: Vec<String> = lost.iter().map(|l| format!("\"{}\"", l.text)).collect();
                eprintln!("parla: {text}: labels removed: {}", texts.join(", "));
            }
        }
    }
    make::write(edited.into_sound(), matches)?;
    if let Some(grid) = grid {
        let path = output.with_extension("TextGrid");
        std::fs::write(&path, textgrid::write(&grid))
            .map_err(|e| format!("{}: cannot write: {e}", path.display()))?;
    }
    Ok(())
}

fn split(matches: &ArgMatches) -> Result<(), String> {
    let folder = matches.get_one::<PathBuf>("folder").ok_or("no folder")?;
    let tier = matches.get_one::<String>("tier").ok_or("no tier")?;
    let wanted: Vec<&String> = matches.get_many("label").into_iter().flatten().collect();
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut failed = 0;
    let files = matches.get_many::<PathBuf>("files").into_iter().flatten();
    println!("file,label,from,to,part");
    for file in files {
        if let Err(message) = split_one(file, tier, &wanted, folder) {
            eprintln!("parla: {message}");
            failed += 1;
        }
    }
    match failed {
        0 => Ok(()),
        n => Err(format!("{n} of the files could not be split")),
    }
}

fn split_one(file: &Path, tier: &str, wanted: &[&String], folder: &Path) -> Result<(), String> {
    let grid = annotation(&file.with_extension("TextGrid"))?;
    let intervals = grid.tiers.iter().find_map(|t| match t {
        AnnotationTier::Intervals { name, intervals } if name == tier => Some(intervals),
        _ => None,
    });
    let intervals = intervals
        .ok_or_else(|| format!("{}: there is no interval tier \"{tier}\"", file.display()))?;
    let sound = open(file)?;
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    for (i, interval) in intervals.iter().enumerate() {
        let label = interval.text.trim();
        let chosen = match wanted {
            [] => !label.is_empty(),
            wanted => wanted.iter().any(|w| *w == label),
        };
        let part = sound.part(interval.start, interval.end);
        let (true, Some(part)) = (chosen, part) else {
            continue;
        };
        // What some file system refuses in a name.
        let safe = |c: char| {
            if c.is_control() || r#"/\:*?"<>|. "#.contains(c) {
                '_'
            } else {
                c
            }
        };
        let label_in_name: String = label.chars().take(40).map(safe).collect();
        let name = format!("{stem}_{:03}_{label_in_name}", i + 1);
        let path = folder.join(format!("{name}.wav"));
        let (bytes, _) = audio::encode_wav(&part);
        let written = std::fs::write(&path, bytes);
        written.map_err(|e| format!("{}: cannot write: {e}", path.display()))?;
        let labels = extract_part(&grid, interval.start, interval.end);
        let labels = labels.map_err(|e| format!("{}: {e}", file.display()))?;
        let beside = folder.join(format!("{name}.TextGrid"));
        std::fs::write(&beside, textgrid::write(&labels))
            .map_err(|e| format!("{}: cannot write: {e}", beside.display()))?;
        let quoted = |s: &str| match s.contains([',', '"', '\n']) {
            true => format!("\"{}\"", s.replace('"', "\"\"")),
            false => s.to_owned(),
        };
        println!(
            "{},{},{},{},{}",
            quoted(&file.display().to_string()),
            quoted(label),
            interval.start,
            interval.end,
            quoted(&path.display().to_string())
        );
    }
    Ok(())
}
