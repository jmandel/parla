//! The real Fourier transform Praat uses, for powers of two: dwsys/NUMfft_core.h, by Monty, after FFTPACK
//! by Paul N. Swarztrauber (public domain).
//!
//! See `fft.rs` for when to use it.
use crate::elementary::sin_cos;
use crate::fft::C64;
use crate::pair::Pair;
use std::f64::consts::{FRAC_1_SQRT_2, PI, SQRT_2};

/// Unnormalised transforms of a fixed length between samples and `[re 0, re 1, im 1, re 2, ..., re n/2]`.
pub(crate) struct Fftpack {
    n: usize,
    /// Passes in the order of the backward transform.
    passes: Vec<Pass>,
    scratch: Vec<f64>,
}

struct Pass {
    /// Transforms done side by side, and values per transform in each of the 2 or 4 parts.
    groups: usize,
    len: usize,
    /// `(cos, sin)` for each part but the first.
    twiddles: Vec<Vec<[f64; 2]>>,
}

impl Fftpack {
    /// `n` must be a power of two.
    pub fn new(n: usize) -> Self {
        assert!(n.is_power_of_two());
        let bits = n.trailing_zeros() as usize;
        let radices = std::iter::repeat_n(2, bits % 2).chain(std::iter::repeat_n(4, bits / 2));
        let mut groups = 1;
        let passes = radices
            .map(|radix| {
                let len = n / (groups * radix);
                let twiddles = |part: usize| {
                    (1..len.div_ceil(2))
                        .map(|k| twiddle(n, part * groups, k))
                        .collect()
                };
                let pass = Pass {
                    groups,
                    len,
                    twiddles: (1..radix).map(twiddles).collect(),
                };
                groups *= radix;
                pass
            })
            .collect();
        Fftpack {
            n,
            passes,
            scratch: vec![0.0; n],
        }
    }

    pub fn forward(&mut self, data: &mut Vec<f64>) {
        assert_eq!(data.len(), self.n);
        for pass in self.passes.iter().rev() {
            match &pass.twiddles[..] {
                [w] => forward2_pass(pass, w, data, &mut self.scratch),
                [w1, w2, w3] => forward4_pass(pass, [w1, w2, w3], data, &mut self.scratch),
                _ => unreachable!("only radix 2 and 4"),
            }
            std::mem::swap(data, &mut self.scratch);
        }
    }

    pub fn backward(&mut self, data: &mut Vec<f64>) {
        assert_eq!(data.len(), self.n);
        for pass in &self.passes {
            match &pass.twiddles[..] {
                [w] => backward2_pass(pass, w, data, &mut self.scratch),
                [w1, w2, w3] => backward4_pass(pass, [w1, w2, w3], data, &mut self.scratch),
                _ => unreachable!("only radix 2 and 4"),
            }
            std::mem::swap(data, &mut self.scratch);
        }
    }
}

impl Fftpack {
    #[cfg(test)]
    /// Transforms samples into bins `0..=n/2`, as `RealFft::forward`; pads with zeros.
    pub fn bins(&mut self, mut data: Vec<f64>) -> Vec<C64> {
        data.resize(self.n, 0.0);
        self.forward(&mut data);
        let (pairs, last) = data[1..].as_chunks::<2>();
        let zero_frequency = C64::new(data[0], 0.0);
        std::iter::once(zero_frequency)
            .chain(pairs.iter().map(|&[re, im]| C64::new(re, im)))
            .chain(last.iter().map(|&re| C64::new(re, 0.0)))
            .collect()
    }

    /// As `RealFft::inverse`.
    pub fn samples(&mut self, bins: &[C64]) -> Vec<f64> {
        let parts = bins.iter().flat_map(|bin| [bin.re, bin.im]);
        let mut data: Vec<f64> = parts
            .enumerate()
            .filter(|p| p.0 != 1)
            .map(|p| p.1)
            .collect();
        data.truncate(self.n);
        self.backward(&mut data);
        data
    }
}

/// `[cos, sin]` of `2π k multiple / n`, rounded as in the original, which first computes the angle for `k = 1`.
/// If `multiple` is a power of two times another, so is that angle, exactly.
pub(crate) fn twiddle(n: usize, multiple: usize, k: usize) -> [f64; 2] {
    let angle = multiple as f64 * (2.0 * PI / n as f64);
    let (sin, cos) = sin_cos(k as f64 * angle);
    [cos, sin]
}

/// `(a + ib) * (cos - i sin)`
fn turn_back([cos, sin]: [f64; 2], [a, b]: [f64; 2]) -> [f64; 2] {
    [cos * a + sin * b, cos * b - sin * a]
}

/// `(a + ib) * (cos + i sin)`
fn turn([cos, sin]: [f64; 2], [a, b]: [f64; 2]) -> [f64; 2] {
    [cos * a - sin * b, cos * b + sin * a]
}

// First the steps for single bins, for `long_fft.rs`; then the passes over all of them. Those have the same steps
// written out, which the compiler turns into code that takes a fifth less time; a test compares the results.

/// Joins bin `k` of two transforms of `len` values, each with its real and imaginary part, into bins `k` and
/// `len - k` of one of `2 len`.
#[inline(always)]
pub(crate) fn forward2(w: [f64; 2], [a, b]: [[f64; 2]; 2]) -> [[f64; 2]; 2] {
    let [re, im] = turn_back(w, b);
    [[a[0] + re, a[1] + im], [a[0] - re, im - a[1]]]
}

#[inline(always)]
pub(crate) fn backward2(w: [f64; 2], [x, mirror]: [[f64; 2]; 2]) -> [[f64; 2]; 2] {
    let b = turn(w, [x[0] - mirror[0], x[1] + mirror[1]]);
    [[x[0] + mirror[0], x[1] - mirror[1]], b]
}

/// `(a + ib) * (cos - i sin)`, as `turn_back`.
#[inline(always)]
fn turn_pair_back([cos, sin]: [f64; 2], ab: [f64; 2]) -> Pair {
    let ab = Pair::from(ab);
    ab * cos + (ab.swapped() * sin).conj()
}

/// `(a + ib) * (cos + i sin)`, as `turn`.
#[inline(always)]
fn turn_pair([cos, sin]: [f64; 2], ab: Pair) -> [f64; 2] {
    (ab * cos + (ab.swapped() * Pair::new(-sin, sin))).into()
}

/// Joins bin `k` of four transforms of `len` values into bins `k`, `len - k`, `len + k` and `2 len - k` of one of
/// `4 len`. Zeros may have another sign than in the original.
#[inline(always)]
pub(crate) fn forward4([w1, w2, w3]: [[f64; 2]; 3], [a, b, c, d]: [[f64; 2]; 4]) -> [[f64; 2]; 4] {
    let a = Pair::from(a);
    let (b, c, d) = (
        turn_pair_back(w1, b),
        turn_pair_back(w2, c),
        turn_pair_back(w3, d),
    );
    let (sum, other_sum) = (b + d, a + c);
    let (difference, turned) = (a - c, (b - d).swapped().conj());
    [
        (sum + other_sum).into(),
        (difference - turned).conj().into(),
        (difference + turned).into(),
        (other_sum - sum).conj().into(),
    ]
}

#[inline(always)]
pub(crate) fn backward4([w1, w2, w3]: [[f64; 2]; 3], [x, y, z, u]: [[f64; 2]; 4]) -> [[f64; 2]; 4] {
    let (x, y) = (Pair::from(x), Pair::from(y).conj());
    let (z, u) = (Pair::from(z), Pair::from(u).conj());
    let (sum, difference) = (x + u, x - u);
    let (other_sum, turned) = (z + y, (z - y).swapped().conj());
    [
        (sum + other_sum).into(),
        turn_pair(w1, difference - turned),
        turn_pair(w2, sum - other_sum),
        turn_pair(w3, difference + turned),
    ]
}

/// Joins the first values of four transforms of `len` values into those in places 0 and `4 len - 1`, and in
/// `2 len - 1` and `2 len`.
#[inline(always)]
pub(crate) fn forward4_first([a, b, c, d]: [f64; 4]) -> [[f64; 2]; 2] {
    let (r1, r2) = (b + d, a + c);
    [[r1 + r2, r2 - r1], [a - c, d - b]]
}

#[inline(always)]
pub(crate) fn backward4_first([[first, last], [re, im]]: [[f64; 2]; 2]) -> [f64; 4] {
    let (r3, r4) = (re + re, im + im);
    let (r1, r2) = (first - last, first + last);
    [r2 + r3, r1 - r4, r2 - r3, r1 + r4]
}

/// Joins the last values, if `len > 1`, into those in places `len - 1` and `len`, and in `3 len - 1` and `3 len`.
#[inline(always)]
pub(crate) fn forward4_last([a, b, c, d]: [f64; 4]) -> [[f64; 2]; 2] {
    let i1 = -FRAC_1_SQRT_2 * (b + d);
    let r1 = FRAC_1_SQRT_2 * (b - d);
    [[r1 + a, i1 - c], [a - r1, i1 + c]]
}

#[inline(always)]
pub(crate) fn backward4_last([[re1, im1], [re3, im3]]: [[f64; 2]; 2]) -> [f64; 4] {
    let (i1, i2) = (im1 + im3, im3 - im1);
    let (r1, r2) = (re1 - re3, re1 + re3);
    [r2 + r2, SQRT_2 * (r1 - i1), i2 + i2, -SQRT_2 * (r1 + i1)]
}

fn turn_back_values(w: [f64; 2], a: f64, b: f64) -> (f64, f64) {
    let [re, im] = turn_back(w, [a, b]);
    (re, im)
}

fn turn_values(w: [f64; 2], a: f64, b: f64) -> (f64, f64) {
    let [re, im] = turn(w, [a, b]);
    (re, im)
}

fn forward2_pass(pass: &Pass, w: &[[f64; 2]], input: &[f64], output: &mut [f64]) {
    let len = pass.len;
    let (a, b) = input.split_at(pass.groups * len);
    for ((a, b), out) in a
        .chunks_exact(len)
        .zip(b.chunks_exact(len))
        .zip(output.chunks_exact_mut(2 * len))
    {
        out[0] = a[0] + b[0];
        out[2 * len - 1] = a[0] - b[0];
        for (j, &w) in w.iter().enumerate() {
            let i = 2 * j + 2;
            let (re, im) = turn_back_values(w, b[i - 1], b[i]);
            out[i - 1] = a[i - 1] + re;
            out[i] = a[i] + im;
            out[2 * len - i - 1] = a[i - 1] - re;
            out[2 * len - i] = im - a[i];
        }
        if len > 1 {
            out[len - 1] = a[len - 1];
            out[len] = -b[len - 1];
        }
    }
}

fn backward2_pass(pass: &Pass, w: &[[f64; 2]], input: &[f64], output: &mut [f64]) {
    let len = pass.len;
    let (a, b) = output.split_at_mut(pass.groups * len);
    for ((a, b), x) in a
        .chunks_exact_mut(len)
        .zip(b.chunks_exact_mut(len))
        .zip(input.chunks_exact(2 * len))
    {
        a[0] = x[0] + x[2 * len - 1];
        b[0] = x[0] - x[2 * len - 1];
        for (j, &w) in w.iter().enumerate() {
            let i = 2 * j + 2;
            let mirror = 2 * len - i;
            a[i - 1] = x[i - 1] + x[mirror - 1];
            a[i] = x[i] - x[mirror];
            (b[i - 1], b[i]) = turn_values(w, x[i - 1] - x[mirror - 1], x[i] + x[mirror]);
        }
        if len > 1 {
            a[len - 1] = x[len - 1] + x[len - 1];
            b[len - 1] = -(x[len] + x[len]);
        }
    }
}

fn forward4_pass(pass: &Pass, [w1, w2, w3]: [&[[f64; 2]]; 3], input: &[f64], output: &mut [f64]) {
    let len = pass.len;
    let part = |j: usize| input[j * pass.groups * len..][..pass.groups * len].chunks_exact(len);
    for ((((a, b), c), d), out) in part(0)
        .zip(part(1))
        .zip(part(2))
        .zip(part(3))
        .zip(output.chunks_exact_mut(4 * len))
    {
        let (r1, r2) = (b[0] + d[0], a[0] + c[0]);
        out[0] = r1 + r2;
        out[4 * len - 1] = r2 - r1;
        out[2 * len - 1] = a[0] - c[0];
        if len == 1 {
            out[2] = d[0] - b[0];
            continue;
        }
        out[2 * len] = d[0] - b[0];
        let (first, second) = out.split_at_mut(2 * len);
        for (j, ((&w1, &w2), &w3)) in w1.iter().zip(w2).zip(w3).enumerate() {
            let i = 2 * j + 2;
            let mirror = 2 * len - i;
            let (cr2, ci2) = turn_back_values(w1, b[i - 1], b[i]);
            let (cr3, ci3) = turn_back_values(w2, c[i - 1], c[i]);
            let (cr4, ci4) = turn_back_values(w3, d[i - 1], d[i]);
            let (r1, r4) = (cr2 + cr4, cr4 - cr2);
            let (i1, i4) = (ci2 + ci4, ci2 - ci4);
            let (i2, i3) = (a[i] + ci3, a[i] - ci3);
            let (r2, r3) = (a[i - 1] + cr3, a[i - 1] - cr3);
            first[i - 1] = r1 + r2;
            first[i] = i1 + i2;
            first[mirror - 1] = r3 - i4;
            first[mirror] = r4 - i3;
            second[i - 1] = i4 + r3;
            second[i] = r4 + i3;
            second[mirror - 1] = r2 - r1;
            second[mirror] = i1 - i2;
        }
        let last = len - 1;
        let half_sqrt2 = std::f64::consts::FRAC_1_SQRT_2;
        let i1 = -half_sqrt2 * (b[last] + d[last]);
        let r1 = half_sqrt2 * (b[last] - d[last]);
        first[last] = r1 + a[last];
        first[len] = i1 - c[last];
        second[last] = a[last] - r1;
        second[len] = i1 + c[last];
    }
}

fn backward4_pass(pass: &Pass, [w1, w2, w3]: [&[[f64; 2]]; 3], input: &[f64], output: &mut [f64]) {
    let len = pass.len;
    let (ab, cd) = output.split_at_mut(2 * pass.groups * len);
    let (a, b) = ab.split_at_mut(pass.groups * len);
    let (c, d) = cd.split_at_mut(pass.groups * len);
    for ((((a, b), c), d), x) in a
        .chunks_exact_mut(len)
        .zip(b.chunks_exact_mut(len))
        .zip(c.chunks_exact_mut(len))
        .zip(d.chunks_exact_mut(len))
        .zip(input.chunks_exact(4 * len))
    {
        let r3 = x[2 * len - 1] + x[2 * len - 1];
        let r4 = x[2 * len] + x[2 * len];
        let (r1, r2) = (x[0] - x[4 * len - 1], x[0] + x[4 * len - 1]);
        a[0] = r2 + r3;
        b[0] = r1 - r4;
        c[0] = r2 - r3;
        d[0] = r1 + r4;
        if len == 1 {
            continue;
        }
        let (first, second) = x.split_at(2 * len);
        for (j, ((&w1, &w2), &w3)) in w1.iter().zip(w2).zip(w3).enumerate() {
            let i = 2 * j + 2;
            let mirror = 2 * len - i;
            let (i1, i2) = (first[i] + second[mirror], first[i] - second[mirror]);
            let (i3, r4) = (second[i] - first[mirror], second[i] + first[mirror]);
            let r1 = first[i - 1] - second[mirror - 1];
            let r2 = first[i - 1] + second[mirror - 1];
            let i4 = second[i - 1] - first[mirror - 1];
            let r3 = second[i - 1] + first[mirror - 1];
            a[i - 1] = r2 + r3;
            a[i] = i2 + i3;
            (b[i - 1], b[i]) = turn_values(w1, r1 - r4, i1 + i4);
            (c[i - 1], c[i]) = turn_values(w2, r2 - r3, i2 - i3);
            (d[i - 1], d[i]) = turn_values(w3, r1 + r4, i1 - i4);
        }
        let last = len - 1;
        let (i1, i2) = (first[len] + second[len], second[len] - first[len]);
        let (r1, r2) = (first[last] - second[last], first[last] + second[last]);
        a[last] = r2 + r2;
        b[last] = SQRT_2 * (r1 - i1);
        c[last] = i2 + i2;
        d[last] = -SQRT_2 * (r1 + i1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fft::RealFft;

    #[test]
    fn agrees_with_the_other_transform_and_inverts() {
        for bits in 0..12 {
            let n = 1 << bits;
            let x: Vec<f64> = (0..n)
                .map(|i| ((i * i) as f64 * 0.37 + 1.0).sin())
                .collect();
            let mut fft = Fftpack::new(n);
            let bins = fft.bins(x.clone());
            let other = RealFft::new(n).forward(&x);
            assert_eq!(bins.len(), other.len());
            for (a, b) in bins.iter().zip(other) {
                assert!((a - b).norm() < 1e-10, "{n}");
            }
            for (a, b) in x.iter().zip(fft.samples(&bins)) {
                assert!((a * n as f64 - b).abs() < 1e-9, "{n}");
            }
        }
    }
}
