//! Vowels in the plane, compared with Praat (parity/scripts/measure_vowels.praat).
mod common;
use common::{expected, read, read_wav, Check};
use parla_core::{
    formant,
    vowels::{measure, summarise, EllipseSize, FrequencyScale, VowelMark, VowelPart},
};
use std::f64::consts::PI;

/// The published tables, as Praat makes them.
fn marks(table: &str) -> Vec<VowelMark> {
    let text = String::from_utf8(read(&format!("../web/vowels/{table}.csv"))).unwrap();
    let mut rows = text.lines().map(|l| l.split(',').collect::<Vec<_>>());
    let header = rows.next().unwrap();
    let column = |name| header.iter().position(|&h| h == name).unwrap();
    let (vowel, f1, f2) = (column("Vowel"), column("F1"), column("F2"));
    rows.map(|r| VowelMark {
        label: r[vowel].to_owned(),
        f1: r[f1].parse().unwrap(),
        f2: r[f2].parse().unwrap(),
    })
    .collect()
}

#[test]
fn means_and_ellipses_agree_with_praat() {
    use FrequencyScale::*;
    let mut mean = Check::new("mean", 1e-12);
    let mut covariance = Check::new("covariance", 1e-9);
    let mut area = Check::new("area of the ellipse", 1e-9);
    let mut outline = Check::new("outline, in the axes of Praat's eigenvectors", 1e-9);
    for (table, name, scale) in [
        ("peterson-barney-1952", "hertz", Hertz),
        ("peterson-barney-1952", "bark", Bark),
        ("peterson-barney-1952", "mel", Mel),
        ("peterson-barney-1952", "erb", Erb),
        ("peterson-barney-1952", "logarithmic", Logarithmic),
        ("weenink-1985", "bark", Bark),
        ("weenink-1985", "logarithmic", Logarithmic),
    ] {
        let marks = marks(table);
        let lines = expected("vowels", &format!("{table}.{name}"));
        let sizes = [
            EllipseSize::Sigmas(1.0),
            EllipseSize::Sigmas(2.5),
            EllipseSize::Confidence(0.95),
            EllipseSize::Confidence(0.5),
        ];
        for (k, size) in sizes.into_iter().enumerate() {
            let groups = summarise(&marks, scale, size);
            assert_eq!(groups.len(), lines.len());
            for (group, line) in groups.iter().zip(&lines) {
                let place = || format!("{table} {name} {}", group.label);
                let v = &line.values;
                assert_eq!(group.label, line.key);
                assert_eq!(group.count, line.index(0));
                mean.relative(group.mean.x, v[1], place);
                mean.relative(group.mean.y, v[2], place);
                let c = group.covariance.unwrap();
                for (ours, praat) in [(c.xx, v[3]), (c.xy, v[4]), (c.yy, v[5])] {
                    covariance.relative(ours, praat, place);
                }
                let ellipse = group.ellipse.unwrap();
                let [a, b] = ellipse.semiaxes;
                assert!(a >= b);
                area.relative(PI * a * b, v[6 + k], place);
                // Praat gives the direction of the longer axis with either sign.
                let (cos, sin) = (v[10], v[11]);
                let points = ellipse.outline(group.mean);
                assert_eq!(points.len(), 101);
                for p in points {
                    let (x, y) = (p.x - group.mean.x, p.y - group.mean.y);
                    let (along, across) = (x * cos + y * sin, y * cos - x * sin);
                    let on = (along / a).powi(2) + (across / b).powi(2);
                    outline.absolute(on, 1.0, place);
                }
            }
        }
    }
    Check::finish_all([mean, covariance, area, outline]);
}

#[test]
fn formants_of_intervals_agree_with_praat() {
    let mut median = Check::new("median over the middle half", 1e-6);
    let mut middle = Check::new("value at the middle", 1e-6);
    for name in ["sentence_male", "sentence_female", "voice_creaky"] {
        let formant = formant::analyse(&read_wav(name), &Default::default()).unwrap();
        for line in expected("vowels", name) {
            let start: f64 = line.key.parse().unwrap();
            let end = line.values[0];
            for (part, check, praat) in [
                (VowelPart::MiddleHalf, &mut median, &line.values[1..5]),
                (VowelPart::Middle, &mut middle, &line.values[5..9]),
            ] {
                let ours = measure(&formant, start, end, part);
                assert_eq!(ours.duration, end - start);
                for (f, &praat) in ours.formants.into_iter().zip(praat) {
                    check.optional(f, praat, || format!("{name} at {start}"));
                }
            }
        }
        let empty = measure(&formant, 0.5, 0.5, VowelPart::MiddleHalf);
        assert_eq!(empty.formants, [None; 4]);
    }
    Check::finish_all([median, middle]);
}
