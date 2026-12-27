//! `praatrs`: the analyses on the command line, with CSV or JSON output.
use clap::{Arg, ArgAction, ArgMatches, Command};
use output::{number, text, Format, Output, Part, Row};
use praatrs_core::{
    analyses::{Analyses, Measurements, PitchStatistics, Settings, CPPS_REMEMBERED},
    audio, parallel, spectrum,
    textgrid::{self, AnnotationTier},
    voice::VoiceReport,
    Sampled, Sound,
};
use serde_json::{json, Value};
use settings::{Group, CPPS, FORMANT, HARMONICITY, INTENSITY, PITCH, VOICE};
use std::collections::BTreeMap;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc,
};

mod output;
mod settings;

/// Name, settings, one-line description, details.
type Definition = (&'static str, &'static [Group], &'static str, &'static str);

const COMMANDS: &[Definition] = &[
    (
        "pitch",
        &[PITCH],
        "Pitch of every frame, in Hz",
        "Columns: time (s), frequency (Hz, empty = voiceless), strength (0 to 1).",
    ),
    (
        "formants",
        &[FORMANT],
        "Formant frequencies and bandwidths of every frame (Burg)",
        "Columns: time (s), then frequency and bandwidth (Hz) of each formant, empty = absent.\n\
         With --tracks, of each track. A recording in which a frame has fewer formants cannot be tracked.",
    ),
    (
        "intensity",
        &[INTENSITY],
        "Intensity of every frame, in dB",
        "Columns: time (s), intensity (dB re 20 µPa).",
    ),
    (
        "harmonicity",
        &[HARMONICITY],
        "Harmonics-to-noise ratio of every frame, in dB",
        "Columns: time (s), hnr (dB, empty = silent).",
    ),
    (
        "voice",
        &[VOICE],
        "Voice report: pulses, jitter, shimmer, voice breaks, H1-H2",
        "Pitch and pulses come from raw cross-correlation, which Praat recommends for voice research.\n\
         One row for each file or labelled interval. Jitter, shimmer and fractions run from 0 to 1, not in percent.",
    ),
    (
        "cpps",
        &[CPPS],
        "Smoothed cepstral peak prominence, in dB",
        "One row for each file or labelled interval.",
    ),
    (
        "spectrum",
        &[],
        "Spectrum of the whole file or a range, in dB/Hz",
        "Columns: frequency (Hz), level (dB/Hz re 20 µPa). With --moments, one row for each file or labelled interval instead.",
    ),
    (
        "ltas",
        &[],
        "Long-term average spectrum of the whole file or a range, in dB/Hz",
        "Columns: frequency (Hz, the centre of each band), level (dB/Hz re 20 µPa).",
    ),
    (
        "measure",
        &[PITCH, FORMANT, INTENSITY, HARMONICITY, VOICE, CPPS],
        "Everything at once: one row for each file or labelled interval",
        "Means and other statistics over the range. At one time (--from equal to --to, or a point of a tier),\n\
         the columns for means hold the value at that time and the other columns are empty.",
    ),
];

fn cli() -> Command {
    let format = Arg::new("format")
        .long("format")
        .value_name("FORMAT")
        .value_parser(["csv", "json"])
        .default_value("csv")
        .help("Undefined values are empty in CSV and null in JSON");
    let time = |name: &'static str, help: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("SECONDS")
            .value_parser(clap::value_parser!(f64))
            .allow_negative_numbers(true)
            .help(help)
            .help_heading("Range")
    };
    let mut cli = Command::new("praatrs")
        .version(env!("CARGO_PKG_VERSION"))
        .about(
            "Speech analysis with Praat's algorithms.\n\
             Reads WAV, AIFF, FLAC, MP3, OGG and M4A; writes CSV or JSON to standard output.",
        )
        .after_help(
            "Examples:\n  \
             praatrs pitch speech.wav > pitch.csv\n  \
             praatrs formants --ceiling 5000 --from 0.5 --to 0.8 man.wav\n  \
             praatrs measure --tier vowels *.wav     (uses speech.TextGrid beside speech.wav)\n\n\
             Every analysis is made of the whole recording, and a range is taken from that result.\n\
             A file that fails is reported on standard error; the others are still analysed, and the exit status is 1.",
        )
        .subcommand_required(true)
        .arg_required_else_help(true);
    for &(name, groups, about, details) in COMMANDS {
        let mut command = Command::new(name)
            .about(about)
            .after_help(details)
            .arg(
                Arg::new("files")
                    .value_name("FILE")
                    .required(true)
                    .num_args(1..)
                    .value_parser(clap::value_parser!(PathBuf)),
            )
            .arg(format.clone())
            .arg(
                Arg::new("jobs")
                    .long("jobs")
                    .value_name("NUMBER")
                    .value_parser(clap::value_parser!(usize))
                    .help("Threads to use; fewer need less memory [standard: number of cores]"),
            )
            .arg(time("from", "Start of the range [standard: start of the file]"))
            .arg(time("to", "End of the range [standard: end of the file]"))
            .arg(
                Arg::new("tier")
                    .long("tier")
                    .value_name("NAME")
                    .conflicts_with_all(["from", "to"])
                    .help("Analyse each labelled interval (or point) of this tier")
                    .help_heading("Range"),
            )
            .arg(
                Arg::new("textgrid")
                    .long("textgrid")
                    .value_name("PATH")
                    .value_parser(clap::value_parser!(PathBuf))
                    .requires("tier")
                    .help("TextGrid file, or a folder with one for each recording [standard: FILE.TextGrid beside each recording]")
                    .help_heading("Range"),
            )
            .args(settings::arguments(groups));
        if name == "spectrum" {
            command = command.arg(
                Arg::new("moments")
                    .long("moments")
                    .action(ArgAction::SetTrue)
                    .help("Centre of gravity, standard deviation, skewness and kurtosis"),
            );
        }
        if name == "ltas" {
            command = command.arg(
                Arg::new("bandwidth")
                    .long("bandwidth")
                    .value_name("HZ")
                    .value_parser(clap::value_parser!(f64))
                    .default_value(spectrum::LTAS_BANDWIDTH.to_string())
                    .help("Width of the bands"),
            );
        }
        cli = cli.subcommand(command);
    }
    cli
}

fn main() -> ExitCode {
    let matches = cli().get_matches();
    let Some((name, matches)) = matches.subcommand() else {
        return ExitCode::from(2);
    };
    let Some(&(name, groups, ..)) = COMMANDS.iter().find(|c| c.0 == name) else {
        return ExitCode::from(2);
    };
    let settings = match settings::read(groups, matches) {
        Ok(settings) => settings,
        Err(message) => {
            eprintln!("praatrs: {message}");
            return ExitCode::from(2);
        }
    };
    let format = match matches.get_one::<String>("format").map(String::as_str) {
        Some("json") => Format::Json,
        _ => Format::Csv,
    };
    let job = Job {
        command: name,
        settings,
        format,
        matches,
    };
    let files: Vec<&PathBuf> = matches
        .get_many::<PathBuf>("files")
        .into_iter()
        .flatten()
        .collect();
    let jobs = match matches.get_one::<usize>("jobs") {
        Some(&n) => n.max(1),
        None => parallel::threads(),
    };
    // Many files keep the cores busy by themselves; one file is divided inside the analyses.
    let workers = jobs.min(files.len()).max(1);
    parallel::set_threads(jobs.div_ceil(workers));

    let output = Output::new(BufWriter::new(io::stdout().lock()), format);
    match job.run_all(&files, workers, output) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        // Nobody reads any more (`praatrs ... | head`).
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("praatrs: cannot write: {e}");
            ExitCode::FAILURE
        }
    }
}

/// What came of one file.
#[derive(Default)]
struct Report {
    part: Part,
    complaints: Vec<String>,
}

struct Range {
    from: f64,
    to: f64,
    label: Option<String>,
}

struct Job<'a> {
    command: &'static str,
    settings: Settings,
    format: Format,
    matches: &'a ArgMatches,
}

impl Job<'_> {
    /// Analyses the files on several threads and writes the results in the order of the files.
    /// Returns whether nothing failed.
    fn run_all<W: Write>(
        &self,
        files: &[&PathBuf],
        workers: usize,
        mut output: Output<W>,
    ) -> io::Result<bool> {
        let next = AtomicUsize::new(0);
        let stop = AtomicBool::new(false);
        let (send, reports) = mpsc::sync_channel(2 * workers);
        let good = std::thread::scope(|scope| {
            for _ in 0..workers {
                let send = send.clone();
                let (next, stop) = (&next, &stop);
                scope.spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(file) = files.get(i) else { return };
                        let mut report = Report::default();
                        if let Err(message) = self.run(file, &mut report) {
                            report.complaints.push(message);
                        }
                        if send.send((i, report)).is_err() {
                            return;
                        }
                    }
                });
            }
            drop(send);
            let mut good = true;
            let mut waiting = BTreeMap::new();
            let mut current = 0;
            for (i, report) in reports {
                waiting.insert(i, report);
                while let Some(Report { part, complaints }) = waiting.remove(&current) {
                    for message in &complaints {
                        eprintln!("praatrs: {}: {message}", files[current].display());
                    }
                    good &= complaints.is_empty();
                    current += 1;
                    if let Err(e) = output.add(&part) {
                        stop.store(true, Ordering::Relaxed);
                        return Err(e);
                    }
                }
            }
            Ok(good)
        })?;
        output.finish()?;
        Ok(good)
    }

    fn run(&self, file: &Path, report: &mut Report) -> Result<(), String> {
        let bytes = read(file)?;
        let mut analyses = Analyses::new(audio::decode(&bytes).map_err(|e| e.to_string())?);
        let axis = analyses.sound().axis;
        let ranges = self.ranges(file, &axis)?;
        for (i, range) in ranges.iter().enumerate() {
            if i % CPPS_REMEMBERED == 0 && matches!(self.command, "cpps" | "measure") {
                let some = &ranges[i..ranges.len().min(i + CPPS_REMEMBERED)];
                let some: Vec<(f64, f64)> = some.iter().map(|r| (r.from, r.to)).collect();
                analyses.prepare_cpps(&self.settings.cpps, &some);
            }
            let Report { part, complaints } = &mut *report;
            let mut complain = |message: &str| complaints.push(message.to_owned());
            let place = match &range.label {
                Some(label) => format!("\"{label}\" at {} s: ", range.from),
                None => String::new(),
            };
            let (rows, value) = match self.analyse(&mut analyses, range, &mut |problem| {
                complain(&format!("{place}{problem}"))
            }) {
                Ok(result) => result,
                Err(e) => {
                    complain(&format!("{place}{e}"));
                    continue;
                }
            };
            let file = file.to_string_lossy();
            match self.format {
                Format::Csv => {
                    let mut start = vec![text("file", &*file)];
                    if let Some(label) = &range.label {
                        start.push(text("label", label));
                    }
                    if label_or_row(self.command) || range.label.is_some() {
                        start.push(number("from", range.from));
                        start.push(number("to", range.to));
                    }
                    for row in rows {
                        let mut all: Row = Vec::with_capacity(start.len() + row.len());
                        all.extend(
                            start
                                .iter()
                                .map(|(name, cell)| (name.clone(), cell.clone())),
                        );
                        all.extend(row);
                        part.csv(&all);
                    }
                }
                Format::Json => {
                    let mut item = json!({
                        "file": file,
                        "from": range.from,
                        "to": range.to,
                    });
                    if let Some(label) = &range.label {
                        item["label"] = label.as_str().into();
                    }
                    if let (Some(item), Value::Object(value)) = (item.as_object_mut(), value) {
                        item.extend(value);
                    }
                    part.json(&item);
                }
            }
        }
        Ok(())
    }

    fn ranges(&self, file: &Path, axis: &Sampled) -> Result<Vec<Range>, String> {
        if let Some(name) = self.matches.get_one::<String>("tier") {
            return self.tier(file, name, axis);
        }
        let time = |name| self.matches.get_one::<f64>(name).copied();
        let from = time("from").unwrap_or(axis.xmin);
        let to = time("to").unwrap_or(axis.xmax);
        if from.is_nan() || to.is_nan() || from > to {
            return Err(format!("the range {from} to {to} s is empty"));
        }
        if to < axis.xmin || from > axis.xmax {
            return Err(format!(
                "the range {from} to {to} s lies outside the recording ({} to {} s)",
                axis.xmin, axis.xmax
            ));
        }
        if from == to && self.command != "measure" {
            return Err("only \"measure\" can analyse one moment; give a range".into());
        }
        Ok(vec![Range {
            from: from.max(axis.xmin),
            to: to.min(axis.xmax),
            label: None,
        }])
    }

    fn tier(&self, file: &Path, name: &str, axis: &Sampled) -> Result<Vec<Range>, String> {
        let beside = file.with_extension("TextGrid");
        let path = match self.matches.get_one::<PathBuf>("textgrid") {
            Some(path) if path.is_dir() => path.join(beside.file_name().unwrap_or_default()),
            Some(path) => path.clone(),
            None => beside,
        };
        let named = |message: String| format!("{}: {message}", path.display());
        let bytes = read(&path).map_err(named)?;
        let grid = textgrid::parse(&bytes).map_err(|e| named(e.to_string()))?;
        let tier_name = |tier: &AnnotationTier| match tier {
            AnnotationTier::Intervals { name, .. } | AnnotationTier::Points { name, .. } => {
                name.clone()
            }
        };
        let Some(tier) = grid.tiers.iter().find(|t| tier_name(t) == name) else {
            let names: Vec<String> = grid.tiers.iter().map(tier_name).collect();
            return Err(named(format!(
                "there is no tier \"{name}\"; the tiers are: {}",
                names.join(", ")
            )));
        };
        let ranges: Vec<Range> = match tier {
            AnnotationTier::Intervals { intervals, .. } => intervals
                .iter()
                .filter(|i| !i.text.trim().is_empty())
                .map(|i| Range {
                    from: i.start,
                    to: i.end,
                    label: Some(i.text.clone()),
                })
                .collect(),
            AnnotationTier::Points { points, .. } if self.command == "measure" => points
                .iter()
                .map(|p| Range {
                    from: p.time,
                    to: p.time,
                    label: Some(p.text.clone()),
                })
                .collect(),
            AnnotationTier::Points { .. } => {
                return Err(named(format!(
                    "tier \"{name}\" has points; only \"measure\" can analyse one moment"
                )))
            }
        };
        // Annotations often end a rounding error or a frame after the recording, but not more.
        if let Some(r) = ranges
            .iter()
            .find(|r| r.from > axis.xmax || r.to < axis.xmin)
        {
            return Err(named(format!(
                "\"{}\" at {} s lies outside the recording, which ends at {} s",
                r.label.as_deref().unwrap_or(""),
                r.from,
                axis.xmax
            )));
        }
        Ok(ranges
            .into_iter()
            .map(|r| Range {
                from: r.from.max(axis.xmin),
                to: r.to.min(axis.xmax),
                ..r
            })
            .collect())
    }

    /// The rows for CSV and the same as a JSON object.
    fn analyse(
        &self,
        analyses: &mut Analyses,
        range: &Range,
        complain: &mut impl FnMut(&str),
    ) -> praatrs_core::Result<(Vec<Row>, Value)> {
        let Range { from, to, .. } = *range;
        let s = &self.settings;
        let result = match self.command {
            "pitch" => {
                let pitch = analyses.pitch(&s.pitch)?;
                frames(&pitch.axis, range, |i| {
                    let strength = pitch.frames[i].candidates.first().map(|c| c.strength);
                    vec![
                        number("frequency", pitch.hertz(i)),
                        number("strength", strength),
                    ]
                })
            }
            "formants" => {
                let formants = analyses.formants(&s.formant)?;
                let most = match &s.formant.tracking {
                    Some(tracking) => tracking.tracks,
                    None => s.formant.max_formants.ceil() as usize,
                };
                frames(&formants.axis, range, |i| {
                    (1..=most)
                        .flat_map(|n| {
                            let point = formants.frames[i].formants.get(n - 1);
                            [
                                number(format!("f{n}"), point.map(|p| p.frequency)),
                                number(format!("b{n}"), point.map(|p| p.bandwidth)),
                            ]
                        })
                        .collect()
                })
            }
            "intensity" => {
                let intensity = analyses.intensity(&s.intensity)?;
                frames(&intensity.axis, range, |i| {
                    vec![number("intensity", intensity.db[i])]
                })
            }
            "harmonicity" => {
                let harmonicity = analyses.harmonicity(&s.harmonicity)?;
                frames(&harmonicity.axis, range, |i| {
                    vec![number("hnr", harmonicity.db[i])]
                })
            }
            "voice" => {
                let report = analyses.voice(&s.voice, from, to)?;
                (vec![voice_row("", Some(&report))], json!(report))
            }
            "cpps" => {
                let cpps = analyses.cpps(&s.cpps, from, to)?;
                (vec![vec![number("cpps", cpps)]], json!({ "cpps": cpps }))
            }
            "spectrum" => self.spectrum(analyses, from, to)?,
            "ltas" => {
                let bandwidth = self.matches.get_one("bandwidth").copied();
                let ltas = spectrum::ltas(
                    &part(analyses, from, to)?,
                    bandwidth.unwrap_or(spectrum::LTAS_BANDWIDTH),
                )?;
                levels(&ltas.axis, |i| Some(ltas.db[i]))
            }
            _ => {
                let m = analyses.measure(s, from, to);
                let p = &m.problems;
                for (what, problem) in [
                    ("pitch", &p.pitch),
                    ("formants", &p.formants),
                    ("intensity", &p.intensity),
                    ("harmonicity", &p.harmonicity),
                    ("voice", &p.voice),
                    ("cpps", &p.cpps),
                ] {
                    if let Some(problem) = problem {
                        complain(&format!("{what}: {problem}"));
                    }
                }
                (vec![measurement_row(&m)], json!(m))
            }
        };
        Ok(result)
    }

    fn spectrum(
        &self,
        analyses: &Analyses,
        from: f64,
        to: f64,
    ) -> praatrs_core::Result<(Vec<Row>, Value)> {
        let spectrum = spectrum::from_sound(&part(analyses, from, to)?, true)?;
        let moments = spectrum.moments(2.0);
        if self.matches.get_flag("moments") {
            let row = vec![
                number("centre_of_gravity", moments.map(|m| m.centre_of_gravity)),
                number("standard_deviation", moments.map(|m| m.standard_deviation)),
                number("skewness", moments.map(|m| m.skewness)),
                number("kurtosis", moments.map(|m| m.kurtosis)),
            ];
            return Ok((vec![row], json!({ "moments": moments })));
        }
        let level = |i| Some(spectrum.db(i)).filter(|x: &f64| x.is_finite());
        let (rows, mut value) = levels(&spectrum.axis, level);
        value["moments"] = json!(moments);
        Ok((rows, value))
    }
}

fn part(analyses: &Analyses, from: f64, to: f64) -> praatrs_core::Result<Sound> {
    let part = analyses.sound().part(from, to);
    part.ok_or_else(|| praatrs_core::Error::Analysis("There are no samples in this range.".into()))
}

/// The level at each frequency.
fn levels(axis: &Sampled, level: impl Fn(usize) -> Option<f64>) -> (Vec<Row>, Value) {
    let rows =
        (0..axis.nx).map(|i| vec![number("frequency", axis.x(i)), number("level", level(i))]);
    let value = json!({
        "frequency": (0..axis.nx).map(|i| axis.x(i)).collect::<Vec<_>>(),
        "level": (0..axis.nx).map(&level).collect::<Vec<_>>(),
    });
    (rows.collect(), value)
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => "there is no such file".into(),
        io::ErrorKind::PermissionDenied => "permission denied".into(),
        _ => e.to_string(),
    })
}

/// Whether the command gives one row for a range, so that the row should say which range.
fn label_or_row(command: &str) -> bool {
    matches!(command, "voice" | "cpps" | "measure")
}

/// One row for each frame whose centre lies in the range; in JSON one array for each column.
fn frames(axis: &Sampled, range: &Range, row: impl Fn(usize) -> Row) -> (Vec<Row>, Value) {
    let rows: Vec<Row> = axis
        .window(range.from, range.to)
        .map(|i| {
            let mut all = vec![number("time", axis.x(i))];
            all.extend(row(i));
            all
        })
        .collect();
    let mut columns = serde_json::Map::new();
    for (name, cell) in rows.iter().flatten() {
        if let output::Cell::Number(x) = cell {
            let column = columns.entry(name).or_insert_with(|| json!([]));
            if let Value::Array(values) = column {
                values.push(json!(x));
            }
        }
    }
    (rows, Value::Object(columns))
}

fn snake(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// The fields of a voice report, for the header when there is none.
const VOICE_FIELDS: [&str; 28] = [
    "medianPitch",
    "meanPitch",
    "sdPitch",
    "minPitch",
    "maxPitch",
    "pulses",
    "periods",
    "meanPeriod",
    "sdPeriod",
    "unvoicedFraction",
    "voiceBreaks",
    "voiceBreakFraction",
    "jitterLocal",
    "jitterLocalAbsolute",
    "jitterRap",
    "jitterPpq5",
    "jitterDdp",
    "shimmerLocal",
    "shimmerLocalDb",
    "shimmerApq3",
    "shimmerApq5",
    "shimmerApq11",
    "shimmerDda",
    "meanAutocorrelation",
    "meanNhr",
    "meanHnrDb",
    "h1MinusH2Points",
    "h1MinusH2Curve",
];

fn voice_row(prefix: &str, report: Option<&VoiceReport>) -> Row {
    let report = json!(report);
    let column = |field: &&str| {
        number(
            format!("{prefix}{}", snake(field)),
            report.get(field).and_then(Value::as_f64),
        )
    };
    VOICE_FIELDS.iter().map(column).collect()
}

fn measurement_row(m: &Measurements) -> Row {
    let mut row = Vec::new();
    let mut pitch = |unit: &str, s: &PitchStatistics| {
        row.push(number(format!("pitch_mean_{unit}"), s.mean));
        row.push(number(format!("pitch_median_{unit}"), s.median));
        row.push(number(format!("pitch_sd_{unit}"), s.standard_deviation));
        row.push(number(format!("pitch_min_{unit}"), s.minimum));
        row.push(number(format!("pitch_max_{unit}"), s.maximum));
    };
    pitch("hz", &m.pitch.hertz);
    pitch("mel", &m.pitch.mel);
    pitch("st", &m.pitch.semitones);
    pitch("erb", &m.pitch.erb);
    for (i, f) in m.formants.iter().enumerate() {
        let n = i + 1;
        row.push(number(format!("f{n}"), f.frequency));
        row.push(number(format!("f{n}_median"), f.median));
        row.push(number(format!("f{n}_sd"), f.standard_deviation));
        row.push(number(format!("b{n}"), f.bandwidth));
    }
    row.push(number("intensity_mean", m.intensity.mean));
    row.push(number("intensity_min", m.intensity.minimum));
    row.push(number("intensity_max", m.intensity.maximum));
    row.push(number("hnr_mean", m.harmonicity));
    row.push(number("cpps", m.cpps));
    row.extend(voice_row("voice_", m.voice.as_ref()));
    row
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_command_line_is_consistent() {
        super::cli().debug_assert();
    }
}
