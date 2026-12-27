//! Words and phones against Praat's "Align interval", and the steps before them, with the speech that Praat itself
//! synthesised: `parity/scripts/measure_align.praat`. For the synthesiser see `crates/parla-espeak`.
#![cfg(feature = "compressed")]
mod common;
use common::{read, read_wav, Check};
use parla_core::{
    align::{
        dtw::{self, Pair, Slope},
        mfcc,
        silences::trim,
        Alignment, Event, Recording, Reference, Speech, REFERENCE_SILENCES,
    },
    audio, Sound,
};

struct Case {
    name: String,
    sound: Sound,
    from: f64,
    to: f64,
    text: String,
    /// The other lines of Praat's output: a keyword and fields.
    lines: Vec<Vec<String>>,
}

impl Case {
    fn read(name: &str) -> Case {
        let text = String::from_utf8(read(&format!("expected/align/{name}.txt"))).unwrap();
        let mut lines = text
            .lines()
            .map(|line| line.split('\t').map(str::to_owned).collect::<Vec<_>>());
        let head = lines.next().unwrap();
        assert_eq!(head[0], "case");
        Case {
            name: name.to_owned(),
            sound: recording(&head[1]),
            from: head[2].parse().unwrap(),
            to: head[3].parse().unwrap(),
            text: head[5].replace("\\n", "\n"),
            lines: lines.collect(),
        }
    }

    fn lines<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a [String]> + 'a {
        let lines = self.lines.iter();
        lines.filter(move |l| l[0] == key).map(|l| &l[1..])
    }

    fn numbers<'a>(&'a self, key: &'a str) -> impl Iterator<Item = Vec<f64>> + 'a {
        let numbers = |l: &[String]| l.iter().map(|x| x.parse().unwrap()).collect();
        self.lines(key).map(numbers)
    }

    /// What Praat's synthesiser gave for the text.
    fn speech(&self) -> Speech {
        let sound = audio::decode(&read(&format!("expected/align/{}.flac", self.name))).unwrap();
        let event = |l: &[String]| {
            let number = |i: usize| l[i].parse().unwrap();
            let mut name = [0; 8];
            name[..l[3].len()].copy_from_slice(l[3].as_bytes());
            Event::new(number(0), number(1), number(2), name).unwrap()
        };
        Speech {
            sample_rate: sound.sample_rate().round(),
            samples: sound.channels[0]
                .iter()
                .map(|x| (x * 32768.0) as i16)
                .collect(),
            events: self.lines("event").map(event).collect(),
        }
    }
}

fn recording(path: &str) -> Sound {
    let wav = |path: &str| read_wav(&format!("../../{}", path.strip_suffix(".wav").unwrap()));
    if path != "pauses" {
        return wav(path);
    }
    // Three sentences with digital silence between and after them, as in align_case.praat.
    let mut samples = Vec::new();
    for (name, pause) in [
        ("sentence_woman", 0.7),
        ("batch/slt_land", 0.4),
        ("batch/slt_old", 0.5),
    ] {
        samples.extend(wav(&format!("web/samples/{name}.wav")).channels.remove(0));
        samples.resize(samples.len() + (pause * 16000.0) as usize, 0.0);
    }
    Sound::new(16000.0, vec![samples])
}

fn cases() -> Vec<Case> {
    let list = String::from_utf8(read("scripts/align_cases.tsv")).unwrap();
    let names = list.lines().skip(1).map(|l| l.split('\t').next().unwrap());
    let cases: Vec<Case> = names.map(Case::read).collect();
    assert!(cases.len() >= 30);
    cases
}

#[test]
fn agrees_with_praat() {
    let mut times = Check::new("times of words and phones, s", 1e-9);
    let mut sounding = Check::new("start and end of the sound, s", 1e-9);
    let mut wrong = Vec::new();
    for case in cases() {
        let recording = Recording::new(&case.sound, case.from, case.to);
        if case.lines("refused").next().is_some() {
            let refused = match &recording {
                Err(_) => true,
                Ok(recording) => recording.align(&case.text, &case.speech()).is_err(),
            };
            assert!(refused, "Praat refuses {}", case.name);
            continue;
        }
        let recording = recording.unwrap();
        for v in case.numbers("sounding") {
            let trimmed = recording.trimmed();
            sounding.absolute(trimmed.from, v[0], || case.name.clone());
            sounding.absolute(trimmed.to, v[1], || case.name.clone());
        }
        for v in case.numbers("rate") {
            let rate = recording.words_per_minute(&case.text).unwrap();
            assert_eq!(rate as f64, v[0], "{}", case.name);
        }
        let Alignment { words, phones, .. } = match recording.align(&case.text, &case.speech()) {
            Ok(alignment) => alignment,
            Err(failure) => panic!("{}: {failure:?}", case.name),
        };
        for (key, ours) in [("word", words), ("phone", phones)] {
            let inside = |l: &&[String]| {
                let time = |i: usize| l[i].parse::<f64>().unwrap();
                time(0) >= case.from && time(1) <= case.to
            };
            let praat: Vec<&[String]> = case.lines(key).filter(inside).collect();
            let labels: Vec<&str> = praat.iter().map(|l| &l[2][..]).collect();
            let our_labels: Vec<String> =
                ours.iter().map(|i| i.text.replace('\n', "\\n")).collect();
            if labels != our_labels {
                wrong.push(format!(
                    "{}: {our_labels:?}, but Praat has {labels:?}",
                    case.name
                ));
                continue;
            }
            for (ours, praat) in ours.iter().zip(praat) {
                let place = || format!("{} {}", case.name, praat[2]);
                times.absolute(ours.start, praat[0].parse().unwrap(), place);
                times.absolute(ours.end, praat[1].parse().unwrap(), place);
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    Check::finish_all([sounding, times]);
}

#[test]
fn the_warp_agrees_with_praat() {
    let mut distance = Check::new("mean distance along the path", 1e-13);
    let mut times = Check::new("corresponding times, s", 1e-9);
    // With other bits, the path through digital silence may be another one.
    let mut distances = Check::new("distances", 0.0);
    for case in cases() {
        let Some(head) = case.numbers("warp").next() else {
            continue;
        };
        let recording = Recording::new(&case.sound, case.from, case.to).unwrap();
        let rate = case.sound.sample_rate().round();
        let reference = Reference::new(&case.speech(), &case.text, rate).unwrap();
        let reference = trim(&reference.sound, &REFERENCE_SILENCES).unwrap();
        let [y, x] = [recording.trimmed(), &reference]
            .map(|trimmed| mfcc::analyse(&trimmed.sound, 0.02, 0.005).unwrap());
        let slopes = [Slope::Free, Slope::Third, Slope::Half, Slope::TwoThirds];
        let warp = dtw::warp(&y, &x, slopes[head[0] as usize - 1]).unwrap();
        let place = || case.name.clone();
        times.absolute(warp.x.xmin, head[1], place);
        times.absolute(warp.x.xmax, head[2], place);
        times.absolute(warp.y.xmax, head[3], place);
        distance.relative(warp.distance, head[4], place);
        for v in case.numbers("at") {
            let place = || format!("{} at {}", case.name, v[0]);
            let time = warp.y_at(v[0]);
            times.absolute(time, v[1], place);
            // Outside the frames, Praat reads another cell.
            let frame = |axis: &parla_core::Sampled, t: f64| {
                let i = axis.nearest_index(t);
                usize::try_from(i).ok().filter(|&i| i < axis.nx)
            };
            if let (Some(ix), Some(iy)) = (frame(&warp.x, v[0]), frame(&warp.y, time)) {
                let ours = dtw::distance(&y, &x, Pair { x: ix, y: iy }).unwrap();
                distances.absolute(ours, v[2], place);
            }
        }
    }
    Check::finish_all([distance, times, distances]);
}
