//! Resynthesis and simplification of the pitch contour, starting from Praat's own pulses and
//! pitch points, and from audio alone.
mod common;
mod praat;

use common::{expected, read_wav, recordings, Check};
use praatrs_core::{
    manipulation,
    pitch::{self, PitchMethod, PitchSettings},
    pulses::{self, Pulses},
    tier::{Tier, TierPoint},
    Sound,
};

const SETTINGS: [&str; 3] = ["standard", "low", "high"];

fn tier(sound: &Sound, points: &[(f64, f64)]) -> Tier {
    let duration = sound.axis.xmax;
    Tier {
        xmin: 0.0,
        xmax: duration,
        points: points
            .iter()
            .map(|&(part, value)| TierPoint {
                time: part * duration,
                value,
            })
            .collect(),
    }
}

#[test]
fn resynthesis_from_praats_pulses() {
    compare_resynthesis(|_, file, _| {
        (
            praat::pulses(&format!("{file}.PointProcess")),
            praat::tier(&format!("{file}.PitchTier")),
        )
    });
}

/// Praat's "To Manipulation..." analyses the pitch by raw autocorrelation with standard settings.
#[test]
fn resynthesis_from_audio() {
    let mut time = Check::new("pulse time (s)", 1e-7);
    let mut frequency = Check::new("pitch points (relative)", 1e-6);
    compare_resynthesis(|sound, file, settings| {
        let source = manipulation::source(sound);
        let settings = PitchSettings {
            time_step: Some(settings[0]),
            floor: settings[1],
            ceiling: settings[2],
            ..PitchSettings::standard(PitchMethod::RawAc)
        };
        let pitch = pitch::analyse(&source, &settings).unwrap();
        let pulses = pulses::from_sound_and_pitch(&source, &pitch);
        let tier = manipulation::pitch_tier(&pitch);
        let praats_pulses = praat::pulses(&format!("{file}.PointProcess"));
        let praats_tier = praat::tier(&format!("{file}.PitchTier"));
        assert_eq!(pulses.times.len(), praats_pulses.times.len(), "{file}");
        assert_eq!(tier.points.len(), praats_tier.points.len(), "{file}");
        let place = || file.to_owned();
        for (ours, praat) in pulses.times.iter().zip(&praats_pulses.times) {
            time.absolute(*ours, *praat, place);
        }
        for (ours, praat) in tier.points.iter().zip(&praats_tier.points) {
            time.absolute(ours.time, praat.time, place);
            frequency.relative(ours.value, praat.value, place);
        }
        (pulses, tier)
    });
    Check::finish_all([time, frequency]);
}

/// `analyse` gets the sound, the path of Praat's files without extension, and the settings.
fn compare_resynthesis(mut analyse: impl FnMut(&Sound, &str, &[f64]) -> (Pulses, Tier)) {
    let mut size = Check::new("number of samples", 0.0);
    let mut end = Check::new("end time (s)", 1e-9);
    let mut sample = Check::new("samples", 1e-6);
    // A block has up to 11,000 samples, so its mean agrees much better than one sample need do.
    let mut mean = Check::new("mean of a block", 1e-9);
    let mut power = Check::new("mean square of a block", 1e-9);
    for name in recordings() {
        let sound = read_wav(&name);
        for set in SETTINGS {
            let lines = expected("manipulation", &format!("{name}.{set}"));
            let file = format!("manipulation/{name}.{set}");
            let (pulses, original) = analyse(&sound, &file, &lines[0].values);
            let mut duration = tier(&sound, &[]);
            let mut result = Vec::new();
            let mut label = String::new();
            for line in &lines[1..] {
                let place = || format!("{name} {set} {label} {:?}", line.values);
                match line.key.as_str() {
                    "duration" => {
                        let v = &line.values;
                        duration = tier(&sound, &[(v[0], v[1]), (v[2], v[3])]);
                        if v[0] == v[2] {
                            duration.points.truncate(1);
                        }
                    }
                    "block" => {
                        let (from, to) = (line.index(0), line.index(1));
                        let block: &[f64] = result.get(from..to).unwrap_or_default();
                        let n = (to - from) as f64;
                        let sum: f64 = block.iter().sum();
                        let squares: f64 = block.iter().map(|x| x * x).sum();
                        mean.absolute(sum / n, line.values[2] / n, place);
                        power.absolute(squares / n, line.values[3] / n, place);
                    }
                    "sample" => {
                        let ours = result.get(line.index(0)).copied().unwrap_or(f64::NAN);
                        sample.absolute(ours, line.values[1], place);
                    }
                    key => {
                        label = key.strip_prefix("result ").unwrap().to_string();
                        let scale = |factor: f64| {
                            let mut t = original.clone();
                            t.points.iter_mut().for_each(|p| p.value *= factor);
                            t
                        };
                        let pitch = match label.as_str() {
                            "same" | "stretched" | "compressed" => original.clone(),
                            "raised" => scale(1.5),
                            "lowered" => scale(0.6),
                            "varying" => scale(1.2),
                            "contour" | "contour_unchanged_duration" => tier(
                                &sound,
                                &[(0.1, 120.0), (0.45, 310.0), (0.5, 90.0), (0.9, 200.0)],
                            ),
                            _ => panic!("unknown case {label}"),
                        };
                        let ours = manipulation::resynthesise_with_seed(
                            &sound, &pulses, &pitch, &duration, 1,
                        )
                        .unwrap();
                        let place = || format!("{name} {set} {label}");
                        assert_eq!((ours.channels.len(), line.values[0]), (1, 1.0));
                        size.absolute(ours.axis.nx as f64, line.values[1], place);
                        end.absolute(ours.axis.xmax, line.values[2], place);
                        result = ours.channels.into_iter().next().unwrap();
                    }
                }
            }
        }
    }
    Check::finish_all([size, end, sample, mean, power]);
}

#[test]
fn simplified_contours() {
    let mut value = Check::new("remaining pitch points", 0.0);
    for name in recordings() {
        for set in SETTINGS {
            let file = |part: &str| format!("manipulation/{name}.{set}{part}.PitchTier");
            for resolution in [0.5, 2.0, 6.0] {
                let mut ours = praat::tier(&file(""));
                manipulation::stylise(&mut ours, resolution);
                let praat = praat::tier(&file(&format!(".stylised{resolution}")));
                let place = || format!("{name} {set} {resolution}");
                assert_eq!(ours.points.len(), praat.points.len(), "{}", place());
                value.absolute(0.0, 0.0, place);
                for (o, p) in ours.points.iter().zip(&praat.points) {
                    value.absolute(o.time, p.time, place);
                    value.absolute(o.value, p.value, place);
                }
            }
        }
    }
    Check::finish_all([value]);
}
