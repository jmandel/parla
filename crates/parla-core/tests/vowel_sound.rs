//! The sound of a vowel, compared with the steps of Praat's VowelEditor, which has no commands itself.
mod common;

use common::{expected, Check, Sounds};
use parla_core::vowel_sound::*;

fn place(time: f64, f1: f64, f2: f64) -> VowelPlace {
    VowelPlace { time, f1, f2 }
}

#[test]
fn clicks_and_glides() {
    let mut sounds = Sounds::new();
    let mut settings = VowelSoundSettings::default();
    let mut path = Vec::new();
    for line in expected("vowel_sound", "vowels") {
        let v = &line.values;
        match line.key.as_str() {
            "settings" => {
                settings = VowelSoundSettings {
                    sample_rate: v[0],
                    pitch: v[1],
                    pitch_slope: v[2],
                    q1: v[3],
                    q2: v[4],
                    higher: Vec::new(),
                    ..settings
                };
                path.clear();
            }
            "higher" => settings.higher.push(HigherFormant {
                frequency: v[0],
                bandwidth: v[1],
            }),
            "place" => path.push(place(v[0], v[1], v[2])),
            key => {
                if key == "result a click" {
                    assert_eq!(settings, VowelSoundSettings::default());
                }
                let made = |label: &str| {
                    // Praat lets a click make two places; here it is one, with a duration.
                    let click = label.ends_with("click") || label == "two formants";
                    let end = path.last().unwrap().time;
                    let path = if click { &path[..1] } else { &path[..] };
                    vowel_sound(&settings, path, end).unwrap()
                };
                assert!(sounds.line("vowel", &line, made), "{key}");
            }
        }
    }
    Check::finish_all(sounds.finish());
}

#[test]
fn a_click_lasts_at_least_as_long_as_in_praat() {
    let settings = VowelSoundSettings::default();
    let short = vowel_sound(&settings, &[place(0.0, 500.0, 1500.0)], 0.0).unwrap();
    assert_eq!(short.axis.xmax, SHORTEST);
}

#[test]
fn paths_change_as_in_the_editor() {
    let limits = VowelLimits::default();
    let mut path = vec![place(0.0, 700.0, 1200.0), place(0.2, 350.0, 800.0)];
    extend(&mut path, 100.0, 9000.0, 0.3, &limits);
    assert_eq!(path[2], place(0.5, 200.0, 3500.0));
    let before = path.clone();
    reverse(&mut path);
    assert_eq!(path[0], place(0.0, 200.0, 3500.0));
    assert_eq!(path[1], place(0.3, 350.0, 800.0));
    assert_eq!(path[2], place(0.5, 700.0, 1200.0));
    reverse(&mut path);
    assert_eq!(path, before);
    change_duration(&mut path, 1.0);
    assert_eq!(path[1].time, 0.4);
    assert_eq!(path[2].time, 1.0);
    shift(&mut path, 12.0, -12.0);
    assert_eq!(path[1], place(0.4, 700.0, 400.0));
}

#[test]
fn odd_vowels_are_errors_or_sounds() {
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
    let default = VowelSoundSettings::default();
    assert!(vowel_sound(&default, &[], 0.3).is_err());
    for a in odd {
        for b in odd {
            let path = [place(0.0, 500.0, 1500.0), place(0.1, a, b)];
            let steady = [place(0.0, 500.0, 1500.0)];
            let time = [place(a, 500.0, 1500.0), place(b, 500.0, 1500.0)];
            let s = |change: fn(&mut VowelSoundSettings, f64, f64)| {
                let mut s = default.clone();
                change(&mut s, a, b);
                s
            };
            for result in [
                vowel_sound(&default, &path, a),
                vowel_sound(&default, &time, b),
                vowel_sound(&default, &steady, a),
                vowel_sound(&s(|s, a, b| (s.sample_rate, s.pitch) = (a, b)), &path, 0.0),
                vowel_sound(&s(|s, a, b| (s.pitch, s.pitch_slope) = (a, b)), &path, 0.0),
                vowel_sound(
                    &s(|s, a, b| (s.pitch_minimum, s.pitch_maximum) = (a, b)),
                    &path,
                    0.0,
                ),
                vowel_sound(&s(|s, a, b| (s.q1, s.q2) = (a, b)), &path, 0.0),
            ]
            .into_iter()
            .flatten()
            {
                assert!(result.channels[0].iter().all(|x| x.is_finite()));
            }
        }
    }
}
