//! Audapter's method against the original C++ code: `parity/audapter`.
mod common;
use common::{read, Check};
use parla_core::{
    formant::{analyse, AudapterSettings, Formant, FormantSettings, Past},
    Sound,
};

fn recording(name: &str) -> Sound {
    let bytes = read(&format!("audapter/{name}.wav"));
    let samples = bytes[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&b| i16::from_le_bytes(b) as f64 / 32768.0)
        .collect();
    Sound::new(12000.0, vec![samples])
}

fn settings(name: &str, own: AudapterSettings) -> FormantSettings {
    FormantSettings {
        ceiling: if name == "man" { 5000.0 } else { 5500.0 },
        audapter: Some(own),
        ..Default::default()
    }
}

fn formants(name: &str, own: AudapterSettings) -> Formant {
    analyse(&recording(name), &settings(name, own)).unwrap()
}

#[test]
fn as_the_original() {
    let standard = AudapterSettings::default;
    let order = |n| AudapterSettings {
        order: Some(n),
        ..standard()
    };
    let no_liftering = AudapterSettings {
        liftering: false,
        ..standard()
    };
    let mut frequency = Check::new("frequency, relative", 1e-6);
    for (name, variant, own) in [
        ("woman", "standard", standard()),
        ("woman", "order_13", order(13)),
        ("woman", "no_liftering", no_liftering),
        ("man", "standard", standard()),
        ("man", "order_17", order(17)),
    ] {
        let ours = formants(name, own);
        let text = String::from_utf8(read(&format!("audapter/{name}_{variant}.txt"))).unwrap();
        assert_eq!(text.lines().count(), ours.frames.len());
        let mut voiced = 0;
        for (i, line) in text.lines().enumerate() {
            let numbers: Vec<f64> = line.split(' ').map(|x| x.parse().unwrap()).collect();
            assert!((numbers[0] - ours.axis.x(i)).abs() < 1e-9);
            let found = &ours.frames[i].formants;
            assert_eq!(found.len(), if numbers.len() > 1 { 4 } else { 0 }, "{line}");
            for (k, f) in found.iter().enumerate() {
                let place = || format!("{name} {variant}, {} s, F{}", numbers[0], k + 1);
                frequency.relative(f.frequency, numbers[5 + k], place);
            }
            voiced += !found.is_empty() as usize;
        }
        assert!(voiced > 300);
    }
    frequency.finish();
}

#[test]
fn the_search_over_snapshots_differs_only_where_there_is_a_choice() {
    let with = |past, order| {
        let own = AudapterSettings {
            past,
            order: Some(order),
            ..Default::default()
        };
        formants("woman", own)
    };
    // Snapshots in which F1 or F2 is more than 20 % away.
    let differ = |past, order| {
        let (a, b) = (with(past, order), with(Past::Average, order));
        let frames = a.frames.iter().zip(&b.frames);
        let far = |(a, b): (&_, &_)| {
            let (a, b): (&parla_core::formant::FormantFrame, _) = (a, b);
            let b: &parla_core::formant::FormantFrame = b;
            let mut pairs = a.formants.iter().zip(&b.formants).take(2);
            pairs.any(|(a, b)| (a.frequency / b.frequency - 1.0).abs() > 0.2)
        };
        frames.filter(|&f| far(f)).count()
    };
    let (few, many) = (differ(Past::Nothing, 11), differ(Past::Nothing, 15));
    assert!(few * 10 < many, "{few} {many}");
    assert!(differ(Past::Viterbi, 15) < many);
}

#[test]
fn refuses_what_it_cannot_do() {
    let own = |order| AudapterSettings {
        order: Some(order),
        ..Default::default()
    };
    for order in [7, 21] {
        assert!(analyse(&recording("woman"), &settings("woman", own(order))).is_err());
    }
    let short = Sound::new(12000.0, vec![vec![0.1; 200]]);
    assert!(analyse(&short, &settings("woman", own(11))).is_err());
    let silence = Sound::new(44100.0, vec![vec![0.0; 44100]]);
    let nothing = analyse(&silence, &settings("woman", own(11))).unwrap();
    assert!(nothing.frames.iter().all(|f| f.formants.is_empty()));
}
