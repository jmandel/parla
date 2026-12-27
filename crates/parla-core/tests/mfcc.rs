//! Trimmed silences and MFCC against Praat: `parity/scripts/measure_mfcc.praat`.
mod common;
use common::{expected, read_wav, recordings, Check};
use parla_core::align::{
    mfcc::{self, Mfcc},
    silences::{self, SilenceSettings},
};

#[test]
fn agrees_with_praat() {
    let mut times = Check::new("times, s", 1e-9);
    let mut samples = Check::new("last sample", 1e-15);
    // In digital silence the best path of an alignment may depend on the last bit.
    let mut coefficients = Check::new("coefficients", 0.0);
    for name in recordings() {
        let sound = read_wav(&name).to_mono();
        let mut frames: Option<Mfcc> = None;
        for line in expected("mfcc", &name) {
            let v = &line.values;
            let place = || format!("{name}, {} {:?}", line.key, &v[..v.len().min(2)]);
            match &line.key[..] {
                "trim" => {
                    let settings = SilenceSettings {
                        threshold: v[0],
                        min_silence: v[1],
                        min_sounding: v[1],
                    };
                    let ours = silences::trim(&sound, &settings);
                    if v.len() == 2 {
                        assert!(ours.is_err(), "Praat refuses {}", place());
                        continue;
                    }
                    let ours = ours.unwrap();
                    times.absolute(ours.from, v[2], place);
                    times.absolute(ours.to, v[3], place);
                    assert_eq!(ours.sound.axis.nx, line.index(4), "{}", place());
                    times.absolute(ours.sound.axis.x1, v[5], place);
                    let last = ours.sound.channels[0].last().copied().unwrap();
                    samples.absolute(last, v[6], place);
                }
                "mfcc" => {
                    let ours = mfcc::analyse(&sound, v[0], v[1]).unwrap();
                    assert_eq!(ours.axis.nx, line.index(2), "{}", place());
                    times.absolute(ours.axis.x1, v[3], place);
                    frames = Some(ours);
                }
                _ => {
                    let ours = &frames.as_ref().unwrap().frames[line.index(0)];
                    assert_eq!(ours.len(), v.len() - 1);
                    for (ours, praat) in ours.iter().zip(&v[1..]) {
                        coefficients.absolute(*ours, *praat, place);
                    }
                }
            }
        }
    }
    Check::finish_all([times, samples, coefficients]);
}
