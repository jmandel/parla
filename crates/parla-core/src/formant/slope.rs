//! How a formant changes during a stretch: `Formant_listFormantSlope` (LPC/Formant_extensions.cpp) and the fits of
//! dwtools/DataModeler.cpp, by David Weenink, after Jacquelin (2009): the parameters of a curve follow without
//! iteration from linear equations between the values and their running integrals.
use super::Formant;
use crate::{formant_modeler::LeastSquares, track::Accumulator, Error, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SlopeCurve {
    /// `c[0] + c[1] * exp(c[2] * (t - middle))`, where `middle` is halfway the range.
    Exponential,
    /// `c[0] + c[1] * t + c[2] * t * t`.
    #[default]
    Parabola,
    /// `c[0] + c[1] / (1 + exp((c[2] - t) / c[3]))`.
    Sigmoid,
}

/// How a formant changes during a time range, from the curve that fits it best.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormantSlope {
    /// From start to end, in Hz per second.
    pub average: f64,
    /// Share of the variance that the curve explains: at most 1; below 0 if it fits worse than a constant.
    pub r_squared: f64,
    /// Hz, of the curve at the start and at the end.
    pub start: f64,
    pub end: f64,
    /// See [`SlopeCurve`].
    pub coefficients: Vec<f64>,
}

/// Hz. With few or strange points the exponential can run away to 1e100 Hz before the end of the range, and then its
/// parameters are only rounding errors. Praat gives them; here that curve does not fit.
const NONSENSE: f64 = 1e6;

impl SlopeCurve {
    fn parameters(self) -> usize {
        match self {
            SlopeCurve::Sigmoid => 4,
            _ => 3,
        }
    }

    fn value(self, c: &[f64; 4], middle: f64, t: f64) -> f64 {
        match self {
            SlopeCurve::Exponential => c[0] + c[1] * (c[2] * (t - middle)).exp(),
            SlopeCurve::Parabola => c[0] + c[1] * t + c[2] * t * t,
            SlopeCurve::Sigmoid => c[0] + c[1] / (1.0 + (-(t - c[2]) / c[3]).exp()),
        }
    }
}

impl Formant {
    /// Praat's standard, the parabola. See `slope_of_curve`.
    pub fn slope(&self, n: usize, from: f64, to: f64) -> Result<Option<FormantSlope>> {
        self.slope_of_curve(n, from, to, SlopeCurve::Parabola)
    }

    /// `None` if the range has fewer frames than the curve has parameters; an error if too few of its frames have this
    /// formant, or if no such curve fits.
    pub fn slope_of_curve(
        &self,
        n: usize,
        from: f64,
        to: f64,
        curve: SlopeCurve,
    ) -> Result<Option<FormantSlope>> {
        let Some((from, to)) = self.axis.part(from, to) else {
            return Ok(None);
        };
        let frames = self.axis.window(from, to);
        if frames.len() < curve.parameters() {
            return Ok(None);
        }
        let points: Vec<(f64, f64)> = frames
            .filter_map(|i| {
                let formant = self.frames[i].formants.get(n.checked_sub(1)?)?;
                Some((self.axis.x(i), formant.frequency))
            })
            .collect();
        if points.len() < curve.parameters() {
            return Err(Error::Analysis(format!(
                "Too few frames have F{n} here to tell its slope."
            )));
        }
        let fit = Fit {
            points: &points,
            from,
            to,
        };
        let c = match curve {
            SlopeCurve::Exponential => fit.exponential(),
            SlopeCurve::Parabola => fit.parabola(),
            SlopeCurve::Sigmoid => fit.sigmoid(),
        };
        let bad = || Error::Analysis(format!("This curve does not fit F{n} here."));
        let c = c.ok_or_else(bad)?;
        let value = |t: f64| curve.value(&c, fit.middle(), t);
        let (start, end) = (value(from), value(to));
        if !(start.abs() < NONSENSE && end.abs() < NONSENSE) {
            return Err(bad());
        }
        Ok(Some(FormantSlope {
            average: (end - start) / (to - from),
            r_squared: fit.r_squared(value),
            start,
            end,
            coefficients: c[..curve.parameters()].to_vec(),
        }))
    }
}

struct Fit<'a> {
    /// Time and frequency, in order of time.
    points: &'a [(f64, f64)],
    from: f64,
    to: f64,
}

impl Fit<'_> {
    fn middle(&self) -> f64 {
        0.5 * (self.from + self.to)
    }

    /// `row` gives the terms of the equation for each point, then what they should add up to.
    fn solve<const N: usize, const M: usize>(
        &self,
        points: &[(f64, f64)],
        mut row: impl FnMut(f64, f64) -> ([f64; N], f64),
    ) -> [f64; M] {
        let mut work = LeastSquares::default();
        let rows = points.len();
        work.start(rows, N);
        for (i, &(t, y)) in points.iter().enumerate() {
            let (terms, wanted) = row(t, y);
            for (column, term) in terms.into_iter().enumerate() {
                work.design[column * rows + i] = term;
            }
            work.wanted.push(wanted);
        }
        work.solve(1e-32); // Praat's tolerance: everything counts
        std::array::from_fn(|i| work.solution.get(i).copied().unwrap_or(0.0))
    }

    fn parabola(&self) -> Option<[f64; 4]> {
        // In terms of a time from about -1 to 1, which is more precise than Praat's.
        let (middle, half) = (self.middle(), 0.5 * (self.to - self.from));
        let [a, b, c] = self.solve::<3, 3>(self.points, |t, y| {
            let x = (t - middle) / half;
            ([1.0, x, x * x], y)
        });
        let (b, c) = (b / half, c / (half * half));
        Some([
            a - b * middle + c * middle * middle,
            b - 2.0 * c * middle,
            c,
            0.0,
        ])
    }

    fn exponential(&self) -> Option<[f64; 4]> {
        let &(t1, y1) = self.points.first()?;
        let (mut before, mut integral) = ((t1, y1), 0.0);
        let [_, c] = self.solve::<2, 2>(self.points, |t, y| {
            integral += 0.5 * (y + before.1) * (t - before.0);
            before = (t, y);
            ([t - t1, integral], y - y1)
        });
        let middle = self.middle();
        let [a, b] = self.solve::<2, 2>(self.points, |t, y| ([1.0, (c * (t - middle)).exp()], y));
        Some([a, b, c, 0.0])
    }

    /// `None` where Praat finds that there is no such curve.
    fn sigmoid(&self) -> Option<[f64; 4]> {
        let &(t1, _) = self.points.first()?;
        let (mut before, mut integral, mut of_squares) = ((t1, 0.0), 0.0, 0.0);
        let [a, b, c, d] = self.solve::<4, 4>(self.points, |t, y| {
            let step = t - before.0;
            integral += 0.5 * (y + before.1) * step;
            of_squares += 0.5 * (y * y + before.1 * before.1) * step;
            before = (t, y);
            ([of_squares, integral, t - t1, 1.0], y)
        });
        let discriminant = b * b - 4.0 * a * c;
        if discriminant.is_nan() || discriminant <= 0.0 {
            return None;
        }
        let root = discriminant.sqrt();
        // The same curve can be written in two ways, of which one may have no place for its middle.
        let candidates = [root, -root].map(|root| {
            let (lambda, gamma, sigma) = (root / a, (-b - root) / (2.0 * a), -1.0 / root);
            let middle = lambda / (d - gamma) - 1.0;
            (middle > 0.0).then(|| [gamma, lambda, t1 + sigma * middle.ln(), sigma])
        });
        let found = candidates.into_iter().flatten().next();
        let value = |c: &[f64; 4], t: f64| SlopeCurve::Sigmoid.value(c, 0.0, t);
        found
            .filter(|c| self.r_squared(|t| value(c, t)) >= 0.0)
            .or_else(|| Some(self.nearly_straight_sigmoid()))
    }

    /// Praat's way out: through the ends of the straight line that fits best, with its middle halfway.
    fn nearly_straight_sigmoid(&self) -> [f64; 4] {
        let [constant, slope] = self.solve::<2, 2>(self.points, |t, y| ([1.0, t], y));
        let lambda = 2.0 * constant;
        let (change, duration) = (slope * (self.to - self.from), self.to - self.from);
        let sigma = 0.5 * duration / ((lambda + change) / (lambda - change)).ln();
        [0.0, lambda, self.middle(), sigma]
    }

    fn r_squared(&self, value: impl Fn(f64) -> f64) -> f64 {
        let frequencies: Accumulator = self.points.iter().map(|p| p.1).collect();
        let mean = frequencies.value() / self.points.len() as f64;
        let squares = |of: &dyn Fn(f64, f64) -> f64| {
            let squares = self.points.iter().map(|&(t, y)| of(t, y) * of(t, y));
            squares.collect::<Accumulator>().value()
        };
        let all = squares(&|_, y| y - mean);
        if all > 0.0 {
            1.0 - squares(&|t, y| value(t) - y) / all
        } else {
            1.0
        }
    }
}
