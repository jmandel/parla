//! Runs the program on the recordings in parity/.
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Output};

const VOICE: &str = "audio/voice_low.wav";

fn parity(path: &str) -> String {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "../../parity", path]
        .iter()
        .collect();
    path.to_str().unwrap().to_owned()
}

fn praatrs(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_praatrs"))
        .args(arguments)
        .output()
        .unwrap()
}

fn stdout(output: &Output) -> &str {
    std::str::from_utf8(&output.stdout).unwrap()
}

fn stderr(output: &Output) -> &str {
    std::str::from_utf8(&output.stderr).unwrap()
}

/// Splits CSV without quotes.
fn table(output: &Output) -> Vec<Vec<&str>> {
    let rows: Vec<Vec<&str>> = stdout(output)
        .lines()
        .map(|l| l.split(',').collect())
        .collect();
    assert!(rows.iter().all(|r| r.len() == rows[0].len()));
    rows
}

#[test]
fn every_command_gives_csv_and_the_same_in_json() {
    let file = parity(VOICE);
    for (command, column, key) in [
        ("pitch", "frequency", "frequency"),
        ("formants", "f2", "f2"),
        ("intensity", "intensity", "intensity"),
        ("harmonicity", "hnr", "hnr"),
        ("spectrum", "level", "level"),
        ("ltas", "level", "level"),
        ("voice", "jitter_local", "jitterLocal"),
        ("cpps", "cpps", "cpps"),
        ("measure", "hnr_mean", "harmonicity"),
    ] {
        let csv = praatrs(&[command, &file]);
        assert!(csv.status.success(), "{command}: {}", stderr(&csv));
        let rows = table(&csv);
        let at = rows[0].iter().position(|&c| c == column).unwrap();
        let ours: Vec<Option<f64>> = rows[1..].iter().map(|r| r[at].parse().ok()).collect();
        assert!(ours.iter().any(Option::is_some), "{command}");

        let json = praatrs(&[command, &file, "--format", "json"]);
        let json: Value = serde_json::from_str(stdout(&json)).unwrap();
        let value = &json[0][key];
        let theirs: Vec<Option<f64>> = match value.as_array() {
            Some(values) => values.iter().map(Value::as_f64).collect(),
            None => vec![value.as_f64()],
        };
        assert_eq!(ours, theirs, "{command}");
    }
}

#[test]
fn settings_have_an_effect_and_wrong_ones_are_refused() {
    let file = parity(VOICE);
    let frames =
        |arguments: &[&str]| table(&praatrs(&[&["pitch", &file], arguments].concat())).len();
    assert!(frames(&["--time-step", "0.05"]) < frames(&["--time-step", "auto"]));
    // The raw method brings its own standard floor, whatever the order of the flags.
    let explicit = praatrs(&["pitch", &file, "--floor", "75", "--method", "raw-ac"]);
    let implied = praatrs(&["pitch", &file, "--method", "raw-ac"]);
    assert_eq!(explicit.stdout, implied.stdout);
    for wrong in [
        ["--floor", "low"],
        ["--method", "burg"],
        ["--very-accurate", "maybe"],
        ["--max-candidates", "2.5"],
    ] {
        let output = praatrs(&[&["pitch", &file], &wrong[..]].concat());
        assert_eq!(output.status.code(), Some(2), "{wrong:?}");
        assert!(stderr(&output).contains(wrong[0]), "{}", stderr(&output));
    }

    // "Get CPPS" in Praat, from parity/expected/cepstrum; with "Robust slow", from single frames.
    for (fit, interpolation, praat) in [
        ("robust", "parabolic", 12.289063246449595),
        ("least-squares", "none", 10.262724365639844),
        ("robust-slow", "cubic", 12.089551026381086),
        ("robust-siegel", "sinc700", 12.44105455770172),
    ] {
        let file = parity("audio/praat_example.wav");
        let flags = ["--fit", fit, "--interpolation", interpolation];
        let output = praatrs(&[&["cpps", &file], &flags[..]].concat());
        let rows = table(&output);
        let ours: f64 = rows[1].last().unwrap().parse().unwrap();
        assert!((ours - praat).abs() < 1e-6, "{fit}: {ours}, Praat {praat}");
    }
    let wrong = praatrs(&["cpps", &file, "--fit", "theil"]);
    assert_eq!(wrong.status.code(), Some(2));
    assert!(stderr(&wrong).contains("robust-slow"), "{}", stderr(&wrong));
}

#[test]
fn a_file_that_fails_does_not_stop_the_others() {
    let (good, short) = (parity(VOICE), parity("audio/short.wav"));
    let not_audio = parity("README.md");
    let output = praatrs(&["cpps", "missing.wav", &not_audio, &short, &good]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stderr(&output).lines().count(), 3, "{}", stderr(&output));
    let rows = table(&output);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1][0], good);

    let nothing = praatrs(&["cpps", "missing.wav", "--format", "json"]);
    assert_eq!(
        serde_json::from_str(stdout(&nothing)).ok(),
        Some(Value::Array(vec![]))
    );
}

#[test]
fn output_does_not_depend_on_the_number_of_threads() {
    let mut arguments = vec!["measure".to_owned()];
    for name in [
        "voice_low",
        "short",
        "missing",
        "sentence_female",
        "voice_high",
    ] {
        arguments.push(parity(&format!("audio/{name}.wav")));
    }
    let run = |jobs: &str| {
        let mut all: Vec<&str> = arguments.iter().map(String::as_str).collect();
        all.extend(["--jobs", jobs]);
        praatrs(&all)
    };
    let one = run("1");
    assert_eq!(table(&one).len(), 5);
    for jobs in ["2", "16"] {
        let many = run(jobs);
        assert_eq!(stdout(&one), stdout(&many));
        assert_eq!(stderr(&one), stderr(&many));
    }
}

#[test]
fn ranges_and_cursors() {
    let file = parity(VOICE);
    let rows = praatrs(&["intensity", &file, "--from", "0.5", "--to", "0.6"]);
    for row in &table(&rows)[1..] {
        let time: f64 = row[1].parse().unwrap();
        assert!((0.5..=0.6).contains(&time));
    }
    let cursor = praatrs(&["measure", &file, "--from", "0.5", "--to", "0.5"]);
    let rows = table(&cursor);
    let value = |column: &str| rows[1][rows[0].iter().position(|&c| c == column).unwrap()];
    assert!(value("pitch_mean_hz").parse::<f64>().is_ok());
    assert_eq!(value("pitch_sd_hz"), "");
    assert_eq!(value("voice_jitter_local"), "");
    for (from, to) in [("5", "6"), ("0.6", "0.5")] {
        let output = praatrs(&["measure", &file, "--from", from, "--to", to]);
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(stdout(&output), "");
    }
}

#[test]
fn labelled_intervals_and_points_of_a_tier() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let grid = r#""ooTextFile" "TextGrid" 0 1.6 <exists> 2
        "IntervalTier" "vowels" 0 1.6 3  0 0.5 "a"  0.5 0.7 " "  0.7 1.6 "e, ""long"""
        "TextTier" "clicks" 0 1.6 1 0.6 "x""#;
    std::fs::write(folder.join("voice_low.TextGrid"), grid).unwrap();
    let recording = folder.join("voice_low.wav");
    std::fs::copy(parity(VOICE), &recording).unwrap();
    let recording = recording.to_str().unwrap();

    let beside = praatrs(&["cpps", recording, "--tier", "vowels"]);
    let lines: Vec<&str> = stdout(&beside).lines().collect();
    assert_eq!(lines[0], "file,label,from,to,cpps");
    assert_eq!(lines.len(), 3, "the interval without a label is left out");
    assert!(lines[2].contains(",\"e, \"\"long\"\"\",0.7,1.6,"));

    let in_folder = ["--textgrid", folder.to_str().unwrap()];
    let elsewhere = praatrs(
        &[
            &["measure", &parity(VOICE), "--tier", "clicks"],
            &in_folder[..],
        ]
        .concat(),
    );
    assert!(elsewhere.status.success(), "{}", stderr(&elsewhere));
    assert!(table(&elsewhere)[1][1..4] == ["x", "0.6", "0.6"]);

    let wrong = praatrs(&["cpps", recording, "--tier", "words"]);
    assert!(stderr(&wrong).contains("the tiers are: vowels, clicks"));
}

/// Lines of `parity/expected`: a keyword and its numbers, as text.
fn praat(area: &str, name: &str) -> Vec<Vec<String>> {
    let text = std::fs::read_to_string(parity(&format!("expected/{area}/{name}.txt"))).unwrap();
    text.lines()
        .map(|line| line.split('\t').map(str::to_owned).collect())
        .collect()
}

const RECORDINGS: [&str; 6] = [
    "voice_low",
    "voice_creaky",
    "sentence_female",
    "sentence_male",
    "stereo_offset",
    "short",
];

#[test]
fn tracked_formants_are_those_of_praat() {
    // Set 2 of parity/scripts/measure_tracking.praat.
    let tracking = "--tracks 2 --references 700,2300 --frequency-cost 3 --bandwidth-cost 0.2 --transition-cost 5";
    let tracking: Vec<&str> = tracking.split(' ').collect();
    for name in RECORDINGS {
        let file = parity(&format!("audio/{name}.wav"));
        let output = praatrs(&[&["formants", &file], &tracking[..]].concat());
        assert!(output.status.success(), "{}", stderr(&output));
        let rows = table(&output);
        assert_eq!(rows[0], ["file", "time", "f1", "b1", "f2", "b2"]);
        let expected = praat("tracking", name);
        let frames: Vec<_> = expected
            .split(|line| line[0] == "set")
            .nth(2)
            .unwrap()
            .iter()
            .filter(|line| line[0] == "frame")
            .collect();
        assert_eq!(rows.len() - 1, frames.len(), "{name}");
        for (i, (row, frame)) in rows[1..].iter().zip(frames).enumerate() {
            for (k, (ours, praat)) in row[2..].iter().zip(&frame[1..]).enumerate() {
                let (ours, praat): (f64, f64) = (ours.parse().unwrap(), praat.parse().unwrap());
                let tolerance = if k % 2 == 0 { 1e-6 } else { 1e-5 } * praat;
                assert!(
                    (ours - praat).abs() <= tolerance,
                    "{name}, frame {i}: {row:?}"
                );
            }
        }
    }
}

#[test]
fn ltas_of_a_range_is_that_of_praat() {
    for name in RECORDINGS {
        let file = parity(&format!("audio/{name}.wav"));
        let lines = praat("ltas_range", name);
        assert_eq!(lines.len(), 3);
        for line in lines {
            let (settings, levels) = line[1..].split_at(5);
            let [bandwidth, from, to, _, first] = settings else {
                panic!()
            };
            let output = praatrs(&[
                "ltas",
                &file,
                "--bandwidth",
                bandwidth,
                "--from",
                from,
                "--to",
                to,
            ]);
            let rows = table(&output);
            assert_eq!(rows[0], ["file", "frequency", "level"]);
            assert_eq!(
                rows[1][1].parse::<f64>().unwrap(),
                first.parse::<f64>().unwrap()
            );
            assert_eq!(rows.len() - 1, levels.len(), "{name}");
            for (row, praat) in rows[1..].iter().zip(levels) {
                let (ours, praat): (f64, f64) = (row[2].parse().unwrap(), praat.parse().unwrap());
                assert!(
                    (ours - praat).abs() < 1e-6,
                    "{name}: {row:?}, Praat {praat}"
                );
            }
        }
    }
}

#[test]
fn tracking_that_is_not_possible_is_refused() {
    let file = parity(VOICE);
    let run = |arguments: &[&str]| praatrs(&[&["formants", &file], arguments].concat());
    for (wrong, reason) in [
        (&["--transition-cost", "2"][..], "needs --tracks"),
        (
            &["--tracks", "2", "--references", "500,x"],
            "separated by commas",
        ),
        (
            &["--tracks", "2", "--references", "1,2,3,4,5,6"],
            "separated by commas",
        ),
        (&["--tracks", "2.5"], "1 to 5"),
    ] {
        let output = run(wrong);
        assert_eq!(output.status.code(), Some(2), "{wrong:?}");
        assert!(stderr(&output).contains(reason), "{}", stderr(&output));
    }
    let output = run(&["--tracks", "5"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("cannot be tracked"));

    // Measured from the tracks as well.
    let output = praatrs(&["measure", &file, "--formant-tracks", "2"]);
    let rows = table(&output);
    let cell = |name| rows[1][rows[0].iter().position(|&c| c == name).unwrap()];
    assert!(cell("f2").parse::<f64>().is_ok());
    assert_eq!(cell("f3"), "");
}
