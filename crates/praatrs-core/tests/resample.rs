//! Resampling against Praat: `parity/scripts/measure_resample.praat`.
mod common;
use common::{expected, read_wav, recordings, Check};
use praatrs_core::resample::resample;

#[test]
fn agrees_with_praat() {
    let mut axes = Check::new("time axis, s", 1e-12);
    let mut samples = Check::new("resampled samples", 1e-9);
    for name in recordings() {
        let sound = read_wav(&name);
        let lines = expected("resample", &name);
        let mut settings = 0;
        for part in lines.chunk_by(|_, next| next.key != "setting") {
            settings += 1;
            let v = &part[0].values;
            let place = || format!("{name} at {} Hz, precision {}", v[0], v[1]);
            let ours = resample(&sound, v[0], part[0].index(1)).unwrap();
            let n = ours.axis.nx;
            assert_eq!(n, part[0].index(2), "{}", place());
            axes.absolute(ours.axis.dx, v[3], place);
            axes.absolute(ours.axis.x1, v[4], place);
            assert_eq!(part.len() - 1, ours.channels.len());
            let shown = || (1..=n).filter(|&i| i <= 60 || i > n - 60 || i % 97 == 0);
            for (channel, praat) in ours.channels.iter().zip(&part[1..]) {
                assert_eq!(shown().count(), praat.values.len());
                for (i, &praat) in shown().zip(&praat.values) {
                    let place = || format!("{}, sample {i}", place());
                    samples.absolute(channel[i - 1], praat, place);
                }
            }
        }
        assert_eq!(settings, 7);
    }
    Check::finish_all([axes, samples]);
}
