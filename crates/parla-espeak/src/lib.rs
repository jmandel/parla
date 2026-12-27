//! Praat's copy of eSpeak NG (third_party/espeak-ng), as the synthesiser for `parla_core::align`, compiled with this
//! crate. Its data are part of the program. The web app does not use this but a WebAssembly module of the same source
//! (tools/build-espeak-wasm.sh).
use parla_core::{
    align::{Event, Speech},
    Error, Result,
};
use std::{
    ffi::{c_char, c_int, CStr, CString},
    sync::{Mutex, MutexGuard, Once, PoisonError},
};

include!(concat!(env!("OUT_DIR"), "/data.rs"));

#[repr(C)]
struct RawEvent {
    kind: i32,
    text_position: i32,
    milliseconds: i32,
    sample: i32,
    name: [u8; 8],
}

extern "C" {
    fn parla_add_file(name: *const c_char, data: *const u8, size: usize) -> c_int;
    fn parla_restart();
    fn parla_synthesise(
        voice: *const c_char,
        text: *const c_char,
        words_per_minute: c_int,
        pitch: c_int,
        range: c_int,
        word_gap: c_int,
        ssml: c_int,
        phoneme_codes: c_int,
        ipa: c_int,
        seed: c_int,
    ) -> c_int;
    fn parla_sample_rate() -> c_int;
    fn parla_samples() -> *const i16;
    fn parla_number_of_samples() -> usize;
    fn parla_events() -> *const RawEvent;
    fn parla_number_of_events() -> usize;
    fn parla_missing() -> *const c_char;
}

/// What Praat lets a person choose for a synthesiser. The standard is that of "Align interval".
#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    /// eSpeak's code with its family, such as "gmw/en-US".
    pub language: String,
    /// eSpeak's code of the variant, such as "f1" for Praat's "Female1".
    pub variant: String,
    /// Between words, s.
    pub word_gap: f64,
    /// From 0.5 to 2.
    pub pitch: f64,
    /// From 0 to 2.
    pub pitch_range: f64,
    pub format: TextFormat,
    /// Names of phones in the International Phonetic Alphabet, otherwise eSpeak's own.
    pub ipa: bool,
    /// For the noise of breathy voices; Praat takes the time in seconds.
    pub seed: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextFormat {
    TextOnly,
    /// With phoneme codes in double square brackets.
    PhonemeCodes,
    /// Also with SSML tags.
    Tagged,
}

impl Voice {
    pub fn new(language: &str) -> Self {
        Voice {
            language: language.to_owned(),
            variant: "f1".into(),
            word_gap: 0.01,
            pitch: 1.0,
            pitch_range: 1.0,
            format: TextFormat::Tagged,
            ipa: true,
            seed: 0,
        }
    }
}

/// eSpeak has one state for the whole program, so there is one synthesiser at a time.
pub struct Synthesiser(#[allow(dead_code)] MutexGuard<'static, ()>);

impl Synthesiser {
    /// In the state that eSpeak has after Praat starts. Waits for another one to be dropped.
    pub fn new() -> Self {
        static ONE: Mutex<()> = Mutex::new(());
        static FILES: Once = Once::new();
        let guard = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        FILES.call_once(|| {
            for (name, data) in DATA {
                // SAFETY: the name ends with a zero byte (build.rs), and both live as long as the program.
                unsafe { parla_add_file(name.as_ptr().cast(), data.as_ptr(), data.len()) };
            }
        });
        // SAFETY: the lock is held, here and below.
        unsafe { parla_restart() };
        Synthesiser(guard)
    }

    /// The same text sounds slightly different each time.
    pub fn speak(&mut self, voice: &Voice, text: &str, words_per_minute: i32) -> Result<Speech> {
        let c_string = |s: &str| {
            CString::new(s)
                .map_err(|_| Error::Setting("The text contains a null character.".into()))
        };
        let name = c_string(&format!("{}+{}", voice.language, voice.variant))?;
        let text = c_string(text)?;
        // Rounded towards zero, as in Praat.
        let pitch = 49.5 / std::f64::consts::LOG10_2 * voice.pitch.clamp(0.5, 2.0).log10() + 49.5;
        let range = voice.pitch_range.clamp(0.0, 2.0) * 49.5;
        // SAFETY: both strings end with a zero byte. Errors in the C++ code are caught in it.
        let status = unsafe {
            parla_synthesise(
                name.as_ptr(),
                text.as_ptr(),
                words_per_minute,
                pitch as c_int,
                range as c_int,
                (voice.word_gap * 100.0) as c_int,
                (voice.format == TextFormat::Tagged) as c_int,
                (voice.format != TextFormat::TextOnly) as c_int,
                voice.ipa as c_int,
                voice.seed,
            )
        };
        match status {
            0 => {}
            2 => {
                // SAFETY: a string that ends with a zero byte.
                let missing = unsafe { CStr::from_ptr(parla_missing()) };
                let missing = missing.to_string_lossy();
                let name = missing.rsplit('/').next().unwrap_or_default();
                return Err(Error::Setting(format!(
                    "This language needs the file {name}, which this program does not contain."
                )));
            }
            _ => {
                return Err(Error::Setting(format!(
                    "The synthesiser cannot speak this text with the voice {}+{}.",
                    voice.language, voice.variant
                )))
            }
        }
        // SAFETY: the pointers are valid for these numbers of items until the next synthesis, or null if there are none.
        let (samples, events) = unsafe {
            (
                items(parla_samples(), parla_number_of_samples()),
                items(parla_events(), parla_number_of_events()),
            )
        };
        let event = |e: RawEvent| Event::new(e.kind, e.text_position, e.milliseconds, e.name);
        Ok(Speech {
            // SAFETY: only reads a number.
            sample_rate: unsafe { parla_sample_rate() } as f64,
            samples,
            events: events.into_iter().filter_map(event).collect(),
        })
    }
}

impl Default for Synthesiser {
    fn default() -> Self {
        Self::new()
    }
}

/// A language or a variant of the voice.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Choice {
    /// As in Praat, such as "English (America)" or "Female1". Two differ: Praat has "Cherokee /", where a comment
    /// follows in the file, and "Totontepe" for "Totontepec Mixe".
    pub name: String,
    /// For [`Voice`].
    pub code: String,
}

fn choices(folder: &str) -> Vec<Choice> {
    let files = DATA.iter().filter_map(|(name, data)| {
        let code = name.strip_prefix(folder)?.trim_end_matches('\0');
        let text = String::from_utf8_lossy(data);
        let name = text
            .lines()
            .filter_map(|line| line.trim_start().strip_prefix("name"))
            .find(|rest| rest.starts_with([' ', '\t']))
            .map_or(code, |rest| rest.split("//").next().unwrap_or_default());
        Some(Choice {
            name: name.trim().to_owned(),
            code: code.to_owned(),
        })
    });
    let mut choices: Vec<Choice> = files.collect();
    choices.sort();
    choices
}

/// All languages of eSpeak NG, sorted by name. Those of which the dictionary is missing here cannot be spoken.
pub fn languages() -> Vec<Choice> {
    choices("./data/lang/")
}

/// Whether the dictionary of a language is here: the one that its file names, or that of its first language code.
pub fn can_speak(language: &Choice) -> bool {
    let file = format!("./data/lang/{}\0", language.code);
    let Some((_, data)) = DATA.iter().find(|(name, _)| *name == file) else {
        return false;
    };
    let text = String::from_utf8_lossy(data);
    let field = |key: &str| {
        let mut lines = text.lines().map(str::split_whitespace);
        lines.find_map(|mut words| (words.next() == Some(key)).then(|| words.next())?)
    };
    let dictionary =
        field("dictionary").or_else(|| field("language").and_then(|code| code.split('-').next()));
    dictionary.is_some_and(|d| {
        let file = format!("./data/{d}_dict\0");
        DATA.iter().any(|(name, _)| *name == file)
    })
}

pub fn variants() -> Vec<Choice> {
    let mut variants = choices("./data/voices/!v/");
    for variant in &mut variants {
        // Praat starts them with a capital.
        if let Some(first) = variant.name.get_mut(..1) {
            first.make_ascii_uppercase();
        }
    }
    variants.sort();
    variants
}

/// # Safety
/// `first` must point to `count` items, or `count` must be 0.
unsafe fn items<T>(first: *const T, count: usize) -> Vec<T> {
    (0..count).map(|i| unsafe { first.add(i).read() }).collect()
}
