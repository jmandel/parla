//! Time to analyse a minute of speech: `cargo run --release --example speed`.
use praatrs_core::harmonicity::{self, HarmonicitySettings};
use praatrs_core::pitch::{self, PitchMethod, PitchSettings};
use praatrs_core::{formant, intensity, resample, spectrogram, spectrum, Sound};
use std::time::Instant;

#[path = "../tests/common/mod.rs"]
mod common;

fn time(what: &str, mut run: impl FnMut()) {
    let best = (0..5)
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed()
        })
        .min()
        .unwrap();
    println!("{what}: {:.0} ms", best.as_secs_f64() * 1000.0);
}

fn main() {
    let sound = common::read_wav("sentence_male");
    let samples = sound.channels[0].iter().copied().cycle();
    let sound = Sound::new(44100.0, vec![samples.take(60 * 44100).collect()]);
    time("resampling to 11 kHz", || {
        std::hint::black_box(resample::resample(&sound, 11000.0, 50).unwrap());
    });
    time("intensity", || {
        std::hint::black_box(intensity::analyse(&sound, &Default::default()).unwrap());
    });
    time("spectrogram", || {
        std::hint::black_box(spectrogram::analyse(&sound, &Default::default()).unwrap());
    });
    time("LTAS", || {
        std::hint::black_box(spectrum::ltas(&sound, 100.0).unwrap());
    });
    let poles: Vec<usize> = (7..=20).collect();
    for poles in [&[10][..], &poles] {
        time(&format!("formants, {} orders", poles.len()), || {
            let settings = formant::FormantSettings {
                window_length: 0.036,
                ..Default::default()
            };
            let result = formant::analyse_orders(&sound, &settings, poles, &|_| true);
            std::hint::black_box(result.unwrap());
        });
    }
    for method in [
        PitchMethod::FilteredAc,
        PitchMethod::RawAc,
        PitchMethod::FilteredCc,
        PitchMethod::RawCc,
    ] {
        let settings = PitchSettings::standard(method);
        time(&format!("pitch, {method:?}"), || {
            std::hint::black_box(pitch::analyse(&sound, &settings).unwrap());
        });
    }
    for (name, cross_correlation, periods_per_window) in [("cc", true, 1.0), ("ac", false, 4.5)] {
        let settings = HarmonicitySettings {
            cross_correlation,
            periods_per_window,
            ..Default::default()
        };
        time(&format!("harmonicity, {name}"), || {
            std::hint::black_box(harmonicity::analyse(&sound, &settings).unwrap());
        });
    }
    time("formants", || {
        std::hint::black_box(formant::analyse(&sound, &Default::default()).unwrap());
    });
}
