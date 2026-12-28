//! Real FFTs. There are three:
//!
//! - `fftpack::Fftpack` is the transform Praat uses, with the same rounding errors, for powers of two. Use it for
//!   whatever covers a whole recording (filters, resampling, spectra). What such a filter leaves of digital silence
//!   is only the rounding errors of the transform, and pitch and formant analysis are independent of loudness, so
//!   there they give Praat's results only with Praat's errors. The spectrogram uses it too; it is fast enough.
//! - `correlation::Correlation` gives the correlations of single pitch frames, tens of thousands per minute, in about
//!   half the time. Its rounding errors are relative to the frame's own loudness, and where they could still make a
//!   peak, `pitch.rs` replaces its results by exact sums.
//! - [`RealFft`] is for lengths that are not powers of two: exact-length spectra. Only this calls `rustfft`.

use rustfft::{num_complex::Complex, Fft, FftPlanner};
use std::sync::Arc;

pub use crate::fftpack::Fftpack;

pub type C64 = Complex<f64>;

/// Unnormalised transforms of a fixed length: `inverse(forward(x)) == n * x`,
/// as with Praat's `NUMfft_forward` / `NUMfft_backward`.
#[derive(Clone)]
pub struct RealFft {
    n: usize,
    fwd: Arc<dyn Fft<f64>>,
    inv: Arc<dyn Fft<f64>>,
}

impl RealFft {
    pub fn new(n: usize) -> Self {
        let mut p = FftPlanner::new();
        RealFft {
            n,
            fwd: p.plan_fft_forward(n),
            inv: p.plan_fft_inverse(n),
        }
    }

    /// Bins `0..=n/2`, with the `exp(-i...)` sign convention. `x` is zero-padded to `n`.
    pub fn forward(&self, x: &[f64]) -> Vec<C64> {
        assert!(x.len() <= self.n);
        let mut bins: Vec<C64> = x.iter().map(|&v| C64::new(v, 0.0)).collect();
        bins.resize(self.n, C64::default());
        self.fwd.process(&mut bins);
        bins.truncate(self.n / 2 + 1);
        if let (0, Some(last)) = (self.n % 2, bins.last_mut()) {
            // At half the sampling rate, the transform of a real signal is real.
            last.im = 0.0;
        }
        bins
    }

    pub fn inverse(&self, bins: &[C64]) -> Vec<f64> {
        assert_eq!(bins.len(), (self.n / 2 + 1).min(self.n));
        let mut x = vec![C64::default(); self.n];
        x[..bins.len()].copy_from_slice(bins);
        for k in 1..self.n.div_ceil(2) {
            x[self.n - k] = bins[k].conj();
        }
        self.inv.process(&mut x);
        x.into_iter().map(|z| z.re).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signal(n: usize) -> Vec<f64> {
        (0..n).map(|i| ((i * i) as f64 * 0.37).sin()).collect()
    }

    #[test]
    fn round_trips_scaled_by_n() {
        for n in [1, 2, 3, 4, 6, 8, 9, 512, 1000] {
            let x = signal(n);
            let f = RealFft::new(n);
            for (a, b) in x.iter().zip(f.inverse(&f.forward(&x))) {
                assert!((a * n as f64 - b).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn forward_is_the_fourier_sum() {
        for n in [1, 2, 3, 6, 7, 16] {
            let x = signal(n);
            // Shorter input is padded with zeros.
            let x = &x[..n - n / 4];
            let bins = RealFft::new(n).forward(x);
            assert_eq!(bins.len(), if n == 1 { 1 } else { n / 2 + 1 });
            for (k, bin) in bins.iter().enumerate() {
                let sum: C64 = x
                    .iter()
                    .enumerate()
                    .map(|(j, &v)| C64::cis(-std::f64::consts::TAU * (j * k) as f64 / n as f64) * v)
                    .sum();
                assert!((sum - bin).norm() < 1e-12, "n {n}, bin {k}");
            }
        }
    }

    #[test]
    fn nothing_in_nothing_out() {
        let f = RealFft::new(0);
        assert!(f.forward(&[]).is_empty());
        assert!(f.inverse(&[]).is_empty());
    }
}
