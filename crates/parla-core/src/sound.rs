use crate::{elementary::exp, Error, Result, Sampled};
use std::f64::consts::PI;

/// More than half an hour at 44.1 kHz; a larger sound may not fit in memory.
const MOST_SAMPLES: f64 = 1e8;

/// Sound pressure samples, one vector per channel.
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub axis: Sampled,
    pub channels: Vec<Vec<f64>>,
}

impl Sound {
    /// A sound starting at time 0. All channels must have the same length.
    pub fn new(sample_rate: f64, channels: Vec<Vec<f64>>) -> Self {
        let nx = channels.first().map_or(0, Vec::len);
        assert!(channels.iter().all(|c| c.len() == nx));
        let dx = 1.0 / sample_rate;
        Sound {
            axis: Sampled {
                xmin: 0.0,
                xmax: nx as f64 / sample_rate, // not nx * dx: Praat's rounding
                nx,
                dx,
                x1: 0.5 * dx,
            },
            channels,
        }
    }

    pub fn sample_rate(&self) -> f64 {
        1.0 / self.axis.dx
    }

    /// Mean of the channels at sample `i`: Praat's `Sound_LEVEL_MONO`.
    pub fn mono(&self, i: usize) -> f64 {
        self.channels.iter().map(|c| c[i]).sum::<f64>() / self.channels.len() as f64
    }

    /// `Sound_preEmphasize_inplace`: from this frequency on, 6 dB more per octave.
    pub(crate) fn pre_emphasise(&mut self, from: f64) {
        let factor = exp(-2.0 * PI * from * self.axis.dx);
        for channel in &mut self.channels {
            for i in (1..channel.len()).rev() {
                channel[i] -= factor * channel[i - 1];
            }
        }
    }

    /// The samples whose centres lie in `[from, to]`, with time starting again at 0:
    /// `Sound_extractPart` with a rectangular window, clipped to the recording. `None` if there are none.
    pub fn part(&self, from: f64, to: f64) -> Option<Sound> {
        let (from, to) = (from.max(self.axis.xmin), to.min(self.axis.xmax));
        let samples = self.axis.window(from, to);
        if samples.is_empty() {
            return None;
        }
        Some(Sound {
            axis: Sampled {
                xmin: 0.0,
                xmax: to - from,
                nx: samples.len(),
                dx: self.axis.dx,
                x1: self.axis.x(samples.start) - from,
            },
            channels: self
                .channels
                .iter()
                .map(|c| c[samples.clone()].to_vec())
                .collect(),
        })
    }

    /// The largest absolute value of a sample in any channel.
    pub fn peak(&self) -> f64 {
        let samples = self.channels.iter().flatten();
        samples.fold(0.0, |m, x| m.max(x.abs()))
    }

    /// Multiplies all channels so that the largest sample gets this absolute value, which silence
    /// cannot: `Vector_scale`.
    pub fn scale_peak(&mut self, peak: f64) -> Result<()> {
        self.check_finite()?;
        let largest = self.peak();
        if largest != 0.0 {
            let factor = peak / largest;
            if !factor.is_finite() {
                return Err(out_of_range());
            }
            self.channels
                .iter_mut()
                .flatten()
                .for_each(|x| *x *= factor);
        }
        Ok(())
    }

    pub(crate) fn check_finite(&self) -> Result<()> {
        if self.channels.iter().flatten().all(|x| x.is_finite()) {
            Ok(())
        } else {
            Err(out_of_range())
        }
    }

    /// An empty channel for `[xmin, xmax]`, with its samples centred in it.
    pub(crate) fn silence(xmin: f64, xmax: f64, rate: f64) -> Result<Sound> {
        Self::silence_of(xmin, xmax, rate, ((xmax - xmin) * rate).floor() + 1.0)
    }

    pub(crate) fn silence_of(xmin: f64, xmax: f64, rate: f64, samples: f64) -> Result<Sound> {
        if !(rate > 0.0 && rate.is_finite()) {
            return Err(Error::Setting(
                "The sampling frequency must be a positive number.".into(),
            ));
        }
        if !(samples >= 1.0 && xmax >= xmin) {
            return Err(Error::Setting(
                "The end of the sound must come after its start.".into(),
            ));
        }
        if samples > MOST_SAMPLES {
            return Err(Error::Setting(format!(
                "A sound of {:.0} s at {rate:.0} Hz is too long to make.",
                xmax - xmin
            )));
        }
        let nx = samples as usize;
        let dx = 1.0 / rate;
        let middle = 0.5 * (xmin + xmax);
        Ok(Sound {
            axis: Sampled {
                xmin,
                xmax,
                nx,
                dx,
                x1: middle - 0.5 * (samples - 1.0) * dx,
            },
            channels: vec![vec![0.0; nx]],
        })
    }

    /// `Sound_extractChannel`; `channel` counts from 0.
    pub fn one_channel(&self, channel: usize) -> Option<Sound> {
        Some(Sound {
            axis: self.axis,
            channels: vec![self.channels.get(channel)?.clone()],
        })
    }

    pub fn to_mono(&self) -> Sound {
        Sound {
            axis: self.axis,
            channels: vec![(0..self.axis.nx).map(|i| self.mono(i)).collect()],
        }
    }
}

fn out_of_range() -> Error {
    Error::Analysis("With these settings the samples are too large or too small to compute.".into())
}
