//! Smooth curves through formant tracks, and how well they fit: LPC/FormantModeler.cpp and dwtools/DataModeler.cpp, by
//! David Weenink; `SVD_solve` and `SVD_getSquared` (dwsys/SVD.cpp), by David Weenink.
//!
//! A track of formants that belongs to one vowel moves slowly, so a polynomial of low order fits it. The stress of
//! the fit says how badly; the formant ceiling with the least stress is the best one.
use crate::{
    formant::{Formant, FormantFrame},
    track::Accumulator,
    Error, Result, Sampled,
};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

/// How much each point counts in the fit. The bandwidth is taken as the uncertainty of the frequency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Weighing {
    /// All the same. "Equal" in Praat's FormantModeler is not this but `QFactor`; in its DataModeler it is this.
    Equal,
    #[default]
    OneOverBandwidth,
    OneOverSqrtBandwidth,
    /// Frequency / bandwidth.
    QFactor,
}

/// The value of one formant in one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub time: f64,
    pub frequency: f64,
    pub bandwidth: f64,
    /// Others do not take part. Frames without this formant are not valid.
    pub valid: bool,
}

/// A coefficient of the curve: element `k` belongs to the Legendre polynomial of order `k` over the time range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parameter {
    pub value: f64,
    /// `fit` leaves the value of a parameter that is not free as it is.
    pub free: bool,
}

impl Parameter {
    const UNKNOWN: Parameter = Parameter {
        value: 0.0,
        free: true,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChiSquared {
    pub value: f64,
    /// Of a larger value if the curve is right and the bandwidths are standard deviations.
    pub probability: Option<f64>,
    pub degrees_of_freedom: f64,
}

impl ChiSquared {
    fn new(value: f64, degrees_of_freedom: f64) -> Self {
        ChiSquared {
            value,
            probability: chi_square_q(value, degrees_of_freedom),
            degrees_of_freedom,
        }
    }
}

/// One formant track with the curve through it.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackModel {
    pub points: Vec<Point>,
    pub weighing: Weighing,
    /// Singular values smaller than this times the largest do not take part; 0 = as many times the rounding
    /// error as there are points.
    pub tolerance: f64,
    from: f64,
    to: f64,
    parameters: Vec<Parameter>,
    /// Square, `parameters.len()` rows.
    covariances: Vec<f64>,
}

/// More makes no sense, and would take very long.
const MAX_PARAMETERS: usize = 100;

impl TrackModel {
    fn new(from: f64, to: f64, parameters: usize) -> Self {
        TrackModel {
            points: Vec::new(),
            weighing: Weighing::default(),
            tolerance: 1e-5,
            from,
            to,
            parameters: vec![Parameter::UNKNOWN; parameters],
            covariances: vec![0.0; parameters * parameters],
        }
    }

    pub fn parameters(&self) -> &[Parameter] {
        &self.parameters
    }

    /// The fit is not made again before the next `fit`.
    pub fn parameters_mut(&mut self) -> &mut [Parameter] {
        &mut self.parameters
    }

    fn valid(&self) -> impl Iterator<Item = &Point> {
        self.points.iter().filter(|p| p.valid)
    }

    fn free_parameters(&self) -> usize {
        self.parameters.iter().filter(|p| p.free).count()
    }

    /// Can be negative: then the parameters could not be found, and are 0 or what they were.
    pub fn degrees_of_freedom(&self) -> f64 {
        self.valid().count() as f64 - self.free_parameters() as f64
    }

    /// The time range becomes -1 to 1.
    fn scaled(&self, time: f64) -> f64 {
        (2.0 * time - self.from - self.to) / (self.to - self.from)
    }

    fn evaluate(&self, time: f64, value: impl Fn(&Parameter) -> f64) -> f64 {
        let terms = legendre(self.scaled(time));
        let products = self.parameters.iter().zip(terms);
        products
            .map(|(p, term)| value(p) * term)
            .collect::<Accumulator>()
            .value()
    }

    /// `None` outside the time range.
    pub fn value_at(&self, time: f64) -> Option<f64> {
        let value = self.evaluate(time, |p| p.value);
        (self.from <= time && time <= self.to && value.is_finite()).then_some(value)
    }

    /// Weight without looking at the fit.
    fn weight(&self, point: &Point) -> f64 {
        let bandwidth = point.bandwidth;
        match self.weighing {
            Weighing::QFactor => point.frequency.abs() * (1.0 / bandwidth),
            Weighing::OneOverBandwidth if bandwidth > 0.0 => 1.0 / bandwidth,
            Weighing::OneOverSqrtBandwidth if bandwidth > 0.0 => 1.0 / bandwidth.sqrt(),
            _ => 1.0,
        }
    }

    /// With equal weights, the spread around the curve is the uncertainty of each point.
    fn weight_after_fit(&self) -> impl Fn(&Point) -> f64 + '_ {
        let mut equal = 1.0;
        if self.weighing == Weighing::Equal {
            let variance =
                self.residual_sum_of_squares().unwrap_or(0.0) / self.degrees_of_freedom();
            if self.degrees_of_freedom() > 0.0 && variance > 0.0 {
                equal = 1.0 / variance.sqrt();
            }
        }
        move |point| match self.weighing {
            Weighing::Equal => equal,
            _ => self.weight(point),
        }
    }

    /// Finds the free parameters, by least squares. Does nothing with fewer points than those.
    pub fn fit(&mut self) {
        self.fit_with(&mut LeastSquares::default());
    }

    fn fit_with(&mut self, work: &mut LeastSquares) {
        let (free, rows) = (self.free_parameters(), self.valid().count());
        if free == 0 || rows < free {
            return;
        }
        work.start(rows, free);
        let some_fixed = free < self.parameters.len();
        for (row, point) in self.valid().enumerate() {
            let weight = self.weight(point);
            let terms = legendre(self.scaled(point.time));
            let terms = self.parameters.iter().zip(terms).filter(|(p, _)| p.free);
            for (column, (_, term)) in terms.enumerate() {
                work.design[column * rows + row] = term * weight;
            }
            let fixed = match some_fixed {
                true => self.evaluate(point.time, |p| if p.free { 0.0 } else { p.value }),
                false => 0.0,
            };
            work.wanted.push((point.frequency - fixed) * weight);
        }
        let tolerance = match self.tolerance {
            t if t > 0.0 => t,
            _ => self.points.len() as f64 * f64::EPSILON,
        };
        work.solve(tolerance);

        let n = self.parameters.len();
        self.covariances.fill(0.0);
        let free_places = |parameters: &[Parameter], i: usize| {
            let before = parameters[..i].iter().filter(|p| p.free).count();
            parameters[i].free.then_some(before)
        };
        for i in 0..n {
            let Some(row) = free_places(&self.parameters, i) else {
                continue;
            };
            self.parameters[i].value = work.solution[row];
            for j in 0..n {
                if let Some(column) = free_places(&self.parameters, j) {
                    self.covariances[i * n + j] = work.covariances[row * free + column];
                }
            }
        }
    }

    /// Between parameters `i` and `j`, from the last fit. 0 for one that was not free.
    pub fn covariance(&self, i: usize, j: usize) -> Option<f64> {
        let n = self.parameters.len();
        (i < n && j < n).then(|| self.covariances[i * n + j])
    }

    /// Of parameter `i`.
    pub fn standard_deviation(&self, i: usize) -> Option<f64> {
        self.covariance(i, i).map(f64::sqrt)
    }

    /// Sum of the variances of the free parameters.
    pub fn variance(&self) -> f64 {
        let n = self.parameters.len();
        let free = (0..n).filter(|&i| self.parameters[i].free);
        free.map(|i| self.covariances[i * n + i]).sum()
    }

    /// Fixes at 0 the parameters that are less than so many standard deviations from it. The others keep the
    /// values that they have.
    pub fn zero_uncertain(&mut self, deviations: f64) {
        for i in 0..self.parameters.len() {
            let limit = deviations * self.standard_deviation(i).unwrap_or(f64::NAN);
            let parameter = &mut self.parameters[i];
            if parameter.free && (parameter.value - limit) * (parameter.value + limit) < 0.0 {
                *parameter = Parameter {
                    value: 0.0,
                    free: false,
                };
            }
        }
    }

    /// Distance of each point from the curve, in units of its uncertainty.
    pub fn z_scores(&self) -> Vec<Option<f64>> {
        let weight = self.weight_after_fit();
        let score = |p: &Point| {
            let score = (p.frequency - self.evaluate(p.time, |p| p.value)) * weight(p);
            (p.valid && score.is_finite()).then_some(score)
        };
        self.points.iter().map(score).collect()
    }

    pub fn chi_squared(&self) -> ChiSquared {
        ChiSquared::new(self.sum_of_squared_scores(), self.degrees_of_freedom())
    }

    fn sum_of_squared_scores(&self) -> f64 {
        let weight = self.weight_after_fit();
        let scores = self.valid().map(|p| {
            let score = (p.frequency - self.evaluate(p.time, |p| p.value)) * weight(p);
            score * score
        });
        scores.filter(|s| s.is_finite()).sum()
    }

    /// Hz². `None` without valid points.
    pub fn residual_sum_of_squares(&self) -> Option<f64> {
        let mut sum = Accumulator::default();
        for p in self.valid() {
            let difference = p.frequency - self.evaluate(p.time, |p| p.value);
            sum.add(difference * difference);
        }
        self.valid().next().map(|_| sum.value())
    }

    /// Weighted sums of squares: what the curve explains, and all.
    fn sums_of_squares(&self) -> (f64, f64) {
        let (mut values, mut weights) = (0.0, 0.0);
        for p in self.valid() {
            values += p.frequency * self.weight(p);
            weights += self.weight(p);
        }
        let mean = values / weights;
        let weight = self.weight_after_fit();
        let (mut total, mut rest) = (Accumulator::default(), Accumulator::default());
        for p in self.valid() {
            let from_mean = (p.frequency - mean) * weight(p);
            total.add(from_mean * from_mean);
            let from_curve = (self.evaluate(p.time, |p| p.value) - p.frequency) * weight(p);
            rest.add(from_curve * from_curve);
        }
        (total.value() - rest.value(), total.value())
    }

    /// Hz, of the points themselves. `None` with fewer than two.
    pub fn standard_deviation_of_points(&self) -> Option<f64> {
        let n = self.valid().count() as f64;
        let sum: Accumulator = self.valid().map(|p| p.frequency).collect();
        let mean = sum.value() / n;
        let squares = self.valid().map(|p| (p.frequency - mean).powi(2));
        let squares: Accumulator = squares.collect();
        (n > 1.0).then(|| (squares.value() / (n - 1.0)).sqrt())
    }
}

/// Expected regions for the first three formants, in Hz.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Constraints {
    pub minimum_f1: f64,
    pub maximum_f1: f64,
    pub minimum_f2: f64,
    pub maximum_f2: f64,
    pub minimum_f3: f64,
}

/// Those of Praat's "To Formant (interval, constrained)".
impl Default for Constraints {
    fn default() -> Self {
        Constraints {
            minimum_f1: 100.0,
            maximum_f1: 1200.0,
            minimum_f2: 0.0,
            maximum_f2: 5000.0,
            minimum_f3: 1000.0,
        }
    }
}

/// Curves through the tracks of the first formants in a time range. Formant numbers count from 1; ranges of them
/// are cut off at the last track.
#[derive(Debug, Clone, PartialEq)]
pub struct FormantModeler {
    /// F1, F2, ...
    pub tracks: Vec<TrackModel>,
}

/// All tracks.
pub const ALL: RangeInclusive<usize> = 1..=usize::MAX;

impl FormantModeler {
    /// `parameters`: for each track how many, which is one more than the order of the polynomial.
    /// `from >= to` means the whole recording.
    pub fn new(
        formant: &Formant,
        from: f64,
        to: f64,
        parameters: &[usize],
    ) -> Result<FormantModeler> {
        let mut modeler = Modeler::new(parameters)?;
        modeler.fit(&formant.axis, 0, &formant.frames, from, to)?;
        Ok(modeler.model)
    }

    pub fn fit(&mut self) {
        let mut work = LeastSquares::default();
        for track in &mut self.tracks {
            track.fit_with(&mut work);
        }
    }

    pub fn zero_uncertain(&mut self, deviations: f64) {
        for track in &mut self.tracks {
            track.zero_uncertain(deviations);
        }
    }

    fn range(&self, formants: RangeInclusive<usize>) -> &[TrackModel] {
        let end = (*formants.end()).min(self.tracks.len());
        let start = formants.start().saturating_sub(1);
        self.tracks.get(start..end).unwrap_or_default()
    }

    /// The mean of the values of the tracks, weighted by their degrees of freedom. `None` if there are none of these.
    pub fn chi_squared(&self, formants: RangeInclusive<usize>) -> Option<ChiSquared> {
        let (value, degrees_of_freedom) = self.mean_chi(formants);
        let chi = || ChiSquared::new(value, degrees_of_freedom);
        value.is_finite().then(chi)
    }

    /// With the sum of the degrees of freedom.
    fn mean_chi(&self, formants: RangeInclusive<usize>) -> (f64, f64) {
        let (mut sum, mut total) = (0.0, 0.0);
        for track in self.range(formants) {
            let degrees_of_freedom = track.degrees_of_freedom();
            sum += degrees_of_freedom * track.sum_of_squared_scores();
            total += degrees_of_freedom;
        }
        (sum / total, total)
    }

    /// How badly the curves fit, together with how uncertain their parameters are; lower is better. `power` is the
    /// weight of the latter. `None` if there are too few points.
    pub fn stress(&self, formants: RangeInclusive<usize>, power: f64) -> Option<f64> {
        let tracks = self.range(formants.clone());
        let free: usize = tracks.iter().map(TrackModel::free_parameters).sum();
        let variance: f64 = tracks.iter().map(TrackModel::variance).sum();
        let (chi, degrees_of_freedom) = self.mean_chi(formants);
        if free == 0 || degrees_of_freedom < 0.0 {
            return None;
        }
        let stress = (variance / free as f64).powf(power) * (chi / degrees_of_freedom);
        Some(stress.sqrt()).filter(|s| s.is_finite())
    }

    /// Part of the variance of the points that the curves explain (R²).
    pub fn coefficient_of_determination(&self, formants: RangeInclusive<usize>) -> f64 {
        let (mut explained, mut total) = (0.0, 0.0);
        for track in self.range(formants) {
            let sums = track.sums_of_squares();
            explained += sums.0;
            total += sums.1;
        }
        if total > 0.0 {
            explained / total
        } else {
            1.0
        }
    }

    /// Mean of |Fa - Fb| over the frames, of the points or of the curves.
    pub fn distance_between(&self, a: usize, b: usize, modelled: bool) -> Option<f64> {
        if a == b {
            return Some(0.0);
        }
        let track = |n: usize| self.tracks.get(n.checked_sub(1)?);
        let (a, b) = (track(a)?, track(b)?);
        let (mut sum, mut n) = (0.0, 0);
        for (p, q) in a.points.iter().zip(&b.points) {
            if modelled {
                sum += (a.evaluate(p.time, |p| p.value) - b.evaluate(q.time, |p| p.value)).abs();
                n += 1;
            } else if p.valid && q.valid {
                sum += (p.frequency - q.frequency).abs();
                n += 1;
            }
        }
        (n > 0).then(|| sum / n as f64)
    }

    /// 1 if the mean frequencies of the first three formants are as expected, more if not. `None` with fewer tracks.
    pub fn constraints_factor(&self, expected: &Constraints) -> Option<f64> {
        let mean = |n: usize| Some(self.tracks.get(n - 1)?.parameters.first()?.value);
        // Written so that a mean exactly at the limit counts as outside, as in Praat; it makes no difference.
        let below = |f: f64, limit: f64| {
            if f > limit {
                1.0
            } else {
                (limit - f + 1.0).sqrt()
            }
        };
        let above = |f: f64, limit: f64| {
            if f < limit {
                1.0
            } else {
                (f - limit + 1.0).sqrt()
            }
        };
        let (f1, f2, f3) = (mean(1)?, mean(2)?, mean(3)?);
        Some(
            below(f1, expected.minimum_f1)
                * above(f1, expected.maximum_f1)
                * below(f2, expected.minimum_f2)
                * above(f2, expected.maximum_f2)
                * below(f3, expected.minimum_f3),
        )
    }

    /// Where F1, F2 and F3 are all more than so many deviations above their curves, F1 was probably missed:
    /// what was called F1 becomes F2, and F2 becomes F3. Then fits again.
    pub fn without_outliers(&self, deviations: f64) -> Result<FormantModeler> {
        let mut result = self.clone();
        let [f1, f2, f3, ..] = &mut result.tracks[..] else {
            return Err(Error::Setting(
                "At least three formants are needed to find outliers.".into(),
            ));
        };
        let scores = [&*f1, f2, f3].map(TrackModel::z_scores);
        for i in 0..f1.points.len() {
            let outlier = |scores: &Vec<Option<f64>>| {
                let score = scores.get(i).copied().flatten();
                score.is_some_and(|score| score > deviations)
            };
            if scores.iter().all(outlier) {
                // The bandwidths stay, as in Praat.
                (f2.points[i].frequency, f3.points[i].frequency) =
                    (f1.points[i].frequency, f2.points[i].frequency);
                f1.points[i].valid = false;
            }
        }
        result.fit();
        Ok(result)
    }
}

/// Makes models of many ranges with the same memory.
pub(crate) struct Modeler {
    pub model: FormantModeler,
    work: LeastSquares,
}

impl Modeler {
    pub fn new(parameters: &[usize]) -> Result<Self> {
        if parameters.is_empty() || parameters.iter().any(|p| !(1..=MAX_PARAMETERS).contains(p)) {
            return Err(Error::Setting(format!(
                "The number of coefficients of each formant track should be from 1 to {MAX_PARAMETERS}."
            )));
        }
        let tracks = parameters.iter().map(|&n| TrackModel::new(0.0, 0.0, n));
        Ok(Modeler {
            model: FormantModeler {
                tracks: tracks.collect(),
            },
            work: LeastSquares::default(),
        })
    }

    /// As `FormantModeler::new`, from frames of which the first is number `first` on the axis. Frames that are not
    /// there count as frames without formants.
    pub fn fit(
        &mut self,
        axis: &Sampled,
        first: usize,
        frames: &[FormantFrame],
        from: f64,
        to: f64,
    ) -> Result<&mut FormantModeler> {
        let formants = |i: usize| Some(&frames.get(i.checked_sub(first)?)?.formants);
        let (from, to) = if from < to {
            (from, to)
        } else {
            (axis.xmin, axis.xmax)
        };
        let frames = axis.window(from, to);
        if frames.is_empty() {
            return Err(Error::Analysis(
                "There are no formant frames in the selection.".into(),
            ));
        }
        for (n, track) in self.model.tracks.iter_mut().enumerate() {
            (track.from, track.to) = (from, to);
            track.points.clear();
            track.points.extend(frames.clone().map(|i| {
                let point = formants(i).and_then(|f| f.get(n));
                Point {
                    time: axis.x(i),
                    frequency: point.map_or(0.0, |p| p.frequency),
                    bandwidth: point.map_or(0.0, |p| p.bandwidth),
                    valid: point.is_some_and(|p| p.frequency.is_finite()),
                }
            }));
            track.parameters.fill(Parameter::UNKNOWN);
            track.covariances.fill(0.0);
            track.fit_with(&mut self.work);
        }
        Ok(&mut self.model)
    }
}

/// The values of the Legendre polynomials at `x`, from order 0.
fn legendre(x: f64) -> impl Iterator<Item = f64> {
    let (mut previous, mut current, mut order) = (0.0, 1.0, 0.0);
    std::iter::repeat_with(move || {
        let value = current;
        order += 1.0;
        let next = ((2.0 * order - 1.0) * x * current - (order - 1.0) * previous) / order;
        (previous, current) = (current, next);
        value
    })
}

/// Linear least squares by singular value decomposition, with the memory for it.
#[derive(Default)]
pub(crate) struct LeastSquares {
    rows: usize,
    columns: usize,
    /// One column after the other.
    pub design: Vec<f64>,
    pub wanted: Vec<f64>,
    /// The right singular vectors, one after the other.
    v: Vec<f64>,
    pub solution: Vec<f64>,
    covariances: Vec<f64>,
}

impl LeastSquares {
    pub fn start(&mut self, rows: usize, columns: usize) {
        (self.rows, self.columns) = (rows, columns);
        for (matrix, size) in [
            (&mut self.design, rows * columns),
            (&mut self.v, columns * columns),
            (&mut self.solution, columns),
            (&mut self.covariances, columns * columns),
            (&mut self.wanted, 0),
        ] {
            matrix.clear();
            matrix.resize(size, 0.0);
        }
    }

    /// The solution, and the covariances for a standard deviation of 1 in each row. By Hestenes' method: the
    /// columns are rotated in pairs until all are at right angles. It is exact and quick for the few columns here.
    pub fn solve(&mut self, tolerance: f64) {
        let (rows, columns) = (self.rows, self.columns);
        for i in 0..columns {
            self.v[i * columns + i] = 1.0;
        }
        const MOST_SWEEPS: usize = 60;
        for _ in 0..MOST_SWEEPS {
            let mut done = true;
            for q in 1..columns {
                for p in 0..q {
                    let (a, b) = two(&mut self.design, rows, p, q);
                    let (aa, bb, ab) = (inner(a, a), inner(b, b), inner(a, b));
                    if ab.abs() <= f64::EPSILON * (aa * bb).sqrt() || !ab.is_finite() {
                        continue;
                    }
                    done = false;
                    let zeta = (bb - aa) / (2.0 * ab);
                    let t = zeta.signum() / (zeta.abs() + (1.0 + zeta * zeta).sqrt());
                    let c = 1.0 / (1.0 + t * t).sqrt();
                    rotate(a, b, c, c * t);
                    let (a, b) = two(&mut self.v, columns, p, q);
                    rotate(a, b, c, c * t);
                }
            }
            if done {
                break;
            }
        }

        // The columns are now the left singular vectors times the singular values.
        let square = |column: &[f64]| inner(column, column);
        let largest = self.design.chunks(rows).map(square).fold(0.0, f64::max);
        for (u, v) in self.design.chunks(rows).zip(self.v.chunks(columns)) {
            let square = square(u);
            if square <= 0.0 || square.sqrt() < largest.sqrt() * tolerance {
                continue;
            }
            let part = inner(u, &self.wanted) / square;
            for (i, vi) in v.iter().enumerate() {
                self.solution[i] += vi * part;
                for (j, vj) in v.iter().enumerate() {
                    self.covariances[i * columns + j] += vi * vj / square;
                }
            }
        }
    }
}

/// Columns `p < q` of a matrix with so many rows.
fn two(matrix: &mut [f64], rows: usize, p: usize, q: usize) -> (&mut [f64], &mut [f64]) {
    let (before, after) = matrix.split_at_mut(q * rows);
    (&mut before[p * rows..][..rows], &mut after[..rows])
}

fn inner(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn rotate(a: &mut [f64], b: &mut [f64], c: f64, s: f64) {
    for (a, b) in a.iter_mut().zip(b) {
        (*a, *b) = (c * *a - s * *b, s * *a + c * *b);
    }
}

/// Probability that a chi-squared variable is larger than `x`; the degrees of freedom are a whole number.
fn chi_square_q(x: f64, degrees_of_freedom: f64) -> Option<f64> {
    if !(x >= 0.0 && x.is_finite() && (1.0..1e9).contains(&degrees_of_freedom)) {
        return None;
    }
    // The regularised incomplete gamma function Q(a, y), as in Numerical Recipes, 6.2.
    let (a, y) = (0.5 * degrees_of_freedom, 0.5 * x);
    if y == 0.0 {
        return Some(1.0);
    }
    let front = (a * y.ln() - y - log_gamma(a)).exp();
    if y < a + 1.0 {
        let (mut term, mut sum, mut n) = (1.0 / a, 1.0 / a, a);
        while term > sum * 1e-17 {
            n += 1.0;
            term *= y / n;
            sum += term;
        }
        return Some(1.0 - front * sum);
    }
    const TINY: f64 = 1e-300;
    let mut b = y + 1.0 - a;
    let mut c = 1.0 / TINY;
    let mut d = 1.0 / b;
    let mut h = d;
    for i in 1..1_000_000 {
        let i = f64::from(i);
        let an = -i * (i - a);
        b += 2.0;
        let or_tiny = |x: f64| if x.abs() < TINY { TINY } else { x };
        d = 1.0 / or_tiny(an * d + b);
        c = or_tiny(b + an / c);
        h *= d * c;
        if (d * c - 1.0).abs() < 1e-16 {
            break;
        }
    }
    Some(front * h)
}

/// For `x > 0`: Stirling's series, after moving the argument to where it is precise.
fn log_gamma(x: f64) -> f64 {
    let (mut x, mut product) = (x, 1.0);
    while x < 20.0 {
        product *= x;
        x += 1.0;
    }
    let r = 1.0 / (x * x);
    let series =
        (1.0 / 12.0 - r * (1.0 / 360.0 - r * (1.0 / 1260.0 - r * (1.0 / 1680.0 - r / 1188.0)))) / x;
    (x - 0.5) * x.ln() - x + 0.5 * (2.0 * std::f64::consts::PI).ln() + series - product.ln()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probabilities_of_chi_squared() {
        let q = |x, n| chi_square_q(x, n).unwrap();
        // Two degrees of freedom: exp(-x/2). Tables for the others.
        for x in [1e-6, 0.3, 2.0, 5.0, 60.0] {
            assert!((q(x, 2.0) / (-0.5 * x).exp() - 1.0).abs() < 1e-13);
        }
        assert!((q(3.841458820694124, 1.0) - 0.05).abs() < 1e-14);
        assert!((q(18.307038053275146, 10.0) - 0.05).abs() < 1e-14);
        assert_eq!(chi_square_q(1.0, 0.0), None);
        assert_eq!(chi_square_q(f64::NAN, 3.0), None);
    }
}
