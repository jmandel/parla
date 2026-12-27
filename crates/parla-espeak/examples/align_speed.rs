//! Time to align a sentence and a minute of speech, by step: `cargo run --release -p parla-espeak --example align_speed`.
//! THREADS=1 for one core. With a folder as argument, writes the sounds and texts there, to time Praat with.
use parla_core::{
    align::{
        dtw::{self, Slope},
        mfcc, silences, Recording, Reference, REFERENCE_SILENCES,
    },
    audio, parallel, resample, Sound,
};
use parla_espeak::{Synthesiser, Voice};
use std::{hint::black_box, path::Path, time::Instant};

fn time<T>(what: &str, mut run: impl FnMut() -> T) -> T {
    let mut best = f64::INFINITY;
    let mut result = None;
    for _ in 0..5 {
        let start = Instant::now();
        result = Some(black_box(run()));
        best = best.min(start.elapsed().as_secs_f64());
    }
    println!("  {what}: {:.1} ms", best * 1000.0);
    result.expect("it ran")
}

fn main() {
    let threads = std::env::var("THREADS").ok().and_then(|n| n.parse().ok());
    parallel::set_threads(threads.unwrap_or(0));
    let sentences = [
        ("sentence_woman", "They were following the shore of a lake."),
        ("batch/slt_land", "Do you know any good land around here."),
        ("batch/slt_hate", "Don't you see I hate you."),
        ("batch/slt_hands", "Wash your hands of me."),
        ("batch/slt_old", "How old are you, daddy."),
    ];
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/samples");
    let read = |name: &str| {
        let bytes = std::fs::read(samples.join(format!("{name}.wav"))).expect("a sample");
        audio::decode(&bytes)
            .expect("a WAV file")
            .channels
            .remove(0)
    };
    for (name, seconds, rate) in [
        ("sentence", 2.0, 16000.0),
        ("sentence at 44.1 kHz", 2.0, 44100.0),
        ("minute", 60.0, 16000.0),
        ("minute at 44.1 kHz", 60.0, 44100.0),
    ] {
        let (mut sound, mut text) = (Vec::new(), String::new());
        for (sentence, words) in sentences.iter().cycle() {
            if sound.len() as f64 >= 16000.0 * seconds {
                break;
            }
            sound.extend(read(sentence));
            text += words;
            text.push(' ');
        }
        let sound = Sound::new(16000.0, vec![sound]);
        let sound = resample::resample(&sound, rate, 50).expect("memory");
        println!("{name}: {:.1} s", sound.axis.xmax);
        if let Some(folder) = std::env::args().nth(1) {
            let path = Path::new(&folder).join(name.replace([' ', '.'], "_"));
            std::fs::write(path.with_extension("wav"), audio::encode_wav(&sound).0).expect("disk");
            std::fs::write(path.with_extension("txt"), text.trim()).expect("disk");
        }
        let recording = time("trimming the recording", || {
            Recording::new(&sound, 0.0, 0.0).expect("sound")
        });
        let words_per_minute = recording.words_per_minute(&text).expect("a text");
        let voice = Voice::new("gmw/en-US");
        let speech = time("synthesis", || {
            Synthesiser::new()
                .speak(&voice, &text, words_per_minute)
                .expect("speech")
        });
        let reference = time("resampling it, and its tiers", || {
            Reference::new(&speech, &text, rate).expect("speech")
        });
        let trimmed = silences::trim(&reference.sound, &REFERENCE_SILENCES).expect("sound");
        let [y, x] = time("MFCC of both", || {
            [&recording.trimmed().sound, &trimmed.sound]
                .map(|s| mfcc::analyse(s, 0.02, 0.005).expect("frames"))
        });
        time("warping", || {
            dtw::warp(&y, &x, Slope::TwoThirds).expect("a path")
        });
        time("everything", || {
            let recording = Recording::new(&sound, 0.0, 0.0).expect("sound");
            let rate = recording.words_per_minute(&text).expect("a text");
            let speech = Synthesiser::new().speak(&voice, &text, rate);
            recording
                .align(&text, &speech.expect("speech"))
                .expect("words")
        });
    }
}
