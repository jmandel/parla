//! From a text to words of the dictionary, as MFA's tokenization/simple.py does: small letters, no punctuation, and a word that is not
//! in the dictionary is divided at hyphens and before endings such as "'s" if that helps.
//!
//! Different from MFA, so that whatever is spoken gets a place:
//! - Numbers and signs such as "&" or "%" are left whole for the synthesiser, which knows how to say them. MFA drops the signs
//!   and takes "3.5" for two unknown words.
//! - Words in round brackets are words. MFA takes everything in any brackets for one noise.
use crate::lexicon::Lexicon;

/// What stands between two spaces in the text, with punctuation that stands alone added to the word before it.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub text: String,
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Word(String),
    /// Not in the dictionary.
    Unknown(String),
    /// Something else than words, written in square, curly or angle brackets.
    Noise,
}

/// MFA's punctuation, without brackets.
const PUNCTUATION: &str =
    "、。।，？！!@→\"”“„–,.:;—¿?¡：|؟\\&%#*،~【】…‥「」『』〝〟″⟨⟩♪・‚‹›«»～′$+=۔―";
/// They are said when they stand in a word or alone.
const SAID: &str = "&%$+=@#°€£";
const HYPHENS: &str = "-‑/";
const APOSTROPHE: char = '\'';

fn is_in(set: &str) -> impl Fn(char) -> bool + Copy + '_ {
    move |c| set.contains(c)
}

/// The words of `text`; none if there is nothing to say in it.
pub fn labels(text: &str, lexicon: &Lexicon) -> Vec<Label> {
    let mut labels: Vec<Label> = Vec::new();
    // Punctuation before the first word.
    let mut before = String::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let end = match closing(rest) {
            Some(end) => {
                end + rest[end..]
                    .find(char::is_whitespace)
                    .unwrap_or(rest.len() - end)
            }
            None => rest.find(char::is_whitespace).unwrap_or(rest.len()),
        };
        let (token, others) = rest.split_at(end);
        rest = others.trim_start();
        let parts = parts(token, lexicon);
        if !parts.is_empty() {
            let text = std::mem::take(&mut before) + token;
            labels.push(Label { text, parts });
        } else if let Some(last) = labels.last_mut() {
            last.text = format!("{} {token}", last.text);
        } else {
            before += &format!("{token} ");
        }
    }
    labels
}

/// Where the brackets of a noise at the start of `text` end; it may contain spaces.
fn closing(text: &str) -> Option<usize> {
    let close = match text.chars().next()? {
        '[' => ']',
        '<' => '>',
        '{' => '}',
        _ => return None,
    };
    text.find(close).map(|i| i + close.len_utf8())
}

fn parts(token: &str, lexicon: &Lexicon) -> Vec<Part> {
    if closing(token).is_some() {
        return vec![Part::Noise];
    }
    let clean: String = token
        .to_lowercase()
        .replace(['’', '‘'], "'")
        .replace(['(', ')', '（', '）', '[', ']', '{', '}', '<', '>'], " ");
    let clean = clean.trim();
    let is_number = clean.contains(|c: char| c.is_numeric());
    if is_number || clean.contains(is_in(SAID)) {
        // Without the punctuation around it.
        let quiet = |c: char| {
            (is_in(PUNCTUATION)(c) || is_in(HYPHENS)(c) || c == APOSTROPHE) && !is_in(SAID)(c)
        };
        let start = if is_number {
            clean.trim_start_matches(|c| quiet(c) && !"-.'".contains(c))
        } else {
            clean.trim_start_matches(quiet)
        };
        let said = start.trim_end_matches(quiet);
        return if said.is_empty() {
            Vec::new()
        } else {
            vec![Part::Unknown(said.into())]
        };
    }
    let pieces = clean.split(|c: char| c.is_whitespace() || is_in(PUNCTUATION)(c));
    pieces
        .filter(|p| p.contains(|c| !is_in(HYPHENS)(c) && c != APOSTROPHE))
        .flat_map(|p| divided(p, lexicon))
        .map(|w| {
            if lexicon.contains(&w) {
                Part::Word(w)
            } else {
                Part::Unknown(w)
            }
        })
        .collect()
}

/// `SplitWordsFunction.split_clitics`: in parts if at least one of them is a word.
fn divided(word: &str, lexicon: &Lexicon) -> Vec<String> {
    if lexicon.contains(word) {
        return vec![word.into()];
    }
    let mut parts = Vec::new();
    let mut helps = false;
    for piece in word.split(is_in(HYPHENS)).filter(|p| !p.is_empty()) {
        if !piece.contains(APOSTROPHE) {
            helps |= lexicon.contains(piece);
            parts.push(piece.to_owned());
            continue;
        }
        let bare = piece
            .strip_prefix(APOSTROPHE)
            .or(piece.strip_suffix(APOSTROPHE));
        if let Some(bare) = bare.filter(|b| lexicon.contains(b)) {
            helps = true;
            parts.push(bare.to_owned());
            continue;
        }
        // Beginnings such as "d'" and endings such as "'s", until the rest is a word.
        let mut middle = piece;
        while let Some(end) = middle
            .match_indices(APOSTROPHE)
            .map(|(i, _)| i + 1)
            .find(|&i| i > 1 && i < middle.len() && lexicon.contains(&middle[..i]))
        {
            helps = true;
            parts.push(middle[..end].to_owned());
            middle = &middle[end..];
            if lexicon.contains(middle) {
                break;
            }
        }
        let mut endings = Vec::new();
        if !lexicon.contains(middle) {
            while let Some(start) = middle
                .match_indices(APOSTROPHE)
                .map(|(i, _)| i)
                .find(|&i| i > 0 && lexicon.contains(&middle[i..]))
            {
                helps = true;
                endings.push(middle[start..].to_owned());
                middle = &middle[..start];
                if lexicon.contains(middle) {
                    break;
                }
            }
        }
        let middle = middle.trim_matches(APOSTROPHE);
        if !middle.is_empty() {
            helps |= lexicon.contains(middle);
            parts.push(middle.to_owned());
        }
        parts.extend(endings.into_iter().rev());
    }
    if helps {
        parts
    } else {
        vec![word.trim_matches(APOSTROPHE).into()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexicon::Pronunciation;

    /// Each label with its parts; "?" marks those that are not in the dictionary.
    fn read(text: &str) -> Vec<String> {
        let mut words = [
            "'s", "'ll", "o'", "a", "don't", "clock", "dog", "known", "man", "of", "the", "well",
            "'cause", "they",
        ];
        words.sort_unstable();
        let lexicon = Lexicon::new(
            words
                .into_iter()
                .map(|w| (w, vec![Pronunciation::new(vec![1])])),
        );
        let part = |p: Part| match p {
            Part::Word(w) => w,
            Part::Unknown(w) => format!("?{w}"),
            Part::Noise => "noise".into(),
        };
        let label = |l: Label| {
            format!(
                "{} = {}",
                l.text,
                l.parts.into_iter().map(part).collect::<Vec<_>>().join(" ")
            )
        };
        labels(text, &lexicon).into_iter().map(label).collect()
    }

    #[test]
    fn words_of_a_text() {
        assert_eq!(
            read("The man, of THE dog."),
            [
                "The = the",
                "man, = man",
                "of = of",
                "THE = the",
                "dog. = dog"
            ]
        );
        assert_eq!(
            read("man’s dogs Don’t"),
            ["man’s = man 's", "dogs = ?dogs", "Don’t = don't"]
        );
        assert_eq!(
            read("well-known man-zorb zorb-blat"),
            [
                "well-known = well known",
                "man-zorb = man ?zorb",
                "zorb-blat = ?zorb-blat"
            ]
        );
        assert_eq!(
            read("o'clock 'cause 'dog' zorb's man'll's"),
            [
                "o'clock = o' clock",
                "'cause = 'cause",
                "'dog' = dog",
                "zorb's = ?zorb 's",
                "man'll's = man 'll 's"
            ]
        );
    }

    #[test]
    fn what_is_not_a_word() {
        assert_eq!(
            read("the man — of… - dog"),
            ["the = the", "man — = man", "of… - = of", "dog = dog"]
        );
        assert_eq!(read("— \"the man\""), ["— \"the = the", "man\" = man"]);
        assert_eq!(
            read("(the man) [door slams] <x> the[n]"),
            [
                "(the = the",
                "man) = man",
                "[door slams] = noise",
                "<x> = noise",
                "the[n] = the ?n"
            ]
        );
        for text in ["", " \n", "...", "- '", "()"] {
            assert!(read(text).is_empty(), "{text:?}");
        }
    }

    #[test]
    fn numbers_and_signs_stay_whole() {
        assert_eq!(
            read("3.5%, 1,000. \"$5\" 10:30 & man-2 -3"),
            [
                "3.5%, = ?3.5%",
                "1,000. = ?1,000",
                "\"$5\" = ?$5",
                "10:30 = ?10:30",
                "& = ?&",
                "man-2 = ?man-2",
                "-3 = ?-3"
            ]
        );
    }
}
