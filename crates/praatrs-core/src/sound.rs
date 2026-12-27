use crate::Sampled;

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

    pub fn to_mono(&self) -> Sound {
        Sound {
            axis: self.axis,
            channels: vec![(0..self.axis.nx).map(|i| self.mono(i)).collect()],
        }
    }
}
