//! The long-term average spectrum of a voice, and measurements of any: Ltas.cpp, by Paul Boersma, and
//! Ltas_extensions.cpp, by David Weenink.
use crate::{
    elementary::sin_cos,
    pitch::{self, PitchMethod, PitchSettings},
    pulses,
    spectrum::Ltas,
    theil::{least_squares, Median, MedianSlope},
    track::Track,
    Error, Result, Sampled, Sound,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// Hz.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub from: f64,
    pub to: f64,
}

impl Band {
    pub const fn new(from: f64, to: f64) -> Self {
        Band { from, to }
    }
}

/// "To Ltas (pitch-corrected)": from the spectra of single periods, so that the harmonics do not show.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoicedLtasSettings {
    pub pitch_floor: f64,
    pub pitch_ceiling: f64,
    pub max_frequency: f64,
    pub bandwidth: f64,
    pub shortest_period: f64,
    pub longest_period: f64,
    pub max_period_factor: f64,
    /// For "To Ltas (only harmonics)": how many.
    pub harmonics: usize,
}

impl Default for VoicedLtasSettings {
    fn default() -> Self {
        VoicedLtasSettings {
            pitch_floor: 75.0,
            pitch_ceiling: 600.0,
            max_frequency: 5000.0,
            bandwidth: 100.0,
            shortest_period: 0.0001,
            longest_period: 0.02,
            max_period_factor: 1.3,
            harmonics: 20,
        }
    }
}

/// How the levels of several bands are averaged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LtasAveraging {
    Energy,
    Sones,
    Db,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LineFit {
    LeastSquares,
    /// Theil's: the median of slopes.
    Robust,
}

/// A line through the levels: "Report spectral trend", which once was "Report spectral tilt".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendSettings {
    pub band: Band,
    /// The line is straight over the logarithm of the frequency.
    pub logarithmic: bool,
    pub fit: LineFit,
}

impl Default for TrendSettings {
    fn default() -> Self {
        TrendSettings {
            band: Band::new(100.0, 5000.0),
            logarithmic: false,
            fit: LineFit::Robust,
        }
    }
}

impl TrendSettings {
    /// "Compute trend line".
    pub const LINE: Self = TrendSettings {
        band: Band::new(600.0, 4000.0),
        logarithmic: false,
        fit: LineFit::LeastSquares,
    };
}

/// "Get slope", "Get local peak height" and "Report spectral trend".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LtasMeasureSettings {
    /// Pitch-corrected, as `VoicedLtasSettings` say; otherwise of everything, with `bandwidth`.
    pub voiced: bool,
    pub bandwidth: f64,
    pub averaging: LtasAveraging,
    pub low: Band,
    pub high: Band,
    pub environment: Band,
    pub peak: Band,
    pub trend: TrendSettings,
}

impl Default for LtasMeasureSettings {
    fn default() -> Self {
        LtasMeasureSettings {
            voiced: false,
            bandwidth: crate::spectrum::LTAS_BANDWIDTH,
            averaging: LtasAveraging::Energy,
            low: Band::new(0.0, 1000.0),
            high: Band::new(1000.0, 4000.0),
            environment: Band::new(1700.0, 4200.0),
            peak: Band::new(2400.0, 3200.0),
            trend: TrendSettings::default(),
        }
    }
}

/// More would only take long.
const MOST_BANDS: f64 = 1e6;

/// "To Ltas (pitch-corrected)".
pub fn voiced(sound: &Sound, settings: &VoicedLtasSettings) -> Result<Ltas> {
    let &VoicedLtasSettings {
        max_frequency,
        bandwidth,
        ..
    } = settings;
    let bands = (max_frequency / bandwidth).floor();
    if !(bandwidth > 0.0 && (1.0..=MOST_BANDS).contains(&bands)) {
        return Err(Error::Setting(
            "The bandwidth should be greater than 0 and not more than the maximum frequency."
                .into(),
        ));
    }
    let band = |frequency: f64| (frequency / bandwidth).ceil();
    let mut energies = vec![(0.0, 0usize); bands as usize];
    periods(sound, settings, |period| {
        for (bin, energy) in Energies::new(period).enumerate() {
            let band = band(bin as f64 * period.bin_width());
            if band > bands {
                break;
            }
            // Praat leaves out the constant pressure.
            if let Some(i) = (band as usize).checked_sub(1) {
                energies[i].0 += energy;
                energies[i].1 += 1;
            }
        }
    })?;
    let all: usize = energies.iter().map(|e| e.1).sum();
    let per_band = all as f64 / bands;
    let duration = sound.axis.xmax - sound.axis.xmin;
    let level = |&(energy, count): &(f64, usize)| {
        let power = energy / count as f64 * per_band / bandwidth / duration;
        (count > 0).then(|| 10.0 * (power / 4.0e-10).log10())
    };
    let known: Vec<Option<f64>> = energies.iter().map(level).collect();
    let axis = Sampled {
        xmin: 0.0,
        xmax: max_frequency,
        nx: known.len(),
        dx: bandwidth,
        x1: 0.5 * bandwidth,
    };
    if known.iter().all(Option::is_none) {
        return Err(Error::Analysis(
            "There is no energy in any band up to the maximum frequency.".into(),
        ));
    }
    Ok(Ltas {
        db: filled(&axis, known),
        axis,
    })
}

/// Bands without energies lie on a line between their neighbours; one that was filled counts as a neighbour.
fn filled(axis: &Sampled, known: Vec<Option<f64>>) -> Vec<f64> {
    let mut db: Vec<f64> = Vec::with_capacity(known.len());
    for (i, level) in known.iter().enumerate() {
        let left = i.checked_sub(1).and_then(|i| Some((i, *db.get(i)?)));
        let right = || {
            let mut later = known.iter().enumerate().skip(i + 1);
            later.find_map(|(i, level)| Some((i, (*level)?)))
        };
        db.push(match (*level, left) {
            (Some(level), _) => level,
            (None, None) => right().map_or(f64::NAN, |r| r.1),
            (None, Some((l, before))) => match right() {
                None => before,
                Some((r, after)) => {
                    let (x, x1, x2) = (axis.x(i), axis.x(l), axis.x(r));
                    ((x2 - x) * before + (x - x1) * after) / (x2 - x1)
                }
            },
        });
    }
    db
}

/// "To Ltas (only harmonics)": the level of each harmonic in dB re 20 µPa. Value `h` is for harmonic `h`, so the first
/// is for the constant pressure.
pub fn harmonics(sound: &Sound, settings: &VoicedLtasSettings) -> Result<Ltas> {
    let count = settings.harmonics;
    if count == 0 || count as f64 > MOST_BANDS {
        return Err(Error::Setting(
            "The number of harmonics should be at least 1.".into(),
        ));
    }
    let mut energies = vec![0.0; count];
    periods(sound, settings, |period| {
        for (sum, energy) in energies.iter_mut().zip(Energies::new(period)) {
            *sum += energy;
        }
    })?;
    let duration = sound.axis.xmax - sound.axis.xmin;
    let level = |&energy: &f64| {
        if energy == 0.0 {
            -300.0
        } else {
            10.0 * (energy / duration / 4.0e-10).log10()
        }
    };
    Ok(Ltas {
        axis: Sampled {
            xmin: 0.0,
            xmax: count as f64,
            nx: count,
            dx: 1.0,
            x1: 0.5,
        },
        db: energies.iter().map(level).collect(),
    })
}

/// The samples around one pulse, up to halfway the pulses beside it.
struct Period {
    samples: Vec<f64>,
    dx: f64,
}

impl Period {
    /// Of its spectrum, Hz. Its rounding decides to which of two bands a bin on their border belongs.
    fn bin_width(&self) -> f64 {
        1.0 / (self.dx * self.samples.len() as f64)
    }
}

fn periods(
    sound: &Sound,
    settings: &VoicedLtasSettings,
    mut take: impl FnMut(&Period),
) -> Result<()> {
    if settings.max_period_factor <= 0.0 || settings.max_period_factor.is_nan() {
        return Err(Error::Setting(
            "The maximum period factor should be greater than 0.".into(),
        ));
    }
    let how = PitchSettings {
        floor: settings.pitch_floor,
        ceiling: settings.pitch_ceiling,
        ..PitchSettings::standard(PitchMethod::RawAc)
    };
    let pulses = pulses::from_sound_and_pitch(sound, &pitch::analyse(sound, &how)?);
    let lengths = settings.shortest_period..=settings.longest_period;
    let mut any = false;
    for w in pulses.times.windows(3) {
        let [before, time, after] = [w[0], w[1], w[2]];
        let (left, right) = (time - before, after - time);
        let factor = if left > right {
            left / right
        } else {
            right / left
        };
        let fits = lengths.contains(&left) && lengths.contains(&right);
        if !fits || factor > settings.max_period_factor {
            continue;
        }
        any = true;
        if let Some(part) = sound.part(time - 0.5 * left, time + 0.5 * right) {
            take(&Period {
                samples: (0..part.axis.nx).map(|i| part.mono(i)).collect(),
                dx: part.axis.dx,
            });
        }
    }
    if any {
        Ok(())
    } else {
        Err(Error::Analysis(
            "There are no periods of a voice in this range.".into(),
        ))
    }
}

/// The energy in each bin of the spectrum of a period, from 0 Hz up. Few are needed of a short sound, so each is
/// computed by itself.
struct Energies<'a> {
    period: &'a Period,
    /// Cosines and sines of all multiples of the lowest frequency.
    circle: Vec<(f64, f64)>,
    bin: usize,
}

impl<'a> Energies<'a> {
    fn new(period: &'a Period) -> Self {
        let n = period.samples.len();
        let point = |i: usize| {
            let (sin, cos) = sin_cos(TAU * i as f64 / n as f64);
            (cos, sin)
        };
        Energies {
            period,
            circle: (0..n).map(point).collect(),
            bin: 0,
        }
    }
}

impl Iterator for Energies<'_> {
    type Item = f64;

    fn next(&mut self) -> Option<f64> {
        let samples = &self.period.samples;
        let n = samples.len();
        if n == 0 || self.bin > n / 2 {
            return None;
        }
        let (mut re, mut im, mut place) = (0.0, 0.0, 0);
        for x in samples {
            let (cos, sin) = self.circle[place];
            re += x * cos;
            im += x * sin;
            place += self.bin;
            if place >= n {
                place -= n;
            }
        }
        self.bin += 1;
        let dx = self.period.dx;
        let (re, im) = (re * dx, im * dx);
        Some((re * re + im * im) * 2.0 * self.period.bin_width())
    }
}

/// `offset + slope * f`, or with a logarithmic scale `offset + slope * log10(f)`: dB, and dB/Hz or dB/decade.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Trend {
    pub slope: f64,
    pub offset: f64,
}

/// The averaging and the bands belong to Praat's commands; see `LtasMeasureSettings` for its standard values.
impl Ltas {
    /// Mean of a band, in dB, or in the unit of the averaging.
    fn mean(&self, band: Band, averaging: LtasAveraging) -> Option<f64> {
        let convert = |db: f64| match averaging {
            LtasAveraging::Energy => 10f64.powf(0.1 * db),
            LtasAveraging::Sones => 2f64.powf(0.1 * db),
            LtasAveraging::Db => db,
        };
        let track = Track {
            axis: &self.axis,
            value: |i: usize| self.db.get(i).copied().map(convert),
        };
        track.mean(band.from, band.to, false)
    }

    /// dB, `high` minus `low`: "Get slope".
    pub fn slope(&self, low: Band, high: Band, averaging: LtasAveraging) -> Option<f64> {
        let (low, high) = (self.mean(low, averaging)?, self.mean(high, averaging)?);
        difference(high, low, averaging)
    }

    /// dB, of a peak above what lies around it: "Get local peak height". `None` if the peak does not lie inside the
    /// environment.
    pub fn local_peak_height(
        &self,
        environment: Band,
        peak: Band,
        averaging: LtasAveraging,
    ) -> Option<f64> {
        if !(environment.from < peak.from && peak.from < peak.to && peak.to < environment.to) {
            return None;
        }
        let below = self.mean(Band::new(environment.from, peak.from), averaging)?;
        let above = self.mean(Band::new(peak.to, environment.to), averaging)?;
        let peak = self.mean(peak, averaging)?;
        difference(peak, 0.5 * (below + above), averaging)
    }

    /// "Report spectral trend". `from >= to` means all frequencies.
    pub fn trend(&self, settings: &TrendSettings) -> Result<Trend> {
        let TrendSettings {
            band,
            logarithmic,
            fit,
        } = *settings;
        let bins = match self.axis.part(band.from, band.to) {
            Some((from, to)) => self.axis.window(from, to),
            None => 0..0,
        };
        if bins.len() < 2 {
            return Err(Error::Setting(
                "There should be at least two bands in the frequency range of the trend.".into(),
            ));
        }
        let x = bins.clone().map(|i| scale(self.axis.x(i), logarithmic));
        let (x, y): (Vec<f64>, _) = (x.collect(), &self.db[bins]);
        let (slope, offset) = match fit {
            LineFit::LeastSquares => least_squares(&x, y),
            LineFit::Robust if x.len() == 2 => {
                let slope = (y[1] - y[0]) / (x[1] - x[0]);
                (slope, y[0] - slope * x[0])
            }
            LineFit::Robust => MedianSlope::new(x).fit(y, Median::HalfRange),
        };
        Ok(Trend { slope, offset })
    }

    /// The trend in every band: with `TrendSettings::LINE`, "Compute trend line".
    pub fn trend_line(&self, settings: &TrendSettings) -> Result<Ltas> {
        let trend = self.trend(settings)?;
        let level = |i| trend.offset + trend.slope * scale(self.axis.x(i), settings.logarithmic);
        Ok(Ltas {
            axis: self.axis,
            db: (0..self.axis.nx).map(level).collect(),
        })
    }
}

fn scale(frequency: f64, logarithmic: bool) -> f64 {
    if logarithmic {
        frequency.log10()
    } else {
        frequency
    }
}

/// In dB.
fn difference(high: f64, low: f64, averaging: LtasAveraging) -> Option<f64> {
    let db = match averaging {
        LtasAveraging::Energy => 10.0 * (high / low).log10(),
        LtasAveraging::Sones => 10.0 * (high / low).log2(),
        LtasAveraging::Db => high - low,
    };
    db.is_finite().then_some(db)
}
