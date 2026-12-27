//! `Analyses::measure`: from a recording to every number in the measurements panel, compared with
//! Praat's analyses and queries (parity/scripts/measure_analyses.praat).
mod common;
use common::{expected, read_wav, recordings, Check, Line};
use parla_core::{
    analyses::{compute, Analyses, Edits, Measurements, PitchDefaults, Request, Settings},
    cepstrum,
    formant::{self, AutomaticCeiling, CeilingChoice, FormantMethod, FormantSettings},
    harmonicity::HarmonicitySettings,
    intensity::IntensitySettings,
    manipulation,
    pitch::{self, Move, PitchChange, PitchEdits, PitchMethod, PitchSettings, PitchUnit, Step},
    pulses::{self, PulseChange, PulseEdits},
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
                ..Default::default()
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
                ..Default::default()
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
    fn compare(&mut self, m: &Measurements, lines: &[Line], place: &str) {
        let units = [m.pitch.hertz, m.pitch.mel, m.pitch.semitones, m.pitch.erb];
        let (mut unit, mut formant) = (units.iter(), m.formants.iter());
        for line in lines {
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
    for name in recordings() {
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
                checks.compare(&m, &lines[start + 1..end], &place);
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
        whole.mean(0.2, 0.9, parla_core::pitch::PitchUnit::Hertz)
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
        assert_eq!(analyses.pitch_tier(&settings, None).unwrap(), tier);
        assert_eq!(
            analyses
                .resynthesise(&settings, None, &tier, &none)
                .unwrap(),
            expected
        );
    }
}

fn automatic(choices: Vec<CeilingChoice>) -> FormantSettings {
    FormantSettings {
        automatic_ceiling: Some(AutomaticCeiling {
            choices,
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn what_a_person_chooses_needs_no_new_analysis() {
    let mut analyses = Analyses::new(read_wav("sentence_female"));
    let found = automatic(vec![]);
    let request = Request::Formants(found.clone());
    assert_eq!(carry_out(&mut analyses, &request, true, 500), 3);
    let before = analyses.ceiling_in_frames(&found).unwrap().unwrap();
    assert!(before.iter().any(|&c| c != before[0]), "there is a choice");

    let chosen = automatic(vec![CeilingChoice {
        from: 0.5,
        to: 1.0,
        candidate: 8,
    }]);
    let request = Request::Formants(chosen.clone());
    assert!(analyses.start(&request, true).unwrap().is_none());
    let formants = analyses.formants(&chosen).unwrap();
    assert_eq!(
        *formants,
        formant::analyse(analyses.sound(), &chosen).unwrap()
    );
    let after = analyses.ceiling_in_frames(&chosen).unwrap().unwrap();
    for (i, (before, after)) in before.iter().zip(&after).enumerate() {
        let inside = (0.5..1.0).contains(&formants.axis.x(i));
        let expected = if inside {
            5500.0 * f64::exp(0.2)
        } else {
            *before
        };
        assert_eq!(*after, expected, "frame {i}");
    }

    // Another path finder takes the same formants.
    let mut other = found.clone();
    let ceiling = other.automatic_ceiling.as_mut().unwrap();
    ceiling.finder.as_mut().unwrap().q_weight = 0.3;
    let request = Request::Formants(other.clone());
    assert_eq!(carry_out(&mut analyses, &request, true, 500), 1);

    let stresses = analyses.ceiling_stresses(&chosen, 0.6, 0.9).unwrap();
    assert_eq!((stresses.ceilings.len(), stresses.current), (9, 8));
    // It is the middle of the range that counts.
    assert_ne!(
        before[formants.axis.nearest_index(0.3) as usize],
        after[formants.axis.nearest_index(0.7) as usize]
    );
    assert_eq!(
        analyses
            .ceiling_stresses(&chosen, 0.3, 1.0)
            .unwrap()
            .current,
        8
    );
    let least = stresses
        .stresses
        .iter()
        .flatten()
        .copied()
        .fold(f64::MAX, f64::min);
    assert_eq!(stresses.stresses[stresses.best.unwrap()], Some(least));
    // Those around a fixed ceiling are the same.
    let fixed = analyses
        .ceiling_stresses(&Default::default(), 0.6, 0.9)
        .unwrap();
    assert_eq!(fixed.stresses, stresses.stresses);
    assert_eq!(fixed.current, 4);
    let request = Request::Ceilings(Default::default());
    assert!(analyses.start(&request, true).unwrap().is_none());
}

/// Without a path finder, a person corrects an analysis with a fixed ceiling: nothing else changes.
#[test]
fn a_chosen_ceiling_changes_only_its_range() {
    let sound = read_wav("sentence_female");
    let fixed = |ceiling| FormantSettings {
        ceiling,
        method: FormantMethod::SplitLevinson,
        ..Default::default()
    };
    let choice = |from, to, candidate| CeilingChoice {
        from,
        to,
        candidate,
    };
    // The second overlaps the first, and the last takes part of it back.
    let choices = vec![
        choice(0.5, 1.0, 8),
        choice(0.9, 1.2, 1),
        choice(0.6, 0.7, 4),
    ];
    let settings = FormantSettings {
        automatic_ceiling: Some(AutomaticCeiling {
            finder: None,
            choices: choices.clone(),
            ..Default::default()
        }),
        ..fixed(5500.0)
    };
    let mut analyses = Analyses::new(sound.clone());
    let request = Request::Formants(settings.clone());
    // Each of the three is resampled first.
    assert_eq!(carry_out(&mut analyses, &request, true, 100), 6);
    assert!(analyses.start(&request, true).unwrap().is_none());
    let formant = analyses.formants(&settings).unwrap();
    assert_eq!(*formant, formant::analyse(&sound, &settings).unwrap());

    let candidates = [1, 4, 8].map(|k| (k, 5500.0 * (0.05 * (k as f64 - 4.0)).exp()));
    let analysis = |(k, ceiling)| {
        (
            k,
            ceiling,
            formant::analyse(&sound, &fixed(ceiling)).unwrap(),
        )
    };
    let of_ceiling = candidates.map(analysis);
    assert_eq!(formant.axis, of_ceiling[1].2.axis);
    let ceilings = analyses.ceiling_in_frames(&settings).unwrap().unwrap();
    assert_eq!(ceilings.len(), formant.frames.len());
    let mut counts = [0; 3];
    for (i, frame) in formant.frames.iter().enumerate() {
        let t = formant.axis.x(i);
        let inside = choices.iter().rev().find(|c| c.from <= t && t < c.to);
        let k = inside.map_or(4, |c| c.candidate);
        let which = of_ceiling.iter().position(|c| c.0 == k).unwrap();
        counts[which] += 1;
        assert_eq!(*frame, of_ceiling[which].2.frames[i], "frame {i}");
        assert!((ceilings[i] / of_ceiling[which].1 - 1.0).abs() < 1e-12);
    }
    assert!(counts.iter().all(|&n| n > 10));

    let mut wrong = settings;
    wrong.automatic_ceiling.as_mut().unwrap().choices[0].candidate = 9;
    assert!(analyses
        .start(&Request::Formants(wrong.clone()), true)
        .is_err());
    assert!(analyses.formants(&wrong).is_err());
}

/// Of a long recording, some of the ceilings at a time.
#[test]
fn long_recordings_with_an_automatic_ceiling() {
    let mut x = 1u32;
    let mut noise = || {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(x >> 8) / f64::from(1 << 24) - 0.5
    };
    let samples: Vec<f64> = (0..170 * 14_000).map(|_| noise()).collect();
    let mut settings = automatic(vec![]);
    settings.time_step = Some(0.1);
    let ceiling = settings.automatic_ceiling.as_mut().unwrap();
    ceiling.finder.as_mut().unwrap().window_length = 0.5;
    let expected = formant::analyse(&Sound::new(14_000.0, vec![samples.clone()]), &settings);
    for elsewhere in [true, false] {
        let mut analyses = Analyses::new(Sound::new(14_000.0, vec![samples.clone()]));
        let request = Request::Formants(settings.clone());
        let stages = carry_out(&mut analyses, &request, elsewhere, 1000);
        assert_eq!(stages, if elsewhere { 5 } else { 3 });
        assert_eq!(
            analyses.formants(&settings).unwrap().as_ref(),
            expected.as_ref().unwrap()
        );
    }
}

/// Returns the number of stages.
fn carry_out(
    analyses: &mut Analyses,
    request: &Request,
    resample_elsewhere: bool,
    longest: usize,
) -> usize {
    let mut stages = 0;
    let mut next = analyses.start(request, resample_elsewhere).unwrap();
    while let Some(task) = next {
        stages += 1;
        let n = task.frames();
        let parts: Vec<Vec<f64>> = (0..n)
            .step_by(longest)
            .map(|a| task.job(analyses, a..n.min(a + longest)).unwrap())
            .map(|job| compute(task.kind(), &job).unwrap())
            .collect();
        next = analyses.finish(task, &parts).unwrap();
    }
    stages
}

/// However the frames are divided, the results are those of the whole analyses.
#[test]
fn tasks_give_the_same_results() {
    let s = <Settings>::default();
    let automatic = automatic(vec![]);
    let end = read_wav("sentence_female").axis.xmax;
    let requests = [
        Request::Pitch(s.pitch),
        Request::Formants(s.formant.clone()),
        Request::Intensity(s.intensity),
        Request::Harmonicity(s.harmonicity),
        Request::Voice(s.voice),
        Request::Cpps(s.cpps, 0.0, end),
        Request::Lpc(Default::default()),
        Request::Manipulation(s.pitch),
        Request::Formants(automatic.clone()),
    ];
    let mut whole = Analyses::new(read_wav("sentence_female"));
    let expected = whole.measure(&s, 0.0, end);
    for (longest, resample_elsewhere) in [(1, true), (7, false), (1000, true)] {
        let mut analyses = Analyses::new(read_wav("sentence_female"));
        for request in &requests {
            carry_out(&mut analyses, request, resample_elsewhere, longest);
            assert!(
                analyses.start(request, true).unwrap().is_none(),
                "remembered"
            );
        }
        assert_eq!(
            analyses.lpc(&Default::default()),
            whole.lpc(&Default::default())
        );
        assert_eq!(analyses.formants(&automatic), whole.formants(&automatic));
        let quick = analyses.measure_quickly(&s, &Default::default(), 0.0, end);
        assert!(quick.pending.is_empty());
        assert_eq!(quick, expected, "ranges of {longest}");
        assert_eq!(
            analyses.pitch_tier(&s.pitch, None).unwrap(),
            whole.pitch_tier(&s.pitch, None).unwrap()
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

#[test]
fn everything_uses_what_a_person_corrected() {
    let sound = read_wav("sentence_female");
    let (from, to) = (0.4, 1.9);
    let mut analyses = Analyses::new(sound.clone());
    let s = Settings::default();
    let measured = analyses.pitch(&s.pitch).unwrap();
    let change = PitchChange::Move {
        by: Move::Unvoice,
        from: 0.5,
        to: 1.2,
    };
    let changed = measured.change(&PitchEdits::default(), change, s.pitch.octave_cost);
    let mut pitch_edits = changed.unwrap().edits;
    pitch_edits.steps.push(Step::Smooth { bandwidth: 10.0 });
    let edited = measured.edited(&pitch_edits).unwrap().0;
    let voice = analyses.voice_analysis(&s.voice).unwrap();
    let change = PulseChange::Remove { from: 1.0, to: 1.1 };
    let changed = voice.pulses().change(&PulseEdits::default(), change);
    let pulse_edits = changed.unwrap().edits;
    let edits = Edits {
        pitch_edits: Some(pitch_edits.clone()),
        pulse_edits: Some(pulse_edits.clone()),
    };

    let before = analyses.measure(&s, from, to);
    let after = analyses.measure_with(&s, &edits, from, to);
    let hertz = PitchUnit::Hertz;
    assert_eq!(
        after.pitch.hertz.median,
        edited.quantile(from, to, 0.5, hertz)
    );
    let slopes = edited.slopes(from, to).unwrap();
    assert_eq!(
        after.pitch.erb.mean_absolute_slope,
        Some(slopes.absolute[3])
    );
    assert_eq!(
        after.pitch_slope_without_octave_jumps,
        Some(slopes.without_octave_jumps)
    );
    assert_ne!(after.pitch, before.pitch);
    let pulses = voice.pulses().edited(&pulse_edits).unwrap();
    assert_eq!(
        after.voice,
        Some(voice.report_with(&sound, &pulses, from, to))
    );
    assert_ne!(after.voice, before.voice);
    assert_eq!((after.formants, after.cpps), (before.formants, before.cpps));
    // And the other way round, from what is remembered.
    assert_eq!(analyses.measure(&s, from, to), before);

    // As Praat's "To Manipulation" from a Sound and a Pitch.
    let source = manipulation::source(&sound);
    let pulses = pulses::from_sound_and_pitch(&source, &edited);
    let tier = analyses.pitch_tier(&s.pitch, Some(&pitch_edits)).unwrap();
    assert_eq!(tier, manipulation::pitch_tier(&edited));
    let none = Tier {
        points: Vec::new(),
        ..tier.clone()
    };
    assert_eq!(
        analyses.resynthesise(&s.pitch, Some(&pitch_edits), &tier, &none),
        manipulation::resynthesise(&sound, &pulses, &tier, &none)
    );

    // Edits of another analysis are no edits of this one.
    let other = PitchSettings {
        floor: 60.0,
        ..s.pitch
    };
    assert!(analyses.edited_pitch(&other, &pitch_edits).is_err());
    let m = analyses.measure_with(&Settings { pitch: other, ..s }, &edits, from, to);
    assert!(m.problems.pitch.unwrap().contains("corrections do not fit"));
}
