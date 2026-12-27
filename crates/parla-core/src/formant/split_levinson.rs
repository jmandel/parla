//! Praat's formant analysis "sl", the split Levinson algorithm of Delsarte and Genin (1986) as Willems used it:
//! fon/Sound_to_Formant.cpp, by Paul Boersma.
use super::FormantPoint;
use std::f64::consts::PI;

/// Praat's table of cosines goes no further: with more, it reads beyond it.
pub(super) const MOST_POLES: usize = 13;

/// Every bandwidth is 50 Hz: this method does not measure them.
const BANDWIDTH: f64 = 50.0;

/// `cos(k w)` as a polynomial in `cos(w)`, twice.
const COSINES: [[f64; 7]; 7] = [
    [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [-2.0, 0.0, 4.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, -6.0, 0.0, 8.0, 0.0, 0.0, 0.0],
    [2.0, 0.0, -16.0, 0.0, 16.0, 0.0, 0.0],
    [0.0, 10.0, 0.0, -40.0, 0.0, 32.0, 0.0],
    [-2.0, 0.0, 36.0, 0.0, -96.0, 0.0, 64.0],
];

/// Room for the polynomials of the highest degree and one more.
const SIZE: usize = MOST_POLES / 2 + 3;

/// Of a windowed frame that is not silent, for at most `MOST_POLES` poles.
pub(super) fn formants(samples: &[f64], poles: usize, nyquist: f64) -> Vec<FormantPoint> {
    let poles = poles.min(MOST_POLES);
    let lag = |i: usize| {
        let later = samples.get(i..).unwrap_or_default();
        samples.iter().zip(later).fold(0.0, |s, (a, b)| s + a * b)
    };
    let mut r: Vec<f64> = (0..poles).map(lag).collect();
    for i in (0..poles).rev() {
        r[i] /= r[0];
    }

    // The zeroes of the predictor of each degree lie between those of the previous one.
    let mut zeroes = [0.0; SIZE];
    let mut tau = 0.5;
    let (mut before, mut own) = ([0.0; SIZE], [0.0; SIZE]);
    before[0] = 1.0;
    own[0] = 1.0;
    own[1] = 1.0;
    for degree in 1..poles {
        let mut next_tau = r[0] + r[degree];
        for i in 1..=degree / 2 {
            let pair = if 2 * i == degree {
                r[i]
            } else {
                r[i] + r[degree - i]
            };
            next_tau += own[i] * pair;
        }
        let alpha = next_tau / tau;
        tau = next_tau;
        let half = degree.div_ceil(2);
        let mut next = [0.0; SIZE];
        next[0] = 1.0;
        for i in 1..=half {
            next[i] = own[i] + own[i - 1] - alpha * before[i - 1];
        }
        if 2 * half == degree {
            next[half + 1] = next[half];
        }
        match degree {
            1 => {}
            2 => zeroes[..3].copy_from_slice(&[1.0, 0.5 - 0.5 * next[1], -1.0]),
            _ => match zeroes_between(&next, degree, &zeroes) {
                Some(found) => zeroes = found,
                None => break, // the formants are then those of the previous degree
            },
        }
        (before, own) = (own, next);
    }

    let found = zeroes[1..=poles / 2]
        .iter()
        .take_while(|&&z| z != 0.0 && z != -1.0);
    let mut formants: Vec<FormantPoint> = found
        .map(|z| FormantPoint {
            frequency: z.acos() * nyquist / PI,
            bandwidth: BANDWIDTH,
        })
        .filter(|f| f.frequency.is_finite())
        .collect();
    super::sort(&mut formants);
    formants
}

/// `findNewZeroes`; `None` if one is missing.
fn zeroes_between(predictor: &[f64], degree: usize, old: &[f64; SIZE]) -> Option<[f64; SIZE]> {
    let half = degree.div_ceil(2);
    let mut p = [0.0; SIZE];
    p[..=half].copy_from_slice(&predictor[..=half]);
    if degree.is_multiple_of(2) {
        for i in 1..=half {
            p[i] -= p[i - 1];
        }
    }
    let mut polynomial = COSINES[half];
    for i in (0..half).rev() {
        for (sum, c) in polynomial[..=half].iter_mut().zip(COSINES[i]) {
            *sum += p[half - i] * c;
        }
    }
    let mut new = [0.0; SIZE];
    new[0] = 1.0;
    for i in 1..=half {
        new[i] = zero_between(&polynomial[..=half], old[i - 1], old[i])?;
    }
    new[half + 1] = -1.0;
    Some(new)
}

fn zero_between(polynomial: &[f64], mut a: f64, mut b: f64) -> Option<f64> {
    let value = |x: f64| polynomial.iter().rev().fold(0.0, |sum, c| c + x * sum);
    let fa = value(a);
    if fa * value(b) >= 0.0 {
        return None;
    }
    // Praat halves until the value is small, without a limit.
    for _ in 0..2000 {
        let x = 0.5 * (a + b);
        let fx = value(x);
        if fa * fx > 0.0 {
            a = x;
        } else {
            b = x;
        }
        if fx.abs() <= 1e-5 || a == b || fx.is_nan() {
            return Some(x);
        }
    }
    Some(0.5 * (a + b))
}
