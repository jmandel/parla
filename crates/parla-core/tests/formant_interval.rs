//! The best ceiling for a stretch, against Praat: `parity/scripts/measure_formant_interval.praat`.
mod common;
use common::{expected, read_wav, recordings, Check, Line};
use parla_core::{
    formant::{analyse as burg, FormantSettings},
    formant_interval::{analyse, part_of, smoothest, IntervalSettings, Smoothness},
    formant_modeler::Constraints,
};

fn settings(line: &Line) -> IntervalSettings {
    let v = &line.values;
    let number = line.index(0);
    IntervalSettings {
        window_length: v[1],
        time_step: v[2],
        lowest: v[3],
        highest: v[4],
        ceilings: line.index(5),
        pre_emphasis_from: 50.0,
        smoothness: Smoothness {
            tracks: line.index(6),
            coefficients: line.index(7),
            deviations: v[8],
            power: v[9],
            constraints: match number {
                1 => None,
                2 => Some(Constraints {
                    minimum_f1: 400.0,
                    maximum_f1: 500.0,
                    minimum_f2: 1000.0,
                    maximum_f2: 1500.0,
                    minimum_f3: 2700.0,
                }),
                _ => Some(Constraints::default()),
            },
        },
        robust: (number == 3).then(IntervalSettings::standard_robust),
    }
}

#[test]
fn agrees_with_praat() {
    let mut ceilings = Check::new("ceilings", 1e-12);
    let mut stress = Check::new("stress", 1e-5);
    let mut times = Check::new("frame times, s", 1e-9);
    let mut count = Check::new("numbers of frames and formants", 0.0);
    let mut frequency = Check::new("frequency, relative", 1e-6);
    let mut bandwidth = Check::new("bandwidth, relative", 1e-5);
    let mut none = 0;
    for name in recordings() {
        let sound = read_wav(&name);
        let lines = expected("formant_interval", &name);
        for part in lines.chunk_by(|_, next| next.key != "interval") {
            let settings = settings(&part[0]);
            let v = &part[0].values;
            let place = || format!("{name}, {v:?}");
            let ours = analyse(&sound, v[10], v[11], &settings);
            if !part.iter().any(|line| line.key == "best") {
                assert!(ours.is_err(), "{}", place());
                none += 1;
                continue;
            }
            let ours = ours.unwrap();
            count.absolute(ours.ceilings.len() as f64, v[5], place);
            let smoothest = smoothest(&ours.candidates, v[10], v[11], &settings.smoothness);
            let smoothest = &ours.candidates[smoothest.unwrap().unwrap()];
            let mut chosen = &ours.formant;
            let smoothest = part_of(smoothest, v[10], v[11]);
            let (mut candidate, mut frame) = (0, 0);
            for line in &part[1..] {
                let place = || format!("{}, {} {candidate} {frame}", place(), line.key);
                let v = &line.values;
                match line.key.as_str() {
                    "stress" => {
                        ceilings.relative(ours.ceilings[candidate], v[0], place);
                        stress.optional(ours.stresses[candidate], v[1], place);
                        candidate += 1;
                    }
                    "best" => ceilings.relative(ours.ceilings[ours.best], v[0], place),
                    "part" => {
                        // The second part is that of Extract smoothest part, which can be from another analysis:
                        // it leaves out those that never have enough formants.
                        if frame > 0 {
                            chosen = &smoothest;
                        }
                        count.absolute(chosen.axis.nx as f64, v[0], place);
                        times.absolute(chosen.axis.x1, v[1], place);
                        frame = 0;
                    }
                    "frame" | "smoothest" => {
                        let ours = &chosen.frames[frame].formants;
                        count.absolute(ours.len() as f64, (v.len() / 2) as f64, place);
                        for (ours, praat) in ours.iter().zip(v.chunks(2)) {
                            frequency.relative(ours.frequency, praat[0], place);
                            bandwidth.relative(ours.bandwidth, praat[1], place);
                        }
                        frame += 1;
                    }
                    other => panic!("unexpected line {other}"),
                }
            }
        }
    }
    // The silent recording.
    assert_eq!(none, 15);
    Check::finish_all([ceilings, stress, times, count, frequency, bandwidth]);
}

#[test]
fn smoothest_is_the_one_that_the_interval_takes() {
    let sound = read_wav("sentence_female");
    let analysis = |ceiling| {
        let settings = FormantSettings {
            ceiling,
            ..Default::default()
        };
        burg(&sound, &settings).unwrap()
    };
    let all: Vec<_> = [4000.0, 5000.0, 5500.0, 7000.0].map(analysis).into();
    let smoothness = Smoothness::default();
    let best = smoothest(&all, 0.5, 0.6, &smoothness).unwrap().unwrap();
    // The order does not matter, and the others do not.
    let two = [all[(best + 1) % 4].clone(), all[best].clone()];
    assert_eq!(smoothest(&two, 0.5, 0.6, &smoothness), Ok(Some(1)));
    assert_eq!(smoothest(&all[..1], 0.5, 0.6, &smoothness), Ok(Some(0)));
    assert_eq!(smoothest(&[], 0.5, 0.6, &smoothness), Ok(None));
    assert!(smoothest(&all, 0.5, 60.0, &smoothness).is_err());
    assert!(smoothest(
        &[all[0].clone(), part_of(&all[1], 0.1, 0.2)],
        0.1,
        0.2,
        &smoothness
    )
    .is_err());
}

#[test]
fn unusual_input_gives_a_result_or_an_error() {
    let standard = IntervalSettings {
        ceilings: 2,
        ..Default::default()
    };
    for name in ["short", "silence", "stereo_offset"] {
        let sound = read_wav(name);
        for x in [f64::NAN, f64::INFINITY, -1.0, 0.0, 1e-9, 1e9] {
            let _ = analyse(&sound, x, 0.1, &standard);
            let _ = analyse(&sound, 0.0, x, &standard);
            for settings in [
                IntervalSettings {
                    window_length: x,
                    ..standard
                },
                IntervalSettings {
                    time_step: x.max(1e-4),
                    ..standard
                },
                IntervalSettings {
                    lowest: x,
                    ..standard
                },
                IntervalSettings {
                    highest: x,
                    ..standard
                },
            ] {
                let _ = analyse(&sound, 0.01, 0.05, &settings);
            }
        }
    }
}
