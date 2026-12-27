//! The ceiling chosen anew for each moment, against Praat: `parity/scripts/measure_formant_path.praat`.
mod common;
use common::{expected, read_wav, recordings, Check, Line};
use parla_core::{
    formant::{
        AutomaticCeiling, CeilingChoice, FormantMethod, FormantSettings, PathFinder, TrackFit,
    },
    formant_path::{
        candidates, ceilings, compute, compute_stresses, stretches, Candidates, FormantPath, Plan,
    },
    resample::resample,
    Error, Sampled, Sound,
};

/// The path finders of the script.
fn finders() -> [PathFinder; 3] {
    let standard = PathFinder::default();
    [
        standard.clone(),
        PathFinder {
            q_weight: 0.5,
            frequency_change_weight: 0.8,
            stress_weight: 0.3,
            ceiling_change_weight: 0.2,
            intensity_modulation_step: 3.0,
            window_length: 0.05,
            fit: TrackFit {
                coefficients: vec![4, 3, 2],
                power: 1.5,
            },
        },
        PathFinder {
            q_weight: 0.0,
            stress_weight: 0.0,
            ceiling_change_weight: 0.0,
            fit: TrackFit {
                coefficients: vec![3, 3],
                power: 1.0,
            },
            ..standard
        },
    ]
}

fn settings(line: &Line) -> FormantSettings {
    let v = &line.values;
    FormantSettings {
        time_step: Some(v[1]),
        max_formants: v[2],
        ceiling: v[3],
        window_length: v[4],
        pre_emphasis_from: v[5],
        method: match line.index(0) {
            3 => FormantMethod::Robust,
            _ => FormantMethod::Burg,
        },
        automatic_ceiling: Some(AutomaticCeiling {
            step: v[6],
            steps: line.index(7),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Praat's path: end times and labels. A label above the number of candidates is the ceiling itself.
fn praats_path(line: &Line, axis: &Sampled, ceilings: &[f64]) -> Vec<usize> {
    let intervals = line.values.as_chunks::<2>().0;
    let candidate = |t: f64| {
        let interval = intervals.iter().find(|i| t < i[0]);
        let label = interval.or(intervals.last()).unwrap()[1];
        let ceiling = |c: &f64| (c / label - 1.0).abs() < 1e-12;
        match ceilings.iter().position(ceiling) {
            Some(i) => i,
            None => label as usize - 1,
        }
    };
    (0..axis.nx).map(|i| candidate(axis.x(i))).collect()
}

#[test]
fn agrees_with_praat() {
    let mut frequencies = Check::new("ceilings", 1e-12);
    let mut stress = Check::new("stress of a range", 1e-5);
    let mut best = Check::new("best ceiling", 1e-12);
    let mut paths = Check::new("candidate in the path", 0.0);
    let mut edges = Check::new("times where the path changes, s", 1e-9);
    let mut intensity = Check::new("frame intensity", 1e-6);
    let mut count = Check::new("number of formants", 0.0);
    let mut frequency = Check::new("frequency, relative", 1e-6);
    let mut bandwidth = Check::new("bandwidth, relative", 1e-5);
    let mut costs = Check::new("costs of paths", 1e-6);
    let mut quality = Check::new("frequency / bandwidth", 1e-5);
    let mut around = Check::new("stress around frames", 1e-5);
    for name in recordings() {
        let sound = read_wav(&name);
        let lines = expected("formant_path", &name);
        let mut number = 0;
        let name = &name;
        for part in lines.chunk_by(|_, next| next.key != "setting") {
            number += 1;
            let settings = settings(&part[0]);
            let ceilings = ceilings(&sound, &settings).unwrap();
            assert_eq!(ceilings.len(), part[1].values.len());
            for (ours, &praat) in ceilings.iter().zip(&part[1].values) {
                frequencies.relative(*ours, praat, || format!("{name}, setting {number}"));
            }
            let formants = candidates(&sound, &settings, &ceilings).unwrap();
            let all = Candidates::new(&ceilings, &formants).unwrap();
            let finders = finders().map(|finder| {
                let stresses = all.stresses(&finder).unwrap();
                let costs = all.find(&finder, &stresses).unwrap().costs;
                let path =
                    FormantPath::new(ceilings.clone(), formants.clone(), Some(&finder)).unwrap();
                (path, stresses, costs)
            });
            let path = &finders[0].0;
            let axis = formants[0].axis;

            let mut fit = TrackFit::default();
            let mut stresses = Vec::new();
            let mut last_path = Vec::new();
            let mut sets = 0;
            // The place of the line among those with the same keyword that follow each other.
            let (mut next, mut previous) = (0, "");
            for line in &part[2..] {
                let v = &line.values;
                if line.key != previous {
                    (next, previous) = (0, &line.key);
                }
                let row = next;
                next += 1;
                let place = move || format!("{name}, setting {number}, {} {row}", line.key);
                match line.key.as_str() {
                    "fit" => {
                        fit.coefficients = v.iter().map(|&n| n as usize).collect();
                    }
                    "stresses" => {
                        fit.power = v[2];
                        stresses = path.stresses(v[0], v[1], &fit).unwrap();
                        let ours =
                            FormantPath::best(&stresses).map_or(ceilings[0], |i| ceilings[i]);
                        // Praat always takes the first ceiling if that has no stress.
                        let praat = match stresses[0].stress {
                            Some(_) => v[3],
                            None => ours,
                        };
                        best.relative(ours, praat, place);
                    }
                    "stress" => {
                        for (ours, &praat) in stresses.iter().zip(v) {
                            stress.optional(ours.stress, praat, place);
                        }
                    }
                    "each" => {
                        let ours = &stresses[row];
                        let ours = ours.each.iter().chain(&ours.up_to[1..]);
                        assert_eq!(ours.clone().count(), v.len());
                        for (&ours, &praat) in ours.zip(v) {
                            // Printed with 12 decimals.
                            match ours {
                                Some(ours) if praat < 1e-6 => {
                                    stress.absolute(ours, praat, place);
                                }
                                ours => stress.optional(ours, praat, place),
                            }
                        }
                    }
                    "path1" | "path2" | "path3" => {
                        let path = &finders[line.key[4..].parse::<usize>().unwrap() - 1].0;
                        last_path = path.path(&[]).unwrap();
                        let praat = praats_path(line, &axis, &ceilings);
                        for (i, (&ours, praat)) in last_path.iter().zip(praat).enumerate() {
                            paths.absolute(ours as f64, praat as f64, || {
                                format!("{}, frame {i}", place())
                            });
                        }
                        let ours = stretches(&axis, &last_path);
                        if ours.len() == v.len() / 2 {
                            for (ours, praat) in ours.iter().zip(v.as_chunks::<2>().0) {
                                edges.absolute(ours.to, praat[0], place);
                            }
                        }
                    }
                    "frame" => {
                        let ours = &path.formant(&last_path).frames[row];
                        // Printed with 17 decimals, so the smallest have few digits.
                        if v[0] > 1e-9 {
                            intensity.relative(ours.intensity, v[0], place);
                        } else {
                            intensity.absolute(ours.intensity, v[0], place);
                        }
                        let praat = v[1..].chunks(2);
                        count.absolute(ours.formants.len() as f64, praat.len() as f64, place);
                        for (ours, praat) in ours.formants.iter().zip(praat) {
                            frequency.relative(ours.frequency, praat[0], place);
                            bandwidth.relative(ours.bandwidth, praat[1], place);
                        }
                    }
                    "costs1" | "costs2" | "around" | "quality" => {
                        for (i, &praat) in v.iter().enumerate() {
                            match line.key.as_str() {
                                "costs1" => costs.relative(finders[0].2[row][i], praat, place),
                                "costs2" => costs.relative(finders[1].2[row][i], praat, place),
                                "around" => around.optional(finders[1].1[row][i], praat, place),
                                _ => quality.relative(all.quality(row, i, 4), praat, place),
                            }
                        }
                    }
                    "set" => {
                        sets += 1;
                        let t = |part: f64| part * sound.axis.xmax;
                        let mut choices = vec![CeilingChoice {
                            from: t(0.4),
                            to: t(0.6),
                            candidate: 1,
                        }];
                        if sets == 2 {
                            choices.push(CeilingChoice {
                                from: t(0.5),
                                to: t(0.7),
                                candidate: 3,
                            });
                            let (from, to) = (t(0.1), t(0.45));
                            let stresses = path.stresses(from, to, &TrackFit::default());
                            choices.push(CeilingChoice {
                                from,
                                to,
                                candidate: FormantPath::best(&stresses.unwrap()).unwrap_or(0),
                            });
                        }
                        let ours = path.path(&choices).unwrap();
                        let praat = praats_path(line, &axis, &ceilings);
                        for (ours, praat) in ours.into_iter().zip(praat) {
                            paths.absolute(ours as f64, praat as f64, place);
                        }
                    }
                    "best" => {
                        let (from, to) = (0.31 * sound.axis.xmax, 0.55 * sound.axis.xmax);
                        let stresses = path.stresses(from, to, &TrackFit::default()).unwrap();
                        let candidate = FormantPath::best(&stresses).unwrap_or(0);
                        let i = axis.window(from, to).start + row;
                        let ours = &path.candidates()[candidate].frames[i];
                        assert_eq!(v[0], (i + 1) as f64);
                        edges.absolute(axis.x(i), v[1], place);
                        // Printed with one decimal.
                        let praat = v[v.len() - 1];
                        assert!(
                            (ceilings[candidate] - praat).abs() < 0.051,
                            "{}: {} but {praat}, {stresses:?}",
                            place(),
                            ceilings[candidate]
                        );
                        let praat = v[3..v.len() - 1].chunks(2);
                        count.absolute(ours.formants.len() as f64, praat.len() as f64, place);
                        for (ours, praat) in ours.formants.iter().zip(praat) {
                            frequency.relative(ours.frequency, praat[0], place);
                            bandwidth.relative(ours.bandwidth, praat[1], place);
                        }
                    }
                    other => panic!("unexpected line {other}"),
                }
            }
        }
        assert_eq!(number, 3);
    }
    Check::finish_all([
        frequencies,
        stress,
        best,
        paths,
        edges,
        intensity,
        count,
        frequency,
        bandwidth,
        costs,
        quality,
        around,
    ]);
}

fn standard() -> FormantSettings {
    FormantSettings {
        automatic_ceiling: Some(AutomaticCeiling::default()),
        ..Default::default()
    }
}

/// A few ceilings, with Burg's method and the robust one.
fn quick() -> [FormantSettings; 2] {
    let burg = FormantSettings {
        ceiling: 5000.0,
        time_step: Some(0.011),
        automatic_ceiling: Some(AutomaticCeiling {
            steps: 1,
            ..Default::default()
        }),
        ..Default::default()
    };
    let robust = FormantSettings {
        method: FormantMethod::Robust,
        ..burg.clone()
    };
    [burg, robust]
}

fn plan(sound: &Sound, settings: &FormantSettings) -> Plan {
    let ceilings = ceilings(sound, settings).unwrap();
    let resampled = ceilings.iter().map(|c| resample(sound, 2.0 * c, 50));
    Plan::new(
        sound,
        resampled.collect::<Result<_, _>>().unwrap(),
        settings,
    )
    .unwrap()
}

/// The results of jobs for so many frames each, and for an empty one.
fn divided(
    n: usize,
    longest: usize,
    compute: impl Fn(std::ops::Range<usize>) -> Vec<f64>,
) -> Vec<Vec<f64>> {
    let edges: Vec<usize> = (0..n).step_by(longest).chain([n, n]).collect();
    let parts = edges.windows(2).map(|edge| compute(edge[0]..edge[1]));
    parts.collect()
}

#[test]
fn jobs_give_the_same_bits_however_the_frames_are_divided() {
    let finder = &finders()[1];
    for name in ["sentence_female", "stereo_offset", "short", "silence"] {
        let sound = read_wav(name);
        for settings in quick() {
            let ceilings = ceilings(&sound, &settings).unwrap();
            let whole = candidates(&sound, &settings, &ceilings).unwrap();
            let plan = plan(&sound, &settings);
            let n = plan.frames();
            assert_eq!(n, 3 * whole[0].axis.nx);
            let all = Candidates::new(&ceilings, &whole).unwrap();
            let stresses = all.stresses(finder).unwrap();
            assert_eq!(all.windows(finder), Ok(n));
            for longest in [1, 7, 100, n] {
                let place = format!("{name}, {:?}, by {longest}", settings.method);
                let parts = divided(n, longest, |r| compute(&plan.job(r).unwrap()).unwrap());
                assert_eq!(plan.finish(&parts), Ok(whole.clone()), "{place}");
                assert!(plan.finish(&parts[1..]).is_err());
                let job = |r| compute_stresses(&all.stress_job(finder, r)).unwrap();
                let parts = divided(n, longest, job);
                assert_eq!(all.finish_stresses(&parts), Ok(stresses.clone()), "{place}");
                assert!(all.finish_stresses(&parts[1..]).is_err() || parts.len() == 2);
            }
        }
    }
}

#[test]
fn malformed_jobs_give_errors_not_panics() {
    let sound = read_wav("short");
    let settings = &quick()[1];
    let plan = plan(&sound, settings);
    let whole = candidates(&sound, settings, &ceilings(&sound, settings).unwrap()).unwrap();
    let ceilings = ceilings(&sound, settings).unwrap();
    let all = Candidates::new(&ceilings, &whole).unwrap();
    let frames = plan.job(1..5).unwrap();
    let stresses = all.stress_job(&finders()[1], 1..5);
    type Compute = fn(&[f64]) -> Result<Vec<f64>, Error>;
    for (job, compute) in [
        (frames, compute as Compute),
        (stresses, compute_stresses as Compute),
    ] {
        assert!(compute(&job).is_ok());
        assert_eq!(compute(&[]), Ok(vec![]));
        for length in 1..job.len().min(300) {
            // The end of a whole part is not an error.
            let _ = compute(&job[..length]);
        }
        assert!(compute(&job[..job.len() - 1]).is_err());
        for i in 0..40 {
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
}

#[test]
fn a_person_overrules_the_path_finder() {
    let sound = read_wav("sentence_female");
    let settings = &quick()[0];
    let ceilings = ceilings(&sound, settings).unwrap();
    let formants = candidates(&sound, settings, &ceilings).unwrap();
    let axis = formants[0].axis;
    let fixed = FormantPath::new(ceilings.clone(), formants.clone(), None).unwrap();
    // Without path finder the middle ceiling.
    assert_eq!(fixed.path(&[]), Ok(vec![1; axis.nx]));
    let choice = |from, to, candidate| CeilingChoice {
        from,
        to,
        candidate,
    };
    let path = fixed
        .path(&[choice(0.5, 0.8, 0), choice(0.7, 1.0, 2)])
        .unwrap();
    for (i, &candidate) in path.iter().enumerate() {
        let expected = match axis.x(i) {
            t if (0.7..1.0).contains(&t) => 2,
            t if (0.5..0.8).contains(&t) => 0,
            _ => 1,
        };
        assert_eq!(candidate, expected);
        assert_eq!(fixed.formant(&path).frames[i], formants[expected].frames[i]);
    }
    let changes = stretches(&axis, &path);
    let candidates: Vec<usize> = changes.iter().map(|s| s.candidate).collect();
    assert_eq!(candidates, [1, 0, 2, 1]);
    assert_eq!((changes[0].from, changes[3].to), (axis.xmin, axis.xmax));
    assert!(changes.windows(2).all(|s| s[0].to == s[1].from));
    assert!(fixed.path(&[choice(0.0, 0.0, 3)]).is_err());
}

/// Praat stops with a fault here: `parity/scripts/measure_formant_path.praat`.
#[test]
fn the_path_goes_on_through_silence() {
    let speech = read_wav("sentence_female");
    let mut sound = speech.clone();
    let n = sound.axis.nx;
    for channel in &mut sound.channels {
        channel[n / 3..n / 2].fill(0.0);
        channel[9 * n / 10..].fill(0.0);
    }
    let settings = &quick()[0];
    let path = |sound: &Sound| {
        let ceilings = ceilings(sound, settings).unwrap();
        let formants = candidates(sound, settings, &ceilings).unwrap();
        let path = FormantPath::new(ceilings, formants, Some(&PathFinder::default()));
        path.unwrap().path(&[]).unwrap()
    };
    let (ours, whole) = (path(&sound), path(&speech));
    assert_eq!(ours.len(), whole.len());
    // Nearly the same as in the whole recording, since silence changes how much the loudness counts.
    let nx = ours.len();
    for part in [0..nx / 3 - 10, nx / 2 + 10..9 * nx / 10 - 10] {
        let pairs = ours[part.clone()].iter().zip(&whole[part.clone()]);
        let different = pairs.filter(|(a, b)| a != b).count();
        assert!(10 * different < part.len(), "{different} of {}", part.len());
    }
    let silent = read_wav("silence");
    assert!(!path(&silent).is_empty());
}

#[test]
fn unusual_settings_give_a_result_or_an_error() {
    let sound = read_wav("short");
    let burg = &quick()[0];
    let run = |settings: &FormantSettings| -> Result<(), Error> {
        let ceilings = ceilings(&sound, settings)?;
        let formants = candidates(&sound, settings, &ceilings)?;
        let finder = settings.automatic_ceiling.clone().and_then(|a| a.finder);
        let path = FormantPath::new(ceilings, formants, finder.as_ref())?;
        path.path(&[])?;
        Ok(())
    };
    assert_eq!(run(burg), Ok(()));
    assert_eq!(run(&standard()), Ok(()));
    for method in [FormantMethod::BurgKeepAll, FormantMethod::SplitLevinson] {
        assert!(run(&FormantSettings {
            method,
            ..burg.clone()
        })
        .is_err());
    }
    for x in [f64::NAN, f64::INFINITY, -1.0, 0.0, 1e-9, 0.3, 1.0, 7.3, 1e9] {
        let change = |change: &dyn Fn(&mut FormantSettings)| {
            let mut settings = burg.clone();
            change(&mut settings);
            let _ = run(&settings);
        };
        let finder = |change: &dyn Fn(&mut PathFinder)| {
            let mut settings = burg.clone();
            let automatic = settings.automatic_ceiling.as_mut().unwrap();
            change(automatic.finder.as_mut().unwrap());
            let _ = run(&settings);
        };
        change(&|s| s.time_step = Some(x));
        change(&|s| s.max_formants = x);
        change(&|s| s.ceiling = x);
        change(&|s| s.window_length = x);
        change(&|s| s.pre_emphasis_from = x);
        change(&|s| s.automatic_ceiling.as_mut().unwrap().step = x);
        change(&|s| s.automatic_ceiling.as_mut().unwrap().steps = x as usize);
        finder(&|f| f.q_weight = x);
        finder(&|f| f.frequency_change_weight = x);
        finder(&|f| f.stress_weight = x);
        finder(&|f| f.ceiling_change_weight = x);
        finder(&|f| f.intensity_modulation_step = x);
        finder(&|f| f.window_length = x);
        finder(&|f| f.fit.power = x);
        finder(&|f| f.fit.coefficients = vec![x as usize; 2]);
        finder(&|f| f.fit.coefficients = vec![2; x.min(50.0) as usize]);
    }
}
