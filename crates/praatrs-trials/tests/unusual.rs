//! No recording and no setting makes the program panic.
use praatrs_trials::{
    export, fixes,
    review::{judge, Desk, Expected},
    session::{Session, Settings, TrialSettings, VowelSettings},
    trial::Trial,
    wave_viewer::Window,
};

fn signals(n: usize) -> Vec<Vec<f64>> {
    let mut impulse = vec![0.0; n];
    if let Some(x) = impulse.get_mut(n / 2) {
        *x = 1.0;
    }
    let buzz = |i: usize| if i % 80 < 40 { 0.4 } else { -0.4 };
    let mut state = 1u32;
    let noise = std::iter::repeat_with(|| {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        f64::from(state >> 16) / 65536.0 - 0.5
    });
    vec![
        impulse,
        vec![0.7; n],
        (0..n).map(buzz).collect(),
        noise.take(n).collect(),
        vec![1e300; n],
    ]
}

#[test]
fn any_recording_at_any_settings() {
    let standard = VowelSettings::default();
    let settings = [
        standard,
        VowelSettings {
            threshold: 0.0,
            nlpc: 7,
            window: Window::MoreBroadband,
            ..standard
        },
        VowelSettings {
            threshold: f64::NAN,
            nlpc: 20,
            preemph: 1e9,
            window: Window::Broadband,
        },
        VowelSettings {
            threshold: 1e9,
            preemph: f64::NAN,
            window: Window::Narrowband,
            ..standard
        },
        VowelSettings {
            threshold: -1.0,
            preemph: -1.99,
            window: Window::LessNarrowband,
            ..standard
        },
    ];
    let marks = [
        (None, None),
        (Some(0.5), Some(0.1)),
        (Some(-3.0), Some(1e9)),
        (Some(f64::NAN), None),
        (None, Some(0.02)),
    ];
    for (n, rate) in [
        (0, 16000.0),
        (1, 16000.0),
        (2, 1000.0),
        (37, 8000.0),
        (700, 1000.0),
        (900, 400_000.0),
        (6000, 16000.0),
        (9000, 44100.0),
    ] {
        for y in signals(n) {
            let mut t = Trial::new(1, y, rate, Some(0.3));
            for used in &settings {
                let _ = t.summary(used, None);
                for (onset, offset) in marks {
                    let own = TrialSettings {
                        onset,
                        offset,
                        ..Default::default()
                    };
                    let expected = Expected::default();
                    if let Ok(m) = t.measure(used, &own) {
                        let doubts = judge(&m, &expected, None);
                        if used.window == Window::Narrowband || used == &standard {
                            fixes::propose(&mut t, used, &own, &expected, &doubts);
                        }
                    }
                    let _ = t.draw(used, &[7, 13, 20, 99], None);
                    let _ = export::trial_file(
                        &mut t,
                        used,
                        &own,
                        &praatrs_trials::mat::Value::empty(),
                        "",
                    );
                }
            }
        }
    }
}

#[test]
fn an_empty_session_has_an_empty_review() {
    let desk = Desk::new(Session::default());
    let review = desk.review(&Settings::default());
    assert!(review.queue.is_empty() && review.groups.is_empty());
    assert!(desk.suggest_order("EH", &Settings::default()).is_none());
    assert!(Session::default().finish().is_err());
}
