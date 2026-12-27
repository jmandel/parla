//! Long-term average spectra against Praat: `parity/scripts/measure_ltas.praat` and `measure_ltas_range.praat`.
mod common;
use common::{expected, read_wav, recordings, Check};
use praatrs_core::spectrum::ltas;

/// Bands this far (dB) below the highest are only required to be as low in both.
const RANGE: f64 = 100.0;

#[test]
fn agrees_with_praat() {
    compare("ltas", 1);
}

#[test]
fn parts_of_recordings_agree_with_praat() {
    compare("ltas_range", 3);
}

/// The first of the numbers that describe an analysis is the bandwidth; the others are the range.
fn compare(area: &str, described_by: usize) {
    let mut axes = Check::new("LTAS axis, Hz", 1e-9);
    let mut bands = Check::new("LTAS bands, dB", 1e-6);
    for name in recordings() {
        let sound = read_wav(&name);
        let lines = expected(area, &name);
        assert_eq!(lines.len(), 3);
        for line in lines {
            let (settings, praat) = line.values.split_at(described_by);
            let place = || format!("{name}, {settings:?}");
            let part = match settings {
                [_, from, to] => sound.part(*from, *to).unwrap(),
                _ => sound.clone(),
            };
            let ours = ltas(&part, settings[0]).unwrap();
            let (axis, praat) = praat.split_at(2);
            axes.absolute(ours.axis.xmax, axis[0], place);
            axes.absolute(ours.axis.x1, axis[1], place);
            assert_eq!((ours.axis.nx, ours.db.len()), (praat.len(), praat.len()));
            let lowest = praat.iter().copied().fold(f64::MIN, f64::max) - RANGE;
            for (i, (ours, praat)) in ours.db.iter().zip(praat).enumerate() {
                let place = || format!("{}, band {i}", place());
                assert!(!ours.is_nan(), "{}", place());
                bands.absolute(ours.max(lowest), praat.max(lowest), place);
            }
        }
    }
    Check::finish_all([axes, bands]);
}
