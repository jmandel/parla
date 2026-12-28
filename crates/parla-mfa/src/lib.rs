//! Aligning a text with a recording as the Montreal Forced Aligner (MFA) does: hidden Markov models of phones in their
//! surroundings, whose states are mixtures of Gaussians over cepstral coefficients, and the best path of the recording through the
//! pronunciations of the words. After MFA 3.4 (MIT), its library Kalpy (MIT) and Kaldi (Apache 2.0); each file names its sources.
//!
//! [`Aligner::align`] is what `mfa align_one` does: one pass with the model for all speakers. (`mfa align` adapts to the speaker in
//! a second pass if there are more than five seconds of speech; for single recordings that brings nothing, see
//! docs/speech-models.md.) The model and the dictionary are given as bytes (`pack.rs`).
use features::{Noise, RATE};
use lexicon::{Lexicon, Pronunciation};
use model::{Matrix, Model};
use parla_core::textgrid::Interval;
use search::Path;
use text::{Label, Part};

pub mod features;
pub mod graph;
pub mod guess;
pub mod kaldi;
pub mod lexicon;
pub mod model;
pub mod pack;
pub mod search;
pub mod text;
mod web;

/// Names of the phones for silence and for noise, in all models of MFA.
const SILENCE: &str = "sil";
const NOISE: &str = "spn";

pub struct Aligner {
    pub model: Model,
    pub lexicon: Lexicon,
    /// Tried one after the other; `search::BEAMS` as in MFA.
    pub beams: Vec<f64>,
}

/// Words and phones without gaps from 0 to the end of the recording. Silence has no label.
#[derive(Debug, Clone, PartialEq)]
pub struct Alignment {
    pub words: Vec<Interval>,
    pub phones: Vec<Interval>,
    /// Where the first word starts and the last one ends.
    pub sounding: (f64, f64),
    /// Of the words, those with a part that is not in the dictionary.
    pub unknown: Vec<Interval>,
    /// Logarithm of the likelihood, for each frame. In clear recordings about -47 (-54 to -42) with the right text; with another
    /// text about -57. Noise lowers it as well.
    pub likelihood: f64,
}

impl Alignment {
    /// In the time of a recording of which this was the part between `from` and `to`.
    pub fn between(mut self, from: f64, to: f64) -> Alignment {
        let end = self.words.last().map(|l| l.end);
        for tier in [&mut self.words, &mut self.phones, &mut self.unknown] {
            for i in tier.iter_mut() {
                let time = |t: f64| {
                    if Some(t) == end {
                        to
                    } else {
                        (from + t).min(to)
                    }
                };
                (i.start, i.end) = (time(i.start), time(i.end));
            }
        }
        self.sounding = (from + self.sounding.0, (from + self.sounding.1).min(to));
        self
    }
}

impl Aligner {
    /// The words of a text, in the order in which their parts are said.
    pub fn labels(&self, text: &str) -> Vec<Label> {
        text::labels(text, &self.lexicon)
    }

    /// `samples` at 16 kHz with one channel, between -1 and 1. `guess` gives pronunciations of a word that is not in the
    /// dictionary; if there are none, the word counts as noise, as in MFA. `noise` is only for comparing with MFA, which adds a
    /// little to the sound.
    pub fn align(
        &self,
        samples: &[f32],
        labels: &[Label],
        noise: Option<&mut Noise>,
        mut guess: impl FnMut(&str) -> Vec<Vec<u8>>,
    ) -> Result<Alignment, String> {
        if labels.is_empty() {
            return Err("There is no text to align.".into());
        }
        let unknown = "The model has no silence.";
        let silence = self.model.phone(SILENCE).ok_or(unknown)?;
        let other = vec![Pronunciation::new(vec![self
            .model
            .phone(NOISE)
            .ok_or(unknown)?])];
        // Which label each part belongs to.
        let mut label_of = Vec::new();
        let mut parts = Vec::new();
        for (i, part) in labels
            .iter()
            .enumerate()
            .flat_map(|(i, l)| l.parts.iter().map(move |p| (i, p)))
        {
            let known = match part {
                Part::Word(word) => self.lexicon.pronunciations(word),
                Part::Unknown(word) => guess(word)
                    .into_iter()
                    .filter(|p| !p.is_empty())
                    .map(Pronunciation::new)
                    .collect(),
                Part::Noise => Vec::new(),
            };
            label_of.push(i);
            parts.push(if known.is_empty() {
                other.clone()
            } else {
                known
            });
        }

        if !samples.iter().all(|s| s.is_finite()) {
            return Err("The recording has samples that are not numbers.".into());
        }
        if samples.iter().all(|&s| s == 0.0) {
            return Err("There is no sound here.".into());
        }
        let features = features::features(samples, &self.model.lda, noise);
        let (graph, path) = self.pass(&features, &parts, silence)?;
        let duration = samples.len() as f64 / features::SAMPLE_RATE as f64;
        let ends = path
            .phones
            .iter()
            .skip(1)
            .map(|&(t, _)| t as f64 / RATE)
            .chain([duration]);
        // With the number of the label, none for silence.
        let mut words: Vec<(Option<usize>, Interval)> = Vec::new();
        let mut phones = Vec::new();
        for (&(start, phone), end) in path.phones.iter().zip(ends) {
            let start = start as f64 / RATE;
            let phone = graph.phones[phone as usize];
            let label = phone.word.map(|(w, _)| label_of[w as usize]);
            let name = label.map_or("", |_| &self.model.phones[phone.phone as usize]);
            let interval = |text: &str| Interval {
                start,
                end,
                text: text.into(),
            };
            phones.push(interval(name));
            // A silence within a label belongs to it.
            let same = words
                .iter()
                .rposition(|w| w.0.is_some())
                .filter(|&i| label.is_some() && words[i].0 == label);
            match same {
                Some(i) => {
                    words.truncate(i + 1);
                    words[i].1.end = end;
                }
                None => words.push((label, interval(label.map_or("", |l| &labels[l].text)))),
            }
        }
        let spoken = || words.iter().filter(|w| w.0.is_some());
        let sounding = spoken().next().zip(spoken().next_back());
        let has_unknown = |l: usize| {
            labels[l]
                .parts
                .iter()
                .any(|p| matches!(p, Part::Unknown(_)))
        };
        Ok(Alignment {
            sounding: sounding.map_or((0.0, duration), |(a, b)| (a.1.start, b.1.end)),
            unknown: words
                .iter()
                .filter(|w| w.0.is_some_and(has_unknown))
                .map(|w| w.1.clone())
                .collect(),
            words: words.into_iter().map(|w| w.1).collect(),
            phones,
            likelihood: path.likelihood / features.len() as f64,
        })
    }

    fn pass(
        &self,
        features: &Matrix,
        words: &[Vec<Pronunciation>],
        silence: u8,
    ) -> Result<(graph::Graph, Path), String> {
        // Each phone needs a frame.
        let shortest = |w: &Vec<Pronunciation>| w.iter().map(|p| p.phones.len()).min();
        if words.iter().filter_map(shortest).sum::<usize>() > features.len() {
            return Err("The recording is too short for this text.".into());
        }
        let graph = graph::Graph::new(&self.model, words, silence)?;
        let mut paths = self
            .beams
            .iter()
            .map(|&beam| search::best_path(&self.model, &graph, features, beam));
        let path = paths.find_map(|path| path);
        let path = path.ok_or(
            "The text does not fit the sound: no way was found to place all its words in it.",
        )?;
        Ok((graph, path))
    }
}
