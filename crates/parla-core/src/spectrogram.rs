//! Spectrogram: fon/Sound_and_Spectrogram.cpp, by Paul Boersma.
use crate::elementary::{cos, exp};
use crate::{
    fftpack::Fftpack,
    parallel::{map_ranges, JobReader},
    track::Accumulator,
    Error, Result, Sampled, Sound,
};
use serde::{Deserialize, Serialize};
use std::{f64::consts::PI, ops::Range};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpectrogramSettings {
    /// Effective length, s; the Gaussian window itself is twice as long, the others are not.
    pub window_length: f64,
    /// Hz; at most (and if 0, exactly) the Nyquist frequency.
    pub max_frequency: f64,
    /// Smallest steps. The steps in the result are larger if the window makes such detail pointless,
    /// and the frequency step is a whole number of FFT bins.
    pub time_step: f64,
    pub frequency_step: f64,
    #[serde(default)]
    pub window_shape: WindowShape,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowShape {
    Square,
    Hamming,
    Bartlett,
    Welch,
    Hanning,
    #[default]
    Gaussian,
}

impl WindowShape {
    pub const ALL: [WindowShape; 6] = [
        WindowShape::Square,
        WindowShape::Hamming,
        WindowShape::Bartlett,
        WindowShape::Welch,
        WindowShape::Hanning,
        WindowShape::Gaussian,
    ];

    /// `n` values of a window that lasts `width` samples, before rounding. As in Praat, only the Gaussian one is
    /// centred on the frame; the others start half a sample early and lack up to three samples at the end.
    fn values(self, n: usize, width: f64) -> Vec<f64> {
        let (middle, edge) = (0.5 * (n + 1) as f64, exp(-12.0));
        let value = |i: f64| {
            let phase = i / width; // 0 .. 1
            match self {
                WindowShape::Square => 1.0,
                WindowShape::Hamming => 0.54 - 0.46 * cos(2.0 * PI * phase),
                WindowShape::Bartlett => 1.0 - (2.0 * phase - 1.0).abs(),
                WindowShape::Welch => 1.0 - (2.0 * phase - 1.0) * (2.0 * phase - 1.0),
                WindowShape::Hanning => 0.5 * (1.0 - cos(2.0 * PI * phase)),
                WindowShape::Gaussian => {
                    let phase = (i - middle) / width; // -0.5 .. 0.5
                    (exp(-48.0 * phase * phase) - edge) / (1.0 - edge)
                }
            }
        };
        (1..=n).map(|i| value(i as f64)).collect()
    }
}

impl Default for SpectrogramSettings {
    fn default() -> Self {
        SpectrogramSettings {
            window_length: 0.005,
            max_frequency: 5000.0,
            time_step: 0.002,
            frequency_step: 20.0,
            window_shape: WindowShape::Gaussian,
        }
    }
}

/// Power density in Pa²/Hz, `power[frame * frequency.nx + bin]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Spectrogram {
    pub time: Sampled,
    pub frequency: Sampled,
    pub power: Vec<f64>,
}

impl Spectrogram {
    /// Between frames and bands, interpolated linearly: `Matrix_getValueAtXY`. `None` more than half a step outside.
    pub fn power_at(&self, time: f64, frequency: f64) -> Option<f64> {
        // Two neighbours, and how far to go from the first to the second.
        let neighbours = |axis: &Sampled, x: f64| {
            let place = axis.index(x);
            let inside = place >= -0.5 && place <= axis.nx as f64 - 0.5;
            let low = place.floor();
            let clip = |i: f64| i.clamp(0.0, axis.nx as f64 - 1.0) as usize;
            (axis.nx > 0 && inside).then(|| (clip(low), clip(low + 1.0), place - low))
        };
        let (t1, t2, dt) = neighbours(&self.time, time)?;
        let (f1, f2, df) = neighbours(&self.frequency, frequency)?;
        let power = |t: usize, f: usize| self.power.get(t * self.frequency.nx + f);
        let between = |f: usize| Some((1.0 - dt) * power(t1, f)? + dt * power(t2, f)?);
        Some((1.0 - df) * between(f1)? + df * between(f2)?)
    }
}

/// 2 GB of results. Praat has no limit.
const MAX_CELLS: usize = 1 << 28;

pub fn analyse(sound: &Sound, settings: &SpectrogramSettings) -> Result<Spectrogram> {
    let plan = Plan::new(sound, settings)?;
    plan.frames(sound, 0..plan.time.nx)
}

/// The costly part of the analysis for a range of frames: the power in every band, frame after
/// frame, from a job made by [`Plan::job`].
pub fn compute(job: &[f64]) -> Result<Vec<f64>> {
    let mut job = JobReader(job);
    let frames = Frames {
        first: job.count()?,
        count: job.count()?,
        time_x1: job.number()?,
        time_step: job.number()?,
        sound_x1: job.number()?,
        sound_dx: job.number()?,
        half_window: job.count()?,
        window_samples: job.number()?,
        fft_size: job.count()?,
        bins_per_band: job.count()?,
        bands: job.count()?,
        shape: *WindowShape::ALL
            .get(job.count()?)
            .ok_or_else(JobReader::malformed)?,
    };
    let (first_sample, channels) = (job.count()?, job.count()?);
    let samples = job.0;
    let possible = frames.fft_size.is_power_of_two()
        && frames.fft_size >= 2 * frames.half_window
        && frames.half_window > 0
        && frames.bins_per_band > 0
        && frames.bands.saturating_mul(frames.bins_per_band) <= frames.fft_size / 2
        && frames.count.saturating_mul(frames.bands) <= MAX_CELLS
        && channels > 0
        && samples.len().is_multiple_of(channels)
        && (frames.count == 0 || !samples.is_empty());
    if !possible {
        return Err(JobReader::malformed());
    }
    if frames.count == 0 {
        return Ok(Vec::new());
    }
    let channels: Vec<&[f64]> = samples.chunks(samples.len() / channels).collect();
    Ok(frames.power(&channels, first_sample))
}

/// Time and frequency axes of the whole-recording analysis.
pub fn axes(sound: &Sound, settings: &SpectrogramSettings) -> Result<(Sampled, Sampled)> {
    let plan = Plan::new(sound, settings)?;
    Ok((plan.time, plan.frequency))
}

/// Some frames of the whole-recording analysis, with exactly the values that `analyse` gives them.
pub fn analyse_frames(
    sound: &Sound,
    settings: &SpectrogramSettings,
    frames: Range<usize>,
) -> Result<Spectrogram> {
    Plan::new(sound, settings)?.frames(sound, frames)
}

/// What the analysis of a recording has in common for all frames.
pub struct Plan {
    /// Axes of the whole recording.
    pub time: Sampled,
    pub frequency: Sampled,
    shape: WindowShape,
    half_window: usize,
    /// Length of the window in samples, before rounding.
    window_samples: f64,
    fft_size: usize,
    /// FFT bins added up in one frequency band.
    bins_per_band: usize,
}

impl Plan {
    pub fn new(sound: &Sound, settings: &SpectrogramSettings) -> Result<Plan> {
        let SpectrogramSettings {
            window_length,
            max_frequency,
            time_step,
            frequency_step,
            window_shape: shape,
        } = *settings;
        if !(window_length > 0.0 && window_length.is_finite()) {
            return Err(Error::Setting(
                "The window length should be greater than 0.".into(),
            ));
        }
        if !(max_frequency.is_finite() && time_step.is_finite() && frequency_step.is_finite()) {
            return Err(Error::Setting(
                "The maximum frequency and the steps should be numbers.".into(),
            ));
        }
        let axis = &sound.axis;
        let (dx, nyquist) = (axis.dx, 0.5 / axis.dx);
        let duration = axis.duration();
        let window_duration = match shape {
            WindowShape::Gaussian => 2.0 * window_length,
            _ => window_length,
        };
        let half_window = ((window_duration / dx).floor() / 2.0).floor() - 1.0;
        if half_window < 1.0 {
            return Err(Error::Setting(
                "The window is too short: it has fewer than two samples.".into(),
            ));
        }
        if axis.nx == 0 || window_duration > duration {
            return Err(Error::Analysis(format!(
                "The recording is too short: it lasts {duration:.4} s, but this window needs at least {window_duration:.4} s."
            )));
        }

        const OVERSAMPLING: f64 = 8.0;
        let effective_width = window_length / PI.sqrt();
        let step = time_step.max(effective_width / OVERSAMPLING);
        let n = 1.0 + ((duration - window_duration) / step).floor();
        let time = Sampled {
            xmin: axis.xmin,
            xmax: axis.xmax,
            nx: n as usize,
            dx: step,
            x1: axis.x1 + 0.5 * ((axis.nx as f64 - 1.0) * dx - (n - 1.0) * step),
        };

        let top = if max_frequency <= 0.0 || max_frequency > nyquist {
            nyquist
        } else {
            max_frequency
        };
        let band = frequency_step.max(1.0 / effective_width / OVERSAMPLING);
        let bands = (top / band).floor();
        let half_window = half_window as usize;
        let mut fft_size = 1;
        while fft_size < 2 * half_window || (fft_size as f64) < 2.0 * bands * (nyquist / top) {
            fft_size *= 2;
        }
        let bins_per_band = (band * dx * fft_size as f64).floor().max(1.0);
        let bin = 1.0 / (dx * fft_size as f64);
        let band = bins_per_band * bin;
        let bands = if bands < 1.0 {
            0.0
        } else {
            (top / band).floor()
        };
        if bands < 1.0 {
            return Err(Error::Setting(
                "There are no frequency bands: raise the maximum frequency or the window length, or lower the frequency step.".into(),
            ));
        }
        Ok(Plan {
            time,
            frequency: Sampled {
                xmin: 0.0,
                xmax: top,
                nx: bands as usize,
                dx: band,
                x1: 0.5 * (band - bin),
            },
            shape,
            half_window,
            window_samples: window_duration / dx,
            fft_size,
            bins_per_band: bins_per_band as usize,
        })
    }

    /// Checks a range of frames, and that the result has a reasonable size.
    fn check(&self, frames: &Range<usize>) -> Result<()> {
        if frames.start > frames.end || frames.end > self.time.nx {
            return Err(Error::Setting(format!(
                "The recording has only {} spectrogram frames.",
                self.time.nx
            )));
        }
        let cells = frames.len().checked_mul(self.frequency.nx);
        if cells.is_none_or(|n| n > MAX_CELLS) {
            return Err(Error::Setting(
                "The spectrogram would be too large: use a longer window or time step.".into(),
            ));
        }
        Ok(())
    }

    fn some(&self, sound: &Sound, frames: &Range<usize>) -> Frames {
        Frames {
            first: frames.start,
            count: frames.len(),
            time_x1: self.time.x1,
            time_step: self.time.dx,
            sound_x1: sound.axis.x1,
            sound_dx: sound.axis.dx,
            half_window: self.half_window,
            window_samples: self.window_samples,
            fft_size: self.fft_size,
            bins_per_band: self.bins_per_band,
            bands: self.frequency.nx,
            shape: self.shape,
        }
    }

    /// Everything that [`compute`] needs for these frames: the fields of `Frames`, the number of
    /// the first sample, the number of channels, and the samples of each channel in turn.
    pub fn job(&self, sound: &Sound, frames: Range<usize>) -> Result<Vec<f64>> {
        self.check(&frames)?;
        let some = self.some(sound, &frames);
        let samples = match frames.is_empty() {
            true => 0..0,
            false => {
                let last = some.first_sample(frames.end - 1) + 2 * self.half_window;
                some.first_sample(frames.start)..last.min(sound.axis.nx)
            }
        };
        let mut job = vec![
            some.first as f64,
            some.count as f64,
            some.time_x1,
            some.time_step,
            some.sound_x1,
            some.sound_dx,
            some.half_window as f64,
            some.window_samples,
            some.fft_size as f64,
            some.bins_per_band as f64,
            some.bands as f64,
            some.shape as usize as f64,
            samples.start as f64,
            sound.channels.len() as f64,
        ];
        for channel in &sound.channels {
            job.extend_from_slice(&channel[samples.clone()]);
        }
        Ok(job)
    }

    /// The result for a range of frames, from the parts that [`compute`] gave, in order of time.
    pub fn finish(&self, frames: Range<usize>, parts: &[Vec<f64>]) -> Result<Spectrogram> {
        self.check(&frames)?;
        let power = parts.concat();
        if power.len() != frames.len() * self.frequency.nx {
            return Err(JobReader::malformed());
        }
        Ok(Spectrogram {
            time: Sampled {
                nx: frames.len(),
                x1: self.time.x(frames.start),
                ..self.time
            },
            frequency: self.frequency,
            power,
        })
    }

    fn frames(&self, sound: &Sound, frames: Range<usize>) -> Result<Spectrogram> {
        self.check(&frames)?;
        let channels: Vec<&[f64]> = sound.channels.iter().map(Vec::as_slice).collect();
        // Worth a thread: about 5 ms.
        let parts = map_ranges(frames.len(), 512, |r| {
            let range = frames.start + r.start..frames.start + r.end;
            Ok(self.some(sound, &range).power(&channels, 0))
        })?;
        self.finish(frames, &parts)
    }
}

/// Some frames of the analysis of a whole recording, without its samples.
struct Frames {
    first: usize,
    count: usize,
    /// Axis of all frames of the recording, so that a frame does not depend on which others are asked for.
    time_x1: f64,
    time_step: f64,
    /// Axis of the recording.
    sound_x1: f64,
    sound_dx: f64,
    half_window: usize,
    window_samples: f64,
    fft_size: usize,
    bins_per_band: usize,
    bands: usize,
    shape: WindowShape,
}

impl Frames {
    /// First sample of the window of a frame. The plan keeps all windows inside the recording.
    fn first_sample(&self, frame: usize) -> usize {
        let time = self.time_x1 + frame as f64 * self.time_step;
        let centre = (time - self.sound_x1) / self.sound_dx + 1.0;
        // The sample left of the centre is the last of the first half of the window.
        (centre.floor() as usize).saturating_sub(self.half_window)
    }

    /// `channels` hold the samples of the recording from number `offset` on.
    fn power(&self, channels: &[&[f64]], offset: usize) -> Vec<f64> {
        let window = self.shape.values(2 * self.half_window, self.window_samples);
        let energy: Accumulator = window.iter().map(|w| w * w).collect();
        let scale = 1.0 / energy.value() / self.bins_per_band as f64;
        let mut fft = Fftpack::new(self.fft_size);
        let mut data = Vec::with_capacity(self.fft_size);
        let mut spectrum = vec![0.0; self.fft_size / 2];
        let mut power = Vec::with_capacity(self.count * self.bands);
        for frame in self.first..self.first + self.count {
            let part = self
                .first_sample(frame)
                .checked_sub(offset)
                .map(|i| i..i + window.len());
            spectrum.fill(0.0);
            for channel in channels {
                let samples = part.clone().and_then(|part| channel.get(part));
                data.clear();
                data.extend(
                    samples
                        .unwrap_or(&[])
                        .iter()
                        .zip(&window)
                        .map(|(x, w)| x * w),
                );
                data.resize(self.fft_size, 0.0);
                fft.forward(&mut data);
                // Zero frequency, then pairs of real and imaginary parts; the Nyquist frequency is never needed.
                spectrum[0] += data[0] * data[0];
                for (sum, bin) in spectrum[1..].iter_mut().zip(data[1..].as_chunks::<2>().0) {
                    *sum += bin[0] * bin[0] + bin[1] * bin[1];
                }
            }
            if channels.len() > 1 {
                let n = channels.len() as f64;
                spectrum.iter_mut().for_each(|v| *v /= n);
            }
            let bins = spectrum.chunks_exact(self.bins_per_band).take(self.bands);
            power.extend(bins.map(|bins| bins.iter().sum::<f64>() * scale));
        }
        power
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(channels: usize, n: usize) -> Sound {
        let sample = |i: usize| ((i * i % 7919) as f64 * 0.37).sin();
        let channel = |c| (0..n).map(|i| sample(i + 1000 * c)).collect();
        Sound::new(11025.0, (0..channels).map(channel).collect())
    }

    #[test]
    fn tiles_join_exactly() {
        let shapes = WindowShape::ALL.map(|window_shape| SpectrogramSettings {
            window_length: 0.03,
            time_step: 0.00317,
            window_shape,
            ..Default::default()
        });
        for settings in [SpectrogramSettings::default()].into_iter().chain(shapes) {
            for channels in [1, 2] {
                let sound = noise(channels, 6000);
                let whole = analyse(&sound, &settings).unwrap();
                let nx = whole.time.nx;
                assert_eq!(
                    axes(&sound, &settings).unwrap(),
                    (whole.time, whole.frequency)
                );
                for splits in [
                    vec![0, nx],
                    vec![0, 1, nx],
                    vec![0, 0, 13, 64, nx / 2, nx - 1, nx, nx],
                ] {
                    let mut joined = Vec::new();
                    for range in splits.windows(2) {
                        let tile = analyse_frames(&sound, &settings, range[0]..range[1]).unwrap();
                        assert_eq!(tile.time.nx, range[1] - range[0]);
                        assert_eq!(tile.time.x1, whole.time.x(range[0]));
                        assert_eq!(
                            (tile.time.xmin, tile.time.xmax),
                            (whole.time.xmin, whole.time.xmax)
                        );
                        assert_eq!(tile.frequency, whole.frequency);
                        joined.extend(tile.power);
                    }
                    assert_eq!(joined, whole.power);

                    let plan = Plan::new(&sound, &settings).unwrap();
                    let parts: Vec<Vec<f64>> = splits
                        .windows(2)
                        .map(|r| compute(&plan.job(&sound, r[0]..r[1]).unwrap()).unwrap())
                        .collect();
                    assert_eq!(plan.finish(0..nx, &parts).unwrap(), whole);
                }
            }
        }
    }

    #[test]
    fn malformed_jobs_are_refused() {
        let sound = noise(2, 3000);
        let plan = Plan::new(&sound, &SpectrogramSettings::default()).unwrap();
        let job = plan.job(&sound, 3..20).unwrap();
        for end in 0..14 {
            assert!(compute(&job[..end]).is_err());
        }
        for i in 0..13 {
            for wrong in [f64::NAN, -1.0, 0.0, 0.5, 1.0, 1e9, 1e300] {
                let mut job = job.clone();
                job[i] = wrong;
                let _ = compute(&job);
            }
        }
    }

    #[test]
    fn unusual_input_gives_a_result_or_an_error() {
        for n in [0, 1, 110, 111, 3000] {
            for window_length in [f64::NAN, -1.0, 0.0, 1e-9, 0.0002, 0.005, 1e300] {
                for step in [f64::NAN, -1.0, 0.0, 1e-300, 0.01, 1e300] {
                    for max_frequency in [f64::NAN, -1.0, 1e-300, 10.0, 5000.0, 1e300] {
                        let settings = SpectrogramSettings {
                            window_shape: WindowShape::Gaussian,
                            window_length,
                            max_frequency,
                            time_step: step,
                            frequency_step: step,
                        };
                        let sound = noise(1, n);
                        if let Ok(s) = analyse(&sound, &settings) {
                            assert_eq!(s.power.len(), s.time.nx * s.frequency.nx);
                            let nx = s.time.nx;
                            for frames in [Range { start: 1, end: 0 }, nx..nx + 1, 0..usize::MAX] {
                                assert!(analyse_frames(&sound, &settings, frames).is_err());
                            }
                            for frames in [0..0, nx..nx] {
                                let empty = analyse_frames(&sound, &settings, frames).unwrap();
                                assert!(empty.power.is_empty());
                            }
                        }
                    }
                }
            }
        }
    }
}
