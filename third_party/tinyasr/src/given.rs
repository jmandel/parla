//! Added for Parla: several readings of a short sound, and how probable given texts are for it.

use alloc::string::String;
use alloc::vec::Vec;

use crate::model::Token;
use crate::text::EOU_TOKEN;
use crate::Models;

/// A text that the search has to write: in small letters, "▁" before each word.
pub(crate) struct Given(String);

impl Given {
    pub(crate) fn new(text: &str) -> Given {
        Given(text.split_whitespace().flat_map(|w| ["▁".into(), w.to_lowercase()]).collect())
    }

    /// Bytes of the text that are written once this piece follows the first `at`; None if it does not fit. Capitals do not
    /// matter; punctuation may follow the end.
    pub(crate) fn after(&self, at: usize, piece: &str) -> Option<usize> {
        let piece = piece.to_lowercase();
        if !piece.is_empty() && self.0[at..].starts_with(&piece) {
            return Some(at + piece.len());
        }
        (at == self.0.len() && !piece.contains(|c: char| c.is_alphanumeric() || c == '▁')).then_some(at)
    }

    pub(crate) fn reached(&self, pieces: &[String], toks: &[Token]) -> usize {
        toks.iter().fold(0, |at, t| self.after(at, &pieces[t.id as usize]).unwrap_or(at))
    }

    fn complete(&self, pieces: &[String], toks: &[Token]) -> bool {
        self.reached(pieces, toks) == self.0.len()
    }
}

/// The recogniser's view of up to about 30 s of sound, taken as one piece: 16 kHz, with some silence on both sides.
pub struct Heard<'m> {
    models: &'m Models,
    language: usize,
    encoded: Vec<f32>,
    frames: usize,
}

impl<'m> Heard<'m> {
    pub fn new(models: &'m Models, samples: &[f32], language: &str) -> Result<Heard<'m>, String> {
        let language = models.one_lang(language)?;
        let (encoded, frames) = models.with_threads(|| models.asr.encode_audio(samples, language)).unwrap_or_default();
        Ok(Heard { models, language, encoded, frames })
    }

    /// Different texts, the most probable first, with their log-probabilities.
    pub fn readings(&self, beam: usize) -> Vec<(String, f32)> {
        let pieces = &self.models.asr.pieces;
        let mut out: Vec<(String, f32)> = Vec::new();
        for (toks, logp) in self.search(beam, None) {
            let text: String = toks.iter().filter(|t| t.id != EOU_TOKEN).map(|t| pieces[t.id as usize].as_str()).collect();
            let text = text.replace('▁', " ").trim().into();
            match out.iter_mut().find(|(o, _)| *o == text) {
                Some((_, p)) => *p = sum(*p, logp),
                None => out.push((text, logp)),
            }
        }
        out.sort_by(|a, b| b.1.total_cmp(&a.1));
        out
    }

    /// Log-probability of the text, however it is cut into pieces; minus infinity if the recogniser cannot write it.
    pub fn score(&self, text: &str, beam: usize) -> f32 {
        let given = Given::new(text);
        let pieces = &self.models.asr.pieces;
        self.search(beam, Some(&given)).iter().filter(|(toks, _)| given.complete(pieces, toks)).fold(f32::NEG_INFINITY, |p, (_, logp)| sum(p, *logp))
    }

    fn search(&self, beam: usize, given: Option<&Given>) -> Vec<(Vec<Token>, f32)> {
        self.models.with_threads(|| self.models.asr.readings(&self.encoded, self.frames, self.language, beam, given))
    }
}

fn sum(a: f32, b: f32) -> f32 {
    let (high, low) = (a.max(b), a.min(b));
    if low == f32::NEG_INFINITY { high } else { high + (low - high).exp().ln_1p() }
}
