//! Against the real MFA and against the web app. These need MFA's model, which is not in git: PARLA_MFA_MODEL is a folder with the files of
//! english_us_arpa.zip and with english_us_arpa.dict (web/scripts/build-mfa.sh fetches both). Without it they only say so.
use parla_core::{audio, resample::resample, Sound};
use parla_espeak::{Synthesiser, TextFormat, Voice};
use parla_mfa::{
    features::Noise, guess, kaldi, lexicon::Lexicon, pack, search, Aligner, Alignment,
};
use std::{fmt::Write, fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn published() -> Option<Aligner> {
    let Ok(folder) = std::env::var("PARLA_MFA_MODEL") else {
        println!("not compared: PARLA_MFA_MODEL is not set");
        return None;
    };
    let read = |name: &str| fs::read(PathBuf::from(&folder).join(name)).unwrap();
    let text = |name: &str| String::from_utf8(read(name)).unwrap();
    let model = kaldi::read(
        &read("final.alimdl"),
        &read("tree"),
        &read("lda.mat"),
        &text("phones.txt"),
    )
    .unwrap();
    let lexicon = Lexicon::parse(&text("english_us_arpa.dict"), |p| model.phone(p)).unwrap();
    Some(Aligner {
        model,
        lexicon,
        beams: search::BEAMS.to_vec(),
    })
}

/// As the app has it.
fn packed(from: &Aligner) -> Aligner {
    Aligner {
        model: pack::unpack(&pack::pack(&from.model, pack::Steps::STANDARD)).unwrap(),
        lexicon: pack::unpack_lexicon(&pack::pack_lexicon(&from.lexicon)).unwrap(),
        beams: search::WIDE_BEAMS.to_vec(),
    }
}

/// Of a part of a recording; `to` 0 stands for its end. The result is in the time of the recording.
fn align(
    aligner: &Aligner,
    recording: &str,
    from: f64,
    to: f64,
    text: &str,
) -> Result<Alignment, String> {
    let sound = audio::decode(&fs::read(root().join(recording)).unwrap()).unwrap();
    let to = if to == 0.0 { sound.axis.xmax } else { to };
    let part = sound.part(from, to).unwrap();
    let mixed = (0..part.axis.nx).map(|i| part.mono(i)).collect();
    let sound = resample(
        &Sound {
            axis: part.axis,
            channels: vec![mixed],
        },
        16000.0,
        50,
    )
    .unwrap();
    let samples: Vec<f32> = sound.channels[0].iter().map(|&s| s as f32).collect();
    let mut synthesiser = Synthesiser::new();
    let voice = Voice {
        format: TextFormat::TextOnly,
        ..Voice::new("gmw/en-US")
    };
    let guess = |word: &str| {
        let speech = synthesiser.speak(&voice, word, 175).unwrap();
        guess::pronunciations(&aligner.model, speech.events.iter().map(|e| &e.name[..]))
    };
    let alignment = aligner.align(
        &samples,
        &aligner.labels(text),
        Some(&mut Noise::new()),
        guess,
    )?;
    Ok(alignment.between(from, to))
}

#[test]
fn words_and_phones_are_those_of_mfa() {
    let Some(aligner) = published() else { return };
    let expected = fs::read_to_string(root().join("parity/mfa/expected/mfa.txt")).unwrap();
    let mut compared = 0;
    for part in expected.split("recording\t").skip(1) {
        let (head, rest) = part.split_once('\n').unwrap();
        let (name, text) = head.split_once('\t').unwrap();
        let folder = if name.starts_with("sentence") {
            ""
        } else {
            "batch/"
        };
        let ours = align(
            &aligner,
            &format!("web/samples/{folder}{name}.wav"),
            0.0,
            0.0,
            text,
        )
        .unwrap();
        let ms = |t: f64| (t * 1000.0).round();
        let phones: Vec<String> = ours
            .phones
            .iter()
            .map(|p| {
                format!(
                    "phone\t{}\t{}",
                    if p.text.is_empty() { "sil" } else { &p.text },
                    ms(p.start)
                )
            })
            .collect();
        let theirs: Vec<&str> = rest.lines().filter(|l| l.starts_with("phone")).collect();
        assert_eq!(phones, theirs, "{name}");
        let words: Vec<f64> = ours.words.iter().map(|w| ms(w.start)).collect();
        let theirs: Vec<f64> = rest
            .lines()
            .filter(|l| l.starts_with("word"))
            .map(|l| l.rsplit('\t').next().unwrap().parse().unwrap())
            .collect();
        assert_eq!(words, theirs, "{name}");
        compared += phones.len();
    }
    assert!(compared >= 190, "{compared}");
}

/// Of the packed model for the cases of parity/mfa/cases.tsv, with all digits of the likelihood, in which everything is that was
/// computed. web/src/engine/mfa/mfa.test.ts compares the same file with what WebAssembly gives. PARLA_WRITE=1 writes it.
#[test]
fn the_packed_model_gives_the_same_bits_everywhere() {
    let Some(aligner) = published().map(|a| packed(&a)) else {
        return;
    };
    let mut report = String::new();
    for line in fs::read_to_string(root().join("parity/mfa/cases.tsv"))
        .unwrap()
        .lines()
        .skip(1)
    {
        let fields: Vec<&str> = line.split('\t').collect();
        let [name, recording, from, to, text] = fields[..] else {
            panic!("{line}")
        };
        writeln!(report, "case\t{name}").unwrap();
        match align(
            &aligner,
            recording,
            from.parse().unwrap(),
            to.parse().unwrap(),
            text,
        ) {
            Err(message) => writeln!(report, "error\t{message}").unwrap(),
            Ok(a) => {
                writeln!(report, "likelihood\t{}", a.likelihood).unwrap();
                for (kind, tier) in [
                    ("word", &a.words),
                    ("phone", &a.phones),
                    ("unknown", &a.unknown),
                ] {
                    for i in tier {
                        writeln!(report, "{kind}\t{}\t{}\t{}", i.start, i.end, i.text).unwrap();
                    }
                }
            }
        }
    }
    let path = root().join("parity/mfa/expected/packed.txt");
    if std::env::var_os("PARLA_WRITE").is_some() {
        fs::write(&path, &report).unwrap();
    }
    assert!(report == fs::read_to_string(&path).unwrap(), "{report}");
}

#[test]
fn nothing_depends_on_what_was_aligned_before() {
    let Some(aligner) = published().map(|a| packed(&a)) else {
        return;
    };
    let man = || {
        align(
            &aligner,
            "web/samples/sentence_man.wav",
            0.0,
            0.0,
            "They were following the shore of a lake.",
        )
        .unwrap()
    };
    let first = man();
    align(
        &aligner,
        "web/samples/batch/clb_land.wav",
        0.0,
        0.0,
        "Do you know any good land around here.",
    )
    .unwrap();
    assert_eq!(man(), first);
}

/// Whatever comes, there is an answer: intervals that fill the time, or a reason.
#[test]
fn odd_recordings_and_texts() {
    let Some(aligner) = published().map(|a| packed(&a)) else {
        return;
    };
    let hum = |n: usize, loud: f32| -> Vec<f32> {
        (0..n).map(|i| loud * (i as f32 * 0.05).sin()).collect()
    };
    let mut state = 1u32;
    let mut random = || {
        state = state.wrapping_mul(1103515245).wrapping_add(12345);
        (state >> 16) as f32 / 32768.0 - 1.0
    };
    let hiss: Vec<f32> = (0..16000).map(|_| random()).collect();
    let mut half_silent = hum(16000, 0.5);
    half_silent[4000..].fill(0.0);
    let sounds = [
        ("nothing", Vec::new()),
        ("one sample", vec![0.5]),
        ("one frame", hum(100, 0.5)),
        ("30 ms", hum(480, 0.5)),
        ("half a second", hum(8000, 0.5)),
        (
            "all clipped",
            hum(16000, 1e6).iter().map(|s| s.clamp(-1.0, 1.0)).collect(),
        ),
        ("far too loud", hum(16000, 1e30)),
        ("very quiet", hum(16000, 1e-9)),
        ("constant", vec![0.25; 16000]),
        ("hiss", hiss),
        ("half silent", half_silent),
        ("silent", vec![0.0; 16000]),
        ("not a number", vec![f32::NAN; 16000]),
    ];
    let long = "one two three four five six seven eight nine ten eleven twelve";
    let texts = [
        "",
        " ",
        "...",
        "a",
        "Hello, world!",
        "[laughs]",
        "[laughs",
        "-",
        "\0",
        "😀 тест",
        "zzzzxqw'''--'s",
        "'",
        "İ",
        long,
    ];
    for (name, samples) in &sounds {
        for text in texts {
            let labels = aligner.labels(text);
            let answer = aligner.align(samples, &labels, Some(&mut Noise::new()), |_| Vec::new());
            let expect_error = labels.is_empty()
                || ["nothing", "one sample", "silent", "not a number"].contains(name);
            match answer {
                Err(message) => assert!(message.ends_with('.'), "{name}, {text:?}: {message}"),
                Ok(a) => {
                    assert!(!expect_error, "{name}, {text:?}");
                    let duration = samples.len() as f64 / 16000.0;
                    for tier in [&a.words, &a.phones] {
                        assert_eq!(
                            (tier[0].start, tier[tier.len() - 1].end),
                            (0.0, duration),
                            "{name}, {text:?}"
                        );
                        assert!(
                            tier.windows(2).all(|p| p[0].end == p[1].start),
                            "{name}, {text:?}"
                        );
                        assert!(
                            tier.iter().all(|i| i.start < i.end),
                            "{name}, {text:?}: {tier:?}"
                        );
                    }
                    let words: Vec<&str> = a
                        .words
                        .iter()
                        .map(|w| &w.text[..])
                        .filter(|w| !w.is_empty())
                        .collect();
                    assert_eq!(
                        words,
                        labels.iter().map(|l| &l.text[..]).collect::<Vec<_>>()
                    );
                    assert!(a.likelihood.is_finite());
                }
            }
        }
    }
}
