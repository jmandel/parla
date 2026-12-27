//! Glottal-to-noise excitation ratio.
mod common;

use common::{expected, read_wav, recordings, Check};
use parla_core::{
    gne::{analyse, GneSettings},
    Sound,
};

#[test]
fn agrees_with_praat() {
    let mut check = Check::new("glottal-to-noise excitation ratio", 1e-6);
    for name in recordings() {
        let sound = read_wav(&name).to_mono();
        for (i, line) in expected("gne", &name).into_iter().enumerate() {
            let v = &line.values;
            let settings = GneSettings {
                min_frequency: v[2],
                max_frequency: v[3],
                bandwidth: v[4],
                step: v[5],
            };
            assert!(i > 0 || settings == GneSettings::default());
            let place = || format!("{name} {v:?}");
            match analyse(&sound.part(v[0], v[1]).unwrap(), &settings) {
                Ok(ours) => check.absolute(ours, v[6], place),
                Err(e) => assert!(v[6].is_nan(), "{}: {e}", place()),
            }
        }
    }
    check.finish();
}

#[test]
fn stereo_is_its_mean() {
    let sound = read_wav("stereo_offset");
    assert_eq!(sound.channels.len(), 2);
    let settings = GneSettings::default();
    assert_eq!(
        analyse(&sound, &settings),
        analyse(&sound.to_mono(), &settings)
    );
}

#[test]
fn odd_settings_give_results_or_errors() {
    let odd = [
        0.0,
        -1.0,
        1e-300,
        50.0,
        700.0,
        9000.0,
        1e300,
        f64::NAN,
        f64::INFINITY,
    ];
    let voice = read_wav("voice_low").part(0.1, 0.2).unwrap();
    for sound in [
        voice,
        Sound::new(8000.0, vec![vec![0.0; 900]; 2]),
        Sound::new(8000.0, vec![vec![0.3]]),
    ] {
        for a in odd {
            for b in odd {
                let s = GneSettings::default;
                for settings in [
                    GneSettings {
                        min_frequency: a,
                        max_frequency: b,
                        ..s()
                    },
                    GneSettings {
                        bandwidth: a,
                        step: b,
                        ..s()
                    },
                ] {
                    if let Ok(gne) = analyse(&sound, &settings) {
                        assert!((0.0..=1.0 + 1e-9).contains(&gne), "{gne}");
                    }
                }
            }
        }
    }
}
