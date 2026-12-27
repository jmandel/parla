//! Minima and maxima of a waveform for each column of pixels.

/// Samples that are summarised together, so that an hour can be drawn without visiting every sample.
const BLOCK: usize = 256;

pub struct Peaks {
    blocks: Vec<(f64, f64)>,
}

fn extremes(values: impl Iterator<Item = (f64, f64)>) -> (f64, f64) {
    values.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), (a, b)| {
        (lo.min(a), hi.max(b))
    })
}

fn pairs(samples: &[f64]) -> impl Iterator<Item = (f64, f64)> + '_ {
    samples.iter().map(|&x| (x, x))
}

impl Peaks {
    pub fn new(samples: &[f64]) -> Self {
        Peaks {
            blocks: samples.chunks(BLOCK).map(|c| extremes(pairs(c))).collect(),
        }
    }

    /// Minimum and maximum of `samples[start..end]`, which must not be empty.
    fn range(&self, samples: &[f64], start: usize, end: usize) -> (f64, f64) {
        let (first, last) = (start.div_ceil(BLOCK), end / BLOCK);
        if first >= last {
            return extremes(pairs(&samples[start..end]));
        }
        extremes(
            pairs(&samples[start..first * BLOCK])
                .chain(self.blocks[first..last].iter().copied())
                .chain(pairs(&samples[last * BLOCK..end])),
        )
    }

    /// Minimum and maximum alternating for `columns` equal stretches between two positions, given
    /// in samples (sample `i` has its centre at `i`). NaN outside the recording. A column between
    /// two samples gets the value of the line that connects them.
    pub fn columns(&self, samples: &[f64], from: f64, to: f64, columns: usize) -> Vec<f32> {
        let width = (to - from) / columns as f64;
        let edge = |column: usize| from + column as f64 * width;
        let index = |x: f64| (x.ceil().max(0.0) as usize).min(samples.len());
        (0..columns)
            .flat_map(|c| {
                let (start, end) = (index(edge(c)), index(edge(c + 1)));
                if start < end {
                    let (lo, hi) = self.range(samples, start, end);
                    return [lo as f32, hi as f32];
                }
                let middle = edge(c) + 0.5 * width;
                let value = if middle < -0.5 || middle > samples.len() as f64 - 0.5 {
                    f64::NAN
                } else {
                    let middle = middle.clamp(0.0, samples.len() as f64 - 1.0);
                    let left = middle as usize;
                    let right = (left + 1).min(samples.len() - 1);
                    samples[left] + (middle - left as f64) * (samples[right] - samples[left])
                };
                [value as f32; 2]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equals_a_plain_search_at_every_zoom() {
        let samples: Vec<f64> = (0..5000).map(|i| ((i * i) as f64 * 0.01).sin()).collect();
        let peaks = Peaks::new(&samples);
        for (from, to, columns) in [(0.0, 5000.0, 7), (13.2, 4100.9, 3), (900.0, 1500.0, 100)] {
            let got = peaks.columns(&samples, from, to, columns);
            let width = (to - from) / columns as f64;
            for c in 0..columns {
                let inside = |i: &usize| {
                    let x = *i as f64;
                    x >= from + c as f64 * width && x < from + (c + 1) as f64 * width
                };
                let (lo, hi) = extremes((0..5000).filter(inside).map(|i| (samples[i], samples[i])));
                assert_eq!(&got[2 * c..2 * c + 2], [lo as f32, hi as f32]);
            }
        }
    }

    #[test]
    fn between_samples_and_outside() {
        let samples = [0.0, 1.0, 0.0];
        let got = Peaks::new(&samples).columns(&samples, 0.1, 0.9, 2);
        assert!((got[0] - 0.3).abs() < 1e-6 && got[0] == got[1]);
        assert!((got[2] - 0.7).abs() < 1e-6);
        let got = Peaks::new(&samples).columns(&samples, -5.0, 10.0, 15);
        assert!(got[0].is_nan() && got[29].is_nan());
        assert_eq!(&got[10..12], [0.0, 0.0]);
    }
}
