//! Intensity against Praat: `parity/scripts/measure_intensity.praat`.
mod common;
use common::{expected, read_wav, recordings, Check};
use praatrs_core::intensity::{analyse, Averaging, IntensitySettings};

/// Values this far (dB) below the maximum of the recording are only required to be as low in both.
const RANGE: f64 = 100.0;

#[test]
fn agrees_with_praat() {
    let mut times = Check::new("frame times, s", 1e-9);
    let mut frames = Check::new("intensity in frames, dB", 1e-6);
    let mut statistics = Check::new("means, median, minimum, maximum, dB", 1e-6);
    let mut at_time = Check::new("intensity at a time, dB", 1e-6);
    for name in recordings() {
        let sound = read_wav(&name);
        let lines = expected("intensity", &name);
        let mut settings = 0;
        for part in lines.chunk_by(|_, next| next.key != "setting") {
            settings += 1;
            let v = &part[0].values;
            let ours = analyse(
                &sound,
                &IntensitySettings {
                    floor: v[0],
                    time_step: (v[1] > 0.0).then_some(v[1]),
                    subtract_mean: v[2] == 1.0,
                },
            );
            if part[1].key == "refused" {
                assert!(ours.is_err(), "Praat refuses {name}, setting {settings}");
                continue;
            }
            let ours = ours.unwrap();
            for line in &part[1..] {
                let v = &line.values;
                let place = || format!("{name}, setting {settings}, {} {:?}", line.key, &v[..2]);
                let compare = |check: &mut Check, ours: Option<f64>, praat: f64| match ours {
                    Some(ours) => check.absolute(ours, praat, place),
                    None => assert!(praat.is_nan(), "{}: undefined, Praat {praat}", place()),
                };
                match line.key.as_str() {
                    "axis" => {
                        assert_eq!(ours.axis.nx, line.index(0), "{}", place());
                        times.absolute(ours.axis.dx, v[1], place);
                        times.absolute(ours.axis.x1, v[2], place);
                    }
                    "frames" => {
                        assert_eq!(ours.db.len(), v.len());
                        let lowest = v.iter().copied().fold(f64::MIN, f64::max) - RANGE;
                        for (i, (ours, praat)) in ours.db.iter().zip(v).enumerate() {
                            let place = || format!("{name}, setting {settings}, frame {i}");
                            assert!(!ours.is_nan(), "{}", place());
                            frames.absolute(ours.max(lowest), praat.max(lowest), place);
                        }
                    }
                    "range" => {
                        let (from, to) = (v[0], v[1]);
                        for (ours, &praat) in [
                            ours.mean(from, to, Averaging::Energy),
                            ours.mean(from, to, Averaging::Sones),
                            ours.mean(from, to, Averaging::Db),
                            ours.mean(from, to, Averaging::Median),
                            ours.minimum(from, to),
                            ours.maximum(from, to),
                        ]
                        .into_iter()
                        .zip(&v[2..])
                        {
                            compare(&mut statistics, ours, praat);
                        }
                    }
                    "time" => compare(&mut at_time, ours.value_at_time(v[0]), v[1]),
                    other => panic!("unexpected line {other}"),
                }
            }
        }
        assert_eq!(settings, 12);
    }
    Check::finish_all([times, frames, statistics, at_time]);
}
