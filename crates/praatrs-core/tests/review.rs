//! Found by a review with recordings and settings that no other test uses.
use praatrs_core::{audio, textgrid, Sound};

mod common;

fn open(name: &str) -> Sound {
    audio::decode(&common::read(&format!("formats/{name}"))).unwrap()
}

/// `speech.m4a` was made from `speech.wav`. The encoder puts 1024 samples of silence first and the file says so;
/// decoders leave them out, so that times mean the same in the recording and in this file.
#[test]
fn m4a_starts_at_the_same_moment_as_the_original() {
    let (original, ours) = (open("speech.wav"), open("speech.m4a"));
    let (x, y) = (&original.channels[0], &ours.channels[0]);
    let similarity = |delay: usize| -> f64 { x.iter().zip(&y[delay..]).map(|(a, b)| a * b).sum() };
    let best = (0..3000).max_by(|&a, &b| similarity(a).total_cmp(&similarity(b)));
    assert_eq!(best, Some(0), "samples of delay");
    assert_eq!(ours.axis.nx, original.axis.nx);
}

/// Praat reads every file whose first line contains "ooTextFile" (sys/Data.cpp).
#[test]
fn old_short_textgrids_are_read() {
    let text = "File type = \"ooTextFile short\"\n\"TextGrid\"\n\n0\n1\n<exists>\n1\n\"IntervalTier\"\n\"a\"\n0\n1\n1\n0\n1\n\"x\"\n";
    textgrid::parse(text.as_bytes()).unwrap();
}

/// Praat computes the window as 3.2 * (1.0 / floor), not 3.2 / floor (fon/Sound_to_Intensity.cpp), which decides how many
/// frames fit. The counts are those of Praat 7.0.04; parity/review/compare_grid.py compares the values too.
#[test]
fn intensity_has_as_many_frames_as_in_praat() {
    use praatrs_core::intensity::{analyse, IntensitySettings};
    let sound = Sound::new(44100.0, vec![vec![0.1; 44100]]);
    let frames = |floor: f64| {
        let settings = IntensitySettings {
            floor,
            ..Default::default()
        };
        (floor, analyse(&sound, &settings).unwrap().db.len())
    };
    let praat = [(28.0, 28), (40.0, 42), (56.0, 63), (80.0, 92), (100.0, 117)];
    assert_eq!(praat.map(|(floor, _)| frames(floor)), praat);
}
