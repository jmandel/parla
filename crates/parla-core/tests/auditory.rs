//! Bark and mel spectrograms, MFCC and cochleagrams.
mod common;

use common::{expected, read_wav, recordings, Check};
use parla_core::{auditory::*, Sampled, Sound};

/// Of a result: the axes, and the values of a frame.
type Made = (Sampled, Option<Sampled>, Vec<Vec<f64>>);

fn frames(s: &AuditorySpectrogram) -> Made {
    let frames = s.values.chunks(s.bands.nx).map(<[f64]>::to_vec);
    (s.time, Some(s.bands), frames.collect())
}

#[test]
fn agrees_with_praat() {
    let mut axes = Check::new("axes", 1e-9);
    let mut power = Check::new("bark and mel spectrograms (dB)", 1e-6);
    let mut coefficients = Check::new("MFCC (dB)", 1e-6);
    let mut phon = Check::new("cochleagrams (phon)", 1e-6);
    let mut silent = 0;
    for name in recordings() {
        let sound = read_wav(&name);
        let mut made: Option<Made> = None;
        let mut kind = String::new();
        for line in expected("auditory", &name) {
            let v = &line.values;
            if line.key == "frame" {
                let place = || format!("{name} {kind} frame {:?}", &v[..2]);
                let (_, _, frames) = made.as_ref().unwrap();
                let ours = frames[line.index(0)].iter().step_by(line.index(1));
                assert_eq!(ours.len(), v.len() - 2);
                for (ours, praat) in ours.zip(&v[2..]) {
                    let db = |power: f64| 10.0 * (power / 4e-10).max(1e-30).log10();
                    match kind.as_str() {
                        "Cochleagram" if praat.is_nan() => {
                            // Digital silence, now or with forward masking earlier.
                            assert!((0.0..200.0).contains(ours), "{}", place());
                            silent += 1;
                        }
                        "Cochleagram" => phon.absolute(*ours, *praat, place),
                        "MFCC" => coefficients.absolute(*ours, *praat, place),
                        _ => power.absolute(db(*ours), db(*praat), place),
                    }
                }
                continue;
            }
            let (refused, what) = match line.key.strip_prefix("refused ") {
                Some(what) => (true, what),
                None => (false, line.key.as_str()),
            };
            let place = || format!("{name} {} {:?}", line.key, v);
            kind = what.to_owned();
            let filters = |v: &[f64]| FilterBankSettings {
                window_length: v[0],
                time_step: v[1],
                first: v[2],
                spacing: v[3],
                highest: (v[4] != 0.0).then_some(v[4]),
            };
            let result = match what {
                "Bark" => bark_spectrogram(&sound, &filters(v)).map(|s| frames(&s)),
                "Mel" => mel_spectrogram(&sound, &filters(v)).map(|s| frames(&s)),
                "MFCC" => {
                    let settings = MfccSettings {
                        coefficients: line.index(0),
                        filters: filters(&v[1..]),
                    };
                    mfcc(&sound, &settings).map(|m| {
                        let frames = m.frames().map(<[f64]>::to_vec).collect();
                        (m.axis, None, frames)
                    })
                }
                _ => {
                    let settings = CochleagramSettings {
                        time_step: v[0],
                        resolution: v[1],
                        window_length: v[2],
                        forward_masking: v[3],
                    };
                    cochleagram(&sound, &settings).map(|s| frames(&s))
                }
            };
            if refused {
                assert!(result.is_err(), "{}", place());
                made = None;
                continue;
            }
            let ours = result.unwrap();
            let after = match what {
                "MFCC" => &v[6..],
                "Cochleagram" => &v[4..],
                _ => &v[5..],
            };
            assert_eq!(ours.0.nx as f64, after[0], "{}", place());
            axes.absolute(ours.0.x1, after[2], place);
            match &ours.1 {
                Some(bands) => {
                    assert_eq!(bands.nx as f64, after[1], "{}", place());
                    axes.absolute(bands.x1, after[3], place);
                    axes.absolute(bands.xmax, after[4], place);
                }
                None => assert_eq!(ours.2[0].len() as f64 - 1.0, after[1], "{}", place()),
            }
            made = Some(ours);
        }
    }
    println!("{silent} values where Praat's cochleagram is undefined because of digital silence");
    assert!(silent > 1000);
    Check::finish_all([axes, power, coefficients, phon]);
}

#[test]
fn odd_settings_give_results_or_errors() {
    let odd = [
        0.0,
        -1.0,
        1e-300,
        0.004,
        0.3,
        40.0,
        3000.0,
        1e300,
        f64::NAN,
        f64::INFINITY,
    ];
    let voice = read_wav("voice_low").part(0.1, 0.2).unwrap();
    for sound in [
        voice,
        Sound::new(8000.0, vec![vec![0.0; 900]; 2]),
        Sound::new(8000.0, vec![vec![0.3]]),
        Sound::new(100.0, vec![vec![]]),
    ] {
        for a in odd {
            for b in odd {
                for base in [FilterBankSettings::BARK, FilterBankSettings::MEL] {
                    for settings in [
                        FilterBankSettings {
                            window_length: a,
                            time_step: b,
                            ..base
                        },
                        FilterBankSettings {
                            first: a,
                            spacing: b,
                            ..base
                        },
                        FilterBankSettings {
                            first: a,
                            highest: Some(b),
                            ..base
                        },
                    ] {
                        for kind in [
                            AuditorySettings::Bark(settings),
                            AuditorySettings::Mel(settings),
                        ] {
                            if let Ok(s) = analyse(&sound, &kind) {
                                assert_eq!(s.values.len(), s.time.nx * s.bands.nx);
                                assert!((0..s.time.nx).all(|i| s.level(i, 0).is_finite()));
                            }
                        }
                        let _ = mfcc(
                            &sound,
                            &MfccSettings {
                                coefficients: b as usize,
                                filters: settings,
                            },
                        );
                    }
                }
                let c = CochleagramSettings::default;
                for settings in [
                    CochleagramSettings {
                        time_step: a,
                        resolution: b,
                        ..c()
                    },
                    CochleagramSettings {
                        window_length: a,
                        forward_masking: b,
                        ..c()
                    },
                ] {
                    if let Ok(s) = cochleagram(&sound, &settings) {
                        assert!(s.values.iter().all(|x| x.is_finite()));
                    }
                }
            }
        }
    }
}
