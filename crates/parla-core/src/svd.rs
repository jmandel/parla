//! Solving linear equations by singular value decomposition: dwsys/SVD.cpp, by David Weenink.
//!
//! The decomposition is that of LAPACK 3.2.1 for a square matrix (`dgesvd` with `dgebd2`, `dorg2r`, `dorgl2` and
//! `dbdsqr`; University of Tennessee and others, BSD licence), in the same order of operations, because the rounding
//! errors in the solution of nearly singular equations are visible in the formants. Left out is what LAPACK does with
//! numbers below 1e-138.
use crate::{pairwise::inner, roots::reflector};

const EPSILON: f64 = 0.5 * f64::EPSILON;
/// `EPSILON.powf(-1.0 / 8.0) * EPSILON`
const TOLERANCE: f64 = 1.0958066990042004e-14;

/// `A = U D V'`.
pub(crate) struct Svd {
    n: usize,
    /// Descending.
    values: Vec<f64>,
    /// The columns of U one after the other.
    left: Vec<f64>,
    /// The columns of V, which are the rows of LAPACK's result, one after the other.
    right: Vec<f64>,
}

impl Svd {
    /// Of a square matrix, given by columns. `None` if a number is not finite or if there is no convergence.
    pub fn new(mut a: Vec<f64>, n: usize) -> Option<Svd> {
        if n == 0 || a.len() != n * n || !a.iter().all(|x| x.is_finite()) {
            return None;
        }
        let Bidiagonal {
            mut diagonal,
            above,
            tau_left,
            tau_right,
        } = bidiagonalise(&mut a, n);
        let mut svd = Svd {
            n,
            left: left_vectors(&a, n, &tau_left),
            right: right_vectors(&a, n, &tau_right),
            values: Vec::new(),
        };
        svd.diagonalise(&mut diagonal, above)?;
        svd.values = diagonal;
        svd.sort();
        Some(svd)
    }

    /// `x` in `A x = b`.
    pub fn solve(&self, b: &[f64]) -> Vec<f64> {
        let n = self.n;
        let columns = self.right.chunks_exact(n).zip(self.left.chunks_exact(n));
        // The matrices that Praat calls U and V are those of the transposed matrix.
        let coordinates: Vec<f64> = columns
            .clone()
            .zip(&self.values)
            .map(|((right, _), &d)| if d > 0.0 { inner(right, b) / d } else { 0.0 })
            .collect();
        (0..n)
            .map(|i| {
                let row: Vec<f64> = columns.clone().map(|(_, left)| left[i]).collect();
                inner(&row, &coordinates)
            })
            .collect()
    }

    /// `dbdsqr`: QR iterations on the matrix with this diagonal and the elements `above` it.
    fn diagonalise(&mut self, d: &mut [f64], mut above: Vec<f64>) -> Option<()> {
        let n = self.n;
        let e = &mut above[..];
        let threshold = {
            let mut mu = d[0].abs();
            let mut smallest = mu;
            for i in 1..n {
                if smallest == 0.0 {
                    break;
                }
                mu = d[i].abs() * (mu / (mu + e[i - 1].abs()));
                smallest = smallest.min(mu);
            }
            let smallest = smallest / (n as f64).sqrt();
            (TOLERANCE * smallest).max((n * 6 * n) as f64 * f64::MIN_POSITIVE)
        };
        let most_steps = n * 6 * n;
        let mut steps = 0;
        // The part that is worked on is `first..=last`, and what it was before.
        let mut last = n - 1;
        let mut previous: Option<(usize, usize)> = None;
        let mut downwards = true;
        'next: while last > 0 {
            if steps > most_steps {
                return None;
            }
            let mut largest = d[last].abs();
            let mut first = 0;
            for i in (0..last).rev() {
                if e[i].abs() <= threshold {
                    e[i] = 0.0;
                    first = i + 1;
                    break;
                }
                largest = largest.max(d[i].abs()).max(e[i].abs());
            }
            if first == last {
                last -= 1;
                continue;
            }
            if first + 1 == last {
                let [small, large, (sin_right, cos_right), (sin_left, cos_left)] =
                    values_2x2(d[first], e[first], d[last]);
                (d[first], d[last]) = (large.0, small.0);
                e[first] = 0.0;
                rotate(&mut self.right, n, first, cos_right, sin_right);
                rotate(&mut self.left, n, first, cos_left, sin_left);
                if last < 2 {
                    break;
                }
                last -= 2;
                continue;
            }

            // Work from the large to the small end.
            let new = previous.is_none_or(|(f, l)| first > l || last < f);
            if new {
                downwards = d[first].abs() >= d[last].abs();
            }
            let smallest = if downwards {
                if e[last - 1].abs() <= TOLERANCE * d[last].abs() {
                    e[last - 1] = 0.0;
                    continue;
                }
                let mut mu = d[first].abs();
                let mut smallest = mu;
                for i in first..last {
                    if e[i].abs() <= TOLERANCE * mu {
                        e[i] = 0.0;
                        continue 'next;
                    }
                    mu = d[i + 1].abs() * (mu / (mu + e[i].abs()));
                    smallest = smallest.min(mu);
                }
                smallest
            } else {
                if e[first].abs() <= TOLERANCE * d[first].abs() {
                    e[first] = 0.0;
                    continue;
                }
                let mut mu = d[last].abs();
                let mut smallest = mu;
                for i in (first..last).rev() {
                    if e[i].abs() <= TOLERANCE * mu {
                        e[i] = 0.0;
                        continue 'next;
                    }
                    mu = d[i].abs() * (mu / (mu + e[i].abs()));
                    smallest = smallest.min(mu);
                }
                smallest
            };
            previous = Some((first, last));

            let relative = n as f64 * TOLERANCE * (smallest / largest);
            let mut shift = 0.0;
            if relative > EPSILON.max(TOLERANCE * 0.01) {
                let (end, corner) = if downwards {
                    (d[first], last - 1)
                } else {
                    (d[last], first)
                };
                shift = smallest_value_2x2(d[corner], e[corner], d[corner + 1]);
                let end = end.abs();
                if end > 0.0 && (shift / end) * (shift / end) < EPSILON {
                    shift = 0.0;
                }
            }
            steps += last - first;
            let rotations = match (shift == 0.0, downwards) {
                (true, true) => unshifted_down(d, e, first, last),
                (true, false) => unshifted_up(d, e, first, last),
                (false, true) => shifted_down(d, e, first, last, shift),
                (false, false) => shifted_up(d, e, first, last, shift),
            };
            let end = if downwards { last - 1 } else { first };
            if e[end].abs() <= threshold {
                e[end] = 0.0;
            }
            for (place, right, left) in rotations {
                rotate(&mut self.right, n, place, right.0, right.1);
                rotate(&mut self.left, n, place, left.0, left.1);
            }
        }
        for (d, column) in d.iter_mut().zip(self.right.chunks_exact_mut(n)) {
            if *d < 0.0 {
                *d = -*d;
                column.iter_mut().for_each(|x| *x = -*x);
            }
        }
        Some(())
    }

    fn sort(&mut self) {
        for end in (1..self.n).rev() {
            let mut smallest = 0;
            for i in 1..=end {
                if self.values[i] <= self.values[smallest] {
                    smallest = i;
                }
            }
            if smallest != end {
                self.values.swap(smallest, end);
                for vectors in [&mut self.left, &mut self.right] {
                    let (before, last) = vectors.split_at_mut(end * self.n);
                    before[smallest * self.n..][..self.n].swap_with_slice(&mut last[..self.n]);
                }
            }
        }
    }
}

struct Bidiagonal {
    diagonal: Vec<f64>,
    above: Vec<f64>,
    tau_left: Vec<f64>,
    tau_right: Vec<f64>,
}

/// `dgebd2`: reflections from the left and the right that leave only the diagonal and the elements above it.
/// Their vectors replace the other elements of `a`.
fn bidiagonalise(a: &mut [f64], n: usize) -> Bidiagonal {
    let (mut diagonal, mut above) = (vec![0.0; n], vec![0.0; n]);
    let (mut tau_left, mut tau_right) = (vec![0.0; n], vec![0.0; n]);
    for i in 0..n {
        let (before, others) = a.split_at_mut((i + 1) * n);
        let v = &mut before[i * n + i..];
        tau_left[i] = reflector(v);
        diagonal[i] = std::mem::replace(&mut v[0], 1.0);
        for column in others.chunks_exact_mut(n) {
            reflect_left(v, tau_left[i], &mut column[i..]);
        }
        v[0] = diagonal[i];
        if i + 1 == n {
            break;
        }

        let mut v = row(a, n, i, i + 1);
        tau_right[i] = reflector(&mut v);
        above[i] = std::mem::replace(&mut v[0], 1.0);
        for below in i + 1..n {
            let mut target = row(a, n, below, i + 1);
            reflect_right(&v, tau_right[i], &mut target);
            set_row(a, n, below, i + 1, &target);
        }
        v[0] = above[i];
        set_row(a, n, i, i + 1, &v);
    }
    Bidiagonal {
        diagonal,
        above,
        tau_left,
        tau_right,
    }
}

/// The elements of a row from column `from` on.
fn row(a: &[f64], n: usize, row: usize, from: usize) -> Vec<f64> {
    a.chunks_exact(n).skip(from).map(|c| c[row]).collect()
}

fn set_row(a: &mut [f64], n: usize, row: usize, from: usize, values: &[f64]) {
    for (column, &x) in a.chunks_exact_mut(n).skip(from).zip(values) {
        column[row] = x;
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).fold(0.0, |sum, (a, b)| sum + a * b)
}

fn reflect_left(v: &[f64], tau: f64, column: &mut [f64]) {
    let factor = -tau * dot(column, v);
    for (x, v) in column.iter_mut().zip(v) {
        *x += v * factor;
    }
}

fn reflect_right(v: &[f64], tau: f64, row: &mut [f64]) {
    let along = dot(row, v);
    for (x, v) in row.iter_mut().zip(v) {
        *x += along * (-tau * v);
    }
}

/// `dorg2r`: the product of the reflections in the columns of `a` below the diagonal, by columns.
fn left_vectors(a: &[f64], n: usize, tau: &[f64]) -> Vec<f64> {
    let mut q = a.to_vec();
    for i in (0..n).rev() {
        let (before, others) = q.split_at_mut((i + 1) * n);
        let own = &mut before[i * n..];
        finish_reflection(own, i, tau[i], |v| {
            for column in others.chunks_exact_mut(n) {
                reflect_left(v, tau[i], &mut column[i..]);
            }
        });
    }
    q
}

/// `dorgbr` and `dorgl2`: the same for the rows right of the elements above the diagonal, by rows.
fn right_vectors(a: &[f64], n: usize, tau: &[f64]) -> Vec<f64> {
    let mut p = vec![0.0; n * n];
    p[0] = 1.0;
    // The vector of the reflection in row i, which starts in column i + 1, goes to row i + 1.
    for i in 1..n {
        p[i * n + i..(i + 1) * n].copy_from_slice(&row(a, n, i - 1, i));
    }
    for i in (1..n).rev() {
        let (before, others) = p.split_at_mut((i + 1) * n);
        let own = &mut before[i * n..];
        finish_reflection(own, i, tau[i - 1], |v| {
            for row in others.chunks_exact_mut(n) {
                reflect_right(v, tau[i - 1], &mut row[i..]);
            }
        });
    }
    p
}

/// Applies the reflection in `own[i..]` to later vectors with `apply`, then replaces it by what it makes of the unit
/// vector `i`.
fn finish_reflection(own: &mut [f64], i: usize, tau: f64, apply: impl FnOnce(&[f64])) {
    own[i] = 1.0;
    apply(&own[i..]);
    own[i + 1..].iter_mut().for_each(|x| *x *= -tau);
    own[i] = 1.0 - tau;
    own[..i].fill(0.0);
}

/// Rotates vector `place` and the next.
fn rotate(vectors: &mut [f64], n: usize, place: usize, cos: f64, sin: f64) {
    let (a, b) = vectors[place * n..(place + 2) * n].split_at_mut(n);
    for (a, b) in a.iter_mut().zip(b) {
        (*a, *b) = (sin * *b + cos * *a, cos * *b - sin * *a);
    }
}

type Rotation = (f64, f64);
/// Place, rotation of the right vectors, rotation of the left ones.
type Rotations = Vec<(usize, Rotation, Rotation)>;

fn unshifted_down(d: &mut [f64], e: &mut [f64], first: usize, last: usize) -> Rotations {
    let mut rotations = Vec::with_capacity(last - first);
    let (mut cos, mut old) = (1.0, (1.0, 0.0));
    for i in first..last {
        let (right, r) = rotation(d[i] * cos, e[i]);
        cos = right.0;
        if i > first {
            e[i - 1] = old.1 * r;
        }
        (old, d[i]) = rotation(old.0 * r, d[i + 1] * right.1);
        rotations.push((i, right, old));
    }
    let h = d[last] * cos;
    d[last] = h * old.0;
    e[last - 1] = h * old.1;
    rotations
}

fn unshifted_up(d: &mut [f64], e: &mut [f64], first: usize, last: usize) -> Rotations {
    let mut rotations = Vec::with_capacity(last - first);
    let (mut cos, mut old) = (1.0, (1.0, 0.0));
    for i in (first..last).rev() {
        let (left, r) = rotation(d[i + 1] * cos, e[i]);
        cos = left.0;
        if i + 1 < last {
            e[i + 1] = old.1 * r;
        }
        (old, d[i + 1]) = rotation(old.0 * r, d[i] * left.1);
        rotations.push((i, (old.0, -old.1), (left.0, -left.1)));
    }
    let h = d[first] * cos;
    d[first] = h * old.0;
    e[first] = h * old.1;
    rotations
}

fn start_of_shifted(d: f64, shift: f64) -> f64 {
    (d.abs() - shift) * (1f64.copysign(d) + shift / d)
}

fn shifted_down(d: &mut [f64], e: &mut [f64], first: usize, last: usize, shift: f64) -> Rotations {
    let mut rotations = Vec::with_capacity(last - first);
    let (mut f, mut g) = (start_of_shifted(d[first], shift), e[first]);
    for i in first..last {
        let (right, r) = rotation(f, g);
        let (cos, sin) = right;
        if i > first {
            e[i - 1] = r;
        }
        f = cos * d[i] + sin * e[i];
        e[i] = cos * e[i] - sin * d[i];
        g = sin * d[i + 1];
        d[i + 1] *= cos;
        let (left, r) = rotation(f, g);
        let (cos, sin) = left;
        d[i] = r;
        f = cos * e[i] + sin * d[i + 1];
        d[i + 1] = cos * d[i + 1] - sin * e[i];
        if i + 1 < last {
            g = sin * e[i + 1];
            e[i + 1] *= cos;
        }
        rotations.push((i, right, left));
    }
    e[last - 1] = f;
    rotations
}

fn shifted_up(d: &mut [f64], e: &mut [f64], first: usize, last: usize, shift: f64) -> Rotations {
    let mut rotations = Vec::with_capacity(last - first);
    let (mut f, mut g) = (start_of_shifted(d[last], shift), e[last - 1]);
    for i in (first..last).rev() {
        let (left, r) = rotation(f, g);
        let (cos, sin) = left;
        if i + 1 < last {
            e[i + 1] = r;
        }
        f = cos * d[i + 1] + sin * e[i];
        e[i] = cos * e[i] - sin * d[i + 1];
        g = sin * d[i];
        d[i] *= cos;
        let (right, r) = rotation(f, g);
        let (cos, sin) = right;
        d[i + 1] = r;
        f = cos * e[i] + sin * d[i];
        d[i] = cos * d[i] - sin * e[i];
        if i > first {
            g = sin * e[i - 1];
            e[i - 1] *= cos;
        }
        rotations.push((i, (right.0, -right.1), (left.0, -left.1)));
    }
    e[first] = f;
    rotations
}

/// `dlartg`: cosine and sine of the rotation that turns `(f, g)` into `(r, 0)`, and `r`.
fn rotation(f: f64, g: f64) -> (Rotation, f64) {
    if g == 0.0 {
        return ((1.0, 0.0), f);
    }
    if f == 0.0 {
        return ((0.0, 1.0), g);
    }
    let r = (f * f + g * g).sqrt();
    let (cos, sin) = (f / r, g / r);
    if f.abs() > g.abs() && cos < 0.0 {
        ((-cos, -sin), -r)
    } else {
        ((cos, sin), r)
    }
}

/// `dlas2`: the smaller singular value of `[f g; 0 h]`.
fn smallest_value_2x2(f: f64, g: f64, h: f64) -> f64 {
    let (small, large) = (f.abs().min(h.abs()), f.abs().max(h.abs()));
    let g = g.abs();
    if small == 0.0 {
        return 0.0;
    }
    let sum = small / large + 1.0;
    let difference = (large - small) / large;
    if g < large {
        let q = (g / large) * (g / large);
        small * (2.0 / ((sum * sum + q).sqrt() + (difference * difference + q).sqrt()))
    } else {
        let q = large / g;
        if q == 0.0 {
            return small * large / g;
        }
        let (a, b) = (sum * q, difference * q);
        let c = 1.0 / ((a * a + 1.0).sqrt() + (b * b + 1.0).sqrt());
        let half = small * c * q;
        half + half
    }
}

/// `dlasv2`: singular values of `[f g; 0 h]`, the smaller one first, and sine and cosine of the rotations of the right
/// and the left vectors. (The values are given as pairs with 0.)
fn values_2x2(f: f64, g: f64, h: f64) -> [(f64, f64); 4] {
    let swap = h.abs() > f.abs();
    let (ft, ht) = if swap { (h, f) } else { (f, h) };
    let (fa, ha, ga) = (ft.abs(), ht.abs(), g.abs());
    let sign = |x: f64| 1f64.copysign(x);
    let (small, large);
    // Cosine and sine, left and right.
    let (cl, sl, cr, sr);
    if ga == 0.0 {
        (small, large) = (ha, fa);
        (cl, sl, cr, sr) = (1.0, 0.0, 1.0, 0.0);
    } else if ga > fa && fa / ga < EPSILON {
        large = ga;
        small = if ha > 1.0 {
            fa / (ga / ha)
        } else {
            fa / ga * ha
        };
        (cl, sl, cr, sr) = (1.0, ht / g, ft / g, 1.0);
    } else {
        let d = fa - ha;
        let l = if d == fa { 1.0 } else { d / fa };
        let m = g / ft;
        let t = 2.0 - l;
        let mm = m * m;
        let s = (t * t + mm).sqrt();
        let r = if l == 0.0 {
            m.abs()
        } else {
            (l * l + mm).sqrt()
        };
        let a = (s + r) * 0.5;
        (small, large) = (ha / a, fa * a);
        let t = if mm != 0.0 {
            (m / (s + t) + m / (r + l)) * (a + 1.0)
        } else if l == 0.0 {
            2.0 * sign(ft) * sign(g)
        } else {
            g / d.copysign(ft) + m / t
        };
        let l = (t * t + 4.0).sqrt();
        (cr, sr) = (2.0 / l, t / l);
        (cl, sl) = ((cr + sr * m) / a, ht / ft * sr / a);
    }
    let (cos_left, sin_left, cos_right, sin_right) = if swap {
        (sr, cr, sl, cl)
    } else {
        (cl, sl, cr, sr)
    };
    let total = if ga > fa {
        sign(sin_right) * sign(cos_left) * sign(g)
    } else if swap {
        sign(sin_right) * sign(sin_left) * sign(h)
    } else {
        sign(cos_right) * sign(cos_left) * sign(f)
    };
    [
        (small.copysign(total * sign(f) * sign(h)), 0.0),
        (large.copysign(total), 0.0),
        (sin_right, cos_right),
        (sin_left, cos_left),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solves_equations_and_survives_singular_ones() {
        let mut state = 3u64;
        let mut random = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 11) as f64 / (1u64 << 53) as f64 - 0.5
        };
        for i in 0..600 {
            let n = 1 + i % 20;
            let mut a: Vec<f64> = (0..n * n).map(|_| random()).collect();
            if i % 3 == 1 {
                // Banded matrices with sizes that differ much, for the special cases.
                for (k, x) in a.iter_mut().enumerate() {
                    *x *= 10f64.powi(-((k % 7) as i32));
                }
            }
            let x: Vec<f64> = (0..n).map(|_| random()).collect();
            let mut b = vec![0.0; n];
            for (column, x) in a.chunks_exact(n).zip(&x) {
                b.iter_mut().zip(column).for_each(|(b, a)| *b += a * x);
            }
            let svd = Svd::new(a.clone(), n).unwrap();
            assert!(svd.values.is_sorted_by(|a, b| a >= b));
            // `solve` is for symmetric matrices, where left and right vectors are the same up to their signs.
            for (k, d) in svd.values.iter().enumerate() {
                for row in 0..n {
                    let along = (0..n).map(|c| a[c * n + row] * svd.right[k * n + c]);
                    let difference = along.sum::<f64>() - d * svd.left[k * n + row];
                    assert!(difference.abs() < 1e-14 * n as f64, "{difference}");
                }
            }
            let symmetric: Vec<f64> = (0..n * n)
                .map(|k| dot(&a[k / n * n..][..n], &a[k % n * n..][..n]))
                .collect();
            let mut b = vec![0.0; n];
            for (column, x) in symmetric.chunks_exact(n).zip(&x) {
                b.iter_mut().zip(column).for_each(|(b, a)| *b += a * x);
            }
            let svd = Svd::new(symmetric, n).unwrap();
            let condition = svd.values[0] / svd.values[n - 1];
            for (ours, x) in svd.solve(&b).iter().zip(&x) {
                assert!((ours - x).abs() < 1e-14 * condition, "{ours} {x}");
            }
        }
        let zero = Svd::new(vec![0.0; 9], 3).unwrap();
        assert_eq!(zero.solve(&[1.0; 3]), [0.0; 3]);
        assert!(Svd::new(vec![1.0; 9], 3).unwrap().values[1] < 1e-15);
        assert!(Svd::new(vec![f64::NAN; 9], 3).is_none());
        assert!(Svd::new(vec![], 0).is_none());
    }
}
