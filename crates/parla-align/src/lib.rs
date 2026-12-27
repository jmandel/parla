//! Aligning a text with a recording, for the web app: a module of its own, so that the app loads it only when someone
//! uses it. The synthesiser is another module (third_party/espeak-ng). web/src/engine/align/aligner.ts joins them.
use parla_core::{
    align::{insert, Alignment, Event, Recording, Speech},
    textgrid::{Interval, TextGrid},
    Error,
};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

type JsResult = Result<JsValue, JsError>;

fn failure(e: Error) -> JsError {
    JsError::new(&e.to_string())
}

fn to_js(value: &impl Serialize) -> JsResult {
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();
    Ok(value.serialize(&serializer)?)
}

/// See `Alignment` in web/src/engine/align/aligner.ts.
#[derive(Serialize, Deserialize)]
struct Words {
    words: Vec<Interval>,
    phones: Vec<Interval>,
    sounding: Sounding,
}

#[derive(Serialize, Deserialize)]
struct Sounding {
    from: f64,
    to: f64,
}

impl From<Alignment> for Words {
    fn from(a: Alignment) -> Self {
        let (from, to) = a.sounding;
        Words {
            words: a.words,
            phones: a.phones,
            sounding: Sounding { from, to },
        }
    }
}

impl From<Words> for Alignment {
    fn from(w: Words) -> Self {
        Alignment {
            words: w.words,
            phones: w.phones,
            sounding: (w.sounding.from, w.sounding.to),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum Outcome {
    Alignment(Words),
    /// With the synthesiser's next try it may go better.
    Again(String),
}

#[wasm_bindgen]
pub struct Aligner {
    recording: Recording,
    text: String,
    rate: i32,
}

#[wasm_bindgen]
impl Aligner {
    /// `job` is what the engine's `alignJob` gives.
    #[wasm_bindgen(constructor)]
    pub fn new(job: &[f64], text: String) -> Result<Aligner, JsError> {
        let recording = Recording::from_job(job).map_err(failure)?;
        let rate = recording.words_per_minute(&text).map_err(failure)?;
        Ok(Aligner {
            recording,
            text,
            rate,
        })
    }

    /// How fast the synthesiser should speak.
    #[wasm_bindgen(getter, js_name = wordsPerMinute)]
    pub fn words_per_minute(&self) -> i32 {
        self.rate
    }

    /// `events` as the synthesiser has them in its memory, six numbers each.
    pub fn align(&self, sample_rate: f64, samples: Vec<i16>, events: &[i32]) -> JsResult {
        let event = |&[kind, position, milliseconds, _, a, b]: &[i32; 6]| {
            let mut name = [0; 8];
            name[..4].copy_from_slice(&a.to_le_bytes());
            name[4..].copy_from_slice(&b.to_le_bytes());
            Event::new(kind, position, milliseconds, name)
        };
        let speech = Speech {
            sample_rate,
            samples,
            events: events.as_chunks().0.iter().filter_map(event).collect(),
        };
        match self.recording.align(&self.text, &speech) {
            Ok(alignment) => to_js(&Outcome::Alignment(alignment.into())),
            Err(e) if e.again => to_js(&Outcome::Again(e.error.to_string())),
            Err(e) => Err(failure(e.error)),
        }
    }
}

/// A TextGrid with the result in the tiers where Praat puts it: `parla_core::align::insert`. Indices count from 0.
#[wasm_bindgen(js_name = insertAlignment)]
pub fn insert_alignment(
    grid: JsValue,
    tier: usize,
    interval: usize,
    alignment: JsValue,
) -> JsResult {
    let mut grid: TextGrid = serde_wasm_bindgen::from_value(grid)?;
    let words: Words = serde_wasm_bindgen::from_value(alignment)?;
    insert(&mut grid, tier, interval, Some(&words.into())).map_err(failure)?;
    to_js(&grid)
}

/// Unlike Praat, the silence outside the first and the last word in intervals of its own, without a label.
#[wasm_bindgen(js_name = separateSilence)]
pub fn separate_silence(alignment: JsValue) -> JsResult {
    let words: Words = serde_wasm_bindgen::from_value(alignment)?;
    to_js(&Words::from(Alignment::from(words).without_outer_silence()))
}
