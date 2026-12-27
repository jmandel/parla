//! Steps on the sound, and going back and forth between them, compared with Praat
//! (parity/scripts/measure_edit_sound.praat).
mod common;
use common::{expected, read_wav, recordings, Check, Sounds};
use parla_core::{
    analyses::Analyses,
    edit::{
        self, Band, Copied, Edited, End, Filter, FilterScale, Missing, NoiseSettings, Origin,
        Source, Sources, Span, Step,
    },
    formant,
    formant_grid::{move_formants, FormantGrid},
    pitch,
    resample::resample,
    tier::Tier,
    Sound,
};
use std::rc::Rc;

fn copied(steps: &[Step], from: f64, to: f64) -> Source {
    Source {
        origin: Origin::Copy(Copied {
            recording: None,
            steps: steps.to_vec(),
            from,
            to,
        }),
        convert: false,
    }
}

fn after(sound: &Sound, steps: &[Step], sources: &Sources) -> Edited {
    let mut edited = Edited::new(sound.clone());
    let opened = Some(Rc::new(sound.clone()));
    let done = edited.go_to(steps, sources, &|_| None, opened);
    assert_eq!(done.unwrap(), None, "{steps:?}");
    edited
}

/// The filters of the script, by number.
fn filter(kind: usize) -> (Filter, FilterScale) {
    let band = |from, to, smoothing| Band {
        from,
        to,
        smoothing,
    };
    match kind {
        1 => (
            Filter::PassBand(band(500.0, 1000.0, 100.0)),
            FilterScale::None,
        ),
        2 => (Filter::PassBand(band(0.0, 3000.0, 20.0)), FilterScale::None),
        3 => (Filter::StopBand(band(300.0, 0.0, 77.0)), FilterScale::None),
        4 => (
            Filter::StopBand(band(1000.0, 2000.0, 150.0)),
            FilterScale::Intensity,
        ),
        5..=7 => {
            let (frequency, bandwidth, scale) = [
                (1000.0, 100.0, FilterScale::Peak),
                (300.0, 30.0, FilterScale::Intensity),
                (2000.0, 80.0, FilterScale::None),
            ][kind - 5];
            (
                Filter::OneFormant {
                    frequency,
                    bandwidth,
                },
                scale,
            )
        }
        8 => (Filter::PreEmphasis { from: 50.0 }, FilterScale::Peak),
        9 => (Filter::PreEmphasis { from: 300.0 }, FilterScale::Intensity),
        10 => (Filter::DeEmphasis { from: 50.0 }, FilterScale::Peak),
        _ => (Filter::DeEmphasis { from: 200.0 }, FilterScale::None),
    }
}

fn noise(kind: usize, duration: f64) -> NoiseSettings {
    let settings = |from, to, window_length, band: [f64; 3], db| NoiseSettings {
        noise: Span { from, to },
        window_length,
        band: Band {
            from: band[0],
            to: band[1],
            smoothing: band[2],
        },
        db,
    };
    let start = 0.02 * duration;
    match kind {
        1 => NoiseSettings::default(),
        2 => settings(start, start + 0.09, 0.0171, [0.0, 0.0, 40.0], -45.0),
        _ => settings(0.0, 0.0, 0.032, [100.0, 5000.0, 100.0], 0.0),
    }
}

/// The step that a label in the script stands for, and the part "c" to "d" as source "clip".
fn step(label: &str, duration: f64, channels: usize, set: usize, times: &[f64]) -> Step {
    let source = || "clip".to_owned();
    let number = label.rsplit(' ').next().and_then(|n| n.parse().ok());
    let number: usize = number.unwrap_or(0);
    let whole = (0.0, duration);
    let filtered = |(from, to): (f64, f64)| {
        let (filter, scale) = filter(number);
        Step::Filter {
            from,
            to,
            filter,
            scale,
        }
    };
    let ab = || (times[0], times[1]);
    let append = |at, overlap| Step::Append {
        at,
        source: source(),
        overlap,
    };
    let overlap = || {
        let longest = (0.3 * (times[3] - times[2])).min(0.4 * duration);
        (0.01 * (set * set) as f64).min(longest)
    };
    let paste = |from, to| Step::Paste {
        from,
        to,
        source: source(),
    };
    let lengthen = |floor, ceiling, factor| Step::Lengthen {
        factor,
        floor,
        ceiling,
    };
    match label.trim_end_matches(|c: char| c == ' ' || c.is_ascii_digit()) {
        "cut" => Step::Cut {
            from: ab().0,
            to: ab().1,
        },
        "keep" => Step::Keep {
            from: ab().0,
            to: ab().1,
        },
        "paste before" => paste(ab().0, ab().0),
        "paste over" => paste(ab().0, ab().1),
        "paste after" => paste(ab().1, ab().1),
        "silence" => Step::Silence {
            from: ab().0,
            to: ab().1,
        },
        "reverse" => Step::Reverse {
            from: ab().0,
            to: ab().1,
        },
        "reverse all" => Step::Reverse {
            from: whole.0,
            to: whole.1,
        },
        "fade in" => Step::FadeIn {
            from: ab().0,
            to: ab().1,
        },
        "fade out" => Step::FadeOut {
            from: ab().0,
            to: ab().1,
        },
        "level" => Step::Level {
            from: ab().0,
            to: ab().1,
            db: -7.5,
        },
        "filter part" => filtered(ab()),
        "filter" => filtered(whole),
        "append" => append(End::End, 0.0),
        "append overlap" => append(End::End, overlap()),
        "prepend" => append(End::Start, 0.0),
        "prepend overlap" => append(End::Start, overlap()),
        "add channels" => Step::AddChannels { source: source() },
        "multiply" => Step::Multiply {
            from: whole.0,
            to: whole.1,
            factor: -1.5,
        },
        "scale peak" => Step::ScalePeak { peak: 0.5 },
        "scale intensity" => Step::ScaleIntensity { db: 63.0 },
        "subtract mean" => Step::SubtractMean,
        "resample" => {
            let (sample_rate, precision) = [(10_000.0, 50), (48_000.0, 1)][number - 1];
            Step::Resample {
                sample_rate,
                precision,
            }
        }
        "mono" => Step::Mono,
        "channel" => Step::ExtractChannel {
            channel: channels - 1,
        },
        "lengthen" => match number {
            1 => lengthen(75.0, 600.0, 1.5),
            2 => lengthen(60.0, 400.0, 0.7),
            _ => lengthen(120.0, 500.0, 2.75),
        },
        other => panic!("{other}"),
    }
}

#[test]
fn steps_agree_with_praat() {
    let mut sounds = Sounds::new();
    let mut crossing = Check::new("zero crossings, relative", 1e-9);
    let mut intensity = Check::new("intensity, relative", 1e-8);
    let mut done = 0;
    for name in recordings() {
        let sound = read_wav(&name);
        let duration = sound.axis.xmax;
        let (mut set, mut times, mut undefined) = (0, Vec::new(), false);
        for line in &expected("edit_sound", &name) {
            let v = &line.values;
            // With 0 dB and digital silence, Praat divides 0 by 0 and its samples are undefined. Here they stay 0.
            if line.key == "result noise 3 0" && v[4] < 0.0 {
                let reduce = Step::ReduceNoise {
                    from: 0.0,
                    to: duration,
                    settings: noise(3, duration),
                };
                let ours = after(&sound, &[reduce], &Sources::new()).into_sound();
                assert_eq!(ours.peak(), 0.0);
                undefined = true;
                continue;
            }
            undefined &= matches!(line.key.as_str(), "block" | "sample");
            if undefined {
                assert!(v.iter().any(|x| x.is_nan()));
                continue;
            }
            let made = sounds.line(&name, line, |label| {
                done += 1;
                if let Some(rest) = label.strip_prefix("noise ") {
                    let (kind, channel) = rest.split_once(' ').unwrap();
                    let settings = noise(kind.parse().unwrap(), duration);
                    let step = Step::ReduceNoise {
                        from: 0.0,
                        to: duration,
                        settings,
                    };
                    let steps = [
                        step,
                        Step::ExtractChannel {
                            channel: channel.parse().unwrap(),
                        },
                    ];
                    return after(&sound, &steps, &Sources::new()).into_sound();
                }
                // Praat has the longer one first there.
                let (opened, sources, label) = match label {
                    "add longer channels" => {
                        let clip = sound.part(times[2], times[3]).unwrap();
                        let own = Source {
                            origin: Origin::Recording { recording: 7 },
                            convert: false,
                        };
                        let mut edited = Edited::new(clip);
                        let recordings = |n| (n == 7).then(|| Rc::new(sound.clone()));
                        let sources = Sources::from([("clip".to_owned(), own)]);
                        let step = Step::AddChannels {
                            source: "clip".into(),
                        };
                        assert_eq!(
                            edited.go_to(&[step], &sources, &recordings, None).unwrap(),
                            None
                        );
                        return edited.into_sound();
                    }
                    _ => {
                        let part = times.get(2..4).map(|t: &[f64]| copied(&[], t[0], t[1]));
                        let part = part.map(|part| ("clip".to_owned(), part));
                        (&sound, part.into_iter().collect::<Sources>(), label)
                    }
                };
                let mut steps = vec![step(label, duration, sound.channels.len(), set, &times)];
                if label.starts_with("lengthen") {
                    steps.insert(0, Step::Mono);
                }
                after(opened, &steps, &sources).into_sound()
            });
            if made {
                continue;
            }
            let place = || format!("{name}, {} {v:?}", line.key);
            match line.key.as_str() {
                "times" => {
                    set += 1;
                    times.clone_from(v);
                }
                "crossing" => {
                    let ours = sound.nearest_zero_crossing(line.index(0), v[1]);
                    crossing.optional(ours, v[2], place);
                }
                "intensity" => intensity.optional(edit::intensity(&sound), v[0], place),
                other => panic!("{other}"),
            }
        }
        assert_eq!(set, 3);
    }
    println!("{done} sounds");
    let [a, b, c, d, e, f] = sounds.finish();
    Check::finish_all([a, b, c, d, e, f, crossing, intensity]);
}

fn paste(at: f64, source: &str) -> Step {
    Step::Paste {
        from: at,
        to: at,
        source: source.into(),
    }
}

#[test]
fn any_way_to_a_list_of_steps_gives_the_same_bits() {
    let sound = read_wav("stereo_offset");
    let (cut, silence) = (
        Step::Cut {
            from: 0.2,
            to: 0.31,
        },
        Step::Silence {
            from: 0.1,
            to: 0.15,
        },
    );
    let (filter, scale) = filter(2);
    let steps = [
        silence.clone(),
        cut.clone(),
        paste(0.05, "a"),
        Step::Filter {
            from: 0.03,
            to: 0.2,
            filter,
            scale,
        },
        paste(0.4, "b"),
        Step::Reverse { from: 0.1, to: 0.3 },
        Step::Mono,
        Step::Resample {
            sample_rate: 20_000.0,
            precision: 50,
        },
        Step::InsertSilence {
            at: 0.2,
            duration: 0.05,
        },
        Step::Keep {
            from: 0.05,
            to: 0.45,
        },
        Step::ScalePeak { peak: 0.7 },
        Step::FadeOut { from: 0.2, to: 0.4 },
    ];
    // "a" is what was cut, "b" comes from steps that were taken back before it was pasted.
    let sources = Sources::from([
        ("a".to_owned(), copied(&steps[..1], 0.2, 0.31)),
        (
            "b".to_owned(),
            copied(&[cut, silence, paste(0.3, "a")], 0.25, 0.33),
        ),
    ]);
    let expected: Vec<Sound> = (0..=steps.len())
        .map(|n| after(&sound, &steps[..n], &sources).into_sound())
        .collect();
    let opened = Rc::new(sound.clone());
    let mut edited = Edited::new(sound.clone());
    for n in [3, 12, 0, 7, 6, 12, 5, 8, 1, 2, 11, 4, 0, 12] {
        let opened = Some(Rc::clone(&opened));
        assert_eq!(
            edited
                .go_to(&steps[..n], &sources, &|_| None, opened)
                .unwrap(),
            None
        );
        assert_eq!(edited.sound(), &expected[n], "{n} steps");
        assert_eq!(edited.history().changes().count(), n);
        // What is known needs no opened recording.
        for other in [n.saturating_sub(1), n] {
            assert_eq!(
                edited
                    .go_to(&steps[..other], &sources, &|_| None, None)
                    .unwrap(),
                None
            );
            assert_eq!(edited.sound(), &expected[other]);
        }
    }
    // After an error the way back is still there.
    let mut wrong = steps[..4].to_vec();
    wrong.push(Step::Cut {
        from: -1.0,
        to: 99.0,
    });
    let result = edited.go_to(&wrong, &sources, &|_| None, None);
    assert!(result.unwrap_err().to_string().contains("everything"));
    assert_eq!(
        edited
            .go_to(&steps[..4], &sources, &|_| None, None)
            .unwrap(),
        None
    );
    assert_eq!(edited.sound(), &expected[4]);
}

#[test]
fn what_would_take_too_much_memory_is_made_again() {
    let samples: Vec<f64> = (0..5 << 20)
        .map(|i| ((i % 9973) as f64 * 0.01).sin())
        .collect();
    let sound = Sound::new(44_100.0, vec![samples]);
    let multiply = |factor| Step::Multiply {
        from: 0.0,
        to: 1e3,
        factor,
    };
    // The first step has room no more, the others have.
    let steps = [0.9, 0.8, 0.7, 0.6].map(multiply);
    let none = Sources::new();
    let mut edited = after(&sound, &steps, &none);
    assert_eq!(
        edited.go_to(&steps[..1], &none, &|_| None, None).unwrap(),
        None
    );
    assert_eq!(edited.sound(), after(&sound, &steps[..1], &none).sound());
    assert_eq!(
        edited.go_to(&[], &none, &|_| None, None).unwrap(),
        Some(Missing::Opened)
    );
    let opened = Some(Rc::new(sound.clone()));
    assert_eq!(edited.go_to(&[], &none, &|_| None, opened).unwrap(), None);
    assert_eq!(edited.sound(), &sound);
}

#[test]
fn pitch_and_formants_as_steps() {
    let sound = read_wav("sentence_female");
    let settings = pitch::PitchSettings::standard(pitch::PitchMethod::RawAc);
    let mut analyses = Analyses::new(sound.clone());
    let melody = analyses.pitch_tier(&settings, None).unwrap();
    let mut duration = Tier::new(0.0, sound.axis.xmax);
    for (time, value) in [(0.4, 1.0), (0.6, 2.0), (0.9, 0.5), (1.5, 0.5)] {
        duration.add(time, value);
    }
    let step = Step::Manipulation {
        settings,
        edits: None,
        pitch: melody.points.clone(),
        duration: duration.points.clone(),
    };
    let edited = after(&sound, &[step], &Sources::new());
    let expected = analyses.resynthesise(&settings, None, &melody, &duration);
    assert_eq!(edited.sound(), &expected.unwrap());
    let changes = edited.history().changes().next().unwrap();
    // Every time is where the area under the curve of durations says, to less than a sample.
    for i in 0..200 {
        let t = i as f64 * sound.axis.xmax / 200.0;
        let exact = duration.area(0.0, t).unwrap_or(0.0);
        let ours = edit::follow_time(t, changes).unwrap();
        assert!(
            (ours - exact).abs() < 0.6 * sound.axis.dx,
            "{t}: {ours} {exact}"
        );
    }

    let formant = formant::FormantSettings::default();
    let grid = FormantGrid::from_formant(&analyses.formants(&formant).unwrap(), 5);
    let mut moved = grid.clone();
    for p in &mut moved.formants[0].frequency {
        p.value *= 1.2;
    }
    let step = Step::Formants {
        settings: formant,
        lines: vec![Some(moved.formants[0].frequency.clone()), None],
    };
    let edited = after(&sound, &[step], &Sources::new());
    let expected = move_formants(&sound, &grid, &moved).unwrap();
    assert_eq!(edited.sound(), &expected);
}

#[test]
fn odd_steps_are_errors_or_sounds() {
    let odd = [f64::NAN, f64::INFINITY, -1.0, 0.0, 1e-9, 0.02, 1e9];
    let sounds = [
        Sound::new(16_000.0, vec![vec![0.5; 1]]),
        Sound::new(16_000.0, vec![vec![0.1; 900], vec![-0.2; 900]]),
        read_wav("short"),
    ];
    for sound in &sounds {
        for &from in &odd {
            for &to in &odd {
                let filters = (1..=11).map(filter).chain([
                    (
                        Filter::PassBand(Band {
                            from,
                            to,
                            smoothing: to,
                        }),
                        FilterScale::None,
                    ),
                    (
                        Filter::OneFormant {
                            frequency: from,
                            bandwidth: to,
                        },
                        FilterScale::Intensity,
                    ),
                    (Filter::DeEmphasis { from: to }, FilterScale::Peak),
                ]);
                let filters = filters.map(|(filter, scale)| Step::Filter {
                    from: 0.0,
                    to: 1.0,
                    filter,
                    scale,
                });
                let mut steps: Vec<Step> = filters.collect();
                steps.extend([
                    Step::Cut { from, to },
                    Step::Keep { from, to },
                    Step::Silence { from, to },
                    Step::Reverse { from, to },
                    Step::FadeIn { from, to },
                    Step::FadeOut { from, to },
                    Step::Level {
                        from: 0.0,
                        to,
                        db: from,
                    },
                    Step::Multiply {
                        from: 0.0,
                        to: 1.0,
                        factor: to * from,
                    },
                    Step::InsertSilence {
                        at: from,
                        duration: to,
                    },
                    Step::Paste {
                        from,
                        to,
                        source: "self".into(),
                    },
                    Step::Append {
                        at: End::Start,
                        source: "self".into(),
                        overlap: from,
                    },
                    Step::Append {
                        at: End::End,
                        source: "other".into(),
                        overlap: 0.0,
                    },
                    Step::AddChannels {
                        source: "self".into(),
                    },
                    Step::ScalePeak { peak: to },
                    Step::ScaleIntensity { db: from },
                    Step::Resample {
                        sample_rate: to,
                        precision: 50,
                    },
                    Step::Lengthen {
                        factor: from,
                        floor: 75.0,
                        ceiling: 600.0,
                    },
                    Step::ExtractChannel { channel: 1 },
                    Step::ReduceNoise {
                        from: 0.0,
                        to: 1.0,
                        settings: NoiseSettings {
                            noise: Span { from, to },
                            window_length: to,
                            ..NoiseSettings::default()
                        },
                    },
                ]);
                let sources = Sources::from([("self".to_owned(), copied(&[], 0.0, 1.0))]);
                for step in steps {
                    let opened = Some(Rc::new(sound.clone()));
                    let mut edited = Edited::new(sound.clone());
                    let step = [step];
                    match edited.go_to(&step, &sources, &|_| None, opened.clone()) {
                        Ok(done) => {
                            assert_eq!(done, None);
                            let result = edited.sound();
                            assert!(result.axis.nx > 0, "{step:?}");
                            let finite = result.channels.iter().flatten().all(|x| x.is_finite());
                            assert!(finite, "{step:?}");
                        }
                        Err(e) => assert!(!e.to_string().is_empty()),
                    }
                    assert_eq!(
                        edited.go_to(&[], &sources, &|_| None, opened).unwrap(),
                        None
                    );
                    assert_eq!(edited.sound(), sound, "{step:?}");
                }
            }
        }
    }
    // A copy of itself.
    let source = copied(&[paste(0.0, "a")], 0.0, 1.0);
    let sources = Sources::from([("a".to_owned(), source)]);
    let mut edited = Edited::new(sounds[1].clone());
    let opened = Some(Rc::new(sounds[1].clone()));
    assert!(edited
        .go_to(&[paste(0.0, "a")], &sources, &|_| None, opened)
        .is_err());
}

#[test]
fn another_recording_is_converted_if_asked() {
    let sound = read_wav("stereo_offset");
    let other = Rc::new(read_wav("voice_low"));
    let source = |convert| {
        let origin = Origin::Recording { recording: 3 };
        Sources::from([("a".to_owned(), Source { origin, convert })])
    };
    let step = [Step::Append {
        at: End::End,
        source: "a".into(),
        overlap: 0.0,
    }];
    let recordings = |n: u32| (n == 3).then(|| Rc::clone(&other));
    let mut edited = Edited::new(sound.clone());
    assert!(edited
        .go_to(&step, &source(false), &recordings, None)
        .is_err());
    assert_eq!(
        edited
            .go_to(&step, &source(true), &recordings, None)
            .unwrap(),
        None
    );
    let converted = resample(&other, sound.sample_rate(), 50).unwrap();
    let result = edited.sound();
    assert_eq!(result.axis.nx, sound.axis.nx + converted.axis.nx);
    for channel in &result.channels {
        assert_eq!(channel[sound.axis.nx..], converted.channels[0]);
    }
}
