//! Linear prediction against Praat: `parity/scripts/measure_lpc.praat`.
mod common;
use common::{expected, read_wav, recordings, Check, Line, Sounds};
use parla_core::formant::RobustSettings;
use parla_core::lpc::{
    analyse, compute, resampled, Damping, Lpc, LpcMethod, LpcSettings, Plan, SliceSettings,
};
use parla_core::{resample::resample, Sound};

const METHODS: [LpcMethod; 5] = [
    LpcMethod::Autocorrelation,
    LpcMethod::Covariance,
    LpcMethod::Burg,
    LpcMethod::Marple,
    LpcMethod::Robust,
];

fn settings(line: &Line) -> LpcSettings {
    let v = &line.values;
    LpcSettings {
        method: METHODS[line.index(0) - 1],
        order: line.index(1),
        max_frequency: (v[2] > 0.0).then_some(v[2] / 2.0),
        window_length: v[3],
        time_step: v[4],
        pre_emphasis_from: v[5],
        tolerance1: v[6],
        tolerance2: v[7],
        robust: RobustSettings {
            deviations: v[8],
            max_iterations: line.index(9),
            tolerance: v[10],
        },
    }
}

#[test]
fn agrees_with_praat() {
    let mut times = Check::new("frame times, s", 1e-9);
    let mut gain = Check::new("gain, relative", 1e-6);
    let mut order = Check::new("number of coefficients", 0.0);
    let mut coefficient = Check::new("coefficients", 1e-6);
    let mut count = Check::new("number of formants", 0.0);
    let mut frequency = Check::new("frequency, relative", 1e-6);
    let mut bandwidth = Check::new("bandwidth, relative", 1e-5);
    for name in recordings() {
        let sound = read_wav(&name);
        let lines = expected("lpc", &name);
        let mut number = 0;
        for part in lines.chunk_by(|_, next| next.key != "analysis") {
            number += 1;
            let settings = settings(&part[0]);
            let place = || format!("{name}, analysis {number}, {:?}", settings.method);
            let ours = analyse(&sound, &settings).unwrap();
            let v = &part[0].values;
            assert_eq!(ours.axis.nx, part[0].index(11), "{}", place());
            times.absolute(ours.axis.dx, v[12], place);
            times.absolute(ours.axis.x1, v[13], place);
            times.absolute(ours.sampling_period, v[14], place);
            let (frames, formants) = part[1..].split_at(ours.axis.nx);
            for (i, (ours, line)) in ours.frames.iter().zip(frames).enumerate() {
                assert_eq!(line.key, "frame");
                let place = || format!("{}, frame {}", place(), i + 1);
                gain.relative(ours.gain, line.values[0], place);
                let praat = &line.values[1..];
                order.absolute(ours.coefficients.len() as f64, praat.len() as f64, place);
                for (ours, praat) in ours.coefficients.iter().zip(praat) {
                    coefficient.absolute(*ours, *praat, place);
                }
            }
            assert_eq!(formants.len(), 2);
            for (line, margin) in formants.iter().zip([50.0, 0.0]) {
                let mut praat = line.values.iter().copied();
                for (i, frame) in ours.formants(margin).frames.iter().enumerate() {
                    let place = || format!("{}, margin {margin}, frame {}", place(), i + 1);
                    let n = praat.next().unwrap();
                    let pairs: Vec<f64> = praat.by_ref().take(2 * n as usize).collect();
                    count.absolute(frame.formants.len() as f64, n, place);
                    for (ours, praat) in frame.formants.iter().zip(pairs.chunks(2)) {
                        frequency.relative(ours.frequency, praat[0], place);
                        bandwidth.relative(ours.bandwidth, praat[1], place);
                    }
                }
                assert_eq!(praat.next(), None);
            }
        }
        assert_eq!(number, 15);
    }
    Check::finish_all([times, gain, order, coefficient, count, frequency, bandwidth]);
}

/// The settings of `lpc_settings.praat`.
fn standard_settings(setting: usize, method: LpcMethod) -> LpcSettings {
    let (order, highest, window_length, time_step, pre_emphasis_from) = [
        (10, 5500.0, 0.025, 0.027, 50.0),
        (16, 0.0, 0.02, 0.05, 0.0),
        (7, 4000.0, 0.03, 0.075, 200.0),
    ][setting - 1];
    LpcSettings {
        method,
        order,
        max_frequency: (highest > 0.0).then_some(highest),
        window_length,
        time_step,
        pre_emphasis_from,
        ..Default::default()
    }
}

#[test]
fn slices_agree_with_praat() {
    let mut bins = Check::new("bin width, relative", 1e-9);
    let mut db = Check::new("spectrum, dB/Hz", 1e-5);
    let mut parts = Check::new("real and imaginary parts, of the size", 1e-6);
    let mut areas = Check::new("areas, relative", 1e-6);
    let mut lengths = Check::new("length of the tract, relative", 1e-6);
    let mut unstable = 0;
    for name in recordings() {
        let sound = read_wav(&name);
        let mut done: Option<((usize, usize), Lpc)> = None;
        for line in &expected("lpc_slice", &name) {
            let v = &line.values;
            let place = || format!("{name}, {} {v:?}", line.key);
            let key = (line.index(0), line.index(1));
            if done.as_ref().is_none_or(|(k, _)| *k != key) {
                let settings = standard_settings(key.0, METHODS[key.1 - 1]);
                done = Some((key, analyse(&sound, &settings).unwrap()));
            }
            let (_, lpc) = done.as_ref().unwrap();
            let time = v[2];
            match line.key.as_str() {
                "spectrum" => {
                    let settings = SliceSettings {
                        resolution: v[3],
                        bandwidth_reduction: v[4],
                        de_emphasis_from: v[5],
                    };
                    let ours = lpc.spectrum_at(time, &settings).unwrap();
                    assert_eq!(ours.bins.len(), line.index(6), "{}", place());
                    bins.relative(ours.axis.dx, v[7], place);
                    for praat in v[8..].chunks(4) {
                        let i = praat[0] as usize;
                        let place = || format!("{name}, {} {:?}, bin {i}", line.key, &v[..6]);
                        let size = praat[1].hypot(praat[2]);
                        if size > 0.0 {
                            parts.absolute(ours.bins[i].re / size, praat[1] / size, place);
                            parts.absolute(ours.bins[i].im / size, praat[2] / size, place);
                        }
                        db.absolute(ours.db(i), praat[3], place);
                    }
                }
                "tract" => {
                    let ours = lpc.vocal_tract(time, v[3]).unwrap();
                    lengths.relative(ours.axis.xmax, v[3], place);
                    assert_eq!(ours.areas.len(), v.len() - 4);
                    for (ours, praat) in ours.areas.iter().zip(&v[4..]) {
                        areas.relative(*ours, *praat, place);
                    }
                }
                "special" => {
                    let damping = Damping {
                        glottal: v[3],
                        radiation: v[4] == 1.0,
                        internal: v[5] == 1.0,
                    };
                    let ours = lpc.vocal_tract_with_length(time, &damping).unwrap();
                    lengths.relative(ours.axis.xmax, v[6], place);
                    for (ours, praat) in ours.areas.iter().zip(&v[7..]) {
                        areas.relative(*ours, *praat, place);
                    }
                }
                "unstable" => {
                    assert!(lpc.vocal_tract(time, 0.17).is_err(), "{}", place());
                    unstable += 1;
                }
                other => panic!("unexpected line {other}"),
            }
        }
    }
    assert!(unstable > 0);
    Check::finish_all([bins, db, parts, areas, lengths]);
}

#[test]
fn filtered_sounds_agree_with_praat() {
    let mut sounds = Sounds::new();
    for name in recordings() {
        let original = read_wav(&name);
        let duration = original.axis.xmax;
        let [first, second] = [1, 2].map(|setting| {
            let settings = standard_settings(setting, LpcMethod::Burg);
            let sound = resampled(&original, &settings).unwrap();
            let lpc = analyse(&original, &settings).unwrap();
            (sound, lpc)
        });
        for line in &expected("lpc_filter", &name) {
            let known = sounds.line(&name, line, |label| {
                let (setting, what) = label.split_once(' ').unwrap();
                let (sound, lpc) = if setting == "1" { &first } else { &second };
                let source = lpc.filter_inverse(sound).unwrap();
                let result = match what {
                    "inverse" => source,
                    "inverse at" => return lpc.filter_at(sound, 0.4 * duration, true).unwrap(),
                    "filter 0" => lpc.filter(&source, false).unwrap(),
                    "filter 1" => lpc.filter(&source, true).unwrap(),
                    "filter part" | "filter recording" | "filter resampled" => {
                        let whole = match what {
                            "filter part" => source,
                            "filter recording" => original.clone(),
                            _ => resample(&source, 16000.0, 50).unwrap(),
                        };
                        let part = whole.part(0.0, 0.7 * duration).unwrap();
                        lpc.filter(&part, true).unwrap()
                    }
                    // Praat's source has a second channel that is not filtered.
                    "filter at 0" | "filter at 1" => {
                        let mut source = source;
                        for (own, original) in
                            source.channels.iter_mut().zip(&sound.channels).skip(1)
                        {
                            own.clone_from(original);
                        }
                        let place = if what.ends_with('0') { 0.4 } else { 0.6 };
                        return lpc.filter_at(&source, place * duration, false).unwrap();
                    }
                    other => panic!("unexpected sound {other}"),
                };
                Sound {
                    axis: result.axis,
                    channels: vec![result.channels[0].clone()],
                }
            });
            assert!(known);
        }
    }
    Check::finish_all(sounds.finish());
}

#[test]
fn jobs_give_the_same_bits_however_the_frames_are_divided() {
    for name in ["sentence_female", "stereo_offset", "short", "silence"] {
        let sound = read_wav(name);
        for method in METHODS {
            let settings = LpcSettings {
                method,
                time_step: 0.013,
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
        }
    }
}

#[test]
fn unusual_settings_and_malformed_jobs_give_errors_not_panics() {
    let sound = read_wav("short");
    for method in METHODS {
        let standard = LpcSettings {
            method,
            ..Default::default()
        };
        for order in [0, 1, 2, 3, 50, 99, 100] {
            for window_length in [1e-9, 0.0002, 0.01, 0.025, 1e9] {
                for max_frequency in [None, Some(20.0), Some(4000.0), Some(f64::NAN)] {
                    for time_step in [1e-300, 0.01] {
                        let settings = LpcSettings {
                            order,
                            window_length,
                            max_frequency,
                            time_step,
                            ..standard
                        };
                        if let Ok(lpc) = analyse(&sound, &settings) {
                            lpc.formants(0.0);
                        }
                    }
                }
            }
        }
        let job = Plan::new(&sound, &standard).unwrap().job(0..2).unwrap();
        for length in 0..job.len() {
            assert!(compute(&job[..length]).is_err(), "{length} numbers");
        }
        for i in 0..21 {
            for x in [f64::NAN, f64::INFINITY, -1.0, 0.0, 0.5, 1.0, 300.0, 1e300] {
                let mut job = job.clone();
                job[i] = x;
                let _ = compute(&job);
            }
        }
    }
}
