//! What the steps do to samples: fon/Sound.cpp, fon/Sound_and_Spectrum.cpp, fon/Spectrum.cpp and foned/SoundArea.cpp,
//! by Paul Boersma; `Sound_fade` and noise reduction in dwtools/Sound_extensions.cpp, by David Weenink, the latter
//! after a script by Ton Wempe.
use super::{Band, Filter, FilterScale, NoiseSettings};
use crate::{
    dft::Dft,
    elementary::{cos, exp},
    fft::C64,
    intensity::{self, IntensitySettings},
    long_fft, spectrum,
    track::{Accumulator, Track},
    Error, Result, Sampled, Sound,
};
use std::{f64::consts::PI, ops::Range};

/// Praat's peak after its filters in the time domain.
const PEAK: f64 = 0.99;

fn setting<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::Setting(message.into()))
}

/// The samples whose centres are in a stretch that a person chose.
pub(super) fn stretch(axis: &Sampled, from: f64, to: f64) -> Result<Range<usize>> {
    if !(from < to) {
        return setting("Select a stretch first.");
    }
    let samples = axis.window(from, to);
    if samples.is_empty() {
        return setting("There are no samples in this stretch.");
    }
    Ok(samples)
}

pub(super) fn factor_of(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

pub(super) fn multiply(sound: &mut Sound, samples: Range<usize>, factor: f64) {
    for channel in &mut sound.channels {
        channel[samples.clone()]
            .iter_mut()
            .for_each(|x| *x *= factor);
    }
}

/// `Sound_fade` for the time from `from` to `to`: the samples and the weight of each.
pub(super) fn fade(
    axis: &Sampled,
    from: f64,
    to: f64,
    out: bool,
) -> Result<(Range<usize>, Vec<f64>)> {
    if !(from < to) {
        return setting("Select a stretch first.");
    }
    let last = axis.nearest_index(to).min(axis.nx as isize - 1);
    let first = axis.nearest_index(from).max(0);
    if last <= first {
        return setting("This stretch is too short to fade.");
    }
    let (first, last) = (first as usize, last as usize);
    let weight = |i: usize| {
        let c = cos(PI * i as f64 / (last - first) as f64);
        0.5 * (1.0 + if out { c } else { -c })
    };
    Ok((first..last + 1, (0..=last - first).map(weight).collect()))
}

pub(super) fn subtract_mean(sound: &mut Sound) {
    for channel in &mut sound.channels {
        let sum: Accumulator = channel.iter().copied().collect();
        let mean = sum.value() / channel.len() as f64;
        channel.iter_mut().for_each(|x| *x -= mean);
    }
}

/// `Sound_getIntensity_dB`; `None` for digital silence.
pub fn intensity(sound: &Sound) -> Option<f64> {
    let square = |channel: &Vec<f64>| {
        let track = Track {
            axis: &sound.axis,
            value: |i: usize| channel.get(i).map(|x| x * x),
        };
        track.mean(0.0, 0.0, false)
    };
    let squares: Option<f64> = sound.channels.iter().map(square).sum();
    let mean = squares? / sound.channels.len() as f64;
    (mean > 0.0).then(|| 10.0 * (mean / 4.0e-10).log10())
}

/// `Sound_scaleIntensity`; digital silence stays as it is.
pub(super) fn scale_intensity(sound: &mut Sound, db: f64) {
    if let Some(now) = intensity(sound) {
        let all = 0..sound.axis.nx;
        multiply(sound, all, factor_of(db - now));
    }
}

/// A filter for a whole sound.
pub(super) fn filter(sound: &mut Sound, filter: &Filter, scale: FilterScale) -> Result<()> {
    let before = match scale {
        FilterScale::Intensity => intensity(sound),
        _ => None,
    };
    match *filter {
        Filter::PassBand(band) => filter_band(sound, band, true)?,
        Filter::StopBand(band) => filter_band(sound, band, false)?,
        Filter::OneFormant {
            frequency,
            bandwidth,
        } => one_formant(sound, frequency, bandwidth)?,
        Filter::PreEmphasis { from } => {
            check_frequency(from)?;
            sound.pre_emphasise(from);
        }
        Filter::DeEmphasis { from } => {
            check_frequency(from)?;
            let factor = exp(-2.0 * PI * from * sound.axis.dx);
            for channel in &mut sound.channels {
                let mut last = 0.0;
                for x in channel {
                    *x += factor * last;
                    last = *x;
                }
            }
        }
    }
    match scale {
        FilterScale::None => sound.check_finite(),
        FilterScale::Peak => sound.scale_peak(PEAK),
        FilterScale::Intensity => {
            sound.check_finite()?;
            if let Some(db) = before {
                scale_intensity(sound, db);
            }
            sound.check_finite()
        }
    }
}

fn check_frequency(from: f64) -> Result<()> {
    if from >= 0.0 && from.is_finite() {
        return Ok(());
    }
    setting("The frequency should not be negative.")
}

/// `Sound_filterWithOneFormantInplace`, without its scaling.
fn one_formant(sound: &mut Sound, frequency: f64, bandwidth: f64) -> Result<()> {
    check_frequency(frequency)?;
    if !(bandwidth > 0.0 && bandwidth.is_finite()) {
        return setting("The bandwidth should be greater than 0.");
    }
    let dt = sound.axis.dx;
    let a1 = 2.0 * exp(-PI * bandwidth * dt) * cos(2.0 * PI * frequency * dt);
    let a2 = exp(-2.0 * PI * bandwidth * dt);
    for channel in &mut sound.channels {
        let (mut last, mut before) = (0.0, 0.0);
        for x in channel {
            *x += a1 * last - a2 * before;
            (last, before) = (*x, last);
        }
    }
    Ok(())
}

/// `Sound_filter_passHannBand` and `Sound_filter_stopHannBand`.
fn filter_band(sound: &mut Sound, band: Band, pass: bool) -> Result<()> {
    let weight = band_weight(band, 0.5 / sound.axis.dx, pass)?;
    let (nx, dx) = (sound.axis.nx, sound.axis.dx);
    let n = nx.next_power_of_two();
    let bin_width = 1.0 / (dx * n as f64);
    for channel in &mut sound.channels {
        let mut filtered = long_fft::filter(channel, 0, n, |place, bin| {
            let weight = weight(place.div_ceil(2) as f64 * bin_width);
            bin.iter_mut().for_each(|x| *x *= weight);
        })?;
        filtered.scale(dx * bin_width);
        channel.clear();
        // In pieces, because the values are not in one piece.
        for from in (0..nx).step_by(1 << 16) {
            filtered.copy(from..nx.min(from + (1 << 16)), channel);
        }
    }
    Ok(())
}

/// `Spectrum_passHannBand` and `Spectrum_stopHannBand`: what a frequency is multiplied by.
fn band_weight(band: Band, highest: f64, pass: bool) -> Result<impl Fn(f64) -> f64> {
    let Band {
        from,
        to,
        smoothing,
    } = band;
    if !(from.is_finite() && to.is_finite() && smoothing > 0.0 && smoothing.is_finite()) {
        return setting("The smoothing of the band should be greater than 0.");
    }
    let to = if to == 0.0 { highest } else { to };
    let step = PI / (2.0 * smoothing);
    Ok(move |frequency: f64| {
        let passed = if frequency < from - smoothing || frequency > to + smoothing {
            0.0
        } else if frequency < from + smoothing && from > 0.0 {
            0.5 - 0.5 * cos(step * (frequency - (from - smoothing)))
        } else if frequency > to - smoothing && to < highest {
            0.5 + 0.5 * cos(step * (frequency - (to - smoothing)))
        } else {
            1.0
        };
        if pass {
            passed
        } else {
            1.0 - passed
        }
    })
}

/// `Sound_reduceNoise` for the whole sound, of which it gives the samples in `wanted`. Praat does this only for one
/// channel; here each channel is done as if it were alone.
pub(super) fn reduce_noise(
    sound: &Sound,
    settings: &NoiseSettings,
    wanted: Range<usize>,
) -> Result<Vec<Vec<f64>>> {
    if !(settings.window_length > 0.0 && settings.window_length.is_finite()) {
        return setting("The window length should be greater than 0.");
    }
    if !(settings.db <= 0.0) {
        return setting("The noise reduction should not be above 0 dB.");
    }
    let channel = |channel: &Vec<f64>| {
        let mut mono = Sound {
            axis: sound.axis,
            channels: vec![channel.clone()],
        };
        filter_band(&mut mono, settings.band, true)?;
        let noise = noise_amplitudes(&mono, settings)?;
        let samples = mono.channels.first().map_or(&[][..], Vec::as_slice);
        Ok(subtract(
            samples,
            mono.axis.dx,
            &noise,
            settings.db,
            wanted.clone(),
        ))
    };
    sound.channels.iter().map(channel).collect()
}

/// For the bins of a window, and the length of a window in samples.
struct Noise {
    amplitudes: Vec<f64>,
    window: usize,
}

fn noise_amplitudes(sound: &Sound, settings: &NoiseSettings) -> Result<Noise> {
    let axis = &sound.axis;
    let (length, nyquist) = (settings.window_length, 0.5 / axis.dx);
    let window = (length * (1.0 / axis.dx) + 0.5).floor();
    if !(window >= 4.0) {
        return setting("The window should be longer.");
    }
    if window > axis.nx as f64 {
        return Err(Error::Analysis(
            "The recording is shorter than the window for reducing noise.".into(),
        ));
    }
    let window = window as usize;
    let (mut from, mut to) = (settings.noise.from, settings.noise.to);
    if !(from < to) {
        // The softest place: `Sound_findNoise`.
        let analysis = IntensitySettings {
            floor: 20.0,
            time_step: Some(0.005),
            subtract_mean: true,
        };
        let softest = intensity::analyse(sound, &analysis)?.time_of_minimum();
        from = softest.unwrap_or(axis.xmin) - length;
        to = from + 2.0 * length;
        if from < axis.xmin {
            (from, to) = (axis.xmin, axis.xmin + 2.0 * length);
        }
        if to > axis.xmax {
            (from, to) = (axis.xmax - 2.0 * length, axis.xmax);
        }
        if from < axis.xmin {
            return Err(Error::Analysis(
                "The recording is too short to find noise in it, or the window is too long.".into(),
            ));
        }
    }
    let part = sound.part(from, to);
    let mut noise =
        part.ok_or_else(|| Error::Analysis("There are no samples in the noise.".into()))?;
    for channel in &mut noise.channels {
        for (x, weight) in channel.iter_mut().zip(hanning(noise.axis.nx)) {
            *x *= weight;
        }
    }
    let bins = (window / 2 + 1) as f64;
    let bandwidth = nyquist * (bins - 0.5) / (bins * (bins - 1.0));
    let levels = spectrum::ltas(&noise, bandwidth).map_err(|_| {
        Error::Setting("Choose a longer stretch of noise, or a shorter window.".into())
    })?;
    let amplitude = |db: f64| (0.5 * 4e-10 * 10f64.powf(db / 10.0)).sqrt();
    let mut amplitudes: Vec<f64> = levels.db.into_iter().map(amplitude).collect();
    amplitudes.resize(window / 2 + 1, 0.0);
    Ok(Noise { amplitudes, window })
}

fn hanning(n: usize) -> impl Iterator<Item = f64> {
    (0..n).map(move |i| 0.5 * (1.0 - cos(2.0 * PI * ((i as f64 + 0.5) / n as f64))))
}

/// `Sound_reduceNoiseBySpectralSubtraction_mono`: every quarter of a window, the amplitude of the noise is taken
/// away from each bin.
fn subtract(samples: &[f64], dx: f64, noise: &Noise, db: f64, wanted: Range<usize>) -> Vec<f64> {
    let Noise {
        ref amplitudes,
        window,
    } = *noise;
    let share = 1.0 - factor_of(db);
    let weights: Vec<f64> = hanning(window).map(|w| 0.5 * w / window as f64).collect();
    let step = window / 4;
    let dft = Dft::new(window);
    let mut result = vec![0.0; wanted.len()];
    let (mut frames, mut work) = (vec![C64::default(); window], Vec::new());
    // The windows that reach into what is wanted, two at a time: one as the real, one as the imaginary part.
    let first = wanted.start.saturating_sub(window - 1).div_ceil(step);
    let steps = (samples.len() / step).min((samples.len() - 1).div_ceil(step));
    let end = steps.min(wanted.end.div_ceil(step));
    for i in (first..end).step_by(2) {
        let starts = [i * step, (i + 1) * step];
        let both = i + 1 < end;
        for (k, frame) in frames.iter_mut().enumerate() {
            let at = |start: usize| samples.get(start + k).copied().unwrap_or(0.0);
            *frame = C64::new(at(starts[0]), if both { at(starts[1]) } else { 0.0 });
        }
        dft.forward(&mut frames, &mut work);
        for k in 0..=window / 2 {
            let mirror = (window - k) % window;
            let (x, y) = (frames[k], frames[mirror].conj());
            let one = (x + y) * 0.5;
            // `i` times the bin of the other window.
            let other = (x - y) * 0.5;
            let keep = |bin: C64| {
                let amplitude = bin.norm() * dx;
                (1.0 - share * amplitudes[k] / amplitude).max(1e-6)
            };
            let (one, other) = (one * keep(one), other * keep(other));
            frames[k] = one + other;
            frames[mirror] = (one - other).conj();
        }
        dft.backward(&mut frames, &mut work);
        for (part, &start) in starts.iter().enumerate().take(1 + usize::from(both)) {
            for (k, (frame, weight)) in frames.iter().zip(&weights).enumerate() {
                let place = (start + k).checked_sub(wanted.start);
                if let Some(sum) = place.and_then(|place| result.get_mut(place)) {
                    *sum += weight * if part == 0 { frame.re } else { frame.im };
                }
            }
        }
    }
    result
}

/// `Sounds_concatenate` of two, for the samples in which one fades into the other: `end` of the first sound and
/// `start` of the second.
pub(super) fn cross_fade(end: &[f64], start: &[f64]) -> Vec<f64> {
    let n = end.len();
    let step = PI / n as f64;
    let weights: Vec<f64> = (0..n)
        .map(|i| 0.5 - 0.5 * cos(step * (i as f64 + 0.5)))
        .collect();
    let fading = end.iter().zip(weights.iter().rev());
    fading
        .zip(start.iter().zip(&weights))
        .map(|((a, falling), (b, rising))| a * falling + b * rising)
        .collect()
}

impl Sound {
    /// `Sound_getNearestZeroCrossing`. `None` if the channel never crosses zero.
    pub fn nearest_zero_crossing(&self, channel: usize, time: f64) -> Option<f64> {
        let samples = self.channels.get(channel)?;
        let crosses = |i: usize| (samples[i] >= 0.0) != (samples[i + 1] >= 0.0);
        let at = |i: usize| {
            let (x, y, z) = (self.axis.x(i), samples[i], samples[i + 1]);
            x + (self.axis.x(i + 1) - x) * y / (y - z)
        };
        if time.is_nan() || samples.len() < 2 {
            return None;
        }
        let left = self.axis.low_index(time);
        let pairs = samples.len() - 1;
        // Before the first sample there is nothing on the left, and Praat gives up behind the last one.
        if left >= samples.len() as isize || left + 1 < 0 {
            return None;
        }
        if left >= 0 && (left as usize) < pairs && crosses(left as usize) {
            return Some(at(left as usize));
        }
        let before = (0..left.max(0) as usize)
            .rev()
            .find(|&i| crosses(i))
            .map(at);
        let after = ((left + 1) as usize..pairs).find(|&i| crosses(i)).map(at);
        match (before, after) {
            (Some(before), Some(after)) => Some(if time - before < after - time {
                before
            } else {
                after
            }),
            (before, after) => before.or(after),
        }
    }
}
