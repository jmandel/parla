//! Questions about formants: fon/Formant.cpp, by Paul Boersma.
use super::{Formant, FormantPoint};
use crate::track::{Accumulator, Track};

/// `n` is the formant number, from 1. In range queries, `from >= to` means the whole recording.
impl Formant {
    fn frequencies(&self, n: usize) -> Track<'_, impl Fn(usize) -> Option<f64> + '_> {
        self.curve(n, |f| f.frequency)
    }

    fn curve<'a>(
        &'a self,
        n: usize,
        quantity: impl Fn(&FormantPoint) -> f64 + 'a,
    ) -> Track<'a, impl Fn(usize) -> Option<f64> + 'a> {
        Track {
            axis: &self.axis,
            value: move |frame: usize| {
                let formants = &self.frames.get(frame)?.formants;
                formants.get(n.checked_sub(1)?).map(&quantity)
            },
        }
    }

    pub fn value_at_time(&self, n: usize, t: f64) -> Option<f64> {
        self.frequencies(n).value_at(t, true)
    }

    pub fn bandwidth_at_time(&self, n: usize, t: f64) -> Option<f64> {
        self.curve(n, |f| f.bandwidth).value_at(t, true)
    }

    pub fn mean(&self, n: usize, from: f64, to: f64) -> Option<f64> {
        self.frequencies(n).mean(from, to, true)
    }

    /// Of the values in the frames, but around the mean of the interpolated curve, as in Praat.
    pub fn standard_deviation(&self, n: usize, from: f64, to: f64) -> Option<f64> {
        let mean = self.mean(n, from, to)?;
        let mut values = self.frequencies(n).sorted(from, to);
        // Praat leaves them out here and not in the mean; only the method that keeps all formants has them.
        values.retain(|&f| f != 0.0);
        let sum: Accumulator = values.iter().map(|f| (f - mean) * (f - mean)).collect();
        (values.len() > 1).then(|| (sum.value() / (values.len() - 1) as f64).sqrt())
    }

    pub fn quantile(&self, n: usize, from: f64, to: f64, q: f64) -> Option<f64> {
        self.frequencies(n).quantile(from, to, q)
    }

    pub fn quantile_of_bandwidth(&self, n: usize, from: f64, to: f64, q: f64) -> Option<f64> {
        self.curve(n, |f| f.bandwidth).quantile(from, to, q)
    }

    /// Time and value of the lowest frequency; it may lie between frames, on the parabola through three. `None` also
    /// if that parabola goes below 0, where Praat gives only the time.
    pub fn minimum(&self, n: usize, from: f64, to: f64) -> Option<(f64, f64)> {
        let lowest = self.frequencies(n).lowest(from, to, true);
        lowest.filter(|(_, frequency)| *frequency > 0.0)
    }

    pub fn maximum(&self, n: usize, from: f64, to: f64) -> Option<(f64, f64)> {
        self.frequencies(n).highest(from, to, true)
    }

    /// The fewest and the most formants in the frames of a range. `None` if it has no frames.
    pub fn number_of_formants(&self, from: f64, to: f64) -> Option<(usize, usize)> {
        let counts = self
            .frames_in(from, to)?
            .map(|i| self.frames[i].formants.len());
        Some((counts.clone().min()?, counts.max()?))
    }

    fn frames_in(&self, from: f64, to: f64) -> Option<std::ops::Range<usize>> {
        let (from, to) = self.axis.part(from, to)?;
        Some(self.axis.window(from, to))
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        formant::{Formant, FormantFrame, FormantPoint},
        Sampled,
    };

    /// Praat 7.0.04 says 408.542 for F1 of parity/audio/sentence_female.wav with "keep all", 0.5 to 2.1 s; counting
    /// the frames in which F1 is 0 would give 432.297.
    #[test]
    fn frequencies_of_0_count_in_the_mean_but_not_in_the_standard_deviation() {
        let frame = |frequency| FormantFrame {
            intensity: 1.0,
            formants: vec![FormantPoint {
                frequency,
                bandwidth: 50.0,
            }],
        };
        let formant = Formant {
            axis: Sampled {
                xmin: 0.0,
                xmax: 3.0,
                nx: 3,
                dx: 1.0,
                x1: 0.5,
            },
            frames: [400.0, 0.0, 500.0].map(frame).into(),
        };
        let mean = formant.mean(1, 0.0, 3.0).unwrap();
        assert!(mean < 400.0);
        let expected = ((400.0 - mean).powi(2) + (500.0 - mean).powi(2)).sqrt();
        assert_eq!(formant.standard_deviation(1, 0.0, 3.0), Some(expected));
    }
}
