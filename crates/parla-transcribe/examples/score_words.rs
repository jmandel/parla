//! For single words in WAV files: the log-probability of each word of a list, and the recogniser's own best readings.
//! usage: score_words WEIGHTS.tzf silero_vad.onnx LANGUAGE WORD,WORD,... < list of files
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
    let list: Vec<&str> = args[3].split(',').collect();
    for path in std::io::stdin().lock().lines() {
        let path = path.unwrap();
        let samples = parla_transcribe::with_silence(&wav::samples(&path));
        let heard = tinyasr::Heard::new(&models, &samples, &args[2]).unwrap();
        let scores: Vec<Option<f32>> = list
            .iter()
            .map(|w| Some(heard.score(w, 4)).filter(|s| s.is_finite()))
            .collect();
        println!(
            "{}",
            serde_json::json!({ "file": path, "scores": scores, "nothing": heard.score("", 4), "readings": heard.readings(8) })
        );
    }
}
