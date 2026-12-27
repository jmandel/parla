//! The files that the lab's own tools write, so that its scripts can go on from here.
use crate::{
    free_speech,
    mat::{self, Event, Limits, Struct, Value, Wanted},
    review::Desk,
    session::{Session, Settings, TrialSettings, VowelSettings},
    trial::Trial,
    wave_viewer::{self, PitchLimits},
    Error, Result,
};

/// The standard settings of `get_sigproc_defaults` (free-speech, MIT licence, copyright (c) 2015 Carrie Niziolek).
fn standard_parameters() -> Value {
    let names = [
        ("less narrowband", 18.0, 1.5),
        ("narrowband", 36.0, 3.0),
        ("more narrowband", 72.0, 3.0),
        ("broadband", 4.0, 0.8),
        ("more broadband", 2.0, 0.4),
    ];
    let column = |f: fn(&(&str, f64, f64)) -> f64| Value::row(names.iter().map(f).collect());
    let framespecs = Value::structure(vec![
        (
            "name".into(),
            Value::cells(names.iter().map(|n| Value::text(n.0)).collect()),
        ),
        ("ms_frame".into(), column(|n| n.1)),
        ("ms_frame_advance".into(), column(|n| n.2)),
    ]);
    let number = Value::number;
    let fields = [
        ("fs", number(16000.0)),
        ("ms_framespec_gram", Value::text("broadband")),
        ("ms_framespec_form", Value::text("narrowband")),
        ("all_ms_framespecs", framespecs),
        ("nfft", number(4096.0)),
        ("nlpc", number(13.0)),
        (
            "nlpc_choices",
            Value::row((7..=20).map(f64::from).collect()),
        ),
        ("nformants", number(2.0)),
        ("preemph", number(0.0)),
        ("preemph_range", Value::row(vec![-2.0, 3.0])),
        ("pitchlimits", Value::row(vec![75.0, 300.0])),
        ("yes_smooth_amplitude", number(0.0)),
        ("yes_autosetampl", number(0.0)),
        ("indices2regress", number(442.0)),
        ("ampl_thresh4voicing", number(0.0271)),
        ("wave_viewer_logshim", number(1.0)),
        ("yes_just_thresh", number(0.0)),
        ("ftrack_method", Value::text("praat")),
        ("ptrack_method", Value::text("praat")),
        ("ptrack_max_candidates", number(15.0)),
        ("ptrack_pitch_very_accurate_checkbox", Value::text("no")),
        ("ptrack_silence_thresh", number(0.03)),
        ("ptrack_voicing_thresh", number(0.45)),
        ("ptrack_octave_cost", number(0.01)),
        ("ptrack_octave_jump_cost", number(0.35)),
        ("ptrack_voiced_unvoiced_cost", number(0.14)),
    ];
    Value::structure(
        fields
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn set_parameters(p: &mut Value, used: &VowelSettings, rate: f64) {
    p.set("fs", Value::number(rate));
    p.set("nlpc", Value::number(used.nlpc as f64));
    p.set("preemph", Value::number(used.preemph));
    p.set("ampl_thresh4voicing", Value::number(used.threshold));
    p.set("ms_framespec_form", Value::text(used.window.name()));
}

fn is_struct(v: &Value) -> bool {
    matches!(v, Value::Struct(s) if s.len() == 1)
}

/// `trialparams` of a trial: what was in its file, with the present settings.
pub fn trial_parameters(session: &Session, trial: usize, settings: &Settings) -> Option<Value> {
    let t = session.trials.iter().find(|t| t.number == trial)?;
    let (used, own) = (settings.used(trial, &t.vowel), settings.trial(trial));
    let mut params = t
        .params
        .clone()
        .filter(is_struct)
        .unwrap_or_else(|| Value::structure(Vec::new()));
    let mut sigproc = params
        .get("sigproc_params")
        .filter(|v| is_struct(v))
        .or(session.params.as_ref().filter(|v| is_struct(v)))
        .cloned()
        .unwrap_or_else(standard_parameters);
    set_parameters(&mut sigproc, &used, t.rate);
    params.set("sigproc_params", sigproc);

    let mut events = params
        .get("event_params")
        .filter(|v| is_struct(v))
        .cloned()
        .unwrap_or_else(|| Value::structure(Vec::new()));
    events.set(
        "is_good_trial",
        Value::number(f64::from(u8::from(own.bad != Some(true)))),
    );
    let before = session.settings().trial(trial);
    if (before.onset, before.offset) != (own.onset, own.offset)
        || events.get("user_event_times").is_none()
    {
        let times: Vec<f64> = own.onset.into_iter().chain(own.offset).collect();
        let names = (1..=times.len())
            .map(|i| Value::text(&format!("uev{i}")))
            .collect();
        let empty = times.is_empty();
        events.set(
            "user_event_times",
            if empty {
                Value::empty()
            } else {
                Value::row(times)
            },
        );
        events.set(
            "user_event_names",
            if empty {
                Value::empty()
            } else {
                Value::cells(names)
            },
        );
    }
    params.set("event_params", events);
    Some(params)
}

/// A value on its way from one worker to another.
pub fn pack(value: &Value) -> Vec<u8> {
    mat::write_plain(&[("v", value)])
}

pub fn unpack(bytes: &[u8]) -> Result<Value> {
    let mut found = None;
    mat::read(bytes, Limits::default(), &|_| Wanted::Keep, &mut |event| {
        if let Event::Variable { value, .. } = event {
            found = Some(value);
        }
        Ok(())
    })?;
    found.ok_or_else(|| Error::Format {
        message: "Nothing was packed.".into(),
        line: None,
    })
}

/// trials/<n>.mat, and the trial's part of dataVals.
pub fn trial_file(
    trial: &mut Trial,
    used: &VowelSettings,
    own: &TrialSettings,
    params: &Value,
    created: &str,
) -> Result<(Vec<u8>, Value)> {
    let limits = params
        .at(&["sigproc_params", "pitchlimits"])
        .and_then(Value::as_numbers)
        .and_then(|l| {
            Some(PitchLimits {
                floor: *l.first()?,
                ceiling: *l.get(1)?,
            })
        })
        .unwrap_or_default();
    let (pitch_times, mut pitch) =
        wave_viewer::pitch(&trial.samples, trial.rate, limits).unwrap_or_default();
    for (f, t) in pitch.iter_mut().zip(&pitch_times) {
        if wave_viewer::amplitude_at(&trial.amplitude, trial.rate, *t) < used.threshold {
            *f = f64::NAN;
        }
    }
    let measurement = trial.measure(used, own)?;
    let (times, f1, f2) = trial.values(used)?;
    let sample_times: Vec<f64> = (0..trial.amplitude.len())
        .map(|i| i as f64 / trial.rate)
        .collect();
    let both: Vec<f64> = f1.iter().zip(&f2).flat_map(|(a, b)| [*a, *b]).collect();
    let sigmat = Value::structure(vec![
        ("ampl".into(), Value::row(trial.amplitude.clone())),
        ("ampl_taxis".into(), Value::row(sample_times.clone())),
        ("pitch".into(), Value::row(pitch.clone())),
        ("pitch_taxis".into(), Value::row(pitch_times.clone())),
        ("ftrack".into(), Value::numbers(vec![2, f1.len()], both)),
        ("ftrack_taxis".into(), Value::row(times.clone())),
    ]);
    let file = mat::write(&[("sigmat", &sigmat), ("trialparams", params)], created);

    let edges = match (measurement.onset, measurement.offset) {
        // Without anything above the threshold the lab's tools take the whole trial up to the first quiet frame.
        (None, _) => trial.edges_without_onset(used)?,
        (Some(a), Some(b)) => Some((a, b)),
        _ => None,
    };
    let part = |values: &[f64], times: &[f64]| match edges {
        Some((onset, offset)) if !measurement.bad => Value::column(
            values[free_speech::frames_between(times.len(), |i| times[i], onset, offset)].to_vec(),
        ),
        _ => Value::empty(),
    };
    let segment = match (edges, own.onset) {
        (None, _) => Value::empty(),
        _ if measurement.bad => Value::empty(),
        (_, Some(_)) => {
            let names = params.at(&["event_params", "user_event_names"]);
            let names = names.and_then(Value::as_texts).unwrap_or_default();
            Value::cells(vec![Value::text(names.first().map_or("uev1", |n| n))])
        }
        _ if measurement.onset.is_none() => Value::text("no amplitude onset found"),
        _ => Value::text("trial amplitude onset"),
    };
    let duration = match edges {
        Some((a, b)) if !measurement.bad => Value::number(b - a),
        _ => Value::empty(),
    };
    let row = Value::structure(vec![
        ("f0".into(), part(&pitch, &pitch_times)),
        ("f1".into(), part(&f1, &times)),
        ("f2".into(), part(&f2, &times)),
        ("int".into(), part(&trial.amplitude, &sample_times)),
        ("pitch_taxis".into(), part(&pitch_times, &pitch_times)),
        ("ftrack_taxis".into(), part(&times, &times)),
        ("ampl_taxis".into(), part(&sample_times, &sample_times)),
        ("dur".into(), duration),
        ("segment".into(), segment),
    ]);
    Ok((file, row))
}

/// Trials without a usable recording have a file too, marked bad, as the tools expect one for each trial.
pub fn empty_trial_file(params: &Value, created: &str) -> (Vec<u8>, Value) {
    let mut params = params.clone();
    if let Some(mut events) = params.get("event_params").cloned() {
        events.set("is_good_trial", Value::number(0.0));
        params.set("event_params", events);
    }
    let names = [
        "f0",
        "f1",
        "f2",
        "int",
        "pitch_taxis",
        "ftrack_taxis",
        "ampl_taxis",
        "dur",
        "segment",
    ];
    let row = Value::structure(
        names
            .iter()
            .map(|n| (n.to_string(), Value::empty()))
            .collect(),
    );
    let sigmat = Value::structure(Vec::new());
    (
        mat::write(&[("sigmat", &sigmat), ("trialparams", &params)], created),
        row,
    )
}

/// wave_viewer_params.mat: the settings of the vowel with most trials; each trial's own file has its own.
pub fn parameter_file(session: &Session, settings: &Settings, created: &str) -> Vec<u8> {
    let trials = |vowel: &str| session.trials.iter().filter(|t| t.vowel == vowel).count();
    let main = settings
        .vowels
        .iter()
        .max_by_key(|v| trials(v.0))
        .map(|v| *v.1);
    let mut params = session
        .params
        .clone()
        .filter(is_struct)
        .unwrap_or_else(standard_parameters);
    let rate = session.trials.iter().map(|t| t.rate).find(|r| *r > 0.0);
    set_parameters(
        &mut params,
        &main.unwrap_or_default(),
        rate.unwrap_or(16000.0),
    );
    mat::write(&[("sigproc_params", &params)], created)
}

/// dataVals.mat from the rows that `trial_file` made, in the order of the trials.
pub fn data_values_file(desk: &Desk, settings: &Settings, rows: Vec<Value>, date: &str) -> Vec<u8> {
    let session = &desk.session;
    let expt = |list: &str, i: usize| -> Option<Value> {
        let numbers = session.expt.as_ref()?.get(list)?.as_numbers()?;
        numbers.get(i).map(|x| Value::number(*x))
    };
    let colours = expt("allColors", 0).is_some();
    let (mut names, mut values) = (Vec::new(), Vec::new());
    for (t, row) in session.trials.iter().zip(rows) {
        let mut row = row;
        let i = t.number - 1;
        row.set(
            "word",
            expt("allWords", i).unwrap_or_else(|| Value::text(&t.word)),
        );
        row.set(
            "vowel",
            expt("allVowels", i).unwrap_or_else(|| Value::text(&t.vowel)),
        );
        if colours {
            row.set("color", expt("allColors", i).unwrap_or_else(Value::empty));
        }
        row.set(
            "cond",
            expt("allConds", i).unwrap_or_else(|| Value::text(&t.condition)),
        );
        row.set("token", Value::number(t.number as f64));
        let bad = settings.trial(t.number).bad == Some(true) || t.problem.is_some();
        row.set("bExcl", Value::number(f64::from(u8::from(bad))));
        if let Value::Struct(s) = row {
            names = s.names;
            values.extend(s.values);
        }
    }
    let data = Value::Struct(Struct {
        dims: vec![1, values.len().checked_div(names.len()).unwrap_or(0)],
        names,
        values,
    });
    let params = Value::structure(vec![
        ("trialdir".into(), Value::text("trials")),
        ("bMultisegment".into(), Value::number(0.0)),
        ("eventMode".into(), Value::number(1.0)),
        ("vowel_list".into(), Value::empty()),
        ("date".into(), Value::text(date)),
        ("software".into(), Value::text("praatrs")),
    ]);
    mat::write(&[("dataVals", &data), ("dataVals_params", &params)], date)
}

/// One row per trial.
pub fn table(desk: &Desk, settings: &Settings) -> String {
    let mut text = String::from(
        "trial,word,vowel,condition,shift,shift_mel,shift_angle,excluded,checked,f1_hz,f2_hz,f0_hz,onset_s,offset_s,duration_s,edges,nlpc,preemph,ampl_thresh4voicing,window,check_dataVals\n",
    );
    let quoted = |s: &str| {
        // A cell that begins like a formula would be run by a spreadsheet.
        let s = if s.starts_with(['=', '+', '-', '@']) {
            format!("'{s}")
        } else {
            s.to_string()
        };
        if s.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s
        }
    };
    let number =
        |x: Option<f64>, digits: usize| x.map_or(String::new(), |x| format!("{x:.digits$}"));
    for (i, t) in desk.session.trials.iter().enumerate() {
        let used = settings.used(t.number, &t.vowel);
        let own = settings.trial(t.number);
        let m = desk.measurement(i);
        let of = |f: fn(&crate::trial::Measurement) -> Option<f64>| m.and_then(f);
        let bad = own.bad == Some(true) || t.problem.is_some();
        let check = m
            .and_then(|m| m.check)
            .and_then(|c| serde_json::to_value(c).ok());
        let cells = [
            t.number.to_string(),
            quoted(&t.word),
            quoted(&t.vowel),
            quoted(&t.condition),
            quoted(&t.shift_name),
            number(t.shift.map(|s| s.0), 3),
            number(t.shift.map(|s| s.1), 4),
            u8::from(bad).to_string(),
            u8::from(own.checked == Some(true)).to_string(),
            number(of(|m| m.f1), 3),
            number(of(|m| m.f2), 3),
            number(of(|m| m.f0), 1),
            number(of(|m| m.onset), 6),
            number(of(|m| m.offset), 6),
            number(of(|m| m.duration), 6),
            if own.onset.is_some() {
                "set"
            } else {
                "threshold"
            }
            .to_string(),
            used.nlpc.to_string(),
            used.preemph.to_string(),
            used.threshold.to_string(),
            quoted(used.window.name()),
            check
                .and_then(|c| c.as_str().map(String::from))
                .unwrap_or_default(),
        ];
        text.push_str(&cells.join(","));
        text.push('\n');
    }
    text
}
