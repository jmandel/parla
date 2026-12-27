//! The formant methods other than Burg's against Praat: `parity/scripts/measure_formant_methods.praat`.
mod common;
use common::{expected, read_wav, recordings, Check};
use parla_core::formant::{
    analyse, analyse_orders, compute, FormantMethod, FormantSettings, Plan, RobustSettings,
};

const METHODS: [FormantMethod; 3] = [
    FormantMethod::BurgKeepAll,
    FormantMethod::SplitLevinson,
    FormantMethod::Robust,
];

fn settings(method: FormantMethod, v: &[f64]) -> FormantSettings {
    FormantSettings {
        method,
        time_step: (v[0] > 0.0).then_some(v[0]),
        max_formants: v[1],
        ceiling: v[2],
        window_length: v[3],
        pre_emphasis_from: v[4],
        robust: RobustSettings {
            deviations: v[5],
            max_iterations: v[6] as usize,
            tolerance: v[7],
        },
        ..Default::default()
    }
}

#[test]
fn agrees_with_praat() {
    let mut times = Check::new("frame times, s", 1e-9);
    let mut intensity = Check::new("frame intensity", 1e-6);
    let mut count = Check::new("number of formants", 0.0);
    let mut frequency = Check::new("frequency, relative", 1e-6);
    let mut bandwidth = Check::new("bandwidth, relative", 1e-5);
    for name in recordings() {
        let sound = read_wav(&name);
        let lines = expected("formant_methods", &name);
        let mut number = 0;
        for part in lines.chunk_by(|_, next| next.key != "analysis") {
            number += 1;
            let v = &part[0].values;
            let method = METHODS[part[0].index(0) - 1];
            let place = || format!("{name}, analysis {number}, {method:?}");
            let ours = analyse(&sound, &settings(method, &v[1..])).unwrap();
            assert_eq!(ours.axis.nx, part[0].index(9), "{}", place());
            times.absolute(ours.axis.dx, v[10], place);
            times.absolute(ours.axis.x1, v[11], place);
            assert_eq!(ours.frames.len(), part.len() - 1);
            for (i, (ours, line)) in ours.frames.iter().zip(&part[1..]).enumerate() {
                let place = || format!("{}, frame {}", place(), i + 1);
                let (energy, praat) = (line.values[0], line.values[1..].chunks(2));
                if method != FormantMethod::BurgKeepAll {
                    // Printed with 17 decimals, so the smallest have few digits.
                    if energy > 1e-9 {
                        intensity.relative(ours.intensity, energy, place);
                    } else {
                        intensity.absolute(ours.intensity, energy, place);
                    }
                }
                count.absolute(ours.formants.len() as f64, praat.len() as f64, place);
                for (ours, praat) in ours.formants.iter().zip(praat) {
                    frequency.relative(ours.frequency, praat[0], place);
                    bandwidth.relative(ours.bandwidth, praat[1], place);
                }
            }
        }
        assert_eq!(number, 12);
    }
    Check::finish_all([times, intensity, count, frequency, bandwidth]);
}

#[test]
fn jobs_give_the_same_bits_however_the_frames_are_divided() {
    for name in ["sentence_female", "stereo_offset", "short", "silence"] {
        let sound = read_wav(name);
        for method in METHODS {
            let settings = FormantSettings {
                method,
                time_step: Some(0.0131),
                max_formants: 4.5,
                ..Default::default()
            };
            let whole = analyse(&sound, &settings).unwrap();
            let plan = Plan::new(&sound, &settings).unwrap();
            assert_eq!(plan.axis, whole.axis);
            let nx = plan.axis.nx;
            for longest in [1, 7, nx] {
                let edges: Vec<usize> = (0..nx).step_by(longest).chain([nx, nx]).collect();
                let part = |edge: &[usize]| compute(&plan.job(edge[0]..edge[1]).unwrap()).unwrap();
                let parts: Vec<Vec<f64>> = edges.windows(2).map(part).collect();
                assert_eq!(plan.finish(&parts), Ok(whole.clone()), "{name}, {method:?}");
            }
            let orders = analyse_orders(&sound, &settings, &[9, 7], &|_| true).unwrap();
            assert_eq!(orders[0], whole);
        }
    }
}

#[test]
fn unusual_settings_and_malformed_jobs_give_errors_not_panics() {
    let sound = read_wav("short");
    for method in METHODS {
        let standard = FormantSettings {
            method,
            ..Default::default()
        };
        for max_formants in [0.3, 0.5, 1.0, 1.5, 6.5, 7.0, 49.5, 50.0, 100.0] {
            for window_length in [1e-9, 0.001, 0.01, 0.2, 1e9] {
                let _ = analyse(
                    &sound,
                    &FormantSettings {
                        max_formants,
                        window_length,
                        ..standard.clone()
                    },
                );
            }
        }
        let job = Plan::new(&sound, &standard).unwrap().job(1..3).unwrap();
        for length in 0..job.len() {
            assert!(compute(&job[..length]).is_err(), "{length} numbers");
        }
        for i in 0..22 {
            for x in [f64::NAN, f64::INFINITY, -1.0, 0.0, 0.5, 1.0, 300.0, 1e300] {
                let mut job = job.clone();
                job[i] = x;
                let _ = compute(&job);
            }
        }
    }
}
