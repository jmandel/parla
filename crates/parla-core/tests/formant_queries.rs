//! Questions about formants against Praat: `parity/scripts/measure_formant_queries.praat`.
mod common;
use common::{expected, read_wav, recordings, Check};
use parla_core::formant::{analyse, FormantSettings, SlopeCurve};

#[test]
fn agree_with_praat() {
    let mut count = Check::new("number of formants", 0.0);
    let mut extremes = Check::new("minimum and maximum, relative", 1e-6);
    let mut times = Check::new("their times, s", 1e-6);
    let mut bandwidth = Check::new("quantiles of bandwidth, relative", 1e-5);
    let mut slope = Check::new("slope, Hz of change over the range", 1e-3);
    let mut fit = Check::new("R squared", 1e-6);
    let mut ends = Check::new("start and end of the curve, relative", 1e-6);
    let mut curve = Check::new("the curve elsewhere, relative", 1e-6);
    let mut parameters = Check::new("parameters of exponentials and sigmoids, relative", 1e-6);
    for name in recordings() {
        let sound = read_wav(&name);
        let mut number = 0;
        let lines = expected("formant_queries", &name);
        for part in lines.chunk_by(|_, next| next.key != "analysis") {
            number += 1;
            let v = &part[0].values;
            let ours = analyse(
                &sound,
                &FormantSettings {
                    time_step: (v[0] > 0.0).then_some(v[0]),
                    max_formants: v[1],
                    ceiling: v[2],
                    window_length: v[3],
                    pre_emphasis_from: v[4],
                    ..Default::default()
                },
            )
            .unwrap();
            for line in &part[1..] {
                let v = &line.values;
                let place = || format!("{name}, analysis {number}, {} {v:?}", line.key);
                match line.key.as_str() {
                    "counts" => {
                        let (fewest, most) = ours.number_of_formants(0.0, 0.0).unwrap();
                        count.absolute(fewest as f64, v[0], place);
                        count.absolute(most as f64, v[1], place);
                    }
                    "count" => {
                        let ours = ours.frames[line.index(0) - 1].formants.len();
                        count.absolute(ours as f64, v[1], place);
                    }
                    "range" => {
                        let (n, from, to) = (line.index(0), v[1], v[2]);
                        let praat = [(v[3], v[4]), (v[5], v[6])];
                        let ours_two = [ours.minimum(n, from, to), ours.maximum(n, from, to)];
                        for (ours, praat) in ours_two.into_iter().zip(praat) {
                            extremes.optional(ours.map(|o| o.1), praat.0, place);
                            if let Some((time, _)) = ours {
                                times.absolute(time, praat.1, place);
                            }
                        }
                        for (q, praat) in [(0.5, v[7]), (0.15, v[8])] {
                            let ours = ours.quantile_of_bandwidth(n, from, to, q);
                            bandwidth.optional(ours, praat, place);
                        }
                    }
                    "slope" => {
                        let (n, from, to) = (line.index(0), v[1], v[2]);
                        let kind = [
                            SlopeCurve::Exponential,
                            SlopeCurve::Parabola,
                            SlopeCurve::Sigmoid,
                        ][line.index(3) - 1];
                        let Ok(Some(ours)) = ours.slope_of_curve(n, from, to, kind) else {
                            // Undefined, or a curve that runs away to impossible frequencies.
                            let none = v.get(4).is_none_or(|v| v.is_nan());
                            assert!(none || v[6].abs().max(v[7].abs()) > 1e6, "{}", place());
                            continue;
                        };
                        let duration = if from < to {
                            to - from
                        } else {
                            sound.axis.xmax
                        };
                        slope.absolute(ours.average * duration, v[4] * duration, place);
                        fit.absolute(ours.r_squared, v[5], place);
                        ends.relative(ours.start, v[6], place);
                        ends.relative(ours.end, v[7], place);
                        assert_eq!(ours.coefficients.len(), v.len() - 8);
                        // The parameters of nearly straight curves differ more, but not independently.
                        let middle = 0.5 * (from + to);
                        let value = |c: &[f64], t: f64| match kind {
                            SlopeCurve::Exponential => c[0] + c[1] * (c[2] * (t - middle)).exp(),
                            SlopeCurve::Parabola => c[0] + c[1] * t + c[2] * t * t,
                            SlopeCurve::Sigmoid => c[0] + c[1] / (1.0 + ((c[2] - t) / c[3]).exp()),
                        };
                        for t in [from, 0.7 * from + 0.3 * to, to] {
                            curve.relative(value(&ours.coefficients, t), value(&v[8..], t), place);
                        }
                        if kind != SlopeCurve::Parabola {
                            for (ours, praat) in ours.coefficients.iter().zip(&v[8..]) {
                                parameters.relative(*ours, *praat, place);
                            }
                        }
                    }
                    other => panic!("unexpected line {other}"),
                }
            }
        }
        assert_eq!(number, 3);
    }
    Check::finish_all([
        count, extremes, times, bandwidth, slope, fit, ends, curve, parameters,
    ]);
}
