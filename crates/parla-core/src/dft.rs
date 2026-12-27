//! The Fourier transform of any length, for the short windows of noise reduction, whose length Praat takes as it is
//! (often a prime): Bluestein's method, a convolution by transforms of a power of two.
use crate::{elementary::sin_cos, fft::C64};
use std::f64::consts::PI;

pub(crate) struct Dft {
    n: usize,
    /// `exp(-i pi k^2 / n)`
    chirp: Vec<C64>,
    /// The transform of the conjugate of `chirp`, in the order that `scatter` leaves, divided by its length.
    kernel: Vec<C64>,
    /// `exp(-2 pi i k / m)` for `k` below `m / 2`, `m` being the length of `kernel`.
    turns: Vec<C64>,
}

fn unit(angle: f64) -> C64 {
    let (sin, cos) = sin_cos(angle);
    C64::new(cos, sin)
}

impl Dft {
    pub fn new(n: usize) -> Self {
        let m = (2 * n).next_power_of_two();
        // The angle repeats after `2 n`, and small numbers keep it exact.
        let turned = |k: usize| (k as u64 * k as u64 % (2 * n.max(1)) as u64) as f64;
        let chirp: Vec<C64> = (0..n).map(|k| unit(-PI * turned(k) / n as f64)).collect();
        let turns: Vec<C64> = (0..m / 2)
            .map(|k| unit(-2.0 * PI * k as f64 / m as f64))
            .collect();
        let mut kernel = vec![C64::default(); m];
        for (k, c) in chirp.iter().enumerate() {
            kernel[k] = c.conj() / m as f64;
            kernel[(m - k) % m] = kernel[k];
        }
        scatter(&mut kernel, &turns);
        Dft {
            n,
            chirp,
            kernel,
            turns,
        }
    }

    /// Replaces `n` values by the sums of `value[j] * exp(-2 pi i j k / n)`; `work` is any memory.
    pub fn forward(&self, values: &mut [C64], work: &mut Vec<C64>) {
        assert_eq!(values.len(), self.n);
        work.clear();
        work.extend(values.iter().zip(&self.chirp).map(|(v, c)| v * c));
        work.resize(self.kernel.len(), C64::default());
        scatter(work, &self.turns);
        for (w, k) in work.iter_mut().zip(&self.kernel) {
            *w *= k;
        }
        gather(work, &self.turns);
        for ((v, w), c) in values.iter_mut().zip(&*work).zip(&self.chirp) {
            *v = w * c;
        }
    }

    /// The same with `exp(+2 pi i j k / n)`.
    pub fn backward(&self, values: &mut [C64], work: &mut Vec<C64>) {
        values.iter_mut().for_each(|v| *v = v.conj());
        self.forward(values, work);
        values.iter_mut().for_each(|v| *v = v.conj());
    }
}

/// Transform of a power of two, whose bins stay in the order of their reversed bits. Two of its passes are done at a time.
fn scatter(values: &mut [C64], turns: &[C64]) {
    let mut len = values.len();
    while len >= 4 {
        let step = 2 * turns.len() / len;
        for block in values.chunks_exact_mut(len) {
            each_four(block, turns, step, |[a, b, c, d], w, w2| {
                let (sum, difference) = (a + c, (a - c) * w);
                // The angle of the other half is a quarter turn further.
                let (sum2, difference2) = (b + d, times_minus_i((b - d) * w));
                [
                    sum + sum2,
                    (sum - sum2) * w2,
                    difference + difference2,
                    (difference - difference2) * w2,
                ]
            });
        }
        len /= 4;
    }
    if len == 2 {
        for pair in values.as_chunks_mut::<2>().0 {
            *pair = [pair[0] + pair[1], pair[0] - pair[1]];
        }
    }
}

/// The way back from that order, not divided by the length.
fn gather(values: &mut [C64], turns: &[C64]) {
    let mut len = 1;
    if values.len().trailing_zeros() % 2 == 1 {
        for pair in values.as_chunks_mut::<2>().0 {
            *pair = [pair[0] + pair[1], pair[0] - pair[1]];
        }
        len = 2;
    }
    while len < values.len() {
        len *= 4;
        let step = 2 * turns.len() / len;
        for block in values.chunks_exact_mut(len) {
            each_four(block, turns, step, |[a, b, c, d], w, w2| {
                let (w, w2) = (w.conj(), w2.conj());
                let (b, d) = (b * w2, d * w2);
                let (sum, difference) = (a + b, a - b);
                let (sum2, difference2) = ((c + d) * w, (c - d) * w);
                let turned = -times_minus_i(difference2);
                [
                    sum + sum2,
                    difference + turned,
                    sum - sum2,
                    difference - turned,
                ]
            });
        }
    }
}

fn times_minus_i(x: C64) -> C64 {
    C64::new(x.im, -x.re)
}

/// Calls `join` with the values in the same place of the four quarters, and the factors for that place and for twice it.
#[inline(always)]
fn each_four(
    block: &mut [C64],
    turns: &[C64],
    step: usize,
    join: impl Fn([C64; 4], C64, C64) -> [C64; 4],
) {
    let (first, second) = block.split_at_mut(block.len() / 2);
    let quarter = first.len() / 2;
    let (a, b) = first.split_at_mut(quarter);
    let (c, d) = second.split_at_mut(quarter);
    let factors = turns
        .iter()
        .step_by(step)
        .zip(turns.iter().step_by(2 * step));
    let places = a.iter_mut().zip(b).zip(c.iter_mut().zip(d));
    for (((a, b), (c, d)), (w, w2)) in places.zip(factors) {
        [*a, *b, *c, *d] = join([*a, *b, *c, *d], *w, *w2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_the_fourier_sum_and_inverts() {
        for n in [1, 2, 3, 4, 12, 61, 128] {
            let x: Vec<C64> = (0..n)
                .map(|i| C64::new((i as f64 * 0.7).sin(), (i as f64 * 1.9).cos()))
                .collect();
            let dft = Dft::new(n);
            let (mut bins, mut work) = (x.clone(), Vec::new());
            dft.forward(&mut bins, &mut work);
            for (k, bin) in bins.iter().enumerate() {
                let term = |(j, x): (usize, &C64)| x * unit(-2.0 * PI * (j * k) as f64 / n as f64);
                let sum: C64 = x.iter().enumerate().map(term).sum();
                assert!((sum - bin).norm() < 1e-12, "n {n}, bin {k}");
            }
            dft.backward(&mut bins, &mut work);
            for (x, back) in x.iter().zip(&bins) {
                assert!((x * n as f64 - back).norm() < 1e-11);
            }
        }
    }
}
