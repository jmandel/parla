//! Long-term average spectra against Praat: `parity/scripts/measure_ltas.praat`.
mod common;
use common::{expected, read_wav, recordings, Check};
use praatrs_core::spectrum::ltas;

/// Bands this far (dB) below the highest are only required to be as low in both.
const RANGE: f64 = 100.0;

#[test]
fn agrees_with_praat() {
    let mut axes = Check::new("LTAS axis, Hz", 1e-9);
    let mut bands = Check::new("LTAS bands, dB", 1e-6);
    for name in recordings() {
        let sound = read_wav(&name);
        let lines = expected("ltas", &name);
        assert_eq!(lines.len(), 3);
        for line in lines {
            let (v, praat) = line.values.split_at(3);
            let place = || format!("{name}, {} Hz", v[0]);
            let ours = ltas(&sound, v[0]).unwrap();
            axes.absolute(ours.axis.xmax, v[1], place);
            axes.absolute(ours.axis.x1, v[2], place);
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
