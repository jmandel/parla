//! Formant filters and the intensity of formants against Praat: `parity/scripts/measure_formant_filter.praat`.
mod common;
use common::{expected, read_wav, recordings, Check};
use parla_core::{
    formant::{self, FormantSettings},
    formant_filter::{analyse, db, FormantFilterSettings},
    pitch::{self, PitchMethod, PitchSettings},
    spectrogram::{self, Spectrogram},
};

#[test]
fn agree_with_praat() {
    let mut axes = Check::new("frames and filters", 1e-9);
    let mut cells = Check::new("formant filter, dB", 1e-5);
    let mut points = Check::new("times of intensity points, s", 1e-9);
    let mut intensity = Check::new("intensity of a formant, dB/Hz", 1e-5);
    for name in recordings() {
        let sound = read_wav(&name);
        let mut filter: Option<Spectrogram> = None;
        let formant_settings = FormantSettings {
            time_step: Some(0.02),
            ..Default::default()
        };
        let formant = formant::analyse(&sound, &formant_settings).unwrap();
        let spectrogram = spectrogram::analyse(&sound, &Default::default()).unwrap();
        for line in &expected("formant_filter", &name) {
            let v = &line.values;
            let place = || format!("{name}, {} {:?}", line.key, &v[..v.len().min(9)]);
            match line.key.as_str() {
                "filter" => {
                    let settings = FormantFilterSettings {
                        window_length: v[0],
                        time_step: v[1],
                        first_frequency: v[2],
                        frequency_step: v[3],
                        max_frequency: v[4],
                        relative_bandwidth: v[5],
                    };
                    let pitch = PitchSettings {
                        time_step: Some(v[1]),
                        floor: v[6],
                        ceiling: v[7],
                        ..PitchSettings::standard(PitchMethod::RawAc)
                    };
                    let pitch = pitch::analyse(&sound, &pitch).unwrap();
                    let ours = analyse(&sound, &pitch, &settings).unwrap();
                    let own = [
                        ours.time.nx as f64,
                        ours.time.dx,
                        ours.time.x1,
                        ours.frequency.nx as f64,
                        ours.frequency.dx,
                        ours.frequency.x1,
                    ];
                    for (ours, praat) in own.into_iter().zip(&v[8..]) {
                        axes.absolute(ours, *praat, place);
                    }
                    filter = Some(ours);
                }
                "cell" => {
                    let filter = filter.as_ref().unwrap();
                    let power = filter.power[line.index(0) * filter.frequency.nx + line.index(1)];
                    cells.absolute(db(power), v[2], place);
                }
                "tier" => {
                    let ours = formant.intensity(line.index(0), &spectrogram).unwrap();
                    assert_eq!(ours.points.len(), (v.len() - 1) / 2, "{}", place());
                    for (ours, praat) in ours.points.iter().zip(v[1..].chunks(2)) {
                        points.absolute(ours.time, praat[0], place);
                        intensity.absolute(ours.value, praat[1], place);
                    }
                }
                other => panic!("unexpected line {other}"),
            }
        }
    }
    Check::finish_all([axes, cells, points, intensity]);
}

#[test]
fn unusual_settings_give_errors_not_panics() {
    let sound = read_wav("short");
    let pitch = pitch::analyse(&sound, &PitchSettings::standard(PitchMethod::RawAc)).unwrap();
    for x in [
        f64::NAN,
        f64::INFINITY,
        -1.0,
        0.0,
        1e-9,
        0.01,
        1.0,
        1e4,
        1e300,
    ] {
        for i in 0..6 {
            let mut settings = FormantFilterSettings::default();
            *[
                &mut settings.window_length,
                &mut settings.time_step,
                &mut settings.first_frequency,
                &mut settings.frequency_step,
                &mut settings.max_frequency,
                &mut settings.relative_bandwidth,
            ][i] = x;
            let _ = analyse(&sound, &pitch, &settings);
        }
    }
}
