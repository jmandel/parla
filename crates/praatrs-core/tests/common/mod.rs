//! Shared by the comparisons with Praat's output in `parity/`.
#![allow(dead_code)]
use praatrs_core::{Sampled, Sound};
use std::path::PathBuf;

/// Access to files and output. In WebAssembly `parity/wasm-test.mjs` provides them; the standard library cannot.
#[cfg(not(target_family = "wasm"))]
mod host {
    use std::{fs, path::Path};

    /// A file, or for a folder the names in it, one per line.
    pub fn read(path: &Path) -> Option<Vec<u8>> {
        if !path.is_dir() {
            return fs::read(path).ok();
        }
        let names = fs::read_dir(path).ok()?;
        let names = names.map(|entry| entry.unwrap().file_name().into_string().unwrap() + "\n");
        Some(names.collect::<String>().into())
    }

    pub fn print(text: &str) {
        println!("{text}");
    }
}

#[cfg(target_family = "wasm")]
mod host {
    use std::path::Path;

    #[link(wasm_import_module = "host")]
    extern "C" {
        /// Opens the file or folder and returns its size, or -1.
        fn open(path: *const u8, len: usize) -> isize;
        /// Copies what was opened last.
        fn copy(to: *mut u8);
        fn write(text: *const u8, len: usize);
    }

    pub fn read(path: &Path) -> Option<Vec<u8>> {
        // The first thing any test does here, so that the message of a panic gets out.
        std::panic::set_hook(Box::new(|panic| print(&panic.to_string())));
        let path = path.to_str()?;
        // SAFETY: the host reads `path` and writes exactly the size it returned.
        unsafe {
            let size = open(path.as_ptr(), path.len());
            let mut bytes = vec![0; usize::try_from(size).ok()?];
            copy(bytes.as_mut_ptr());
            Some(bytes)
        }
    }

    pub fn print(text: &str) {
        // SAFETY: the host only reads the text.
        unsafe { write(text.as_ptr(), text.len()) }
    }
}

/// A file in `parity/`.
pub fn read(path: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../parity")
        .join(path);
    host::read(&path).unwrap_or_else(|| panic!("cannot read {}", path.display()))
}

/// Names of the recordings in `parity/audio`, without extension.
pub fn recordings() -> Vec<String> {
    let files = String::from_utf8(read("audio")).unwrap();
    let mut names: Vec<String> = files
        .lines()
        .filter_map(|file| Some(file.strip_suffix(".wav")?.to_owned()))
        .collect();
    names.sort();
    assert!(names.len() >= 11);
    names
}

/// Reads 16-bit PCM only, so that these tests do not depend on the decoder.
pub fn read_wav(name: &str) -> Sound {
    let bytes = read(&format!("audio/{name}.wav"));
    let u16_at = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap()) as usize;
    let (mut pos, mut rate, mut count) = (12, 0, 0);
    loop {
        let (id, len) = (&bytes[pos..pos + 4], u32_at(pos + 4));
        pos += 8;
        match id {
            b"fmt " => {
                count = u16_at(pos + 2) as usize;
                rate = u32_at(pos + 4);
                assert_eq!(u16_at(pos + 14), 16);
            }
            b"data" => {
                let samples: Vec<f64> = bytes[pos..pos + len]
                    .as_chunks()
                    .0
                    .iter()
                    .map(|&b| i16::from_le_bytes(b) as f64 / 32768.0)
                    .collect();
                let channel = |c| samples.iter().skip(c).step_by(count).copied().collect();
                return Sound::new(rate as f64, (0..count).map(channel).collect());
            }
            _ => {}
        }
        pos += len + len % 2;
    }
}

/// One line of Praat's output: a keyword and its numbers. Undefined values are NaN.
pub struct Line {
    pub key: String,
    pub values: Vec<f64>,
}

impl Line {
    pub fn index(&self, i: usize) -> usize {
        self.values[i] as usize
    }
}

pub fn expected(area: &str, name: &str) -> Vec<Line> {
    let text = String::from_utf8(read(&format!("expected/{area}/{name}.txt"))).unwrap();
    let number = |s: &str| match s {
        "--undefined--" => f64::NAN,
        s => s.parse().unwrap_or_else(|_| panic!("not a number: {s}")),
    };
    text.lines()
        .map(|line| {
            let mut fields = line.split('\t');
            Line {
                key: fields.next().unwrap().to_owned(),
                values: fields.map(number).collect(),
            }
        })
        .collect()
}

/// Frames that a comparison leaves out because Praat contradicts itself there: `parity/scripts/arbitrary_frames.praat`.
/// Only in WebAssembly, for the reason given in docs/SPEC.md; natively it is always empty.
pub struct Arbitrary {
    area: &'static str,
    /// Limit, over all recordings, for frames less than 50 dB below the loudest, so that no real difference can hide.
    allowed_loud: usize,
    loud: usize,
    lines: Vec<Line>,
}

impl Arbitrary {
    pub fn new(area: &'static str, allowed_loud: usize) -> Self {
        Arbitrary {
            area,
            allowed_loud,
            loud: 0,
            lines: Vec::new(),
        }
    }

    pub fn open(&mut self, name: &str) {
        if cfg!(target_family = "wasm") {
            self.lines = expected(&format!("arbitrary_{}", self.area), name);
            if !self.lines.is_empty() {
                let n = self.lines.len();
                host::print(&format!(
                    "{name}: {n} frames or cells left out as arbitrary in Praat"
                ));
            }
            self.loud += self.lines.iter().filter(|l| l.values[2] > -50.0).count();
            assert!(self.loud <= self.allowed_loud, "{} loud frames", self.loud);
        }
    }

    fn line(&self, analysis: usize, frame: usize) -> Option<&Line> {
        let mut lines = self.lines.iter();
        lines.find(|l| (l.index(0), l.index(1)) == (analysis, frame + 1))
    }

    /// `analysis` counts from 1, `frame` from 0.
    pub fn frame(&self, analysis: usize, frame: usize) -> bool {
        self.line(analysis, frame).is_some()
    }

    pub fn strength(&self, analysis: usize, frame: usize) -> bool {
        self.line(analysis, frame)
            .is_some_and(|l| l.values[3] == 1.0)
    }

    /// Whether one cell of a cepstrogram is listed; `bin` counts from 0.
    pub fn cell(&self, analysis: usize, frame: usize, bin: usize) -> bool {
        self.lines.iter().any(|l| {
            (l.index(0), l.index(1), l.values.get(4)) == (analysis, frame + 1, Some(&(bin as f64)))
        })
    }

    /// Whether statistics over a range use such a frame: one inside, or the next one on either side.
    pub fn range(&self, analysis: usize, axis: &Sampled, from: f64, to: f64) -> bool {
        let all = from >= to;
        self.lines.iter().any(|l| {
            let frame = l.values[1] - 1.0;
            l.index(0) == analysis
                && (all || frame > axis.index(from) - 1.0 && frame < axis.index(to) + 1.0)
        })
    }
}

/// Collects differences for one quantity over all recordings and reports the largest.
pub struct Check {
    quantity: &'static str,
    tolerance: f64,
    count: usize,
    worst: f64,
    failures: Vec<String>,
}

impl Check {
    pub fn new(quantity: &'static str, tolerance: f64) -> Self {
        Check {
            quantity,
            tolerance,
            count: 0,
            worst: 0.0,
            failures: Vec::new(),
        }
    }

    pub fn absolute(&mut self, ours: f64, praat: f64, place: impl FnOnce() -> String) {
        self.difference((ours - praat).abs(), ours, praat, place);
    }

    pub fn relative(&mut self, ours: f64, praat: f64, place: impl FnOnce() -> String) {
        let difference = if ours == praat {
            0.0
        } else {
            ((ours - praat) / praat).abs()
        };
        self.difference(difference, ours, praat, place);
    }

    /// Both undefined, or both defined and equal within the relative tolerance.
    pub fn optional(&mut self, ours: Option<f64>, praat: f64, place: impl FnOnce() -> String) {
        match ours {
            None if praat.is_nan() => self.count += 1,
            ours => self.relative(ours.unwrap_or(f64::NAN), praat, place),
        }
    }

    /// A standard deviation of formants. In WebAssembly it is compared with the tolerance relative to the mean, since
    /// it inherits the absolute errors of the values; natively like any other value. See docs/SPEC.md.
    pub fn deviation(
        &mut self,
        ours: Option<f64>,
        praat: f64,
        mean: f64,
        place: impl FnOnce() -> String,
    ) {
        match ours {
            Some(ours) if cfg!(target_family = "wasm") => {
                self.difference((ours - praat).abs() / mean, ours, praat, place);
            }
            ours => self.optional(ours, praat, place),
        }
    }

    fn difference(&mut self, d: f64, ours: f64, praat: f64, place: impl FnOnce() -> String) {
        self.count += 1;
        self.worst = self.worst.max(d);
        if d.is_nan() || d > self.tolerance {
            self.failures
                .push(format!("{}: {ours} but Praat has {praat}", place()));
        }
    }

    pub fn finish(self) {
        Self::finish_all([self]);
    }

    /// Prints a summary of each check, then panics if anything was out of tolerance or nothing was compared.
    pub fn finish_all(checks: impl IntoIterator<Item = Check>) {
        let mut problems = String::new();
        for check in checks {
            let Check {
                quantity,
                tolerance,
                count,
                worst,
                failures,
            } = check;
            host::print(&format!(
                "{quantity}: {count} compared, largest difference {worst:.2e} (tolerance {tolerance:.0e})"
            ));
            if count == 0 {
                problems += &format!("{quantity}: nothing compared\n");
            } else if !failures.is_empty() {
                let examples = failures[..failures.len().min(12)].join("\n");
                let n = failures.len();
                problems += &format!(
                    "{quantity}: {n} of {count} differ by more than {tolerance:.0e}, e.g.\n{examples}\n"
                );
            }
        }
        assert!(problems.is_empty(), "\n{problems}");
    }
}
