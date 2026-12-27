//! What the recogniser hears in WAV files (16 kHz, 16 bits, one channel), one line of JSON each.
//! usage: transcribe WEIGHTS.tzf silero_vad.onnx LANGUAGE < list of files
use std::io::BufRead;

mod wav;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (asr, vad) = (
        std::fs::read(&args[0]).unwrap(),
        std::fs::read(&args[1]).unwrap(),
    );
    let models = parla_transcribe::load(tinyasr::Files {
        asr: &asr,
        vad: &vad,
    })
    .unwrap();
    for path in std::io::stdin().lock().lines() {
        let path = path.unwrap();
        let words =
            parla_transcribe::transcribe(&models, &wav::samples(&path), &args[2], |_| {}).unwrap();
        println!("{}", serde_json::json!({ "file": path, "words": words }));
    }
}
