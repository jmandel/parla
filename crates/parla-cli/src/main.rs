//! `parla`: the analyses on the command line, with CSV or JSON output.
use clap::{Arg, ArgAction, ArgMatches, Command};
use contour::Source;
use output::{number, text, Format, Output, Part, Row};
use parla_core::{
    analyses::{Analyses, Count, Measurements, PitchStatistics, CPPS_REMEMBERED},
    audio,
    formant::FormantMethod,
    parallel,
    spectrogram::{self, SpectrogramSettings},
    spectrum,
    textgrid::{self, AnnotationTier},
    voice::VoiceReport,
    vowels::{self, EllipseSize, FrequencyScale, VowelMark, VowelPart},
    Sampled, Sound,
};
use serde_json::{json, Value};
use settings::{
    All, Group, BANDS, BARK, COCHLEAGRAM, CPPS, FORMANT, FORMANT_FILTER, GNE, HARMONICITY,
    INTENSITY, LPC, LTAS, MEL, MFCC, PITCH, SILENCES, SPEECH, VOICE, VOICED_LTAS,
};
use std::collections::BTreeMap;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc,
};

mod align;
mod ceiling;
mod contour;
mod edit;
mod lpc;
mod make;
mod more;
mod output;
mod settings;

/// Name, settings, one-line description, details.
type Definition = (&'static str, &'static [Group], &'static str, &'static str);

const COMMANDS: &[Definition] = &[
    (
        "pitch",
        &[PITCH],
        "Pitch of every frame, in Hz",
        "Columns: time (s), frequency (Hz, empty = voiceless), strength (0 to 1).\n\
         With --format praat the whole contour with all its candidates, as a Pitch file that Praat reads. Such a file can\n\
         also be given instead of a sound, for example after corrections in Praat or in the app.",
    ),
    (
        "formants",
        &[FORMANT],
        "Formant frequencies and bandwidths of every frame",
        "Columns: time (s), then frequency and bandwidth (Hz) of each formant, empty = absent; with --ceiling auto\n\
         also the ceiling (Hz) that was chosen in the frame.\n\
         With --tracks, of each track. A recording in which a frame has fewer formants cannot be tracked.\n\
         With --levels also the level of each formant in the spectrogram, in dB/Hz.",
    ),
    (
        "lpc",
        &[LPC],
        "Linear prediction: coefficients, spectrum, vocal tract",
        "Columns: time (s), gain, and the coefficients a1, a2, ... of every frame; each sample is predicted as minus the\n\
         sum of a1 times the previous sample, a2 times the one before, and so on. With --show, of one moment: time of the\n\
         frame, then frequency (Hz) and level (dB/Hz) of the spectrum; frequency and bandwidth (Hz) of the resonances; or\n\
         distance from the glottis (m) and area (m²) of the tubes of the vocal tract.",
    ),
    (
        "formant-filter",
        &[FORMANT_FILTER],
        "Spectrogram that shows formants rather than harmonics: Praat's FormantFilter",
        "The bandwidth of the filters follows the pitch. Columns: time (s), then the level (dB) at each frequency.",
    ),
    (
        "ceiling",
        &[FORMANT],
        "The best formant ceiling for a file, a range or labelled intervals",
        "One row for each ceiling. The formants are computed with each, and curves are drawn through the tracks of the\n\
         first ones; the stress says how badly the curves fit and how uncertain they are. The ceiling with the least\n\
         stress is the best. Columns: ceiling (Hz), best (1 or 0), stress, then the stress of each formant alone, the\n\
         summed variance of the coefficients, chi squared, degrees of freedom, and the part of the variance of the\n\
         formants that the curves explain. Use the best one with: parla formants --ceiling HZ --from ... --to ...",
    ),
    (
        "vowels",
        &[FORMANT],
        "F1 to F4 of labelled vowels, and the mean and ellipse of each vowel",
        "Needs --tier. One row for each labelled interval, in Hz: the median over the middle half, or the value at\n\
         the middle; at a point of a tier, the value there. With --summary one row for each label in all files\n\
         together: number of vowels, mean F1 and F2 in Hz, then in the units of --scale the means, the covariance,\n\
         and the ellipse that Praat draws: half its longer and shorter axis, and the angle in degrees between the\n\
         longer axis and that of F2.",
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
        "pauses",
        &[SILENCES],
        "Pauses and what lies between them, by loudness",
        "Columns: start and end (s) and text of each interval. For recordings with noise see \"speech\".",
    ),
    (
        "speech",
        &[SPEECH],
        "Where there is speech, by the shape of the spectrum: for recordings with noise",
        "Columns: start and end (s) and text of each interval. The method is Praat's \"speech activity, LTSF\".",
    ),
    (
        "bark",
        &[BARK],
        "Bark spectrogram, in dB",
        "Columns: time (s), and the level of each band (dB re 20 µPa), named by its centre in Hz. Of the first channel.",
    ),
    (
        "mel",
        &[MEL],
        "Mel spectrogram, in dB",
        "Columns: time (s), and the level of each band (dB re 20 µPa), named by its centre in Hz. Of the first channel.",
    ),
    (
        "cochleagram",
        &[COCHLEAGRAM],
        "Excitation of the inner ear, in phon",
        "Columns: time (s), and the excitation in each band (phon), named by its centre in Hz.",
    ),
    (
        "mfcc",
        &[MFCC],
        "Mel-frequency cepstral coefficients",
        "Columns: time (s), c0 (the energy), and the coefficients c1, c2 and so on. Of the first channel.",
    ),
    (
        "measure",
        &[PITCH, FORMANT, INTENSITY, HARMONICITY, VOICE, CPPS, BANDS, LTAS, VOICED_LTAS, GNE],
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
    let mut cli = Command::new("parla")
        .version(env!("CARGO_PKG_VERSION"))
        .about(
            "Speech analysis with Praat's algorithms.\n\
             Reads WAV, AIFF, FLAC, MP3, OGG and M4A; writes CSV or JSON to standard output.\n\
             \"vowel\", \"filter\" and \"edit\" write a WAV file, \"split\" one for each labelled part.",
        )
        .after_help(
            "Examples:\n  \
             parla pitch speech.wav > pitch.csv\n  \
             parla formants --ceiling 5000 --from 0.5 --to 0.8 man.wav\n  \
             parla measure --tier vowels *.wav     (uses speech.TextGrid beside speech.wav)\n\n\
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
            .arg(
                Arg::new("channel")
                    .long("channel")
                    .value_name("NUMBER")
                    .value_parser(clap::value_parser!(usize))
                    .help("Analyse this channel, 1 or 2 [standard: the mean of all, as Praat]"),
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
        if name == "pitch" {
            command = command.mut_arg("format", |a| a.value_parser(["csv", "json", "praat"]));
        }
        if matches!(name, "pitch" | "measure") {
            command = command.args(contour::arguments());
        }
        if name == "spectrum" {
            command = command.arg(
                Arg::new("moments")
                    .long("moments")
                    .action(ArgAction::SetTrue)
                    .help("Centre of gravity, standard deviation, skewness and kurtosis"),
            );
        }
        if name == "measure" {
            command = command.args(more::measure_arguments());
        }
        if name == "pauses" || name == "speech" {
            command = command.args(more::pauses_arguments());
        }
        if name == "ceiling" {
            command = command.args(ceiling::arguments());
        }
        if name == "lpc" {
            command = command.args(lpc::arguments());
        }
        if name == "formant-filter" {
            command = command.args(lpc::filter_arguments());
        }
        if name == "formants" {
            command = command.arg(
                Arg::new("levels")
                    .long("levels")
                    .action(ArgAction::SetTrue)
                    .help("Also the level of each formant in the spectrogram"),
            );
        }
        if name == "vowels" {
            let number = |name: &'static str, most: f64, help: &'static str| {
                let size = move |text: &str| match text.parse::<f64>() {
                    Ok(x) if x > 0.0 && x < most => Ok(x),
                    _ if most.is_finite() => Err(format!("it should be between 0 and {most}")),
                    _ => Err("it should be a number above 0".to_owned()),
                };
                Arg::new(name)
                    .long(name)
                    .value_name("NUMBER")
                    .value_parser(size)
                    .requires("summary")
                    .help(help)
            };
            command = command.mut_arg("tier", |a| a.required(true)).args([
                Arg::new("part")
                    .long("part")
                    .value_parser(["middle-half", "middle"])
                    .default_value("middle-half")
                    .help("Median over the middle half of the interval, or the value at its middle"),
                Arg::new("summary")
                    .long("summary")
                    .action(ArgAction::SetTrue)
                    .help("Mean and ellipse of each label instead of the single vowels"),
                Arg::new("scale")
                    .long("scale")
                    .value_parser(["hertz", "bark", "mel", "erb", "logarithmic"])
                    .default_value("hertz")
                    .help("Of the means and ellipses; the logarithm is to base 10"),
                number("sigmas", f64::INFINITY, "Size of the ellipse in standard deviations [standard: 1]"),
                number(
                    "confidence",
                    1.0,
                    "Size of the ellipse as Praat's confidence level, between 0 and 1, instead of --sigmas",
                )
                .conflicts_with("sigmas"),
            ]);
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
    cli.subcommands(make::commands())
        .subcommand(align::command())
        .subcommands(edit::commands())
}

fn main() -> ExitCode {
    let matches = cli().get_matches();
    let Some((name, matches)) = matches.subcommand() else {
        return ExitCode::from(2);
    };
    let result = match name {
        "align" => Some(align::run(matches)),
        _ => make::run(name, matches).or_else(|| edit::run(name, matches)),
    };
    if let Some(result) = result {
        return match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("parla: {message}");
                ExitCode::FAILURE
            }
        };
    }
    let Some(&(name, groups, ..)) = COMMANDS.iter().find(|c| c.0 == name) else {
        return ExitCode::from(2);
    };
    let settings = match settings::read(groups, matches) {
        Ok(settings) => settings,
        Err(message) => {
            eprintln!("parla: {message}");
            return ExitCode::from(2);
        }
    };
    let format = match matches.get_one::<String>("format").map(String::as_str) {
        Some("praat") => {
            return match contour::as_praat(&settings.analyses.pitch, matches) {
                Ok(text) => match io::stdout().write_all(text.as_bytes()) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
                    Err(e) => {
                        eprintln!("parla: cannot write: {e}");
                        ExitCode::FAILURE
                    }
                },
                Err(message) => {
                    eprintln!("parla: {message}");
                    ExitCode::FAILURE
                }
            }
        }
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
        // Nobody reads any more (`parla ... | head`).
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("parla: cannot write: {e}");
            ExitCode::FAILURE
        }
    }
}

/// What came of one file.
#[derive(Default)]
struct Report {
    part: Part,
    /// For the summary of all files.
    marks: Vec<VowelMark>,
    complaints: Vec<String>,
}

struct Range {
    from: f64,
    to: f64,
    label: Option<String>,
}

struct Job<'a> {
    command: &'static str,
    settings: All,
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
        let mut marks = Vec::new();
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
                while let Some(Report {
                    part,
                    marks: new,
                    complaints,
                }) = waiting.remove(&current)
                {
                    marks.extend(new);
                    for message in &complaints {
                        eprintln!("parla: {}: {message}", files[current].display());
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
        if self.is_summary() {
            output.add(&self.summary(&marks))?;
        }
        output.finish()?;
        Ok(good)
    }

    fn is_summary(&self) -> bool {
        self.command == "vowels" && self.matches.get_flag("summary")
    }

    fn summary(&self, marks: &[VowelMark]) -> Part {
        let scale = match self.matches.get_one::<String>("scale").map(String::as_str) {
            Some("bark") => FrequencyScale::Bark,
            Some("mel") => FrequencyScale::Mel,
            Some("erb") => FrequencyScale::Erb,
            Some("logarithmic") => FrequencyScale::Logarithmic,
            _ => FrequencyScale::Hertz,
        };
        let given = |name| self.matches.get_one::<f64>(name).copied();
        let size = match given("confidence") {
            Some(level) => EllipseSize::Confidence(level),
            None => EllipseSize::Sigmas(given("sigmas").unwrap_or(1.0)),
        };
        let mut part = Part::default();
        for group in vowels::summarise(marks, scale, size) {
            let ellipse = group.ellipse;
            match self.format {
                Format::Csv => part.csv(&vec![
                    text("label", &group.label),
                    number("count", group.count as f64),
                    number("f1", group.f1),
                    number("f2", group.f2),
                    number("f1_mean", group.mean.y),
                    number("f2_mean", group.mean.x),
                    number("f1_variance", group.covariance.map(|c| c.yy)),
                    number("f2_variance", group.covariance.map(|c| c.xx)),
                    number("covariance", group.covariance.map(|c| c.xy)),
                    number("ellipse_long", ellipse.map(|e| e.semiaxes[0])),
                    number("ellipse_short", ellipse.map(|e| e.semiaxes[1])),
                    number("ellipse_angle", ellipse.map(|e| e.angle.to_degrees())),
                ]),
                Format::Json => part.json(&json!(group)),
            }
        }
        part
    }

    fn run(&self, file: &Path, report: &mut Report) -> Result<(), String> {
        let bytes = read(file)?;
        let mut source = match self.command {
            "pitch" => contour::open(&bytes)?,
            _ => {
                let sound = audio::decode(&bytes).map_err(|e| e.to_string())?;
                Source::Sound(Box::new(Analyses::new(sound)))
            }
        };
        if let (Source::Sound(analyses), Some(&number)) =
            (&mut source, self.matches.get_one::<usize>("channel"))
        {
            let sound = analyses.sound().one_channel(number.wrapping_sub(1));
            let sound = sound.ok_or_else(|| format!("there is no channel {number}"))?;
            **analyses = Analyses::new(sound);
        }
        let axis = match &source {
            Source::Sound(analyses) => analyses.sound().axis,
            Source::Pitch(pitch) => pitch.axis,
        };
        let ranges = self.ranges(file, &axis)?;
        if let (Source::Sound(analyses), "pauses" | "speech") = (&mut source, self.command) {
            more::save(analyses, self.command, &self.settings, self.matches, file)?;
        }
        for (i, range) in ranges.iter().enumerate() {
            if i % CPPS_REMEMBERED == 0 && matches!(self.command, "cpps" | "measure") {
                let some = &ranges[i..ranges.len().min(i + CPPS_REMEMBERED)];
                let some: Vec<(f64, f64)> = some.iter().map(|r| (r.from, r.to)).collect();
                if let Source::Sound(analyses) = &mut source {
                    analyses.prepare_cpps(&self.settings.analyses.cpps, &some);
                }
            }
            let Report {
                part,
                marks,
                complaints,
            } = &mut *report;
            let mut complain = |message: &str| complaints.push(message.to_owned());
            let place = match &range.label {
                Some(label) => format!("\"{label}\" at {} s: ", range.from),
                None => String::new(),
            };
            let result = match &mut source {
                Source::Sound(analyses) if self.command != "pitch" => {
                    self.analyse(analyses, range, &mut |problem| {
                        complain(&format!("{place}{problem}"))
                    })
                }
                source => self.contour(source, range),
            };
            let (rows, value) = match result {
                Ok(result) => result,
                Err(e) => {
                    complain(&format!("{place}{e}"));
                    continue;
                }
            };
            if self.is_summary() {
                let formant = |n: usize| value["formants"][n].as_f64();
                match (&range.label, formant(0), formant(1)) {
                    (Some(label), Some(f1), Some(f2)) => marks.push(VowelMark {
                        label: label.trim().to_owned(),
                        f1,
                        f2,
                    }),
                    _ => complain(&format!("{place}F1 or F2 was not found")),
                }
                continue;
            }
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
            AnnotationTier::Points { points, .. }
                if matches!(self.command, "measure" | "vowels") =>
            {
                points
                .iter()
                .map(|p| Range {
                    from: p.time,
                    to: p.time,
                    label: Some(p.text.clone()),
                })
                .collect()
            }
            AnnotationTier::Points { .. } => {
                return Err(named(format!(
                    "tier \"{name}\" has points; only \"measure\" and \"vowels\" can analyse one moment"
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

    fn contour(&self, source: &mut Source, range: &Range) -> parla_core::Result<(Vec<Row>, Value)> {
        let pitch = source.pitch(&self.settings.analyses.pitch, self.matches)?;
        Ok(frames(&pitch.axis, range, |i| {
            let strength = pitch.frames[i].candidates.first().map(|c| c.strength);
            vec![
                number("frequency", pitch.hertz(i)),
                number("strength", strength),
            ]
        }))
    }

    /// The rows for CSV and the same as a JSON object.
    fn analyse(
        &self,
        analyses: &mut Analyses,
        range: &Range,
        complain: &mut impl FnMut(&str),
    ) -> parla_core::Result<(Vec<Row>, Value)> {
        let Range { from, to, .. } = *range;
        let s = &self.settings.analyses;
        let result = match self.command {
            "formants" => {
                let formants = analyses.formants(&s.formant)?;
                let most = match &s.formant.tracking {
                    Some(tracking) => tracking.tracks,
                    // Without a margin, real poles count too.
                    None if s.formant.method == FormantMethod::BurgKeepAll => {
                        (2.0 * s.formant.max_formants).round() as usize
                    }
                    None => s.formant.max_formants.ceil() as usize,
                };
                let spectrogram = match self.matches.get_flag("levels") {
                    true => Some(spectrogram::analyse(
                        analyses.sound(),
                        &SpectrogramSettings {
                            max_frequency: 0.0,
                            ..Default::default()
                        },
                    )?),
                    false => None,
                };
                let ceilings = analyses.ceiling_in_frames(&s.formant)?;
                frames(&formants.axis, range, |i| {
                    let points = (1..=most).flat_map(|n| {
                        let point = formants.frames[i].formants.get(n - 1);
                        let level = spectrogram.as_ref().map(|s| {
                            let time = formants.axis.x(i);
                            let power = point.and_then(|p| s.power_at(time, p.frequency));
                            let db = power.map(|p| 10.0 * (p / 4e-10).log10());
                            number(format!("l{n}"), db.filter(|db| db.is_finite()))
                        });
                        [
                            number(format!("f{n}"), point.map(|p| p.frequency)),
                            number(format!("b{n}"), point.map(|p| p.bandwidth)),
                        ]
                        .into_iter()
                        .chain(level)
                    });
                    let ceiling = ceilings.as_ref().and_then(|c| c.get(i));
                    let ceiling = ceiling.map(|&c| number("ceiling", c));
                    points.chain(ceiling).collect()
                })
            }
            "pauses" | "speech" => more::pauses(analyses, self.command, &self.settings, range)?,
            "bark" | "mel" | "cochleagram" => {
                more::auditory(analyses, self.command, &self.settings, range)?
            }
            "mfcc" => more::mfcc(analyses, &self.settings, range)?,
            "lpc" => lpc::analyse(analyses, &self.settings.lpc, self.matches, range)?,
            "formant-filter" => {
                lpc::formant_filter(analyses, &self.settings.formant_filter, self.matches, range)?
            }
            "ceiling" => ceiling::analyse(analyses, &s.formant, self.matches, from, to)?,
            "vowels" => {
                let formants = analyses.formants(&s.formant)?;
                let part = match self.matches.get_one::<String>("part").map(String::as_str) {
                    Some("middle-half") if from < to => VowelPart::MiddleHalf,
                    _ => VowelPart::Middle,
                };
                let vowel = vowels::measure(&formants, from, to, part);
                let mut row = vec![number("duration", vowel.duration)];
                let values = (1..).zip(vowel.formants);
                row.extend(values.map(|(n, f)| number(format!("f{n}"), f)));
                let value = json!({ "duration": vowel.duration, "formants": vowel.formants });
                (vec![row], value)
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
                let edits = contour::all_edits(self.matches);
                let m = analyses.measure_with(s, &edits, from, to);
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
                let (mut row, mut value) = (measurement_row(&m), json!(m));
                let settings = &self.settings;
                if let Some((more, values)) =
                    more::measure(analyses, settings, self.matches, range, complain)
                {
                    row.extend(more);
                    value["more"] = values;
                }
                (vec![row], value)
            }
        };
        Ok(result)
    }

    fn spectrum(
        &self,
        analyses: &Analyses,
        from: f64,
        to: f64,
    ) -> parla_core::Result<(Vec<Row>, Value)> {
        let spectrum = spectrum::from_sound(&part(analyses, from, to)?)?;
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

fn part(analyses: &Analyses, from: f64, to: f64) -> parla_core::Result<Sound> {
    let part = analyses.sound().part(from, to);
    part.ok_or_else(|| parla_core::Error::Analysis("There are no samples in this range.".into()))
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
    matches!(command, "voice" | "cpps" | "measure" | "ceiling")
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
    let columns = columns(&rows);
    (rows, columns)
}

fn columns(rows: &[Row]) -> Value {
    let mut columns = serde_json::Map::new();
    for (name, cell) in rows.iter().flatten() {
        if let output::Cell::Number(x) = cell {
            let column = columns.entry(name).or_insert_with(|| json!([]));
            if let Value::Array(values) = column {
                values.push(json!(x));
            }
        }
    }
    Value::Object(columns)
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
        // Per second.
        row.push(number(format!("pitch_slope_{unit}"), s.mean_absolute_slope));
    };
    pitch("hz", &m.pitch.hertz);
    pitch("mel", &m.pitch.mel);
    pitch("st", &m.pitch.semitones);
    pitch("erb", &m.pitch.erb);
    row.push(number(
        "pitch_slope_without_octave_jumps_st",
        m.pitch_slope_without_octave_jumps,
    ));
    for (i, f) in m.formants.iter().enumerate() {
        let n = i + 1;
        row.push(number(format!("f{n}"), f.frequency));
        row.push(number(format!("f{n}_median"), f.median));
        row.push(number(format!("f{n}_sd"), f.standard_deviation));
        row.push(number(format!("f{n}_min"), f.minimum));
        row.push(number(format!("f{n}_min_time"), f.time_of_minimum));
        row.push(number(format!("f{n}_max"), f.maximum));
        row.push(number(format!("f{n}_max_time"), f.time_of_maximum));
        row.push(number(format!("f{n}_slope"), f.slope));
        row.push(number(format!("b{n}"), f.bandwidth));
    }
    let count = |count: fn(Count) -> usize| m.formant_count.map(|c| count(c) as f64);
    row.push(number("formants_min", count(|c| c.minimum)));
    row.push(number("formants_max", count(|c| c.maximum)));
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
