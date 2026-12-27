//! Curves through formant tracks against Praat: `parity/scripts/measure_formant_modeler.praat`.
mod common;
use common::{expected, read_wav, recordings, Check, Line};
use parla_core::{
    formant::{Formant, FormantFrame, FormantPoint},
    formant_modeler::{Constraints, FormantModeler, Parameter, TrackModel, Weighing, ALL},
    Sampled,
};
use std::ops::RangeInclusive;

/// The analyses of `measure_formant.praat`. The curves go through Praat's own formants, so that this compares the
/// curves alone.
fn praats_formants(name: &str, end: f64) -> Vec<Formant> {
    let lines = expected("formant", name);
    let settings = lines.chunk_by(|_, next| next.key != "setting");
    let formant = |part: &[Line]| {
        let v = &part[0].values;
        let frames = part.iter().filter(|line| line.key == "frame");
        let frame = |line: &Line| FormantFrame {
            intensity: line.values[0],
            formants: line.values[1..]
                .chunks(2)
                .map(|v| FormantPoint {
                    frequency: v[0],
                    bandwidth: v[1],
                })
                .collect(),
        };
        Formant {
            axis: Sampled {
                xmin: 0.0,
                xmax: end,
                nx: v[5] as usize,
                dx: v[6],
                x1: v[7],
            },
            frames: frames.map(frame).collect(),
        }
    };
    settings.map(formant).collect()
}

fn free_all(modeler: &mut FormantModeler) {
    for track in &mut modeler.tracks {
        for parameter in track.parameters_mut() {
            parameter.free = true;
        }
    }
}

fn weigh(modeler: &mut FormantModeler, weighing: Weighing) {
    for track in &mut modeler.tracks {
        track.weighing = weighing;
    }
}

/// What the script does before it measures step `step`.
fn change(modeler: &mut FormantModeler, step: usize) {
    let fixed = |value| Parameter { value, free: false };
    match step {
        0 => return,
        1 => weigh(modeler, Weighing::OneOverBandwidth),
        2 => weigh(modeler, Weighing::OneOverSqrtBandwidth),
        3 => weigh(modeler, Weighing::QFactor),
        4 => {
            weigh(modeler, Weighing::OneOverBandwidth);
            modeler.tracks[0].parameters_mut()[1] = fixed(30.0);
            modeler.tracks[1].parameters_mut()[0] = fixed(1400.0);
        }
        5 => {
            free_all(modeler);
            modeler.tracks.iter_mut().for_each(|t| t.tolerance = 0.5);
        }
        6 => {
            modeler.tracks.iter_mut().for_each(|t| t.tolerance = 0.0);
            modeler.fit();
            return modeler.zero_uncertain(1.0);
        }
        7 => {
            free_all(modeler);
        }
        8 => {
            modeler.tracks.truncate(1);
            weigh(modeler, Weighing::Equal);
        }
        other => panic!("unexpected step {other}"),
    }
    modeler.fit();
}

struct Checks {
    counts: Check,
    parameters: Check,
    deviations: Check,
    covariances: Check,
    values: Check,
    sums: Check,
    chi: Check,
    probability: Check,
    determination: Check,
    stress: Check,
    scores: Check,
    tracks: Check,
}

/// Sums of squares are smaller only where the curve passes through all points.
const ROUNDING: f64 = 1e-12;

impl Checks {
    /// A proportion, but far below 0 for curves with fixed parameters.
    fn determined(
        &mut self,
        modeler: &FormantModeler,
        formants: RangeInclusive<usize>,
        praat: f64,
        place: impl Fn() -> String,
    ) {
        let end = (*formants.end()).min(modeler.tracks.len());
        let tracks = &modeler.tracks[formants.start() - 1..end];
        let points = |t: &TrackModel| t.points.iter().filter(|p| p.valid).count();
        if tracks.iter().all(|t| points(t) < 2) {
            // One point does not differ from the mean, except by rounding.
            return;
        }
        let (ours, size) = (
            modeler.coefficient_of_determination(formants),
            praat.abs().max(1.0),
        );
        self.determination
            .absolute(ours / size, praat / size, place);
    }

    fn compare(&mut self, modeler: &FormantModeler, line: &Line, middle: f64, place: &str) {
        let v = &line.values;
        let place = || format!("{place}, {} {:?}", line.key, &v[..v.len().min(2)]);
        let track = |i: usize| -> &TrackModel { &modeler.tracks[line.index(i) - 1] };
        match line.key.as_str() {
            "track" => {
                let track = track(0);
                let fixed = track.parameters().iter().filter(|p| !p.free).count();
                let invalid = track.points.iter().filter(|p| !p.valid).count();
                for (ours, praat) in [
                    (track.degrees_of_freedom(), v[1]),
                    (fixed as f64, v[2]),
                    (invalid as f64, v[3]),
                ] {
                    self.counts.absolute(ours, praat, place);
                }
                let sum = track.residual_sum_of_squares();
                if v[4] < ROUNDING {
                    self.sums.absolute(sum.unwrap(), v[4], place);
                } else {
                    self.sums.optional(sum, v[4], place);
                }
                self.sums
                    .optional(track.standard_deviation_of_points(), v[5], place);
                let n = line.index(0);
                self.determined(modeler, n..=n, v[6], place);
                self.stress
                    .optional(modeler.stress(n..=n, 1.25), v[7], place);
                self.values.optional(track.value_at(middle), v[8], place);
                self.values
                    .optional(track.value_at(middle + 0.013), v[9], place);
            }
            "parameter" => {
                let (track, i) = (track(0), line.index(1) - 1);
                self.parameters
                    .relative(track.parameters()[i].value, v[2], place);
                self.deviations
                    .optional(track.standard_deviation(i), v[3], place);
            }
            "covariance" => {
                let track = track(0);
                let n = track.parameters().len();
                assert_eq!(v.len(), 1 + n * n);
                for (k, &praat) in v[1..].iter().enumerate() {
                    let ours = track.covariance(k / n, k % n).unwrap();
                    // Relative to the two variances: the covariance itself can be a small difference.
                    let scale = (v[1 + k / n * (n + 1)] * v[1 + k % n * (n + 1)]).sqrt();
                    let scale = if scale > 0.0 { scale } else { 1.0 };
                    self.covariances
                        .absolute(ours / scale, praat / scale, place);
                }
            }
            "chi" => {
                let (from, to) = (line.index(0), line.index(1));
                let ours = modeler.chi_squared(from..=to);
                if modeler.tracks[from - 1].degrees_of_freedom() == 0.0 && from == to {
                    assert!(ours.is_none() && v[2].is_nan(), "{}", place());
                    return;
                }
                match ours {
                    Some(ours) if v[2] < ROUNDING => self.chi.absolute(ours.value, v[2], place),
                    ours => self.chi.optional(ours.map(|c| c.value), v[2], place),
                }
                self.probability
                    .optional(ours.and_then(|c| c.probability), v[3], place);
                if let Some(ours) = ours {
                    self.counts.absolute(ours.degrees_of_freedom, v[4], place);
                }
            }
            "equal" => {
                let ours = modeler.tracks[0].chi_squared();
                if v[0] < ROUNDING {
                    self.chi.absolute(ours.value, v[0], place);
                } else {
                    self.chi.relative(ours.value, v[0], place);
                }
                self.probability.optional(ours.probability, v[1], place);
                self.counts.absolute(ours.degrees_of_freedom, v[2], place);
                self.determined(modeler, 1..=1, v[3], place);
            }
            "all" => {
                let variance: f64 = modeler.tracks.iter().map(TrackModel::variance).sum();
                self.deviations.relative(variance, v[0], place);
                self.determined(modeler, ALL, v[1], place);
                self.stress.optional(modeler.stress(ALL, 1.5), v[2], place);
                self.stress
                    .optional(modeler.stress(1..=2, 1.25), v[3], place);
            }
            "tracks" => {
                let loose = Constraints {
                    minimum_f3: 1500.0,
                    ..Default::default()
                };
                let strict = Constraints {
                    minimum_f1: 700.0,
                    maximum_f1: 500.0,
                    minimum_f2: 1700.0,
                    maximum_f2: 1500.0,
                    minimum_f3: 2700.0,
                };
                for (ours, praat) in [
                    (modeler.distance_between(2, 3, false), v[0]),
                    (modeler.distance_between(2, 3, true), v[1]),
                    (modeler.constraints_factor(&loose), v[2]),
                    (modeler.constraints_factor(&strict), v[3]),
                ] {
                    self.tracks.optional(ours, praat, place);
                }
            }
            "scores" => {
                for (track, &praat) in modeler.tracks.iter().zip(&v[1..]) {
                    let ours = track.z_scores()[line.index(0) - 1];
                    match ours {
                        Some(ours) => {
                            let size = praat.abs().max(1.0);
                            self.scores.absolute(ours / size, praat / size, place);
                        }
                        None => self.scores.optional(ours, praat, place),
                    }
                }
            }
            other => panic!("unexpected line {other}"),
        }
    }
}

#[test]
fn agrees_with_praat() {
    let mut checks = Checks {
        counts: Check::new("numbers of points and parameters", 0.0),
        parameters: Check::new("parameters", 1e-6),
        deviations: Check::new("standard deviations of parameters", 1e-5),
        covariances: Check::new("covariances", 1e-5),
        values: Check::new("frequency on the curve", 1e-6),
        sums: Check::new("sums of squares, standard deviations", 1e-6),
        chi: Check::new("chi squared", 1e-5),
        probability: Check::new("probability", 1e-5),
        determination: Check::new("R squared", 1e-6),
        stress: Check::new("stress", 1e-5),
        scores: Check::new("z-scores", 1e-5),
        tracks: Check::new("between tracks", 1e-6),
    };
    for name in recordings() {
        let sound = read_wav(&name);
        let analyses = praats_formants(&name, sound.axis.xmax);
        let lines = expected("formant_modeler", &name);
        let mut modeler = None;
        let mut models = 0;
        for part in lines.chunk_by(|_, next| next.key != "model") {
            models += 1;
            let v = &part[0].values;
            let (from, to) = (v[1], v[2]);
            let step = part[0].index(5);
            if step == 0 {
                let parameters = vec![part[0].index(4); part[0].index(3)];
                let formant = &analyses[part[0].index(0) - 1];
                modeler = Some(FormantModeler::new(formant, from, to, &parameters).unwrap());
            }
            let modeler = modeler.as_mut().unwrap();
            // The script leaves some steps out.
            if step == 3 && v[1..3] != [0.0, 0.0] {
                change(modeler, 2);
            }
            change(modeler, step);
            let middle = match from < to {
                true => 0.5 * (from + to),
                false => 0.5 * sound.axis.xmax,
            };
            let changed;
            let mut modeler = &*modeler;
            if step == 7 {
                changed = modeler.without_outliers(0.5).unwrap();
                modeler = &changed;
            }
            for line in &part[1..] {
                let place = format!("{name}, {v:?}");
                checks.compare(modeler, line, middle, &place);
            }
        }
        assert_eq!(models, 2 * (4 * 9 + 7));
    }
    let Checks {
        counts,
        parameters,
        deviations,
        covariances,
        values,
        sums,
        chi,
        probability,
        determination,
        stress,
        scores,
        tracks,
    } = checks;
    Check::finish_all([
        counts,
        parameters,
        deviations,
        covariances,
        values,
        sums,
        chi,
        probability,
        determination,
        stress,
        scores,
        tracks,
    ]);
}

#[test]
fn unusual_input_gives_a_result_or_an_error() {
    let axis = Sampled {
        xmin: 0.0,
        xmax: 1.0,
        nx: 10,
        dx: 0.1,
        x1: 0.05,
    };
    for x in [0.0, f64::NAN, f64::INFINITY, -1.0, 1e300, 1e-300] {
        for count in [0, 1, 4] {
            let point = |i: usize| FormantPoint {
                frequency: if i.is_multiple_of(2) { x } else { 500.0 },
                bandwidth: if i.is_multiple_of(3) { x } else { 50.0 },
            };
            let frame = |i: usize| FormantFrame {
                intensity: x,
                formants: (0..count).map(|k| point(i + k)).collect(),
            };
            let formant = Formant {
                axis,
                frames: (0..10).map(frame).collect(),
            };
            for (from, to) in [(0.0, 0.0), (0.2, 0.41), (0.2, 0.21), (f64::NAN, 1.0)] {
                for parameters in [&[][..], &[0], &[3, 3, 3], &[1, 9, 100, 2], &[101]] {
                    let modeler = FormantModeler::new(&formant, from, to, parameters);
                    let Ok(mut modeler) = modeler else { continue };
                    for step in [1, 2, 3, 6] {
                        change(&mut modeler, step);
                        modeler.stress(ALL, 1.25);
                        modeler.stress(0..=0, x);
                        modeler.chi_squared(3..=2_usize.pow(3));
                        modeler.coefficient_of_determination(7..=9);
                        modeler.distance_between(0, 9, true);
                        modeler.constraints_factor(&Constraints::default());
                        let _ = modeler.without_outliers(x);
                    }
                }
            }
        }
    }
}
