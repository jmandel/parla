//! Vowels by Klatt's synthesis.
mod common;

use common::{expected, Check, Sounds};
use parla_core::{
    formant_grid::{move_formants, FormantGrid},
    klatt::{synthesise, vowel, KlattVowelSettings},
    tier::{add_point, Tier},
};

#[test]
fn vowels_and_moving_formants() {
    let mut sounds = Sounds::new();
    let mut settings = KlattVowelSettings::default();
    let mut first = true;
    let mut pitch = Tier::new(0.0, 0.6);
    for (time, value) in [(0.0, 150.0), (0.4, 95.0), (0.6, 210.0)] {
        pitch.add(time, value);
    }
    let mut grid = FormantGrid::empty(0.0, 0.6, 4);
    let ends = [
        (700.0, 350.0),
        (1200.0, 2200.0),
        (2500.0, 2500.0),
        (3500.0, 4600.0),
    ];
    for (formant, (from, to)) in grid.formants.iter_mut().zip(ends) {
        for (time, value) in [(0.1, from), (0.5, to)] {
            add_point(&mut formant.frequency, time, value);
            add_point(&mut formant.bandwidth, time, value / 10.0);
        }
    }
    let mut skip = false;
    for line in expected("klatt", "vowels") {
        skip = match line.key.starts_with("result ") {
            true => line.key.starts_with("result pair"),
            false => skip,
        };
        if skip {
            continue;
        }
        if line.key == "vowel" {
            let &[duration, pitch, f1, b1, f2, b2, f3, b3, f4, bandwidth_fraction, interval] =
                line.values.as_slice()
            else {
                panic!("{:?}", line.values);
            };
            settings = KlattVowelSettings {
                duration,
                pitch,
                f1,
                b1,
                f2,
                b2,
                f3,
                b3,
                f4,
                bandwidth_fraction,
                interval,
            };
            // The first in parity/scripts/measure_klatt.praat are the values of Praat's form.
            assert!(!first || settings == KlattVowelSettings::default());
            first = false;
            continue;
        }
        let known = sounds.line("klatt", &line, |label| {
            match label.strip_prefix("moving ") {
                Some(rate) => synthesise(&pitch, &grid, rate.parse().unwrap()),
                None => vowel(&settings, 44100.0),
            }
            .unwrap()
        });
        assert!(known, "{}", line.key);
    }
    Check::finish_all(sounds.finish());
}

/// Moving the formants of what Praat synthesised with some must give what it synthesises with others.
#[test]
fn moved_formants_equal_praats_synthesis_with_the_new_ones() {
    let mut pitch = Tier::new(0.0, 0.5);
    pitch.add(0.0, 150.0);
    pitch.add(0.5, 95.0);
    let pair = |f1: f64, f2: f64, f3: f64, b: f64| {
        let mut grid = FormantGrid::empty(0.0, 0.5, 4);
        let points = [(f1, b), (f2, 2.0 * b), (f3, 3.0 * b), (3500.0, 350.0)];
        for (formant, (frequency, bandwidth)) in grid.formants.iter_mut().zip(points) {
            add_point(&mut formant.frequency, 0.1, frequency);
            add_point(&mut formant.bandwidth, 0.1, bandwidth);
        }
        grid
    };
    let before = pair(700.0, 1200.0, 2500.0, 60.0);
    let after = pair(450.0, 1900.0, 2600.0, 90.0);
    let mut sounds = Sounds::new();
    let mut pairs = false;
    for line in expected("klatt", "vowels") {
        pairs |= line.key.starts_with("result pair");
        if pairs {
            sounds.line("klatt", &line, |label| {
                let sound = synthesise(&pitch, &before, 44100.0).unwrap();
                if label == "pair before" {
                    return sound;
                }
                let mut moved = move_formants(&sound, &before, &after).unwrap();
                moved.scale_peak(0.99).unwrap();
                moved
            });
        }
    }
    Check::finish_all(sounds.finish());
}

#[test]
fn odd_vowels_are_errors_or_sounds() {
    let default = KlattVowelSettings {
        duration: 0.05,
        ..Default::default()
    };
    let odd = [
        0.0,
        -1.0,
        1e-300,
        1e-6,
        0.2,
        500.0,
        1e5,
        1e300,
        f64::NAN,
        f64::INFINITY,
    ];
    for a in odd {
        for b in odd {
            for (settings, rate) in [
                (
                    KlattVowelSettings {
                        duration: a.min(1.0),
                        pitch: b,
                        ..default
                    },
                    44100.0,
                ),
                (
                    KlattVowelSettings {
                        f1: a,
                        b1: b,
                        ..default
                    },
                    44100.0,
                ),
                (
                    KlattVowelSettings {
                        f4: a,
                        interval: b,
                        ..default
                    },
                    44100.0,
                ),
                (
                    KlattVowelSettings {
                        bandwidth_fraction: a,
                        ..default
                    },
                    b,
                ),
            ] {
                if let Ok(sound) = vowel(&settings, rate) {
                    assert!(sound.channels[0].iter().all(|x| x.is_finite()));
                }
            }
        }
    }
}
