//! Pauses and speech as intervals.
mod common;

use common::{expected, read_wav, recordings, Check, Line};
use parla_core::{pauses::*, textgrid::Interval, Sound};

/// The tiers that Praat made, or `None` if it refused.
fn tiers(sound: &Sound, line: &Line) -> Option<Vec<Vec<Interval>>> {
    let step = |t: f64| (t != 0.0).then_some(t);
    match (line.key.as_str(), line.values.as_slice()) {
        (key, &[pitch_floor, time_step, threshold, shortest_silence, shortest_sounding]) => {
            let settings = SilenceSettings {
                pitch_floor,
                time_step: step(time_step),
                threshold,
                shortest_silence,
                shortest_sounding,
                band_filter: key == "silences",
                ..Default::default()
            };
            Some(vec![silences(sound, &settings).ok()?.intervals])
        }
        ("speech", &[time_step, long, short, from, to, flatness, silence, non_speech, speech]) => {
            let settings = SpeechActivitySettings {
                time_step: step(time_step),
                long_term_window: long,
                short_term_window: short,
                min_frequency: from,
                max_frequency: to,
                flatness_threshold: flatness,
                silence_threshold: silence,
                shortest_non_speech: non_speech,
                shortest_speech: speech,
                ..Default::default()
            };
            let result = speech_activity(sound, &settings).ok()?;
            Some(match result.silences {
                Some(silences) => vec![result.both.intervals, silences, result.activity],
                None => {
                    assert_eq!(result.both.intervals, result.activity);
                    vec![result.activity]
                }
            })
        }
        _ => panic!("{} {:?}", line.key, line.values),
    }
}

#[test]
fn intervals_of_silence_and_speech() {
    let mut time = Check::new("boundaries (s)", 1e-9);
    let mut count = Check::new("intervals", 0.0);
    let mut cases = 0;
    for name in recordings() {
        let sound = read_wav(&name);
        let lines = expected("pauses", &name);
        let mut rest = &lines[..];
        while let [settings, after @ ..] = rest {
            let is_result = |l: &Line| l.key.starts_with("interval ") || l.key == "refused";
            let end = after
                .iter()
                .position(|l| !is_result(l))
                .unwrap_or(after.len());
            let (results, next) = after.split_at(end);
            rest = next;
            cases += 1;
            let place = || format!("{name} {} {:?}", settings.key, settings.values);
            let Some(ours) = tiers(&sound, settings) else {
                assert_eq!(results[0].key, "refused", "{}", place());
                continue;
            };
            assert_ne!(results[0].key, "refused", "{}", place());
            let all: usize = ours.iter().map(Vec::len).sum();
            count.absolute(all as f64, results.len() as f64, place);
            let ours = ours.iter().enumerate();
            let ours = ours.flat_map(|(t, tier)| tier.iter().map(move |i| (t, i)));
            for ((tier, ours), praat) in ours.zip(results) {
                assert_eq!(praat.key, format!("interval {}", ours.text), "{}", place());
                assert_eq!(praat.values[0], tier as f64 + 1.0, "{}", place());
                time.absolute(ours.start, praat.values[1], place);
                time.absolute(ours.end, praat.values[2], place);
            }
        }
    }
    assert!(cases > 300);
    Check::finish_all([count, time]);
}

#[test]
fn defaults_are_praats() {
    let lines = expected("pauses", "short");
    let first = |key: &str| lines.iter().find(|l| l.key == key).unwrap().values.clone();
    let s = SilenceSettings::default();
    assert_eq!(
        first("silences"),
        [
            s.pitch_floor,
            0.0,
            s.threshold,
            s.shortest_silence,
            s.shortest_sounding
        ]
    );
    let s = SpeechActivitySettings::default();
    let windows = [
        s.long_term_window,
        s.short_term_window,
        s.min_frequency,
        s.max_frequency,
    ];
    let thresholds = [
        s.flatness_threshold,
        s.silence_threshold,
        s.shortest_non_speech,
        s.shortest_speech,
    ];
    assert_eq!(
        first("speech"),
        [&[0.0], &windows[..], &thresholds[..]].concat()
    );
}

#[test]
fn odd_settings_give_whole_tiers_or_errors() {
    let odd = [
        0.0,
        -1.0,
        1e-300,
        0.05,
        30.0,
        1e300,
        f64::NAN,
        f64::INFINITY,
    ];
    let check = |sound: &Sound, intervals: &[Interval]| {
        assert_eq!(intervals[0].start, sound.axis.xmin);
        assert_eq!(intervals.last().unwrap().end, sound.axis.xmax);
        assert!(intervals
            .windows(2)
            .all(|w| w[0].end == w[1].start && w[0].start < w[0].end));
    };
    let noise = read_wav("noise_burst").part(0.0, 0.3).unwrap();
    for sound in [
        noise,
        Sound::new(8000.0, vec![Vec::new()]),
        Sound::new(100.0, vec![vec![0.0; 50]; 2]),
    ] {
        for a in odd {
            for b in odd {
                let s = SilenceSettings::default;
                for settings in [
                    SilenceSettings {
                        pitch_floor: a,
                        time_step: Some(b),
                        ..s()
                    },
                    SilenceSettings {
                        threshold: -a,
                        shortest_silence: b,
                        ..s()
                    },
                    SilenceSettings {
                        threshold: -5.0,
                        shortest_silence: a,
                        shortest_sounding: b,
                        ..s()
                    },
                    SilenceSettings {
                        threshold: -5.0,
                        shortest_sounding: a,
                        sounding_label: "silent".into(),
                        ..s()
                    },
                ] {
                    if let Ok(p) = silences(&sound, &settings) {
                        check(&sound, &p.intervals);
                    }
                }
                let s = SpeechActivitySettings::default;
                for settings in [
                    SpeechActivitySettings {
                        time_step: Some(a.max(1e-3)),
                        long_term_window: b,
                        ..s()
                    },
                    SpeechActivitySettings {
                        short_term_window: a,
                        flatness_threshold: b,
                        ..s()
                    },
                    SpeechActivitySettings {
                        min_frequency: a,
                        max_frequency: b,
                        ..s()
                    },
                    SpeechActivitySettings {
                        silence_threshold: -a,
                        shortest_speech: b,
                        ..s()
                    },
                    SpeechActivitySettings {
                        shortest_non_speech: a,
                        non_speech_label: "Speech".into(),
                        ..s()
                    },
                ] {
                    if let Ok(p) = speech_activity(&sound, &settings) {
                        check(&sound, &p.both.intervals);
                    }
                }
            }
        }
    }
}
