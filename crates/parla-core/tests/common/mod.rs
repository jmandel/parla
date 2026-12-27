//! Shared by the comparisons with Praat's output in `parity/`.
#![allow(dead_code)]
use parla_core::Sound;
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

/// Compares sounds with the lines that `parity/scripts/write_sound.praat` wrote. Samples are measured in parts of
/// the peak of Praat's sound if that is above 1.
pub struct Sounds {
    size: Check,
    time: Check,
    peak: Check,
    sample: Check,
    mean: Check,
    power: Check,
    current: Option<Sound>,
    label: String,
    scale: f64,
}

impl Sounds {
    pub fn new() -> Self {
        Sounds {
            size: Check::new("channels and samples", 0.0),
            time: Check::new("start and end (s)", 1e-9),
            peak: Check::new("peak (relative)", 1e-6),
            sample: Check::new("samples (of full scale)", 1e-6),
            // A block has many samples, so its mean agrees much better than one sample need do.
            mean: Check::new("mean of a block", 1e-8),
            power: Check::new("mean square of a block", 1e-8),
            current: None,
            label: String::new(),
            scale: 1.0,
        }
    }

    /// Whether this line describes a sound. `make` is called with the label at the start of each.
    pub fn line(&mut self, name: &str, line: &Line, make: impl FnOnce(&str) -> Sound) -> bool {
        if let Some(label) = line.key.strip_prefix("result ") {
            let sound = make(label);
            self.label = format!("{name}: {label}");
            let place = || self.label.clone();
            let v = &line.values;
            self.size.absolute(sound.channels.len() as f64, v[0], place);
            self.size.absolute(sound.axis.nx as f64, v[1], place);
            self.time.absolute(sound.axis.xmax, v[2], place);
            self.time.absolute(sound.axis.x1, v[3], place);
            self.peak.relative(sound.peak(), v[4], place);
            self.scale = v[4].max(1.0);
            self.current = Some(sound);
            return true;
        }
        let place = || format!("{} {:?}", self.label, line.values);
        let channel = |c: usize| {
            let sound = self.current.as_ref().unwrap();
            sound.channels.get(c).map_or(&[][..], Vec::as_slice)
        };
        let v = &line.values;
        match line.key.as_str() {
            "block" => {
                let (from, to) = (line.index(1), line.index(2));
                let block = channel(line.index(0)).get(from..to).unwrap_or_default();
                let n = (to - from) as f64;
                let sum: f64 = block.iter().sum();
                let squares: f64 = block.iter().map(|x| x * x).sum();
                let (n, square) = (n * self.scale, n * self.scale * self.scale);
                self.mean.absolute(sum / n, v[3] / n, place);
                self.power.absolute(squares / square, v[4] / square, place);
            }
            "sample" => {
                let ours = channel(line.index(0)).get(line.index(1));
                let ours = ours.map_or(f64::NAN, |x| x / self.scale);
                self.sample.absolute(ours, v[2] / self.scale, place);
            }
            _ => return false,
        }
        true
    }

    pub fn finish(self) -> [Check; 6] {
        [
            self.size,
            self.time,
            self.peak,
            self.sample,
            self.mean,
            self.power,
        ]
    }
}
