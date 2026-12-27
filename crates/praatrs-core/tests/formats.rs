//! Reading and writing audio files, compared with Praat (parity/scripts/measure_formats.praat).
use praatrs_core::{audio, Error, Sound};
mod common;
use common::read;

fn open(name: &str) -> Sound {
    audio::decode(&read(&format!("formats/{name}"))).unwrap_or_else(|e| panic!("{name}: {e}"))
}

struct Expected {
    samples: usize,
    sample_rate: f64,
    end: f64,
    channels: Vec<Vec<f64>>,
}

fn expected(name: &str) -> Expected {
    let text = String::from_utf8(read(&format!("expected/formats/{name}.txt"))).unwrap();
    let mut rows = text.lines().map(|l| {
        l.split_whitespace()
            .map(|x| x.parse::<f64>().unwrap())
            .collect::<Vec<_>>()
    });
    let head = rows.next().unwrap();
    let mut channels = vec![Vec::new(); head[1] as usize];
    for row in rows {
        for (c, x) in channels.iter_mut().zip(row) {
            c.push(x);
        }
    }
    Expected {
        samples: head[0] as usize,
        sample_rate: head[2],
        end: head[3],
        channels,
    }
}

#[test]
fn lossless_samples_are_identical_to_praats() {
    let names =
        "u8.wav s16le.wav s24le.wav s32le.wav f32le.wav f64.wav mulaw.wav alaw.wav extensible.wav \
                 s8.aiff s16be.aiff s24be.aiff s32be.aiff sowt.aifc s16.flac s24.flac";
    for name in names.split_whitespace() {
        let (ours, praat) = (open(name), expected(name));
        assert_eq!(ours.axis.nx, praat.samples, "{name}");
        assert_eq!(ours.sample_rate(), praat.sample_rate, "{name}");
        assert_eq!(ours.axis.xmax, praat.end, "{name}");
        assert!(ours.channels == praat.channels, "{name}: samples differ");
    }
}

/// Files that Praat cannot read.
#[test]
fn other_lossless_files_hold_the_same_signal() {
    assert_eq!(open("fl32.aifc").channels, open("f32le.wav").channels);
    let whole = open("s16le.wav");
    let cut = open("truncated.wav");
    assert!(cut.axis.nx > 50 && cut.axis.nx < whole.axis.nx);
    for (c, w) in cut.channels.iter().zip(&whole.channels) {
        assert_eq!(c[..], w[..cut.axis.nx]);
    }
}

#[test]
fn mp3_has_praats_timing() {
    for name in [
        "speech.mp3",
        "speech_no_info.mp3",
        "speech_id3v1.mp3",
        "stereo_id3v2.mp3",
    ] {
        let (ours, praat) = (open(name), expected(name));
        assert_eq!(ours.sample_rate(), praat.sample_rate, "{name}");
        let worst = praat.channels[0]
            .iter()
            .zip(&ours.channels[0])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f64::max);
        assert!(worst < 1e-5, "{name}: {worst}");
        assert_eq!(ours.axis.nx, praat.samples, "{name}");
    }
}

/// Asserts the same sample rate and channels, and that each channel resembles the original most with this delay.
fn assert_delay(name: &str, ours: &Sound, original: &Sound, delay: isize) {
    assert_eq!(ours.sample_rate(), original.sample_rate(), "{name}");
    assert_eq!(ours.channels.len(), original.channels.len(), "{name}");
    for (ours, original) in ours.channels.iter().zip(&original.channels) {
        let similarity = |delay: isize| match usize::try_from(delay) {
            Ok(late) => correlation(original, ours.get(late..).unwrap_or(&[])),
            Err(_) => correlation(&original[delay.unsigned_abs()..], ours),
        };
        let best = (-1500..=3000)
            .max_by(|&a, &b| similarity(a).total_cmp(&similarity(b)))
            .unwrap();
        assert_eq!(best, delay, "{name}: delay");
        assert!(similarity(best) > 0.95, "{name}: {}", similarity(best));
    }
}

/// Between -1 and 1; samples without a counterpart count as different.
fn correlation(a: &[f64], b: &[f64]) -> f64 {
    let product: f64 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let energy = |x: &[f64]| x.iter().map(|x| x * x).sum::<f64>();
    product / (energy(a) * energy(b)).sqrt().max(1e-30)
}

const LOSSY: [&str; 5] = [
    "lossy_8000_1",
    "lossy_16000_1",
    "lossy_22050_2",
    "lossy_44100_1",
    "lossy_48000_2",
];

#[test]
fn vorbis_and_aac_have_the_length_and_timing_of_the_original() {
    let files = LOSSY.iter().flat_map(|name| {
        [".ogg", ".m4a", "_ms.m4a"].map(|end| (format!("{name}{end}"), format!("{name}.flac")))
    });
    let speech = ["speech.ogg", "speech.m4a"].map(|name| (name.into(), "speech.wav".into()));
    for (name, original) in files.chain(speech) {
        let (ours, original) = (open(&name), open(&original));
        assert_eq!(ours.axis.nx, original.axis.nx, "{name}: samples");
        assert_delay(&name, &ours, &original, 0);
    }
}

/// `bytes` with the boxes of this name turned into free space.
fn without(bytes: &[u8], name: &[u8; 4]) -> Vec<u8> {
    let mut bytes = bytes.to_vec();
    let places: Vec<usize> = bytes
        .windows(4)
        .enumerate()
        .filter_map(|(i, w)| (w == name).then_some(i))
        .collect();
    assert_eq!(places.len(), 1);
    bytes[places[0]..places[0] + 4].copy_from_slice(b"free");
    bytes
}

/// ffmpeg writes no such files; iTunes does.
#[test]
fn m4a_without_edit_list_is_timed_by_its_itunes_tag() {
    let atom = |name: &[u8; 4], content: &[&[u8]]| {
        let content = content.concat();
        let size = (content.len() as u32 + 8).to_be_bytes();
        [&size[..], name, &content].concat()
    };
    let bytes = without(&read("formats/lossy_44100_1.m4a"), b"edts");
    let original = open("lossy_44100_1.flac");
    let count = original.axis.nx;
    let tag = atom(
        b"----",
        &[
            &atom(b"mean", &[&[0; 4], b"com.apple.iTunes"]),
            &atom(b"name", &[&[0; 4], b"iTunSMPB"]),
            &atom(
                b"data",
                &[
                    &[0, 0, 0, 1, 0, 0, 0, 0],
                    format!(" 00000000 00000400 00000100 {count:016X} 00000000").as_bytes(),
                ],
            ),
        ],
    );
    let meta = atom(b"meta", &[&[0; 4], &atom(b"ilst", &[&tag])]);
    let user_data = atom(b"udta", &[&meta]);
    // The movie box is the last one, so it can grow.
    let movie = bytes.windows(4).position(|w| w == b"moov").unwrap() - 4;
    let size = u32::from_be_bytes(bytes[movie..movie + 4].try_into().unwrap()) as usize;
    assert_eq!(movie + size, bytes.len());
    let mut tagged = [without(&bytes, b"udta"), user_data.clone()].concat();
    let size = (size + user_data.len()) as u32;
    tagged[movie..movie + 4].copy_from_slice(&size.to_be_bytes());

    let ours = audio::decode(&tagged).unwrap();
    assert_eq!(ours.axis.nx, count);
    assert_delay("iTunSMPB", &ours, &original, 0);
    assert_eq!(ours.channels, open("lossy_44100_1.m4a").channels);
}

/// Documented at `audio::decode`: these files do not say what the encoder added, so nothing is removed.
#[test]
fn aac_that_tells_no_timing_is_decoded_as_it_is() {
    let no_edits = without(&read("formats/lossy_16000_1.m4a"), b"edts");
    let files = [
        ("raw AAC", read("formats/lossy_16000_1.aac")),
        ("M4A without edit list", no_edits),
    ];
    let original = open("lossy_16000_1.flac");
    for (name, bytes) in files {
        let ours = audio::decode(&bytes).unwrap();
        assert_eq!(
            ours.axis.nx,
            (original.axis.nx + 1024).next_multiple_of(1024)
        );
        assert_delay(name, &ours, &original, 1024);
    }
}

#[test]
fn written_wav_is_identical_to_praats() {
    for (name, clipped) in [("clipping.wav", 72), ("extensible.wav", 2)] {
        let (bytes, n) = audio::encode_wav(&open(name));
        assert!(bytes == read(&format!("expected/formats/{name}")), "{name}");
        assert_eq!(n, clipped, "{name}");
    }
}

#[test]
fn damaged_files_give_an_explanation() {
    let wav = read("formats/s16le.wav");
    let with = |at: usize, bytes: &[u8]| {
        let mut w = wav.clone();
        w[at..at + bytes.len()].copy_from_slice(bytes);
        w
    };
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty", vec![]),
        ("supported", b"hello, this is not audio at all".to_vec()),
        ("no format chunk", wav[..12].to_vec()),
        ("no data chunk", wav[..36].to_vec()),
        ("no audio samples", wav[..wav.len() - 800].to_vec()),
        ("0 channels", with(22, &[0, 0])),
        ("no audio samples", with(22, &[255, 255])),
        ("impossible sample rate", with(24, &[0, 0, 0, 0])),
        ("type 85", with(20, &[85, 0])),
        ("80 bits", with(34, &[80, 0])),
    ];
    for (needle, bytes) in cases {
        match audio::decode(&bytes) {
            Err(Error::Format { message, .. }) => {
                assert!(message.contains(needle), "{needle}: {message}")
            }
            other => panic!("{needle}: {other:?}"),
        }
    }
}

/// Every file cut off or changed at many places: any answer is fine, a panic or a huge allocation is not.
#[test]
fn damage_never_panics() {
    let mut seed = 1u64;
    let mut random = move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };
    for name in String::from_utf8(read("formats")).unwrap().lines() {
        let bytes = read(&format!("formats/{name}"));
        for i in 0..bytes.len().min(300) {
            let _ = audio::decode(&bytes[..i]);
        }
        for _ in 0..300 {
            let mut b = bytes.clone();
            for _ in 0..1 + random() % 8 {
                let limit = if random() % 2 == 0 { 100 } else { b.len() };
                let at = random() % limit.min(b.len());
                b[at] = random() as u8;
            }
            let _ = audio::decode(&b);
        }
    }
}
