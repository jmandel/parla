//! Reads objects that Praat saved as short text files, to use its own analyses as input.
#![allow(dead_code)]
use parla_core::{
    formant::{Formant, FormantFrame, FormantPoint},
    pitch::{Candidate, Pitch, PitchFrame},
    pulses::Pulses,
    tier::{Tier, TierPoint},
    Sampled,
};

/// The numbers in a file, after its header.
fn numbers(file: &str, class: &str) -> impl Iterator<Item = f64> {
    let text = String::from_utf8(crate::common::read(&format!("expected/{file}"))).unwrap();
    let (header, body) = text.split_once("\n\n").unwrap();
    assert!(header.contains(class), "{file} is not a {class}");
    body.lines()
        .map(|l| l.parse().unwrap())
        .collect::<Vec<f64>>()
        .into_iter()
}

pub fn pitch(file: &str) -> Pitch {
    let mut n = numbers(file, "Pitch 1");
    let mut next = || n.next().unwrap();
    let axis = Sampled {
        xmin: next(),
        xmax: next(),
        nx: next() as usize,
        dx: next(),
        x1: next(),
    };
    let ceiling = next();
    let max_candidates = next() as usize;
    let frames = (0..axis.nx)
        .map(|_| PitchFrame {
            intensity: next(),
            candidates: (0..next() as usize)
                .map(|_| Candidate {
                    frequency: next(),
                    strength: next(),
                })
                .collect(),
        })
        .collect();
    Pitch {
        axis,
        ceiling,
        max_candidates,
        frames,
    }
}

pub fn pulses(file: &str) -> Pulses {
    let mut n = numbers(file, "PointProcess");
    let (xmin, xmax) = (n.next().unwrap(), n.next().unwrap());
    let count = n.next().unwrap() as usize;
    let times: Vec<f64> = n.collect();
    assert_eq!(times.len(), count);
    Pulses { xmin, xmax, times }
}

pub fn tier(file: &str) -> Tier {
    let mut n = numbers(file, "Tier");
    let (xmin, xmax) = (n.next().unwrap(), n.next().unwrap());
    let count = n.next().unwrap() as usize;
    let rest: Vec<f64> = n.collect();
    assert_eq!(rest.len(), 2 * count);
    let points = rest
        .chunks(2)
        .map(|p| TierPoint {
            time: p[0],
            value: p[1],
        })
        .collect();
    Tier { xmin, xmax, points }
}

pub fn formant(file: &str) -> Formant {
    let mut n = numbers(file, "Formant 2");
    let mut next = || n.next().unwrap();
    let axis = Sampled {
        xmin: next(),
        xmax: next(),
        nx: next() as usize,
        dx: next(),
        x1: next(),
    };
    let _max_formants = next();
    let frames = (0..axis.nx)
        .map(|_| FormantFrame {
            intensity: next(),
            formants: (0..next() as usize)
                .map(|_| FormantPoint {
                    frequency: next(),
                    bandwidth: next(),
                })
                .collect(),
        })
        .collect();
    Formant { axis, frames }
}
