//! Changing the formants of a recording by the procedure of Praat's manual.
mod common;

use common::{expected, read_wav, recordings, Check, Sounds};
use parla_core::{
    formant::{analyse, FormantSettings},
    formant_grid::{change_formants_as_praat, FormantGrid},
    lpc::{self, LpcSettings},
};

#[test]
fn praats_procedure() {
    let mut sounds = Sounds::new();
    for name in recordings() {
        let sound = read_wav(&name);
        for line in expected("change_formants", &name) {
            let known = sounds.line(&name, &line, |label| {
                let (set, step) = label.split_once(' ').unwrap();
                let (ceiling, order, window_length, time_step) = match set {
                    "manual" => (5500.0, 10, 0.025, 0.005),
                    _ => (4500.0, 14, 0.03, 0.01),
                };
                let settings = LpcSettings {
                    order,
                    window_length,
                    time_step,
                    max_frequency: Some(ceiling),
                    ..LpcSettings::default()
                };
                assert!(set != "manual" || settings == LpcSettings::default());
                let low = lpc::resampled(&sound, &settings).unwrap();
                if step == "source" {
                    let lpc = lpc::analyse(&sound, &settings).unwrap();
                    return lpc.filter_inverse(&low).unwrap();
                }
                let formants = FormantSettings {
                    time_step: Some(time_step),
                    ceiling,
                    window_length,
                    ..FormantSettings::default()
                };
                let mut grid = FormantGrid::from_formant(&analyse(&low, &formants).unwrap(), 5);
                if step != "unchanged" {
                    for p in &mut grid.formants[0].frequency {
                        p.value += 100.0;
                    }
                    for p in &mut grid.formants[1].frequency {
                        p.value *= 1.1;
                    }
                }
                let mut result = change_formants_as_praat(&sound, &settings, &grid).unwrap();
                if step == "moved scaled" {
                    result.scale_peak(0.99).unwrap();
                }
                result
            });
            assert!(known, "{}", line.key);
        }
    }
    Check::finish_all(sounds.finish());
}
