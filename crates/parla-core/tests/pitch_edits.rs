//! What a person does with a pitch contour and with pulses, against Praat: `parity/scripts/measure_pitch_edits.praat`,
//! with the commands of its PitchEditor from `parity/praat/pitch_editor.cpp`, and `measure_pulse_edits.praat`.
mod common;
use common::{expected, read, read_wav, recordings, Check};
use parla_core::{
    pitch::{
        analyse, Candidate, Correction, Move, Origin, PathFinder, Pitch, PitchChange, PitchEdits,
        PitchFrame, PitchMethod, PitchSettings, Step,
    },
    pulses::{PulseChange, PulseEdits, Pulses},
    voice::{self, VoiceSettings},
    Sampled,
};

fn settings(analysis: usize) -> PitchSettings {
    let standard = PitchSettings::standard;
    match analysis {
        1 => standard(PitchMethod::RawAc),
        2 => PitchSettings {
            time_step: Some(0.01),
            ..standard(PitchMethod::FilteredAc)
        },
        _ => PitchSettings {
            time_step: Some(0.007),
            floor: 60.0,
            ceiling: 1000.0,
            max_candidates: 20,
            silence_threshold: 0.01,
            voicing_threshold: 0.2,
            octave_cost: 0.002,
            octave_jump_cost: 0.01,
            voiced_unvoiced_cost: 0.01,
            ..standard(PitchMethod::RawCc)
        },
    }
}

/// One change after another, as the app does it: only the edits are kept.
struct Editor<'a> {
    measured: &'a Pitch,
    edits: PitchEdits,
}

impl Editor<'_> {
    fn change(&mut self, change: PitchChange) {
        self.edits = self
            .measured
            .change(&self.edits, change, 0.01)
            .unwrap()
            .edits;
    }

    fn step(&mut self, by: Move, from: f64, to: f64) {
        self.change(PitchChange::Move { by, from, to });
    }

    fn pitch(&self) -> Pitch {
        self.measured.edited(&self.edits).unwrap().0
    }
}

/// The place of the candidate nearest to a frequency: the first of equal ones, as in Praat.
fn nearest(frame: &PitchFrame, frequency: f64) -> usize {
    let distance = |c: &Candidate| (c.frequency - frequency).abs();
    let all = frame.candidates.iter().enumerate();
    all.min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)))
        .unwrap()
        .0
}

/// What the script does under this number.
fn done(number: usize, measured: &Pitch, duration: f64) -> Pitch {
    let mut editor = Editor {
        measured,
        edits: PitchEdits::default(),
    };
    let (t1, t2, t3) = (0.2 * duration, 0.7 * duration, 0.45 * duration);
    let finder = PathFinder::default();
    let mut pitch = measured.clone();
    match number {
        0 => {}
        1 => {
            editor.step(Move::Unvoice, 0.0, t1 - 1e-7);
            editor.step(Move::Unvoice, t2 + 1e-7, duration);
            return editor.pitch();
        }
        2..=6 => {
            let by = [
                Move::OctaveUp,
                Move::OctaveDown,
                Move::FifthUp,
                Move::FifthDown,
                Move::Unvoice,
            ][number - 2];
            editor.step(by, t1, t2);
            return editor.pitch();
        }
        7..=10 => {
            editor.step(Move::OctaveUp, 0.0, duration);
            editor.step(Move::FifthDown, t1, duration);
            editor.step(Move::OctaveDown, 0.0, t2);
            editor.step(Move::OctaveDown, t1, t2);
            editor.step(Move::Unvoice, t3, t2);
            editor.step(Move::OctaveUp, 0.0, duration);
            for i in 1..=measured.frames.len() / 5 {
                let frame = 5 * i - 1;
                let candidate = nearest(&measured.frames[frame], 180.0);
                editor.change(PitchChange::Choose { frame, candidate });
            }
            let steps = [
                Step::KillOctaveJumps,
                Step::Interpolate,
                Step::Smooth { bandwidth: 7.0 },
            ];
            editor.edits.steps = steps[..number - 7].to_vec();
            return editor.pitch();
        }
        11 => return measured.without_octave_jumps(),
        12 => return measured.interpolated(),
        13 => return measured.smooth(10.0).unwrap(),
        14 | 15 => {
            pitch.set_ceiling(170.0).unwrap();
            if number == 15 {
                editor.measured = &pitch;
                editor.step(Move::OctaveDown, 0.0, duration);
                return editor.pitch();
            }
        }
        16 => pitch.find_path(&finder).unwrap(),
        17 | 18 => {
            pitch
                .find_path(&PathFinder {
                    silence_threshold: 0.1,
                    voicing_threshold: 0.6,
                    octave_cost: 0.1,
                    octave_jump_cost: 0.1,
                    voiced_unvoiced_cost: 0.4,
                    ceiling: 250.0,
                    ..finder
                })
                .unwrap();
            if number == 18 {
                pitch
                    .find_path(&PathFinder {
                        silence_threshold: 0.0,
                        voicing_threshold: 0.2,
                        octave_cost: 0.01,
                        octave_jump_cost: 0.0,
                        voiced_unvoiced_cost: 0.0,
                        ceiling: 150.0,
                        pull_formants: true,
                    })
                    .unwrap();
            }
        }
        other => panic!("unknown number {other}"),
    }
    pitch
}

#[test]
fn contours_agree_with_praat() {
    let mut voicing = Check::new("voiced or not", 0.0);
    let mut frequency = Check::new("frequency, relative", 1e-6);
    let mut strength = Check::new("strength", 1e-6);
    let mut slopes = Check::new("slopes, relative", 1e-6);
    for name in recordings() {
        let sound = read_wav(&name);
        let duration = sound.axis.xmax;
        let lines = expected("pitch_edits", &name);
        let mut analyses = 0;
        for part in lines.chunk_by(|_, next| next.key != "analysis") {
            analyses += 1;
            let measured = analyse(&sound, &settings(part[0].index(0))).unwrap();
            let mut number = 0;
            let mut pitch = measured.clone();
            for line in &part[1..] {
                let v = &line.values;
                let place = || format!("{name}, analysis {analyses}, change {number}");
                match line.key.as_str() {
                    "do" => {
                        number = line.index(0);
                        pitch = done(number, &measured, duration);
                    }
                    "f" => {
                        assert_eq!(v.len(), pitch.frames.len(), "{}", place());
                        for (i, &praat) in v.iter().enumerate() {
                            let place = || format!("{}, frame {i}", place());
                            let ours = pitch.hertz(i).unwrap_or(0.0);
                            voicing.absolute(f64::from(ours > 0.0), f64::from(praat > 0.0), place);
                            frequency.relative(ours, praat, place);
                        }
                    }
                    "strength" => {
                        for (frame, &praat) in pitch.frames.iter().zip(v) {
                            strength.absolute(frame.candidates[0].strength, praat, place);
                        }
                    }
                    "slopes" => {
                        let ours = pitch.slopes(0.0, 0.0);
                        for (i, &praat) in v.iter().enumerate() {
                            let ours = ours.map(|s| match i {
                                4 => s.without_octave_jumps,
                                i => s.absolute[i],
                            });
                            // Of a steady tone the slope is rounding: 0.01 per second is what an error of 1e-6 in the
                            // frequencies can make.
                            let size = praat.abs().max(0.01);
                            slopes.optional(
                                ours.map(|s| 1.0 + s / size),
                                1.0 + praat / size,
                                place,
                            );
                        }
                        if number == 1 {
                            // Nothing outside this range is voiced, so its slopes are the same.
                            let (from, to) = (0.2 * duration - 1e-7, 0.7 * duration + 1e-7);
                            let part = measured.slopes(from, to);
                            assert_eq!(part, ours, "{}", place());
                        }
                    }
                    other => panic!("unexpected line {other}"),
                }
            }
            assert_eq!(number, 18);
        }
        assert_eq!(analyses, 3);
    }
    Check::finish_all([voicing, frequency, strength, slopes]);
}

#[test]
fn files_are_those_of_praat() {
    for name in ["short", "noise_burst"] {
        let long = read(&format!("expected/pitch_edits/{name}.long.Pitch"));
        let short = read(&format!("expected/pitch_edits/{name}.short.Pitch"));
        let pitch = Pitch::from_praat(&long).unwrap();
        assert_eq!(Pitch::from_praat(&short), Ok(pitch.clone()));
        assert_eq!(pitch.to_praat(false).as_bytes(), long);
        assert_eq!(pitch.to_praat(true).as_bytes(), short);
        let settings = PitchSettings {
            time_step: Some(0.02),
            ..settings(1)
        };
        let ours = analyse(&read_wav(name), &settings).unwrap();
        assert_eq!(
            (ours.axis.nx, ours.ceiling, ours.max_candidates),
            (pitch.axis.nx, pitch.ceiling, pitch.max_candidates)
        );
        assert_eq!(Pitch::from_praat(ours.to_praat(true).as_bytes()), Ok(ours));

        for length in 0..short.len() - 1 {
            assert!(
                Pitch::from_praat(&short[..length]).is_err()
                    || short[length] == b'\n'
                    || length > short.len() - 20
            );
        }
    }
    for text in [
        "",
        "abc",
        "File type = \"ooTextFile\" Object class = \"TextGrid\" 0 1",
        "\"ooTextFile\" \"Pitch 1\" 1 0 1 1 1 1 1 1 1 1 1",
        "\"ooTextFile\" \"Pitch 1\" 0 1 99999999999 1 1 1 1 1 1 1 1",
    ] {
        assert!(Pitch::from_praat(text.as_bytes()).is_err(), "{text}");
    }
    let binary = Pitch::from_praat(b"ooBinaryFile\x05Pitch");
    assert!(binary.unwrap_err().to_string().contains("as a text file"));
}

/// Two candidates and the voiceless one in each of ten frames of 10 ms.
fn simple(step: f64, factor: f64) -> Pitch {
    let candidate = |frequency, strength| Candidate {
        frequency,
        strength,
    };
    let nx = (0.1 / step).round() as usize;
    Pitch {
        axis: Sampled {
            xmin: 0.0,
            xmax: 0.1,
            nx,
            dx: step,
            x1: 0.5 * step,
        },
        ceiling: 600.0,
        max_candidates: 3,
        frames: vec![
            PitchFrame {
                intensity: 1.0,
                candidates: vec![
                    candidate(100.0 * factor, 0.9),
                    candidate(0.0, 0.0),
                    candidate(200.0 * factor, 0.95),
                ],
            };
            nx
        ],
    }
}

#[test]
fn corrections_are_kept_apart_from_the_analysis() {
    let pitch = simple(0.01, 1.0);
    let none = PitchEdits::default();
    let step = |edits: &PitchEdits, by, from, to| {
        let change = PitchChange::Move { by, from, to };
        pitch.change(edits, change, 0.01).unwrap()
    };
    let up = step(&none, Move::OctaveUp, 0.02, 0.05);
    assert_eq!(
        (up.edits.corrections.len(), up.changed, up.without),
        (3, 3, 0)
    );
    let (edited, origins) = pitch.edited(&up.edits).unwrap();
    assert_eq!(edited.hertz(1), Some(100.0));
    assert_eq!(edited.hertz(2), Some(200.0));
    assert_eq!(
        origins.iter().filter(|&&o| o == Origin::Corrected).count(),
        3
    );
    // There is nothing above.
    let again = step(&up.edits, Move::OctaveUp, 0.0, 0.1);
    assert_eq!((again.changed, again.without), (7, 3));
    // Back to what was measured, by itself or by order.
    for by in [Move::OctaveDown, Move::Measured] {
        let down = step(&up.edits, by, 0.0, 0.05);
        assert_eq!(down.edits, none, "{by:?}");
    }
    let unvoiced = step(&up.edits, Move::Unvoice, 0.0, 0.1).edits;
    assert_eq!(pitch.edited(&unvoiced).unwrap().0.hertz(2), None);
    // The strongest one, less the cost of an octave.
    let voiced = step(&unvoiced, Move::Voice, 0.0, 0.1);
    assert_eq!(pitch.edited(&voiced.edits).unwrap().0.hertz(2), Some(200.0));
    assert_eq!(step(&voiced.edits, Move::Voice, 0.0, 0.1).changed, 0);
    for (frame, candidate) in [(0, 3), (10, 0), (usize::MAX, 0)] {
        let change = PitchChange::Choose { frame, candidate };
        assert!(pitch.change(&none, change, 0.01).is_err());
    }
}

#[test]
fn corrections_follow_another_analysis() {
    let pitch = simple(0.01, 1.0);
    let up = PitchChange::Move {
        by: Move::OctaveUp,
        from: 0.02,
        to: 0.05,
    };
    let edits = pitch.change(&PitchEdits::default(), up, 0.01).unwrap();
    let corrections = edits.edits.corrections;
    assert_eq!(pitch.fitting(&corrections), (corrections.clone(), vec![]));

    let times = |pitch: &Pitch, corrections: &[Correction]| -> Vec<usize> {
        let choices = pitch.choices(corrections).unwrap();
        (0..choices.len()).filter(|&i| choices[i] > 0).collect()
    };
    // Frames closer together: no holes, and nothing beside the stretch from 0.02 to 0.05.
    let finer = simple(0.0025, 1.02);
    assert!(finer.choices(&corrections).is_err());
    let (fitting, lost) = finer.fitting(&corrections);
    assert_eq!(lost, []);
    assert_eq!(times(&finer, &fitting), (8..20).collect::<Vec<_>>());
    // Further apart: the correction at 0.025 is not lost, although no frame has its centre there.
    let coarser = simple(0.02, 0.98);
    let (fitting, lost) = coarser.fitting(&corrections[..1]);
    assert_eq!((times(&coarser, &fitting), lost), (vec![1], vec![]));
    // Frames whose centres are where the stretches meet belong to the later one.
    // Exact numbers, so that they meet in the last digit.
    let exact = simple(1.0 / 128.0, 1.0);
    let up = PitchChange::Move {
        by: Move::OctaveUp,
        from: 2.0 / 128.0,
        to: 5.0 / 128.0,
    };
    let edits = exact.change(&PitchEdits::default(), up, 0.01).unwrap();
    let mut shifted = exact.clone();
    shifted.axis.x1 = 0.0;
    let (fitting, lost) = shifted.fitting(&edits.edits.corrections);
    assert_eq!((times(&shifted, &fitting), lost), (vec![2, 3, 4], vec![]));
    // An analysis that has nothing like it.
    let other = simple(0.01, 0.9);
    assert_eq!(other.fitting(&corrections), (vec![], corrections.clone()));
    // Cut out, or beyond the end.
    for (from, to) in [(0.03, 0.03), (0.5, 0.51), (f64::NAN, 0.02)] {
        let gone = Correction {
            from,
            to,
            frequency: 200.0,
        };
        assert_eq!(pitch.fitting(&[gone]).1.len(), 1, "{from}");
        assert!(pitch.choices(&[gone]).is_err());
    }
}

#[test]
fn half_an_octave_is_praats_number() {
    // 0.7071, not the square root of a half: `Pitch_killOctaveJumps`.
    for (second, expected) in [(70.7101, 70.7101), (70.7099, 141.4198)] {
        let mut pitch = simple(0.01, 1.0);
        for frame in &mut pitch.frames[1..] {
            frame.candidates[0].frequency = 0.0;
        }
        pitch.frames[5].candidates[0].frequency = second;
        assert_eq!(pitch.without_octave_jumps().hertz(5), Some(expected));
    }
}

#[test]
fn pulses_agree_with_praat() {
    let mut count = Check::new("numbers of pulses, periods and breaks", 0.0);
    let mut time = Check::new("time, s", 1e-7);
    let mut measures = Check::new("periods, jitter and shimmer, relative", 1e-5);
    for name in recordings() {
        let sound = read_wav(&name);
        let duration = sound.axis.xmax;
        let settings = VoiceSettings::default();
        let voice = voice::analyse(&sound, &settings).unwrap();
        let mut edits = PulseEdits::default();
        let mut pulses = voice.pulses().clone();
        let mut number = 0;
        for line in expected("pulse_edits", &name) {
            let v = &line.values;
            let place = || format!("{name}, change {number}");
            match line.key.as_str() {
                "do" => {
                    number = line.index(0);
                    let t = |part: f64| part * duration;
                    let remove = |from, to| PulseChange::Remove {
                        from: t(from),
                        to: t(to),
                    };
                    let changes = match number {
                        0 => vec![],
                        1 => vec![remove(0.4, 0.45)],
                        2 => [t(0.55), t(0.55), 0.0].map(PulseChange::RemoveNear).into(),
                        3 => [t(0.42), t(0.55), t(0.42) + 0.008, t(0.9999)]
                            .map(PulseChange::Add)
                            .into(),
                        _ => vec![remove(0.41, 0.42), PulseChange::RemoveNear(t(0.55))],
                    };
                    for change in changes {
                        edits = voice.pulses().change(&edits, change).unwrap().edits;
                    }
                    pulses = voice.pulses().edited(&edits).unwrap();
                }
                "times" => {
                    count.absolute(pulses.times.len() as f64, v.len() as f64, place);
                    for (&ours, &praat) in pulses.times.iter().zip(v) {
                        time.absolute(ours, praat, place);
                    }
                }
                "report" => {
                    let r = voice.report_with(&sound, &pulses, v[0], v[1]);
                    // Praat's range of places for no pulses at all is 0 to 0, which it counts as one.
                    let praats_pulses = match pulses.times.is_empty() {
                        true => v[2] - 1.0,
                        false => v[2],
                    };
                    for (ours, praat) in [
                        (r.pulses, praats_pulses),
                        (r.periods, v[3]),
                        (r.voice_breaks, v[4]),
                    ] {
                        count.absolute(ours as f64, praat, place);
                    }
                    for (i, (ours, &praat)) in [
                        r.mean_period,
                        r.sd_period,
                        r.jitter_local,
                        r.jitter_local_absolute,
                        r.jitter_rap,
                        r.jitter_ppq5,
                        r.jitter_ddp,
                        r.shimmer_local,
                        r.shimmer_local_db,
                        r.shimmer_apq3,
                        r.shimmer_apq5,
                        r.shimmer_apq11,
                        r.shimmer_dda,
                    ]
                    .into_iter()
                    .zip(&v[5..])
                    .enumerate()
                    {
                        measures.optional(ours, praat, || format!("{}, measure {i}", place()));
                    }
                }
                other => panic!("unexpected line {other}"),
            }
        }
        assert_eq!(number, 4);
    }
    Check::finish_all([count, time, measures]);
}

#[test]
fn pulse_edits_are_kept_apart_from_the_analysis() {
    let pulses = |times: &[f64]| Pulses {
        xmin: 0.0,
        xmax: 1.0,
        times: times.to_vec(),
    };
    let measured = pulses(&[0.1, 0.11, 0.12, 0.13]);
    let change = |edits: &PulseEdits, change| measured.change(edits, change).unwrap();
    let none = PulseEdits::default();
    // Added and gone again; removed and put back at the same place.
    let added = change(&none, PulseChange::Add(0.115)).edits;
    assert_eq!(change(&added, PulseChange::RemoveNear(0.1151)).edits, none);
    let removed = change(&none, PulseChange::RemoveNear(0.1201)).edits;
    assert_eq!(removed.removed, [0.12]);
    assert_eq!(change(&removed, PulseChange::Add(0.12)).edits, none);
    assert_eq!(change(&none, PulseChange::Add(0.12)).changed, 0);

    // A pulse that is moved: the measured one is removed and another added near it.
    let moved = change(&removed, PulseChange::Add(0.1205)).edits;
    assert_eq!(measured.fitting(&moved), (moved.clone(), vec![]));
    // Another analysis finds them a little elsewhere, and one that had to be added before.
    let other = pulses(&[0.1003, 0.1102, 0.1204, 0.1303, 0.1405]);
    assert!(other.edited(&moved).is_err());
    let edits = PulseEdits {
        removed: vec![0.12, 0.5],
        added: vec![0.1125, 0.14],
    };
    let (fitting, lost) = other.fitting(&edits);
    assert_eq!((fitting.removed, fitting.added), (vec![0.1204], vec![]));
    assert_eq!(lost, [0.5]);

    for x in [f64::NAN, f64::INFINITY] {
        assert!(measured.change(&none, PulseChange::Add(x)).is_err());
        let range = PulseChange::Remove { from: 0.0, to: x };
        assert!(measured.change(&none, range).is_err());
    }
    assert_eq!(pulses(&[]).fitting(&edits).1.len(), 2);
    let nothing = pulses(&[]).change(&none, PulseChange::RemoveNear(0.3));
    assert_eq!(nothing.unwrap().changed, 0);
}

#[test]
fn unusual_input_gives_a_result_or_an_error() {
    let candidate = |frequency| Candidate {
        frequency,
        strength: 0.5,
    };
    let numbers = [f64::NAN, f64::INFINITY, -1.0, 0.0, 1e-300, 100.0, 1e300];
    for a in numbers {
        for b in numbers {
            let mut pitch = simple(0.01, 1.0);
            pitch.frames[3].candidates[0] = candidate(a);
            pitch.frames[4].candidates[0] = candidate(b);
            for by in [Move::OctaveUp, Move::Unvoice, Move::Voice, Move::Measured] {
                let change = PitchChange::Move {
                    by,
                    from: 0.0,
                    to: 1.0,
                };
                let _ = pitch.change(&PitchEdits::default(), change, 0.01);
                let change = PitchChange::Move { by, from: a, to: b };
                let _ = pitch.change(&PitchEdits::default(), change, a);
            }
            let _ = pitch.smooth(a);
            pitch.slopes(a, b);
            let _ = pitch.set_ceiling(a);
            let _ = pitch.find_path(&PathFinder {
                ceiling: b,
                octave_cost: a,
                pull_formants: true,
                ..Default::default()
            });
        }
    }
}
