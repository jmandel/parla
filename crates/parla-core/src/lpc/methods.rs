//! Linear prediction of one windowed frame, by the four direct methods of LPC/Sound_and_LPC.cpp, by David Weenink.
//! (The fifth method is in `lpc_robust.rs`.)
//!
//! The sample is predicted as minus the sum of coefficient `k` times the sample `k` earlier. Each function returns
//! fewer coefficients than `order` where Praat does: when the prediction gets worse, or there is nothing to predict.
use crate::{
    longdouble::LongDouble,
    lpc::LpcFrame,
    pairwise::{energies, inner, sum_of_squares, Scaled},
};

const EMPTY: LpcFrame = LpcFrame {
    gain: 0.0,
    coefficients: Vec::new(),
};

pub(crate) fn autocorrelation(x: &[f64], order: usize) -> LpcFrame {
    let scaled = Scaled::new(x);
    let lag = |i: usize| scaled.inner(&scaled.part(i..x.len()));
    let r: Vec<f64> = (0..=order).map(lag).collect();
    if order == 0 || r[0] == 0.0 {
        return EMPTY;
    }
    // Levinson and Durbin's recursion; `a[0]` belongs to the sample itself.
    let mut a = vec![0.0; order + 1];
    a[0] = 1.0;
    a[1] = -r[1] / r[0];
    let mut error = r[0] + r[1] * a[1];
    let mut gain = error;
    let mut found = order;
    for i in 2..=order {
        let sum = (0..i).fold(LongDouble::default(), |sum, j| {
            sum + (r[i - j] * a[j]).into()
        });
        let reflection = f64::from(-sum / error.into());
        for j in 1..=i / 2 {
            let before = a[j] + reflection * a[i - j];
            a[i - j] += reflection * a[j];
            a[j] = before;
        }
        a[i] = reflection;
        error = (LongDouble::from(error) + LongDouble::from(reflection) * sum).into();
        if error <= 0.0 {
            found = i - 1;
            break;
        }
        gain = error;
    }
    LpcFrame {
        gain,
        coefficients: a[1..=found].to_vec(),
    }
}

pub(crate) fn covariance(x: &[f64], order: usize) -> LpcFrame {
    let (n, m) = (x.len(), order);
    if m == 0 || n <= m {
        return EMPTY;
    }
    let now = &x[m..];
    let mut error = inner(now, now);
    if error == 0.0 {
        return EMPTY;
    }
    // Covariances with the sample `i` earlier; then those of the predictors, made orthogonal one by one.
    let mut c = vec![0.0; m + 1];
    c[0] = inner(now, &x[m - 1..n - 1]);
    c[1] = inner(&x[m - 1..n - 1], &x[m - 1..n - 1]);
    let mut basis: Vec<Vec<f64>> = vec![vec![1.0]];
    let mut variances = vec![c[1]];
    let mut a = vec![0.0; m + 1];
    a[0] = 1.0;
    a[1] = -c[0] / c[1];
    error += a[1] * c[0];
    let mut gain = error;
    let mut found = m;
    for i in 2..=m {
        for j in (1..=i).rev() {
            c[j] = c[j - 1] + x[m - i] * x[m - j] - x[n - i] * x[n - j];
        }
        c[0] = inner(&x[m - i..n - i], now);

        let mut own = vec![0.0; i];
        own[i - 1] = 1.0;
        let mut negative = false;
        for (j, earlier) in basis.iter().enumerate() {
            if variances[j] < 0.0 {
                negative = true;
                break;
            } else if variances[j] == 0.0 {
                continue;
            }
            let along = c[1..].iter().zip(earlier).fold(0.0, |s, (c, b)| s + c * b);
            let along = along / variances[j];
            for (own, b) in own.iter_mut().zip(earlier) {
                *own -= along * b;
            }
        }
        if negative {
            found = i - 1;
            break;
        }
        let variance = c[1..].iter().zip(&own).fold(0.0, |s, (c, b)| s + c * b);
        if variance <= 0.0 {
            found = i - 1;
            break;
        }
        let sum = c.iter().zip(&a[..i]).fold(0.0, |s, (c, a)| s + c * a);
        let reflection = -sum / variance;
        for (a, b) in a[1..i].iter_mut().zip(&own) {
            *a += reflection * b;
        }
        a[i] = reflection;
        basis.push(own);
        variances.push(variance);
        error -= reflection * reflection * variance;
        if error <= 0.0 {
            found = i - 1;
            break;
        }
        gain = error;
    }
    LpcFrame {
        gain,
        coefficients: a[1..=found].to_vec(),
    }
}

pub(crate) fn burg(x: &[f64], order: usize) -> LpcFrame {
    let n = x.len();
    let mut gain = sum_of_squares(x);
    if gain == 0.0 || n < 2 {
        return EMPTY;
    }
    // The prediction errors, at first the samples themselves; sample `j` of the forward ones belongs to sample `j + i`
    // of the backward ones. And at least the sums of their squares.
    let (mut forward, mut backward) = (x.to_vec(), x.to_vec());
    let (mut forward_energy, mut backward_energy) = (gain, gain);
    let mut a: Vec<f64> = Vec::with_capacity(order);
    for i in 1..=order.min(n - 1) {
        let (f, b) = (&mut forward[..n - i], &mut backward[i..]);
        let [ff, bb, fb] = energies(
            &Scaled::with_energy(f, forward_energy),
            &Scaled::with_energy(b, backward_energy),
        );
        let energy = ff + bb;
        if energy <= 0.0 {
            return EMPTY;
        }
        let reflection = 2.0 * fb / energy;
        gain *= 1.0 - reflection * reflection;
        let previous = a.clone();
        for (a, b) in a.iter_mut().zip(previous.iter().rev()) {
            *a -= reflection * b;
        }
        a.push(reflection);
        if i < order {
            for (f, b) in f.iter_mut().zip(b) {
                (*f, *b) = (*f - reflection * *b, *b - reflection * *f);
            }
            let after = |own: f64, other: f64| {
                let rounding = 1e-9 * energy;
                own - 2.0 * reflection * fb + reflection * reflection * other + rounding
            };
            (forward_energy, backward_energy) = (after(ff, bb), after(bb, ff));
        }
    }
    a.iter_mut().for_each(|a| *a = -*a);
    LpcFrame {
        gain,
        coefficients: a,
    }
}

/// Stops when the error is below `tolerance1` times the energy, or an extra coefficient lessens it by less than
/// `tolerance2` times itself.
pub(crate) fn marple(x: &[f64], order: usize, tolerance1: f64, tolerance2: f64) -> LpcFrame {
    let n = x.len();
    let energy = 2.0 * sum_of_squares(x);
    if energy == 0.0 || order == 0 || n <= order {
        return EMPTY;
    }
    // The names are those of Marple's article (1980), as in Praat.
    let mut q1 = 1.0 / energy;
    let mut q2 = q1 * x[0];
    let mut q = q1 * x[0] * x[0];
    let mut w = q1 * x[n - 1] * x[n - 1];
    let (mut v, mut u) = (q, w);
    let mut den = 1.0 - q - w;
    let (mut q4, mut q5, mut q6) = (1.0 / den, 1.0 - q, 1.0 - w);
    let mut h = q2 * x[n - 1];
    let mut s = h;
    let mut gain = energy * den;
    q1 = 1.0 / gain;
    let mut a = vec![0.0; order];
    let (mut c, mut d, mut r) = (
        vec![0.0; order + 1],
        vec![0.0; order + 1],
        vec![0.0; order + 1],
    );
    c[0] = q1 * x[0];
    d[0] = q1 * x[n - 1];
    let lagged = |lag: usize| {
        let pairs = x[lag..].iter().zip(x);
        2.0 * pairs.fold(0.0, |s, (a, b)| s + a * b)
    };
    r[0] = lagged(1);
    a[0] = -q1 * r[0];
    gain *= 1.0 - a[0] * a[0];
    // Number of coefficients so far.
    let mut m = 1;
    while m < order {
        let before = gain;
        let (mut f, mut b) = (x[m], x[n - 1 - m]);
        for k in 0..m {
            f += x[m - 1 - k] * a[k];
            b += x[n - m + k] * a[k];
        }
        q1 = 1.0 / gain;
        q2 = q1 * f;
        let q3 = q1 * b;
        for k in (0..m).rev() {
            c[k + 1] = c[k] + q2 * a[k];
            d[k + 1] = d[k] * q3 * a[k]; // Marple adds here; Praat multiplies
        }
        c[0] = q2;
        d[0] = q3;
        let q7 = s * s;
        let (y1, y2, y3, y4) = (f * f, v * v, b * b, u * u);
        let mut y5 = 2.0 * h * s;
        q += y1 * q1 + q4 * (y2 * q6 + q7 * q5 + v * y5);
        w += y3 * q1 + q4 * (y4 * q5 + q7 * q6 + u * y5);
        (h, s, u, v) = (0.0, 0.0, 0.0, 0.0);
        for k in 0..=m {
            h += x[n - 1 - m + k] * c[k];
            s += x[n - 1 - k] * c[k];
            u += x[n - 1 - k] * d[k];
            v += x[k] * c[k];
        }
        q5 = 1.0 - q;
        q6 = 1.0 - w;
        den = q5 * q6 - h * h;
        if den <= 0.0 {
            m -= 1;
            break;
        }
        q4 = 1.0 / den;
        q1 *= q4;
        let alf = 1.0 / (1.0 + q1 * (y1 * q6 + y3 * q5 + 2.0 * h * f * b));
        gain *= alf;
        y5 = h * s;
        let c1 = q4 * (f * q6 + b * h);
        let c2 = q4 * (b * q5 + h * f);
        let c3 = q4 * (v * q6 + y5);
        let c4 = q4 * (s * q5 + v * h);
        let c5 = q4 * (s * q6 + h * u);
        let c6 = q4 * (u * q5 + y5);
        for k in 0..m {
            a[k] = alf * (a[k] + c1 * c[k + 1] + c2 * d[k + 1]);
        }
        for k in 0..=m / 2 {
            let other = m - k;
            let (s1, s2, s3, s4) = (c[k], d[k], c[other], d[other]);
            c[k] += c3 * s3 + c4 * s4;
            d[k] += c5 * s3 + c6 * s4;
            if other != k {
                c[other] += c3 * s1 + c4 * s2;
                d[other] += c5 * s1 + c6 * s2;
            }
        }
        m += 1;
        let (c1, c2) = (x[n - m], x[m - 1]);
        let mut delta = 0.0;
        for k in (0..m - 1).rev() {
            r[k + 1] = r[k] - x[n - 1 - k] * c1 - x[k] * c2;
            delta += r[k + 1] * a[k];
        }
        r[0] = lagged(m);
        delta += r[0];
        q2 = -delta / gain;
        a[m - 1] = q2;
        for k in 0..m / 2 {
            let other = m - 2 - k;
            let s1 = a[k];
            a[k] += q2 * a[other];
            if other != k {
                a[other] += q2 * s1;
            }
        }
        y5 = q2 * q2;
        gain *= 1.0 - y5;
        if y5 >= 1.0 {
            m -= 1;
            break;
        }
        if gain < energy * tolerance1 || before - gain < before * tolerance2 {
            break;
        }
    }
    a.truncate(m);
    LpcFrame {
        gain: gain * 0.5,
        coefficients: a,
    }
}
