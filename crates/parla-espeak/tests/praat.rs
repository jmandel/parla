//! What eSpeak NG gives here and in Praat, and how the whole alignment compares: parity/scripts/measure_speech.praat
//! and measure_align.praat.
use parla_core::{
    align::{align, Recording, Reference},
    audio,
};
use parla_espeak::{languages, variants, Synthesiser, TextFormat, Voice};
use std::{env, fs, path::PathBuf};

fn parity(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../parity")
        .join(path)
}

/// With other cases and Praat's answers to them, if the variable PARLA_SPEECH_CASES names a folder with both.
fn cases() -> (String, String) {
    let read = |path: PathBuf| fs::read_to_string(path).unwrap();
    match env::var_os("PARLA_SPEECH_CASES").map(PathBuf::from) {
        Some(folder) => (
            read(folder.join("speech_cases.tsv")),
            read(folder.join("speech.txt")),
        ),
        None => (
            read(parity("scripts/speech_cases.tsv")),
            read(parity("expected/speech/speech.txt")),
        ),
    }
}

#[test]
fn speaks_as_in_praat() {
    let (cases, expected) = cases();
    let expected: Vec<Vec<&str>> = expected
        .split("case ")
        .skip(1)
        .map(|case| case.lines().collect())
        .collect();
    let cases: Vec<Vec<&str>> = cases
        .lines()
        .skip(1)
        .map(|line| line.split('\t').collect())
        .collect();
    assert_eq!(cases.len(), expected.len());
    assert!(!cases.is_empty());
    let (languages, variants) = (languages(), variants());
    let code = |choices: &[parla_espeak::Choice], name: &str| {
        let choice = choices.iter().find(|c| c.name == name);
        choice.unwrap_or_else(|| panic!("no {name}")).code.clone()
    };
    // One after the other, as in Praat.
    let mut synthesiser = Synthesiser::new();
    let mut wrong = Vec::new();
    for (number, (case, expected)) in cases.iter().zip(&expected).enumerate() {
        let setting = |i: usize| case[i].parse::<f64>().unwrap();
        let voice = Voice {
            language: code(&languages, case[0]),
            variant: code(&variants, case[1]),
            format: match case[2] {
                "text only" => TextFormat::TextOnly,
                "phoneme codes only" => TextFormat::PhonemeCodes,
                _ => TextFormat::Tagged,
            },
            word_gap: setting(3),
            pitch: setting(4),
            pitch_range: setting(5),
            ipa: case[7] == "IPA",
            // For breathy voices, the second in which Praat ran; the committed cases have none.
            seed: env::var("PARLA_SPEECH_SEED").map_or(0, |s| s.parse().unwrap()),
        };
        let text = case[8].replace("\\n", "\n");
        let speech = match synthesiser.speak(&voice, &text, setting(6) as i32) {
            Ok(speech) => speech,
            Err(e) => panic!("case {}: {e}", number + 1),
        };
        assert_eq!(speech.sample_rate, 22050.0);
        let sum: i64 = speech.samples.iter().map(|&x| x as i64).sum();
        let weighted: i64 = speech
            .samples
            .iter()
            .zip(1i64..)
            .map(|(&x, i)| x as i64 * (i % 8191))
            .sum();
        let mut lines = vec![format!(
            "{} {} {sum} {weighted}",
            number + 1,
            speech.samples.len()
        )];
        let same_sound = lines[0] == expected[0];
        for e in &speech.events {
            lines.push(format!(
                "e {} {} {} {}",
                e.kind.number(),
                e.text_position,
                e.milliseconds,
                e.name
            ));
        }
        let reference = Reference::new(&speech, &text, 22050.0).unwrap();
        for (tier, name) in reference.tiers.iter().zip(1..).skip(1) {
            for i in &tier.intervals {
                let label = if name > 2 { &i.text[..] } else { "" };
                lines.push(format!("t {name} {} {}", i.end, label.replace('\n', "\\n")));
            }
        }
        // The number of the sample of an event is not used.
        let expected: Vec<String> = expected
            .iter()
            .map(|line| {
                let mut words: Vec<&str> = line.splitn(6, ' ').collect();
                if words[0] == "e" {
                    words.remove(4);
                }
                words.join(" ")
            })
            .collect();
        if lines != expected {
            let first = lines.iter().zip(&expected).find(|(a, b)| a != b);
            wrong.push(format!(
                "case {} {} {}: same sound: {same_sound}; {first:?}",
                number + 1,
                case[0],
                case[1]
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
}

/// Cases that Praat aligned one after the other: `measure_align_sequence.praat`. With other folders of cases
/// (cases.tsv) and answers (sequence.txt), separated by colons, in the variable PARLA_ALIGN_CASES.
#[test]
fn aligns_as_praat_one_after_the_other() {
    let read = |path: PathBuf| fs::read_to_string(path).unwrap();
    let sets: Vec<(String, String)> = match env::var("PARLA_ALIGN_CASES") {
        Ok(folders) => folders
            .split(':')
            .map(|f| {
                (
                    PathBuf::from(f).join("cases.tsv"),
                    PathBuf::from(f).join("sequence.txt"),
                )
            })
            .map(|(cases, answers)| (read(cases), read(answers)))
            .collect(),
        Err(_) => vec![(
            read(parity("scripts/align_cases.tsv")),
            read(parity("expected/align_sequence/sequence.txt")),
        )],
    };
    let (mut compared, mut refused, mut several, mut worst) = (0, 0, 0, 0f64);
    let mut wrong = Vec::new();
    for (cases, answers) in sets {
        let mut synthesiser = Synthesiser::new();
        for answer in answers.split("case\t").skip(1) {
            let mut lines = answer.lines();
            let head: Vec<&str> = lines.next().unwrap().split('\t').collect();
            let start = format!("{}\t", head[0]);
            let case = cases.lines().find(|l| l.starts_with(&start)).unwrap();
            let case: Vec<&str> = case.split('\t').collect();
            let sound = audio::decode(&fs::read(parity("..").join(case[1])).unwrap()).unwrap();
            let (from, to): (f64, f64) = (head[1].parse().unwrap(), head[2].parse().unwrap());
            let language = languages().into_iter().find(|l| l.name == case[4]).unwrap();
            let voice = Voice::new(&language.code);
            let text = case[5].replace("\\n", "\n");
            let mut tries = 0;
            let ours = Recording::new(&sound, from, to).and_then(|recording| {
                align(&recording, &text, |text, rate| {
                    tries += 1;
                    synthesiser.speak(&voice, text, rate)
                })
            });
            several += (tries > 1) as usize;
            let ours = match ours {
                Ok(ours) => ours,
                Err(e) => {
                    // Praat synthesises only after it has looked at the sound.
                    refused += 1;
                    if head[3] != "1" {
                        wrong.push(format!("{}: {e} {case:?}", head[0]));
                    }
                    continue;
                }
            };
            if head[3] == "1" {
                wrong.push(format!("{}: Praat refuses {case:?}", head[0]));
                continue;
            }
            for (tier, ours) in [("2", ours.words), ("3", ours.phones)] {
                let praat: Vec<(f64, &str)> = answer
                    .lines()
                    .skip(1)
                    .map(|l| l.splitn(3, '\t').collect::<Vec<_>>())
                    .filter(|l| l[0] == tier)
                    .map(|l| (l[1].parse().unwrap(), l[2]))
                    .filter(|&(end, _)| end > from && end <= to)
                    .collect();
                let same = praat.len() == ours.len()
                    && praat
                        .iter()
                        .zip(&ours)
                        .all(|((_, label), ours)| *label == ours.text.replace('\n', "\\n"));
                if !same {
                    wrong.push(format!("{}: {praat:?} {ours:?} {case:?}", head[0]));
                    break;
                }
                let largest = praat
                    .iter()
                    .zip(&ours)
                    .map(|((end, _), ours)| (end - ours.end).abs())
                    .fold(0.0, f64::max);
                worst = worst.max(largest);
                compared += ours.len();
                if largest > 1e-9 {
                    wrong.push(format!(
                        "{}: {largest} s {praat:?} {ours:?} {case:?}",
                        head[0]
                    ));
                    break;
                }
            }
        }
    }
    println!(
        "{compared} times compared, largest difference {worst:.2e} s; {refused} cases refused, {several} with more than one try"
    );
    assert!(compared > 0);
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
