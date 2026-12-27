//! Pitch against Praat: `parity/scripts/measure_pitch*.praat`.
mod common;
use common::{expected, read_wav, recordings, Arbitrary, Check, Line};
use praatrs_core::pitch::{
    analyse, Candidate, Pitch, PitchFrame, PitchMethod, PitchSettings, PitchUnit,
};
use praatrs_core::{pitch, Sound};

const METHODS: [PitchMethod; 4] = [
    PitchMethod::FilteredAc,
    PitchMethod::RawAc,
    PitchMethod::FilteredCc,
    PitchMethod::RawCc,
];

fn settings(line: &Line) -> PitchSettings {
    let v = &line.values;
    PitchSettings {
        method: METHODS[line.index(0)],
        time_step: (v[1] > 0.0).then_some(v[1]),
        floor: v[2],
        ceiling: v[3],
        max_candidates: line.index(4),
        very_accurate: v[5] == 1.0,
        attenuation_at_top: v[6],
        silence_threshold: v[7],
        voicing_threshold: v[8],
        octave_cost: v[9],
        octave_jump_cost: v[10],
        voiced_unvoiced_cost: v[11],
    }
}

/// Calls `compare` with the number (from 1) of the analysis, ours and Praat's lines for each analysis by `method` that Praat did not refuse.
fn each_analysis(
    area: &str,
    name: &str,
    method: PitchMethod,
    mut compare: impl FnMut(&str, usize, &Pitch, &[Line]),
) {
    let sound = read_wav(name);
    let lines = expected(area, name);
    let analyses = lines.chunk_by(|_, next| next.key != "analysis");
    for (number, analysis) in (1..).zip(analyses) {
        let settings = settings(&analysis[0]);
        if settings.method != method {
            continue;
        }
        let place = format!("{name}, {settings:?}");
        let pitch = analyse(&sound, &settings);
        if analysis[1].key == "refused" {
            assert!(pitch.is_err(), "Praat refuses {place}");
        } else {
            compare(&place, number, &pitch.expect(&place), &analysis[1..]);
        }
    }
}

/// Compares frames with Praat's lines.
struct Frames {
    times: Check,
    voicing: Check,
    count: Check,
    frequency: Check,
    strength: Check,
    voiced: usize,
    arbitrary: Arbitrary,
}

impl Frames {
    fn new(arbitrary: Arbitrary) -> Self {
        Frames {
            arbitrary,
            times: Check::new("frame times, s", 1e-9),
            voicing: Check::new("voicing", 0.0),
            count: Check::new("number of candidates compared", 0.0),
            frequency: Check::new("frequency, relative", 1e-6),
            strength: Check::new("strength", 1e-6),
            voiced: 0,
        }
    }

    /// `candidates` gives those of our candidates that Praat's lines list.
    fn compare(
        &mut self,
        place: &str,
        number: usize,
        pitch: &Pitch,
        lines: &[Line],
        candidates: impl Fn(&PitchFrame) -> &[Candidate],
    ) {
        let (axis, lines) = lines.split_first().unwrap();
        assert_eq!(axis.key, "axis");
        assert_eq!(pitch.axis.nx, axis.index(0), "{place}");
        assert_eq!(pitch.frames.len(), axis.index(0), "{place}");
        assert_eq!(lines.len(), axis.index(0), "{place}");
        for (i, (frame, line)) in pitch.frames.iter().zip(lines).enumerate() {
            assert_eq!(line.key, "frame");
            let place = || format!("{place}, frame {i}");
            let praat_time = axis.values[2] + i as f64 * axis.values[1];
            self.times.absolute(pitch.axis.x(i), praat_time, place);

            let ours = candidates(frame);
            let praat: Vec<&[f64]> = line.values.chunks(2).collect();
            let voiced = praat[0][0] > 0.0;
            self.voicing
                .absolute((ours[0].frequency > 0.0).into(), voiced.into(), place);
            self.voiced += usize::from(voiced);
            if self.arbitrary.frame(number, i) {
                if !self.arbitrary.strength(number, i) {
                    self.strength.absolute(ours[0].strength, praat[0][1], place);
                }
                continue;
            }
            self.count
                .absolute(ours.len() as f64, praat.len() as f64, place);
            for (ours, praat) in ours.iter().zip(praat) {
                self.frequency.relative(ours.frequency, praat[0], place);
                self.strength.absolute(ours.strength, praat[1], place);
            }
        }
    }

    fn finish(self, least_voiced: usize) {
        assert!(self.voiced > least_voiced);
        Check::finish_all([
            self.times,
            self.voicing,
            self.count,
            self.frequency,
            self.strength,
        ]);
    }
}

fn chosen_candidates_agree_with_praat(method: PitchMethod) {
    let mut frames = Frames::new(Arbitrary::new("pitch", 2));
    for name in recordings() {
        frames.arbitrary.open(&name);
        each_analysis("pitch", &name, method, |place, number, pitch, lines| {
            frames.compare(place, number, pitch, lines, |frame| &frame.candidates[..1]);
        });
    }
    frames.finish(1000);
}

#[test]
fn filtered_autocorrelation() {
    chosen_candidates_agree_with_praat(PitchMethod::FilteredAc);
}

#[test]
fn raw_autocorrelation() {
    chosen_candidates_agree_with_praat(PitchMethod::RawAc);
}

#[test]
fn filtered_cross_correlation() {
    chosen_candidates_agree_with_praat(PitchMethod::FilteredCc);
}

#[test]
fn raw_cross_correlation() {
    chosen_candidates_agree_with_praat(PitchMethod::RawCc);
}

/// Every candidate of every frame, in Praat's order.
fn all_candidates_agree_with_praat(name: &str) {
    let mut frames = Frames::new(Arbitrary::new("candidates", 4));
    frames.arbitrary.open(name);
    for method in METHODS {
        each_analysis("candidates", name, method, |place, number, pitch, lines| {
            frames.compare(place, number, pitch, lines, |frame| &frame.candidates);
        });
    }
    frames.finish(100);
}

#[test]
fn all_candidates_of_a_long_vowel() {
    all_candidates_agree_with_praat("voice_creaky");
}

#[test]
fn all_candidates_of_speech() {
    all_candidates_agree_with_praat("praat_test");
}

#[test]
fn all_candidates_of_two_channels() {
    all_candidates_agree_with_praat("stereo_offset");
}

#[test]
fn all_candidates_of_speech_with_digital_silence() {
    all_candidates_agree_with_praat("sentence_female");
}

#[test]
fn statistics_agree_with_praat() {
    const UNITS: [PitchUnit; 4] = [
        PitchUnit::Hertz,
        PitchUnit::Mel,
        PitchUnit::Semitones,
        PitchUnit::Erb,
    ];
    let mut checks = [
        "mean",
        "standard deviation, relative to the pitch",
        "10% quantile",
        "median",
        "90% quantile",
        "minimum",
        "maximum",
        "value, nearest",
        "value, linear",
    ]
    .map(|quantity| Check::new(quantity, 1e-6));
    for name in recordings() {
        let sound = read_wav(&name);
        let lines = expected("pitch_statistics", &name);
        for part in lines.chunk_by(|_, next| next.key != "ac" && next.key != "cc") {
            let method = match part[0].key.as_str() {
                "ac" => PitchMethod::FilteredAc,
                "cc" => PitchMethod::RawCc,
                other => panic!("unexpected line {other}"),
            };
            let p = analyse(&sound, &PitchSettings::standard(method)).unwrap();
            let place =
                |line: &Line| format!("{name}, {method:?}, {} {:?}", line.key, &line.values[..3]);
            for line in &part[1..] {
                let v = &line.values;
                if line.key == "range" {
                    let (from, to, unit) = (v[0], v[1], UNITS[line.index(2)]);
                    let ours = [
                        p.mean(from, to, unit),
                        p.standard_deviation(from, to, unit),
                        p.quantile(from, to, 0.1, unit),
                        p.quantile(from, to, 0.5, unit),
                        p.quantile(from, to, 0.9, unit),
                        p.minimum(from, to, unit),
                        p.maximum(from, to, unit),
                    ];
                    let mut check =
                        |i: usize| checks[i].optional(ours[i], v[3 + i], || place(line));
                    [0, 2, 3, 4, 5, 6].iter().for_each(|&i| check(i));
                    // An error in the pitches gives the same absolute error in their standard deviation,
                    // however small that is. So compare it with 1 ppm of the pitch, in this unit.
                    if let (Some(ours), false) = (ours[1], v[4].is_nan()) {
                        let mean = p.mean(from, to, PitchUnit::Hertz).unwrap();
                        let ppm = unit.from_hertz(mean * 1.000001) - unit.from_hertz(mean);
                        checks[1].absolute(ours * 1e-6 / ppm, v[4] * 1e-6 / ppm, || place(line));
                    } else {
                        checks[1].optional(ours[1], v[4], || place(line));
                    }
                } else {
                    let unit = UNITS[line.index(1)];
                    checks[7].optional(p.value_at_time(v[0], unit, false), v[2], || place(line));
                    checks[8].optional(p.value_at_time(v[0], unit, true), v[3], || place(line));
                }
            }
        }
    }
    Check::finish_all(checks);
}

#[test]
fn unusual_sounds_and_settings_give_errors_not_panics() {
    let sine = |n: usize, rate: f64| {
        let samples = (0..n).map(|i| (i as f64 * 0.1).sin()).collect();
        Sound::new(rate, vec![samples])
    };
    for method in METHODS {
        let standard = PitchSettings::standard(method);
        for n in [0, 1, 2, 3, 10, 100, 1000] {
            for rate in [100.0, 8000.0] {
                let _ = analyse(&sine(n, rate), &standard);
            }
        }
        let sound = sine(4000, 8000.0);
        assert!(analyse(&sound, &standard).is_ok());
        let odd = [f64::NAN, f64::INFINITY, -1.0, 0.0, 1e-9, 1e9];
        for x in odd {
            for change in [
                |s: &mut PitchSettings, x| s.time_step = Some(x),
                |s: &mut PitchSettings, x| s.floor = x,
                |s: &mut PitchSettings, x| s.ceiling = x,
                |s: &mut PitchSettings, x| s.attenuation_at_top = x,
                |s: &mut PitchSettings, x| s.silence_threshold = x,
                |s: &mut PitchSettings, x| s.voicing_threshold = x,
                |s: &mut PitchSettings, x| s.octave_cost = x,
                |s: &mut PitchSettings, x| s.octave_jump_cost = x,
                |s: &mut PitchSettings, x| s.voiced_unvoiced_cost = x,
                |s: &mut PitchSettings, x| s.max_candidates = x as usize,
            ] {
                let mut settings = standard;
                change(&mut settings, x);
                let _ = analyse(&sound, &settings);
            }
        }
    }
}

/// However the frames are divided into jobs, the result is that of `analyse`, to the last bit.
#[test]
fn any_division_gives_the_same_pitch() {
    for name in ["noise_burst", "stereo_offset", "voice_high"] {
        let sound = read_wav(name);
        for method in METHODS {
            for very_accurate in [false, true] {
                let settings = PitchSettings {
                    very_accurate,
                    ..PitchSettings::standard(method)
                };
                let whole = analyse(&sound, &settings).unwrap();
                let plan = pitch::Plan::new(&sound, &settings).unwrap();
                let n = plan.axis().nx;
                for longest in [1, 7, 50, n] {
                    let ranges = (0..n).step_by(longest).map(|i| i..n.min(i + longest));
                    let parts: Vec<_> = ranges
                        .map(|range| pitch::compute(&plan.job(&sound, range).unwrap()).unwrap())
                        .collect();
                    assert!(plan.finish(&parts).unwrap() == whole, "{name}, {longest}");
                }
            }
        }
    }
}

#[test]
fn jobs_are_small_and_damaged_ones_are_refused() {
    let sound = read_wav("voice_high");
    let settings = PitchSettings::standard(PitchMethod::RawCc);
    let plan = pitch::Plan::new(&sound, &settings).unwrap();
    let job = plan.job(&sound, 100..110).unwrap();
    // Two periods of 1/75 s and nine steps of a quarter of that, at 22050 Hz.
    assert!(job.len() < 1400, "{}", job.len());
    assert!(plan.job(&sound, 0..plan.axis().nx + 1).is_err());
    assert_eq!(pitch::compute(&plan.job(&sound, 5..5).unwrap()), Ok(vec![]));

    for length in 0..40 {
        assert!(pitch::compute(&job[..length]).is_err());
    }
    for place in 0..20 {
        for x in [
            f64::NAN,
            f64::INFINITY,
            -1.0,
            0.0,
            0.5,
            1.0,
            1e-9,
            1e9,
            1e300,
        ] {
            let mut damaged = job.clone();
            damaged[place] = x;
            // The number of frames is only limited by the time and memory they take.
            if place != 15 || x < 1e6 {
                let _ = pitch::compute(&damaged);
            }
        }
    }
    for x in [f64::NAN, f64::INFINITY, 1e300, 1e-300] {
        let mut damaged = job.clone();
        damaged[20..]
            .iter_mut()
            .step_by(3)
            .for_each(|sample| *sample = x);
        let _ = pitch::compute(&damaged);
    }
    let part = pitch::compute(&job).unwrap();
    assert!(plan.finish(&[part]).is_err(), "too few frames");
    assert!(plan.finish(&[vec![1.0, 5.0, 0.0]]).is_err());
}
