//! Windowed frames: dwtools/SoundFrames.cpp, by David Weenink. They differ from those of `formant.rs` in length,
//! place and window, and their mean is subtracted.
use crate::{elementary::exp, pairwise::mean, Sampled};
use std::ops::Range;

pub(crate) struct Windows {
    /// Of all frames, so that one does not depend on which others are asked for.
    pub axis: Sampled,
    /// Of all samples of the recording.
    pub samples_axis: Sampled,
    /// Physical length of the window, in seconds.
    pub length: f64,
    shape: Vec<f64>,
}

impl Windows {
    pub fn new(axis: Sampled, samples_axis: Sampled, length: f64) -> Self {
        let n = Self::samples(length, samples_axis.dx);
        let (middle, edge) = (0.5 * (n + 1) as f64, exp(-12.0));
        let scale = 1.0 / (1.0 - edge);
        let shape = (1..=n).map(|i| {
            let phase = (i as f64 - middle) / n as f64;
            (exp(-48.0 * phase * phase) - edge) * scale
        });
        Windows {
            axis,
            samples_axis,
            length,
            shape: shape.collect(),
        }
    }

    pub fn samples(length: f64, dx: f64) -> usize {
        (length / dx + 0.5).floor() as usize
    }

    /// Number of the first sample of a frame, which may lie outside the recording.
    fn start(&self, frame: usize) -> isize {
        let middle = self.axis.x(frame);
        self.samples_axis.nearest_index(middle - 0.5 * self.length)
    }

    /// The samples of the recording that these frames need.
    pub fn needed(&self, frames: Range<usize>) -> Range<usize> {
        if frames.is_empty() {
            return 0..0;
        }
        let inside = |i: isize| usize::try_from(i).unwrap_or(0).min(self.samples_axis.nx);
        let end = self.start(frames.end - 1) + self.shape.len() as isize;
        inside(self.start(frames.start))..inside(end)
    }

    /// The mean over the channels of a frame, each without its own mean, times the window. `channels` begin with
    /// sample `first` of the recording; what they do not have is taken for 0.
    pub fn read(&self, channels: &[&[f64]], first: usize, frame: usize) -> Vec<f64> {
        let centred = |channel: &&[f64]| {
            let mean = mean(&self.samples_of(channel, first, frame));
            self.windowed(channel, first, frame, mean)
        };
        let mut channels_of_frame = channels.iter().map(centred);
        let mut all = channels_of_frame.next().unwrap_or_default();
        if channels.len() > 1 {
            for channel in channels_of_frame {
                all.iter_mut().zip(channel).for_each(|(all, x)| *all += x);
            }
            let n = channels.len() as f64;
            all.iter_mut().for_each(|x| *x /= n);
        }
        all
    }

    /// One channel of a frame, less `offset`, times the window.
    pub fn windowed(&self, channel: &[f64], first: usize, frame: usize, offset: f64) -> Vec<f64> {
        let mut samples = self.samples_of(channel, first, frame);
        for (x, w) in samples.iter_mut().zip(&self.shape) {
            *x = (*x - offset) * w;
        }
        samples
    }

    fn samples_of(&self, channel: &[f64], first: usize, frame: usize) -> Vec<f64> {
        let start = self.start(frame).saturating_sub_unsigned(first);
        let sample = |i: usize| {
            let place = usize::try_from(start.saturating_add_unsigned(i)).ok()?;
            channel.get(place).copied()
        };
        (0..self.shape.len())
            .map(|i| sample(i).unwrap_or(0.0))
            .collect()
    }
}
