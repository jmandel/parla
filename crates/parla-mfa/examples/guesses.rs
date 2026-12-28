//! How often eSpeak's pronunciation is one of the dictionary's.   usage: guesses MODEL DICTIONARY [every Nth word]
//! Prints each word with the dictionary's pronunciations and the guess, then the shares.
use parla_espeak::{Synthesiser, TextFormat, Voice};
use parla_mfa::{guess, pack};
use std::fs;

fn distance(a: &[u8], b: &[u8]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let best = (corner + usize::from(x != y))
                .min(row[j] + 1)
                .min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], best);
        }
    }
    row[b.len()]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let model = pack::unpack(&fs::read(&args[0]).unwrap()).unwrap();
    let lexicon = pack::unpack_lexicon(&fs::read(&args[1]).unwrap()).unwrap();
    let every = args.get(2).map_or(50, |n| n.parse().unwrap());
    // Without stress: the first vowel of each kind stands for all.
    let plain = |p: &[u8]| -> Vec<u8> {
        p.iter()
            .map(|&i| {
                model
                    .phone(&format!(
                        "{}0",
                        model.phones[i as usize].trim_end_matches(char::is_numeric)
                    ))
                    .unwrap_or(i)
            })
            .collect()
    };
    let spell = |p: &[u8]| {
        p.iter()
            .map(|&i| &model.phones[i as usize][..])
            .collect::<Vec<_>>()
            .join(" ")
    };
    let voice = Voice {
        format: TextFormat::TextOnly,
        ..Voice::new("gmw/en-US")
    };
    let mut synthesiser = Synthesiser::new();
    let (mut words, mut right, mut wrong_phones, mut phones) = (0, 0, 0, 0);
    for (word, known) in lexicon
        .iter()
        .filter(|w| w.0.chars().all(|c| c.is_alphabetic()))
        .step_by(every)
    {
        let speech = synthesiser.speak(&voice, word, 175).unwrap();
        let guesses = guess::pronunciations(&model, speech.events.iter().map(|e| &e.name[..]));
        let pairs = guesses
            .iter()
            .flat_map(|g| known.iter().map(|k| (plain(g), plain(&k.phones))));
        let (errors, length, guess) = pairs
            .map(|(g, k)| (distance(&g, &k), k.len(), g))
            .min()
            .unwrap_or_default();
        words += 1;
        right += usize::from(errors == 0);
        wrong_phones += errors;
        phones += length;
        println!(
            "{word}\t{}\t{}\t{errors}",
            known
                .iter()
                .map(|k| spell(&plain(&k.phones)))
                .collect::<Vec<_>>()
                .join(" | "),
            spell(&guess)
        );
    }
    eprintln!(
        "{words} words: {:.1}% right without regard to stress; {:.1}% of the phones wrong",
        100.0 * right as f64 / words as f64,
        100.0 * wrong_phones as f64 / phones as f64
    );
}
