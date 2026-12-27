//! `Analyses::measure`: from a recording to every number in the measurements panel, compared with
//! Praat's analyses and queries (parity/scripts/measure_analyses.praat).
mod common;
use common::{expected, read_wav, recordings, Arbitrary, Check, Line};
use praatrs_core::{
    analyses::{compute, Analyses, Measurements, PitchDefaults, Request, Settings},
    cepstrum,
    formant::FormantSettings,
    harmonicity::HarmonicitySettings,
    intensity::IntensitySettings,
    manipulation,
    pitch::{self, PitchMethod, PitchSettings},
    pulses,
    tier::Tier,
    Sound,
};

/// As in the Praat script.
fn settings(set: usize) -> Settings {
    let pitch = Settings::<PitchDefaults>::default().pitch;
    let standard = <Settings>::default();
    match set {
        1 => standard,
        2 => Settings {
            pitch: PitchSettings {
                time_step: Some(0.01),
                ceiling: 500.0,
                ..pitch.raw_ac
            },
            formant: FormantSettings {
                time_step: Some(0.01),
                max_formants: 4.5,
                ceiling: 5000.0,
                window_length: 0.03,
                pre_emphasis_from: 60.0,
                tracking: None,
            },
            intensity: IntensitySettings {
                floor: 75.0,
                time_step: Some(0.01),
                subtract_mean: true,
            },
            harmonicity: HarmonicitySettings {
                cross_correlation: false,
                periods_per_window: 4.5,
                ..standard.harmonicity
            },
            ..standard
        },
        _ => Settings {
            pitch: PitchSettings {
                floor: 100.0,
                max_candidates: 8,
                very_accurate: true,
                silence_threshold: 0.05,
                voicing_threshold: 0.4,
                octave_cost: 0.02,
                octave_jump_cost: 0.3,
                voiced_unvoiced_cost: 0.2,
                ..pitch.raw_cc
            },
            formant: FormantSettings {
                time_step: Some(0.005),
                max_formants: 3.0,
                ceiling: 3500.0,
                window_length: 0.02,
                pre_emphasis_from: 100.0,
                tracking: None,
            },
            intensity: IntensitySettings {
                floor: 150.0,
                time_step: Some(0.004),
                subtract_mean: false,
            },
            harmonicity: HarmonicitySettings {
                time_step: 0.007,
                floor: 120.0,
                silence_threshold: 0.05,
                ..standard.harmonicity
            },
            ..standard
        },
    }
}

struct Checks {
    pitch: Check,
    pitch_sd: Check,
    formant: Check,
    bandwidth: Check,
    intensity: Check,
    harmonicity: Check,
    voice: Check,
}

impl Checks {
    fn compare(&mut self, m: &Measurements, lines: &[Line], place: &str, formants: bool) {
        let units = [m.pitch.hertz, m.pitch.mel, m.pitch.semitones, m.pitch.erb];
        let (mut unit, mut formant) = (units.iter(), m.formants.iter());
        for line in lines {
            if !formants && line.key.starts_with("formant") {
                continue;
            }
            let at = || format!("{place}, {} {:?}", line.key, line.values);
            let (check, ours) = match line.key.as_str() {
                "pitch" => {
                    let s = unit.next().unwrap();
                    let all = [s.mean, s.median, s.standard_deviation, s.minimum, s.maximum];
                    (&mut self.pitch, all.to_vec())
                }
                "pitch_at" => (&mut self.pitch, units.iter().map(|s| s.mean).collect()),
                "formant" | "formant_at" => {
                    let f = formant.next().unwrap();
                    let bandwidth = *line.values.last().unwrap();
                    self.bandwidth.optional(f.bandwidth, bandwidth, at);
                    let all = [f.frequency, f.median, f.standard_deviation];
                    (&mut self.formant, all[..line.values.len() - 1].to_vec())
                }
                "intensity" => {
                    let i = m.intensity;
                    (&mut self.intensity, vec![i.mean, i.minimum, i.maximum])
                }
                "intensity_at" => (&mut self.intensity, vec![m.intensity.mean]),
                "harmonicity" | "harmonicity_at" => (&mut self.harmonicity, vec![m.harmonicity]),
                "voice" => {
                    let v = m.voice.as_ref().unwrap();
                    (&mut self.voice, vec![v.jitter_local, v.shimmer_local])
                }
                other => panic!("{other}"),
            };
            for (i, (ours, &praat)) in ours.into_iter().zip(&line.values).enumerate() {
                if let ("pitch", 2, Some(sd)) = (line.key.as_str(), i, ours) {
                    // An error in the pitches gives the same absolute error in their standard
                    // deviation, so the tolerance is relative to the pitch, as in tests/pitch.rs.
                    let mean = line.values[0].abs();
                    self.pitch_sd.absolute(sd / mean, praat / mean, at);
                    continue;
                }
                if (line.key.as_str(), i) == ("formant", 2) {
                    check.deviation(ours, praat, line.values[0], at);
                    continue;
                }
                match (ours, line.key.as_str()) {
                    // These tolerances are in dB.
                    (
                        Some(ours),
                        "intensity" | "intensity_at" | "harmonicity" | "harmonicity_at",
                    ) => check.absolute(ours, praat, at),
                    _ => check.optional(ours, praat, at),
                }
            }
        }
    }
}

#[test]
fn every_measurement_agrees_with_praat() {
    let mut checks = Checks {
        pitch: Check::new("pitch statistics", 1e-6),
        pitch_sd: Check::new("standard deviation of pitch, relative to the mean", 1e-6),
        formant: Check::new("formant statistics", 1e-6),
        bandwidth: Check::new("median bandwidth", 1e-5),
        intensity: Check::new("intensity", 1e-6),
        harmonicity: Check::new("harmonicity", 1e-5),
        voice: Check::new("jitter and shimmer", 1e-5),
    };
    let mut arbitrary = Arbitrary::new("analyses", 1);
    for name in recordings() {
        arbitrary.open(&name);
        let mut analyses = Analyses::new(read_wav(&name));
        let lines = expected("analyses", &name);
        for set in lines.split(|l| l.key == "set").skip(1).zip(1..) {
            let (lines, set) = set;
            let settings = settings(set);
            if lines[0].key == "refused" {
                let p = analyses.measure(&settings, 0.0, 1.0).problems;
                let any = p.pitch.or(p.formants).or(p.intensity).or(p.harmonicity);
                assert!(any.is_some(), "{name}, set {set}");
                continue;
            }
            let starts: Vec<usize> = (0..lines.len())
                .filter(|&i| matches!(lines[i].key.as_str(), "range" | "at"))
                .collect();
            for (k, &start) in starts.iter().enumerate() {
                let end = starts.get(k + 1).copied().unwrap_or(lines.len());
                let (from, to) = (lines[start].values[0], *lines[start].values.last().unwrap());
                let m = analyses.measure(&settings, from, to);
                let place = format!("{name}, set {set}, {from} to {to}");
                let axis = analyses.formants(&settings.formant).unwrap().axis;
                let end_of_range = if to > from { to } else { from.next_up() };
                let formants = !arbitrary.range(set, &axis, from, end_of_range);
                checks.compare(&m, &lines[start + 1..end], &place, formants);
            }
        }
    }
    let Checks {
        pitch,
        pitch_sd,
        formant,
        bandwidth,
        intensity,
        harmonicity,
        voice,
    } = checks;
    Check::finish_all([
        pitch,
        pitch_sd,
        formant,
        bandwidth,
        intensity,
        harmonicity,
        voice,
    ]);
}

#[test]
fn a_range_reads_the_analysis_of_the_whole_recording() {
    let mut analyses = Analyses::new(read_wav("sentence_female"));
    let s = <Settings>::default();
    let whole = analyses.pitch(&s.pitch).unwrap();
    let m = analyses.measure(&s, 0.2, 0.9);
    assert_eq!(
        m.pitch.hertz.mean,
        whole.mean(0.2, 0.9, praatrs_core::pitch::PitchUnit::Hertz)
    );
    assert!(
        std::rc::Rc::ptr_eq(&whole, &analyses.pitch(&s.pitch).unwrap()),
        "analysed once"
    );
    let part = analyses.sound().part(0.2, 0.9).unwrap();
    assert_eq!(m.cpps, cepstrum::cpps(&part, &s.cpps).ok());
}

#[test]
fn resynthesis_starts_from_praats_manipulation() {
    let raw = PitchSettings::standard(PitchMethod::RawAc);
    let sound = read_wav("stereo_offset");
    let source = manipulation::source(&sound);
    let pitch = pitch::analyse(&source, &raw).unwrap();
    let pulses = pulses::from_sound_and_pitch(&source, &pitch);
    let tier = manipulation::pitch_tier(&pitch);
    let none = Tier {
        points: Vec::new(),
        ..tier.clone()
    };
    let expected = manipulation::resynthesise(&sound, &pulses, &tier, &none).unwrap();
    let mut analyses = Analyses::new(sound);
    for settings in [raw, PitchSettings::standard(PitchMethod::FilteredAc)] {
        assert_eq!(analyses.pitch_tier(&settings).unwrap(), tier);
        assert_eq!(
            analyses.resynthesise(&settings, &tier, &none).unwrap(),
            expected
        );
    }
}

/// However the frames are divided, the results are those of the whole analyses.
#[test]
fn tasks_give_the_same_results() {
    let s = <Settings>::default();
    let end = read_wav("sentence_female").axis.xmax;
    let requests = [
        Request::Pitch(s.pitch),
        Request::Formants(s.formant),
        Request::Intensity(s.intensity),
        Request::Harmonicity(s.harmonicity),
        Request::Voice(s.voice),
        Request::Cpps(s.cpps, 0.0, end),
        Request::Manipulation(s.pitch),
    ];
    let mut whole = Analyses::new(read_wav("sentence_female"));
    let expected = whole.measure(&s, 0.0, end);
    for (longest, resample_elsewhere) in [(1, true), (7, false), (1000, true)] {
        let mut analyses = Analyses::new(read_wav("sentence_female"));
        for request in &requests {
            let mut next = analyses.start(request, resample_elsewhere).unwrap();
            while let Some(task) = next {
                let n = task.frames();
                let parts: Vec<Vec<f64>> = (0..n)
                    .step_by(longest)
                    .map(|a| task.job(&analyses, a..n.min(a + longest)).unwrap())
                    .map(|job| compute(task.kind(), &job).unwrap())
                    .collect();
                next = analyses.finish(task, &parts).unwrap();
            }
            assert!(
                analyses.start(request, true).unwrap().is_none(),
                "remembered"
            );
        }
        let quick = analyses.measure_quickly(&s, 0.0, end);
        assert!(quick.pending.is_empty());
        assert_eq!(quick, expected, "ranges of {longest}");
        assert_eq!(
            analyses.pitch_tier(&s.pitch).unwrap(),
            whole.pitch_tier(&s.pitch).unwrap()
        );
    }
}

#[test]
fn an_empty_range_has_no_voice_report() {
    let s = <Settings>::default();
    let mut analyses = Analyses::new(read_wav("voice_low"));
    assert!(analyses.voice(&s.voice, 0.5, 0.5).is_err());
    assert!(analyses.measure(&s, 0.5, 0.5).voice.is_none());
}

#[test]
fn odd_requests_have_answers() {
    let s = <Settings>::default();
    for sound in [
        Sound::new(16000.0, vec![vec![0.0; 1]]),
        Sound::new(16000.0, vec![vec![0.0; 20000]; 2]),
        read_wav("short"),
    ] {
        let mut analyses = Analyses::new(sound);
        for (from, to) in [
            (0.0, 9.0),
            (0.5, 0.5),
            (0.9, 0.1),
            (-5.0, -4.0),
            (0.01, 0.010001),
        ] {
            let m = analyses.measure(&s, from, to);
            assert!(m.from <= m.to);
        }
    }
}
