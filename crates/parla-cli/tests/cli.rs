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

fn parla(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_parla"))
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
        ("lpc", "a2", "a2"),
        ("ceiling", "stress", "stress"),
        ("voice", "jitter_local", "jitterLocal"),
        ("cpps", "cpps", "cpps"),
        ("measure", "hnr_mean", "harmonicity"),
    ] {
        let csv = parla(&[command, &file]);
        assert!(csv.status.success(), "{command}: {}", stderr(&csv));
        let rows = table(&csv);
        let at = rows[0].iter().position(|&c| c == column).unwrap();
        let ours: Vec<Option<f64>> = rows[1..].iter().map(|r| r[at].parse().ok()).collect();
        assert!(ours.iter().any(Option::is_some), "{command}");

        let json = parla(&[command, &file, "--format", "json"]);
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
    let frames = |arguments: &[&str]| table(&parla(&[&["pitch", &file], arguments].concat())).len();
    assert!(frames(&["--time-step", "0.05"]) < frames(&["--time-step", "auto"]));
    // The raw method brings its own standard floor, whatever the order of the flags.
    let explicit = parla(&["pitch", &file, "--floor", "75", "--method", "raw-ac"]);
    let implied = parla(&["pitch", &file, "--method", "raw-ac"]);
    assert_eq!(explicit.stdout, implied.stdout);
    for wrong in [
        ["--floor", "low"],
        ["--method", "burg"],
        ["--very-accurate", "maybe"],
        ["--max-candidates", "2.5"],
    ] {
        let output = parla(&[&["pitch", &file], &wrong[..]].concat());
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
        let output = parla(&[&["cpps", &file], &flags[..]].concat());
        let rows = table(&output);
        let ours: f64 = rows[1].last().unwrap().parse().unwrap();
        assert!((ours - praat).abs() < 1e-6, "{fit}: {ours}, Praat {praat}");
    }
    let wrong = parla(&["cpps", &file, "--fit", "theil"]);
    assert_eq!(wrong.status.code(), Some(2));
    assert!(stderr(&wrong).contains("robust-slow"), "{}", stderr(&wrong));
}

/// The sample recordings of the app, with labelled vowels.
fn samples() -> Vec<String> {
    ["clb_land", "slt_land", "clb_old", "slt_old"]
        .map(|name| parity(&format!("../web/samples/batch/{name}.wav")))
        .to_vec()
}

#[test]
fn vowels_and_their_summary() {
    let files = samples();
    let run = |options: &[&str]| {
        let files = files.iter().map(String::as_str);
        let all: Vec<&str> = ["vowels"]
            .into_iter()
            .chain(files)
            .chain(options.iter().copied())
            .collect();
        parla(&all)
    };
    let single = run(&["--tier", "vowels"]);
    assert!(single.status.success(), "{}", stderr(&single));
    let rows = table(&single);
    assert_eq!(rows[0].join(","), "file,label,from,to,duration,f1,f2,f3,f4");
    assert!(rows.len() > 15);
    let value = |row: &[&str], i: usize| row[i].parse::<f64>().unwrap();
    for row in &rows[1..] {
        assert!((value(row, 3) - value(row, 2) - value(row, 4)).abs() < 1e-9);
        assert!((200.0..1300.0).contains(&value(row, 5)), "{row:?}");
    }
    let middle = run(&["--tier", "vowels", "--part", "middle"]);
    assert_ne!(single.stdout, middle.stdout);

    // The summary is that of the single vowels.
    let summary = run(&["--tier", "vowels", "--summary", "--sigmas", "2"]);
    let groups = table(&summary);
    let labels: std::collections::BTreeSet<&str> = rows[1..].iter().map(|r| r[1]).collect();
    assert_eq!(
        groups[1..].iter().map(|g| g[0]).collect::<Vec<_>>(),
        labels.into_iter().collect::<Vec<_>>()
    );
    for group in &groups[1..] {
        let f1: Vec<f64> = rows[1..]
            .iter()
            .filter(|r| r[1] == group[0])
            .map(|r| value(r, 5))
            .collect();
        assert_eq!(value(group, 1) as usize, f1.len());
        let mean = f1.iter().sum::<f64>() / f1.len() as f64;
        assert!((value(group, 2) - mean).abs() < 1e-9);
        assert_eq!(group[2], group[4], "in hertz");
        assert_eq!(group[9].is_empty(), f1.len() < 2);
    }
    let bark = run(&[
        "--tier",
        "vowels",
        "--summary",
        "--scale",
        "bark",
        "--format",
        "json",
    ]);
    let bark: Value = serde_json::from_str(stdout(&bark)).unwrap();
    assert_eq!(bark.as_array().unwrap().len(), groups.len() - 1);
    assert!(bark[0]["mean"]["y"].as_f64().unwrap() < 15.0);

    for wrong in [
        &["--tier", "words", "--summary", "--confidence", "1.5"][..],
        &["--tier", "words", "--sigmas", "2"],
        &[],
    ] {
        assert_eq!(run(wrong).status.code(), Some(2), "{wrong:?}");
    }
}

#[test]
fn a_file_that_fails_does_not_stop_the_others() {
    let (good, short) = (parity(VOICE), parity("audio/short.wav"));
    let not_audio = parity("README.md");
    let output = parla(&["cpps", "missing.wav", &not_audio, &short, &good]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stderr(&output).lines().count(), 3, "{}", stderr(&output));
    let rows = table(&output);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1][0], good);

    let nothing = parla(&["cpps", "missing.wav", "--format", "json"]);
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
        parla(&all)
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
    let rows = parla(&["intensity", &file, "--from", "0.5", "--to", "0.6"]);
    for row in &table(&rows)[1..] {
        let time: f64 = row[1].parse().unwrap();
        assert!((0.5..=0.6).contains(&time));
    }
    let cursor = parla(&["measure", &file, "--from", "0.5", "--to", "0.5"]);
    let rows = table(&cursor);
    let value = |column: &str| rows[1][rows[0].iter().position(|&c| c == column).unwrap()];
    assert!(value("pitch_mean_hz").parse::<f64>().is_ok());
    assert_eq!(value("pitch_sd_hz"), "");
    assert_eq!(value("voice_jitter_local"), "");
    for (from, to) in [("5", "6"), ("0.6", "0.5")] {
        let output = parla(&["measure", &file, "--from", from, "--to", to]);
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

    let beside = parla(&["cpps", recording, "--tier", "vowels"]);
    let lines: Vec<&str> = stdout(&beside).lines().collect();
    assert_eq!(lines[0], "file,label,from,to,cpps");
    assert_eq!(lines.len(), 3, "the interval without a label is left out");
    assert!(lines[2].contains(",\"e, \"\"long\"\"\",0.7,1.6,"));

    let in_folder = ["--textgrid", folder.to_str().unwrap()];
    let elsewhere = parla(
        &[
            &["measure", &parity(VOICE), "--tier", "clicks"],
            &in_folder[..],
        ]
        .concat(),
    );
    assert!(elsewhere.status.success(), "{}", stderr(&elsewhere));
    assert!(table(&elsewhere)[1][1..4] == ["x", "0.6", "0.6"]);

    let wrong = parla(&["cpps", recording, "--tier", "words"]);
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
        let output = parla(&[&["formants", &file], &tracking[..]].concat());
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
            let output = parla(&[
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
    let run = |arguments: &[&str]| parla(&[&["formants", &file], arguments].concat());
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
    let output = parla(&["measure", &file, "--formant-tracks", "2"]);
    let rows = table(&output);
    let cell = |name| rows[1][rows[0].iter().position(|&c| c == name).unwrap()];
    assert!(cell("f2").parse::<f64>().is_ok());
    assert_eq!(cell("f3"), "");
}

/// Median of the measured F1 and F2, with the program itself.
fn medians(file: &str) -> (f64, f64) {
    let out = parla(&["measure", file]);
    assert!(out.status.success(), "{}", stderr(&out));
    let rows = table(&out);
    let at = |name: &str| {
        let i = rows[0].iter().position(|&c| c == name).unwrap();
        rows[1][i].parse::<f64>().unwrap()
    };
    (at("f1_median"), at("f2_median"))
}

#[test]
fn vowel_and_filter_write_sounds_with_the_formants_asked_for() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = |name: &str| folder.join(name).to_str().unwrap().to_owned();
    let (vowel, klatt, moved) = (path("vowel.wav"), path("klatt.wav"), path("moved.wav"));
    let make = |arguments: &[&str]| {
        let out = parla(arguments);
        assert!(out.status.success(), "{arguments:?}: {}", stderr(&out));
        assert!(out.stdout.is_empty());
    };
    let near = |(f1, f2): (f64, f64), e1: f64, e2: f64| {
        assert!(
            (f1 - e1).abs() < 0.08 * e1 && (f2 - e2).abs() < 0.08 * e2,
            "{f1} {f2}"
        );
    };
    let place = ["--f1", "700", "--f2", "1700"];
    make(&[&["vowel"], &place[..], &["-o", &vowel]].concat());
    near(medians(&vowel), 700.0, 1700.0);
    make(&[&["vowel", "--klatt"], &place[..], &["-o", &klatt]].concat());
    // Its voice falls off towards high frequencies, where five formants then find one too many.
    assert!((medians(&klatt).0 - 700.0).abs() < 50.0);
    assert_ne!(
        std::fs::read(&vowel).unwrap(),
        std::fs::read(&klatt).unwrap()
    );
    make(&[
        "filter",
        "--move-f1",
        "-200",
        "--move-f2",
        "-10%",
        &vowel,
        "-o",
        &moved,
    ]);
    let (f1, f2) = medians(&moved);
    assert!(f1 < 600.0 && f2 < 1600.0, "{f1} {f2}");

    make(&[
        "filter",
        "--as-praat",
        "--move-f1",
        "-200",
        &vowel,
        "-o",
        &moved,
    ]);
    let f1 = medians(&moved).0;
    assert!(f1 < 600.0, "{f1}");

    // Nothing before the range changes.
    make(&[
        "filter",
        "--move-f1",
        "-200",
        "--from",
        "0.2",
        &vowel,
        "-o",
        &moved,
    ]);
    let (before, after) = (
        std::fs::read(&vowel).unwrap(),
        std::fs::read(&moved).unwrap(),
    );
    assert_eq!(before.len(), after.len());
    let first = before.iter().zip(&after).position(|(a, b)| a != b).unwrap();
    assert!((first - 44) / 2 > 44100 * 18 / 100, "{first}");

    let out = parla(&[&["vowel"], &place[..], &["-o", "-"]].concat());
    assert_eq!(out.stdout, before);
    for wrong in [
        &["filter", &vowel, "-o", &moved][..],
        &["filter", "--move-f1", "much", &vowel, "-o", &moved],
        &["filter", "--move-f1", "-9000", &vowel, "-o", &moved],
        &["filter", "--formant", "1000", &vowel, "-o", &moved],
        &["vowel", "--f1", "-5", "--f2", "1000", "-o", &moved],
        &[
            "vowel", "--f1", "500", "--f2", "1000", "--higher", "9", "-o", &moved,
        ],
    ] {
        let out = parla(wrong);
        assert!(!out.status.success(), "{wrong:?}");
        assert!(stderr(&out).starts_with("parla: "), "{}", stderr(&out));
    }
}

/// Whether a printed number is Praat's, within 0.001 %.
fn same(ours: &str, praat: &str) -> bool {
    let (ours, praat): (f64, f64) = (ours.parse().unwrap(), praat.parse().unwrap());
    (ours - praat).abs() <= 1e-5 * praat.abs()
}

#[test]
fn automatic_ceilings_are_those_of_praat() {
    // Setting 1 of parity/scripts/measure_formant_path.praat has the standard values.
    let file = parity("audio/sentence_female.wav");
    let expected = praat("formant_path", "sentence_female");
    let expected: Vec<_> = expected.split(|line| line[0] == "setting").collect();
    let expected = expected[1];
    let find = |key: &str| expected.iter().find(|line| line[0] == key).unwrap();

    let output = parla(&["ceiling", &file]);
    let rows = table(&output);
    let start = [
        "file",
        "from",
        "to",
        "ceiling",
        "best",
        "stress",
        "stress_f1",
    ];
    assert_eq!(rows[0][..7], start);
    assert_eq!(rows.len(), 1 + 9);
    let (ceilings, stress) = (find("ceilings"), find("stress"));
    let best = &find("stresses")[4];
    for (i, row) in rows[1..].iter().enumerate() {
        assert!(same(row[3], &ceilings[i + 1]) && same(row[5], &stress[i + 1]));
        assert_eq!(row[4] == "1", same(row[3], best), "{row:?}");
    }
    let output = parla(&["ceiling", &file, "--best", "--from", "0.5", "--to", "0.8"]);
    assert_eq!(table(&output).len(), 2);

    let frames = expected.iter().filter(|line| line[0] == "frame");
    let frames: Vec<_> = frames.collect();
    for ceiling in [&["--ceiling", "auto"][..], &["--ceiling-steps", "4"]] {
        let output = parla(&[&["formants", &file], ceiling].concat());
        let rows = table(&output);
        assert_eq!(rows[0].last(), Some(&"ceiling"));
        assert_eq!(rows.len() - 1, frames.len());
        for (row, frame) in rows[1..].iter().zip(&frames) {
            for (ours, praat) in row[2..].iter().zip(&frame[2..]) {
                assert!(same(ours, praat), "{row:?}");
            }
        }
    }
}

#[test]
fn best_ceilings_of_labelled_intervals() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("ceiling");
    std::fs::create_dir_all(&folder).unwrap();
    let grid = r#""ooTextFile" "TextGrid" 0 1.6 <exists> 1
        "IntervalTier" "vowels" 0 1.6 3  0 0.5 "a"  0.5 0.7 " "  0.7 1.6 "e""#;
    std::fs::write(folder.join("voice_low.TextGrid"), grid).unwrap();
    let recording = folder.join("voice_low.wav");
    std::fs::copy(parity(VOICE), &recording).unwrap();
    let recording = recording.to_str().unwrap();
    for method in [
        &["--coefficients", "3,2"][..],
        &["--interval"],
        &[
            "--interval",
            "--constrained",
            "--method",
            "robust",
            "--highest",
            "6000",
        ],
    ] {
        let arguments = [&["ceiling", recording, "--tier", "vowels"], method].concat();
        let output = parla(&arguments);
        assert!(output.status.success(), "{}", stderr(&output));
        let rows = table(&output);
        for label in ["a", "e"] {
            let rows = rows.iter().filter(|r| r[1] == label);
            let stress = |r: &&Vec<&str>| r[6].parse::<f64>().unwrap();
            let best = rows.clone().min_by(|a, b| stress(a).total_cmp(&stress(b)));
            let marked: Vec<_> = rows.filter(|r| r[5] == "1").collect();
            assert_eq!(marked, [best.unwrap()]);
        }
        let output = parla(&[&arguments[..], &["--best", "--format", "json"]].concat());
        let json: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(json[1]["best"].as_f64().unwrap() >= 4500.0);
    }
    for wrong in [
        &["--interval", "--ceiling", "5000"][..],
        &["--highest", "6000"],
        &["--interval", "--method", "split-levinson"],
        &["--ceiling", "20000"],
    ] {
        let output = parla(&[&["ceiling", recording], wrong].concat());
        assert!(!output.status.success() && !stderr(&output).is_empty());
    }
}

/// Praat's numbers as the settings of flags.
fn flags<'a>(names: &[&'a str], values: &[&'a str]) -> Vec<&'a str> {
    let pairs = names
        .iter()
        .zip(values)
        .filter(|(name, _)| !name.is_empty());
    pairs.flat_map(|(name, value)| [*name, *value]).collect()
}

#[test]
fn linear_prediction_is_that_of_praat() {
    let names = [
        "--method",
        "--order",
        "",
        "--window-length",
        "--time-step",
        "--pre-emphasis-from",
        "--tolerance1",
        "--tolerance2",
        "--robust-deviations",
        "--robust-max-iterations",
        "--robust-tolerance",
    ];
    let methods = ["autocorrelation", "covariance", "burg", "marple", "robust"];
    for name in ["voice_low", "short"] {
        let file = parity(&format!("audio/{name}.wav"));
        let expected = praat("lpc", name);
        for part in expected.chunk_by(|_, next| next[0] != "analysis") {
            let mut values: Vec<&str> = part[0][1..].iter().map(String::as_str).collect();
            values[0] = methods[values[0].parse::<usize>().unwrap() - 1];
            let rate: f64 = values[2].parse().unwrap();
            let highest = match rate {
                0.0 => "auto".to_owned(),
                rate => (rate / 2.0).to_string(),
            };
            let mut arguments = vec!["lpc", &file, "--max-frequency", &highest];
            arguments.extend(flags(&names, &values));
            let output = parla(&arguments);
            assert!(output.status.success(), "{}", stderr(&output));
            let rows = table(&output);
            let frames: Vec<_> = part.iter().filter(|line| line[0] == "frame").collect();
            assert_eq!(rows.len() - 1, frames.len(), "{arguments:?}");
            for (row, frame) in rows[1..].iter().zip(frames) {
                let ours = row[2..].iter().filter(|cell| !cell.is_empty());
                assert_eq!(ours.clone().count(), frame.len() - 1);
                let mut pairs = ours.zip(&frame[1..]);
                assert!(pairs.all(|(a, b)| same(a, b)), "{arguments:?}: {row:?}");
            }
        }
    }
}

#[test]
fn slices_and_formant_filters_are_those_of_praat() {
    let name = "voice_low";
    let file = parity(&format!("audio/{name}.wav"));
    // Setting 1, with Burg's method.
    let common = ["lpc", &file, "--time-step", "0.027", "--time"];
    let slices = praat("lpc_slice", name);
    let slices = slices.iter().filter(|l| l[1] == "1" && l[2] == "3");
    let mut compared = 0;
    for line in slices {
        let time = line[3].as_str();
        let show = |more: &[&str]| {
            let output = parla(&[&common[..], &[time], more].concat());
            assert!(output.status.success(), "{}", stderr(&output));
            let rows = table(&output);
            rows[1..]
                .iter()
                .map(|r| r.last().unwrap().to_string())
                .collect::<Vec<_>>()
        };
        let (ours, praat): (Vec<String>, Vec<&String>) = match line[0].as_str() {
            "tract" => (
                show(&["--show", "tract", "--tract-length", &line[4]]),
                line[5..].iter().collect(),
            ),
            // With the standard damping.
            "special" if line[4..7] == ["0.1", "1", "1"] => (
                show(&["--show", "tract", "--tract-length", "auto"]),
                line[8..].iter().collect(),
            ),
            "spectrum" => {
                let arguments = flags(
                    &[
                        "--resolution",
                        "--bandwidth-reduction",
                        "--de-emphasis-from",
                    ],
                    &[&line[4], &line[5], &line[6]],
                );
                let all = show(&[&["--show", "spectrum"], &arguments[..]].concat());
                let some = line[9..].chunks(4);
                some.map(|bin| (all[bin[0].parse::<usize>().unwrap()].clone(), &bin[3]))
                    .unzip()
            }
            _ => continue,
        };
        assert_eq!(ours.len(), praat.len(), "{line:?}");
        assert!(ours.iter().zip(praat).all(|(a, b)| same(a, b)), "{line:?}");
        compared += 1;
    }
    assert!(compared > 15, "{compared}");

    let expected = praat("formant_filter", name);
    let names = [
        "--window-length",
        "--time-step",
        "--first-frequency",
        "--frequency-step",
        "--max-frequency",
        "--relative-bandwidth",
        "--pitch-floor",
        "--pitch-ceiling",
    ];
    let filters = expected.iter().filter(|line| line[0] != "tier").cloned();
    let filters: Vec<_> = filters.collect();
    for part in filters.chunk_by(|_, next| next[0] == "cell") {
        let values: Vec<&str> = part[0][1..9].iter().map(String::as_str).collect();
        let output = parla(&[&["formant-filter", &file], &flags(&names, &values)[..]].concat());
        assert!(output.status.success(), "{}", stderr(&output));
        let rows = table(&output);
        for cell in &part[1..] {
            let [frame, band] = [1, 2].map(|i| cell[i].parse::<usize>().unwrap());
            assert!(same(rows[frame + 1][band + 2], &cell[3]), "{cell:?}");
        }
    }
}

#[test]
fn voice_source_and_more_formant_columns() {
    let name = "voice_low";
    let file = parity(&format!("audio/{name}.wav"));
    let method = parla(&["formants", &file, "--method", "robust", "--levels"]);
    assert_eq!(table(&method)[0][2..5], ["f1", "b1", "l1"]);
    let keep_all = parla(&["formants", &file, "--method", "burg-keep-all"]);
    assert_eq!(table(&keep_all)[0].len(), 22); // up to 10 formants
    let output = parla(&["filter", "--voice-source", &file, "-o", "-"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let samples: Vec<f64> = output.stdout[44..]
        .as_chunks()
        .0
        .iter()
        .map(|&b| i16::from_le_bytes(b) as f64 / 32768.0)
        .collect();
    let sound = parla_core::audio::decode(&std::fs::read(&file).unwrap()).unwrap();
    let settings = parla_core::lpc::LpcSettings::default();
    let resampled = parla_core::lpc::resampled(&sound, &settings).unwrap();
    let lpc = parla_core::lpc::analyse(&sound, &settings).unwrap();
    let source = lpc.filter_inverse(&resampled).unwrap();
    assert_eq!(samples.len(), source.axis.nx);
    for (ours, exact) in samples.iter().zip(&source.channels[0]) {
        assert!((ours - exact).abs() <= 1.0 / 32768.0);
    }
}

/// The intervals of all tiers: start and label.
fn intervals(grid: &str) -> Vec<(f64, String)> {
    let grid = parla_core::textgrid::parse(grid.as_bytes()).unwrap();
    let tiers = grid.tiers.into_iter().flat_map(|tier| match tier {
        parla_core::textgrid::AnnotationTier::Intervals { intervals, .. } => intervals,
        parla_core::textgrid::AnnotationTier::Points { .. } => Vec::new(),
    });
    tiers.map(|i| (i.start, i.text)).collect()
}

#[test]
fn align_gives_the_words_and_phones_of_praat() {
    let file = parity("../web/samples/sentence_woman.wav");
    let text = "They were following the shore of a lake.";
    let grid = parla(&["align", &file, "--text", text]);
    assert!(grid.status.success(), "{}", stderr(&grid));
    let praat = std::fs::read_to_string(parity("expected/align/shore_woman.txt")).unwrap();
    let praat: Vec<(f64, String)> = praat
        .lines()
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .filter(|l| l[0] == "word" || l[0] == "phone")
        .map(|l| (l[1].parse().unwrap(), l[3].to_owned()))
        .collect();
    let ours = intervals(stdout(&grid));
    assert_eq!(ours[0], (0.0, text.to_owned()));
    assert_eq!(ours[1..], praat);

    // The same from the tier of a file, with the silence apart.
    let path = std::env::temp_dir().join(format!("parla-align-{}.TextGrid", std::process::id()));
    let path = path.to_str().unwrap();
    std::fs::write(path, stdout(&grid)).unwrap();
    let again = [
        "align",
        &file,
        "--grid",
        path,
        "--tier",
        "text",
        "--separate-silence",
    ];
    let again = intervals(stdout(&parla(&again)));
    assert_eq!(again.len(), ours.len() + 4);
    assert_eq!(again[1], (0.0, String::new()));
    assert_eq!(again[2].1, "They");
    for (arguments, message) in [
        (&["align", &file][..], "--text"),
        (&["align", &file, "--text", " "], "no text"),
        (
            &["align", &file, "--text", "a", "--language", "Nonesuch"],
            "unknown language",
        ),
        (
            &["align", &file, "--text", "а", "--language", "ru"],
            "ru_dict",
        ),
        (
            &["align", &file, "--grid", path, "--tier", "7"],
            "no tier 7",
        ),
        (&["align", &file, "--grid", path, "--tier", "2"], "slash"),
    ] {
        let output = parla(arguments);
        assert!(!output.status.success());
        assert!(stderr(&output).contains(message), "{}", stderr(&output));
    }
    std::fs::remove_file(path).unwrap();
}

/// The numbers of one kind that Praat gave for a recording, for the first settings in the file: the standard ones.
fn praats(area: &str, name: &str, key: &str) -> Vec<f64> {
    let text = std::fs::read_to_string(parity(&format!("expected/{area}/{name}.txt"))).unwrap();
    let line = text.lines().find(|l| l.split('\t').next() == Some(key));
    let fields = line.unwrap().split('\t').skip(1);
    fields.map(|x| x.parse().unwrap()).collect()
}

fn near(ours: &str, praat: f64) {
    let ours: f64 = ours.parse().unwrap();
    assert!(
        (ours - praat).abs() <= 1e-6 * praat.abs().max(1.0),
        "{ours} {praat}"
    );
}

#[test]
fn pauses_and_speech_are_those_of_praat_and_can_be_saved() {
    let file = parity("audio/sentence_male.wav");
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pauses");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let folder = folder.to_str().unwrap();
    let out = parla(&["pauses", &file, "-o", folder]);
    assert!(out.status.success(), "{}", stderr(&out));
    let rows = table(&out);
    assert_eq!(rows[0][1..], ["start", "end", "text"]);
    let text = std::fs::read_to_string(parity("expected/pauses/sentence_male.txt")).unwrap();
    let praat: Vec<&str> = text
        .lines()
        .skip(1)
        .take_while(|l| l.starts_with("interval"))
        .collect();
    assert_eq!(rows.len() - 1, praat.len());
    for (ours, praat) in rows[1..].iter().zip(praat) {
        let praat: Vec<&str> = praat.split('\t').collect();
        assert_eq!(format!("interval {}", ours[3]), praat[0]);
        near(ours[1], praat[2].parse().unwrap());
        near(ours[2], praat[3].parse().unwrap());
    }
    let grid = std::fs::read_to_string(format!("{folder}/sentence_male.TextGrid")).unwrap();
    assert!(grid.contains("\"silences\"") && grid.contains("\"sounding\""));
    let again = parla(&["pauses", &file, "-o", folder]);
    assert!(!again.status.success());
    assert!(stderr(&again).contains("not replaced"));

    let labels = ["--silent-label", "my-Pause", "--threshold", "-12.5"];
    let out = parla(
        &[
            &["pauses", &file, "--from", "0.5", "--format", "json"],
            &labels[..],
        ]
        .concat(),
    );
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    let intervals = json[0]["intervals"].as_array().unwrap();
    assert!(intervals.iter().any(|i| i["text"] == "my-Pause"));
    assert!(intervals[0]["end"].as_f64().unwrap() > 0.5);

    let out = parla(&["speech", &file]);
    assert!(table(&out)[1..].iter().any(|r| r[3] == "speech"));
}

#[test]
fn more_measurements_are_those_of_praat() {
    let file = parity(VOICE);
    let out = parla(&["measure", &file, "--more", "spectrum,ltas,gne"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let rows = table(&out);
    let column = |name: &str| rows[1][rows[0].iter().position(|&c| c == name).unwrap()];
    let bands = praats("spectral_measures", "voice_low", "bands");
    near(column("band_energy"), bands[6]);
    near(column("band_density"), bands[7]);
    near(column("band_energy_difference"), bands[8]);
    near(column("band_density_difference"), bands[9]);
    let ltas = praats("spectral_measures", "voice_low", "averaging energy");
    near(column("ltas_slope"), ltas[0]);
    near(column("ltas_peak_height"), ltas[2]);
    let trend = praats("spectral_measures", "voice_low", "trend 1 2");
    near(column("ltas_trend_slope"), trend[2]);
    near(column("ltas_trend_offset"), trend[3]);
    near(column("gne"), praats("gne", "voice_low", "gne")[6]);

    let other = [
        "--ltas-low",
        "130-777",
        "--ltas-high",
        "1500-3210",
        "--ltas-averaging",
        "sones",
    ];
    let out = parla(&[&["measure", &file, "--more", "ltas"], &other[..]].concat());
    let rows = table(&out);
    let at = rows[0].iter().position(|&c| c == "ltas_slope").unwrap();
    near(
        rows[1][at],
        praats("spectral_measures", "voice_low", "averaging sones")[1],
    );
    assert!(!rows[0].contains(&"gne"));
    for wrong in [
        ["--more", "all"],
        ["--ltas-low", "1000"],
        ["--gne-step", "x"],
    ] {
        assert!(!parla(&[&["measure", &file], &wrong[..]].concat())
            .status
            .success());
    }
}

#[test]
fn spectrograms_of_hearing_are_those_of_praat() {
    let file = parity(VOICE);
    for (command, key, settings) in [
        ("bark", "Bark", 5),
        ("mel", "Mel", 5),
        ("cochleagram", "Cochleagram", 4),
        ("mfcc", "MFCC", 6),
    ] {
        let out = parla(&[command, &file]);
        assert!(out.status.success(), "{command}: {}", stderr(&out));
        let rows = table(&out);
        let praat = praats("auditory", "voice_low", key);
        assert_eq!(rows.len() - 1, praat[settings] as usize, "{command}");
        near(rows[1][1], praat[settings + 2]);
        let energy = usize::from(command == "mfcc");
        assert_eq!(rows[0].len() - 2 - energy, praat[settings + 1] as usize);
    }
}

#[test]
fn contours_are_changed_as_praat_does() {
    for name in RECORDINGS {
        let file = parity(&format!("audio/{name}.wav"));
        // The first analysis of parity/scripts/measure_pitch_edits.praat has the standard settings.
        let expected = praat("pitch_edits", name);
        let expected = expected.split(|line| line[0] == "analysis").nth(1).unwrap();
        let expected = |number: &str, key: &str| {
            let done = |line: &&Vec<String>| line[0] == "do" && line[1] == number;
            let from = expected.iter().position(|l| done(&l)).unwrap();
            let line = expected[from..].iter().find(|l| l[0] == key).unwrap();
            line[1..].to_vec()
        };
        let raw = ["--method", "raw-ac"];
        for (number, options) in [
            ("0", &[][..]),
            ("11", &["--kill-octave-jumps"]),
            ("12", &["--interpolate"]),
            ("13", &["--smooth", "10"]),
        ] {
            let output = parla(&[&["pitch", &file], &raw[..], options].concat());
            assert!(output.status.success(), "{}", stderr(&output));
            let rows = table(&output);
            let contour = expected(number, "f");
            assert_eq!(rows.len() - 1, contour.len());
            for (row, praat) in rows[1..].iter().zip(&contour) {
                let ours = if row[2].is_empty() { "0" } else { row[2] };
                assert!(
                    same(ours, praat),
                    "{name}, {options:?}: {row:?} but {praat}"
                );
            }
            // The slopes in Hz, of all but the steady tone of "short".
            if name != "short" {
                let output =
                    parla(&[&["measure", &file, "--pitch-method", "raw-ac"], options].concat());
                let rows = table(&output);
                let at = rows[0].iter().position(|&c| c == "pitch_slope_hz").unwrap();
                assert!(same(rows[1][at], &expected(number, "slopes")[0]), "{name}");
            }
        }
        // To a Pitch file and back.
        let written = parla(&[&["pitch", &file, "--format", "praat"], &raw[..]].concat());
        let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
        let path = folder.join(format!("{name}.Pitch"));
        std::fs::write(&path, &written.stdout).unwrap();
        let path = path.to_str().unwrap();
        let columns = |output: &Output| -> Vec<Vec<String>> {
            let rows = table(output).into_iter();
            rows.map(|r| r[1..].iter().map(|&c| c.to_owned()).collect())
                .collect()
        };
        for options in [&[][..], &["--smooth", "5"]] {
            let read = parla(&[&["pitch", path], options].concat());
            let direct = parla(&[&["pitch", &file], &raw[..], options].concat());
            assert_eq!(columns(&read), columns(&direct));
        }
    }
    let file = parity(VOICE);
    for wrong in [
        &["pitch", &file, "--smooth", "-3"][..],
        &["pitch", &file, &file, "--format", "praat"],
        &["pitch", &file, "--format", "praat", "--from", "0.2"],
        &["pitch", &parity("textgrids/large_chronological.TextGrid")],
        &["intensity", &file, "--smooth", "3"],
    ] {
        let output = parla(wrong);
        assert!(
            !output.status.success() && !stderr(&output).is_empty(),
            "{wrong:?}"
        );
    }
}

#[test]
fn edits_and_what_follows() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("edit");
    std::fs::create_dir_all(&folder).unwrap();
    let path = |name: &str| folder.join(name).to_str().unwrap().to_owned();
    let samples = parity("../web/samples/sentence_woman.wav");
    let grid = parity("../web/samples/sentence_woman.TextGrid");
    let (moved, all) = (path("moved.wav"), path("all.wav"));
    let sound = |path: &str| parla_core::audio::decode(&std::fs::read(path).unwrap()).unwrap();
    let edit = |arguments: &[&str]| {
        let output = parla(&[&["edit"], arguments].concat());
        assert!(output.status.success(), "{}", stderr(&output));
        stderr(&output).to_owned()
    };

    // A cut and a paste elsewhere, with the annotation.
    let told = edit(&[
        &samples,
        "cut 0.4 0.6",
        "paste 0.1",
        "--textgrid",
        &grid,
        "-o",
        &moved,
    ]);
    let (before, after) = (sound(&samples), sound(&moved));
    assert_eq!(before.axis.nx, after.axis.nx);
    let rate = before.sample_rate();
    let at = |t: f64| (t * rate).round() as usize;
    assert_eq!(
        after.channels[0][at(0.1)..at(0.3)],
        before.channels[0][at(0.4)..at(0.6)]
    );
    let parse = |path: &str| parla_core::textgrid::parse(&std::fs::read(path).unwrap()).unwrap();
    let labels = parse(&path("moved.TextGrid"));
    assert_eq!(labels.tiers.len(), parse(&grid).tiers.len());
    assert!((labels.xmax - after.axis.xmax).abs() < 1e-4);
    assert!(told.contains("labels removed") || told.is_empty());

    // Everything else, one after the other; each is a step that the app has too.
    let other = parity("audio/stereo_offset.wav");
    let insert = format!("insert 0.2 {other}");
    let (append, prepend) = (format!("append {other} 0.01"), format!("prepend {other}"));
    let (replace, channels) = (
        format!("replace 0.3 0.4 {other}"),
        format!("add-channels {other}"),
    );
    let steps = [
        &insert,
        &append,
        &prepend,
        &replace,
        "keep 0.1 3",
        "copy 0.2 0.3",
        "insert-silence 0.5 0.1",
        "silence 0.7 0.8",
        "reverse 0.7 0.9",
        "reverse",
        "fade-in 0 0.02",
        "fade-out 1.5 2",
        "level 0 1 -3",
        "level 2",
        "multiply 0.5",
        "pass-band 100 5000 100",
        "stop-band 0.2 0.6 1000 2000 100",
        "one-formant 1000 200 intensity",
        "pre-emphasis 50",
        "de-emphasis 0.1 0.5 50 none",
        "reduce-noise -10",
        "subtract-mean",
        "resample 22050",
        "paste 0",
        "lengthen 1.2",
        &channels,
        "channel 1",
        "scale-intensity 65",
        "scale-peak 0.5",
    ];
    edit(&[&[samples.as_str()], &steps[..], &["-o", &all]].concat());
    let result = sound(&all);
    assert_eq!((result.channels.len(), result.sample_rate()), (1, 22_050.0));
    assert!((result.peak() - 0.5).abs() < 1e-4);

    // Cuts at zero crossings.
    edit(&[&samples, "cut 0.4 0.6", "--zero-crossings", "-o", &moved]);
    let cut = sound(&moved);
    let place = before.nearest_zero_crossing(0, 0.4).unwrap();
    let i = after.axis.low_index(place) as usize;
    assert_eq!(cut.channels[0][i], before.channels[0][i]);
    assert_ne!(cut.channels[0][i + 1], before.channels[0][i + 1]);

    for wrong in [
        &["cut 0.4"][..],
        &["cut 0 99"],
        &["paste 0.3"],
        &["insert 0.3 nothing.wav"],
        &["level -3 intensity"],
        &["dance 1 2"],
        &[""],
        &["channel 2"],
    ] {
        let output = parla(&[&["edit", samples.as_str()], wrong, &["-o", &moved]].concat());
        assert!(
            !output.status.success() && !stderr(&output).is_empty(),
            "{wrong:?}"
        );
    }

    // The parts of a tier, each with its annotation.
    let parts = path("parts");
    let output = parla(&["split", "--tier", "words", "--folder", &parts, &samples]);
    assert!(output.status.success(), "{}", stderr(&output));
    let rows = table(&output);
    assert_eq!(rows[0], ["file", "label", "from", "to", "part"]);
    assert!(rows.len() > 3);
    for row in &rows[1..] {
        let (from, to): (f64, f64) = (row[2].parse().unwrap(), row[3].parse().unwrap());
        let (part, expected) = (sound(row[4]), before.part(from, to).unwrap());
        assert_eq!(part.channels, expected.channels);
        let labels = parse(&row[4].replace(".wav", ".TextGrid"));
        assert!((labels.xmax - (to - from)).abs() < 1e-9);
    }
    let one = parla(&[
        "split", "--tier", "words", "--label", rows[1][1], "--folder", &parts, &samples,
    ]);
    assert!(table(&one)[1..].iter().all(|r| r[1] == rows[1][1]));
    assert!(
        !parla(&["split", "--tier", "none", "--folder", &parts, &samples])
            .status
            .success()
    );
}

#[test]
fn one_channel_is_analysed_as_if_it_were_alone() {
    let file = parity("audio/stereo_offset.wav");
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let alone = folder.join("right.wav");
    let alone = alone.to_str().unwrap();
    assert!(parla(&["edit", &file, "channel 2", "-o", alone])
        .status
        .success());
    for command in ["pitch", "formants", "intensity", "harmonicity", "ltas"] {
        // Without the names of the files.
        let numbers = |arguments: &[&str]| -> Vec<Vec<String>> {
            let output = parla(arguments);
            let rows = table(&output).into_iter();
            rows.map(|r| r[1..].iter().map(|&c| c.to_owned()).collect())
                .collect()
        };
        let chosen = numbers(&[command, "--channel", "2", &file]);
        assert!(chosen == numbers(&[command, alone]), "{command}");
        assert!(chosen != numbers(&[command, &file]), "{command}");
    }
    let missing = parla(&["pitch", "--channel", "3", &file]);
    assert!(stderr(&missing).contains("no channel 3"));
}
