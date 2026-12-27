//! Power cepstrograms and cepstral peak prominence, from audio alone.
//!
//! `measure_cepstrum.praat` explains how it gets Theil's line from Praat, whose "Get CPPS" with that
//! line gives a different answer every time.
mod common;

use common::{expected, read_wav, recordings, Arbitrary, Check, Line};
use praatrs_core::{
    cepstrum::{
        compute, cpps, highest_peak, peaks, power_cepstrogram, CppsSettings, Plan, TrendFit,
        TrendLine,
    },
    interpolate::PeakInterpolation,
    Sampled,
};

const SETTINGS: [&str; 2] = ["standard", "fine"];

fn cases() -> impl Iterator<Item = (String, praatrs_core::Sound, CppsSettings, Vec<Line>)> {
    recordings().into_iter().flat_map(|name| {
        let sound = read_wav(&name);
        SETTINGS.map(|set| {
            let lines = expected("cepstrum", &format!("{name}.{set}"));
            let v = &lines[0].values;
            let settings = CppsSettings {
                floor: v[0],
                time_step: v[1],
                max_frequency: v[2],
                pre_emphasis_from: v[3],
                ..CppsSettings::default()
            };
            (format!("{name} {set}"), sound.clone(), settings, lines)
        })
    })
}

#[test]
fn cepstrograms_agree() {
    let mut axes = Check::new("frames, quefrencies (s)", 1e-9);
    let mut sum = Check::new("sum of a cepstrogram (relative)", 1e-6);
    let mut value = Check::new("cepstrogram (dB, within 100 dB of the maximum)", 1e-6);
    // The cells listed are all in digital silence, so none of them is loud.
    let mut arbitrary = Arbitrary::new("cepstrum", 0);
    for (name, sound, settings, lines) in cases() {
        let place = || name.clone();
        let (recording, set) = name.split_once(' ').unwrap();
        let analysis = 1 + SETTINGS.iter().position(|s| *s == set).unwrap();
        if analysis == 1 {
            arbitrary.open(recording);
        }
        let ours = power_cepstrogram(&sound, &settings);
        if lines[1].key == "too_short" {
            assert!(ours.is_err(), "{name}");
            continue;
        }
        let ours = ours.unwrap();
        let v = &lines[1].values;
        let axis = [
            ours.time.nx as f64,
            ours.time.x1,
            ours.quefrency.nx as f64,
            ours.quefrency.dx,
            ours.quefrency.xmax,
        ];
        for (ours, praat) in axis.iter().zip(v) {
            axes.absolute(*ours, *praat, place);
        }
        sum.relative(ours.power.iter().sum(), v[5], place);
        let highest = ours.power.iter().fold(0.0_f64, |a, &b| a.max(b));
        for line in lines.iter().filter(|l| l.key == "value") {
            let (frame, bin, praat) = (line.index(0), line.index(1), line.values[2]);
            if arbitrary.cell(analysis, frame, bin) {
                continue;
            }
            let ours = ours.power[frame * ours.quefrency.nx + bin];
            let place = || format!("{name} frame {frame} bin {bin}");
            if praat > highest * 1e-10 {
                value.absolute(10.0 * ours.log10(), 10.0 * praat.log10(), place);
            } else {
                value.absolute(ours.max(0.0) / highest, praat / highest, place);
            }
        }
    }
    Check::finish_all([axes, sum, value]);
}

fn with_prominence_settings(settings: CppsSettings, v: &[f64]) -> CppsSettings {
    CppsSettings {
        subtract_trend_before_smoothing: v[0] == 1.0,
        time_averaging: v[1],
        quefrency_averaging: v[2],
        peak_floor: v[3],
        peak_ceiling: v[4],
        trend_from: v[5],
        trend_to: v[6],
        trend: if v[7] == 1.0 {
            TrendLine::Straight
        } else {
            TrendLine::ExponentialDecay
        },
        fit: [
            TrendFit::Robust,
            TrendFit::LeastSquares,
            TrendFit::RobustSlow,
            TrendFit::RobustSiegel,
        ][v[8] as usize],
        interpolation: [
            PeakInterpolation::None,
            PeakInterpolation::Parabolic,
            PeakInterpolation::Cubic,
            PeakInterpolation::Sinc70,
            PeakInterpolation::Sinc700,
        ][v[9] as usize],
        ..settings
    }
}

#[test]
fn cpps_agrees() {
    let mut mean = Check::new("CPPS (dB)", 1e-4);
    for (name, sound, settings, lines) in cases() {
        if lines[1].key == "too_short" {
            assert!(cpps(&sound, &settings).is_err());
        }
        for line in lines.iter().filter(|l| l.key == "cpps" || l.key == "mean") {
            let settings = with_prominence_settings(settings, &line.values);
            let ours = cpps(&sound, &settings).unwrap();
            mean.absolute(ours, line.values[10], || format!("{name} {settings:?}"));
        }
    }
    Check::finish_all([mean]);
}

#[test]
fn frames_agree() {
    let mut time = Check::new("frame time (s)", 1e-9);
    let mut prominence = Check::new("prominence in a frame (dB)", 1e-4);
    let mut peak = Check::new("peak in a frame (dB)", 1e-4);
    let mut quefrency = Check::new("quefrency of the peak (s)", 1e-7);
    let mut trend = Check::new("trend line at 0.1 and 50 ms (dB)", 1e-4);
    let mut arbitrary = Arbitrary::new("prominence", 0);
    let (mut recording, mut analysis) = (String::new(), 0);
    for (name, sound, mut settings, lines) in cases() {
        let mut frames = None;
        let this = name.split(' ').next().unwrap();
        if recording != this {
            recording = this.to_string();
            analysis = 0;
            arbitrary.open(this);
        }
        for line in &lines[1..] {
            let v = &line.values;
            if line.key == "cpps" {
                analysis += 1;
                settings = with_prominence_settings(settings, v);
                frames = Some(peaks(&sound, &settings).unwrap());
            }
            if line.key != "peak" {
                continue;
            }
            let place = || {
                let s = &settings;
                format!(
                    "{name}, averaging {} s and {} s, {:?}, {:?}, frame {}",
                    s.time_averaging, s.quefrency_averaging, s.trend, s.fit, v[0]
                )
            };
            let (axis, frames) = frames.as_ref().unwrap();
            let ours = &frames[line.index(0)];
            time.absolute(axis.x(line.index(0)), v[1], place);
            if arbitrary.frame(analysis, line.index(0)) {
                continue;
            }
            for q in [1e-4, 0.05_f64] {
                let x = match settings.trend {
                    TrendLine::Straight => q,
                    TrendLine::ExponentialDecay => q.ln(),
                };
                trend.absolute(ours.slope * x + ours.intercept, v[2] * x + v[3], place);
            }
            peak.absolute(ours.db, v[4], place);
            prominence.absolute(ours.prominence, v[6], place);
            // The cepstrum of silence is flat and has no peak.
            if v[6].abs() > 1e-9 {
                quefrency.absolute(ours.quefrency, v[5], place);
            }
        }
    }
    Check::finish_all([time, prominence, peak, quefrency, trend]);
}

/// Equally high peaks hardly occur in the recordings.
#[test]
fn ties_between_peaks_agree() {
    let mut height = Check::new("height (dB)", 1e-9);
    let mut quefrency = Check::new("quefrency (s)", 1e-9);
    let axis = Sampled {
        xmin: 0.0,
        xmax: 2.3,
        nx: 24,
        dx: 0.1,
        x1: 0.0,
    };
    for line in expected("cepstral_peaks", "peaks") {
        let (db, praat) = line.values.split_at(24);
        // As Praat stores and reads them.
        let db: Vec<f64> = db
            .iter()
            .map(|x| 10.0 * (10.0_f64.powf(x / 10.0) + 1e-30).log10())
            .collect();
        let ours = highest_peak(
            &axis,
            &db,
            (1.0 / 5.0, 1.0 / 0.5),
            PeakInterpolation::Parabolic,
        );
        height.absolute(ours.0, praat[0], || format!("{db:?}"));
        quefrency.absolute(ours.1, praat[1], || format!("{db:?}"));
    }
    Check::finish_all([height, quefrency]);
}

/// However the frames are divided, the result is the same to the last bit.
#[test]
fn jobs_agree_with_the_whole() {
    let standard = CppsSettings::default();
    let unsmoothed = CppsSettings {
        time_averaging: 0.0,
        quefrency_averaging: 0.0,
        ..standard
    };
    let other = CppsSettings {
        time_step: 0.0031,
        time_averaging: 0.0247,
        max_frequency: 8000.0,
        trend: TrendLine::ExponentialDecay,
        ..standard
    };
    let siegel = CppsSettings {
        fit: TrendFit::RobustSiegel,
        interpolation: PeakInterpolation::Sinc70,
        ..standard
    };
    let robust = CppsSettings {
        fit: TrendFit::Robust,
        ..other
    };
    for name in ["sentence_female", "noise_burst", "stereo_offset", "silence"] {
        let sound = read_wav(name);
        for settings in [standard, unsmoothed, other, siegel, robust] {
            let whole = format!("{:?}", peaks(&sound, &settings).unwrap());
            let plan = Plan::new(&sound, &settings).unwrap();
            let n = plan.time.nx;
            for longest in [1, 7, 100, n] {
                // Jobs of one frame repeat much work; a few of them will do.
                let single = |start| longest == 1 && start > 5 && start + 5 < n;
                let mut parts = Vec::new();
                let mut start = 0;
                while start < n {
                    let end = if single(start) {
                        n - 5
                    } else {
                        n.min(start + longest)
                    };
                    parts.push(compute(&plan.job(start..end).unwrap()).unwrap());
                    start = end;
                }
                let divided = format!("{:?}", plan.finish(&parts).unwrap());
                assert!(divided == whole, "{name}, {longest} frames per job");
            }
            assert!(compute(&plan.job(3..3).unwrap()).unwrap().is_empty());
            assert!(plan.job(0..n + 1).is_err());
            assert!(plan.finish(&[]).is_err());
        }
    }
}

#[test]
fn malformed_jobs_are_refused() {
    let sound = read_wav("noise_burst");
    let job = Plan::new(&sound, &CppsSettings::default())
        .unwrap()
        .job(10..12)
        .unwrap();
    assert!(compute(&job).is_ok());
    for length in 0..job.len() {
        assert!(compute(&job[..length]).is_err(), "{length}");
    }
    for i in 0..25 {
        for value in [f64::NAN, f64::INFINITY, -1.0, 0.0, 0.5, 1e-300, 1e9, 1e300] {
            let mut job = job.clone();
            job[i] = value;
            // An error or a result, but no panic and no endless work.
            let _ = compute(&job);
        }
    }
}
