use crate::{Error, Result};
use serde::{Deserialize, Serialize};

/// Evenly spaced samples or frames on a time (or frequency) axis: Praat's `Sampled`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Sampled {
    pub xmin: f64,
    pub xmax: f64,
    pub nx: usize,
    pub dx: f64,
    /// Centre of the first sample.
    pub x1: f64,
}

impl Sampled {
    /// Centre of sample `i` (0-based).
    pub fn x(&self, i: usize) -> f64 {
        self.x1 + i as f64 * self.dx
    }

    /// Real-valued 0-based index of `x`.
    pub fn index(&self, x: f64) -> f64 {
        (x - self.x1) / self.dx
    }

    /// 0-based index of the last sample at or before `x`; may lie outside `0..nx`.
    pub fn low_index(&self, x: f64) -> isize {
        // Rounded as a 1-based index, because Praat's sum may round up to a whole number.
        ((self.index(x) + 1.0).floor() as isize).saturating_sub(1)
    }

    /// 0-based index of the first sample at or after `x`; may lie outside `0..nx`.
    pub fn high_index(&self, x: f64) -> isize {
        ((self.index(x) + 1.0).ceil() as isize).saturating_sub(1)
    }

    /// 0-based index of the sample nearest to `x`; may lie outside `0..nx`.
    pub fn nearest_index(&self, x: f64) -> isize {
        ((self.index(x) + 1.0 + 0.5).floor() as isize).saturating_sub(1)
    }

    /// Samples whose centres lie in `[from, to]`.
    pub fn window(&self, from: f64, to: f64) -> std::ops::Range<usize> {
        let lo = self.index(from).ceil().max(0.0) as usize;
        let hi = (self.index(to).floor() + 1.0).max(0.0) as usize;
        let hi = hi.min(self.nx);
        lo.min(hi)..hi
    }

    /// The part of the domain in a range, where `from >= to` means all of it. `None` if there is none.
    pub(crate) fn part(&self, from: f64, to: f64) -> Option<(f64, f64)> {
        let (xmin, xmax) = (self.xmin, self.xmax);
        if from.is_nan() || to.is_nan() {
            return None;
        }
        if from >= to {
            return (xmin < xmax).then_some((xmin, xmax));
        }
        let (from, to) = (from.max(xmin), to.min(xmax));
        (from < to).then_some((from, to))
    }

    pub fn duration(&self) -> f64 {
        self.dx * self.nx as f64
    }

    /// Frames of length `window` every `step`, centred in the signal: `Sampled_shortTermAnalysis`.
    pub fn short_term_frames(&self, window: f64, step: f64) -> Result<Sampled> {
        let duration = self.duration();
        if window > duration {
            return Err(Error::Analysis(format!(
                "The recording is too short: it lasts {duration:.4} s, but these settings need at least {window:.4} s."
            )));
        }
        let n = ((duration - window) / step).floor() as usize + 1;
        let mid = self.x1 - 0.5 * self.dx + 0.5 * duration;
        let x1 = mid - 0.5 * n as f64 * step + 0.5 * step;
        Ok(Sampled {
            xmin: self.xmin,
            xmax: self.xmax,
            nx: n,
            dx: step,
            x1,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Sampled = Sampled {
        xmin: 0.0,
        xmax: 1.0,
        nx: 10,
        dx: 0.1,
        x1: 0.05,
    };

    #[test]
    fn window_holds_only_samples_inside() {
        assert_eq!(S.window(0.1, 0.4), 1..4);
        assert_eq!(S.window(-5.0, 5.0), 0..10);
        assert!(S.window(2.0, 3.0).is_empty());
        assert!(S.window(-3.0, -2.0).is_empty());
    }

    #[test]
    fn frames_are_centred() {
        let f = S.short_term_frames(0.3, 0.2).unwrap();
        assert_eq!(f.nx, 4);
        assert!((f.x(0) + f.x(f.nx - 1) - 1.0).abs() < 1e-12);
        assert!(S.short_term_frames(1.5, 0.1).is_err());
    }
}
