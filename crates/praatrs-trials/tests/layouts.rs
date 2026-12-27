//! Ways in which real experiments store their recordings, and sounds that real recordings have. All data here is made up.
use praatrs_trials::{
    contour::Contour,
    edges,
    mat::{self, Value},
    session::{Session, TrialSettings, VowelSettings},
    trial::Trial,
};

const RATE: f64 = 16000.0;

/// Pulses at 120 Hz through three resonances, between two times, over faint noise.
fn vowel(seconds: f64, from: f64, to: f64, formants: [f64; 3]) -> Vec<f64> {
    let n = (seconds * RATE) as usize;
    let mut y: Vec<f64> = (0..n)
        .map(|i| {
            let t = i as f64 / RATE;
            let pulse = i % 133 == 0 && t >= from && t < to;
            f64::from(u8::from(pulse))
        })
        .collect();
    for f in formants {
        let r = (-std::f64::consts::PI * 80.0 / RATE).exp();
        let a = 2.0 * r * (std::f64::consts::TAU * f / RATE).cos();
        let (mut one, mut two) = (0.0, 0.0);
        for x in &mut y {
            let out = *x * 0.3 + a * one - r * r * two;
            (two, one) = (one, out);
            *x = out;
        }
    }
    let peak = y.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
    let mut state = 1u32;
    for x in &mut y {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        *x = *x * 0.3 / peak + (f64::from(state >> 16) / 65536.0 - 0.5) * 1e-3;
    }
    y
}

fn fields(list: Vec<(&str, Value)>) -> Value {
    Value::structure(list.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

/// Replaces an array of class uint8 named by its content with an object of a newer class (as MATLAB saves timers, tables and
/// strings), which has no dimensions where other arrays have them.
fn with_object(mut file: Vec<u8>) -> Vec<u8> {
    let marker = [7u8; 16];
    let at = file.windows(16).position(|w| w == marker).unwrap();
    // Back to the flags of this array: class 9 becomes 17.
    let flags = file[..at]
        .windows(8)
        .rposition(|w| w == [6, 0, 0, 0, 8, 0, 0, 0])
        .unwrap()
        + 8;
    assert_eq!(file[flags], 9);
    file[flags] = 17;
    file
}

#[test]
fn what_audapter_returned_can_be_a_field_beside_objects() {
    let marker = Value::Numeric(mat::Array {
        class: mat::Class::Uint8,
        logical: false,
        dims: vec![1, 16],
        real: vec![7.0; 16],
        imaginary: None,
    });
    let returned = fields(vec![
        (
            "signalIn",
            Value::column(vowel(0.3, 0.1, 0.2, [500.0, 1500.0, 2500.0])),
        ),
        ("signalOut", Value::column(vec![0.0; 100])),
        (
            "params",
            fields(vec![
                ("sRate", Value::number(RATE)),
                ("name", Value::text("x")),
            ]),
        ),
    ]);
    let data = fields(vec![
        ("button", marker),
        ("window", Value::row(vec![1.0; 50])),
        ("codes", fields(vec![("tone", Value::number(3.0))])),
        ("word", Value::text("EE")),
        ("dataOut", returned),
    ]);
    let file = with_object(mat::write_plain(&[("data", &data)]));
    let mut session = Session::default();
    let mut found = Vec::new();
    session
        .read_recordings(&file[..], Some(12), &mut |n, _, y, rate| {
            found.push((n, y.len(), rate))
        })
        .unwrap();
    session.finish().unwrap();
    assert_eq!(found, [(12, 4800, RATE)]);
    assert_eq!(
        (
            session.trials[0].word.as_str(),
            session.trials[0].vowel.as_str()
        ),
        ("EE", "EE")
    );
}

#[test]
fn an_experiment_can_ignore_vowels_and_shift_by_place() {
    let texts = |list: &[&str]| Value::cells(list.iter().map(|t| Value::text(t)).collect());
    let expt = fields(vec![
        ("listWords", texts(&["We like good food.", "bed"])),
        ("listVowels", texts(&["null", "null"])),
        ("bIgnoreVowels", Value::number(1.0)),
        ("shiftMags", Value::row(vec![0.0, 0.0])),
        ("shiftScaleFact", Value::row(vec![0.0, 0.5])),
    ]);
    let mut session = Session::default();
    session
        .read_experiment(&mat::write(&[("expt", &expt)], "")[..])
        .unwrap();
    for n in 1..=2 {
        let y = vowel(0.3, 0.1, 0.2, [500.0, 1500.0, 2500.0]);
        session
            .add_recording(n, 2, y, RATE, &mut |_, _, _, _| ())
            .unwrap();
    }
    session.finish().unwrap();
    assert_eq!(session.trials[1].vowel, "BED");
    assert_ne!(session.trials[0].vowel, session.trials[1].vowel);
    // The files do not say how large the shift was, so neither does the program.
    assert!(session.trials.iter().all(|t| t.shift.is_none()));
    assert!(session.warnings.iter().any(|w| w.contains("sentences")));
}

#[test]
fn a_held_vowel_is_found_whole() {
    let mut y = vowel(4.0, 0.4, 3.6, [450.0, 2000.0, 2700.0]);
    // It fades, and is a little stronger in the middle.
    for (i, x) in y.iter_mut().enumerate() {
        let t = i as f64 / RATE;
        *x *= 1.0 - 0.15 * (t - 1.5).abs();
    }
    let found = edges::find(&Contour::new(&y, RATE), 4.0).vowel().unwrap();
    assert!(
        (found.0 - 0.4).abs() < 0.03 && (found.1 - 3.6).abs() < 0.05,
        "{found:?}"
    );
}

#[test]
fn a_formant_on_a_hum_is_noticed() {
    let over = |hum: f64| {
        let mut y = vowel(1.5, 0.6, 0.9, [500.0, 1500.0, 2500.0]);
        for (i, x) in y.iter_mut().enumerate() {
            *x += hum * (std::f64::consts::TAU * 1500.0 * i as f64 / RATE).sin();
        }
        let mut t = Trial::new(1, y, RATE, None);
        let used = VowelSettings {
            nlpc: 10,
            ..Default::default()
        };
        t.measure(
            &used,
            &TrialSettings {
                onset: Some(0.6),
                offset: Some(0.9),
                ..Default::default()
            },
        )
        .unwrap()
        .evidence
        .over_room[1]
    };
    assert!(over(0.0) > 15.0, "{}", over(0.0));
    assert!(over(0.03) < 6.0, "{}", over(0.03));
}
