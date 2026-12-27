//! Tracked formants, drawn and measured, against Praat's "Track": `parity/scripts/measure_tracking.praat`.
mod common;
use common::{expected, read_wav, recordings, Arbitrary, Check};
use praatrs_core::{
    analyses::{Analyses, Settings},
    formant::{FormantSettings, Tracking},
};

/// As in the Praat script. Also the number of the same formant analysis in the lists of arbitrary frames.
fn settings(set: usize) -> (FormantSettings, usize) {
    let standard = FormantSettings::default();
    let track = |tracks, references, costs: [f64; 3], settings| FormantSettings {
        tracking: Some(Tracking {
            tracks,
            references,
            frequency_cost: costs[0],
            bandwidth_cost: costs[1],
            transition_cost: costs[2],
        }),
        ..settings
    };
    match set {
        1 => (
            FormantSettings {
                tracking: Some(Tracking::default()),
                ..standard
            },
            1,
        ),
        2 => (
            track(2, [700.0, 2300.0, 0.0, 0.0, 0.0], [3.0, 0.2, 5.0], standard),
            1,
        ),
        _ => {
            let other = FormantSettings {
                time_step: Some(0.01),
                max_formants: 4.5,
                ceiling: 5000.0,
                window_length: 0.03,
                pre_emphasis_from: 60.0,
                tracking: None,
            };
            let references = [400.0, 1300.0, 2400.0, 3500.0, 4500.0];
            (track(2, references, [0.5, 2.0, 0.0], other), 2)
        }
    }
}

#[test]
fn drawn_and_measured_as_in_praat() {
    let mut frequency = Check::new("tracked frequency, relative", 1e-6);
    let mut bandwidth = Check::new("tracked bandwidth, relative", 1e-5);
    let mut statistics = Check::new("measured frequency, median, SD", 1e-6);
    let mut median_bandwidth = Check::new("measured bandwidth", 1e-5);
    let mut arbitrary = Arbitrary::new("analyses", 1);
    let mut refused = 0;
    for name in recordings() {
        arbitrary.open(&name);
        let mut analyses = Analyses::new(read_wav(&name));
        let lines = expected("tracking", &name);
        let sets = lines.chunk_by(|_, next| next.key != "set");
        for (set, part) in (1..).zip(sets) {
            let (formant, analysis) = settings(set);
            let all = <Settings>::default();
            let all = Settings { formant, ..all };
            let place = format!("{name}, set {set}");
            if part[1].key == "refused" {
                let reason = analyses.formants(&formant).unwrap_err().to_string();
                assert!(reason.contains("cannot be tracked"), "{place}: {reason}");
                let measured = analyses.measure(&all, 0.0, 0.1);
                assert_eq!(measured.problems.formants, Some(reason));
                refused += 1;
                continue;
            }
            let ours = analyses.formants(&formant).unwrap();
            let frames = part.iter().filter(|line| line.key == "frame");
            assert_eq!(frames.clone().count(), ours.frames.len(), "{place}");
            for (i, (line, frame)) in frames.zip(&ours.frames).enumerate() {
                let place = || format!("{place}, frame {i}");
                assert_eq!(line.values.len(), 2 * frame.formants.len(), "{}", place());
                if arbitrary.frame(analysis, i) {
                    continue;
                }
                for (ours, praat) in frame.formants.iter().zip(line.values.chunks(2)) {
                    frequency.relative(ours.frequency, praat[0], place);
                    bandwidth.relative(ours.bandwidth, praat[1], place);
                }
            }
            let queries = part.iter().filter(|l| l.key != "set" && l.key != "frame");
            let queries: Vec<_> = queries.collect();
            for query in queries.chunk_by(|_, next| next.key == "formant") {
                let (from, to) = (query[0].values[0], *query[0].values.last().unwrap());
                let end = if to > from { to } else { from.next_up() };
                if arbitrary.range(analysis, &ours.axis, from, end) {
                    continue;
                }
                let m = analyses.measure(&all, from, to);
                assert_eq!(query.len(), 6);
                for (n, (ours, line)) in (1..).zip(m.formants.iter().zip(&query[1..])) {
                    let place = || format!("{place}, {from} to {to}, F{n}");
                    let v = &line.values;
                    statistics.optional(ours.frequency, v[0], place);
                    median_bandwidth.optional(ours.bandwidth, v[v.len() - 1], place);
                    if v.len() == 4 {
                        statistics.optional(ours.median, v[1], place);
                        statistics.deviation(ours.standard_deviation, v[2], v[0], place);
                    }
                }
            }
        }
    }
    assert_eq!(refused, 3); // silence
    Check::finish_all([frequency, bandwidth, statistics, median_bandwidth]);
}
