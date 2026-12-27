//! What the recogniser hears in WAV files (16 kHz, 16 bits, one channel), one line of JSON each.
//! usage: transcribe WEIGHTS.tzf silero_vad.onnx LANGUAGE < list of files
use std::io::BufRead;

fn samples(path: &str) -> Vec<f32> {
    let b = std::fs::read(path).unwrap();
    let mut at = 12;
    while &b[at..at + 4] != b"data" {
        at += 8 + u32::from_le_bytes(b[at + 4..at + 8].try_into().unwrap()) as usize;
    }
    let (pairs, _) = b[at + 8..].as_chunks::<2>();
    pairs
        .iter()
        .map(|s| f32::from(i16::from_le_bytes(*s)) / 32768.0)
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (asr, vad) = (
        std::fs::read(&args[0]).unwrap(),
        std::fs::read(&args[1]).unwrap(),
    );
    let models = tinyasr::Models::load(tinyasr::Files {
        asr: &asr,
        vad: &vad,
    })
    .unwrap();
    for path in std::io::stdin().lock().lines() {
        let path = path.unwrap();
        let words =
            parla_transcribe::transcribe(&models, &samples(&path), &args[2], |_| {}).unwrap();
        println!("{}", serde_json::json!({ "file": path, "words": words }));
    }
}
