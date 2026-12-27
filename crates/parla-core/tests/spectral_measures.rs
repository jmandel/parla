//! Bands and peaks of spectra; slope, peak and trend of long-term average spectra, and those of the voice alone.
mod common;

use common::{expected, read_wav, recordings, Check};
use parla_core::{
    ltas::{
        self, Band, LineFit, LtasAveraging, LtasMeasureSettings, TrendSettings, VoicedLtasSettings,
    },
    spectrum::{self, Ltas},
    Result, Sound,
};

/// Levels this far (dB) below the highest are only required to be as low in both, as for other spectra.
const RANGE: f64 = 100.0;

#[test]
fn agrees_with_praat() {
    let mut energy = Check::new("energy and density of bands (relative)", 1e-6);
    let mut differences = Check::new("differences between bands (dB)", 1e-6);
    let mut peak = Check::new("frequency of a peak (relative)", 1e-6);
    let mut level = Check::new("level of a peak (dB)", 1e-6);
    let mut measures = Check::new("slope and peak height of LTAS (dB)", 1e-6);
    let mut trends = Check::new("trend within its range (dB)", 1e-6);
    let mut line_check = Check::new("trend line (dB)", 1e-6);
    let mut voiced = Check::new("LTAS of the voice (dB)", 1e-6);
    for name in recordings() {
        let sound = read_wav(&name);
        let mut part = sound.clone();
        let mut spectrum = spectrum::from_sound(&part).unwrap();
        // The bandwidths of the general LTAS, in the order in which they come.
        let mut widths = [100.0, 61.7].into_iter();
        let mut ltas = spectrum::ltas(&part, 100.0).unwrap();
        let mut range = String::new();
        for line in expected("spectral_measures", &name) {
            let v = &line.values;
            let place = || format!("{name} {range} {} {:?}", line.key, &v[..v.len().min(9)]);
            let db = |check: &mut Check, ours: Option<f64>, praat: f64| match ours {
                None => assert!(praat.is_nan(), "{}", place()),
                Some(ours) => check.absolute(ours, praat, place),
            };
            let key = line.key.split(' ').collect::<Vec<_>>();
            match key[..] {
                ["range"] => {
                    range = format!("{v:?}");
                    part = sound.part(v[0], v[1]).unwrap();
                    spectrum = spectrum::from_sound(&part).unwrap();
                    widths = [100.0, 61.7].into_iter();
                }
                ["bands"] => {
                    let (low, high) = (Band::new(v[2], v[3]), Band::new(v[4], v[5]));
                    energy.relative(spectrum.band_energy(v[0], v[1]), v[6], place);
                    energy.optional(spectrum.band_density(v[0], v[1]), v[7], place);
                    db(
                        &mut differences,
                        spectrum.band_energy_difference(low, high),
                        v[8],
                    );
                    db(
                        &mut differences,
                        spectrum.band_density_difference(low, high),
                        v[9],
                    );
                }
                ["peak"] => {
                    let ours = spectrum.nearest_peak(v[0]);
                    peak.optional(ours.map(|p| p.0), v[1], place);
                    db(&mut level, ours.map(|p| p.1), v[2]);
                }
                ["averaging", how] => {
                    let averaging = match how {
                        "energy" => {
                            ltas = spectrum::ltas(&part, widths.next().unwrap()).unwrap();
                            LtasAveraging::Energy
                        }
                        "sones" => LtasAveraging::Sones,
                        _ => LtasAveraging::Db,
                    };
                    let s = LtasMeasureSettings::default();
                    let other = (Band::new(130.0, 777.0), Band::new(1500.0, 3210.0));
                    let ours = [
                        ltas.slope(s.low, s.high, averaging),
                        ltas.slope(other.0, other.1, averaging),
                        ltas.local_peak_height(s.environment, s.peak, averaging),
                        ltas.local_peak_height(
                            Band::new(100.0, 2000.0),
                            Band::new(400.0, 950.0),
                            averaging,
                        ),
                    ];
                    for (ours, praat) in ours.into_iter().zip(v) {
                        db(&mut measures, ours, *praat);
                    }
                }
                ["trend", scale, fit] => {
                    let settings = TrendSettings {
                        band: Band::new(v[0], v[1]),
                        logarithmic: scale == "2",
                        fit: if fit == "1" {
                            LineFit::LeastSquares
                        } else {
                            LineFit::Robust
                        },
                    };
                    let ours = ltas.trend(&settings).unwrap();
                    // A difference of the slope counts as what it does to the level at the ends of the range.
                    for f in v[..2]
                        .iter()
                        .map(|f| if scale == "2" { f.log10() } else { *f })
                    {
                        trends.absolute(ours.offset + ours.slope * f, v[3] + v[2] * f, place);
                    }
                }
                ["line"] => {
                    let ours = ltas.trend_line(&TrendSettings::LINE).unwrap();
                    line_check.absolute(ours.db[0], v[0], place);
                    line_check.absolute(ours.db[39], v[1], place);
                }
                [what, ..] => {
                    let settings = VoicedLtasSettings {
                        pitch_floor: v[0],
                        pitch_ceiling: v[1],
                        max_frequency: v[2],
                        bandwidth: v[3],
                        shortest_period: v[4],
                        longest_period: v[5],
                        max_period_factor: v[6],
                        harmonics: v[7] as usize,
                    };
                    let ours = match what {
                        "voiced" => ltas::voiced(&part, &settings),
                        "harmonics" => ltas::harmonics(&part, &settings),
                        _ => panic!("{}", line.key),
                    };
                    if key.len() == 2 {
                        assert!(ours.is_err(), "{}", place());
                        continue;
                    }
                    let (ours, praat) = (ours.unwrap(), &v[9..]);
                    assert_eq!(
                        (ours.axis.xmax, ours.db.len()),
                        (v[8], praat.len()),
                        "{}",
                        place()
                    );
                    assert_eq!(ours.axis.nx, praat.len());
                    let lowest = praat.iter().copied().fold(f64::MIN, f64::max) - RANGE;
                    for (ours, praat) in ours.db.iter().zip(praat) {
                        voiced.absolute(ours.max(lowest), praat.max(lowest), place);
                    }
                }
                _ => panic!("{}", line.key),
            }
        }
    }
    Check::finish_all([
        energy,
        differences,
        peak,
        level,
        measures,
        trends,
        line_check,
        voiced,
    ]);
}

#[test]
fn odd_settings_give_results_or_errors() {
    let odd = [
        0.0,
        -1.0,
        1e-300,
        0.5,
        100.0,
        7000.0,
        1e300,
        f64::NAN,
        f64::INFINITY,
    ];
    let voice = read_wav("voice_low").part(0.1, 0.4).unwrap();
    for sound in [
        voice,
        Sound::new(8000.0, vec![vec![0.0; 300]; 2]),
        Sound::new(8000.0, vec![vec![0.3]]),
    ] {
        let spectrum = spectrum::from_sound(&sound).unwrap();
        let general = spectrum::ltas(&sound, 1000.0);
        for a in odd {
            for b in odd {
                let band = Band::new(a, b);
                let _ = spectrum.nearest_peak(a);
                for ours in [
                    spectrum.band_density(a, b),
                    spectrum.band_density_difference(band, Band::new(b, a)),
                ] {
                    assert!(ours.is_none_or(|x| !x.is_nan()));
                }
                if let Ok(ltas) = &general {
                    let _ = ltas.slope(band, Band::new(b, a), LtasAveraging::Sones);
                    let _ = ltas.local_peak_height(
                        Band::new(0.0, a),
                        Band::new(1.0, b),
                        LtasAveraging::Energy,
                    );
                    for fit in [LineFit::Robust, LineFit::LeastSquares] {
                        let _ = ltas.trend_line(&TrendSettings {
                            band,
                            logarithmic: true,
                            fit,
                        });
                    }
                }
                let s = VoicedLtasSettings::default;
                for settings in [
                    VoicedLtasSettings {
                        pitch_floor: a,
                        pitch_ceiling: b,
                        ..s()
                    },
                    VoicedLtasSettings {
                        max_frequency: a,
                        bandwidth: b,
                        ..s()
                    },
                    VoicedLtasSettings {
                        shortest_period: a,
                        longest_period: b,
                        ..s()
                    },
                    VoicedLtasSettings {
                        max_period_factor: a,
                        harmonics: b as usize,
                        ..s()
                    },
                ] {
                    let check = |ltas: Result<Ltas>| {
                        if let Ok(ltas) = ltas {
                            assert!(ltas.db.iter().all(|x| !x.is_nan()));
                        }
                    };
                    check(ltas::voiced(&sound, &settings));
                    check(ltas::harmonics(&sound, &settings));
                }
            }
        }
    }
}
