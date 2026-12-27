//! Finding the words of a recording, for the web app: a module of its own, so that the app loads it only when someone
//! uses it. The recogniser is TinyASR (third_party/tinyasr); its weights are given to it as bytes.
use serde::Serialize;
use tinyasr::{Files, Models, Transcription, DEFAULT_BEAM, SAMPLE_RATE};
use wasm_bindgen::prelude::*;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Word {
    pub text: String,
    /// Seconds from the start of the samples, in steps of 0.04.
    pub start: f64,
    pub end: f64,
    /// How probable the recogniser took the least certain part of the word to be, from 0 to 1.
    pub probability: f64,
}

/// Seconds of silence added on both sides. Without it, more than half of the recordings of a single word give nothing,
/// because the speech detector needs some time before and after it; sentences are heard equally well.
const SILENCE: f64 = 0.6;

pub fn with_silence(samples: &[f32]) -> Vec<f32> {
    let silence = vec![0.0; (SILENCE * f64::from(SAMPLE_RATE)) as usize];
    [&silence[..], samples, &silence].concat()
}

/// At 16 kHz, one channel. `progress` gets the time up to which the words are found.
pub fn transcribe(
    models: &Models,
    samples: &[f32],
    language: &str,
    mut progress: impl FnMut(f64),
) -> Result<Vec<Word>, String> {
    // It takes the sound in pieces that end in pauses.
    let mut pieces = Transcription::new(models, language, DEFAULT_BEAM)?;
    pieces.push(&with_silence(samples));
    pieces.finish();
    let duration = samples.len() as f64 / f64::from(SAMPLE_RATE);
    let mut words = Vec::new();
    while let Some(piece) = pieces.next() {
        words.extend(piece.into_iter().filter_map(|w| word(w, duration)));
        progress((f64::from(pieces.position()) - SILENCE).clamp(0.0, duration));
    }
    Ok(words)
}

/// Without the three dots that TinyASR puts where it thinks the speaker would go on, as after most single words.
fn word(w: tinyasr::Word, duration: f64) -> Option<Word> {
    let time = |t: f32| (f64::from(t) - SILENCE).clamp(0.0, duration);
    let text = w.text.trim().trim_end_matches("...").trim_end_matches('…');
    text.contains(char::is_alphanumeric).then(|| Word {
        text: text.into(),
        start: time(w.start),
        end: time(w.end),
        probability: f64::from(w.logp).exp(),
    })
}

/// The recogniser as the app uses it.
pub fn load(files: Files) -> Result<Models, &'static str> {
    let mut models = Models::load(files)?;
    models.ignore_turns();
    Ok(models)
}

#[wasm_bindgen]
pub struct Recogniser(Models);

#[wasm_bindgen]
impl Recogniser {
    /// The recogniser's weights, and those of its speech detector.
    #[wasm_bindgen(constructor)]
    pub fn new(weights: &[u8], detector: &[u8]) -> Result<Recogniser, JsError> {
        let files = Files {
            asr: weights,
            vad: detector,
        };
        load(files).map(Recogniser).map_err(JsError::new)
    }

    /// A list of `Word`.
    pub fn transcribe(
        &self,
        samples: &[f32],
        language: &str,
        progress: &js_sys::Function,
    ) -> Result<JsValue, JsError> {
        let tell = |time: f64| {
            // What the page does with it cannot stop the work.
            let _ = progress.call1(&JsValue::NULL, &time.into());
        };
        let words = transcribe(&self.0, samples, language, tell).map_err(|e| JsError::new(&e))?;
        Ok(words.serialize(&serde_wasm_bindgen::Serializer::json_compatible())?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(text: &str) -> Option<String> {
        let heard = tinyasr::Word {
            text: text.into(),
            start: 0.0,
            end: 1.0,
            join: false,
            logp: 0.0,
        };
        word(heard, 1.0).map(|w| w.text)
    }

    #[test]
    fn dots_that_are_not_said_are_left_out() {
        assert_eq!(clean("Bed...").as_deref(), Some("Bed"));
        assert_eq!(clean("bed…").as_deref(), Some("bed"));
        assert_eq!(clean("lake.").as_deref(), Some("lake."));
        assert_eq!(clean("3.5").as_deref(), Some("3.5"));
        assert_eq!(clean("..."), None);
        assert_eq!(clean("-"), None);
    }
}
