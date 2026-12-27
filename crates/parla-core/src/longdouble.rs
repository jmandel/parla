//! The 80-bit arithmetic behind Praat's `longdouble` on x86, in integers.
//!
//! For most of Praat's `longdouble` sums, `track::Accumulator` is simpler and faster and makes no visible difference.
//! Formant analysis (`formant.rs`, `roots.rs`) needs this. In linear prediction of a nearly pure tone, a change in the
//! last digit of one coefficient changes a bandwidth by a thousandth, so more accurate arithmetic does not help
//! either; it has to be the same arithmetic.
use std::ops::{Add, Div, Mul, Neg};

/// `mantissa * 2^exponent`, where the top bit of `mantissa` is set unless the value is zero.
/// Infinity and NaN are not represented: callers must pass finite numbers.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct LongDouble {
    mantissa: u64,
    exponent: i32,
    negative: bool,
}

impl From<f64> for LongDouble {
    #[inline]
    fn from(x: f64) -> Self {
        let bits = x.to_bits();
        let (exponent, fraction) = ((bits >> 52) as i32 & 0x7ff, bits & ((1 << 52) - 1));
        let negative = x.is_sign_negative();
        if exponent == 0 {
            // Zero, or too small for a normalised f64.
            let shift = fraction.leading_zeros();
            return LongDouble {
                mantissa: fraction.checked_shl(shift).unwrap_or(0),
                exponent: -1074 - shift as i32,
                negative,
            };
        }
        LongDouble {
            mantissa: (fraction | 1 << 52) << 11,
            exponent: exponent - 1075 - 11,
            negative,
        }
    }
}

impl From<LongDouble> for f64 {
    fn from(x: LongDouble) -> f64 {
        let (kept, rest) = (x.mantissa >> 11, x.mantissa & 0x7ff);
        let up = rest > 0x400 || (rest == 0x400 && kept & 1 == 1);
        let kept = (kept + up as u64) as f64;
        let power = |e: i32| f64::from_bits(((e + 1023) as u64) << 52);
        let size = match x.exponent + 11 {
            _ if x.mantissa == 0 => 0.0,
            972.. => f64::INFINITY,
            e @ -1022.. => kept * power(e),
            e @ -2000.. => kept * power(-1000) * power(e + 1000),
            _ => 0.0,
        };
        if x.negative {
            -size
        } else {
            size
        }
    }
}

/// `value * 2^exponent`, rounded to the nearest number with 64 bits, or to the even one of two.
#[inline]
fn round(value: u128, exponent: i32, negative: bool) -> LongDouble {
    if value == 0 {
        return LongDouble::default();
    }
    let shift = value.leading_zeros();
    let value = value << shift;
    let (mantissa, rest) = ((value >> 64) as u64, value as u64);
    let up = rest > 1 << 63 || (rest == 1 << 63 && mantissa & 1 == 1);
    let (mantissa, overflow) = mantissa.overflowing_add(up as u64);
    LongDouble {
        mantissa: if overflow { 1 << 63 } else { mantissa },
        exponent: exponent + 64 - shift as i32 + overflow as i32,
        negative,
    }
}

impl Add for LongDouble {
    type Output = Self;
    #[inline]
    fn add(self, other: Self) -> Self {
        if self.mantissa == 0 {
            return other;
        }
        if other.mantissa == 0 {
            return self;
        }
        let swap = (other.exponent, other.mantissa) > (self.exponent, self.mantissa);
        let (large, small) = if swap { (other, self) } else { (self, other) };
        let distance = (large.exponent - small.exponent) as u32;
        if distance > 65 {
            return large; // less than half a unit in the last place
        }
        let wide = |x: LongDouble| (x.mantissa as u128) << 63;
        let lost = wide(small) & ((1 << distance) - 1) != 0;
        let aligned = (wide(small) >> distance) | lost as u128;
        let sum = if large.negative == small.negative {
            wide(large) + aligned
        } else {
            wide(large) - aligned
        };
        round(sum, large.exponent - 63, large.negative)
    }
}

impl Neg for LongDouble {
    type Output = Self;
    fn neg(self) -> Self {
        LongDouble {
            negative: !self.negative,
            ..self
        }
    }
}

impl Mul for LongDouble {
    type Output = Self;
    #[inline]
    fn mul(self, other: Self) -> Self {
        round(
            self.mantissa as u128 * other.mantissa as u128,
            self.exponent + other.exponent,
            self.negative != other.negative,
        )
    }
}

impl Div for LongDouble {
    type Output = Self;
    /// Division by zero gives zero.
    fn div(self, other: Self) -> Self {
        if other.mantissa == 0 {
            return LongDouble::default();
        }
        // 64 quotient bits, then two bits that say on which side of a half the rest lies.
        let divisor = other.mantissa as u128;
        let shift = 63 + (self.mantissa < other.mantissa) as i32;
        let dividend = (self.mantissa as u128) << shift;
        let (quotient, rest) = (dividend / divisor, dividend % divisor);
        let guard = match (2 * rest).cmp(&divisor) {
            _ if rest == 0 => 0,
            std::cmp::Ordering::Less => 1,
            std::cmp::Ordering::Equal => 2,
            std::cmp::Ordering::Greater => 3,
        };
        round(
            quotient << 2 | guard,
            self.exponent - other.exponent - shift - 2,
            self.negative != other.negative,
        )
    }
}

/// Times a power of two: a number to add and subtract in order to round to 2^-63 of that power.
const ROUNDER: f64 = 1.5 / (1u64 << 11) as f64;

/// The power of two at or below the size of `high + low`, a number and its rounding error.
#[inline(always)]
fn power_below(high: f64, low: f64) -> f64 {
    const EXPONENT: u64 = 0x7ff << 52;
    // A total just below a power of two has that power as `high` and a `low` of the other sign: subtracting 1 there
    // selects the next lower power. Adding 0 removes the sign of -0, which would make that wrap around.
    let bits = (high + 0.0).to_bits();
    let bits = bits.wrapping_sub((bits ^ (low + 0.0).to_bits()) >> 63);
    f64::from_bits(bits & EXPONENT)
}

/// Sum and rounding error (Knuth).
#[inline(always)]
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let sum = a + b;
    let added = sum - a;
    (sum, (a - (sum - added)) + (b - added))
}

/// `N` numbers side by side, with the same results as `LongDouble` but in `f64` arithmetic without branches, so that
/// the compiler can use vector instructions. In rare cases that does not tell in which direction to round;
/// then `doubtful` is set and the result may be wrong.
#[derive(Clone, Copy)]
pub(crate) struct LongLanes<const N: usize> {
    high: [f64; N],
    low: [f64; N],
    doubtful: [bool; N],
}

impl<const N: usize> LongLanes<N> {
    pub fn new(x: [f64; N]) -> Self {
        LongLanes {
            high: x,
            low: [0.0; N],
            doubtful: [false; N],
        }
    }

    #[cfg(test)]
    pub fn all_doubtful() -> Self {
        LongLanes {
            doubtful: [true; N],
            ..Self::new([0.0; N])
        }
    }

    /// Rounded to `f64`; `None` if doubtful.
    pub fn value(&self, i: usize) -> Option<f64> {
        (!self.doubtful[i]).then_some(self.high[i] + self.low[i])
    }

    /// `None` if doubtful.
    pub fn get(&self, i: usize) -> Option<LongDouble> {
        (!self.doubtful[i]).then(|| LongDouble::from(self.high[i]) + LongDouble::from(self.low[i]))
    }

    /// Rounds `sum + rest`, where the error of `rest` is at most 2^-30 of the last digit, or 0 if `exact`.
    #[inline(always)]
    fn set(&mut self, i: usize, sum: f64, rest: f64, exact: bool) {
        let (high, rest) = two_sum(sum, rest);
        let power = power_below(high, rest);
        let rounder = power * ROUNDER;
        let low = (rest + rounder) - rounder;
        // Almost half of the last digit, 2^-63 of the power.
        const HALF: f64 = (0.5 - 1.0 / (1u64 << 30) as f64) / (1u64 << 63) as f64;
        self.doubtful[i] |= !exact & ((rest - low).abs() > power * HALF);
        self.high[i] = high;
        self.low[i] = low;
    }

    #[inline(always)]
    pub fn times(mut self, x: [f64; N]) -> Self {
        // Dekker's product.
        let split = |x: f64| {
            let t = 134217729.0 * x; // 2^27 + 1
            let high = t - (t - x);
            (high, x - high)
        };
        for (i, x) in x.into_iter().enumerate() {
            let a = self.high[i];
            let product = a * x;
            let ((a1, a2), (x1, x2)) = (split(a), split(x));
            let error = a2 * x2 - (((product - a1 * x1) - a2 * x1) - a1 * x2);
            self.set(i, product, error + self.low[i] * x, false);
        }
        self
    }

    #[inline(always)]
    pub fn plus(mut self, other: Self) -> Self {
        for i in 0..N {
            let (a, b) = (self.high[i], other.high[i]);
            let (sum, error) = two_sum(a, b);
            let rest = error + (self.low[i] + other.low[i]);
            // If they are of similar size, all digits fit.
            const NEAR: f64 = (1u64 << 30) as f64;
            let exact = (a.abs() <= NEAR * b.abs()) & (b.abs() <= NEAR * a.abs());
            self.doubtful[i] |= other.doubtful[i];
            self.set(i, sum, rest, exact);
        }
        self
    }

    #[inline(always)]
    pub fn minus(self, other: Self) -> Self {
        self.plus(LongLanes {
            high: other.high.map(|x| -x),
            low: other.low.map(|x| -x),
            doubtful: other.doubtful,
        })
    }
}

impl<const N: usize> Add for LongLanes<N> {
    type Output = Self;
    #[inline(always)]
    fn add(self, other: Self) -> Self {
        self.plus(other)
    }
}

/// `N` running sums side by side, each rounded to 64 bits after every addition, as `LongDouble` would, but in `f64`
/// arithmetic without branches, so that the compiler can use vector instructions.
#[derive(Clone, Copy)]
pub(crate) struct LongSums<const N: usize> {
    /// The sums rounded to `f64`, and what that leaves out.
    high: [f64; N],
    low: [f64; N],
}

impl<const N: usize> LongSums<N> {
    pub fn new() -> Self {
        LongSums {
            high: [0.0; N],
            low: [0.0; N],
        }
    }

    #[inline(always)]
    pub fn add(&mut self, x: [f64; N]) {
        for (i, x) in x.into_iter().enumerate() {
            // The exact sum, as a number and its rounding error.
            let (sum, error) = two_sum(self.high[i], x);
            let rest = error + self.low[i];
            let high = sum + rest;
            let rest = rest - (high - sum);
            // Round the error to a multiple of 2^-63 times the power of two at or below the total. Adding and
            // subtracting a number whose last digit has that size does it.
            let rounder = power_below(high, rest) * ROUNDER;
            self.high[i] = high;
            self.low[i] = (rest + rounder) - rounder;
        }
    }

    /// The totals rounded to `f64`, which must be finite.
    #[inline(always)]
    pub fn values(&self) -> [f64; N] {
        std::array::from_fn(|i| self.high[i] + self.low[i])
    }

    /// Unlike `total`, also for sums that are not finite: then NaN.
    pub fn rounded(&self, i: usize) -> f64 {
        if self.high[i].is_finite() {
            self.total(i).into()
        } else {
            f64::NAN
        }
    }

    pub fn total(&self, i: usize) -> LongDouble {
        LongDouble::from(self.high[i]) + LongDouble::from(self.low[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long(x: f64) -> LongDouble {
        x.into()
    }

    #[test]
    fn converts_exactly() {
        for x in [
            0.0,
            1.0,
            -1.5,
            0.1,
            1e-310,
            5e-324,
            f64::MIN_POSITIVE,
            f64::MAX,
            -3e200,
        ] {
            assert_eq!(f64::from(long(x)), x);
        }
        assert_eq!(f64::from(long(1e-300) * long(1e-300)), 0.0);
        assert_eq!(f64::from(long(1e300) * long(-1e300)), f64::NEG_INFINITY);
    }

    #[test]
    fn has_64_bits() {
        let unit = |e: i32| long(2f64.powi(e));
        let minus_one = |x: LongDouble| f64::from(x + long(-1.0));
        assert_eq!(minus_one(long(1.0) + unit(-63)), 2f64.powi(-63));
        assert_eq!(minus_one(long(1.0) + unit(-64)), 0.0); // tie, to even
        assert_eq!(
            minus_one(long(1.0) + (unit(-64) + unit(-90))),
            2f64.powi(-63)
        );
        assert_eq!(minus_one(long(1.0) + -unit(-64)), -2f64.powi(-64));
        assert_eq!(minus_one(long(1.0) + -unit(-66)), 0.0);
        let third = long(1.0) / long(3.0);
        assert_eq!(minus_one(third * long(3.0)), 0.0);
        assert_eq!(f64::from(third + -long(1.0 / 3.0)), 1.8512752095189988e-17); // what C prints on x86
        assert_eq!(f64::from(long(1.0) + -long(1.0)), 0.0);
    }

    #[test]
    fn fast_sums_round_like_slow_ones() {
        let mut state = 1u64;
        let mut random = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            state >> 11
        };
        for series in 0..3000 {
            let mut fast = LongSums::<2>::new();
            let mut slow = LongDouble::default();
            for _ in 0..300 {
                // Few digits make ties and exact powers of two likely.
                let digits = [1u64 << 53, 1 << 20, 4, 2][series % 4];
                let sign = if random() % 2 == 0 { 1.0 } else { -1.0 };
                let size = 2f64.powi(-((random() % (1 + series as u64 % 90)) as i32));
                let x = sign * (random() % digits) as f64 * size;
                fast.add([0.0, x]);
                slow = slow + x.into();
                let same = f64::from(fast.total(1) + -slow);
                assert_eq!(same, 0.0, "series {series}");
                assert_eq!(fast.values()[1], f64::from(slow), "series {series}");
            }
        }
    }

    #[test]
    fn lanes_compute_the_same_or_say_so() {
        let mut state = 5u64;
        let mut random = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            state >> 11
        };
        let mut doubtful = 0;
        for i in 0..200_000 {
            let digits = [1u64 << 53, 1 << 20, 4][i % 3];
            let mut number = || {
                let size = 2f64.powi((random() % 20) as i32 - 10);
                let sign = if random() % 2 == 0 { 1.0 } else { -1.0 };
                sign * (random() % digits) as f64 * size
            };
            let (a, b, x, y) = (number(), number(), number(), number());
            let slow = long(a) * long(x) + -(long(b) * long(y));
            let slow = [slow, slow * long(x) + long(b)];
            let [a, b, x, y] = [a, b, x, y].map(|v| [1.0, v]);
            let fast = LongLanes::new(a).times(x).minus(LongLanes::new(b).times(y));
            let fast = [fast, fast.times(x).plus(LongLanes::new(b))];
            for (fast, slow) in fast.into_iter().zip(slow) {
                if fast.doubtful[1] {
                    doubtful += 1;
                    continue;
                }
                let same = long(fast.high[1]) + long(fast.low[1]) + -slow;
                assert_eq!(f64::from(same), 0.0);
                assert_eq!(fast.value(1), Some(f64::from(slow)));
            }
        }
        assert!(doubtful < 40_000, "{doubtful}"); // from the numbers with few digits
    }
}
