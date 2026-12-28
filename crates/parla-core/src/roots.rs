//! Roots of real polynomials: `Polynomial_to_Roots` and the polishing in dwsys/Roots.cpp, by David Weenink.
//!
//! The roots are found as the eigenvalues of the companion matrix with the double-shift QR algorithm of
//! LAPACK 3.2.1 (`dlahqr`, `dlanv2`, `dlarfg`; University of Tennessee and others, BSD licence), in the same
//! order of operations as LAPACK, because on nearly degenerate polynomials the rounding decides the result.
use crate::{
    fft::C64,
    longdouble::{LongDouble, LongLanes},
};

/// Workspace, kept between calls to avoid allocation.
#[derive(Default)]
pub(crate) struct RootFinder {
    /// Upper Hessenberg matrix, `h[column * n + row]`.
    h: Vec<f64>,
    n: usize,
    roots: Vec<C64>,
}

/// LAPACK's "precision" and "safe minimum".
const ULP: f64 = f64::EPSILON;
const SAFE_MIN: f64 = f64::MIN_POSITIVE;
/// LAPACK's "epsilon", at which Praat stops polishing.
const POLISHED: f64 = 0.5 * f64::EPSILON;

impl RootFinder {
    /// Roots of `coefficients[0] + coefficients[1] x + ...` above the real axis; their conjugates are roots too.
    /// Real roots, and any that cannot be found (never seen with finite input), are left out.
    pub fn find(&mut self, coefficients: &[f64]) -> &[C64] {
        self.n = coefficients.len().saturating_sub(1);
        self.eigenvalues_of_companion(coefficients);
        self.roots.retain(|root| root.im > 0.0);
        polish(coefficients, &mut self.roots);
        &self.roots
    }

    /// As `find`, but without the last digits, which take most of the time.
    pub fn find_quickly(&mut self, coefficients: &[f64]) -> &[C64] {
        self.n = coefficients.len().saturating_sub(1);
        self.eigenvalues_of_companion(coefficients);
        self.roots.retain(|root| root.im > 0.0);
        &self.roots
    }

    /// As `find`, but with the real roots, and in the order in which LAPACK finds them, which decides the order of
    /// formants with the same frequency.
    pub fn find_with_real(&mut self, coefficients: &[f64]) -> &[C64] {
        self.n = coefficients.len().saturating_sub(1);
        self.eigenvalues_of_companion(coefficients);
        let mut all = std::mem::take(&mut self.roots);
        all.retain(|root| root.im >= 0.0);
        let mut pairs: Vec<C64> = all.iter().copied().filter(|root| root.im > 0.0).collect();
        polish(coefficients, &mut pairs);
        let mut pairs = pairs.into_iter();
        for root in all {
            if root.im == 0.0 {
                let x = polish_real(coefficients, root.re);
                self.roots.push(C64::new(x, 0.0));
            } else if let Some(polished) = pairs.next() {
                self.roots.push(polished);
                if polished.im == 0.0 {
                    self.roots.push(polished); // the other one of the pair
                }
            }
        }
        &self.roots
    }

    fn at(&self, row: usize, column: usize) -> f64 {
        self.h[column * self.n + row]
    }
    fn at_mut(&mut self, row: usize, column: usize) -> &mut f64 {
        &mut self.h[column * self.n + row]
    }

    fn eigenvalues_of_companion(&mut self, coefficients: &[f64]) {
        let n = self.n;
        self.roots.clear();
        if n == 0 {
            return;
        }
        self.h.clear();
        self.h.resize(n * n, 0.0);
        for row in 0..n {
            *self.at_mut(row, n - 1) = -(coefficients[row] / coefficients[n]);
            if row > 0 {
                *self.at_mut(row, row - 1) = 1.0;
            }
        }
        self.roots.resize(n, C64::default());
        // Rows and columns from `end` on have converged.
        let mut end = n;
        while end > 0 {
            match self.split_off(end - 1) {
                Some(1) => {
                    self.roots[end - 1] = C64::new(self.at(end - 1, end - 1), 0.0);
                    end -= 1;
                }
                Some(_) => {
                    let (i, j) = (end - 2, end - 1);
                    let pair =
                        eigenvalues_2x2(self.at(i, i), self.at(i, j), self.at(j, i), self.at(j, j));
                    self.roots[i..=j].copy_from_slice(&pair);
                    end -= 2;
                }
                None => {
                    self.roots.drain(..end);
                    return;
                }
            }
        }
    }

    /// QR steps on the matrix up to and including row `i`, until its last one or two rows separate.
    fn split_off(&mut self, i: usize) -> Option<usize> {
        for iteration in 0..=30 {
            let start = (1..=i).rev().find(|&k| self.is_negligible(k)).unwrap_or(0);
            if start > 0 {
                *self.at_mut(start, start - 1) = 0.0;
            }
            if start + 1 >= i {
                return Some(i + 1 - start);
            }
            self.qr_step(start, i, self.shifts(start, i, iteration));
        }
        None
    }

    /// Whether the element left of the diagonal in row `k` is as good as zero.
    fn is_negligible(&self, k: usize) -> bool {
        let below = self.at(k, k - 1).abs();
        let smallest = SAFE_MIN * (self.n as f64 / ULP);
        if below <= smallest {
            return true;
        }
        let (before, here) = (self.at(k - 1, k - 1), self.at(k, k));
        let mut size = before.abs() + here.abs();
        if size == 0.0 {
            if k >= 2 {
                size += self.at(k - 1, k - 2).abs();
            }
            if k + 1 < self.n {
                size += self.at(k + 1, k).abs();
            }
        }
        if below > ULP * size {
            return false;
        }
        let above = self.at(k - 1, k).abs();
        let (ab, ba) = (below.max(above), below.min(above));
        let difference = (before - here).abs();
        let (aa, bb) = (here.abs().max(difference), here.abs().min(difference));
        let s = aa + ab;
        ba * (ab / s) <= smallest.max(ULP * (bb * (aa / s)))
    }

    /// The two shifts of a step: eigenvalues of the last 2x2 block.
    fn shifts(&self, start: usize, i: usize, iteration: usize) -> [C64; 2] {
        let exceptional = |s: f64, corner: f64| (s * 0.75 + corner, s * -0.4375, s);
        let (h11, h12, h21, h22) = match iteration {
            10 => {
                let s = self.at(start + 1, start).abs() + self.at(start + 2, start + 1).abs();
                let (d, b, c) = exceptional(s, self.at(start, start));
                (d, b, c, d)
            }
            20 => {
                let s = self.at(i, i - 1).abs() + self.at(i - 1, i - 2).abs();
                let (d, b, c) = exceptional(s, self.at(i, i));
                (d, b, c, d)
            }
            _ => (
                self.at(i - 1, i - 1),
                self.at(i - 1, i),
                self.at(i, i - 1),
                self.at(i, i),
            ),
        };
        let s = h11.abs() + h12.abs() + h21.abs() + h22.abs();
        if s == 0.0 {
            return [C64::default(); 2];
        }
        let (h11, h12, h21, h22) = (h11 / s, h12 / s, h21 / s, h22 / s);
        let mean = (h11 + h22) / 2.0;
        let det = (h11 - mean) * (h22 - mean) - h12 * h21;
        let root = det.abs().sqrt();
        if det >= 0.0 {
            return [
                C64::new(mean * s, root * s),
                C64::new(mean * s, -(root * s)),
            ];
        }
        // Real: use the one closer to the last diagonal element twice.
        let (a, b) = (mean + root, mean - root);
        let closer = if (a - h22).abs() <= (b - h22).abs() {
            a
        } else {
            b
        };
        [C64::new(closer * s, 0.0); 2]
    }

    /// Whether `qr_step` clearly cannot start at row `m`. The same condition without the six divisions, and with a
    /// margin for the difference in rounding; it settles nearly all rows.
    fn cannot_start_at(&self, m: usize, shift1: C64, shift2: C64) -> bool {
        let [before, here, next] = [m - 1, m, m + 1].map(|i| self.at(i, i));
        let below = self.at(m + 1, m);
        let terms = [
            below * self.at(m, m + 1),
            (here - shift1.re) * (here - shift2.re),
            -shift1.im * shift2.im,
        ];
        let rounding = 1e-15 * (terms[0].abs() + terms[1].abs() + terms[2].abs());
        let first = (terms[0] + terms[1] + terms[2]).abs() + rounding;
        let others = (here + next - shift1.re - shift2.re).abs() + self.at(m + 2, m + 1).abs();
        let size = before.abs() + here.abs() + next.abs();
        let left = self.at(m, m - 1).abs() * below.abs() * others;
        left > 1e-280 && left > 1.001 * ULP * first * size
    }

    fn qr_step(&mut self, start: usize, i: usize, [shift1, shift2]: [C64; 2]) {
        // Start as low as two small consecutive subdiagonal elements allow.
        let mut m = i - 2;
        let mut v = loop {
            if m > start && self.cannot_start_at(m, shift1, shift2) {
                m -= 1;
                continue;
            }
            let (here, next) = (self.at(m, m), self.at(m + 1, m + 1));
            let below = self.at(m + 1, m);
            let s = (here - shift2.re).abs() + shift2.im.abs() + below.abs();
            let below = below / s;
            let v = [
                below * self.at(m, m + 1) + (here - shift1.re) * ((here - shift2.re) / s)
                    - shift1.im * (shift2.im / s),
                below * (here + next - shift1.re - shift2.re),
                below * self.at(m + 2, m + 1),
            ];
            let s = v[0].abs() + v[1].abs() + v[2].abs();
            let v = v.map(|x| x / s);
            if m == start {
                break v;
            }
            let size = self.at(m - 1, m - 1).abs() + here.abs() + next.abs();
            if self.at(m, m - 1).abs() * (v[1].abs() + v[2].abs()) <= ULP * v[0].abs() * size {
                break v;
            }
            m -= 1;
        };
        // Chase the bulge down.
        for k in m..i {
            let rows = (i - k + 1).min(3);
            if k > m {
                for (r, x) in v.iter_mut().enumerate().take(rows) {
                    *x = self.at(k + r, k - 1);
                }
            }
            let t = reflector(&mut v[..rows]);
            if k > m {
                *self.at_mut(k, k - 1) = v[0];
                *self.at_mut(k + 1, k - 1) = 0.0;
                if k + 1 < i {
                    *self.at_mut(k + 2, k - 1) = 0.0;
                }
            } else if m > start {
                *self.at_mut(k, k - 1) *= 1.0 - t;
            }
            let n = self.n;
            let mut rest = v[1..].iter().map(|&v| (v, t * v));
            let ((v2, t2), third) = (rest.next().unwrap_or_default(), rest.next());
            if let (3, Some((v3, t3))) = (rows, third) {
                let reflect = |a: &mut f64, b: &mut f64, c: &mut f64| {
                    let sum = *a + v2 * *b + v3 * *c;
                    *a -= sum * t;
                    *b -= sum * t2;
                    *c -= sum * t3;
                };
                for column in self.h[k * n..(i + 1) * n].chunks_exact_mut(n) {
                    if let [a, b, c, ..] = &mut column[k..] {
                        reflect(a, b, c);
                    }
                }
                let (a, b) = self.h[k * n..(k + 3) * n].split_at_mut(n);
                let (b, c) = b.split_at_mut(n);
                let rows = start..(k + 3).min(i) + 1;
                let (a, b, c) = (&mut a[rows.clone()], &mut b[rows.clone()], &mut c[rows]);
                for ((a, b), c) in a.iter_mut().zip(b).zip(c) {
                    reflect(a, b, c);
                }
            } else {
                let reflect = |a: &mut f64, b: &mut f64| {
                    let sum = *a + v2 * *b;
                    *a -= sum * t;
                    *b -= sum * t2;
                };
                for column in self.h[k * n..(i + 1) * n].chunks_exact_mut(n) {
                    if let [a, b, ..] = &mut column[k..] {
                        reflect(a, b);
                    }
                }
                let (a, b) = self.h[k * n..(k + 2) * n].split_at_mut(n);
                for (a, b) in a[start..=i].iter_mut().zip(&mut b[start..=i]) {
                    reflect(a, b);
                }
            }
        }
    }
}

/// Householder reflection that turns `x` into `(result, 0, ...)`. Returns tau; `x` becomes the result
/// followed by the rest of the reflection vector (whose first element is 1).
pub(crate) fn reflector(x: &mut [f64]) -> f64 {
    let norm = match x[1..] {
        [] => 0.0,
        [a] => a.abs(),
        [a, b] => hypotenuse(a, b), // the same as below
        ref more => {
            // `dnrm2`
            let (mut scale, mut squares) = (0f64, 1.0);
            for x in more.iter().map(|x| x.abs()).filter(|&x| x != 0.0) {
                if scale < x {
                    squares = squares * ((scale / x) * (scale / x)) + 1.0;
                    scale = x;
                } else {
                    squares += (x / scale) * (x / scale);
                }
            }
            scale * squares.sqrt()
        }
    };
    if norm == 0.0 {
        return 0.0;
    }
    let beta = -hypotenuse(x[0], norm).copysign(x[0]);
    let tau = (beta - x[0]) / beta;
    let scale = 1.0 / (x[0] - beta);
    for v in &mut x[1..] {
        *v *= scale;
    }
    x[0] = beta;
    tau
}

/// `dlapy2`.
fn hypotenuse(a: f64, b: f64) -> f64 {
    let (a, b) = (a.abs(), b.abs());
    let (large, small) = if a > b { (a, b) } else { (b, a) };
    if small == 0.0 {
        return large;
    }
    let q = small / large;
    large * (q * q + 1.0).sqrt()
}

/// Eigenvalues of `[a b; c d]` by reduction to standard Schur form: `dlanv2`.
fn eigenvalues_2x2(a: f64, b: f64, c: f64, d: f64) -> [C64; 2] {
    let real = |x, y| [C64::new(x, 0.0), C64::new(y, 0.0)];
    let pair = |re: f64, b: f64, c: f64| {
        let im = b.abs().sqrt() * c.abs().sqrt();
        [C64::new(re, im), C64::new(re, -im)]
    };
    let sign = |x: f64| 1f64.copysign(x);
    if c == 0.0 {
        return real(a, d);
    }
    if b == 0.0 {
        return real(d, a);
    }
    if a - d == 0.0 && sign(b) != sign(c) {
        return pair(a, b, c);
    }
    let difference = a - d;
    let p = difference * 0.5;
    let larger = b.abs().max(c.abs());
    let smaller = b.abs().min(c.abs()) * sign(b) * sign(c);
    let scale = p.abs().max(larger);
    let z = p / scale * p + larger / scale * smaller;
    if z >= ULP * 4.0 {
        let z = p + (scale.sqrt() * z.sqrt()).copysign(p);
        return real(d + z, d - larger / z * smaller);
    }
    // Complex, or real and nearly equal: make the diagonal elements equal.
    let sigma = b + c;
    let tau = hypotenuse(sigma, difference);
    let cs = ((sigma.abs() / tau + 1.0) * 0.5).sqrt();
    let sn = -(p / (tau * cs)) * sign(sigma);
    let (aa, bb) = (a * cs + b * sn, -a * sn + b * cs);
    let (cc, dd) = (c * cs + d * sn, -c * sn + d * cs);
    let (a, b) = (aa * cs + cc * sn, bb * cs + dd * sn);
    let (c, d) = (-aa * sn + cc * cs, -bb * sn + dd * cs);
    let middle = (a + d) * 0.5;
    if c == 0.0 || b == 0.0 {
        real(middle, middle)
    } else if sign(b) == sign(c) {
        let p = (b.abs().sqrt() * c.abs().sqrt()).copysign(c);
        real(middle + p, middle - p)
    } else {
        pair(middle, b, c)
    }
}

/// Roots polished at the same time, for vector instructions.
const LANES: usize = 4;

/// `Roots_Polynomial_polish`: Newton-Raphson until the polynomial's value stops decreasing.
fn polish(coefficients: &[f64], roots: &mut [C64]) {
    for roots in roots.chunks_mut(LANES) {
        let mut lanes: [Polishing; LANES] =
            std::array::from_fn(|i| Polishing::new(roots.get(i).copied()));
        for _ in 0..80 {
            if lanes.iter().all(|lane| lane.done) {
                break;
            }
            let points = std::array::from_fn(|i| lanes[i].root);
            let values = evaluate_lanes(coefficients, points);
            for (lane, value) in lanes.iter_mut().zip(values) {
                if !lane.done {
                    let value = value.unwrap_or_else(|| evaluate(coefficients, lane.root));
                    lane.step(coefficients, value);
                }
            }
        }
        for (root, lane) in roots.iter_mut().zip(&lanes) {
            *root = lane.root;
        }
    }
}

/// `Polynomial_polish_realroot`.
fn polish_real(coefficients: &[f64], mut x: f64) -> f64 {
    let (mut best, mut smallest) = (x, 1e308);
    for _ in 0..80 {
        let point = C64::new(x, 0.0);
        let value = evaluate(coefficients, point).re;
        if value.abs() > smallest || (value.abs() - smallest).abs() < POLISHED {
            return best;
        }
        (best, smallest) = (x, value.abs());
        let derivative = evaluate_derivative(coefficients, point).re;
        if derivative == 0.0 {
            break;
        }
        x -= value / derivative;
    }
    x
}

struct Polishing {
    root: C64,
    best: C64,
    smallest: f64,
    done: bool,
}

impl Polishing {
    /// `None` for a lane without a root.
    fn new(start: Option<C64>) -> Self {
        let root = start.unwrap_or_default();
        Polishing {
            root,
            best: root,
            smallest: 1e308,
            done: start.is_none(),
        }
    }

    /// One step, given the value at `root`. Praat computes value and derivative in 80 bits; that is needed for the
    /// value, but slow. Bounds on the rounding errors show when `f64` leads to the same result.
    fn step(&mut self, coefficients: &[f64], value: C64) {
        let root = self.root;
        let size = value.norm();
        if size > self.smallest || (size - self.smallest).abs() < POLISHED {
            self.root = self.best;
            self.done = true;
            return;
        }
        self.smallest = size;
        self.best = root;
        if size < POLISHED {
            self.done = true; // whatever comes next cannot be better by `POLISHED`
            return;
        }

        let slope = Slope::new(coefficients, root);
        let step = value / slope.derivative;
        self.root = match slope.certain_step(root, step) {
            Some(next) => next,
            None => {
                let derivative = evaluate_derivative(coefficients, root);
                if derivative.norm() == 0.0 {
                    self.done = true;
                    return;
                }
                root - value / derivative
            }
        };
        // The value at the next point follows from this one. If that is as good as 0, it need not be computed.
        // If the point is the same, so is the value, and the next step would find no improvement.
        let largest = slope.largest_value_at(value, self.root - root);
        let zero = largest < POLISHED && size - largest > POLISHED;
        self.done = zero || self.root == root;
    }
}

/// The derivative in `f64`, with bounds on the errors.
struct Slope {
    derivative: C64,
    derivative_error: f64,
    /// Of `evaluate`.
    value_error: f64,
    /// Of half the second derivative near this point.
    curvature: f64,
}

impl Slope {
    fn new(coefficients: &[f64], z: C64) -> Self {
        let (&leading, rest) = coefficients.split_last().unwrap_or((&0.0, &[]));
        let magnitude = |c: C64| c.re.abs() + c.im.abs();
        let radius = z.norm_sqr().sqrt() * (1.0 + 1e-12);
        let (mut value, mut derivative) = (C64::new(leading, 0.0), C64::default());
        // Bounds, as multiples of the unit roundoff. In a step, the products add at most 3 |old| |z| (two in each
        // part, and their sum) and the addition |new|.
        let (mut value_error, mut derivative_error) = (0.0, 0.0);
        let mut absolute = leading.abs();
        for &c in rest.iter().rev() {
            let (old_value, old_derivative) = (magnitude(value), magnitude(derivative));
            derivative = derivative * z + value;
            derivative_error = derivative_error * radius
                + value_error
                + 3.0 * old_derivative * radius
                + magnitude(derivative);
            value = value * z + c;
            value_error = value_error * radius + 3.0 * old_value * radius + magnitude(value);
            absolute = absolute * radius.max(1.0) + c.abs();
        }
        let degree = rest.len() as f64;
        Slope {
            derivative,
            derivative_error: derivative_error * f64::EPSILON,
            value_error: value_error * (f64::EPSILON / 2048.0),
            curvature: absolute * degree * degree,
        }
    }

    /// `root - step`, if the error of the derivative cannot change its rounding.
    fn certain_step(&self, root: C64, step: C64) -> Option<C64> {
        let size = step.re.abs() + step.im.abs();
        let derivative = self.derivative.norm_sqr().sqrt();
        let error = size * (2.0 * self.derivative_error / derivative + 1e-14);
        let certain = |x: f64, step: f64| x - (step - error) == x - (step + error);
        (self.derivative_error < 0.1 * derivative
            && certain(root.re, step.re)
            && certain(root.im, step.im))
        .then(|| root - step)
    }

    /// Bound for the result of `evaluate` at a distance `moved` from here, where it gave `value`.
    fn largest_value_at(&self, value: C64, moved: C64) -> f64 {
        let distance = moved.norm_sqr().sqrt();
        let expected = (value + self.derivative * moved).norm_sqr().sqrt();
        let error = 2.0 * self.value_error
            + distance * (self.derivative_error + self.curvature * distance)
            + 1e-15 * (value.norm_sqr().sqrt() + expected);
        1.001 * (expected + error)
    }
}

/// Value by Horner's rule. Its rounding error limits how well a root is known, which shows in the bandwidth when
/// several roots lie close together near the unit circle; hence the extra digits.
fn evaluate(coefficients: &[f64], z: C64) -> C64 {
    horner(coefficients, z, |_| ())
}

/// `evaluate` at several points; `None` where the rounding is not certain.
fn evaluate_lanes(coefficients: &[f64], z: [C64; LANES]) -> [Option<C64>; LANES] {
    let constant = |c: f64| LongLanes::new([c; LANES]);
    let Some((&leading, rest)) = coefficients.split_last() else {
        return [None; LANES];
    };
    let (x, y) = (z.map(|z| z.re), z.map(|z| z.im));
    let (mut re, mut im) = (constant(leading), constant(0.0));
    for &c in rest.iter().rev() {
        (re, im) = (
            re.times(x).minus(im.times(y)).plus(constant(c)),
            re.times(y).plus(im.times(x)),
        );
    }
    std::array::from_fn(|i| {
        z[i].is_finite()
            .then(|| Some(C64::new(re.value(i)?, im.value(i)?)))?
    })
}

fn evaluate_derivative(coefficients: &[f64], z: C64) -> C64 {
    let mut derivative = LongComplex::default();
    horner(coefficients, z, |value| {
        derivative = derivative.times(z).plus(value);
    });
    derivative.round()
}

/// Calls `each` with the value before each step.
fn horner(coefficients: &[f64], z: C64, mut each: impl FnMut(LongComplex)) -> C64 {
    let Some((&leading, rest)) = coefficients.split_last().filter(|_| z.is_finite()) else {
        return C64::new(f64::NAN, f64::NAN);
    };
    let constant = |c: f64| LongComplex(c.into(), LongDouble::default());
    let mut value = constant(leading);
    for &c in rest.iter().rev() {
        each(value);
        value = value.times(z).plus(constant(c));
    }
    value.round()
}

#[derive(Clone, Copy, Default)]
struct LongComplex(LongDouble, LongDouble);

impl LongComplex {
    #[inline(always)]
    fn times(self, z: C64) -> Self {
        let (x, y) = (LongDouble::from(z.re), LongDouble::from(z.im));
        LongComplex(self.0 * x + -(self.1 * y), self.0 * y + self.1 * x)
    }

    #[inline(always)]
    fn plus(self, other: Self) -> Self {
        LongComplex(self.0 + other.0, self.1 + other.1)
    }

    fn round(self) -> C64 {
        C64::new(self.0.into(), self.1.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Coefficients of the polynomial with these roots and, where `im` is not 0, their conjugates.
    fn expand(roots: &[C64]) -> Vec<f64> {
        let mut p = vec![1.0];
        for r in roots {
            let factor = if r.im == 0.0 {
                vec![-r.re, 1.0]
            } else {
                vec![r.norm_sqr(), -2.0 * r.re, 1.0]
            };
            let mut product = vec![0.0; p.len() + factor.len() - 1];
            for (i, a) in p.iter().enumerate() {
                for (j, b) in factor.iter().enumerate() {
                    product[i + j] += a * b;
                }
            }
            p = product;
        }
        p
    }

    #[test]
    fn finds_the_roots_it_was_given() {
        let mut state = 1u64;
        let mut random = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut finder = RootFinder::default();
        for _ in 0..2000 {
            let mut wanted: Vec<C64> = (0..5)
                .map(|i| {
                    C64::from_polar(0.7 + 0.3 * random(), 0.2 + 0.55 * i as f64 + 0.3 * random())
                })
                .collect();
            wanted.push(C64::new(2.0 * random() - 1.0, 0.0));
            let found = finder.find(&expand(&wanted));
            assert_eq!(found.len(), 5);
            for w in &wanted[..5] {
                let error = found.iter().map(|f| (f - w).norm()).fold(1.0, f64::min);
                assert!(error < 1e-9, "{w}: {error}");
            }
        }
    }

    #[test]
    fn degenerate_polynomials_do_not_panic() {
        let mut finder = RootFinder::default();
        for coefficients in [
            &[][..],
            &[3.0],
            &[0.0, 1.0],
            &[0.0, 0.0, 0.0, 0.0, 1.0],
            &[0.0, 0.0, 0.0, -1.0, 1.0],
            &[1.0, -4.0, 6.0, -4.0, 1.0],
            &[f64::NAN, 1.0, 2.0, 1.0],
            &[1e300, -1e300, 1e-300, 1.0],
            &[1.0, 1.0, 1.0, 0.0],
        ] {
            finder.find(coefficients);
        }
    }

    /// Praat's loop, with every value computed in 80 bits.
    fn polish_slowly(coefficients: &[f64], mut root: C64) -> C64 {
        let (mut best, mut smallest) = (root, 1e308);
        for _ in 0..80 {
            let size = evaluate(coefficients, root).norm();
            if size > smallest || (size - smallest).abs() < POLISHED {
                return best;
            }
            (smallest, best) = (size, root);
            let derivative = evaluate_derivative(coefficients, root);
            if derivative.norm() == 0.0 {
                return root;
            }
            root -= evaluate(coefficients, root) / derivative;
        }
        root
    }

    #[test]
    fn polishing_with_fewer_steps_gives_the_same_bits() {
        let mut state = 7u64;
        let mut random = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        for i in 0..20000 {
            // From well separated to almost coinciding roots, and starting points from near to far.
            let spread = 2f64.powf(-14.0 * random());
            let angle = 3.0 * random();
            let roots: Vec<C64> = (0..1 + i % 7)
                .map(|_| C64::from_polar(1.0 - 0.3 * spread * random(), angle + spread * random()))
                .collect();
            let coefficients = expand(&roots);
            let distance = 10f64.powf(-17.0 * random());
            let start = roots[0] + C64::from_polar(distance, 6.0 * random());
            let mut polished = [start];
            polish(&coefficients, &mut polished);
            assert_eq!(polished[0], polish_slowly(&coefficients, start));
        }
    }
}
