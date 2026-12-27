//! Time on one core for each step of a trial, in ms, on trials of 1.5 s with a word of about 0.4 s in it.
//!     cargo run --release -p praatrs-trials --example trial_speed
use praatrs_trials::{
    contour::Contour,
    fixes,
    mat::{self, Event, Limits, Wanted},
    review::{judge, Expected},
    session::{TrialSettings, Voice, VowelSettings},
    trial::Trial,
    wave_viewer,
};
use std::time::Instant;

fn main() {
    let path = format!(
        "{}/../../parity/trials/session/data.mat",
        env!("CARGO_MANIFEST_DIR")
    );
    let file = std::fs::read(path).unwrap();
    let mut words = Vec::new();
    mat::read(
        &file[..],
        Limits::default(),
        &|_| Wanted::Keep,
        &mut |event| {
            if let Event::Variable {
                value: mat::Value::Struct(s),
                ..
            } = event
            {
                for i in 0..s.len() {
                    words
                        .push(s.get(i, "signalIn").unwrap().as_numbers().unwrap()[..6400].to_vec());
                }
            }
            Ok(())
        },
    )
    .unwrap();
    let rate = 16000.0;
    let mut state = 1u32;
    let trials: Vec<Vec<f64>> = words
        .iter()
        .map(|w| {
            let noise = std::iter::repeat_with(|| {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                (f64::from(state >> 16) / 65536.0 - 0.5) * 0.001
            });
            let mut y: Vec<f64> = noise.take(24000).collect();
            y[8000..14400]
                .iter_mut()
                .zip(w)
                .for_each(|(y, w)| *y += w * 0.4);
            y
        })
        .collect();
    let used = VowelSettings {
        nlpc: 11,
        ..Default::default()
    };
    let own = TrialSettings::default();
    let best = |name: &str, run: &mut dyn FnMut(&Vec<f64>)| {
        let time = (0..5).map(|_| {
            let start = Instant::now();
            trials.iter().for_each(&mut *run);
            start.elapsed().as_secs_f64() * 1000.0 / trials.len() as f64
        });
        println!("{name:<44}{:7.2}", time.fold(f64::MAX, f64::min));
    };
    best("amplitude", &mut |y| drop(wave_viewer::amplitude(y, rate)));
    best("contour", &mut |y| drop(Contour::new(y, rate)));
    best("new", &mut |y| drop(Trial::new(1, y.clone(), rate, None)));
    best("new, summary", &mut |y| {
        Trial::new(1, y.clone(), rate, None)
            .summary(&used, Some(Voice::Female))
            .unwrap();
    });
    best("new, summary, measure (all that is needed)", &mut |y| {
        let mut t = Trial::new(1, y.clone(), rate, None);
        t.summary(&used, Some(Voice::Female)).unwrap();
        t.measure(&used, &own).unwrap();
    });
    best("the same, and the fixes of a doubtful trial", &mut |y| {
        let mut t = Trial::new(1, y.clone(), rate, None);
        t.summary(&used, Some(Voice::Female)).unwrap();
        let m = t.measure(&used, &own).unwrap();
        let expected = Expected::default();
        fixes::propose(&mut t, &used, &own, &expected, &judge(&m, &expected, None));
    });
    let mut known: Vec<Trial> = trials
        .iter()
        .map(|y| Trial::new(1, y.clone(), rate, None))
        .collect();
    known
        .iter_mut()
        .for_each(|t| drop(t.summary(&used, Some(Voice::Female)).unwrap()));
    let start = Instant::now();
    for i in 0..100 {
        let own = TrialSettings {
            onset: Some(0.55 + 0.001 * f64::from(i)),
            offset: Some(0.8),
            ..Default::default()
        };
        known
            .iter_mut()
            .for_each(|t| drop(t.measure(&used, &own).unwrap()));
    }
    println!(
        "{:<44}{:7.2}",
        "measure at other edges",
        start.elapsed().as_secs_f64() * 1000.0 / 100.0 / known.len() as f64
    );
}
