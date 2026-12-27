//! Spectrograms against Praat: `parity/scripts/measure_spectrogram.praat` and `measure_spectrogram_windows.praat`.
mod common;
use common::{expected, read_wav, recordings, Check};
use praatrs_core::spectrogram::{analyse, SpectrogramSettings, WindowShape};

/// Cells this far (dB) below the maximum are only required to be as low in both.
const RANGE: f64 = 100.0;

#[test]
fn agrees_with_praat() {
    compare("spectrogram", 5, 700);
}

#[test]
fn other_windows_agree_with_praat() {
    compare("spectrogram_windows", 10, 120);
}

fn compare(area: &str, analyses: usize, cells_shown: usize) {
    let mut axes = Check::new("spectrogram axes", 1e-9);
    let mut maximum = Check::new("maximum, dB", 1e-6);
    let mut cells = Check::new("cells, dB", 1e-6);
    for name in recordings() {
        let sound = read_wav(&name);
        let lines = expected(area, &name);
        let mut settings = 0;
        for part in lines.chunk_by(|_, next| next.key != "setting") {
            settings += 1;
            let v = &part[0].values;
            let place = || format!("{name}, setting {settings}");
            let ours = analyse(
                &sound,
                &SpectrogramSettings {
                    window_length: v[0],
                    max_frequency: v[1],
                    time_step: v[2],
                    frequency_step: v[3],
                    window_shape: v.get(4).map_or(WindowShape::Gaussian, |&shape| {
                        WindowShape::ALL[shape as usize]
                    }),
                },
            );
            if part[1].key == "refused" {
                assert!(ours.is_err(), "Praat refuses {}", place());
                continue;
            }
            let ours = ours.unwrap();
            let axis = &part[1];
            assert_eq!(ours.time.nx, axis.index(0), "{}", place());
            assert_eq!(ours.frequency.nx, axis.index(3), "{}", place());
            assert_eq!(ours.power.len(), ours.time.nx * ours.frequency.nx);
            axes.absolute(ours.time.dx, axis.values[1], place);
            axes.absolute(ours.time.x1, axis.values[2], place);
            axes.absolute(ours.frequency.dx, axis.values[4], place);
            axes.absolute(ours.frequency.x1, axis.values[5], place);
            axes.absolute(ours.frequency.xmax, axis.values[6], place);

            let highest = axis.values[7];
            let lowest = (highest * 10f64.powf(-RANGE / 10.0)).max(f64::MIN_POSITIVE);
            let db = |power: f64| {
                assert!(!power.is_nan());
                10.0 * power.max(lowest).log10()
            };
            let own_highest = ours.power.iter().copied().fold(0.0, f64::max);
            maximum.absolute(db(own_highest), db(highest), place);
            assert_eq!(part[2].values.len(), cells_shown);
            for (k, &praat) in part[2].values.iter().enumerate() {
                let cell = (k as u64 * 100_003 % ours.power.len() as u64) as usize;
                let place = || format!("{}, cell {cell}", place());
                cells.absolute(db(ours.power[cell]), db(praat), place);
            }
        }
        assert_eq!(settings, analyses);
    }
    Check::finish_all([axes, maximum, cells]);
}
