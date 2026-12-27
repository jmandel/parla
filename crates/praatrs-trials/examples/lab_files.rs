//! Compares a whole session with the lab's own tools; parity/trials/whole_session.sh runs both halves.
//!     lab_files write SESSION OUT      analyses SESSION with the suggested settings and writes the lab's files into OUT
//!     lab_files compare OUT LAB        compares them with those that the lab's tools made from the same settings
use praatrs_trials::{
    export,
    mat::{self, Event, Limits, Value, Wanted},
    review::Desk,
    session::{Session, VowelSettings},
    trial::Trial,
};
use std::{
    fs::{self, File},
    path::Path,
};

fn variables(path: &Path) -> Vec<(String, Value)> {
    let mut all = Vec::new();
    mat::read(
        File::open(path).unwrap(),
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

fn variable(path: &Path, name: &str) -> Value {
    variables(path).into_iter().find(|v| v.0 == name).unwrap().1
}

fn write(folder: &Path, out: &Path) {
    let mut session = Session::default();
    session
        .read_experiment(File::open(folder.join("expt.mat")).unwrap())
        .unwrap();
    let mut recordings = Vec::new();
    let data = File::open(folder.join("data.mat")).unwrap();
    session
        .read_recordings(data, None, &mut |n, _, y, rate| {
            recordings.push((n, y, rate))
        })
        .unwrap();
    session.finish().unwrap();
    let mut settings = session.settings();
    let mut desk = Desk::new(session);
    let mut trials: Vec<Trial> = Vec::new();
    for (n, y, rate) in recordings {
        let mut t = Trial::new(n, y, rate, desk.session.stimulus_duration);
        desk.add_summary(
            t.summary(&VowelSettings::default(), settings.voice)
                .unwrap(),
        );
        trials.push(t);
    }
    for (vowel, own) in settings.vowels.clone() {
        let s = desk.suggest_order(&vowel, &settings).unwrap();
        let new = VowelSettings {
            nlpc: s.nlpc,
            threshold: s.threshold,
            ..own
        };
        settings.vowels.insert(vowel, new);
    }
    // One trial in three keeps the edges that follow from the threshold; some have another pre-emphasis; some are bad.
    for t in &trials {
        let own = settings.trials.entry(t.number).or_default();
        if t.number % 3 != 0 {
            (own.onset, own.offset) = t.edges.vowel().unzip();
        }
        own.preemph = [None, None, None, Some(0.3), Some(-0.6)][t.number % 5];
        // gen_dataVals_from_wave_viewer stops at a trial that is below the threshold throughout, unless it is marked bad.
        let silent = t.edges.vowel().is_none();
        own.bad = (silent || t.number % 20 == 7).then_some(true);
    }
    fs::create_dir_all(out.join("trials")).unwrap();
    let mut rows = Vec::new();
    for t in &mut trials {
        let vowel = desk.session.trials[t.number - 1].vowel.clone();
        let params = export::trial_parameters(&desk.session, t.number, &settings).unwrap();
        let (used, own) = (settings.used(t.number, &vowel), settings.trial(t.number));
        let (file, row) = export::trial_file(t, &used, &own, &params, "").unwrap();
        fs::write(out.join(format!("trials/{}.mat", t.number)), file).unwrap();
        rows.push(row);
    }
    fs::write(
        out.join("dataVals.mat"),
        export::data_values_file(&desk, &settings, rows, ""),
    )
    .unwrap();
    fs::write(
        out.join("wave_viewer_params.mat"),
        export::parameter_file(&desk.session, &settings, ""),
    )
    .unwrap();
}

/// Same shape and class, and the largest difference of the numbers.
fn difference(a: &Value, b: &Value, path: &str) -> Vec<(String, f64)> {
    match (a, b) {
        (Value::Numeric(a), Value::Numeric(b)) => {
            assert_eq!((a.class, &a.dims), (b.class, &b.dims), "{path}");
            let mut largest: f64 = 0.0;
            for (x, y) in a.real.iter().zip(&b.real) {
                assert_eq!(x.is_nan(), y.is_nan(), "{path}");
                largest = largest.max(if x.is_nan() { 0.0 } else { (x - y).abs() });
            }
            vec![(path.to_string(), largest)]
        }
        (Value::Struct(a), Value::Struct(b)) => {
            assert_eq!((&a.dims, &a.names), (&b.dims, &b.names), "{path}");
            let each = a.values.iter().zip(&b.values).zip(a.names.iter().cycle());
            each.flat_map(|((x, y), name)| difference(x, y, &format!("{path}.{name}")))
                .collect()
        }
        (
            Value::Cell { dims, values },
            Value::Cell {
                dims: other,
                values: others,
            },
        ) => {
            assert_eq!(dims, other, "{path}");
            values
                .iter()
                .zip(others)
                .flat_map(|(x, y)| difference(x, y, path))
                .collect()
        }
        _ => {
            assert_eq!(a, b, "{path}");
            Vec::new()
        }
    }
}

fn compare(own: &Path, lab: &Path) {
    let mut largest: std::collections::BTreeMap<String, (f64, usize)> = Default::default();
    let mut add = |list: Vec<(String, f64)>| {
        for (path, d) in list {
            let entry = largest.entry(path).or_default();
            *entry = (entry.0.max(d), entry.1 + 1);
        }
    };
    add(difference(
        &variable(&own.join("dataVals.mat"), "dataVals"),
        &variable(&lab.join("dataVals.mat"), "dataVals"),
        "dataVals",
    ));
    for file in fs::read_dir(own.join("trials")).unwrap() {
        let name = file.unwrap().file_name();
        for part in ["sigmat", "trialparams"] {
            add(difference(
                &variable(&own.join("trials").join(&name), part),
                &variable(&lab.join("trials").join(&name), part),
                part,
            ));
        }
    }
    println!("largest difference by field (number of arrays):");
    for (path, (d, n)) in largest {
        println!("  {path:<60} {d:.1e} ({n})");
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match (a[1].as_str(), Path::new(&a[2]), Path::new(&a[3])) {
        ("write", session, out) => write(session, out),
        (_, own, lab) => compare(own, lab),
    }
}
