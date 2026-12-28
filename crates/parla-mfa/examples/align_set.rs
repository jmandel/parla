//! Aligns the recordings of a test set.   usage: align_set MODEL DICT ITEMS.json SETS SET OUT.csv [--quiet] [--guess] [--unknown]
//! MODEL is the folder of a published model, with DICT in MFA's format; or a packed model, with DICT the packed dictionary.
//! --app: as the web app does it. OUT.csv is what parity/mfa/align_alone.py writes. --quiet: without the noise that MFA adds; --guess: words that the dictionary lacks as eSpeak
//! says them, not as noise; --labels: words as they stand in the text; --unknown: as if it had no word. BEAMS="15 40": other widths of the search.
use parla_core::{audio, resample::resample};
use parla_espeak::{Synthesiser, TextFormat, Voice};
use parla_mfa::{
    features::Noise,
    guess, kaldi,
    lexicon::Lexicon,
    pack,
    search::{BEAMS, WIDE_BEAMS},
    text::Part,
    Aligner,
};
use serde_json::Value;
use std::{fs, io::Write, path::Path, time::Instant};

fn published(folder: &Path, dictionary: &str) -> Aligner {
    let read = |name: &str| fs::read(folder.join(name)).unwrap();
    let phones = String::from_utf8(read("phones.txt")).unwrap();
    let load =
        |name: &str| kaldi::read(&read(name), &read("tree"), &read("lda.mat"), &phones).unwrap();
    let model = load("final.alimdl");
    let lexicon =
        Lexicon::parse(&fs::read_to_string(dictionary).unwrap(), |p| model.phone(p)).unwrap();
    Aligner {
        model,
        lexicon,
        beams: BEAMS.to_vec(),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let app = args.iter().any(|a| a == "--app");
    let option = |name: &str| {
        args.iter().any(|a| a == name) || app && ["--guess", "--labels"].contains(&name)
    };
    let mut aligner = match Path::new(&args[0]).is_dir() {
        true => published(Path::new(&args[0]), &args[1]),
        false => Aligner {
            model: pack::unpack(&fs::read(&args[0]).unwrap()).unwrap(),
            lexicon: pack::unpack_lexicon(&fs::read(&args[1]).unwrap()).unwrap(),
            beams: BEAMS.to_vec(),
        },
    };
    if app {
        aligner.beams = WIDE_BEAMS.to_vec();
    }
    if let Ok(beams) = std::env::var("BEAMS") {
        aligner.beams = beams.split(' ').map(|b| b.parse().unwrap()).collect();
    }
    let items: Value = serde_json::from_str(&fs::read_to_string(&args[2]).unwrap()).unwrap();
    let mut out = fs::File::create(&args[5]).unwrap();
    writeln!(out, "file,speaker,tier,label,start,end").unwrap();
    let mut likelihoods = Vec::new();
    let mut noise = Noise::new();
    let voice = Voice {
        format: TextFormat::TextOnly,
        ..Voice::new("gmw/en-US")
    };
    let mut synthesiser = Synthesiser::new();
    let (start, mut duration, mut failed) = (Instant::now(), 0.0, Vec::new());
    for item in items[&args[4]].as_array().unwrap() {
        if app {
            // Otherwise it goes on, as in one process of MFA.
            noise = Noise::new();
        }
        let field = |name: &str| item[name].as_str().unwrap();
        let sound =
            audio::decode(&fs::read(Path::new(&args[3]).join(field("file"))).unwrap()).unwrap();
        let sound = resample(&sound, 16000.0, 50).unwrap();
        let samples: Vec<f32> = sound.channels[0].iter().map(|&x| x as f32).collect();
        duration += samples.len() as f64 / 16000.0;
        let labels = aligner.labels(field("text"));
        // Each part by itself, as MFA gives them.
        let mut labels: Vec<_> = labels
            .into_iter()
            .flat_map(|l| l.parts)
            .map(|part| {
                let text = match &part {
                    Part::Word(w) | Part::Unknown(w) => w.clone(),
                    Part::Noise => "[bracketed]".into(),
                };
                parla_mfa::text::Label {
                    text,
                    parts: vec![part],
                }
            })
            .collect();
        labels.retain(|l| !l.text.is_empty());
        if option("--labels") {
            labels = aligner.labels(field("text"));
        }
        if option("--unknown") {
            for part in labels.iter_mut().flat_map(|l| &mut l.parts) {
                if let Part::Word(word) = part {
                    *part = Part::Unknown(std::mem::take(word));
                }
            }
        }
        let guess = |word: &str| {
            if !option("--guess") {
                return Vec::new();
            }
            let speech = synthesiser.speak(&voice, word, 175).unwrap();
            guess::pronunciations(&aligner.model, speech.events.iter().map(|e| &e.name[..]))
        };
        match aligner.align(
            &samples,
            &labels,
            (!option("--quiet")).then_some(&mut noise),
            guess,
        ) {
            Err(e) => failed.push(format!("{}: {e}", field("key"))),
            Ok(alignment) => {
                likelihoods.push(alignment.likelihood);
                for (tier, intervals, silence) in [
                    ("words", alignment.words, "<eps>"),
                    ("phones", alignment.phones, "sil"),
                ] {
                    for i in intervals {
                        let label = if i.text.is_empty() {
                            silence.into()
                        } else {
                            i.text.replace('"', "\"\"")
                        };
                        writeln!(
                            out,
                            "{},{},{tier},\"{label}\",{:.4},{:.4}",
                            field("key"),
                            field("speaker"),
                            i.start,
                            i.end
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
    likelihoods.sort_by(f64::total_cmp);
    let part = |p: f64| {
        likelihoods
            .get((likelihoods.len() as f64 * p) as usize)
            .copied()
            .unwrap_or(f64::NAN)
    };
    println!(
        "likelihood of a frame, 1%, 10%, 50%, 90%, 99%: {:.1} {:.1} {:.1} {:.1} {:.1}",
        part(0.01),
        part(0.1),
        part(0.5),
        part(0.9),
        part(0.99)
    );
    println!(
        "{duration:.0} s of sound in {:.2} s; failed: {failed:?}",
        start.elapsed().as_secs_f64()
    );
}
