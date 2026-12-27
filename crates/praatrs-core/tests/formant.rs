//! Formants against Praat: `parity/scripts/measure_formant.praat`.
mod common;
use common::{expected, read_wav, recordings, Arbitrary, Check};
use praatrs_core::formant::{
    analyse, analyse_orders, compute, FormantFrame, FormantSettings, Plan, Tracking,
};

#[test]
fn agrees_with_praat() {
    let mut times = Check::new("frame times, s", 1e-9);
    let mut intensity = Check::new("frame intensity", 1e-6);
    let mut count = Check::new("number of formants", 0.0);
    let mut frequency = Check::new("frequency, relative", 1e-6);
    let mut bandwidth = Check::new("bandwidth, relative", 1e-5);
    let mut statistics = Check::new("mean, standard deviation, quantiles", 1e-6);
    let mut frequency_at_time = Check::new("frequency at a time", 1e-6);
    let mut bandwidth_at_time = Check::new("bandwidth at a time", 1e-5);
    let mut tracks = Check::new("tracked frequency, relative", 1e-6);
    let mut arbitrary = Arbitrary::new("formant", 2);
    for name in recordings() {
        arbitrary.open(&name);
        let sound = read_wav(&name);
        let lines = expected("formant", &name);
        let mut number = 0;
        for part in lines.chunk_by(|_, next| next.key != "setting") {
            number += 1;
            let v = &part[0].values;
            let place = || format!("{name}, setting {number}");
            let settings = FormantSettings {
                time_step: (v[0] > 0.0).then_some(v[0]),
                max_formants: v[1],
                ceiling: v[2],
                window_length: v[3],
                pre_emphasis_from: v[4],
                tracking: None,
            };
            let ours = analyse(&sound, &settings).unwrap();
            assert_eq!(ours.axis.nx, part[0].index(5), "{}", place());
            times.absolute(ours.axis.dx, v[6], place);
            times.absolute(ours.axis.x1, v[7], place);

            let mut frame = 0;
            for line in &part[1..] {
                let v = &line.values;
                match line.key.as_str() {
                    "frame" => {
                        let (ours, i) = (&ours.frames[frame], frame);
                        frame += 1;
                        let place = || format!("{}, frame {frame}", place());
                        // Printed with 17 decimals, so the smallest have few digits.
                        if v[0] > 1e-9 {
                            intensity.relative(ours.intensity, v[0], place);
                        } else {
                            intensity.absolute(ours.intensity, v[0], place);
                        }
                        if arbitrary.frame(number, i) {
                            continue;
                        }
                        let praat = v[1..].chunks(2);
                        count.absolute(ours.formants.len() as f64, praat.len() as f64, place);
                        for (ours, praat) in ours.formants.iter().zip(praat) {
                            frequency.relative(ours.frequency, praat[0], place);
                            bandwidth.relative(ours.bandwidth, praat[1], place);
                        }
                    }
                    "range" => {
                        let (n, from, to) = (line.index(0), v[1], v[2]);
                        if arbitrary.range(number, &ours.axis, from, to) {
                            continue;
                        }
                        let place = || format!("{}, F{n} from {from} to {to}", place());
                        for (ours, &praat) in [
                            ours.mean(n, from, to),
                            ours.quantile(n, from, to, 0.5),
                            ours.quantile(n, from, to, 0.9),
                        ]
                        .into_iter()
                        .zip([&v[3], &v[5], &v[6]])
                        {
                            statistics.optional(ours, praat, place);
                        }
                        let deviation = ours.standard_deviation(n, from, to);
                        statistics.deviation(deviation, v[4], v[3], place);
                    }
                    "time" => {
                        let (n, time) = (line.index(0), v[1]);
                        // Between two frames; an empty range would mean the whole recording.
                        if arbitrary.range(number, &ours.axis, time, time.next_up()) {
                            continue;
                        }
                        let place = || format!("{}, F{n} at {time}", place());
                        frequency_at_time.optional(ours.value_at_time(n, time), v[2], place);
                        bandwidth_at_time.optional(ours.bandwidth_at_time(n, time), v[3], place);
                    }
                    "track" => {
                        let n = line.index(0);
                        let tracked = ours
                            .track(&Tracking {
                                tracks: n,
                                ..Default::default()
                            })
                            .unwrap();
                        let ours = tracked.frames.iter().flat_map(|f| &f.formants);
                        assert_eq!(ours.clone().count(), v.len() - 1);
                        for (i, (ours, &praat)) in ours.zip(&v[1..]).enumerate() {
                            let place = || format!("{}, {n} tracks, value {i}", place());
                            if !arbitrary.frame(number, i / n) {
                                tracks.relative(ours.frequency, praat, place);
                            }
                        }
                    }
                    other => panic!("unexpected line {other}"),
                }
            }
            assert_eq!(frame, ours.frames.len());
        }
        assert_eq!(number, 7);
    }
    Check::finish_all([
        times,
        intensity,
        count,
        frequency,
        bandwidth,
        statistics,
        frequency_at_time,
        bandwidth_at_time,
        tracks,
    ]);
}

#[test]
fn several_orders_at_once_equal_single_analyses() {
    let standard = FormantSettings::default();
    let settings = [
        standard,
        FormantSettings {
            window_length: 0.036,
            time_step: Some(0.003),
            ..standard
        },
    ];
    let empty = FormantFrame {
        intensity: 0.0,
        formants: Vec::new(),
    };
    for name in [
        "sentence_female",
        "noise_burst",
        "short",
        "stereo_offset",
        "silence",
    ] {
        let sound = read_wav(name);
        let middle = 0.4 * sound.axis.xmax..0.6 * sound.axis.xmax;
        for settings in settings {
            // Not in order, and with a repeat.
            let poles: Vec<usize> = (7..=20).rev().chain([9]).collect();
            let all = analyse_orders(&sound, &settings, &poles, &|_| true).unwrap();
            let some = analyse_orders(&sound, &settings, &poles, &|t| middle.contains(&t)).unwrap();
            assert_eq!((all.len(), some.len()), (poles.len(), poles.len()));
            for ((n, all), some) in poles.iter().zip(all).zip(some) {
                let settings = FormantSettings {
                    max_formants: *n as f64 / 2.0,
                    ..settings
                };
                let mut single = analyse(&sound, &settings).unwrap();
                assert_eq!(all, single, "{name}, {n} poles");
                for (i, frame) in single.frames.iter_mut().enumerate() {
                    if !middle.contains(&single.axis.x(i)) {
                        *frame = empty.clone();
                    }
                }
                assert_eq!(some, single, "{name}, {n} poles, middle");
            }
        }
    }
}

#[test]
fn orders_are_refused_as_in_a_single_analysis() {
    let sound = read_wav("short");
    let settings = FormantSettings {
        window_length: 0.001,
        ..Default::default()
    };
    for n in [0, 1, 20, 21, 22, 23, 201] {
        let single = analyse(
            &sound,
            &FormantSettings {
                max_formants: n as f64 / 2.0,
                ..settings
            },
        );
        let several = analyse_orders(&sound, &settings, &[3, n], &|_| true);
        assert_eq!(several.map(|f| f[1].clone()), single, "{n} poles");
    }
    assert_eq!(
        analyse_orders(&sound, &settings, &[], &|_| true),
        Ok(vec![])
    );
}

#[test]
fn jobs_give_the_same_bits_however_the_frames_are_divided() {
    let standard = FormantSettings::default();
    let odd = FormantSettings {
        max_formants: 5.5,
        ceiling: 5000.0,
        time_step: Some(0.0021),
        ..standard
    };
    for name in [
        "sentence_female",
        "stereo_offset",
        "short",
        "silence",
        "noise_burst",
    ] {
        let sound = read_wav(name);
        for settings in [standard, odd] {
            let whole = analyse(&sound, &settings).unwrap();
            let plan = Plan::new(&sound, &settings).unwrap();
            assert_eq!(plan.axis, whole.axis);
            let nx = plan.axis.nx;
            for longest in [1, 3, 7, 64, nx] {
                let edges: Vec<usize> = (0..nx).step_by(longest).chain([nx, nx]).collect();
                let parts: Vec<Vec<f64>> = edges
                    .windows(2)
                    .map(|edge| compute(&plan.job(edge[0]..edge[1]).unwrap()).unwrap())
                    .collect();
                assert_eq!(
                    plan.finish(&parts),
                    Ok(whole.clone()),
                    "{name}, by {longest}"
                );
                if nx > 1 {
                    assert!(plan.finish(&parts[1..]).is_err());
                }
            }
        }
    }
}

#[test]
fn malformed_jobs_give_errors_not_panics() {
    let plan = Plan::new(&read_wav("short"), &FormantSettings::default()).unwrap();
    assert!(plan.job(0..usize::MAX).is_err());
    assert_eq!(compute(&plan.job(1..1).unwrap()), Ok(vec![]));
    let job = plan.job(1..3).unwrap();
    for length in 0..job.len() {
        assert!(compute(&job[..length]).is_err(), "{length} numbers");
    }
    for i in 0..14 {
        for x in [
            f64::NAN,
            f64::INFINITY,
            -1.0,
            0.0,
            0.5,
            1.0,
            300.0,
            2e9,
            1e300,
        ] {
            let mut job = job.clone();
            job[i] = x;
            let _ = compute(&job);
        }
    }
}
