//! TextGrids, compared with Praat.
//!
//! `parity/textgrids` holds files that Praat wrote, and in `from_parla` files that this test wrote.
//! After a change to the writer: `UPDATE_TEXTGRIDS=1 cargo test --test textgrids`, then
//! `parity/regenerate.sh textgrids`, which lets Praat read them and save them again.
mod common;
use common::read;
use parla_core::{
    edit::{concatenate, extract_part, follow, Content, TimeChange},
    textgrid::{parse, write, AnnotationTier, Interval, Point, TextGrid},
};
use std::path::PathBuf;

fn folder(path: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "../../parity", path]
        .iter()
        .collect()
}

#[test]
fn every_text_format_and_encoding_of_praat_is_the_same_grid() {
    for name in ["mixed", "no_points", "large"] {
        let long = read(&format!("textgrids/{name}.TextGrid"));
        let grid = parse(&long).unwrap();
        for variant in ["short", "chronological", "utf16"] {
            let other = parse(&read(&format!("textgrids/{name}_{variant}.TextGrid")));
            assert_eq!(other.as_ref(), Ok(&grid), "{name} {variant}");
        }
        assert_eq!(
            write(&grid),
            String::from_utf8(long).unwrap(),
            "{name} is written as Praat writes it"
        );
        let binary = parse(&read(&format!("textgrids/{name}_binary.TextGrid")));
        assert!(binary.unwrap_err().to_string().contains("binary"));
    }
}

#[test]
fn the_contents_are_what_was_put_in() {
    let grid = parse(&read("textgrids/mixed.TextGrid")).unwrap();
    assert_eq!((grid.xmin, grid.xmax), (0.0, 2.5));
    let AnnotationTier::Intervals { name, intervals } = &grid.tiers[0] else {
        panic!()
    };
    assert_eq!(name, "words");
    assert_eq!(intervals[1].text, "She said \"hé\" ! no <comment>");
    assert_eq!(intervals[2].text, "ʃæ 😀 -12");
    assert_eq!(intervals[3].text, " a\nb\tc ");
    assert_eq!(intervals[3].start, 1.0 / 3.0);
    let AnnotationTier::Points { name, points } = &grid.tiers[2] else {
        panic!()
    };
    assert_eq!(name, "points");
    assert_eq!(points[1].time, 0.7);
    assert_eq!(points[1].text, "x");
}

fn other_byte_order(bytes: &[u8]) -> Vec<u8> {
    bytes.chunks(2).flat_map(|b| [b[1], b[0]]).collect()
}

#[test]
fn odd_encodings_and_line_ends() {
    let grid = parse(&read("textgrids/mixed.TextGrid")).unwrap();
    let utf16 = read("textgrids/mixed_utf16.TextGrid");
    assert_eq!(parse(&other_byte_order(&utf16)).as_ref(), Ok(&grid));
    assert_eq!(parse(&utf16[2..]).as_ref(), Ok(&grid), "no byte order mark");
    let utf8 = String::from_utf8(read("textgrids/mixed.TextGrid")).unwrap();
    for text in [
        utf8.replace('\n', "\r\n"),
        utf8.replace('\n', "\r"),
        format!("\u{FEFF}{utf8}"),
    ] {
        assert_eq!(parse(text.as_bytes()).as_ref(), Ok(&grid));
    }
    let latin = b"\"ooTextFile\" \"TextGrid\" 0 1 <exists> 1 \"IntervalTier\" \"\" 0 1 1 0 1 \"\xE9\x9Cuf\"";
    let AnnotationTier::Intervals { intervals, .. } = &parse(latin).unwrap().tiers[0] else {
        panic!()
    };
    assert_eq!(intervals[0].text, "éœuf");
}

/// The damaged files of Praat's own test, with the line that Praat reports (test/fon/texio.praat).
#[test]
fn damaged_files_are_refused_with_the_line_that_praat_names() {
    let lines = [
        (2, 10),
        (3, 13),
        (4, 6),
        (5, 18),
        (6, 17),
        (7, 21),
        (8, 6),
        (9, 14),
        (10, 18),
        (11, 18),
        (12, 6),
        (13, 14),
        (14, 14),
        (15, 18),
        (16, 18),
        (17, 6),
        (18, 6),
        (19, 6),
        (20, 6),
    ];
    assert!(parse(&read("textgrids/texio/texio1.TextGrid")).is_ok());
    for (file, praat) in lines {
        match parse(&read(&format!("textgrids/texio/texio{file}.TextGrid"))) {
            Err(parla_core::Error::Format { message, line }) => {
                println!("{file}: {message} ({line:?})");
                assert_eq!(line, Some(praat), "texio{file}: {message}")
            }
            other => panic!("texio{file}: {other:?}"),
        }
    }
}

#[test]
fn cut_off_files_never_panic() {
    for name in [
        "mixed",
        "mixed_short",
        "mixed_chronological",
        "mixed_utf16",
        "mixed_binary",
    ] {
        let bytes = read(&format!("textgrids/{name}.TextGrid"));
        for i in 0..bytes.len() {
            let _ = parse(&bytes[..i]);
        }
    }
}

#[test]
fn other_files_are_refused_clearly() {
    for (bytes, needle) in [
        (&b""[..], "not a TextGrid"),
        (b"start,end,text\n0,1,a\n", "not a TextGrid"),
        (
            b"File type = \"ooTextFile\"\nObject class = \"PitchTier\"\n",
            "PitchTier",
        ),
    ] {
        let message = parse(bytes).unwrap_err().to_string();
        assert!(message.contains(needle), "{message}");
    }
}

/// Labels and times that are awkward to write.
fn awkward() -> TextGrid {
    let labels = [
        "",
        " ",
        "\"",
        "\"\"",
        "a \"b\" c",
        "!",
        "! no comment",
        "<exists>",
        "12",
        "-1.5e3",
        "ʔaʕ̟ tʰ˥˩",
        "日本語",
        "مرحبا",
        "😀👩‍👩‍👧",
        "\\ae\\t^h",
        "line one\nline two",
        "\ttab\t",
        "%i #b _s",
        "intervals [3]:",
        "é",
        "e\u{301}",
        "\u{A0}",
        "a\\\"",
    ];
    let n = labels.len();
    let time = |i: usize| match i {
        0 => 0.0,
        i if i == n => 100.0 / 7.0,
        i => i as f64 * 0.1 + (i as f64).sqrt() * 1.234567890123e-3,
    };
    let intervals = labels.iter().enumerate().map(|(i, text)| Interval {
        start: time(i),
        end: time(i + 1),
        text: text.to_string(),
    });
    let points = labels.iter().enumerate().map(|(i, text)| Point {
        time: time(i + 1),
        text: text.to_string(),
    });
    let mut tiers = vec![
        AnnotationTier::Intervals {
            name: "a \"tier\" ʃ".into(),
            intervals: intervals.collect(),
        },
        AnnotationTier::Points {
            name: "".into(),
            points: points.collect(),
        },
    ];
    for name in ["empty", "a \"tier\" ʃ"] {
        tiers.push(AnnotationTier::Intervals {
            name: name.into(),
            intervals: vec![Interval {
                start: 0.0,
                end: time(n),
                text: String::new(),
            }],
        });
    }
    TextGrid {
        xmin: 0.0,
        xmax: time(n),
        tiers,
    }
}

#[test]
fn praat_reads_back_what_parla_writes() {
    let mut grids = vec![("awkward", awkward())];
    for name in ["mixed", "no_points", "large"] {
        let grid = parse(&read(&format!("textgrids/{name}.TextGrid"))).unwrap();
        grids.push((name, grid));
    }
    for (name, grid) in grids {
        let ours = write(&grid);
        let file = format!("textgrids/from_parla/{name}.TextGrid");
        if std::env::var_os("UPDATE_TEXTGRIDS").is_some() {
            let path = folder(&file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &ours).unwrap();
            continue;
        }
        assert_eq!(parse(ours.as_bytes()).as_ref(), Ok(&grid), "{name}");
        let committed = String::from_utf8(read(&file)).unwrap();
        assert_eq!(
            ours, committed,
            "{name}: the writer changed; see the top of this file"
        );
        let praat = read(&format!("expected/textgrids/{name}.TextGrid"));
        assert_eq!(parse(&praat).as_ref(), Ok(&grid), "{name}: same content");
        assert!(praat == ours.as_bytes(), "{name}: same bytes");
    }
}

/// The labels of an interval tier or the points, with times.
fn labels(tier: &AnnotationTier) -> Vec<(String, f64, f64)> {
    match tier {
        AnnotationTier::Intervals { intervals, .. } => intervals
            .iter()
            .map(|i| (i.text.clone(), i.start, i.end))
            .collect(),
        AnnotationTier::Points { points, .. } => points
            .iter()
            .map(|p| (p.text.clone(), p.time, p.time))
            .collect(),
    }
}

fn assert_close(ours: &TextGrid, praat: &TextGrid, place: &str) {
    assert!((ours.xmax - praat.xmax).abs() < 1e-12, "{place}");
    assert_eq!(ours.tiers.len(), praat.tiers.len(), "{place}");
    for (ours, praat) in ours.tiers.iter().zip(&praat.tiers) {
        let (ours, praat) = (labels(ours), labels(praat));
        assert_eq!(ours.len(), praat.len(), "{place}: {ours:?} {praat:?}");
        for (a, b) in ours.iter().zip(&praat) {
            let close = (a.1 - b.1).abs() < 1e-12 && (a.2 - b.2).abs() < 1e-12;
            assert!(a.0 == b.0 && close, "{place}: {a:?} {b:?}");
        }
    }
}

/// parity/scripts/measure_textgrid_parts.praat
#[test]
fn parts_and_parts_put_together_agree_with_praat() {
    let change = |from: f64, to: f64, duration: f64| TimeChange {
        from,
        to,
        duration,
        content: Content::New,
    };
    for (name, file) in [
        ("mixed", "textgrids/mixed.TextGrid"),
        ("sentence", "../web/samples/sentence_woman.TextGrid"),
    ] {
        let grid = parse(&read(file)).unwrap();
        let times =
            String::from_utf8(read(&format!("expected/textgrid_parts/{name}.txt"))).unwrap();
        let times: Vec<Vec<f64>> = times
            .lines()
            .map(|l| l.split('\t').skip(1).map(|x| x.parse().unwrap()).collect())
            .collect();
        let place = times.last().unwrap();
        for (i, ab) in times.iter().enumerate() {
            let praat = |what: &str| {
                let file = format!("expected/textgrid_parts/{name}_{}_{what}.TextGrid", i + 1);
                parse(&read(&file)).unwrap()
            };
            let (a, b) = (ab[0], ab[1]);
            let part = extract_part(&grid, a, b).unwrap();
            assert_close(&part, &praat("part"), &format!("{name} {a} {b}"));
            let rest = |from, to| extract_part(&grid, from, to).unwrap();
            let cut = concatenate(&[rest(0.0, a), rest(b, grid.xmax)]).unwrap();
            assert_close(&cut, &praat("cut"), &format!("{name} without {a} {b}"));

            // An interval that a change went through is one, unless a label was put inside; apart from that it is the same.
            let joined = |mut praat: TextGrid, change: TimeChange, inserted: Option<&TextGrid>| {
                for (i, (tier, before)) in praat.tiers.iter_mut().zip(&grid.tiers).enumerate() {
                    let through =
                        |l: &(String, f64, f64)| l.1 < change.from - 1e-4 && l.2 > change.to + 1e-4;
                    let blank =
                        inserted.is_none_or(|g| labels(&g.tiers[i]).iter().all(|l| l.0.is_empty()));
                    if let AnnotationTier::Intervals { intervals, .. } = tier {
                        if blank && labels(before).iter().any(through) {
                            let near = |t: f64, other: f64| (t - other).abs() < 1e-9;
                            let end = change.from + change.duration;
                            let left = intervals
                                .iter()
                                .position(|i| near(i.end, change.from))
                                .unwrap();
                            let right = intervals.iter().position(|i| near(i.start, end)).unwrap();
                            intervals[left].end = intervals[right].end;
                            intervals.drain(left + 1..=right);
                        }
                    }
                }
                praat
            };
            let one = joined(praat("cut"), change(a, b, 0.0), None);
            let (after, lost) = follow(&grid, &[change(a, b, 0.0)], None).unwrap();
            assert_close(&after, &one, &format!("{name} after cutting {a} {b}"));
            let count = |g: &TextGrid| -> usize {
                let all = g.tiers.iter().flat_map(labels);
                all.filter(|l| !l.0.trim().is_empty()).count()
            };
            assert_eq!(count(&grid), count(&after) + lost.len());

            let change = change(place[0], place[1], b - a);
            let (pasted, _) = follow(&grid, &[change], Some(&part)).unwrap();
            let one = joined(praat("paste"), change, Some(&part));
            assert_close(&pasted, &one, &format!("{name}, {a} {b} pasted"));
        }
    }
}
