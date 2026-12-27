//! Sounds through the filter of a linear prediction, and through its inverse: LPC/Sound_and_LPC.cpp, by David Weenink.
//! Praat filters only the first channel, except in `filter_at`; here it is always all of them.
use super::{Lpc, LpcFrame};
use crate::{
    resample::{resample, PRECISION},
    Error, Result, Sampled, Sound,
};

impl Lpc {
    /// The error of the prediction, in a voice about the sound of the vocal folds: each sample is filtered with the
    /// coefficients of the nearest frame, and is 0 where there is no frame. For the sound that was analysed, see
    /// `resampled`.
    pub fn filter_inverse(&self, sound: &Sound) -> Result<Sound> {
        self.check_rate(sound)?;
        if (sound.axis.xmin, sound.axis.xmax) != (self.axis.xmin, self.axis.xmax) {
            return Err(Error::Analysis(
                "The sound does not have the duration of the one that was analysed.".into(),
            ));
        }
        let mut result = sound.clone();
        for (output, input) in result.channels.iter_mut().zip(&sound.channels) {
            for (i, y) in output.iter_mut().enumerate() {
                match self.frame_of_sample(&sound.axis, i) {
                    Some(frame) => {
                        for (a, x) in frame.coefficients.iter().zip(input[..i].iter().rev()) {
                            *y += a * x;
                        }
                    }
                    None => *y = 0.0,
                }
            }
        }
        result.check_finite()?;
        Ok(result)
    }

    /// A source through the filter; resampled first if its rate is another than that of the analysis. With `use_gain`,
    /// its amplitude follows the square root of the gain.
    pub fn filter(&self, source: &Sound, use_gain: bool) -> Result<Sound> {
        let (from, to) = (
            self.axis.xmin.max(source.axis.xmin),
            self.axis.xmax.min(source.axis.xmax),
        );
        if from >= to {
            return Err(Error::Analysis(
                "The sound and the linear prediction have no time in common.".into(),
            ));
        }
        let mut result = if source.axis.dx == self.sampling_period {
            source.clone()
        } else {
            resample(source, 1.0 / self.sampling_period, PRECISION)?
        };
        let axis = result.axis;
        let first = axis.high_index(from).max(0) as usize;
        let end = ((axis.low_index(to) + 1).max(0) as usize).min(axis.nx);
        let first = first.min(end);
        for channel in &mut result.channels {
            for i in first..end {
                let (before, now) = channel.split_at_mut(i);
                now[0] = match self.frame_of_sample(&axis, i) {
                    Some(frame) => predict(frame, before, now[0]),
                    None => 0.0,
                };
            }
            channel[..first].fill(0.0);
            channel[end..].fill(0.0);
            if use_gain {
                for (i, x) in channel[first..end].iter_mut().enumerate() {
                    *x *= self.amplitude_at(axis.x(first + i));
                }
            }
        }
        result.check_finite()?;
        Ok(result)
    }

    /// The whole sound with the filter, or its inverse, of the frame nearest to `time`.
    pub fn filter_at(&self, sound: &Sound, time: f64, inverse: bool) -> Result<Sound> {
        let Some(frame) = self.frame_at(time).filter(|_| time.is_finite()) else {
            return Err(Error::Analysis("There is no filter at that time.".into()));
        };
        let mut result = sound.clone();
        for (output, input) in result.channels.iter_mut().zip(&sound.channels) {
            for i in 0..output.len() {
                output[i] = if inverse {
                    let earlier = input[..i].iter().rev();
                    let terms = frame.coefficients.iter().zip(earlier);
                    terms.fold(input[i], |sum, (a, x)| sum + a * x)
                } else {
                    predict(frame, &output[..i], output[i])
                };
            }
        }
        result.check_finite()?;
        Ok(result)
    }

    fn check_rate(&self, sound: &Sound) -> Result<()> {
        if sound.axis.dx == self.sampling_period {
            Ok(())
        } else {
            Err(Error::Analysis(format!(
                "The sound has {:.0} samples per second, but the one that was analysed had {:.0}.",
                sound.sample_rate(),
                1.0 / self.sampling_period
            )))
        }
    }

    /// The frame nearest to a sample, if it is not beyond the first or the last.
    fn frame_of_sample(&self, axis: &Sampled, i: usize) -> Option<&LpcFrame> {
        let nearest = self.axis.nearest_index(axis.x(i));
        self.frames.get(usize::try_from(nearest).ok()?)
    }

    /// Between frames the amplitude changes linearly; one step beyond the first and the last it is 0.
    fn amplitude_at(&self, time: f64) -> f64 {
        let place = self.axis.index(time) + 1.0; // from 1, as the rounding matters
        let left = place.floor();
        let phase = place - left;
        let amplitude = |i: f64| {
            let frame = (i >= 1.0).then(|| self.frames.get(i as usize - 1));
            frame.flatten().map_or(0.0, |frame| frame.gain.sqrt())
        };
        phase * amplitude(left + 1.0) + (1.0 - phase) * amplitude(left)
    }
}

/// The next output of the filter for this input.
fn predict(frame: &LpcFrame, before: &[f64], input: f64) -> f64 {
    let terms = frame.coefficients.iter().zip(before.iter().rev());
    terms.fold(input, |sum, (a, y)| sum - a * y)
}
