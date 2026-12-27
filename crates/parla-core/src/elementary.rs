//! Exponential, logarithm, sine and cosine with the same bits as in Praat, also in WebAssembly.
//!
//! Praat uses the functions of the GNU C Library, and so does Rust on Linux. Those in WebAssembly often differ in the
//! last digit, and some methods amplify that until it is visible in a formant. A more precise function does not help
//! either, because the library itself does not always give the nearest number. So these are the functions of the GNU C
//! Library 2.40 (LGPL-2.1-or-later): sysdeps/ieee754/dbl-64/e_exp.c, from ARM's optimized routines, and s_sin.c, from
//! the IBM Accurate Mathematical Library, with a single rounding of `a * b + c` wherever its version for processors
//! with that instruction has it. The logarithm is from e_log.c and e_log10.c.
use std::f64::consts::{FRAC_2_PI, FRAC_PI_2, LOG10_E};

mod tables;

const IS_LIBRARY: bool = cfg!(all(target_os = "linux", target_env = "gnu"));

pub(crate) fn exp(x: f64) -> f64 {
    if IS_LIBRARY {
        x.exp()
    } else {
        own_exp(x)
    }
}

pub(crate) fn sin(x: f64) -> f64 {
    if IS_LIBRARY {
        x.sin()
    } else {
        own_sin(x)
    }
}

pub(crate) fn cos(x: f64) -> f64 {
    if IS_LIBRARY {
        x.cos()
    } else {
        own_cos(x)
    }
}

pub(crate) fn sin_cos(x: f64) -> (f64, f64) {
    if IS_LIBRARY {
        x.sin_cos()
    } else {
        let size = x.abs();
        if (LIMITS[2]..LIMITS[3]).contains(&size) {
            let (a, da, n) = reduce(x);
            (quarter(a, da, n), quarter(a, da, n + 1))
        } else {
            (own_sin(x), own_cos(x))
        }
    }
}

/// To base 10.
pub(crate) fn log10(x: f64) -> f64 {
    if IS_LIBRARY {
        x.log10()
    } else {
        own_log10(x)
    }
}

/// `NUMmelToHertz2`: Hz. The power is that of the library for whole multiples of 100 mel; others may differ in the last
/// digit.
pub(crate) fn mel_to_hertz(mel: f64) -> f64 {
    let hundreds = mel / 100.0;
    let known = tables::MEL.get(hundreds as usize);
    let power = match known {
        Some(&bits) if hundreds.fract() == 0.0 && hundreds >= 0.0 => f64::from_bits(bits),
        _ => 10f64.powf(mel / 2595.0),
    };
    700.0 * (power - 1.0)
}

/// The functions end with the addition of a small number to a large one, and only that decides about the last digit.
/// So first the small one is calculated with ordinary steps, which is quick. Only if its error could matter,
/// once in some twenty times, everything is done as in the library.
trait Steps {
    /// `a * b + c`
    fn fma(a: f64, b: f64, c: f64) -> f64;
}

struct Quick;

impl Steps for Quick {
    #[inline(always)]
    fn fma(a: f64, b: f64, c: f64) -> f64 {
        a * b + c
    }
}

struct Exact;

impl Steps for Exact {
    fn fma(a: f64, b: f64, c: f64) -> f64 {
        fma(a, b, c)
    }
}

/// `large + small`, if that is the same for every number within `error` of `small`.
#[inline(always)]
fn certain(large: f64, small: f64, error: f64) -> Option<f64> {
    let sum = large + small;
    let rest = small - (sum - large);
    let bits = sum.to_bits();
    let power = f64::from_bits(bits & (0x7ff << 52));
    // Less than half the last digit; below a power of two the digits are smaller.
    let near = rest.abs() + error < power * (0.5 * f64::EPSILON);
    (near && bits << 12 != 0).then_some(sum)
}

/// The largest error of a small number, compared with the size of the large one (or with 1).
const ERROR: f64 = 1.0 / (1u64 << 58) as f64;

/// `a * b + c`, rounded once. For numbers of ordinary size; WebAssembly has no instruction for it.
#[inline]
fn fma(a: f64, b: f64, c: f64) -> f64 {
    #[inline]
    fn two_sum(a: f64, b: f64) -> (f64, f64) {
        let sum = a + b;
        let added = sum - a;
        (sum, (a - (sum - added)) + (b - added))
    }
    #[inline]
    fn split(x: f64) -> (f64, f64) {
        let t = 134217729.0 * x; // 2^27 + 1
        let high = t - (t - x);
        (high, x - high)
    }
    let product = a * b;
    let ((a1, a2), (b1, b2)) = (split(a), split(b));
    let error = a2 * b2 - (((product - a1 * b1) - a2 * b1) - a1 * b2);
    let (sum, low) = two_sum(product, c);
    // The rest, rounded to an odd last digit if it is not exact: then the last sum rounds as if it were.
    let (rest, lost) = two_sum(low, error);
    let odd = rest.to_bits() & 1 == 1;
    let rest = if lost == 0.0 || odd {
        rest
    } else if (lost > 0.0) == (rest > 0.0) {
        f64::from_bits(rest.to_bits() + 1)
    } else {
        f64::from_bits(rest.to_bits() - 1)
    };
    sum + rest
}

/// 1.5 * 2^52: added to a number, it rounds it and leaves it in the last bits.
const SHIFT: f64 = 6_755_399_441_055_744.0;

/// `a * b` rounded to a whole number, plus `SHIFT`.
#[inline(always)]
fn round_product(a: f64, b: f64) -> f64 {
    let product = a * b;
    let shifted = product + SHIFT;
    if ((product - (shifted - SHIFT)).abs() - 0.5).abs() < 1e-6 {
        fma(a, b, SHIFT) // halfway between two
    } else {
        shifted
    }
}

fn own_exp(x: f64) -> f64 {
    if x.abs() < 1e-17 {
        return 1.0 + x;
    }
    if x.is_nan() || x.abs() >= 512.0 {
        return x.exp();
    }
    let (scale, sum) = exp_parts::<Quick>(x);
    certain(scale, scale * sum, scale * ERROR).unwrap_or_else(|| {
        let (scale, sum) = exp_parts::<Exact>(x);
        fma(sum, scale, scale)
    })
}

/// The result is the first times one more than the second.
#[inline(always)]
fn exp_parts<S: Steps>(x: f64) -> (f64, f64) {
    // x = k ln(2) / 128 + r
    let shifted = round_product(x, 184.664_965_233_787_3);
    let bits = shifted.to_bits();
    let k = shifted - SHIFT;
    // The first product is exact.
    let r = S::fma(
        k,
        -1.286_402_311_163_834_6e-14,
        k * -5.415_212_348_111_709e-3 + x,
    );
    let place = 2 * (bits % 128) as usize;
    let tail = f64::from_bits(tables::EXP[place]);
    let scale = f64::from_bits(tables::EXP[place + 1].wrapping_add(bits << 45));
    let square = r * r;
    let low = S::fma(r, 0.166_666_666_666_658_86, 0.499_999_999_999_967_86);
    let high = S::fma(r, 0.008_333_335_853_059_549, 0.041_666_680_841_067_4);
    (
        scale,
        S::fma(square * square, high, S::fma(low, square, r + tail)),
    )
}

const SIN_3: f64 = -0.166_666_666_666_664_88;
const SIN_5: f64 = 0.008_333_332_142_857_223;
const COS_4: f64 = -0.041_666_666_666_666_44;
const COS_6: f64 = 0.001_388_888_740_079_376;
/// Added to a number below 1, it leaves the number of 128ths in the last bits.
const BIG: f64 = 52_776_558_133_248.0;
const HALF_PI_REST: f64 = 6.123_233_995_736_766e-17;

/// Sine and what it leaves out, cosine and what it leaves out.
#[inline(always)]
fn table(shifted: f64) -> [f64; 4] {
    let place = (shifted.to_bits() as u32 as usize).min(tables::SIN_COS.len() - 1);
    tables::SIN_COS[place].map(f64::from_bits)
}

/// The cosine of `x + dx`, for `x` up to about π / 4, as a large and a small number.
#[inline(always)]
fn cos_parts<S: Steps>(x: f64, dx: f64) -> (f64, f64) {
    let dx = if x < 0.0 { -dx } else { dx };
    let shifted = BIG + x.abs();
    let x = x.abs() - (shifted - BIG) + dx;
    let square = x * x;
    let s = S::fma(x * square, S::fma(square, SIN_5, SIN_3), x);
    let c = square * S::fma(square, S::fma(square, COS_6, COS_4), 0.5);
    let [sn, ssn, cs, ccs] = table(shifted);
    (cs, S::fma(-s, sn, S::fma(-c, cs, S::fma(-s, ssn, ccs))))
}

fn cos_near_0(x: f64, dx: f64) -> f64 {
    let (large, small) = cos_parts::<Quick>(x, dx);
    certain(large, small, ERROR).unwrap_or_else(|| {
        let (large, small) = cos_parts::<Exact>(x, dx);
        large + small
    })
}

/// The sine of `x + dx`, for `x` up to 0.126.
#[inline(always)]
fn small_sin_parts<S: Steps>(x: f64, dx: f64) -> (f64, f64) {
    let square = x * x;
    let sum = S::fma(
        square,
        -2.502_201_484_831_839_8e-8,
        2.755_729_806_860_771e-6,
    );
    let sum = S::fma(square, sum, -0.000_198_412_698_344_146_42);
    let sum = S::fma(square, sum, 0.008_333_333_333_332_329);
    let sum = S::fma(square, sum, -0.166_666_666_666_666_66);
    (x, S::fma(square, S::fma(x, sum, -(dx * 0.5)), dx))
}

/// The same for larger ones, of the size of `x`.
#[inline(always)]
fn sin_parts<S: Steps>(x: f64, dx: f64) -> (f64, f64) {
    let dx = if x <= 0.0 { -dx } else { dx };
    let shifted = BIG + x.abs();
    let near = x.abs() - (shifted - BIG);
    let square = near * near;
    let s = near + S::fma(near * square, S::fma(square, SIN_5, SIN_3), dx);
    let c = square * S::fma(square, S::fma(square, COS_6, COS_4), 0.5);
    let c = S::fma(near, dx, c);
    let [sn, ssn, cs, ccs] = table(shifted);
    (sn, S::fma(s, cs, S::fma(-c, sn, S::fma(s, ccs, ssn))))
}

fn sin_near_0(x: f64, dx: f64) -> f64 {
    if x.abs() < 0.126 {
        let (large, small) = small_sin_parts::<Quick>(x, dx);
        return certain(large, small, x.abs() * ERROR).unwrap_or_else(|| {
            let (large, small) = small_sin_parts::<Exact>(x, dx);
            large + small
        });
    }
    let (large, small) = sin_parts::<Quick>(x, dx);
    let size = certain(large, small, ERROR).unwrap_or_else(|| {
        let (large, small) = sin_parts::<Exact>(x, dx);
        large + small
    });
    size.copysign(x)
}

/// `x` less a multiple of π / 2, as a number and its rest, and which multiple.
fn reduce(x: f64) -> (f64, f64, u64) {
    // The first three have so few digits that their products are exact, and the last is tiny.
    const PARTS: [f64; 4] = [
        1.570_796_340_703_964_2,
        -1.390_906_756_437_715_3e-8,
        -4.978_996_231_479_91e-17,
        -1.903_488_962_019_326_6e-25,
    ];
    let shifted = round_product(x, FRAC_2_PI);
    let n = shifted - SHIFT;
    let y = (x - n * PARTS[0]) - n * PARTS[1];
    let once = y - n * PARTS[2];
    let rest = (y - once) - n * PARTS[2];
    let twice = once - n * PARTS[3];
    let rest = rest + ((once - twice) - n * PARTS[3]);
    (twice, rest, shifted.to_bits() & 3)
}

fn quarter(a: f64, da: f64, n: u64) -> f64 {
    let value = if n & 1 == 1 {
        cos_near_0(a, da)
    } else {
        sin_near_0(a, da)
    };
    if n & 2 == 2 {
        -value
    } else {
        value
    }
}

/// Where the library changes its method.
const LIMITS: [f64; 4] = [
    1.0 / (1u64 << 27) as f64,
    0.855_468_75,
    2.426_263_809_204_101_6,
    1e8,
];

fn own_sin(x: f64) -> f64 {
    let size = x.abs();
    if size < LIMITS[0] {
        x
    } else if size < LIMITS[1] {
        sin_near_0(x, 0.0)
    } else if size < LIMITS[2] {
        cos_near_0(FRAC_PI_2 - size, HALF_PI_REST).copysign(x)
    } else if size < LIMITS[3] {
        let (a, da, n) = reduce(x);
        quarter(a, da, n)
    } else {
        x.sin()
    }
}

fn own_cos(x: f64) -> f64 {
    let size = x.abs();
    if size < LIMITS[0] {
        1.0
    } else if size < LIMITS[1] {
        cos_near_0(x, 0.0)
    } else if size < LIMITS[2] {
        let y = FRAC_PI_2 - size;
        let a = y + HALF_PI_REST;
        sin_near_0(a, (y - a) + HALF_PI_REST)
    } else if size < LIMITS[3] {
        let (a, da, n) = reduce(x);
        quarter(a, da, n + 1)
    } else {
        x.cos()
    }
}

fn own_log10(x: f64) -> f64 {
    if !(f64::MIN_POSITIVE..=f64::MAX).contains(&x) {
        return x.log10();
    }
    let bits = x.to_bits();
    let exponent = (bits >> 52) as i64 - 1023;
    // Below 1, from 1/2 to 1; otherwise from 1 to 2.
    let below = (exponent < 0) as i64;
    let y = (exponent + below) as f64;
    let x = f64::from_bits(bits & ((1 << 52) - 1) | ((0x3ff - below) as u64) << 52);
    let z = y * 3.694_239_077_158_931e-13 + LOG10_E * log_near_1(x);
    z + y * 3.010_299_956_636_117_7e-1
}

/// The natural logarithm of a number from 1/2 to 2.
fn log_near_1(x: f64) -> f64 {
    if x == 1.0 {
        return 0.0;
    }
    if (1.0 - 0.0625..1.0 + f64::from_bits(0x3fb0_9000_0000_0000)).contains(&x) {
        const B: [f64; 11] = [
            -0.5,
            f64::from_bits(0x3fd5_5555_5555_5577),
            f64::from_bits(0xbfcf_ffff_ffff_fdcb),
            f64::from_bits(0x3fc9_9999_9995_dd0c),
            f64::from_bits(0xbfc5_5555_5567_45a7),
            f64::from_bits(0x3fc2_4924_a344_de30),
            f64::from_bits(0xbfbf_ffff_a442_3d65),
            f64::from_bits(0x3fbc_7184_282a_d6ca),
            f64::from_bits(0xbfb9_99eb_43b0_68ff),
            f64::from_bits(0x3fb7_8182_f7af_d085),
            f64::from_bits(0xbfb5_5213_75d1_45cd),
        ];
        let r = x - 1.0;
        let square = r * r;
        let cube = r * square;
        let part = |i: usize| fma(square, B[i + 2], fma(r, B[i + 1], B[i]));
        let sum = fma(cube, B[10], part(7));
        let sum = fma(sum, cube, part(4));
        let sum = fma(sum, cube, part(1));
        const SPLIT: f64 = (1u64 << 27) as f64;
        let high = fma(-SPLIT, r, fma(r, SPLIT, r));
        let low = r - high;
        let large = fma(high * high, B[0], r);
        let rest = fma(high * high, B[0], r - large);
        let rest = fma(B[0] * low, r + high, rest);
        return large + fma(sum, cube, rest);
    }
    const A: [f64; 5] = [
        f64::from_bits(0xbfe0_0000_0000_0001),
        f64::from_bits(0x3fd5_5555_5551_305b),
        f64::from_bits(0xbfcf_ffff_ffeb_4590),
        f64::from_bits(0x3fc9_99b3_24f1_0111),
        f64::from_bits(0xbfc5_5575_e506_c89f),
    ];
    // x = 2^k z, where z is near some c for which the table has 1 / c and the logarithm.
    let bits = x.to_bits();
    let place = bits.wrapping_sub(0x3fe6_0000_0000_0000);
    let [inverse, log] = tables::LOG[(place >> 45) as usize % 128].map(f64::from_bits);
    let k = (place as i64 >> 52) as f64;
    let z = f64::from_bits(bits.wrapping_sub(place & 0xfff << 52));
    let r = fma(z, inverse, -1.0);
    let w = fma(k, f64::from_bits(0x3fe6_2e42_fefa_3800), log);
    let large = r + w;
    let rest = fma(k, f64::from_bits(0x3d2e_f357_93c7_6730), (w - large) + r);
    let square = r * r;
    let sum = fma(fma(r, A[4], A[3]), square, fma(r, A[2], A[1]));
    fma(r * square, sum, fma(square, A[0], rest)) + large
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of the bits of `f` for many numbers.
    fn digest(f: &dyn Fn(f64) -> f64, from: f64, to: f64) -> u64 {
        (0..200_000).fold(0u64, |sum, i| {
            let x = from + (i as f64 * 0.618_033_988_749_895) % 1.0 * (to - from);
            sum.wrapping_mul(0x5851_f42d_4c95_7f2d)
                .wrapping_add(f(x).to_bits())
        })
    }

    #[test]
    fn same_bits_as_the_gnu_c_library() {
        type Function = (&'static str, fn(f64) -> f64, fn(f64) -> f64);
        let functions: [Function; 4] = [
            ("log10", own_log10, f64::log10),
            ("exp", own_exp, f64::exp),
            ("sin", own_sin, f64::sin),
            ("cos", own_cos, f64::cos),
        ];
        let known = KNOWN.iter();
        for ((name, own, library), known) in functions.into_iter().zip(known) {
            let ranges = if name == "log10" { POSITIVE } else { RANGES };
            for ((from, to), known) in ranges.iter().zip(known) {
                let digest = digest(&own, *from, *to);
                println!("{name} {from} to {to}: {digest:#x}");
                assert_eq!(digest, *known, "{name} from {from} to {to}");
            }
            for x in [
                0.0,
                -0.0,
                1e-300,
                1e-9,
                700.0,
                -700.0,
                1e9,
                1e300,
                f64::INFINITY,
                f64::NAN,
            ] {
                let (own, library) = (own(x), library(x));
                let difference = (own - library).abs();
                let same = own.to_bits() == library.to_bits() || own.is_nan() && library.is_nan();
                // That of WebAssembly may be the one that is wrong.
                let nearly = !IS_LIBRARY && difference <= f64::EPSILON * library.abs();
                assert!(same || nearly, "{name}({x}): {own}, {library}");
            }
        }
    }

    #[test]
    fn known_powers_are_those_of_the_library() {
        for (k, &bits) in tables::MEL.iter().enumerate() {
            let power = 10f64.powf(k as f64 * 100.0 / 2595.0);
            assert!((f64::from_bits(bits) - power).abs() <= f64::EPSILON * power);
            assert!(!IS_LIBRARY || power.to_bits() == bits, "{k}");
        }
    }

    const RANGES: [(f64, f64); 4] = [(-1e-6, 1e-6), (-0.9, 0.9), (-12.0, 7.0), (-400.0, 400.0)];
    const POSITIVE: [(f64, f64); 4] = [(1e-20, 1e-6), (0.0, 1.0), (0.9, 1.1), (1.0, 1e9)];
    /// From glibc.
    const KNOWN: [[u64; 4]; 4] = [
        [
            0x2616_53a4_7482_ebf6,
            0xea2b_d54f_2046_5609,
            0xb5f6_3c78_b121_2416,
            0x3396_1d7e_a3da_bdf3,
        ],
        [
            0xa882_b971_ffab_ba7b,
            0xf011_bd8d_cc10_d41b,
            0xc3e9_4961_0075_68b8,
            0xc654_d56d_c168_fc49,
        ],
        [
            0x4656_207f_1c0a_5001,
            0x52a2_7806_078d_7156,
            0x31b3_b4e7_10b9_2f48,
            0x0d3b_43c7_7533_d66e,
        ],
        [
            0x964a_ad3c_5700_a20b,
            0xebb8_b15a_b48f_1285,
            0x155e_e4ee_ff80_003d,
            0x0be8_7a92_21d6_f395,
        ],
    ];

    #[test]
    fn same_bits_for_the_angles_of_a_fourier_transform() {
        const N: usize = 1 << 17;
        let step = std::f64::consts::TAU / N as f64;
        // From glibc.
        let known: [u64; 2] = [0xb24b_a27b_f15c_5bff, 0xa622_208b_936d_8fa2];
        let (mut sines, mut cosines) = (0u64, 0u64);
        for k in 0..N {
            let x = k as f64 * step;
            let next = |sum: u64, x: f64| {
                sum.wrapping_mul(0x5851_f42d_4c95_7f2d)
                    .wrapping_add(x.to_bits())
            };
            sines = next(sines, own_sin(x));
            cosines = next(cosines, own_cos(x));
            let both = sin_cos(x);
            assert!(!IS_LIBRARY || both == (own_sin(x), own_cos(x)));
        }
        assert_eq!([sines, cosines], known);
    }
}
