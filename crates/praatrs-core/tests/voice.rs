//! Pulses, jitter, shimmer and the voice report, starting from Praat's own
//! Pitch and pulses, and from audio alone.
mod common;
mod praat;

use common::{expected, read_wav, recordings, Check};
use praatrs_core::{
    cepstrum::{cpps, CppsSettings, TrendFit},
    manipulation,
    pitch::{self, Pitch, PitchMethod, PitchSettings},
    pulses::{self, Pulses},
    voice::{self, VoiceReport, VoiceSettings},
    Sound,
};

const SETTINGS: [&str; 3] = ["standard", "filtered", "loose"];
/// What `voice::analyse` does: raw cross-correlation with the standard settings.
const RECOMMENDED: &str = "recommended";

fn field(r: &VoiceReport, key: &str) -> Option<f64> {
    match key {
        "median_pitch" => r.median_pitch,
        "mean_pitch" => r.mean_pitch,
        "sd_pitch" => r.sd_pitch,
        "min_pitch" => r.min_pitch,
        "max_pitch" => r.max_pitch,
        "mean_autocorrelation" => r.mean_autocorrelation,
        "mean_nhr" => r.mean_nhr,
        "mean_hnr_db" => r.mean_hnr_db,
        "periods" => Some(r.periods as f64),
        "mean_period" => r.mean_period,
        "sd_period" => r.sd_period,
        "jitter_local" => r.jitter_local,
        "jitter_local_absolute" => r.jitter_local_absolute,
        "jitter_rap" => r.jitter_rap,
        "jitter_ppq5" => r.jitter_ppq5,
        "jitter_ddp" => r.jitter_ddp,
        "shimmer_local" => r.shimmer_local,
        "shimmer_local_db" => r.shimmer_local_db,
        "shimmer_apq3" => r.shimmer_apq3,
        "shimmer_apq5" => r.shimmer_apq5,
        "shimmer_apq11" => r.shimmer_apq11,
        "shimmer_dda" => r.shimmer_dda,
        "h1_minus_h2_points" => r.h1_minus_h2_points,
        "h1_minus_h2_curve" => r.h1_minus_h2_curve,
        "pulses" => Some(r.pulses as f64),
        "voice_breaks" => Some(r.voice_breaks as f64),
        "unvoiced_fraction" => r.unvoiced_fraction,
        _ => panic!("unknown measure {key}"),
    }
}

/// Both undefined, or both defined and equal within the absolute tolerance.
fn absolute(check: &mut Check, ours: Option<f64>, praat: f64, place: impl FnOnce() -> String) {
    if ours.is_none() && praat.is_nan() {
        check.absolute(0.0, 0.0, place);
    } else {
        check.absolute(ours.unwrap_or(f64::NAN), praat, place);
    }
}

/// The settings in `measure_voice.praat`.
fn analyse(sound: &Sound, set: &str) -> Pitch {
    let settings = match set {
        "standard" => PitchSettings::standard(PitchMethod::RawAc),
        "filtered" => PitchSettings::standard(PitchMethod::FilteredAc),
        "loose" => PitchSettings {
            time_step: Some(0.013),
            floor: 60.0,
            ceiling: 300.0,
            max_candidates: 4,
            ..PitchSettings::standard(PitchMethod::RawCc)
        },
        _ => panic!("unknown settings {set}"),
    };
    pitch::analyse(sound, &settings).unwrap()
}

fn compare_pulses(pitch_of: impl Fn(&Sound, &str, &str) -> Pitch) {
    let mut time = Check::new("pulse time (s)", 1e-7);
    for name in recordings() {
        let sound = read_wav(&name);
        for set in SETTINGS {
            let got = pulses::from_sound_and_pitch(&sound, &pitch_of(&sound, &name, set));
            let want = praat::pulses(&format!("voice/{name}.{set}.PointProcess"));
            assert_eq!(got.times.len(), want.times.len(), "{name} {set}");
            for (g, w) in got.times.iter().zip(&want.times) {
                time.absolute(*g, *w, || format!("{name} {set}"));
            }
        }
    }
    Check::finish_all([time]);
}

#[test]
fn pulses_from_praats_pitch() {
    compare_pulses(|_, name, set| praat::pitch(&format!("voice/{name}.{set}.Pitch")));
}

#[test]
fn pulses_from_audio() {
    compare_pulses(|sound, _, set| analyse(sound, set));
}

#[test]
fn voice_quality_from_audio() {
    compare_reports(&[RECOMMENDED], |sound, name, set| {
        let settings = VoiceSettings::default();
        let voice = voice::analyse(sound, &settings).unwrap();
        let (pitch, pulses) = (voice.pitch().clone(), voice.pulses().clone());
        let praat = praat::pulses(&format!("voice/{name}.{set}.PointProcess"));
        assert_eq!(pulses.times.len(), praat.times.len(), "{name}");
        assert_eq!(
            voice.report(sound, 0.1, 0.9),
            voice::report(sound, &pitch, &pulses, 0.1, 0.9, &settings)
        );
        (pitch, pulses)
    });
}

#[test]
fn report_from_praats_pitch_and_pulses() {
    compare_reports(&SETTINGS, |_, name, set| {
        (
            praat::pitch(&format!("voice/{name}.{set}.Pitch")),
            praat::pulses(&format!("voice/{name}.{set}.PointProcess")),
        )
    });
}

#[test]
fn report_from_audio() {
    compare_reports(&SETTINGS, |sound, _, set| {
        let pitch = analyse(sound, set);
        let pulses = pulses::from_sound_and_pitch(sound, &pitch);
        (pitch, pulses)
    });
}

fn compare_reports(sets: &[&str], input: impl Fn(&Sound, &str, &str) -> (Pitch, Pulses)) {
    let mut counts = Check::new("counts and fraction of frames", 0.0);
    let mut pitch_and_periods = Check::new("pitch and period statistics (relative)", 1e-6);
    // An error in the pitches gives the same absolute error in their standard deviation, however
    // small that is.
    let mut pitch_deviation = Check::new("SD of pitch, relative to the pitch", 1e-6);
    let mut perturbation = Check::new("jitter, shimmer, H1-H2 (relative)", 1e-5);
    let mut strength = Check::new("autocorrelation, NHR (relative)", 1e-6);
    let mut hnr = Check::new("mean HNR (dB)", 1e-5);
    // Praat prints this with 6 decimals only.
    let mut broken = Check::new("duration of voice breaks (s)", 0.5e-6 + 1e-12);
    for name in recordings() {
        let sound = read_wav(&name);
        for &set in sets {
            let (pitch, pulses) = input(&sound, &name, set);
            let lines = expected("voice", &format!("{name}.{set}"));
            let s = &lines[0].values;
            let settings = VoiceSettings {
                floor: s[0],
                ceiling: s[1],
                max_period_factor: s[2],
                max_amplitude_factor: s[3],
                silence_threshold: s[4],
                voicing_threshold: s[5],
            };
            let mut range = (0.0, 0.0);
            let mut report = None;
            for line in &lines[1..] {
                let (key, mut want) = (line.key.as_str(), line.values[0]);
                if key == "range" {
                    range = (want, line.values[1]);
                    report = Some(voice::report(
                        &sound, &pitch, &pulses, range.0, range.1, &settings,
                    ));
                    continue;
                }
                let report = report.as_ref().unwrap();
                let place = || format!("{name} {set} {range:?} {key}");
                if key == "pulses" && pulses.times.is_empty() {
                    // Praat's index range for an empty PointProcess is 0..0, which it counts as
                    // one pulse. There are none, and we say so.
                    assert_eq!(want, 1.0);
                    want = 0.0;
                }
                if key == "broken_seconds" {
                    let duration = if range.1 > range.0 {
                        range.1 - range.0
                    } else {
                        sound.axis.xmax
                    };
                    let got = report.voice_break_fraction.map(|f| f * duration);
                    absolute(&mut broken, got, want, place);
                    continue;
                }
                let got = field(report, key);
                match key {
                    "pulses" | "periods" | "voice_breaks" | "unvoiced_fraction" => {
                        absolute(&mut counts, got, want, place)
                    }
                    "sd_pitch" => {
                        let mean = report.mean_pitch.unwrap_or(f64::NAN);
                        let got = got.map(|sd| sd / mean);
                        absolute(&mut pitch_deviation, got, want / mean, place)
                    }
                    "mean_hnr_db" => absolute(&mut hnr, got, want, place),
                    "mean_nhr" | "mean_autocorrelation" => strength.optional(got, want, place),
                    k if k.ends_with("pitch") || k.ends_with("period") => {
                        pitch_and_periods.optional(got, want, place)
                    }
                    _ => perturbation.optional(got, want, place),
                }
            }
        }
    }
    Check::finish_all([
        counts,
        pitch_and_periods,
        pitch_deviation,
        perturbation,
        strength,
        hnr,
        broken,
    ]);
}

/// Run with `cargo test --release --test voice -- --ignored --nocapture`.
#[test]
#[ignore = "prints timings"]
fn speed() {
    let sentence = read_wav("sentence_male");
    let mut samples = sentence.channels[0].repeat(20);
    samples.truncate(60 * 44100);
    let sound = Sound::new(44100.0, vec![samples]);
    let start = std::time::Instant::now();
    let pitch = analyse(&sound, "filtered");
    println!("60 s; pitch {:.0?}", start.elapsed());
    let start = std::time::Instant::now();
    let pulses = pulses::from_sound_and_pitch(&sound, &pitch);
    println!("{} pulses {:.0?}", pulses.times.len(), start.elapsed());
    let start = std::time::Instant::now();
    voice::report(&sound, &pitch, &pulses, 0.0, 0.0, &VoiceSettings::default());
    println!("voice report {:.0?}", start.elapsed());
    let tier = manipulation::pitch_tier(&pitch);
    let mut duration = tier.clone();
    duration.points.truncate(2);
    duration.points[0].value = 1.2;
    duration.points[1].value = 0.9;
    let start = std::time::Instant::now();
    manipulation::resynthesise(&sound, &pulses, &tier, &duration).unwrap();
    println!("resynthesis {:.0?}", start.elapsed());
    for fit in [
        TrendFit::Robust,
        TrendFit::LeastSquares,
        TrendFit::RobustSlow,
        TrendFit::RobustSiegel,
    ] {
        let settings = CppsSettings {
            fit,
            ..CppsSettings::default()
        };
        let start = std::time::Instant::now();
        cpps(&sound, &settings).unwrap();
        println!("CPPS, {fit:?}: {:.1?}", start.elapsed());
    }
}

#[test]
fn odd_input_gives_a_report_without_panicking() {
    let good = read_wav("voice_low");
    let pitch = analyse(&good, "standard");
    let mut broken = good.clone();
    broken.channels[0][20000..20100].fill(f64::NAN);
    broken.channels[0][30000] = f64::INFINITY;
    let three_channels = Sound::new(44100.0, vec![good.channels[0].clone(); 3]);
    let nearly_empty = Sound::new(44100.0, vec![vec![0.1; 2]]);
    let empty = Sound::new(44100.0, vec![vec![]]);
    let odd = VoiceSettings {
        floor: 0.0,
        ceiling: 0.0,
        max_period_factor: f64::NAN,
        max_amplitude_factor: -1.0,
        silence_threshold: f64::NAN,
        voicing_threshold: f64::INFINITY,
    };
    // The pitch need not belong to the sound.
    for sound in [&good, &broken, &three_channels, &nearly_empty, &empty] {
        let pulses = pulses::from_sound_and_pitch(sound, &pitch);
        for settings in [VoiceSettings::default(), odd] {
            for (from, to) in [
                (0.0, 0.0),
                (1.0, 0.5),
                (-5.0, 99.0),
                (7.0, 8.0),
                (f64::NAN, 1.0),
            ] {
                let report = voice::report(sound, &pitch, &pulses, from, to, &settings);
                let _ = report;
            }
        }
    }
}

/// The recordings have no voiced stretch this soft, so the voices are made here, by the formulas in
/// `measure_fading_pulses.praat`.
#[test]
fn pulses_end_where_a_voice_fades() {
    let mut time = Check::new("pulse time (s)", 1e-7);
    for name in ["fading", "rising"] {
        let exponent = |x: f64| -8.0 * if name == "fading" { x } else { 1.0 - x };
        let sample = |i: usize| {
            let x = (i as f64 + 0.5) / 16000.0;
            let phase = std::f64::consts::TAU * 120.0 * x;
            let harmonics = 0.5 * (2.0 * phase + 1.0).sin() + 0.3 * (3.0 * phase + 2.0).sin();
            exponent(x).exp() * (phase.sin() + harmonics)
        };
        let sound = Sound::new(16000.0, vec![(0..16000).map(sample).collect()]);
        let pitch = praat::pitch(&format!("fading_pulses/{name}.Pitch"));
        let praat = praat::pulses(&format!("fading_pulses/{name}.PointProcess"));
        let ours = pulses::from_sound_and_pitch(&sound, &pitch);
        assert_eq!(ours.times.len(), praat.times.len(), "{name}");
        for (o, p) in ours.times.iter().zip(&praat.times) {
            time.absolute(*o, *p, || name.into());
        }
    }
    Check::finish_all([time]);
}
