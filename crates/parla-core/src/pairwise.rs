//! Praat's sums, inner products and means: pairwise in 80 bits, then rounded to `f64` (melder/PAIRWISE_SUM.h and
//! melder/NUM.cpp, by Paul Boersma).
//!
//! These give Praat's result to the last bit. Linear prediction needs that, see `longdouble.rs`. Nearly always a more
//! precise sum shows what Praat's must round to; only if that lies too close to the border between two numbers is
//! Praat's way followed step by step.
//!
//! The precise sum: every number is split into a multiple of some power of two, the grid, and a small rest. The grid is
//! so coarse that the sum of the products of the multiples is exact, and so fine that the rounding errors in the sum
//! of all else are far below the last digit of the result.
use crate::longdouble::{LongDouble, LongLanes};
use std::ops::Add;

/// `NUMinner`. The shorter one determines the length.
pub(crate) fn inner(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len());
    Scaled::new(&a[..n]).inner(&Scaled::new(&b[..n]))
}

/// `NUMsum2`.
pub(crate) fn sum_of_squares(x: &[f64]) -> f64 {
    let x = Scaled::new(x);
    x.inner(&x)
}

/// `NUMmean`; 0 if there are no numbers.
pub(crate) fn mean(x: &[f64]) -> f64 {
    let n = x.len();
    if n == 0 {
        return 0.0;
    }
    sum(x).rounded(n, n as f64).unwrap_or_else(|| {
        let lanes = |i: [usize; LANES]| LongLanes::new(i.map(|i| x[i]));
        let sum = pairwise(n, &lanes, &|i| LongDouble::from(x[i]));
        (sum / LongDouble::from(n as f64)).into()
    })
}

/// Numbers with a grid that suits them.
#[derive(Clone, Copy)]
pub(crate) struct Scaled<'a> {
    x: &'a [f64],
    /// At least the sum of their squares.
    energy: f64,
    grid: Grid,
}

/// A power of two, and the number that rounds to multiples of it if it is added and subtracted.
#[derive(Clone, Copy)]
struct Grid {
    unit: f64,
    rounder: f64,
}

impl Grid {
    /// The sum of the squares of the multiples is below 2^52 units. `None` if that needs extreme powers.
    fn new(energy: f64) -> Option<Self> {
        if !(1e-250..1e250).contains(&energy) {
            return None;
        }
        // 2^(e / 2 - 25), rounded up, where 2^e is the power of two at or below the energy.
        let exponent = (energy.to_bits() >> 52) as i64 - 1023;
        let unit = f64::from_bits(((exponent.div_euclid(2) + 1 - 25 + 1023) as u64) << 52);
        Some(Grid {
            unit,
            rounder: 1.5 * (1u64 << 52) as f64 * unit,
        })
    }

    /// Numbers, their multiples of the grid, and what is left.
    #[inline(always)]
    fn split<const N: usize>(self, x: [f64; N]) -> Split<N> {
        let multiple = x.map(|x| (x + self.rounder) - self.rounder);
        Split {
            x,
            multiple,
            rest: std::array::from_fn(|l| x[l] - multiple[l]),
        }
    }
}

#[derive(Clone, Copy)]
struct Split<const N: usize> {
    x: [f64; N],
    multiple: [f64; N],
    rest: [f64; N],
}

const NO_GRID: Grid = Grid {
    unit: 0.0,
    rounder: 0.0,
};

/// Sums of products side by side, so that the compiler can use vector instructions: `high` is exact, `low` the rest.
#[derive(Clone, Copy)]
struct Parts<const N: usize> {
    high: [f64; N],
    low: [f64; N],
}

impl<const N: usize> Parts<N> {
    const NOTHING: Self = Parts {
        high: [0.0; N],
        low: [0.0; N],
    };

    #[inline(always)]
    fn add(&mut self, a: Split<N>, b: Split<N>) {
        let (a1, a2, b1, b2) = (a.multiple, a.rest, b.multiple, b.rest);
        self.high = std::array::from_fn(|l| self.high[l] + a1[l] * b1[l]);
        self.low = std::array::from_fn(|l| self.low[l] + (a1[l] * b2[l] + a2[l] * b.x[l]));
    }

    #[inline(always)]
    fn add_square(&mut self, a: Split<N>) {
        let (a1, a2) = (a.multiple, a.rest);
        self.high = std::array::from_fn(|l| self.high[l] + a1[l] * a1[l]);
        self.low = std::array::from_fn(|l| self.low[l] + a2[l] * (a.x[l] + a1[l]));
    }

    /// Rounded as Praat would, if that is certain.
    fn result(&self, n: usize, a: (f64, Grid), b: (f64, Grid)) -> Option<f64> {
        let ((energy_a, grid_a), (energy_b, grid_b)) = (a, b);
        let (high, low) = (self.high.iter().sum::<f64>(), self.low.iter().sum::<f64>());
        let (high, low) = two_sum(high, low);
        // The terms of `low` are at most half a unit of one times a number of the other, and these are at most
        // `sqrt(n * energy)` together.
        let n_sqrt = (n as f64).sqrt();
        let terms = n_sqrt * (grid_a.unit * energy_b.sqrt() + grid_b.unit * energy_a.sqrt());
        let error = (n / N + 2 * N) as f64 * f64::EPSILON * terms;
        Precise {
            high,
            low,
            size: (energy_a * energy_b).sqrt(),
            error,
        }
        .rounded(n, 1.0)
    }
}

impl<'a> Scaled<'a> {
    pub fn new(x: &'a [f64]) -> Self {
        let mut sums = [0.0; LANES];
        for block in blocks::<LANES>(x) {
            sums = std::array::from_fn(|l| sums[l] + block[l] * block[l]);
        }
        let energy = sums.iter().sum();
        Self::with_energy(x, energy)
    }

    /// `energy` is the sum of squares, or a little more; a rounding error less does not matter.
    pub fn with_energy(x: &'a [f64], energy: f64) -> Self {
        Scaled {
            x,
            energy,
            grid: Grid::new(energy).unwrap_or(NO_GRID),
        }
    }

    pub fn part(&self, range: std::ops::Range<usize>) -> Self {
        Scaled {
            x: self.x.get(range).unwrap_or_default(),
            ..*self
        }
    }

    fn has_no_grid(&self) -> bool {
        self.grid.unit == 0.0
    }

    /// `NUMinner`.
    pub fn inner(&self, other: &Scaled) -> f64 {
        let n = self.x.len().min(other.x.len());
        if self.has_no_grid() || other.has_no_grid() {
            return slow_inner(&self.x[..n], &other.x[..n]);
        }
        let mut parts = Parts::<LANES>::NOTHING;
        for (a, b) in blocks(&self.x[..n]).zip(blocks(&other.x[..n])) {
            parts.add(self.grid.split(a), other.grid.split(b));
        }
        let result = parts.result(n, (self.energy, self.grid), (other.energy, other.grid));
        result.unwrap_or_else(|| slow_inner(&self.x[..n], &other.x[..n]))
    }
}

/// The sums of `a²`, `b²` and `a * b`, for the price of little more than one. Of equal length.
pub(crate) fn energies(a: &Scaled, b: &Scaled) -> [f64; 3] {
    let n = a.x.len().min(b.x.len());
    let slow = || [(a, a), (b, b), (a, b)].map(|(a, b)| slow_inner(&a.x[..n], &b.x[..n]));
    if a.has_no_grid() || b.has_no_grid() {
        return slow();
    }
    let (mut aa, mut bb, mut ab) = (Parts::NOTHING, Parts::NOTHING, Parts::NOTHING);
    // Two at a time: with more, the sums do not fit in the registers.
    for (x, y) in blocks::<2>(&a.x[..n]).zip(blocks::<2>(&b.x[..n])) {
        let (x, y) = (a.grid.split(x), b.grid.split(y));
        aa.add_square(x);
        bb.add_square(y);
        ab.add(x, y);
    }
    let (of_a, of_b) = ((a.energy, a.grid), (b.energy, b.grid));
    [
        (aa.result(n, of_a, of_a), a, a),
        (bb.result(n, of_b, of_b), b, b),
        (ab.result(n, of_a, of_b), a, b),
    ]
    .map(|(result, a, b)| result.unwrap_or_else(|| slow_inner(&a.x[..n], &b.x[..n])))
}

/// The numbers in groups, the last filled up with zeroes.
fn blocks<const N: usize>(x: &[f64]) -> impl Iterator<Item = [f64; N]> + '_ {
    let (blocks, rest) = x.as_chunks::<N>();
    let last =
        (!rest.is_empty()).then(|| std::array::from_fn(|l| rest.get(l).copied().unwrap_or(0.0)));
    blocks.iter().copied().chain(last)
}

/// As Praat does it.
fn slow_inner(a: &[f64], b: &[f64]) -> f64 {
    let lanes = |i: [usize; LANES]| LongLanes::new(i.map(|i| a[i])).times(i.map(|i| b[i]));
    let term = |i: usize| LongDouble::from(a[i]) * LongDouble::from(b[i]);
    pairwise(a.len(), &lanes, &term).into()
}

/// Additions done side by side, so that the compiler can use vector instructions.
const LANES: usize = 4;

/// Sum and rounding error.
#[inline(always)]
pub(crate) fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let sum = a + b;
    let added = sum - a;
    (sum, (a - (sum - added)) + (b - added))
}

/// Product and rounding error (Dekker).
fn two_product(a: f64, b: f64) -> (f64, f64) {
    let split = |x: f64| {
        let t = 134217729.0 * x; // 2^27 + 1
        let high = t - (t - x);
        (high, x - high)
    };
    let product = a * b;
    let ((a1, a2), (b1, b2)) = (split(a), split(b));
    (
        product,
        a2 * b2 - (((product - a1 * b1) - a2 * b1) - a1 * b2),
    )
}

/// `high + low`, far more precise than one `f64`.
struct Precise {
    high: f64,
    low: f64,
    /// At least the sum of the sizes of the terms.
    size: f64,
    /// Bound on the error of `high + low`.
    error: f64,
}

/// Every number is split at a digit so low that the sum of the upper parts is exact.
fn sum(x: &[f64]) -> Precise {
    let mut sizes = [0.0; LANES];
    for block in blocks::<LANES>(x) {
        sizes = std::array::from_fn(|l| sizes[l] + block[l].abs());
    }
    let size = sizes.iter().sum::<f64>();
    // The square of the size takes the place of the energy: then the sum of the multiples is below 2^26 units.
    let Some(grid) = Grid::new(size * size) else {
        return Precise {
            high: if size == 0.0 { 0.0 } else { f64::NAN },
            low: 0.0,
            size,
            error: 0.0,
        };
    };
    let grid = Grid {
        unit: grid.unit / (1u64 << 25) as f64,
        rounder: grid.rounder / (1u64 << 25) as f64,
    };
    let (mut high, mut low) = ([0.0; LANES], [0.0; LANES]);
    for block in blocks::<LANES>(x) {
        let Split { multiple, rest, .. } = grid.split(block);
        high = std::array::from_fn(|l| high[l] + multiple[l]);
        low = std::array::from_fn(|l| low[l] + rest[l]);
    }
    let n = x.len() as f64;
    let (high, low) = two_sum(high.iter().sum(), low.iter().sum());
    Precise {
        high,
        low,
        size,
        error: n * n * f64::EPSILON * grid.unit,
    }
}

impl Precise {
    /// This sum of `n` terms divided by `divisor`, if it is certain what 80-bit arithmetic rounds that to.
    fn rounded(&self, n: usize, divisor: f64) -> Option<f64> {
        if self.size == 0.0 {
            return Some(0.0);
        }
        let (high, low) = if divisor == 1.0 {
            (self.high, self.low)
        } else {
            let quotient = self.high / divisor;
            let (product, error) = two_product(quotient, divisor);
            two_sum(
                quotient,
                ((self.high - product) - error + self.low) / divisor,
            )
        };
        // Each term passes through at most so many roundings to 64 bits: of a product, in the sum of a block, in the
        // sum of the blocks, and of the quotient.
        const UNIT: f64 = 0.5 / (1u64 << 63) as f64;
        let roundings = (2 + n.checked_ilog2().unwrap_or(0) + n.count_ones()) as f64;
        let uncertain = (roundings * UNIT * self.size + self.error) / divisor;
        // `low` may be up to half the last digit of `high`; less below a power of two.
        let last_digit = high.abs().next_up() - high.abs();
        let certain = high.is_normal()
            && low.abs() + uncertain < 0.5 * last_digit
            && high.to_bits() << 12 != 0;
        certain.then_some(high)
    }
}

/// The terms in Praat's order: the remainder of a division by 64 first, in blocks of 1, 2, 4, up to 32.
/// `lanes` gives several terms at once.
fn pairwise(
    n: usize,
    lanes: &impl Fn([usize; LANES]) -> LongLanes<LANES>,
    term: &impl Fn(usize) -> LongDouble,
) -> LongDouble {
    let mut sum = LongDouble::default();
    let mut start = 0;
    for power in 0..6 {
        if n & (1 << power) != 0 {
            sum = sum + block(start, 1 << power, term);
            start += 1 << power;
        }
    }
    // Sums of 64 terms, combined in pairs as soon as there are two of the same length.
    let mut stack: Vec<(usize, LongDouble)> = Vec::new();
    let mut push = |part: LongDouble| {
        let mut last = (64, part);
        while let Some((_, before)) = stack.pop_if(|(length, _)| *length == last.0) {
            last = (2 * last.0, before + last.1);
        }
        stack.push(last);
    };
    while start < n {
        if start + 64 * LANES <= n {
            // Some blocks side by side.
            let sums = block(0, 64, &|i| {
                lanes(std::array::from_fn(|lane| start + 64 * lane + i))
            });
            for lane in 0..LANES {
                push(sums.get(lane).unwrap_or_else(|| block(start, 64, term)));
                start += 64;
            }
        } else {
            push(block(start, 64, term));
            start += 64;
        }
    }
    while let Some((_, part)) = stack.pop() {
        sum = sum + part;
    }
    sum
}

fn block<T: Add<Output = T>>(start: usize, length: usize, term: &impl Fn(usize) -> T) -> T {
    if length == 1 {
        return term(start);
    }
    let half = length / 2;
    block(start, half, term) + block(start + half, half, term)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one_by_one(n: usize, term: &impl Fn(usize) -> LongDouble) -> LongDouble {
        pairwise(n, &|_| LongLanes::all_doubtful(), term)
    }

    #[test]
    fn fast_and_slow_give_the_same_bits() {
        let mut state = 7u64;
        let mut random = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 11) as f64 / (1u64 << 53) as f64 - 0.5
        };
        for i in 0..6000 {
            let n = i % 700;
            // Sums of very different sizes, some nearly 0 compared with their terms.
            let offset = [0.0, 0.5, 1e-9][i % 3];
            let a: Vec<f64> = (0..n).map(|_| random() + offset).collect();
            let b: Vec<f64> = (0..n).map(|_| random()).collect();
            let slow = one_by_one(n, &|i| LongDouble::from(a[i]) * LongDouble::from(b[i]));
            assert_eq!(inner(&a, &b), f64::from(slow));
            let known = [slow_inner(&a, &a), slow_inner(&b, &b), slow_inner(&a, &b)];
            assert_eq!(energies(&Scaled::new(&a), &Scaled::new(&b)), known);
            if n > 0 {
                let slow = one_by_one(n, &|i| LongDouble::from(a[i]));
                assert_eq!(
                    mean(&a),
                    f64::from(slow / LongDouble::from(n as f64)),
                    "{n}"
                );
            }
        }
        assert_eq!(
            (inner(&[], &[]), mean(&[]), mean(&[0.1; 3])),
            (0.0, 0.0, 0.1)
        );
    }
}
