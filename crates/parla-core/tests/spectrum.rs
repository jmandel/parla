//! Spectra against Praat: `parity/scripts/measure_spectrum.praat`.
mod common;
use common::{expected, read_wav, recordings, Check};
use parla_core::{
    spectrum::{self, Spectrum},
    Result, Sound,
};

fn of(sound: &Sound, fast: bool) -> Result<Spectrum> {
    match fast {
        true => spectrum::from_sound(sound),
        false => spectrum::exact(sound),
    }
}

#[test]
fn agrees_with_praat() {
    let mut db = Check::new("spectrum, dB", 1e-6);
    // Praat's own transform loses digits when the length has a large prime factor: for the 20457 = 3·3·2273
    // samples of praat_example it is 1e-9 from the exact Fourier sum in bin 127, where ours is within 1e-15.
    // The same loss shows in the band energies, below; ours agree with Parseval's theorem (last test).
    let mut bins = Check::new("spectrum, bins relative to the largest", 1e-8);
    let mut bands = Check::new("band energy relative to the total", 1e-7);
    let mut moments = Check::new("spectral moments", 1e-6);
    let mut back = Check::new("spectrum to sound", 1e-8);
    let mut axes = Check::new("spectrum axis", 1e-12);
    for name in recordings() {
        let sound = read_wav(&name);
        let lines = expected("spectrum", &name);
        for part in lines.split_inclusive(|l| l.key == "end") {
            let fast = part[0].index(0) == 1;
            let s = of(&sound, fast).unwrap();
            let place = || format!("{name}, fast {fast}");
            assert_eq!(s.axis.nx, part[0].index(1));
            axes.relative(s.axis.dx, part[0].values[2], place);
            axes.relative(s.axis.xmax, part[0].values[3], place);
            let resynthesis = s.to_sound();
            let total = s.band_energy(0.0, 0.0);
            let loudest = (0..s.axis.nx).map(|i| s.db(i)).fold(-300.0, f64::max);
            let largest = s.bins.iter().map(|b| b.norm()).fold(1e-300, f64::max);
            for line in &part[1..] {
                let v = &line.values;
                let place = || format!("{name}, fast {fast}, {} {}", line.key, v[0]);
                match line.key.as_str() {
                    "moments" => {
                        let ours = s.moments(v[0]);
                        moments.optional(ours.map(|m| m.centre_of_gravity), v[1], place);
                        moments.optional(ours.map(|m| m.standard_deviation), v[2], place);
                        moments.optional(ours.map(|m| m.skewness), v[3], place);
                        moments.optional(ours.map(|m| m.kurtosis), v[4], place);
                    }
                    "band" => {
                        let scale = total.max(1e-300);
                        bands.absolute(s.band_energy(v[0], v[1]) / scale, v[2] / scale, place);
                    }
                    "bin" => {
                        let i = line.index(0) - 1;
                        bins.absolute(s.bins[i].re / largest, v[1] / largest, place);
                        bins.absolute(s.bins[i].im / largest, v[2] / largest, place);
                        if v[3] > loudest - 100.0 {
                            db.absolute(s.db(i), v[3], place);
                        }
                    }
                    "sound" => {
                        assert_eq!(resynthesis.axis.nx, line.index(0));
                        axes.relative(resynthesis.sample_rate(), v[1], place);
                        axes.relative(resynthesis.axis.xmax, v[2], place);
                    }
                    "sample" => {
                        back.absolute(resynthesis.channels[0][line.index(0) - 1], v[1], place)
                    }
                    "end" => {}
                    other => panic!("unexpected line {other}"),
                }
            }
        }
    }
    Check::finish_all([db, bins, bands, moments, back, axes]);
}

#[test]
fn degenerate_sounds() {
    assert!(spectrum::from_sound(&Sound::new(8000.0, vec![vec![]])).is_err());
    for n in 1..6 {
        let x: Vec<f64> = (0..n).map(|i| 0.3 + i as f64).collect();
        for fast in [false, true] {
            let s = of(&Sound::new(8000.0, vec![x.clone()]), fast).unwrap();
            let back = s.to_sound();
            for (a, b) in x.iter().zip(&back.channels[0]) {
                assert!((a - b).abs() < 1e-12);
            }
            if !fast {
                assert_eq!(back.axis.nx, n);
            }
            s.moments(2.0);
            s.band_energy(100.0, 50.0);
        }
    }
}

#[test]
fn energy_equals_that_of_the_samples() {
    for name in recordings() {
        let sound = read_wav(&name).to_mono();
        let energy = sound.channels[0].iter().map(|x| x * x).sum::<f64>() * sound.axis.dx;
        for fast in [false, true] {
            let s = of(&sound, fast).unwrap();
            assert!((s.band_energy(0.0, 0.0) - energy).abs() <= 1e-13 * energy);
        }
    }
}
