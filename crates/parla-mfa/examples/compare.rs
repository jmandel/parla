//! Step by step against the real MFA.   usage: compare MODELDIR DICT [--quiet] DUMPS...
//! MODELDIR is that of a published model; DUMPS are folders of parity/mfa/dump_reference.py; run where the paths in these are valid.
//! For each, the largest difference of coefficients and features, the difference of the likelihood, and what share of the boundaries
//! is identical. --quiet: without the noise that MFA adds, for dumps made with `--dither 0`.
use parla_core::{audio, resample::resample};
use parla_mfa::{features, graph::Graph, kaldi, lexicon::*, model::*, search::*};
use serde_json::Value;
use std::{fs, path::Path as File};

/// A matrix that numpy saved.
fn npy(path: &File) -> (usize, Vec<f32>) {
    let bytes = fs::read(path).unwrap();
    let n = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
    let header = String::from_utf8_lossy(&bytes[10..10 + n]).into_owned();
    let shape = header
        .split("'shape': (")
        .nth(1)
        .unwrap()
        .split(')')
        .next()
        .unwrap();
    let columns = shape.split(',').nth(1).unwrap().trim().parse().unwrap();
    let data = bytes[10 + n..].as_chunks().0;
    (
        columns,
        data.iter().map(|&b| f32::from_le_bytes(b)).collect(),
    )
}

fn worst(ours: &Matrix, theirs: &File) -> f32 {
    let (columns, data) = npy(theirs);
    assert_eq!(
        (columns, data.len()),
        (ours.columns, ours.data.len()),
        "{}",
        theirs.display()
    );
    ours.data
        .iter()
        .zip(&data)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let folder = File::new(&args[0]);
    let read = |name: &str| fs::read(folder.join(name)).unwrap();
    let phones = String::from_utf8(read("phones.txt")).unwrap();
    let model = kaldi::read(
        &read("final.alimdl"),
        &read("tree"),
        &read("lda.mat"),
        &phones,
    )
    .unwrap();
    let lexicon =
        Lexicon::parse(&fs::read_to_string(&args[1]).unwrap(), |p| model.phone(p)).unwrap();
    let (silence, unknown) = (model.phone("sil").unwrap(), model.phone("spn").unwrap());
    let quiet = args.iter().any(|a| a == "--quiet");
    let (mut all, mut same) = (0, 0);
    for dump in args[2..].iter().filter(|a| *a != "--quiet").map(File::new) {
        let info: Value =
            serde_json::from_str(&fs::read_to_string(dump.join("alignment.json")).unwrap())
                .unwrap();
        let sound = audio::decode(&fs::read(info["wav"].as_str().unwrap()).unwrap()).unwrap();
        let sound = resample(&sound, 16000.0, 50).unwrap();
        let samples: Vec<f32> = sound.channels[0].iter().map(|&x| x as f32).collect();
        let mut mfcc = features::mfcc(&samples, (!quiet).then_some(&mut features::Noise::new()));
        let coefficients = worst(&mfcc, &dump.join("mfcc.npy"));
        features::normalise(&mut mfcc);
        let heard = features::transform(&mfcc, &model.lda);
        let words = info["normalized_text"]
            .as_str()
            .unwrap()
            .split(' ')
            .map(|w| match lexicon.pronunciations(w) {
                known if !known.is_empty() => known,
                _ => vec![Pronunciation::new(vec![unknown])],
            });
        let graph = Graph::new(&model, &words.collect::<Vec<_>>(), silence).unwrap();
        let path = BEAMS
            .iter()
            .find_map(|&beam| best_path(&model, &graph, &heard, beam))
            .unwrap();
        let theirs = &info["pass_1"];
        let phones = theirs["words"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|w| w["phones"].as_array().unwrap());
        let phones: Vec<(&str, usize)> = phones
            .map(|p| {
                (
                    p[0].as_str().unwrap(),
                    (p[1].as_f64().unwrap() * 100.0).round() as usize,
                )
            })
            .collect();
        let name = |p: u32| &model.phones[graph.phones[p as usize].phone as usize][..];
        let ours: Vec<(&str, usize)> = path.phones.iter().map(|&(t, p)| (name(p), t)).collect();
        let equal = ours.iter().zip(&phones).filter(|(a, b)| a == b).count();
        (all, same) = (all + phones.len(), same + equal);
        println!(
            "{}: coefficients {coefficients:.0e}, features {:.0e}, likelihood {:+.4}, {equal} of {} phones with their starts",
            dump.file_name().unwrap().display(),
            worst(&heard, &dump.join("feats.npy")),
            path.likelihood - theirs["likelihood"].as_f64().unwrap(),
            phones.len(),
        );
    }
    println!("{same} of {all} equal");
}
