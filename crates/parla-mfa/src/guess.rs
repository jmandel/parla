//! Pronunciations of words that the dictionary does not have: from the phones that eSpeak NG says, which the app has for Praat's
//! aligner. eSpeak does not tell where the stress is, and names some sounds that the model does not know apart; the recording decides.
use crate::model::Model;

/// eSpeak's American phones in the International Phonetic Alphabet, without marks for length, as phones of the ARPABET. An "?" stands
/// for the stress of a vowel.
const PHONES: &[(&str, &str)] = &[
    ("i", "IY?"),
    ("ɪ", "IH?"),
    ("ᵻ", "IH0"),
    ("e", "EH?"),
    ("ɛ", "EH?"),
    ("eɪ", "EY?"),
    ("æ", "AE?"),
    ("a", "AE?"),
    ("ɑ", "AA?"),
    ("ɒ", "AA?"),
    ("ɔ", "AO?"),
    ("o", "OW?"),
    ("oʊ", "OW?"),
    ("əʊ", "OW?"),
    ("ʊ", "UH?"),
    ("u", "UW?"),
    ("ʉ", "UW?"),
    ("ʌ", "AH?"),
    ("ə", "AH0"),
    ("ɐ", "AH0"),
    ("ɚ", "ER0"),
    ("ɜ", "ER?"),
    ("ɝ", "ER?"),
    ("aɪ", "AY?"),
    ("aʊ", "AW?"),
    ("ɔɪ", "OY?"),
    ("ɔɹ", "AO? R"),
    ("oɹ", "AO? R"),
    ("ɑɹ", "AA? R"),
    ("ɪɹ", "IH? R"),
    ("ɛɹ", "EH? R"),
    ("ʊɹ", "UH? R"),
    ("aɪɚ", "AY? ER0"),
    ("aɪə", "AY? AH0"),
    ("aʊɚ", "AW? ER0"),
    ("iə", "IY? AH0"),
    ("əl", "AH0 L"),
    ("n̩", "AH0 N"),
    ("m̩", "AH0 M"),
    ("l̩", "AH0 L"),
    ("p", "P"),
    ("b", "B"),
    ("t", "T"),
    ("d", "D"),
    ("ɾ", "T"),
    ("ʔ", "T"),
    ("k", "K"),
    ("ɡ", "G"),
    ("g", "G"),
    ("tʃ", "CH"),
    ("dʒ", "JH"),
    ("f", "F"),
    ("v", "V"),
    ("θ", "TH"),
    ("ð", "DH"),
    ("s", "S"),
    ("z", "Z"),
    ("ʃ", "SH"),
    ("ʒ", "ZH"),
    ("h", "HH"),
    ("x", "K"),
    ("ç", "HH"),
    ("m", "M"),
    ("n", "N"),
    ("ŋ", "NG"),
    ("l", "L"),
    ("ɫ", "L"),
    ("ɬ", "L"),
    ("ɹ", "R"),
    ("r", "R"),
    ("w", "W"),
    ("ʍ", "W"),
    ("j", "Y"),
];

/// With so many vowels the stress is not tried on each of them.
const MOST_VOWELS: usize = 8;

/// `names`: the phones of a word, as eSpeak's events have them. One or two pronunciations for each vowel that can have the stress;
/// none if eSpeak says nothing that the model knows.
pub fn pronunciations<'a>(model: &Model, names: impl Iterator<Item = &'a str>) -> Vec<Vec<u8>> {
    let known = |name: &str| {
        let name: String = name.chars().filter(|c| !"ːˑ;ʲ".contains(*c)).collect();
        PHONES.iter().find(|p| p.0 == name).map(|p| p.1)
    };
    let mut phones: Vec<&str> = Vec::new();
    for phone in names.filter_map(known).flat_map(|p| p.split(' ')) {
        // In the dictionary, "ER" is the "r" as well.
        if phone != "R" || !phones.last().is_some_and(|p| p.starts_with("ER")) {
            phones.push(phone);
        }
    }
    let vowels: Vec<usize> = (0..phones.len())
        .filter(|&i| phones[i].ends_with('?'))
        .collect();
    // Without stress, the vowel of "it" is often that of "about" in the dictionary: "roses", "abilities".
    let spell = |on: Option<usize>, weak: &str| -> Option<Vec<u8>> {
        let name = |(i, p): (usize, &&str)| match *p {
            p if Some(i) == on => model.phone(&p.replace('?', "1")),
            "IH?" | "IH0" => model.phone(weak),
            p => model.phone(&p.replace('?', "0")),
        };
        phones.iter().enumerate().map(name).collect()
    };
    let choices: Vec<Option<usize>> = if vowels.is_empty() {
        vec![None]
    } else {
        vowels.into_iter().take(MOST_VOWELS).map(Some).collect()
    };
    let mut all: Vec<Vec<u8>> = Vec::new();
    for spelling in choices
        .into_iter()
        .flat_map(|on| [spell(on, "IH0"), spell(on, "AH0")])
        .flatten()
    {
        if !spelling.is_empty() && !all.contains(&spelling) {
            all.push(spelling);
        }
    }
    all
}
