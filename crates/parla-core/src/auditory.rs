//! Spectrograms as the ear divides them, and MFCC: Sound_and_Spectrogram_extensions.cpp, Spectrogram_extensions.cpp and
//! Sound_to_MFCC.cpp, by David Weenink; Sound_to_Cochleagram.cpp and Spectrum_to_Excitation.cpp, by Paul Boersma.
use crate::{
    elementary::{cos, exp, log10, mel_to_hertz},
    fftpack::Fftpack,
    longdouble::LongSums,
    lpc::erfc,
    pairwise,
    parallel::map_ranges,
    Error, Result, Sampled, Sound,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, SQRT_2, TAU};
use std::ops::Range;

/// Filters for "To BarkSpectrogram" (in bark) and "To MelSpectrogram" (in mel).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterBankSettings {
    /// The effective length: the Gaussian window itself is twice as long.
    pub window_length: f64,
    pub time_step: f64,
    /// Centre of the first filter.
    pub first: f64,
    /// Between the centres.
    pub spacing: f64,
    /// `None` = half the sampling frequency.
    pub highest: Option<f64>,
}

impl FilterBankSettings {
    pub const BARK: Self = FilterBankSettings {
        window_length: 0.015,
        time_step: 0.005,
        first: 1.0,
        spacing: 1.0,
        highest: None,
    };
    pub const MEL: Self = FilterBankSettings {
        first: 100.0,
        spacing: 100.0,
        ..Self::BARK
    };
}

/// "To Cochleagram".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CochleagramSettings {
    pub time_step: f64,
    /// Width of a band in bark.
    pub resolution: f64,
    /// Of the Hann window.
    pub window_length: f64,
    /// Seconds in which the ear recovers from a sound; 0 = at once.
    pub forward_masking: f64,
}

impl Default for CochleagramSettings {
    fn default() -> Self {
        CochleagramSettings {
            time_step: 0.01,
            resolution: 0.1,
            window_length: 0.03,
            forward_masking: 0.03,
        }
    }
}

/// "To MFCC".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MfccSettings {
    /// Fewer if there are not more filters.
    pub coefficients: usize,
    /// In mel.
    #[serde(flatten)]
    pub filters: FilterBankSettings,
}

impl Default for MfccSettings {
    fn default() -> Self {
        MfccSettings {
            coefficients: 12,
            filters: FilterBankSettings::MEL,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AuditorySettings {
    Bark(FilterBankSettings),
    Mel(FilterBankSettings),
    Cochleagram(CochleagramSettings),
}

/// The standard settings of each kind.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct AuditoryDefaults {
    pub bark: AuditorySettings,
    pub mel: AuditorySettings,
    pub cochleagram: AuditorySettings,
}

impl Default for AuditoryDefaults {
    fn default() -> Self {
        AuditoryDefaults {
            bark: AuditorySettings::Bark(FilterBankSettings::BARK),
            mel: AuditorySettings::Mel(FilterBankSettings::MEL),
            cochleagram: AuditorySettings::Cochleagram(Default::default()),
        }
    }
}

/// More would only take long, and memory.
const MOST_BANDS: f64 = 1000.0;
const MOST_CELLS: f64 = (1 << 27) as f64;

/// Bands of hearing over time.
#[derive(Debug, Clone, PartialEq)]
pub struct AuditorySpectrogram {
    pub time: Sampled,
    /// In bark or mel.
    pub bands: Sampled,
    /// The centre of each band in Hz.
    pub hertz: Vec<f64>,
    /// `values[frame * bands.nx + band]`: Pa²/Hz, or in a cochleagram, phon.
    pub values: Vec<f64>,
    is_power: bool,
}

impl AuditorySpectrogram {
    /// The value to draw: dB re 20 µPa, -300 for none; or in a cochleagram, phon.
    pub fn level(&self, frame: usize, band: usize) -> f64 {
        let value = self.values[frame * self.bands.nx + band];
        match self.is_power {
            true => decibels(value),
            false => value,
        }
    }

    /// The highest level.
    pub fn maximum(&self) -> f64 {
        let highest = self.values.iter().copied().fold(0.0, f64::max);
        match self.is_power {
            true => decibels(highest),
            false => highest,
        }
    }
}

pub fn analyse(sound: &Sound, settings: &AuditorySettings) -> Result<AuditorySpectrogram> {
    match settings {
        AuditorySettings::Bark(settings) => bark_spectrogram(sound, settings),
        AuditorySettings::Mel(settings) => mel_spectrogram(sound, settings),
        AuditorySettings::Cochleagram(settings) => cochleagram(sound, settings),
    }
}

/// "To BarkSpectrogram", with the filters of Sekey and Hanson. Of the first channel, as in Praat.
pub fn bark_spectrogram(
    sound: &Sound,
    settings: &FilterBankSettings,
) -> Result<AuditorySpectrogram> {
    let highest = hertz_to_bark(0.5 / sound.axis.dx);
    let bank = Bank::new(settings, highest, 0.0)?;
    filtered::<false>(sound, settings, &bank, bark_to_hertz, |bins, centre| {
        let weight = |bin: usize| {
            let distance = centre - hertz_to_bark(bins.x(bin)) - 0.215;
            10f64.powf(0.7 - 0.75 * distance - 1.75 * (0.196 + distance * distance).sqrt())
        };
        Filter {
            first_bin: 0,
            weights: (0..bins.nx).map(weight).collect(),
        }
    })
}

/// "To MelSpectrogram", with triangular filters. Of the first channel, as in Praat.
pub fn mel_spectrogram(
    sound: &Sound,
    settings: &FilterBankSettings,
) -> Result<AuditorySpectrogram> {
    let highest = hertz_to_mel(0.5 / sound.axis.dx);
    let bank = Bank::new(settings, highest, hertz_to_mel(100.0))?;
    let spacing = settings.spacing;
    filtered::<true>(sound, settings, &bank, mel_to_hertz, |bins, centre| {
        let [low, middle, high] = [
            (centre - spacing).max(0.0),
            centre,
            // Hz where mel is meant, as in Praat.
            (centre + spacing).min(bins.xmax),
        ]
        .map(mel_to_hertz);
        let range = bins.window(low, high);
        let weight = |bin: usize| {
            let f = bins.x(bin);
            if f > low && f < high {
                if f < middle {
                    (f - low) / (middle - low)
                } else {
                    (high - f) / (high - middle)
                }
            } else {
                0.0
            }
        };
        Filter {
            first_bin: range.start,
            weights: range.map(weight).collect(),
        }
    })
}

/// Mel-frequency cepstral coefficients.
#[derive(Debug, Clone, PartialEq)]
pub struct Mfcc {
    pub axis: Sampled,
    /// Per frame, without the one for the energy.
    pub coefficients: usize,
    /// `values[frame * (coefficients + 1) + k]`; `k = 0` is the energy, Praat's c0.
    pub values: Vec<f64>,
}

impl Mfcc {
    /// The energy, and then the coefficients.
    pub fn frames(&self) -> std::slice::ChunksExact<'_, f64> {
        self.values.chunks_exact(self.coefficients + 1)
    }
}

/// `Sound_to_MFCC`: the cosine transform of the levels in dB of a mel spectrogram.
pub fn mfcc(sound: &Sound, settings: &MfccSettings) -> Result<Mfcc> {
    let mel = mel_spectrogram(sound, &settings.filters)?;
    let filters = mel.bands.nx;
    let coefficients = settings.coefficients.min(filters - 1);
    if coefficients == 0 {
        return Err(Error::Setting(
            "There should be at least one coefficient, and more filters than that.".into(),
        ));
    }
    let cosines: Vec<Vec<f64>> = (0..=coefficients)
        .map(|k| {
            (1..=filters)
                .map(|i| cos(PI * k as f64 * (i as f64 - 0.5) / filters as f64))
                .collect()
        })
        .collect();
    let compute = |frames: Range<usize>| -> Result<Vec<f64>> {
        let mut values = Vec::with_capacity(frames.len() * cosines.len());
        for frame in frames {
            let levels: Vec<f64> = (0..filters).map(|i| mel.level(frame, i)).collect();
            let levels = pairwise::Scaled::new(&levels);
            let inner = |cosines: &Vec<f64>| levels.inner(&pairwise::Scaled::new(cosines));
            values.extend(cosines.iter().map(inner));
        }
        Ok(values)
    };
    Ok(Mfcc {
        axis: mel.time,
        coefficients,
        values: map_ranges(mel.time.nx, 512, compute)?.concat(),
    })
}

fn hertz_to_bark(hertz: f64) -> f64 {
    let r = hertz / 650.0;
    7.0 * (r + (1.0 + r * r).sqrt()).ln()
}

fn bark_to_hertz(bark: f64) -> f64 {
    650.0 * (bark / 7.0).sinh()
}

fn hertz_to_mel(hertz: f64) -> f64 {
    2595.0 * log10(1.0 + hertz / 700.0)
}

/// The centres of the filters.
struct Bank {
    axis: Sampled,
}

impl Bank {
    /// `lowest` is where the first filter goes if the highest one would lie below it.
    fn new(settings: &FilterBankSettings, nyquist: f64, lowest: f64) -> Result<Bank> {
        let FilterBankSettings {
            first,
            spacing,
            highest,
            ..
        } = *settings;
        if !(first > 0.0 && spacing > 0.0 && first.is_finite() && spacing.is_finite()) {
            return Err(Error::Setting(
                "The place of the first filter and the distance between them should be greater than 0."
                    .into(),
            ));
        }
        let given = highest.filter(|&h| h > 0.0 && h < nyquist);
        let (first, highest) = match given.unwrap_or(nyquist) {
            highest if highest <= first && lowest > 0.0 => (lowest, nyquist),
            highest => (first, highest),
        };
        let count = ((highest - first) / spacing + 0.5).floor();
        if count.is_nan() || count < 1.0 {
            return Err(Error::Setting(
                "There is no room for a filter between the first and the highest frequency.".into(),
            ));
        }
        if count > MOST_BANDS {
            return Err(Error::Setting(
                "The distance between the filters is too small.".into(),
            ));
        }
        Ok(Bank {
            axis: Sampled {
                xmin: 0.0,
                xmax: highest,
                nx: count as usize,
                dx: spacing,
                x1: first,
            },
        })
    }
}

/// Weights for the bins of the spectrum, from `first_bin` on.
struct Filter {
    first_bin: usize,
    weights: Vec<f64>,
}

/// Frames that are computed side by side.
const TOGETHER: usize = 4;

/// The power that each filter lets through in each frame. If it has to be `EXACT`, the arithmetic is Praat's to the
/// last bit: aligning words needs that, see `align::mfcc`.
fn filtered<const EXACT: bool>(
    sound: &Sound,
    settings: &FilterBankSettings,
    bank: &Bank,
    to_hertz: fn(f64) -> f64,
    filter: impl Fn(&Sampled, f64) -> Filter,
) -> Result<AuditorySpectrogram> {
    let samples = sound.channels.first().map_or(&[][..], |c| c);
    let (width, step) = (settings.window_length, settings.time_step);
    if !(width > 0.0 && step > 0.0 && width.is_finite() && step.is_finite()) {
        return Err(Error::Setting(
            "The window length and the time step should be greater than 0.".into(),
        ));
    }
    let bands = bank.axis;
    if sound.axis.duration() / step * bands.nx as f64 > MOST_CELLS {
        return Err(Error::Setting(
            "The time step or the distance between the filters is too small.".into(),
        ));
    }
    let rate = 1.0 / sound.axis.dx;
    let window_length = 2.0 * width;
    let time = sound.axis.short_term_frames(window_length, step)?;
    // `round`, away from 0.
    let size = (window_length * rate).round() as usize;
    if size < 2 {
        return Err(Error::Setting(format!(
            "The window is too short for a sampling frequency of {rate:.0} Hz."
        )));
    }
    let window = gaussian(size);
    let correction = window_correction(size);
    let n = size.next_power_of_two();
    let dx = 1.0 / rate;
    let bins = Sampled {
        xmin: 0.0,
        xmax: 0.5 / dx,
        nx: n / 2 + 1,
        dx: 1.0 / (dx * n as f64),
        x1: 0.0,
    };
    let filters: Vec<Filter> = (0..bands.nx).map(|i| filter(&bins, bands.x(i))).collect();
    // The factor 2 is for negative frequencies.
    let scale = 2.0 * (1.0 / (dx * n as f64)) / window_length;

    let compute = |frames: Range<usize>| -> Result<Vec<f64>> {
        let mut fft = Fftpack::new(n);
        let mut data = vec![0.0; n];
        let mut powers = vec![[0.0; TOGETHER]; n / 2 + 1];
        let mut result = vec![0.0; frames.len() * bands.nx];
        for first in frames.clone().step_by(TOGETHER) {
            let lanes = TOGETHER.min(frames.end - first);
            for (lane, frame) in (first..first + lanes).enumerate() {
                let start = time.x(frame) - window_length / 2.0;
                let start = sound.axis.nearest_index(start);
                data.clear();
                data.extend(window.iter().zip(start..).map(|(w, i)| {
                    let sample = usize::try_from(i).ok().and_then(|i| samples.get(i));
                    sample.copied().unwrap_or(0.0) * w
                }));
                data.resize(n, 0.0);
                fft.forward(&mut data);
                power(&data, dx, scale, |bin, power| powers[bin][lane] = power);
            }
            for (band, filter) in filters.iter().enumerate() {
                let powers = filter.weights.iter().zip(&powers[filter.first_bin..]);
                let values = if EXACT {
                    let mut sums = LongSums::<TOGETHER>::new();
                    powers.for_each(|(weight, power)| sums.add(power.map(|p| weight * p)));
                    sums.values()
                } else {
                    let mut sums = [0.0; TOGETHER];
                    for (weight, power) in powers {
                        for lane in 0..TOGETHER {
                            sums[lane] += weight * power[lane];
                        }
                    }
                    sums
                };
                for (lane, value) in values.iter().take(lanes).enumerate() {
                    let frame = first + lane - frames.start;
                    result[frame * bands.nx + band] = value / correction;
                }
            }
        }
        Ok(result)
    };
    Ok(AuditorySpectrogram {
        time,
        bands,
        hertz: (0..bands.nx).map(|i| to_hertz(bands.x(i))).collect(),
        values: map_ranges(time.nx, 128, compute)?.concat(),
        is_power: true,
    })
}

/// `kSound_windowShape::GAUSSIAN_2`.
fn gaussian(n: usize) -> Vec<f64> {
    let middle = 0.5 * (n + 1) as f64;
    let edge = exp(-12.0);
    let factor = 1.0 / (1.0 - edge);
    (1..=n)
        .map(|i| {
            let phase = (i as f64 - middle) / n as f64;
            (exp(-48.0 * phase * phase) - edge) * factor
        })
        .collect()
}

/// `Sound_to_Spectrum_power`, from the transform.
#[inline(always)]
fn power(data: &[f64], dx: f64, scale: f64, mut set: impl FnMut(usize, f64)) {
    let power = |re: f64, im: f64| {
        let (re, im) = (re * dx, im * dx);
        scale * (re * re + im * im)
    };
    let n = data.len();
    set(0, power(data[0], 0.0) * 0.5);
    let pairs = data[1..].as_chunks::<2>().0;
    for (i, &[re, im]) in pairs.iter().enumerate() {
        set(i + 1, power(re, im));
    }
    set(n / 2, power(data[n - 1], 0.0) * 0.5);
}

/// `_Spectrogram_windowCorrection`: the mean square of the window.
fn window_correction(size: usize) -> f64 {
    let n = size as f64;
    let sqrt_pi = 1.772_453_850_905_516; // the square root of `PI` has another last bit
    let sqrt_3 = 3f64.sqrt();
    let e12 = exp(-12.0);
    let denominator = (e12 - 1.0) * (e12 - 1.0) * 24.0 * (n - 1.0);
    let argument = 2.0 * sqrt_3 * (n - 1.0) / (n + 1.0);
    let p2 = sqrt_pi * sqrt_3 * SQRT_2 * (1.0 - erfc(argument * SQRT_2)) * (n + 1.0);
    let p1 = 4.0 * sqrt_pi * sqrt_3 * e12 * (1.0 - erfc(argument)) * (n + 1.0);
    (p2 - p1 + 24.0 * (n - 1.0) * e12 * e12) / denominator
}

fn decibels(power: f64) -> f64 {
    if power > 0.0 {
        10.0 * log10(power / 4e-10)
    } else {
        -300.0
    }
}

/// "To Cochleagram": the excitation of the basilar membrane in phon. Of the first two channels.
///
/// Where a frame is digitally silent, Praat's value is undefined, and with forward masking so is everything after it.
/// Here it is 0 phon, the least that there is.
pub fn cochleagram(sound: &Sound, settings: &CochleagramSettings) -> Result<AuditorySpectrogram> {
    let CochleagramSettings {
        time_step,
        resolution,
        window_length,
        forward_masking,
    } = *settings;
    let positive = [time_step, resolution, window_length];
    if !positive.iter().all(|x| *x > 0.0 && x.is_finite()) || forward_masking.is_nan() {
        return Err(Error::Setting(
            "The time step, the resolution and the window length should be greater than 0.".into(),
        ));
    }
    let axis = sound.axis;
    let duration = axis.duration();
    let frames = 1.0 + ((duration - window_length) / time_step).floor();
    if frames < 2.0 {
        return Err(Error::Analysis(format!(
            "The recording is too short: it lasts {duration:.4} s, but these settings need at least {:.4} s.",
            window_length + time_step
        )));
    }
    // 25.6 bark is the highest frequency.
    let count = (25.6 / resolution - 0.5).ceil();
    if count < 1.0 {
        return Err(Error::Setting(
            "The resolution should be at most 25.6 bark.".into(),
        ));
    }
    // The spread takes a time with the square of the number of bands.
    if count > 1024.0 || frames * count > MOST_CELLS {
        return Err(Error::Setting(
            "The time step or the resolution is too small.".into(),
        ));
    }
    let half = ((window_length / axis.dx).floor() as usize / 2).saturating_sub(1);
    if half == 0 {
        return Err(Error::Setting("The window is too short.".into()));
    }
    let time = Sampled {
        xmin: axis.xmin,
        xmax: axis.xmax,
        nx: frames as usize,
        dx: time_step,
        x1: axis.x1 + 0.5 * (duration - axis.dx - (frames - 1.0) * time_step),
    };
    let bands = Sampled {
        xmin: 0.0,
        xmax: count * resolution,
        nx: count as usize,
        dx: resolution,
        x1: 0.5 * resolution,
    };
    let ear = Ear::new(&bands, 2 * half, axis.dx);
    let window: Vec<f64> = (1..=2 * half)
        .map(|i| 0.5 - 0.5 * cos(TAU * i as f64 / (2 * half + 1) as f64))
        .collect();
    let sample = |i: isize| {
        let Ok(i) = usize::try_from(i) else {
            return 0.0;
        };
        match &sound.channels[..] {
            [one] => one.get(i).copied().unwrap_or(0.0),
            [first, second, ..] => {
                0.5 * (first.get(i).unwrap_or(&0.0) + second.get(i).unwrap_or(&0.0))
            }
            [] => 0.0,
        }
    };
    let compute = |frames: Range<usize>| -> Result<Vec<f64>> {
        let mut fft = Fftpack::new(ear.fft_size);
        let mut data = Vec::with_capacity(ear.fft_size);
        let mut excitations = Vec::with_capacity(frames.len() * bands.nx);
        for frame in frames {
            let start = axis.low_index(time.x(frame)) + 1 - half as isize;
            data.clear();
            data.extend(window.iter().zip(start..).map(|(w, i)| sample(i) * w));
            data.resize(ear.fft_size, 0.0);
            fft.forward(&mut data);
            ear.excitation(&data, &mut excitations);
        }
        Ok(excitations)
    };
    let mut values = map_ranges(time.nx, 64, compute)?.concat();
    let damping = match forward_masking > 0.0 {
        true => exp(-time_step / forward_masking),
        false => 0.0,
    };
    for i in bands.nx..values.len() {
        values[i] += damping * values[i - bands.nx];
    }
    values.iter_mut().for_each(|x| *x *= 1.0 - damping);
    Ok(AuditorySpectrogram {
        time,
        bands,
        hertz: (0..bands.nx).map(|i| bark_to_hertz(bands.x(i))).collect(),
        values,
        is_power: false,
    })
}

/// `Spectrum_to_Excitation` for spectra of one size.
struct Ear {
    fft_size: usize,
    dx: f64,
    /// For each band its bins, and what makes their energies a power.
    bins: Vec<(Range<usize>, f64)>,
    /// How much a band excites those from `len / 2 - 1` lower to `len / 2` higher.
    spread: Vec<f64>,
    centres: Vec<f64>,
}

impl Ear {
    fn new(bands: &Sampled, window: usize, dx: f64) -> Self {
        let count = bands.nx;
        let fft_size = window.next_power_of_two();
        let bin_width = 1.0 / (dx * fft_size as f64);
        let spread = |i: usize| {
            let bark = bands.dx * (i as f64 - (count / 2) as f64) + 0.474;
            10f64.powf(1.581 + 0.75 * bark - 1.75 * (1.0 + bark * bark).sqrt())
        };
        let edge = |i: usize| bark_to_hertz(bands.dx * i as f64);
        // Rounded as an index from 1.
        let bin = |f: f64| (f / bin_width + 1.0 + 0.5).floor() as usize - 1;
        let bins = (0..count).map(|i| {
            let (low, high) = (edge(i), edge(i + 1));
            let range = bin(low)..bin(high).min(fft_size / 2 + 1);
            let factor = 2.0 * (high - low) / range.len() as f64 * bin_width;
            (range, factor)
        });
        Ear {
            fft_size,
            dx,
            bins: bins.collect(),
            spread: (1..=count).map(spread).collect(),
            centres: (0..count).map(|i| bands.x(i)).collect(),
        }
    }

    fn excitation(&self, transform: &[f64], to: &mut Vec<f64>) {
        let n = self.fft_size;
        let energy = |bin: usize| {
            let (re, im) = match bin {
                0 => (transform[0], 0.0),
                _ if bin == n / 2 => (transform[n - 1], 0.0),
                _ => (transform[2 * bin - 1], transform[2 * bin]),
            };
            let (re, im) = (re * self.dx, im * self.dx);
            re * re + im * im
        };
        let count = self.bins.len();
        let signal: Vec<f64> = self
            .bins
            .iter()
            .map(|(bins, factor)| match bins.is_empty() {
                true => 0.0,
                false => bins.clone().map(energy).sum::<f64>() * factor,
            })
            .collect();
        for (band, centre) in self.centres.iter().enumerate() {
            // Band `i` spreads to `band` with the element `band + count / 2 - 1 - i`, where it exists.
            let reach = band + count / 2;
            let first = reach.saturating_sub(count);
            let last = reach.min(count);
            let spread = self.spread[reach - last..reach - first].iter().rev();
            let sources = signal[first..last].iter();
            let power: f64 = sources.zip(spread).map(|(s, w)| s * w).sum();
            to.push(phon(power.sqrt(), *centre));
        }
    }
}

/// `NUMsoundPressureToPhon`; 0 where that is undefined.
fn phon(pressure: f64, bark: f64) -> f64 {
    if pressure.is_nan() || pressure <= 0.0 {
        return 0.0;
    }
    let mut level = 20.0 * log10(pressure / 2.0e-5);
    if level < 90.0 && bark < 8.0 {
        let x = (90.0 - level) * (8.0 - bark);
        level -= x * x / 2500.0;
    }
    let x = bark / 3.6 - 5.0;
    level += 5.0 * exp(-(x * x));
    if bark > 20.0 {
        level -= 0.5 * (bark - 20.0) * (bark - 20.0);
    }
    level.max(0.0)
}
