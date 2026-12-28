//! The pronunciation dictionary: for each word its phones and how likely each pronunciation is, with silence and without.
use crate::features::log;
use std::collections::HashSet;

/// One way to say a word.
#[derive(Debug, Clone, PartialEq)]
pub struct Pronunciation {
    /// Numbers of the model's phones.
    pub phones: Vec<u8>,
    /// In hundredths: how likely it is beside the most likely one; how likely silence is after it; and by how much its
    /// likelihood changes after silence and after another word. 0 for the last three: not known.
    pub hundredths: [u16; 4],
}

impl Pronunciation {
    pub fn new(phones: Vec<u8>) -> Pronunciation {
        Pronunciation {
            phones,
            hundredths: [100, 0, 0, 0],
        }
    }
}

/// Costs of a pronunciation, as negative logarithms: `LexiconCompiler.add_pronunciation` in Kalpy's fstext/lexicon.py.
#[derive(Debug, Clone, Copy)]
pub struct Costs {
    pub after_silence: f64,
    pub after_word: f64,
    pub silence_follows: f64,
    pub word_follows: f64,
}

/// MFA's silences, equal in both English models.
pub const SILENCE: f64 = 0.18;
pub const INITIAL_SILENCE: f64 = 0.18;
pub const FINAL_SILENCE: f64 = 0.99;
pub const FINAL_WORD: f64 = 0.01;

impl Pronunciation {
    pub fn costs(&self) -> Costs {
        let [probability, silence, after_silence, after_word] =
            self.hundredths.map(|h| f64::from(h) / 100.0);
        // MFA takes 0 for a number that is missing.
        let known = |p: f64, otherwise: f64| if p == 0.0 { otherwise } else { p };
        let word = -log(probability.max(0.01));
        let silence = known(silence, SILENCE);
        Costs {
            after_silence: word.abs() - log(known(after_silence, 1.0)),
            after_word: word.abs() - log(known(after_word, 1.0)),
            silence_follows: -log(silence),
            word_follows: -log(1.0 - silence),
        }
    }
}

/// Words in alphabetical order, one after the other in memory.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lexicon {
    text: String,
    /// Where each word ends in `text`.
    ends: Vec<u32>,
    /// Of all words: number of pronunciations; of each, the four numbers, the number of phones and the phones.
    entries: Vec<u8>,
    /// Where each word's entry starts.
    starts: Vec<u32>,
}

impl Lexicon {
    /// `words` in order.
    pub fn new<'a>(words: impl Iterator<Item = (&'a str, Vec<Pronunciation>)>) -> Lexicon {
        let mut lexicon = Lexicon::default();
        for (word, pronunciations) in words {
            lexicon.text += word;
            lexicon.ends.push(lexicon.text.len() as u32);
            lexicon.starts.push(lexicon.entries.len() as u32);
            lexicon.entries.push(pronunciations.len() as u8);
            for p in pronunciations {
                lexicon
                    .entries
                    .extend(p.hundredths.iter().flat_map(|h| h.to_le_bytes()));
                lexicon.entries.push(p.phones.len() as u8);
                lexicon.entries.extend(p.phones);
            }
        }
        lexicon
    }

    /// MFA's text format: word, up to four numbers, phones. `number` gives that of a phone.
    pub fn parse(text: &str, number: impl Fn(&str) -> Option<u8>) -> Result<Lexicon, String> {
        let mut words: Vec<(String, Pronunciation)> = Vec::new();
        let mut known = HashSet::new();
        for line in text.lines() {
            let mut fields = line.split_whitespace().peekable();
            let Some(word) = fields.next() else { continue };
            let mut hundredths = [100, 0, 0, 0];
            for slot in &mut hundredths {
                // As MFA tells them from phones.
                let Some(value) = fields.next_if(|f| f.contains('.')) else {
                    break;
                };
                let value: f64 = value
                    .parse()
                    .map_err(|_| format!("no number in {line:?}"))?;
                *slot = (value * 100.0).round() as u16;
            }
            let phones = fields.map(&number).collect::<Option<Vec<u8>>>();
            let phones =
                phones.ok_or_else(|| format!("a phone that the model does not know: {line:?}"))?;
            let word = word.to_lowercase();
            if !phones.is_empty() && known.insert((word.clone(), phones.clone())) {
                words.push((word, Pronunciation { phones, hundredths }));
            }
        }
        words.sort_by(|a, b| a.0.cmp(&b.0));
        let groups = words.chunk_by(|a, b| a.0 == b.0);
        Ok(Lexicon::new(groups.map(|g| {
            (&g[0].0[..], g.iter().map(|(_, p)| p.clone()).collect())
        })))
    }

    pub fn len(&self) -> usize {
        self.ends.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    fn word(&self, i: usize) -> &str {
        let start = if i == 0 { 0 } else { self.ends[i - 1] };
        &self.text[start as usize..self.ends[i] as usize]
    }

    fn find(&self, word: &str) -> Option<usize> {
        let (mut low, mut high) = (0, self.len());
        while low < high {
            let middle = (low + high) / 2;
            match self.word(middle).cmp(word) {
                std::cmp::Ordering::Less => low = middle + 1,
                std::cmp::Ordering::Equal => return Some(middle),
                std::cmp::Ordering::Greater => high = middle,
            }
        }
        None
    }

    pub fn contains(&self, word: &str) -> bool {
        self.find(word).is_some()
    }

    fn entry(&self, i: usize) -> Vec<Pronunciation> {
        let mut rest = &self.entries[self.starts[i] as usize..];
        let mut take = |n: usize| {
            let (head, tail) = rest.split_at(n);
            rest = tail;
            head
        };
        (0..take(1)[0])
            .map(|_| {
                let numbers = take(8).as_chunks::<2>().0;
                let hundredths = std::array::from_fn(|k| u16::from_le_bytes(numbers[k]));
                let n = take(1)[0] as usize;
                Pronunciation {
                    phones: take(n).to_vec(),
                    hundredths,
                }
            })
            .collect()
    }

    /// Empty for a word that it does not have.
    pub fn pronunciations(&self, word: &str) -> Vec<Pronunciation> {
        self.find(word).map_or(Vec::new(), |i| self.entry(i))
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, Vec<Pronunciation>)> {
        (0..self.len()).map(|i| (self.word(i), self.entry(i)))
    }
}
