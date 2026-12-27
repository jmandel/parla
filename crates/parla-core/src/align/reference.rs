//! What a synthesiser spoke, with the times of its words and phones: dwtools/SpeechSynthesizer.cpp, by David Weenink
//! and Paul Boersma.
use super::tier::{interval, IntervalTier};
use crate::{resample, textgrid::Interval, Error, Result, Sampled, Sound};

/// eSpeak's kinds of events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    Word,
    /// The start of a clause.
    Sentence,
    Mark,
    Play,
    /// Of a clause.
    End,
    Terminated,
    Phone,
}

impl EventKind {
    /// eSpeak's number.
    pub fn number(self) -> i32 {
        self as i32 + 1
    }

    /// From the number in eSpeak's `espeak_EVENT_TYPE`.
    pub fn from_number(number: i32) -> Option<Self> {
        Some(match number {
            1 => EventKind::Word,
            2 => EventKind::Sentence,
            3 => EventKind::Mark,
            4 => EventKind::Play,
            5 => EventKind::End,
            6 => EventKind::Terminated,
            7 => EventKind::Phone,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    /// In characters from the start of the text, counted from 1.
    pub text_position: i32,
    pub milliseconds: i32,
    /// Of a phone, otherwise empty.
    pub name: String,
}

impl Event {
    /// From the numbers and the bytes that eSpeak gives. `None` for a kind that Praat ignores.
    pub fn new(kind: i32, text_position: i32, milliseconds: i32, name: [u8; 8]) -> Option<Self> {
        let length = name.iter().position(|&b| b == 0).unwrap_or(name.len());
        let name = &name[..length];
        Some(Event {
            kind: EventKind::from_number(kind)?,
            text_position,
            milliseconds,
            // eSpeak cuts names after 8 bytes, which may be in a character. Then Praat reads them as Latin-1.
            name: match std::str::from_utf8(name) {
                Ok(name) => name.to_owned(),
                Err(_) => name.iter().map(|&b| b as char).collect(),
            },
        })
    }
}

/// A text as eSpeak speaks it.
#[derive(Debug, Clone, PartialEq)]
pub struct Speech {
    pub sample_rate: f64,
    pub samples: Vec<i16>,
    pub events: Vec<Event>,
}

/// The text as sound at some sampling frequency, and Praat's four tiers of it: sentence, clause, word and phone.
/// The tier of clauses has no labels here.
#[derive(Debug, Clone, PartialEq)]
pub struct Reference {
    pub sound: Sound,
    pub tiers: [IntervalTier; 4],
}

fn nothing() -> Error {
    Error::Analysis("The synthesiser gave no sound for this text.".into())
}

impl Reference {
    /// `SpeechSynthesizer_to_Sound`.
    pub fn new(speech: &Speech, text: &str, sample_rate: f64) -> Result<Reference> {
        let (Some(first), Some(last)) = (speech.events.first(), speech.events.last()) else {
            return Err(nothing());
        };
        if speech.samples.is_empty() || speech.sample_rate.is_nan() || speech.sample_rate <= 0.0 {
            return Err(nothing());
        }
        let mut sound = to_sound(speech);
        if sample_rate != speech.sample_rate {
            sound = resample::resample(&sound, sample_rate, resample::PRECISION)?;
        }
        let xmin = sound.axis.xmin.min(seconds(first));
        let xmax = sound.axis.xmax.max(seconds(last));
        let tiers = tiers(&speech.events, text, xmin, xmax)?;
        let part = |tier: IntervalTier| tier.part(sound.axis.xmin, sound.axis.xmax);
        Ok(Reference {
            tiers: tiers.map(part),
            sound,
        })
    }
}

fn seconds(event: &Event) -> f64 {
    event.milliseconds as f64 * 0.001
}

fn to_sound(speech: &Speech) -> Sound {
    let nx = speech.samples.len();
    let dx = 1.0 / speech.sample_rate;
    Sound {
        axis: Sampled {
            xmin: 0.0,
            xmax: nx as f64 * dx,
            nx,
            dx,
            x1: dx / 2.0,
        },
        channels: vec![speech.samples.iter().map(|&x| x as f64 / 32768.0).collect()],
    }
}

/// Characters `from..to` of the text, counted from 1, without white space at the end.
fn label(text: &[char], from: i32, to: i32) -> String {
    let index = |position: i32| (position.max(1) as usize - 1).min(text.len());
    let label = &text[index(from)..index(to).max(index(from))];
    let mut end = label.len();
    // The first character always stays.
    while end > 1 && matches!(label[end - 1], ' ' | '\t' | '\r' | '\n') {
        end -= 1;
    }
    label[..end].iter().collect()
}

/// `Table_to_TextGrid`.
fn tiers(events: &[Event], text: &str, xmin: f64, xmax: f64) -> Result<[IntervalTier; 4]> {
    let characters: Vec<char> = text.chars().collect();
    let length = characters.len() as i32;
    let mut sentence = IntervalTier::new(xmin, xmax);
    sentence.intervals[0].text = text.to_owned();
    let [mut clauses, mut words, mut phones] = [(); 3].map(|()| IntervalTier::new(xmin, xmax));
    let out_of_range = || Error::Analysis("The synthesiser gave a time outside its sound.".into());

    let mut word_start = 1;
    let mut in_word = false;
    let mut last_phone = xmin;
    for event in events {
        let time = seconds(event);
        let position = event.text_position;
        match event.kind {
            EventKind::Sentence => {
                clauses.split_last(time);
            }
            EventKind::End => {
                clauses.split_last(time);
                if position <= length {
                    // The end of a clause is also the end of a word, so that the next word does not end this one.
                    let text = label(&characters, word_start, position.saturating_add(1));
                    match words.split_last(time) {
                        Some([left, _]) => left.text = text,
                        None => words.intervals.last_mut().ok_or_else(nothing)?.text = text,
                    }
                    in_word = false;
                }
            }
            EventKind::Word => {
                if position < word_start {
                    continue;
                }
                // Counting the last character, if the word starts there.
                let end = position.saturating_add((position == length) as i32);
                if let Some([left, _]) = words.split_last(time) {
                    left.text = if in_word {
                        label(&characters, word_start, end)
                    } else {
                        String::new()
                    };
                }
                in_word = true;
                word_start = position;
            }
            EventKind::Phone => {
                let last = phones.intervals.last_mut().ok_or_else(nothing)?;
                let mut start = time;
                if time > last_phone {
                    if time > last.start && time < last.end {
                        phones.split_last(time).ok_or_else(out_of_range)?[1].text =
                            event.name.clone();
                    }
                } else if !event.name.is_empty() {
                    last.text = event.name.clone();
                } else {
                    // Two at the same time, the second a pause: it starts a little later.
                    start = 0.001 * last.end + 0.999 * last.start;
                    phones.split_last(start).ok_or_else(out_of_range)?;
                }
                last_phone = start;
            }
            EventKind::Mark | EventKind::Play | EventKind::Terminated => {}
        }
    }
    for tier in [&mut clauses, &mut words, &mut phones] {
        tier.sort();
    }
    join_pauses(&mut phones);
    for tier in [&mut words, &mut clauses] {
        tier.intervals.retain(|i| !nearly_equal(i.start, i.end));
    }
    add_pauses(&mut words, &phones);
    join_pauses(&mut words);
    Ok([sentence, clauses, words, phones])
}

/// `IntervalTier_mergeSpecialIntervals`: joins intervals without a label, or with eSpeak's sign for a pause.
fn join_pauses(tier: &mut IntervalTier) {
    let is_pause = |i: &Interval| matches!(&i.text[..], "" | "\u{1}");
    let intervals = &mut tier.intervals;
    let mut right_is_pause = intervals.last().is_some_and(is_pause);
    for right in (1..intervals.len()).rev() {
        let left_is_pause = is_pause(&intervals[right - 1]);
        if left_is_pause && right_is_pause {
            let end = intervals.remove(right).end;
            intervals[right - 1] = interval(intervals[right - 1].start, end, "");
        }
        right_is_pause = left_is_pause;
    }
}

fn nearly_equal(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * a.abs()
}

/// `IntervalTier_insertEmptyIntervalsFromOtherTier`: the pauses between phones are more precise than those between words.
fn add_pauses(to: &mut IntervalTier, from: &IntervalTier) {
    for pause in from.intervals.iter().filter(|i| i.text.is_empty()) {
        if let Some(i) = to.index_at(pause.start, false) {
            let word = &mut to.intervals[i];
            if !nearly_equal(word.start, pause.start) {
                let rest = interval(pause.start, word.end, "");
                word.end = pause.start;
                to.insert(rest);
            }
        }
        if let Some(i) = to.index_at(pause.end, true) {
            let word = &mut to.intervals[i];
            if !nearly_equal(pause.end, word.end) {
                let first = interval(word.start, pause.end, "");
                word.start = pause.end;
                to.insert(first);
            }
        }
    }
}
