//! Numbers for fitting and testing on the vowels of Hillenbrand, Getty, Clark & Wheeler (1995), which have edges and formants
//! measured by hand. The recordings are not in this repository; fit/README.md says where they are.
//!
//!     cargo run --release -p praatrs-trials --example hillenbrand contours FOLDER > contours.tsv
//!     cargo run --release -p praatrs-trials --example hillenbrand orders FOLDER > orders.tsv
use praatrs_trials::{
    contour::Contour,
    edges, free_speech, order,
    session::{TrialSettings, Voice, VowelSettings},
    trial::Trial,
    wave_viewer::{LOWEST_ORDER, STANDARD_THRESHOLD},
};
use std::{fs, io::Write, path::Path};

struct Token {
    name: String,
    /// By hand (s).
    start: f64,
    end: f64,
    /// F1 and F2 at 10, 20, ... 80 % of the vowel; 0 = not measurable.
    formants: Vec<[f64; 2]>,
}

impl Token {
    fn voice(&self) -> Voice {
        match &self.name[..1] {
            "m" => Voice::Male,
            "w" => Voice::Female,
            _ => Voice::Child,
        }
    }

    /// The median over the middle half, as the lab summarises a vowel.
    fn reference(&self, n: usize) -> Option<f64> {
        let at = |share: f64| {
            let x = share * 10.0 - 1.0;
            let i = (x as usize).min(6);
            let (a, b) = (self.formants[i][n], self.formants[i + 1][n]);
            (a > 0.0 && b > 0.0).then_some(a + (b - a) * (x - i as f64))
        };
        let mut all: Vec<f64> = (0..=20)
            .filter_map(|i| at(0.25 + 0.025 * f64::from(i)))
            .collect();
        if all.len() < 11 {
            None
        } else {
            free_speech::median(&mut all)
        }
    }
}

fn tokens(folder: &Path) -> Vec<Token> {
    let read =
        |name: &str| String::from_utf8_lossy(&fs::read(folder.join(name)).unwrap()).into_owned();
    let row = |line: &str| -> Option<(String, Vec<f64>)> {
        let mut cells = line.split_whitespace();
        let name = cells.next()?.to_string();
        let numbers: Vec<f64> = cells.map(str::parse).collect::<Result<_, _>>().ok()?;
        (name.len() == 5 && numbers.len() >= 4).then_some((name, numbers))
    };
    let formants: std::collections::HashMap<String, Vec<f64>> =
        read("bigdata.dat").lines().filter_map(row).collect();
    read("timedata.dat")
        .lines()
        .filter_map(row)
        .filter_map(|(name, times)| {
            let f = formants.get(&name)?;
            Some(Token {
                formants: f.get(5..29)?.chunks(3).map(|c| [c[0], c[1]]).collect(),
                start: times[0] / 1000.0,
                end: times[1] / 1000.0,
                name,
            })
        })
        .collect()
}

/// At a vowel level of 0.05 (root mean square), about as loud as speech is recorded in such experiments.
fn recording(folder: &Path, t: &Token) -> Option<(Vec<f64>, f64)> {
    let bytes = fs::read(folder.join("wav").join(format!("{}.wav", t.name))).ok()?;
    let sound = praatrs_core::audio::decode(&bytes).ok()?.to_mono();
    let rate = sound.sample_rate();
    let mut samples = sound.channels.into_iter().next()?;
    let part = samples.get((t.start * rate) as usize..(t.end * rate) as usize)?;
    let level = (part.iter().map(|x| x * x).sum::<f64>() / part.len() as f64).sqrt();
    samples.iter_mut().for_each(|x| *x *= 0.05 / level);
    Some((samples, rate))
}

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    let [_, what, folder] = &arguments[..] else {
        panic!("usage: hillenbrand contours|orders FOLDER")
    };
    let folder = Path::new(folder);
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    if what == "orders" {
        write!(out, "name\tvoice\torder\tref1\tref2\tf1\tf2\tbelievable").unwrap();
        (0..praatrs_trials::quality::FEATURES).for_each(|i| write!(out, "\tx{i}").unwrap());
        writeln!(out, "\tset1\tset2").unwrap();
    }
    for t in tokens(folder) {
        let Some((samples, rate)) = recording(folder, &t) else {
            continue;
        };
        if what == "contours" {
            let c = Contour::new(&samples, rate);
            // What the plain threshold gives, at this level and 6 dB louder and softer.
            let mut plain = String::new();
            for gain in [1.0, 4.0, 0.25] {
                let threshold = STANDARD_THRESHOLD / gain;
                let mut trial = Trial::new(1, samples.clone(), rate, None);
                let used = VowelSettings {
                    threshold,
                    ..Default::default()
                };
                let m = trial.measure(&used, &TrialSettings::default()).unwrap();
                plain += &format!(
                    "\t{}\t{}",
                    m.onset.unwrap_or(-1.0),
                    m.offset.unwrap_or(-1.0)
                );
            }
            let own = Trial::new(1, samples.clone(), rate, None).edges;
            let (a, b) = own.vowel().unwrap_or((-1.0, -1.0));
            writeln!(
                out,
                "#\t{}\t{}\t{}{plain}\t{a}\t{b}",
                t.name, t.start, t.end
            )
            .unwrap();
            for i in 0..c.frames() {
                writeln!(
                    out,
                    "{:.1}\t{:.1}\t{:.1}\t{:.1}\t{:.1}\t{:.3}",
                    c.level[i], c.low[i], c.middle[i], c.upper[i], c.high[i], c.voicing[i]
                )
                .unwrap();
            }
            continue;
        }
        let (Some(ref1), Some(ref2)) = (t.reference(0), t.reference(1)) else {
            continue;
        };
        let mut trial = Trial::new(1, samples, rate, None);
        let mut by_hand = Trial::new(1, trial.samples.clone(), rate, None);
        let mark = |time| {
            Some(edges::Edge {
                time,
                ..Default::default()
            })
        };
        by_hand.edges.onset = mark(t.start);
        by_hand.edges.offset = mark(t.end);
        let summary = trial
            .summary(&VowelSettings::default(), Some(t.voice()))
            .unwrap();
        let hand = by_hand
            .summary(&VowelSettings::default(), Some(t.voice()))
            .unwrap();
        for (k, q) in hand.orders.iter().enumerate() {
            let order = LOWEST_ORDER + k;
            let (Some(f1), Some(f2)) = (q.f1, q.f2) else {
                continue;
            };
            write!(
                out,
                "{}\t{:?}\t{order}\t{ref1}\t{ref2}\t{f1}\t{f2}\t{:.4}",
                t.name,
                t.voice(),
                order::believable(q, order, Some(t.voice()))
            )
            .unwrap();
            q.features
                .iter()
                .for_each(|x| write!(out, "\t{x:.5}").unwrap());
            let s = &summary.orders[k];
            writeln!(out, "\t{}\t{}", s.f1.unwrap_or(0.0), s.f2.unwrap_or(0.0)).unwrap();
        }
    }
}
