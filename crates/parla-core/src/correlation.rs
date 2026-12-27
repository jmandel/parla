//! Correlations of short real signals, by a Fourier transform made for only that.
//!
//! The bins are never put in order, which saves sorting them twice, and the transform of the correlation is formed
//! directly from transforms of half the length. This takes less than half the time of a general transform.
//! Being plain arithmetic, it gives the same results in every build and in the browser.
use crate::elementary::sin_cos;
use crate::fft::C64;
use crate::pair::Pair;
use std::ops::{Add, AddAssign, Mul, Range, Sub};

/// Two neighbouring complex numbers.
#[derive(Clone, Copy, Default)]
struct Two {
    re: Pair,
    im: Pair,
}

impl Two {
    fn new(a: C64, b: C64) -> Self {
        Two {
            re: Pair::new(a.re, b.re),
            im: Pair::new(a.im, b.im),
        }
    }

    fn first(self) -> C64 {
        C64::new(self.re.first(), self.im.first())
    }

    fn second(self) -> C64 {
        C64::new(self.re.second(), self.im.second())
    }

    fn conj(self) -> Self {
        Two {
            re: self.re,
            im: -self.im,
        }
    }

    fn times_i(self) -> Self {
        Two {
            re: -self.im,
            im: self.re,
        }
    }

    fn swapped(self) -> Self {
        Two {
            re: self.re.swapped(),
            im: self.im.swapped(),
        }
    }

    fn halved(self) -> Self {
        Two {
            re: self.re * 0.5,
            im: self.im * 0.5,
        }
    }

    fn norm_sqr(self) -> Pair {
        self.re * self.re + self.im * self.im
    }
}

impl Add for Two {
    type Output = Two;
    fn add(self, b: Two) -> Two {
        Two {
            re: self.re + b.re,
            im: self.im + b.im,
        }
    }
}

impl Sub for Two {
    type Output = Two;
    fn sub(self, b: Two) -> Two {
        Two {
            re: self.re - b.re,
            im: self.im - b.im,
        }
    }
}

impl Mul for Two {
    type Output = Two;
    fn mul(self, b: Two) -> Two {
        Two {
            re: self.re * b.re - self.im * b.im,
            im: self.re * b.im + self.im * b.re,
        }
    }
}

impl AddAssign for Two {
    fn add_assign(&mut self, b: Two) {
        *self = *self + b;
    }
}

/// `n` samples are packed into `n / 2` complex numbers: the even ones as real, the odd ones as imaginary parts.
pub(crate) struct Correlation {
    /// Twiddle factors of the radix-4 passes, longest first; the last pass, over 2 or 4 numbers, needs none.
    passes: Vec<Vec<[Two; 3]>>,
    /// `exp(-2πik/n)` for the pair of bins in places 2 and 3.
    first_turn: C64,
    /// The same and its square, for the first bins of the other pairs, in the order of `blocks`.
    turns: Vec<[Two; 2]>,
    first: Vec<Two>,
    second: Vec<Two>,
    product: Vec<Two>,
    result: Vec<f64>,
}

impl Correlation {
    /// `n` must be a power of two and at least 8.
    pub fn new(n: usize) -> Self {
        assert!(n.is_power_of_two() && n >= 8);
        let half = n / 2;
        let turn = |k: usize, of: usize| {
            let (sin, cos) = sin_cos(-std::f64::consts::TAU * k as f64 / of as f64);
            C64::new(cos, sin)
        };
        let two_turns = |k: [usize; 2], of: usize| Two::new(turn(k[0], of), turn(k[1], of));
        let lengths = std::iter::successors(Some(half), |len| Some(len / 4));
        let passes = lengths
            .take_while(|&len| len > 4)
            .map(|len| {
                (0..len / 4)
                    .step_by(2)
                    .map(|j| [1, 2, 3].map(|part| two_turns([part * j, part * (j + 1)], len)))
                    .collect()
            })
            .collect();
        let bits = half.trailing_zeros();
        let bin = |place: usize| place.reverse_bits() >> (usize::BITS - bits);
        let first_places = |b: u32| -> Range<usize> { 1 << b..3 << (b - 1) };
        let turns = (2..bits)
            .flat_map(|b| first_places(b).step_by(2))
            .map(|place| [bin(place), bin(place + 1)])
            .map(|k| [two_turns(k, n), two_turns(k, half)])
            .collect();
        Correlation {
            passes,
            first_turn: turn(bin(2), n),
            turns,
            first: vec![Two::default(); half / 2],
            second: vec![Two::default(); half / 2],
            product: vec![Two::default(); half / 2],
            result: Vec::with_capacity(n),
        }
    }

    /// Circular autocorrelation, times `n`, summed over the signals. They are padded with zeros.
    pub fn auto(&mut self, signals: &[Vec<f64>]) -> &[f64] {
        self.product.fill(Two::default());
        for signal in signals {
            pack(signal, &mut self.first);
            forward(&self.passes, &mut self.first);
            let (x, product) = (&self.first[..], &mut self.product[..]);
            add_first_places(x, x, product, self.first_turn);
            // This is what `cross` does for x = y, simplified.
            for block in blocks(x.len()) {
                let (a, b) = halves_of(&x[block.clone()]);
                let (to_a, to_b) = product[block.clone()].split_at_mut(a.len());
                let to = to_a.iter_mut().zip(to_b.iter_mut().rev());
                let turns = &self.turns[block.start / 2 - 1..];
                for (((a, b), (to_a, to_b)), [turn, _]) in a.iter().zip(b).zip(to).zip(turns) {
                    let b = b.swapped();
                    let (a2, b2) = (a.norm_sqr(), b.norm_sqr());
                    let sum = a2 + b2;
                    let part = turn.im * (a2 - b2) + turn.re * (a.re * b.im + a.im * b.re) * 2.0;
                    let (re, im) = (turn.im * part, turn.re * part);
                    *to_a += Two { re: sum + re, im };
                    *to_b += Two { re: sum - re, im }.swapped();
                }
            }
        }
        self.finish()
    }

    /// Circular correlation of `x` with `y` shifted by 0, 1, 2, ..., times `n`, summed over the pairs of signals.
    pub fn cross<'a>(&mut self, signals: impl Iterator<Item = (&'a [f64], &'a [f64])>) -> &[f64] {
        self.product.fill(Two::default());
        for (x, y) in signals {
            pack(x, &mut self.first);
            pack(y, &mut self.second);
            forward(&self.passes, &mut self.first);
            forward(&self.passes, &mut self.second);
            let (x, y, product) = (&self.first[..], &self.second[..], &mut self.product[..]);
            add_first_places(x, y, product, self.first_turn);
            for block in blocks(x.len()) {
                let (a, b) = halves_of(&x[block.clone()]);
                let (c, d) = halves_of(&y[block.clone()]);
                let (to_a, to_b) = product[block.clone()].split_at_mut(a.len());
                let to = to_a.iter_mut().zip(to_b.iter_mut().rev());
                let turns = &self.turns[block.start / 2 - 1..];
                let bins = a.iter().zip(b).zip(c.iter().zip(d));
                for ((((a, b), (c, d)), (to_a, to_b)), [_, square]) in bins.zip(to).zip(turns) {
                    // The transforms of the even and odd samples are (a + b*) / 2 and (a - b*) / 2i.
                    let (b, d) = (b.swapped().conj(), d.swapped().conj());
                    let (even_x, odd_x) = ((*a + b).conj(), (*a - b).conj());
                    let (even_y, odd_y) = (*c + d, *c - d);
                    let sum = (even_x * even_y + odd_x * odd_y).halved();
                    let difference = (even_x * odd_y - square.conj() * (odd_x * even_y)).halved();
                    *to_a += sum + difference;
                    *to_b += (sum - difference).conj().swapped();
                }
            }
        }
        self.finish()
    }

    fn finish(&mut self) -> &[f64] {
        backward(&self.passes, &mut self.product);
        self.result.clear();
        self.result.extend(self.product.iter().flat_map(|z| {
            let (a, b) = (z.first(), z.second());
            [a.re, a.im, b.re, b.im]
        }));
        &self.result
    }
}

/// What `cross` does, for the first four places, where the pairs are irregular: 0 and 0, 1 and 1, 2 and 3.
fn add_first_places(x: &[Two], y: &[Two], product: &mut [Two], turn: C64) {
    // The bins at zero and half the sampling rate, which are real, share the first place.
    let (x0, y0) = (x[0].first(), y[0].first());
    let zero = (x0.re + x0.im) * (y0.re + y0.im);
    let last = (x0.re - x0.im) * (y0.re - y0.im);
    let middle = x[0].second().conj() * y[0].second() * 2.0;
    product[0] += Two::new(C64::new(zero + last, zero - last), middle);

    let (a, b) = (x[1].first(), x[1].second().conj());
    let (c, d) = (y[1].first(), y[1].second().conj());
    let (even_x, odd_x) = ((a + b).conj(), (a - b).conj());
    let sum = (even_x * (c + d) + odd_x * (c - d)) * 0.5;
    let difference = (even_x * (c - d) - (turn * turn).conj() * odd_x * (c + d)) * 0.5;
    product[1] += Two::new(sum + difference, (sum - difference).conj());
}

fn pack(signal: &[f64], packed: &mut [Two]) {
    let (whole, last) = signal.as_chunks::<4>();
    let two = |&[a, b, c, d]: &[f64; 4]| Two {
        re: Pair::new(a, c),
        im: Pair::new(b, d),
    };
    let (used, rest) = packed.split_at_mut(whole.len());
    for (z, four) in used.iter_mut().zip(whole) {
        *z = two(four);
    }
    rest.fill(Two::default());
    if let Some(z) = rest.first_mut() {
        let mut four = [0.0; 4];
        four[..last.len()].copy_from_slice(last);
        *z = two(&four);
    }
}

/// Bins `k` and `n/2 - k` together hold two bins of the real transform. After the first four places, in bit-reversed
/// order, they lie symmetrically in the blocks 4..8, 8..16, 16..32, ... These are the blocks, in units of `Two`.
fn blocks(len: usize) -> impl Iterator<Item = Range<usize>> {
    std::iter::successors(Some(2..4), |b| Some(b.end..2 * b.end))
        .take_while(move |block| block.end <= len)
}

/// The bins `k` of a block, and the bins `n/2 - k`, but in each of these `Two`s the numbers are in reverse order.
fn halves_of(block: &[Two]) -> (&[Two], std::iter::Rev<std::slice::Iter<'_, Two>>) {
    let (first, second) = block.split_at(block.len() / 2);
    (first, second.iter().rev())
}

fn quarters(block: &mut [Two]) -> [&mut [Two]; 4] {
    let quarter = block.len() / 4;
    let (ab, cd) = block.split_at_mut(2 * quarter);
    let (a, b) = ab.split_at_mut(quarter);
    let (c, d) = cd.split_at_mut(quarter);
    [a, b, c, d]
}

/// Leaves the bins in bit-reversed order.
fn forward(passes: &[Vec<[Two; 3]>], data: &mut [Two]) {
    for twiddles in passes {
        for block in data.chunks_exact_mut(4 * twiddles.len()) {
            let [a, b, c, d] = quarters(block);
            let numbers = a.iter_mut().zip(b).zip(c).zip(d);
            for ((((a, b), c), d), &[w1, w2, w3]) in numbers.zip(twiddles) {
                let (s, t) = (*a + *c, *a - *c);
                let (u, v) = (*b + *d, (*d - *b).times_i());
                *a = s + u;
                *b = (s - u) * w2;
                *c = (t + v) * w1;
                *d = (t - v) * w3;
            }
        }
    }
    if data.len().trailing_zeros() % 2 == 1 {
        for [ab, cd] in data.as_chunks_mut::<2>().0 {
            let (s, t) = (*ab + *cd, *ab - *cd);
            let v = t.second();
            let (t, v) = (t.first(), C64::new(v.im, -v.re));
            *ab = Two::new(s.first() + s.second(), s.first() - s.second());
            *cd = Two::new(t + v, t - v);
        }
    } else {
        halves(data);
    }
}

/// The inverse of `forward`, times the length.
fn backward(passes: &[Vec<[Two; 3]>], data: &mut [Two]) {
    if data.len().trailing_zeros() % 2 == 1 {
        for [ab, cd] in data.as_chunks_mut::<2>().0 {
            let (y0, y2, y1, y3) = (ab.first(), ab.second(), cd.first(), cd.second());
            let v = y1 - y3;
            let even = Two::new(y0 + y2, y0 - y2);
            let odd = Two::new(y1 + y3, C64::new(-v.im, v.re));
            (*ab, *cd) = (even + odd, even - odd);
        }
    } else {
        halves(data);
    }
    for twiddles in passes.iter().rev() {
        for block in data.chunks_exact_mut(4 * twiddles.len()) {
            let [a, b, c, d] = quarters(block);
            let numbers = a.iter_mut().zip(b).zip(c).zip(d);
            for ((((a, b), c), d), &[w1, w2, w3]) in numbers.zip(twiddles) {
                let (y1, y2, y3) = (*c * w1.conj(), *b * w2.conj(), *d * w3.conj());
                let (s, u) = (*a + y2, *a - y2);
                let (t, v) = (y1 + y3, (y1 - y3).times_i());
                *a = s + t;
                *b = u + v;
                *c = s - t;
                *d = u - v;
            }
        }
    }
}

fn halves(data: &mut [Two]) {
    for two in data {
        let (a, b) = (two.first(), two.second());
        *two = Two::new(a + b, a - b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agrees_with_sums_of_products() {
        for n in [8, 16, 32, 64, 128, 256] {
            let signal = |seed: f64, len: usize| -> Vec<f64> {
                (0..len)
                    .map(|i| (seed + (i * i) as f64 * 0.37).sin())
                    .collect()
            };
            let direct = |x: &[f64], y: &[f64], lag: usize| -> f64 {
                let shifted = |i: usize| y.get((i + lag) % n).copied().unwrap_or(0.0);
                x.iter().enumerate().map(|(i, x)| x * shifted(i)).sum()
            };
            let x = [signal(1.0, n - 1), signal(2.0, n / 2)];
            let y = [signal(3.0, n), signal(4.0, n - 2)];
            let mut correlation = Correlation::new(n);
            let auto = correlation.auto(&x).to_vec();
            let pairs = || x.iter().zip(&y).map(|(x, y)| (&x[..], &y[..]));
            let cross = correlation.cross(pairs());
            assert_eq!((auto.len(), cross.len()), (n, n));
            for lag in 0..n {
                let expected: f64 = x.iter().map(|x| direct(x, x, lag)).sum();
                assert!((auto[lag] / n as f64 - expected).abs() < 1e-12, "{n} {lag}");
                let expected: f64 = pairs().map(|(x, y)| direct(x, y, lag)).sum();
                assert!(
                    (cross[lag] / n as f64 - expected).abs() < 1e-12,
                    "{n} {lag}"
                );
            }
        }
    }
}
