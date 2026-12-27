//! Sounds made from pulses and pitch curves, with Praat's own pulses.
mod common;
mod praat;

use common::{expected, recordings, Check, Sounds};
use parla_core::{
    manipulation::pitch_tier_pulses,
    source::{self, PhonationSettings, PulseTrainSettings},
    tier::Tier,
};

#[test]
fn sounds_of_pulses_and_pitch_curves() {
    let mut sounds = Sounds::new();
    for name in recordings() {
        let pulses = praat::pulses(&format!("sources/{name}.PointProcess"));
        let mut contour = Tier::new(0.0, pulses.xmax);
        for (part, value) in [(0.1, 120.0), (0.45, 310.0), (0.5, 90.0), (0.9, 200.0)] {
            contour.add(part * pulses.xmax, value);
        }
        for line in expected("sources", &name) {
            let known = sounds.line(&name, &line, |label| {
                let mut words = label.split(' ');
                let kind = words.next().unwrap();
                let numbers: Vec<f64> = words.filter_map(|w| w.parse().ok()).collect();
                match (kind, numbers.as_slice()) {
                    ("phonation", &[rate, adapt, longest, open, collision, power1, power2]) => {
                        let settings = PhonationSettings {
                            sample_rate: rate,
                            adaptation_factor: adapt,
                            maximum_period: longest,
                            open_phase: open,
                            collision_phase: collision,
                            power1,
                            power2,
                        };
                        source::phonation(&pulses, &settings)
                    }
                    ("pulses", &[rate, adapt, time, depth]) => {
                        let settings = PulseTrainSettings {
                            sample_rate: rate,
                            adaptation_factor: adapt,
                            adaptation_time: time,
                            interpolation_depth: depth as usize,
                        };
                        source::pulse_train(&pulses, &settings)
                    }
                    ("hum", []) => source::hum(&pulses),
                    ("contour", &[rate]) => source::sine(&contour, rate),
                    ("contour", []) => {
                        let pulses = pitch_tier_pulses(&contour, 1000.0).unwrap();
                        let sound = if label.contains("phonation") {
                            let settings = PhonationSettings {
                                adaptation_factor: 0.9,
                                open_phase: 0.6,
                                collision_phase: 0.05,
                                ..PhonationSettings::default()
                            };
                            source::phonation(&pulses, &settings)
                        } else {
                            let settings = PulseTrainSettings {
                                sample_rate: 22050.0,
                                ..PulseTrainSettings::SHORT
                            };
                            source::pulse_train(&pulses, &settings)
                        };
                        sound.and_then(|mut s| {
                            source::add_hum(&mut s)?;
                            Ok(s)
                        })
                    }
                    _ => panic!("unknown case {label}"),
                }
                .unwrap()
            });
            assert!(known, "{}", line.key);
        }
    }
    Check::finish_all(sounds.finish());
}

#[test]
fn defaults_are_praats() {
    // The first settings in parity/scripts/measure_sources.praat are those of Praat's own forms.
    let lines = expected("sources", "short");
    let first = |kind: &str| {
        let mut keys = lines.iter().map(|l| l.key.as_str());
        keys.find(|k| k.starts_with(kind)).unwrap().to_owned()
    };
    let p = PhonationSettings::default();
    assert_eq!(
        first("result phonation"),
        format!(
            "result phonation {} {} {} {} {} {} {}",
            p.sample_rate,
            p.adaptation_factor,
            p.maximum_period,
            p.open_phase,
            p.collision_phase,
            p.power1,
            p.power2
        )
    );
    let p = PulseTrainSettings::default();
    assert_eq!(
        first("result pulses"),
        format!(
            "result pulses {} {} {} {}",
            p.sample_rate, p.adaptation_factor, p.adaptation_time, p.interpolation_depth
        )
    );
}

#[test]
fn odd_settings_are_errors_or_sounds() {
    let pulses = |times: &[f64]| parla_core::pulses::Pulses {
        xmin: 0.0,
        xmax: 0.2,
        times: times.to_vec(),
    };
    let odd = [
        0.0,
        -1.0,
        1e-300,
        1e-9,
        0.5,
        1.0,
        30.0,
        1e300,
        f64::NAN,
        f64::INFINITY,
    ];
    for times in [
        &[][..],
        &[0.0],
        &[0.1, 0.1, 0.1],
        &[0.05, 0.06, 0.2],
        &[f64::NAN],
        &[9.0],
    ] {
        for a in odd {
            for b in odd {
                let default = PhonationSettings::default();
                for settings in [
                    PhonationSettings {
                        adaptation_factor: a,
                        maximum_period: b,
                        ..default
                    },
                    PhonationSettings {
                        open_phase: a,
                        collision_phase: b,
                        ..default
                    },
                    PhonationSettings {
                        power1: a,
                        power2: b,
                        ..default
                    },
                    PhonationSettings {
                        sample_rate: a,
                        open_phase: b,
                        ..default
                    },
                ] {
                    if let Ok(sound) = source::phonation(&pulses(times), &settings) {
                        assert!(sound.channels[0].iter().all(|x| x.is_finite()));
                    }
                }
                let settings = PulseTrainSettings {
                    sample_rate: a,
                    adaptation_factor: b,
                    ..PulseTrainSettings::SHORT
                };
                let _ = source::pulse_train(&pulses(times), &settings);
            }
        }
    }
    assert!(source::pulse_train(
        &pulses(&[0.1]),
        &PulseTrainSettings {
            interpolation_depth: usize::MAX,
            ..PulseTrainSettings::SHORT
        }
    )
    .is_ok());
}
