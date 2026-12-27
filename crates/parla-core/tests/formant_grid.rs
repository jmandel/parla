//! Formants as points, and sounds filtered with them, starting from Praat's own formants and pulses.
mod common;
mod praat;

use common::{expected, read_wav, recordings, Check, Sounds};
use parla_core::{
    formant::{analyse, Formant, FormantSettings},
    formant_grid::{
        filter_one_formant, move_formants, move_formants_with, moved_formants, FormantGrid,
        GridSettings, MoveSettings, OneFormantSettings, Shift,
    },
    source::{pulse_train, PulseTrainSettings},
    textgrid::{self, AnnotationTier},
    tier::{add_point, remove_points_between, value_at},
    Sound,
};

fn grid(name: &str, label: &str) -> FormantGrid {
    let sound = read_wav(name);
    let (set, change) = label.split_once(' ').unwrap_or((label, ""));
    let (formants, first_frequency, frequency_spacing, first_bandwidth, bandwidth_spacing) =
        match set {
            "schwa" => (10, 550.0, 1100.0, 60.0, 50.0),
            "narrow" => (4, 400.0, 900.0, 30.0, 20.0),
            "edge" => (2, sound.sample_rate() / 2.0, 1000.0, 200.0, 100.0),
            _ => {
                let formant = praat::formant(&format!("formant_grid/{name}.{set}.Formant"));
                let most = if set == "five" { 5 } else { 3 };
                let mut grid = FormantGrid::from_formant(&formant, most);
                if change.is_empty() {
                    return grid;
                }
                if let Some(first) = grid.formants.get_mut(0) {
                    first.frequency.iter_mut().for_each(|p| p.value += 100.0);
                }
                if let Some(second) = grid.formants.get_mut(1) {
                    second.frequency.iter_mut().for_each(|p| p.value *= 0.9);
                    if change == "edited" {
                        let d = sound.axis.xmax;
                        remove_points_between(&mut second.frequency, 0.3 * d, 0.6 * d);
                        add_point(&mut second.frequency, 0.35 * d, 900.0);
                        add_point(&mut second.frequency, 0.55 * d, 2100.0);
                        remove_points_between(&mut second.bandwidth, 0.3 * d, 0.6 * d);
                        add_point(&mut second.bandwidth, 0.45 * d, 90.0);
                    }
                }
                return grid;
            }
        };
    let settings = GridSettings {
        formants,
        first_frequency,
        frequency_spacing,
        first_bandwidth,
        bandwidth_spacing,
    };
    FormantGrid::evenly_spaced(0.0, sound.axis.xmax, &settings).unwrap()
}

#[test]
fn grids_and_filtered_sounds() {
    let mut sounds = Sounds::new();
    let mut time = Check::new("frames of a Formant", 1e-9);
    let mut frequency = Check::new("frequency (relative)", 1e-6);
    let mut bandwidth = Check::new("bandwidth (relative)", 1e-5);
    for name in recordings() {
        let recording = read_wav(&name);
        let pulses = praat::pulses(&format!("formant_grid/{name}.PointProcess"));
        let source = pulse_train(&pulses, &PulseTrainSettings::SHORT).unwrap();
        let mut current = None;
        for line in expected("formant_grid", &name) {
            let place = || format!("{name} {} {:?}", line.key, line.values);
            let v = &line.values;
            if let Some(label) = line.key.strip_prefix("formant ") {
                let grid = grid(&name, label);
                let ours = grid.to_formant(v[0], v[1]).unwrap();
                time.absolute(ours.axis.nx as f64, v[2], place);
                time.absolute(ours.axis.x1, v[3], place);
                assert!(ours.frames.iter().all(|f| f.intensity == v[1]));
                current = Some((grid, ours));
                continue;
            }
            if line.key == "frame" {
                let (grid, formant) = current.as_ref().unwrap();
                let frame = &formant.frames[line.index(0)].formants;
                let values: Vec<_> = grid.values_at(formant.axis.x(line.index(0))).collect();
                assert_eq!(values.len(), v[1..].len() / 2);
                for (i, (ours, praat)) in values.iter().zip(v[1..].chunks(2)).enumerate() {
                    frequency.optional(ours.map(|f| f.frequency), praat[0], place);
                    bandwidth.optional(ours.map(|f| f.bandwidth), praat[1], place);
                    let numbered = values[..i].iter().all(Option::is_some);
                    assert_eq!(frame.get(i), ours.as_ref().filter(|_| numbered));
                }
                continue;
            }
            let known = sounds.line(&name, &line, |label| {
                let (kind, rest) = label.split_once(' ').unwrap();
                match kind {
                    "source" => grid(&name, rest).filter(&source),
                    "unscaled" => grid(&name, rest).filter_without_scaling(&source),
                    "recording" => grid(&name, rest).filter(&recording),
                    "one" => {
                        let mut numbers = rest.split(' ').skip(1).map(|n| n.parse().unwrap());
                        let settings = OneFormantSettings {
                            frequency: numbers.next().unwrap(),
                            bandwidth: numbers.next().unwrap(),
                        };
                        filter_one_formant(&recording, &settings)
                    }
                    _ => panic!("unknown case {label}"),
                }
                .unwrap()
            });
            assert!(known, "{}", line.key);
        }
    }
    Check::finish_all(
        sounds
            .finish()
            .into_iter()
            .chain([time, frequency, bandwidth]),
    );
}

/// A source filtered by Praat with some formants must become what Praat makes of it with others.
#[test]
fn moved_formants_equal_praats_filter_with_the_new_ones() {
    let mut sounds = Sounds::new();
    for name in recordings() {
        let pulses = praat::pulses(&format!("formant_grid/{name}.PointProcess"));
        let source = pulse_train(&pulses, &PulseTrainSettings::SHORT).unwrap();
        let mut ours = false;
        for line in expected("formant_grid", &name) {
            if line.key.starts_with("result ") {
                ours = line.key.starts_with("result unscaled ")
                    && (line.key.ends_with(" moved") || line.key.ends_with(" edited"));
            }
            if !ours || line.key.starts_with("formant ") || line.key == "frame" {
                continue;
            }
            sounds.line(&name, &line, |label| {
                let label = label.strip_prefix("unscaled ").unwrap();
                let set = label.split(' ').next().unwrap();
                let (before, after) = (grid(&name, set), grid(&name, label));
                let sound = before.filter_without_scaling(&source).unwrap();
                move_formants_with(&sound, &before, &after, &MoveSettings::AS_PRAAT).unwrap()
            });
        }
    }
    Check::finish_all(sounds.finish());
}

#[test]
fn only_what_is_moved_changes() {
    let sound = read_wav("sentence_female");
    let before = grid("sentence_female", "five");
    assert_eq!(move_formants(&sound, &before, &before).as_ref(), Ok(&sound));
    let mut after = before.clone();
    after.shift(0, Shift::Hertz(100.0), 0.5, 0.7).unwrap();
    let result = move_formants(&sound, &before, &after).unwrap();
    let difference = |from: f64, to: f64| {
        let range = sound.axis.window(from, to);
        let pairs = sound.channels[0][range.clone()]
            .iter()
            .zip(&result.channels[0][range]);
        pairs.fold(0.0f64, |m, (a, b)| m.max((a - b).abs()))
    };
    assert_eq!(difference(0.0, 0.48), 0.0);
    assert!(difference(0.5, 0.7) > 0.05);
    // The resonances have died out, up to rounding errors.
    assert!(difference(1.0, 9.0) < 1e-12);
}

#[test]
fn what_was_asked_and_what_was_measured() {
    let sound = read_wav("voice_low");
    let settings = FormantSettings::default();
    let original = analyse(&sound, &settings).unwrap();
    let before = FormantGrid::from_formant(&original, 5);
    let mut after = before.clone();
    after.shift(0, Shift::Hertz(80.0), 0.4, 0.9).unwrap();
    let result = analyse(&move_formants(&sound, &before, &after).unwrap(), &settings).unwrap();
    let [f1, f2, f3] = moved_formants(&after, &original, &result, 0.4, 0.9);
    // The ends of the stretch, where the change grows and fades, do not count.
    let inside = |f: &Formant| f.frames[f.axis.window(0.425, 0.875)].to_vec();
    let mut values: Vec<f64> = inside(&original)
        .iter()
        .map(|f| f.formants[0].frequency)
        .collect();
    values.sort_by(f64::total_cmp);
    let (low, high) = ((values.len() - 1) / 2, values.len() / 2);
    let median = 0.5 * (values[low] + values[high]);
    assert!((f1.before.unwrap() - median).abs() < 1e-9);
    assert!((f1.asked.unwrap() - median - 80.0).abs() < 1e-9);
    assert!((f1.measured.unwrap() - median - 80.0).abs() < 40.0);
    assert_eq!((f2.asked, f3.asked), (f2.before, f3.before));
    // Outside the recording there is nothing.
    let none = moved_formants(&after, &original, &result, 50.0, 60.0);
    assert!(none
        .iter()
        .all(|f| f.before.is_none() && f.asked.is_none() && f.measured.is_none()));
}

/// Why `moved_formants` can differ from what was asked: known formants, moved.
#[test]
fn a_moved_formant_is_where_it_should_be_although_it_is_measured_near_a_harmonic() {
    let settings = FormantSettings {
        max_formants: 4.0,
        ceiling: 4400.0,
        ..FormantSettings::default()
    };
    let mut worst = 0.0f64;
    for pitch in [160.0, 190.0, 220.0] {
        let mut curve = parla_core::tier::Tier::new(0.0, 0.3);
        curve.add(0.0, pitch);
        let pulses = parla_core::manipulation::pitch_tier_pulses(&curve, 1000.0).unwrap();
        let source = pulse_train(&pulses, &PulseTrainSettings::SHORT).unwrap();
        for f1 in [500.0, 550.0, 600.0, 650.0] {
            let vowel = |f1: f64| {
                let mut grid = FormantGrid::empty(0.0, 0.3, 4);
                let points = [
                    (f1, 70.0),
                    (1500.0, 100.0),
                    (2900.0, 150.0),
                    (3900.0, 200.0),
                ];
                for (formant, (f, b)) in grid.formants.iter_mut().zip(points) {
                    add_point(&mut formant.frequency, 0.1, f);
                    add_point(&mut formant.bandwidth, 0.1, b);
                }
                grid
            };
            let (before, after) = (vowel(f1 - 100.0), vowel(f1));
            let start = before.filter_without_scaling(&source).unwrap();
            let moved =
                move_formants_with(&start, &before, &after, &MoveSettings::AS_PRAAT).unwrap();
            let made = after.filter_without_scaling(&source).unwrap();
            let f = |s: &Sound| analyse(s, &settings).unwrap();
            let (original, result, true_one) = (f(&start), f(&moved), f(&made));
            let [ours, ..] = moved_formants(&after, &original, &result, 0.05, 0.25);
            let [right, ..] = moved_formants(&after, &original, &true_one, 0.05, 0.25);
            assert_eq!(ours.asked, Some(f1));
            let (ours, right) = (ours.measured.unwrap(), right.measured.unwrap());
            assert!((ours - right).abs() < 1e-3, "{ours} {right}");
            worst = worst.max((right - f1).abs());
        }
    }
    println!("measured up to {worst:.0} Hz from the F1 that a vowel was made with");
    assert!(worst > 10.0, "{worst}");
}

#[test]
fn a_shift_grows_and_fades_at_its_edges() {
    let mut grid = FormantGrid::empty(0.0, 1.0, 1);
    add_point(&mut grid.formants[0].frequency, 0.5, 500.0);
    let at = |grid: &FormantGrid, t: f64| value_at(&grid.formants[0].frequency, t).unwrap();
    let mut shifted = grid.clone();
    shifted.shift(0, Shift::Factor(1.2), 0.2, 0.8).unwrap();
    for (t, value) in [
        (0.1, 500.0),
        (0.2, 500.0),
        (0.2125, 550.0),
        (0.225, 600.0),
        (0.775, 600.0),
        (0.8, 500.0),
    ] {
        assert!(
            (at(&shifted, t) - value).abs() < 1e-9,
            "{t}: {}",
            at(&shifted, t)
        );
    }
    assert!(shifted.shift(0, Shift::Hertz(-1000.0), 0.2, 0.8).is_err());
    assert!(shifted.shift(1, Shift::Hertz(10.0), 0.2, 0.8).is_err());
    // The ends of the recording are no edges.
    grid.shift(0, Shift::Hertz(100.0), 0.0, 1.0).unwrap();
    assert_eq!((at(&grid, 0.0), at(&grid, 1.0)), (600.0, 600.0));
}

/// Vowels labelled in natural speech, whose formants are moved and measured again.
#[test]
fn formants_of_natural_vowels_arrive_where_they_were_sent() {
    let mut vowels = Vec::new();
    for speaker in ["clb", "slt"] {
        for text in ["land", "old", "hands", "hate"] {
            let path = format!("../web/samples/batch/{speaker}_{text}");
            let sound = read_wav(&format!("../{path}"));
            let grid = textgrid::parse(&common::read(&format!("{path}.TextGrid"))).unwrap();
            let formants = analyse(&sound, &FormantSettings::default()).unwrap();
            for tier in grid.tiers {
                let AnnotationTier::Intervals { name, intervals } = tier else {
                    continue;
                };
                for i in intervals
                    .iter()
                    .filter(|i| name == "vowels" && !i.text.is_empty())
                {
                    vowels.push((sound.clone(), formants.clone(), i.start, i.end));
                }
            }
        }
    }
    assert!(vowels.len() > 40);
    let median = |values: &mut Vec<f64>| {
        values.sort_by(f64::total_cmp);
        values[values.len() / 2]
    };
    // Formant, how far, and the largest errors allowed for the median vowel: in Hz, of the other of F1 and F2, in dB.
    for (formant, shift, error, other, decibels) in [
        (0, 100.0, 30.0, 15.0, 1.0),
        (0, -100.0, 30.0, 15.0, 1.0),
        (1, 200.0, 40.0, 15.0, 0.5),
        (1, -200.0, 40.0, 15.0, 0.5),
        (1, -400.0, 70.0, 20.0, 0.5),
    ] {
        let (mut off, mut others, mut levels, mut jumps) = (vec![], vec![], vec![], vec![]);
        for (sound, formants, start, end) in &vowels {
            let before = FormantGrid::from_formant(formants, 5);
            let mut after = before.clone();
            after
                .shift(formant, Shift::Hertz(shift), *start, *end)
                .unwrap();
            let moved = move_formants(sound, &before, &after).unwrap();
            let again = analyse(&moved, &FormantSettings::default()).unwrap();
            let (from, to) = (0.75 * start + 0.25 * end, 0.25 * start + 0.75 * end);
            let change = |n: usize| {
                let value = |f: &Formant| f.quantile(n + 1, from, to, 0.5).unwrap();
                value(&again) - value(formants)
            };
            off.push((change(formant) - shift).abs());
            others.push(change(1 - formant).abs());
            let level = |from: f64, to: f64| {
                let power = |s: &Sound| {
                    let samples = &s.channels[0][s.axis.window(from, to)];
                    samples.iter().map(|x| x * x).sum::<f64>()
                };
                10.0 * (power(&moved) / power(sound)).log10()
            };
            levels.push(level(from, to).abs());
            for edge in [*start, *end] {
                jumps.push((level(edge, edge + 0.01) - level(edge - 0.01, edge)).abs());
            }
        }
        let most = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v[v.len() * 9 / 10]
        };
        println!(
            "F{} {shift:+} Hz, {} vowels, median (90%): off by {:.0} ({:.0}) Hz, the other formant by {:.0} ({:.0}) Hz, level {:.1} ({:.1}) dB, jump at an edge {:.1} ({:.1}) dB",
            formant + 1, vowels.len(), median(&mut off), most(&mut off), median(&mut others), most(&mut others),
            median(&mut levels), most(&mut levels), median(&mut jumps), most(&mut jumps)
        );
        assert!(median(&mut off) < error);
        assert!(median(&mut others) < other);
        assert!(median(&mut levels) < decibels);
        assert!(median(&mut jumps) < 1.0);
    }
}

#[test]
fn resonances_cannot_be_narrower_than_a_voice_has_them() {
    let sound = read_wav("voice_low");
    let formants = analyse(&sound, &FormantSettings::default()).unwrap();
    let before = FormantGrid::from_formant(&formants, 5);
    let with = |bandwidth: f64| {
        let mut after = before.clone();
        for p in &mut after.formants[0].bandwidth {
            p.value = bandwidth;
        }
        move_formants(&sound, &before, &after).unwrap()
    };
    assert_eq!(with(1.0), with(50.0));
    assert_ne!(with(50.0), with(60.0));
}

/// Whatever is asked for: an error, or a sound that is not absurdly loud.
#[test]
fn moved_formants_never_howl() {
    let sound = read_wav("voice_low");
    let formants = analyse(&sound, &FormantSettings::default()).unwrap();
    let before = FormantGrid::from_formant(&formants, 5);
    let d = sound.axis.xmax;
    let (mut worst, mut errors) = (0.0f64, 0);
    let mut try_grid = |after: &FormantGrid, what: &str| match move_formants(&sound, &before, after)
    {
        Err(_) => errors += 1,
        Ok(result) => {
            let ratio = result.peak() / sound.peak();
            worst = worst.max(ratio);
            assert!(ratio <= 10.0, "{what}: {ratio} times as loud");
        }
    };
    for bandwidth in [-50.0, 0.0, 0.001, 1.0, 20.0] {
        let mut after = before.clone();
        for formant in &mut after.formants {
            formant
                .bandwidth
                .iter_mut()
                .for_each(|p| p.value = bandwidth);
        }
        try_grid(&after, &format!("all bandwidths {bandwidth}"));
    }
    for shift in [
        -1500.0,
        -700.0,
        -300.0,
        300.0,
        700.0,
        1500.0,
        1e4,
        1e300,
        f64::NAN,
    ] {
        for formant in 0..5 {
            for (from, to) in [(0.0, d), (0.3 * d, 0.5 * d), (0.3 * d, 0.3 * d + 0.001)] {
                let mut after = before.clone();
                if after.shift(formant, Shift::Hertz(shift), from, to).is_err() {
                    continue;
                }
                try_grid(&after, &format!("F{} {shift} {from} {to}", formant + 1));
            }
        }
    }
    // F1 and F2 at the same place, and all five.
    for (count, place) in [(2, 300.0), (2, 1000.0), (3, 2000.0), (5, 1000.0)] {
        let mut after = before.clone();
        for formant in after.formants.iter_mut().take(count) {
            formant.frequency.iter_mut().for_each(|p| p.value = place);
        }
        try_grid(&after, &format!("{count} formants at {place}"));
    }
    println!("at most {worst:.1} times as loud, or refused ({errors})");
    assert!((1..30).contains(&errors));
}

#[test]
fn odd_grids_are_errors_or_sounds() {
    let sound = read_wav("short");
    let odd = [
        0.0,
        -100.0,
        1e-300,
        500.0,
        1e9,
        1e300,
        f64::NAN,
        f64::INFINITY,
    ];
    for a in odd {
        for b in odd {
            let one = OneFormantSettings {
                frequency: a,
                bandwidth: b,
            };
            let grid = GridSettings {
                first_frequency: a,
                first_bandwidth: b,
                ..Default::default()
            };
            let grid = FormantGrid::evenly_spaced(0.0, 0.07, &grid).unwrap();
            for result in [
                filter_one_formant(&sound, &one),
                grid.filter(&sound),
                grid.filter_without_scaling(&sound),
            ]
            .into_iter()
            .flatten()
            {
                assert!(result.channels[0].iter().all(|x| x.is_finite()));
            }
            let standard = FormantGrid::evenly_spaced(0.0, 0.07, &GridSettings::default()).unwrap();
            for (before, after) in [(&grid, &standard), (&standard, &grid)] {
                if let Ok(result) = move_formants(&sound, before, after) {
                    assert!(result.channels[0].iter().all(|x| x.is_finite()));
                }
            }
            let _ = grid.to_formant(a, b);
        }
    }
    assert!(FormantGrid::evenly_spaced(1.0, 1.0, &GridSettings::default()).is_err());
    assert_eq!(
        FormantGrid::empty(0.0, 0.07, 3).filter_without_scaling(&sound),
        Ok(sound)
    );
}
