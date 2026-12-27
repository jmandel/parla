//! Compared with the lab's own programs, run in Octave (parity/trials). `session/` is what they left on disk, so this
//! also tests reading files that were not written by this crate.
use praatrs_trials::{
    free_speech::{self, CheckError, Checked, EdgeInput},
    mat::{self, Event, Limits, Value, Wanted},
    wave_viewer::{self, PitchLimits, Tracks, Window},
};

fn load(name: &str) -> Vec<(String, Value)> {
    let path = format!(
        "{}/../../parity/trials/session/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = std::fs::read(path).unwrap();
    let mut all = Vec::new();
    mat::read(
        &bytes[..],
        Limits::default(),
        &|_| Wanted::Keep,
        &mut |event| {
            if let Event::Variable { name, value } = event {
                all.push((name, value));
            }
            Ok(())
        },
    )
    .unwrap();
    all
}

fn variable(name: &str, file: &str) -> Value {
    load(file).into_iter().find(|v| v.0 == name).unwrap().1
}

fn numbers<'a>(v: &'a Value, path: &[&str]) -> &'a [f64] {
    v.at(path).and_then(Value::as_numbers).unwrap_or(&[])
}

/// Largest difference; the same places must be NaN.
fn difference(a: &[f64], b: &[f64], what: &str) -> f64 {
    assert_eq!(a.len(), b.len(), "{what}");
    a.iter().zip(b).fold(0.0, |max: f64, (x, y)| {
        assert_eq!(x.is_nan(), y.is_nan(), "{what}");
        if x.is_nan() {
            max
        } else {
            max.max((x - y).abs())
        }
    })
}

#[test]
fn tracks_and_data_values_equal_those_of_the_lab() {
    let data = variable("data", "data.mat");
    let values = variable("dataVals", "dataVals.mat");
    let (Value::Struct(data), Value::Struct(values)) = (data, values) else {
        panic!("not struct arrays")
    };
    let errors = variable("errors", "errors.mat");
    assert_eq!((data.len(), values.len()), (10, 10));
    let mut largest = [0.0f64; 5];
    for i in 0..data.len() {
        let y = data.get(i, "signalIn").unwrap().as_numbers().unwrap();
        let trial = load(&format!("trials/{}.mat", i + 1));
        let get = |name: &str| &trial.iter().find(|v| v.0 == name).unwrap().1;
        let (sigmat, params) = (get("sigmat"), get("trialparams"));
        let setting = |name| numbers(params, &["sigproc_params", name])[0];
        let (rate, threshold) = (setting("fs"), setting("ampl_thresh4voicing"));
        let window = params.at(&["sigproc_params", "ms_framespec_form"]).unwrap();
        let window = Window::from_name(&window.as_text().unwrap()).unwrap();
        let mut keep = |k: usize, d: f64| largest[k] = largest[k].max(d);

        let amplitude = wave_viewer::amplitude(y, rate);
        if sigmat.get("ampl").is_some() {
            keep(
                0,
                difference(&amplitude, numbers(sigmat, &["ampl"]), "amplitude"),
            );
        }
        let mut tracks = Tracks::new(y, rate, window, setting("preemph")).unwrap();
        tracks.require(y, rate, 7..=20, |_| true).unwrap();
        keep(
            1,
            difference(&tracks.times, numbers(sigmat, &["ftrack_taxis"]), "times"),
        );
        let at_frames: Vec<f64> = tracks
            .times
            .iter()
            .map(|t| wave_viewer::amplitude_at(&amplitude, rate, *t))
            .collect();
        let track = |n: usize| -> Vec<f64> {
            let frames = tracks.at(setting("nlpc") as usize);
            let value = |(f, a): (&wave_viewer::Frame, &f64)| {
                if *a < threshold {
                    f64::NAN
                } else {
                    f.frequency[n]
                }
            };
            frames.iter().zip(&at_frames).map(value).collect()
        };
        let (f1, f2) = (track(0), track(1));
        let interleaved: Vec<f64> = f1.iter().zip(&f2).flat_map(|(a, b)| [*a, *b]).collect();
        keep(
            2,
            difference(&interleaved, numbers(sigmat, &["ftrack"]), "formants"),
        );
        let (times, mut f0) = wave_viewer::pitch(y, rate, PitchLimits::default()).unwrap();
        for (f, t) in f0.iter_mut().zip(&times) {
            if wave_viewer::amplitude_at(&amplitude, rate, *t) < threshold {
                *f = f64::NAN;
            }
        }
        keep(
            1,
            difference(&times, numbers(sigmat, &["pitch_taxis"]), "times of pitch"),
        );
        keep(3, difference(&f0, numbers(sigmat, &["pitch"]), "pitch"));

        // The vowel.
        let mut events = numbers(params, &["event_params", "user_event_times"]).to_vec();
        events.sort_by(f64::total_cmp);
        let bad = numbers(params, &["event_params", "is_good_trial"]) == [0.0];
        let input = EdgeInput {
            amplitude: &amplitude,
            rate,
            times: &tracks.times,
            frame_amplitude: &at_frames,
            threshold,
        };
        let onset = events.first().copied();
        let onset = onset.unwrap_or_else(|| free_speech::onset_from_amplitude(&input).unwrap().0);
        let offset = match events.len() {
            0 | 1 => free_speech::offset_from_amplitude(&input, onset).unwrap(),
            n => events[n - 1],
        };
        let theirs = |name| values.get(i, name).unwrap().as_numbers().unwrap();
        let mine = |bad: bool, all: &[f64], times: &[f64]| -> Vec<f64> {
            let part = free_speech::frames_between(times.len(), |i| times[i], onset, offset);
            if bad {
                vec![]
            } else {
                all[part].to_vec()
            }
        };
        let (v1, v2) = (mine(bad, &f1, &tracks.times), mine(bad, &f2, &tracks.times));
        difference(&v1, theirs("f1"), "vowel F1");
        difference(&v2, theirs("f2"), "vowel F2");
        difference(&mine(bad, &f0, &times), theirs("f0"), "vowel f0");
        let sample_times: Vec<f64> = (0..amplitude.len()).map(|i| i as f64 / rate).collect();
        let vowel_samples = mine(bad, &sample_times, &sample_times);
        keep(
            0,
            difference(
                &mine(bad, &amplitude, &sample_times),
                theirs("int"),
                "vowel amplitude",
            ),
        );
        keep(
            1,
            difference(&vowel_samples, theirs("ampl_taxis"), "vowel times"),
        );
        let duration = if bad { vec![] } else { vec![offset - onset] };
        keep(4, difference(&duration, theirs("dur"), "duration"));

        // The rules.
        let checked = Checked {
            bad,
            f1: &v1,
            f2: &v2,
            first: vowel_samples.first().copied().unwrap_or(0.0),
            last: vowel_samples.last().copied().unwrap_or(0.0),
            duration: offset - onset,
            stimulus: Some(0.7),
        };
        let list = match free_speech::check(&checked) {
            None => "goodTrials",
            Some(CheckError::Bad) => "badTrials",
            Some(CheckError::MissingFormants) => "nanFTrials",
            Some(CheckError::Early) => "earlyTrials",
            Some(CheckError::Short) => "shortTrials",
            Some(CheckError::Long) => "longTrials",
            Some(CheckError::JumpF1) => "jumpTrials_f1",
            Some(CheckError::JumpF2) => "jumpTrials_f2",
            Some(CheckError::Range) => "fishyTrials",
            Some(CheckError::Late) => "lateTrials",
        };
        assert!(
            numbers(&errors, &[list]).contains(&(i as f64 + 1.0)),
            "trial {}: {list}",
            i + 1
        );
    }
    println!("largest differences: amplitude, times, formants, pitch, duration: {largest:?}");
    assert!(largest[0] < 1e-12, "amplitude {}", largest[0]);
    assert!(largest[1] < 1e-12, "times {}", largest[1]);
    assert_eq!(largest[2], 0.0, "formants");
    assert_eq!(largest[3], 0.0, "pitch");
    assert!(largest[4] < 1e-12, "duration {}", largest[4]);
}
