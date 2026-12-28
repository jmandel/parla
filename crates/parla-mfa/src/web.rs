//! For the web app: web/src/engine/mfa/aligner.ts.
use crate::{features::Noise, guess, pack, search, text::Part, Alignment};
use parla_core::textgrid::Interval;
use serde::Serialize;
use wasm_bindgen::prelude::*;

fn failure(message: String) -> JsError {
    JsError::new(&message)
}

/// See `Alignment` in web/src/engine/mfa/aligner.ts.
#[derive(Serialize)]
struct Result {
    words: Vec<Interval>,
    phones: Vec<Interval>,
    sounding: Sounding,
    unknown: Vec<Interval>,
    likelihood: f64,
}

#[derive(Serialize)]
struct Sounding {
    from: f64,
    to: f64,
}

#[wasm_bindgen]
pub struct Aligner(crate::Aligner);

#[wasm_bindgen]
impl Aligner {
    /// Of the files that web/scripts/build-mfa.sh makes.
    #[wasm_bindgen(constructor)]
    pub fn new(model: &[u8], dictionary: &[u8]) -> std::result::Result<Aligner, JsError> {
        Ok(Aligner(crate::Aligner {
            model: pack::unpack(model).map_err(failure)?,
            lexicon: pack::unpack_lexicon(dictionary).map_err(failure)?,
            beams: search::WIDE_BEAMS.to_vec(),
        }))
    }

    /// The words of the text that the dictionary does not have, each once.
    pub fn unknown(&self, text: &str) -> Vec<String> {
        let mut unknown = Vec::new();
        for part in self.0.labels(text).into_iter().flat_map(|l| l.parts) {
            match part {
                Part::Unknown(word) if !unknown.contains(&word) => unknown.push(word),
                _ => {}
            }
        }
        unknown
    }

    /// `samples` at 16 kHz are the recording between the times `from` and `to`. `phones`: for each word that `unknown` gives, the
    /// names that eSpeak's events have, with a space after each.
    pub fn align(
        &self,
        samples: &[f32],
        from: f64,
        to: f64,
        text: &str,
        phones: Vec<String>,
    ) -> std::result::Result<JsValue, JsError> {
        let words = self.unknown(text);
        let guess = |word: &str| {
            let phones = words
                .iter()
                .position(|w| w == word)
                .and_then(|i| phones.get(i));
            guess::pronunciations(&self.0.model, phones.map_or("", |p| p).split(' '))
        };
        let labels = self.0.labels(text);
        let alignment = self
            .0
            .align(samples, &labels, Some(&mut Noise::new()), guess)
            .map_err(failure)?;
        let Alignment {
            words,
            phones,
            sounding,
            unknown,
            likelihood,
        } = alignment.between(from, to);
        let (from, to) = sounding;
        let result = Result {
            words,
            phones,
            sounding: Sounding { from, to },
            unknown,
            likelihood,
        };
        Ok(result.serialize(&serde_wasm_bindgen::Serializer::json_compatible())?)
    }
}
