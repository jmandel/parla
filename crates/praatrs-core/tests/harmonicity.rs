//! Harmonics-to-noise ratio against Praat: `parity/scripts/measure_harmonicity.praat`.
mod common;
use common::{expected, read_wav, recordings, Check};
use praatrs_core::harmonicity::{analyse, HarmonicitySettings};
use praatrs_core::{harmonicity, Sound};

fn agrees_with_praat(cross_correlation: bool) {
    let mut times = Check::new("frame times, s", 1e-9);
    let mut silence = Check::new("silent or not", 0.0);
    let mut db = Check::new("harmonicity, dB", 1e-5);
    let mut mean = Check::new("mean harmonicity, dB", 1e-5);
    for name in recordings() {
        let sound = read_wav(&name);
        let lines = expected("harmonicity", &name);
        for part in lines.chunk_by(|_, next| next.key != "analysis") {
            let v = &part[0].values;
            let settings = HarmonicitySettings {
                cross_correlation: v[0] == 0.0,
                time_step: v[1],
                floor: v[2],
                silence_threshold: v[3],
                periods_per_window: v[4],
            };
            if settings.cross_correlation != cross_correlation {
                continue;
            }
            let ours = analyse(&sound, &settings);
            if part[1].key == "refused" {
                assert!(ours.is_err(), "Praat refuses {name}, {settings:?}");
                continue;
            }
            let ours = ours.unwrap();
            let axis = &part[1];
            assert_eq!(ours.axis.nx, axis.index(0), "{name}, {settings:?}");
            let mut frame = 0;
            for line in &part[2..] {
                let place = || format!("{name}, {settings:?}, frame {frame}, {:?}", line.values);
                match line.key.as_str() {
                    "db" => {
                        let praat_time = axis.values[2] + frame as f64 * axis.values[1];
                        times.absolute(ours.axis.x(frame), praat_time, place);
                        let praat = line.values[0];
                        let value = ours.db[frame];
                        silence.absolute(value.is_none().into(), (praat == -200.0).into(), place);
                        db.absolute(value.unwrap_or(-200.0), praat, place);
                        frame += 1;
                    }
                    "mean" => match ours.mean(line.values[0], line.values[1]) {
                        Some(value) => mean.absolute(value, line.values[2], place),
                        None => assert!(line.values[2].is_nan(), "{}", place()),
                    },
                    other => panic!("unexpected line {other}"),
                }
            }
            assert_eq!(frame, ours.db.len());
        }
    }
    Check::finish_all([times, silence, db, mean]);
}

#[test]
fn cross_correlation() {
    agrees_with_praat(true);
}

#[test]
fn autocorrelation() {
    agrees_with_praat(false);
}

#[test]
fn unusual_settings_give_errors_not_panics() {
    let samples = (0..4000).map(|i| (i as f64 * 0.1).sin()).collect();
    let sound = Sound::new(8000.0, vec![samples]);
    for cross_correlation in [false, true] {
        for x in [f64::NAN, f64::INFINITY, -1.0, 0.0, 0.5, 1e-9, 1e9] {
            for change in [
                |s: &mut HarmonicitySettings, x| s.time_step = x,
                |s: &mut HarmonicitySettings, x| s.floor = x,
                |s: &mut HarmonicitySettings, x| s.silence_threshold = x,
                |s: &mut HarmonicitySettings, x| s.periods_per_window = x,
            ] {
                let mut settings = HarmonicitySettings {
                    cross_correlation,
                    ..Default::default()
                };
                change(&mut settings, x);
                let _ = analyse(&sound, &settings);
            }
        }
    }
    let empty = Sound::new(8000.0, vec![vec![]]);
    assert!(analyse(&empty, &HarmonicitySettings::default()).is_err());
}

/// However the frames are divided into jobs, the result is that of `analyse`, to the last bit.
#[test]
fn any_division_gives_the_same_harmonicity() {
    for name in ["short", "stereo_offset", "voice_high"] {
        let sound = read_wav(name);
        for cross_correlation in [false, true] {
            let settings = HarmonicitySettings {
                cross_correlation,
                floor: 150.0,
                periods_per_window: if cross_correlation { 1.0 } else { 4.5 },
                ..Default::default()
            };
            let whole = analyse(&sound, &settings).unwrap();
            let plan = harmonicity::Plan::new(&sound, &settings).unwrap();
            let n = plan.axis().nx;
            for longest in [1, 7, 50, n] {
                let ranges = (0..n).step_by(longest).map(|i| i..n.min(i + longest));
                let parts: Vec<_> = ranges
                    .map(|range| harmonicity::compute(&plan.job(&sound, range).unwrap()).unwrap())
                    .collect();
                assert!(plan.finish(&parts).unwrap() == whole, "{name}, {longest}");
            }
        }
    }
}
