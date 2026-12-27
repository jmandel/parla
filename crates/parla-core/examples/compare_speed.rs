//! The same analyses as `parity/speed/praat.praat`, timed: the best of several runs, in ms, and one resulting value.
use parla_core::cepstrum::{cpps, CppsSettings, TrendFit};
use parla_core::intensity::Averaging;
use parla_core::pitch::{PitchMethod, PitchSettings, PitchUnit};
use parla_core::{audio, formant, harmonicity, intensity, parallel, pitch, spectrogram};
use std::time::Instant;

fn time(name: &str, runs: usize, mut run: impl FnMut() -> f64) {
    let (mut best, mut value) = (f64::MAX, 0.0);
    for _ in 0..runs {
        let start = Instant::now();
        value = run();
        best = best.min(start.elapsed().as_secs_f64());
    }
    println!("{name}\t{:.0}\t{value:.6}", best * 1000.0);
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let (Some(file), Some(threads)) = (arguments.next(), arguments.next()) else {
        return eprintln!("compare_speed FILE THREADS (0 = all cores)");
    };
    parallel::set_threads(threads.parse().unwrap());
    let sound = audio::decode(&std::fs::read(file).unwrap()).unwrap();
    let end = sound.axis.xmax;
    for (name, method) in [
        ("pitch, default", PitchMethod::FilteredAc),
        ("pitch, raw cc", PitchMethod::RawCc),
    ] {
        let settings = PitchSettings::standard(method);
        time(name, 5, || {
            let pitch = pitch::analyse(&sound, &settings).unwrap();
            pitch.mean(0.0, end, PitchUnit::Hertz).unwrap()
        });
    }
    time("formants", 5, || {
        let formant = formant::analyse(&sound, &Default::default()).unwrap();
        formant.mean(1, 0.0, end).unwrap()
    });
    time("intensity", 5, || {
        let intensity = intensity::analyse(&sound, &Default::default()).unwrap();
        intensity.mean(0.0, end, Averaging::Energy).unwrap()
    });
    time("spectrogram", 5, || {
        std::hint::black_box(spectrogram::analyse(&sound, &Default::default()).unwrap());
        0.0
    });
    time("harmonicity", 5, || {
        let harmonicity = harmonicity::analyse(&sound, &Default::default()).unwrap();
        harmonicity.mean(0.0, end).unwrap()
    });
    for (name, fit) in [
        ("CPPS, Robust", TrendFit::Robust),
        ("CPPS, Least squares", TrendFit::LeastSquares),
        ("CPPS, Robust slow", TrendFit::RobustSlow),
    ] {
        let settings = CppsSettings {
            fit,
            ..Default::default()
        };
        time(name, 3, || cpps(&sound, &settings).unwrap());
    }
}
