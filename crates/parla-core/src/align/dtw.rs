//! Dynamic time warping: which moment of one sound corresponds to which of another. dwtools/CCs_to_DTW.cpp,
//! dwtools/DTW.cpp and dwtools/Polygon_extensions.cpp, by David Weenink.
//!
//! Praat keeps two matrices of 8 bytes and one of 8 bytes for the directions, for every pair of frames. Here only the
//! last four columns are kept, and 2 bits for the direction. Pairs outside the allowed area are not computed at all.
use super::mfcc::{Mfcc, COEFFICIENTS};
use crate::{
    longdouble::LongSums, pairwise::two_sum, tier, tier::TierPoint, Error, Result, Sampled,
};
use std::ops::Range;

/// How strongly the speaking rate may differ locally: Praat's "slope" 1 to 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slope {
    Free,
    /// From 1/3 to 3.
    Third,
    /// From 1/2 to 2.
    Half,
    /// From 2/3 to 3/2.
    TwoThirds,
}

impl Slope {
    /// The steepest line.
    fn limit(self) -> Option<f64> {
        match self {
            Slope::Free => None,
            Slope::Third => Some(3.0),
            Slope::Half => Some(2.0),
            Slope::TwoThirds => Some(1.5),
        }
    }
}

/// A frame of either sound, counted from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pair {
    pub x: usize,
    pub y: usize,
}

/// The best path between two sounds, x and y, each with its own time.
#[derive(Debug, Clone, PartialEq)]
pub struct Warp {
    pub x: Sampled,
    pub y: Sampled,
    pub path: Vec<Pair>,
    /// Mean distance along the path.
    pub distance: f64,
    y_from_x: Vec<TierPoint>,
    x_from_y: Vec<TierPoint>,
}

/// The step that leads to a pair of frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Step {
    /// No path leads here. Praat takes such a pair as a possible start.
    None = 0,
    X = 1,
    Y = 2,
    Both = 3,
    /// In the first column or row.
    Start = 4,
    Outside = 5,
}

impl Step {
    fn is_reachable(self) -> bool {
        self != Step::Outside
    }
}

/// Between two frames.
pub fn distance(y: &Mfcc, x: &Mfcc, pair: Pair) -> Option<f64> {
    if pair.x >= x.frames.len() || pair.y >= y.frames.len() {
        return None;
    }
    let mut distance = [0.0];
    Distances::new(y, x).column(pair.x, pair.y..pair.y + 1, &mut distance);
    Some(distance[0])
}

/// More would take 1 GB for the directions alone.
const MOST_PAIRS: f64 = (1u64 << 32) as f64;

/// `y` is the recording and `x` the reference: `Sounds_to_DTW` without a band.
pub fn warp(y: &Mfcc, x: &Mfcc, slope: Slope) -> Result<Warp> {
    let (nx, ny) = (x.axis.nx, y.axis.nx);
    let first_reachable = match slope.limit() {
        Some(limit) => limit.floor() as usize + 1,
        None => nx.min(ny) / 10,
    };
    if nx == 0 || ny == 0 {
        return Err(Error::Analysis("There is no sound to align.".into()));
    }
    let area = Area::new(&x.axis, &y.axis, allowed_slope(&x.axis, &y.axis, slope));
    let bands: Vec<Range<usize>> = (0..nx).map(|ix| area.reachable(ix)).collect();
    let pairs: f64 = bands.iter().map(|b| b.len() as f64).sum();
    if pairs > MOST_PAIRS {
        return Err(Error::Analysis(format!(
            "A recording of {:.0} s is too long to align it with its text in one piece. Divide it into intervals first.",
            y.axis.xmax - y.axis.xmin
        )));
    }

    let mut steps = Steps::new(&bands)?;
    let distances = Distances::new(y, x);
    let mut columns: [Column; 4] = std::array::from_fn(|_| Column::new(ny));

    // The first column and row: a path may start in the first few frames of either. If there are fewer frames than that,
    // Praat goes on outside its matrix, which can end it; what it has inside is the same.
    let mut corner = vec![0.0; first_reachable.clamp(1, ny)];
    distances.column(0, 0..corner.len(), &mut corner);
    let column = &mut columns[0];
    distances.column(0, bands[0].clone(), &mut column.distance[bands[0].clone()]);
    column.total.copy_from_slice(&column.distance);
    column.total[0] = corner[0];
    column.step.fill(Step::Outside);
    let start = |step: Step| match slope {
        Slope::Free => Step::Start,
        _ => step,
    };
    let mut total = corner[0];
    for (iy, distance) in corner.iter().enumerate().skip(1) {
        total += distance;
        if bands[0].contains(&iy) {
            column.step[iy] = start(Step::Y);
            if slope != Slope::Free {
                column.total[iy] = total;
            }
        }
    }
    let mut total_in_row = corner[0];

    for (ix, band) in bands.iter().enumerate().skip(1) {
        columns.rotate_right(1);
        let [column, before @ ..] = &mut columns;
        distances.column(ix, band.clone(), &mut column.distance[band.clone()]);
        column.step.fill(Step::Outside);
        column.step[band.clone()].fill(Step::None);
        column.total[band.clone()].copy_from_slice(&column.distance[band.clone()]);
        if band.contains(&0) {
            column.step[0] = Step::Outside;
        }
        if ix < first_reachable {
            let mut first = [0.0];
            distances.column(ix, 0..1, &mut first);
            total_in_row += first[0];
            column.total[0] = first[0];
            if band.contains(&0) {
                column.step[0] = start(Step::X);
                if slope != Slope::Free {
                    column.total[0] = total_in_row;
                }
            }
        }
        let rows = band.start.max(1)..band.end;
        match slope {
            Slope::Free => column.fill::<0>(rows, before),
            Slope::Third => column.fill::<1>(rows, before),
            Slope::Half => column.fill::<2>(rows, before),
            Slope::TwoThirds => column.fill::<3>(rows, before),
        }
        steps.set(ix, &column.step[band.clone()]);
    }

    // The best end is in the last column. If its last frame lies outside the area, Praat has the distance there.
    let last = &mut columns[0];
    let top = ny - 1;
    if !bands[nx - 1].contains(&top) {
        distances.column(nx - 1, top..ny, &mut last.total[top..]);
    }
    let mut iy = top;
    let mut least = last.total[top];
    for i in (0..top).rev() {
        if !last.step[i].is_reachable() {
            break;
        }
        if last.total[i] < least {
            least = last.total[i];
            iy = i;
        }
    }

    let first_steps = |pair: Pair| -> Step {
        // The first row and column have steps that do not fit in 2 bits.
        let edge = pair.x.max(pair.y);
        if !bands[pair.x].contains(&pair.y) || edge == 0 || edge >= first_reachable {
            Step::Outside
        } else if pair.x == 0 {
            start(Step::Y)
        } else {
            start(Step::X)
        }
    };
    let longest = nx + ny - 1;
    let mut pair = Pair { x: nx - 1, y: iy };
    let mut path = vec![pair];
    while pair.x > 0 {
        let step = if pair.y == 0 {
            first_steps(pair)
        } else {
            steps.get(pair)
        };
        if step == Step::Start {
            break;
        }
        let down = matches!(step, Step::Y | Step::Both);
        if path.len() >= longest || (down && pair.y == 0) {
            break;
        }
        pair.x -= matches!(step, Step::X | Step::Both) as usize;
        pair.y -= down as usize;
        path.push(pair);
    }
    path.reverse();

    let mut warp = Warp {
        x: x.axis,
        y: y.axis,
        path,
        distance: least / (nx + ny) as f64,
        y_from_x: Vec::new(),
        x_from_y: Vec::new(),
    };
    for (x, y) in warp.corners()? {
        tier::add_point(&mut warp.y_from_x, x, y);
        tier::add_point(&mut warp.x_from_y, y, x);
    }
    Ok(warp)
}

/// Coefficients of all frames of `y`, one coefficient after the other, for computing distances side by side.
struct Distances<'a> {
    y: Vec<Vec<f64>>,
    x: &'a Mfcc,
    /// See `sum_of_squares`.
    unit: f64,
}

/// Distances that are computed side by side.
const LANES: usize = 4;

impl<'a> Distances<'a> {
    fn new(y: &Mfcc, x: &'a Mfcc) -> Self {
        let all = y.frames.iter().chain(&x.frames).flatten();
        let largest = all.fold(0.0, |m: f64, c| m.max(c.abs()));
        let most = COEFFICIENTS as f64 * 4.0 * largest * largest;
        Distances {
            y: (0..COEFFICIENTS)
                .map(|k| y.frames.iter().map(|frame| frame[k]).collect())
                .collect(),
            x,
            // More than 2^-52 of the largest sum possible; a power of two.
            unit: f64::from_bits(most.to_bits() & (0x7ff << 52)) / (1u64 << 51) as f64,
        }
    }

    /// Between frame `ix` and the frames `rows`, with Praat's bits.
    fn column(&self, ix: usize, rows: Range<usize>, to: &mut [f64]) {
        let x = &self.x.frames[ix];
        let y: [&[f64]; COEFFICIENTS] = std::array::from_fn(|k| &self.y[k][rows.clone()]);
        for (block, to) in to[..rows.len()].chunks_mut(LANES).enumerate() {
            let first = block * LANES;
            let differences = |k: usize| {
                let y: [f64; LANES] = match y[k][first..].first_chunk() {
                    Some(y) => *y,
                    None => std::array::from_fn(|l| y[k].get(first + l).copied().unwrap_or(x[k])),
                };
                y.map(|y| y - x[k])
            };
            let distances = self.sum_of_squares(differences).map(f64::sqrt);
            to.copy_from_slice(&distances[..to.len()]);
        }
    }

    /// As a sum in 80 bits, rounded to `f64` at the end.
    ///
    /// That sum differs from the exact one by at most 2^-60 of it, so nearly always the exact one tells what it is
    /// rounded to. It is computed in two parts: of every square a multiple of `unit`, which add up exactly, and what is
    /// left, which is so small that its rounding errors do not matter.
    #[inline(always)]
    fn sum_of_squares(&self, differences: impl Fn(usize) -> [f64; LANES]) -> [f64; LANES] {
        let rounder = 1.5 * (1u64 << 52) as f64 * self.unit;
        let (mut high, mut low) = ([0.0; LANES], [0.0; LANES]);
        for k in 0..COEFFICIENTS {
            let d = differences(k);
            for l in 0..LANES {
                let square = d[l] * d[l];
                let multiple = (square + rounder) - rounder;
                high[l] += multiple;
                low[l] += square - multiple;
            }
        }
        let mut sums = [0.0; LANES];
        let mut certain = true;
        for l in 0..LANES {
            let (sum, rest) = two_sum(high[l], low[l]);
            let power = f64::from_bits(sum.to_bits() & (0x7ff << 52));
            // Half the last digit; below a power of two, the digits are smaller.
            let half = power * (0.5 * f64::EPSILON);
            let error = sum * (1.0 / (1u64 << 60) as f64) + self.unit * (1.0 / (1u64 << 46) as f64);
            certain &= (half - rest.abs() > error) & (sum != power) | (sum == 0.0);
            sums[l] = sum;
        }
        if certain {
            return sums;
        }
        let mut sums = LongSums::<LANES>::new();
        for k in 0..COEFFICIENTS {
            sums.add(differences(k).map(|d| d * d));
        }
        sums.values()
    }
}

/// What is known of the pairs of one frame of `x` with all frames of `y`.
struct Column {
    distance: Vec<f64>,
    /// Along the best path to each pair.
    total: Vec<f64>,
    step: Vec<Step>,
}

impl Column {
    fn new(ny: usize) -> Self {
        Column {
            distance: vec![0.0; ny],
            total: vec![0.0; ny],
            step: vec![Step::Outside; ny],
        }
    }

    /// The forward pass of `DTW_Polygon_findPathInside`; the columns `before` are the latest first.
    /// `SLOPE` counts the kinds of [`Slope`].
    #[inline(never)]
    fn fill<const SLOPE: usize>(&mut self, rows: Range<usize>, before: &[Column; 3]) {
        let [b1, b2, b3] = before;
        let (z, z1, z2) = (&self.distance[..], &b1.distance[..], &b2.distance[..]);
        let (d1, d2, d3) = (&b1.total[..], &b2.total[..], &b3.total[..]);
        let (s1, s2, s3) = (&b1.step[..], &b2.step[..], &b3.step[..]);
        let (total, step) = (&mut self.total[..], &mut self.step[..]);
        for i in rows {
            let here = z[i];
            let (mut least, mut best) = if s1[i - 1].is_reachable() {
                (d1[i - 1] + 2.0 * here, Step::Both)
            } else if s1[i].is_reachable() {
                (d1[i] + here, Step::X)
            } else if step[i - 1].is_reachable() {
                (total[i - 1] + here, Step::Y)
            } else {
                continue;
            };
            let mut consider = |allowed: bool, sum: f64, step: Step| {
                if allowed && sum < least {
                    least = sum;
                    best = step;
                }
            };
            // A step in the direction of x after others that end with a diagonal one, and the same for y.
            match SLOPE {
                0 => {
                    consider(s1[i].is_reachable(), d1[i] + here, Step::X);
                    consider(step[i - 1].is_reachable(), total[i - 1] + here, Step::Y);
                }
                1 => {
                    consider(
                        s1[i] == Step::X && s2[i] == Step::Both && s3[i - 1].is_reachable(),
                        d3[i - 1] + 2.0 * z2[i] + z1[i] + here,
                        Step::X,
                    );
                    consider(
                        s1[i] == Step::Both && s2[i - 1].is_reachable(),
                        d2[i - 1] + 2.0 * z1[i] + here,
                        Step::X,
                    );
                    if i >= 2 {
                        consider(
                            step[i - 1] == Step::Both && s1[i - 2].is_reachable(),
                            d1[i - 2] + 2.0 * z[i - 1] + here,
                            Step::Y,
                        );
                    }
                    if i >= 3 {
                        consider(
                            step[i - 1] == Step::Y
                                && step[i - 2] == Step::Both
                                && s1[i - 3].is_reachable(),
                            d1[i - 3] + 2.0 * z[i - 2] + z[i - 1] + here,
                            Step::Y,
                        );
                    }
                }
                2 => {
                    consider(
                        s1[i] == Step::Both && s2[i - 1].is_reachable(),
                        d2[i - 1] + 2.0 * z1[i] + here,
                        Step::X,
                    );
                    if i >= 2 {
                        consider(
                            step[i - 1] == Step::Both && s1[i - 2].is_reachable(),
                            d1[i - 2] + 2.0 * z[i - 1] + here,
                            Step::Y,
                        );
                    }
                }
                _ => {
                    if i >= 2 {
                        consider(
                            s1[i] == Step::Both
                                && s2[i - 1] == Step::Both
                                && s3[i - 2].is_reachable(),
                            d3[i - 2] + 2.0 * z2[i - 1] + 2.0 * z1[i] + here,
                            Step::X,
                        );
                    }
                    if i >= 3 {
                        consider(
                            step[i - 1] == Step::Both
                                && s1[i - 2] == Step::Both
                                && s2[i - 3].is_reachable(),
                            d2[i - 3] + 2.0 * z1[i - 2] + 2.0 * z[i - 1] + here,
                            Step::Y,
                        );
                    }
                }
            }
            total[i] = least;
            step[i] = best;
        }
    }
}

/// The steps to all pairs, 2 bits each, column by column.
struct Steps {
    /// Of each column, the first row and the place of its first byte.
    columns: Vec<(usize, usize)>,
    bytes: Vec<u8>,
}

impl Steps {
    fn new(bands: &[Range<usize>]) -> Result<Self> {
        let mut columns = Vec::with_capacity(bands.len());
        let mut size = 0;
        for band in bands {
            columns.push((band.start, size));
            size += band.len().div_ceil(4);
        }
        let mut bytes = crate::long_fft::reserve(size)?;
        bytes.resize(size, 0);
        Ok(Steps { columns, bytes })
    }

    fn set(&mut self, column: usize, steps: &[Step]) {
        let (_, place) = self.columns[column];
        for (byte, steps) in self.bytes[place..].iter_mut().zip(steps.chunks(4)) {
            let bits = steps.iter().enumerate();
            *byte = bits.fold(0, |byte, (i, &step)| byte | (step as u8 & 3) << (2 * i));
        }
    }

    /// Of a pair in the area, but not in the first row or column.
    fn get(&self, pair: Pair) -> Step {
        let (first, place) = self.columns[pair.x];
        let Some(i) = pair.y.checked_sub(first) else {
            return Step::Outside;
        };
        let byte = self.bytes.get(place + i / 4).copied().unwrap_or(0);
        match byte >> (2 * (i % 4)) & 3 {
            1 => Step::X,
            2 => Step::Y,
            3 => Step::Both,
            _ => Step::None,
        }
    }
}

/// `DTW_checkSlopeConstraints`: for the area, no limit if the lengths of the sounds differ too much for it.
fn allowed_slope(x: &Sampled, y: &Sampled, slope: Slope) -> Slope {
    let ratio = (y.xmax - y.xmin) / (x.xmax - x.xmin);
    let ratio = if ratio < 1.0 { 1.0 / ratio } else { ratio };
    match slope.limit() {
        Some(limit) if ratio <= limit => slope,
        _ => Slope::Free,
    }
}

/// The pairs that a path may contain: a parallelogram from the start to the end of both sounds, or everything.
struct Area {
    x: Sampled,
    y: Sampled,
    corners: [(f64, f64); 4],
}

impl Area {
    /// `DTW_to_Polygon` without a band.
    fn new(x: &Sampled, y: &Sampled, slope: Slope) -> Self {
        let (start, end) = ((x.xmin, y.xmin), (x.xmax, y.xmax));
        // Where a line of slope `a` from the start meets one of slope 1 / a from the end.
        let meeting = |a: f64| {
            let px = (end.1 - start.1 + a * start.0 - end.0 / a) / (a - 1.0 / a);
            let py = a * px + start.1 - a * start.0;
            let within = |v: f64, (from, to): (f64, f64)| {
                let v = if v < from { from } else { v };
                if v > to {
                    to
                } else {
                    v
                }
            };
            (within(px, (start.0, end.0)), within(py, (start.1, end.1)))
        };
        let corners = match slope.limit() {
            Some(limit) => [start, meeting(limit), end, meeting(1.0 / limit)],
            None => [start, (start.0, end.1), end, (end.0, start.1)],
        };
        Area {
            x: *x,
            y: *y,
            corners,
        }
    }

    /// The rows of column `ix` that are inside: `DTW_Polygon_setUnreachableParts`. It starts at the diagonal, goes up
    /// until it is outside, and down; near the diagonal it does not look.
    fn reachable(&self, ix: usize) -> Range<usize> {
        let (x, y) = (&self.x, &self.y);
        let ny = y.nx as i64;
        let slope = (y.xmax - y.xmin) / (x.xmax - x.xmin);
        let time = x.x(ix);
        let outside = |row: i64| self.is_outside(time, y.x((row - 1) as usize));
        // Rows are counted from 1 here.
        let diagonal = (slope * (ix + 1) as f64 * (x.dx / y.dx)).floor() as i64;
        let first_outside = |from: i64, to: i64, sign: i64| {
            // The area is convex, so from an inner row on, there is one border: bisect.
            let count = (to - from) * sign + 1;
            if count <= 0 || outside(from) {
                return from;
            }
            let (mut inner, mut outer) = (0, count);
            while inner + 1 < outer {
                let middle = (inner + outer) / 2;
                if outside(from + sign * middle) {
                    outer = middle;
                } else {
                    inner = middle;
                }
            }
            from + sign * outer
        };
        let end = if diagonal + 2 <= ny {
            first_outside(diagonal + 2, ny, 1) - 1
        } else {
            ny
        };
        let below = diagonal.min(ny) - 1;
        let start = if ix > 0 && below >= 1 {
            first_outside(below, 1, -1) + 1
        } else {
            1
        };
        let end = end.clamp(0, ny) as usize;
        (start.clamp(1, ny + 1) as usize - 1).min(end)..end
    }

    /// `Polygon_getLocationOfPoint`: neither inside nor on the edge.
    fn is_outside(&self, x0: f64, y0: f64) -> bool {
        let near = self.x.dx / 100.0;
        if self.corners[0] == (x0, y0) {
            return false;
        }
        let mut windings = 0;
        for (i, &(x1, y1)) in self.corners.iter().enumerate() {
            let (x2, y2) = self.corners[(i + 1) % self.corners.len()];
            if y2 == y0 && (x2 == x0 || (y1 == y0 && (x2 > x0) == (x1 < x0))) {
                return false;
            }
            if (y1 < y0) == (y2 < y0) {
                continue;
            }
            let up = if y2 > y1 { 1 } else { -1 };
            if x1 >= x0 && x2 > x0 {
                windings += up;
            } else if x1 >= x0 || x2 > x0 {
                let area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
                if area.abs() <= near {
                    return false;
                }
                if (area > 0.0) == (y2 > y1) {
                    windings += up;
                }
            }
        }
        windings % 2 == 0
    }
}

impl Warp {
    /// `DTW_getYTimeFromXTime`; outside the sound, the time itself.
    pub fn y_at(&self, x: f64) -> f64 {
        if x > self.x.xmin && x < self.x.xmax {
            tier::value_at(&self.y_from_x, x).unwrap_or(x)
        } else {
            x
        }
    }

    /// `DTW_getXTimeFromYTime`.
    pub fn x_at(&self, y: f64) -> f64 {
        if y > self.y.xmin && y < self.y.xmax {
            tier::value_at(&self.x_from_y, y).unwrap_or(y)
        } else {
            y
        }
    }

    /// The path as a broken line through both times: `DTW_Path_recode`. A level or steep part of the path runs
    /// from the lower left corner of its first pair of frames to the upper right corner of its last; where two such
    /// parts share a pair, the lines meet in it.
    fn corners(&self) -> Result<Vec<(f64, f64)>> {
        let (dx, dy) = (self.x.dx, self.y.dx);
        let edge = |axis: &Sampled, i: f64| axis.x1 + (i - 0.5) * axis.dx;
        let mut points = vec![(self.x.xmin, self.y.xmin)];
        let Some(&first) = self.path.first() else {
            return Ok(points);
        };
        points.push((edge(&self.x, first.x as f64), edge(&self.y, first.y as f64)));
        // The place of the last corner in `points`; the count of pairs in the current level and steep parts, as in Praat, which
        // starts them with the numbers of the first pair; and of diagonal steps.
        let mut last = 1;
        let (mut level, mut steep) = (first.x + 1, first.y + 1);
        let mut diagonal = 0;
        let (mut was_level, mut was_steep) = (false, false);
        // Counted from 1, so that there is one before the first.
        let mut previous = (first.x, first.y);
        for pair in &self.path {
            let (ix, iy) = (pair.x + 1, pair.y + 1);
            let right = self.x.x1 + (pair.x as f64 + 0.5) * dx;
            let top = self.y.x1 + (pair.y as f64 + 0.5) * dy;
            let mut meet = |points: &mut Vec<(f64, f64)>, new: bool, x: f64, y: f64| {
                if new {
                    last += 1;
                }
                set(points, last - 1, (x, y));
            };
            if iy == previous.1 {
                was_level = true;
                if was_steep {
                    level = 1;
                    was_steep = false;
                }
                level += 1;
                if steep > 1 || diagonal > 1 {
                    let (n, m) = (level as f64, steep as f64);
                    let f = (m - 1.0) / (n * m - 1.0);
                    let x = right - n * dx + n * dx * f;
                    let y = top - dy + dy * f;
                    meet(&mut points, level == 2, x, y);
                }
                diagonal = 0;
            } else if ix == previous.0 {
                was_steep = true;
                if was_level {
                    steep = 1;
                    was_level = false;
                }
                steep += 1;
                if level > 1 || diagonal > 1 {
                    let (n, m) = (level as f64, steep as f64);
                    let f = (n - 1.0) / (n * m - 1.0);
                    let x = right - dx + dx * f;
                    let y = top - m * dy + m * dy * f;
                    meet(&mut points, steep == 2, x, y);
                }
                diagonal = 0;
            } else if ix == previous.0 + 1 && iy == previous.1 + 1 {
                diagonal += 1;
                if diagonal == 1 {
                    last += 1;
                }
                (level, steep) = (1, 1);
            } else {
                return Err(Error::Analysis("The path goes back in time.".into()));
            }
            set(&mut points, last, (right, top));
            previous = (ix, iy);
        }
        points.truncate(last + 1);
        let (x, y) = points[last];
        if self.x.xmax > x || self.y.xmax > y {
            points.push((self.x.xmax, self.y.xmax));
        }
        Ok(points)
    }
}

/// The point may be the next one after the last.
fn set(points: &mut Vec<(f64, f64)>, i: usize, point: (f64, f64)) {
    if points.len() <= i {
        points.resize(i + 1, (0.0, 0.0));
    }
    points[i] = point;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames of numbers with few digits or many, among them equal frames and silent ones.
    fn frames(n: usize, seed: u64) -> Mfcc {
        let mut state = seed;
        let mut random = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            state >> 33
        };
        let frame = |i: usize| {
            std::array::from_fn(|_| match i % 5 {
                0 => 0.0,
                1 => (random() % 5) as f64,
                2 => random() as f64 * 1e-20,
                _ => random() as f64 * 1e-7 - 100.0,
            })
        };
        Mfcc {
            axis: Sampled {
                xmin: 0.0,
                xmax: n as f64 * 0.005 + 0.035,
                nx: n,
                dx: 0.005,
                x1: 0.02,
            },
            frames: (0..n).map(frame).collect(),
        }
    }

    #[test]
    fn distances_are_those_of_80_bits() {
        let (x, y) = (frames(300, 1), frames(301, 2));
        let distances = Distances::new(&y, &x);
        let mut column = vec![0.0; 301];
        for (ix, frame) in x.frames.iter().enumerate() {
            distances.column(ix, 0..301, &mut column);
            for (iy, ours) in column.iter().enumerate() {
                let mut sum = LongSums::<1>::new();
                for (a, b) in y.frames[iy].iter().zip(frame) {
                    sum.add([(a - b) * (a - b)]);
                }
                assert_eq!(*ours, sum.rounded(0).sqrt(), "{ix} {iy}");
            }
        }
    }

    #[test]
    fn the_reachable_rows_are_those_that_praat_finds() {
        for (nx, ny) in [(1, 1), (3, 9), (40, 41), (200, 137), (133, 199), (90, 250)] {
            let (x, y) = (frames(nx, 1).axis, frames(ny, 1).axis);
            for slope in [Slope::Free, Slope::Third, Slope::Half, Slope::TwoThirds] {
                let area = Area::new(&x, &y, allowed_slope(&x, &y, slope));
                let ratio = (y.xmax - y.xmin) / (x.xmax - x.xmin);
                for ix in 0..nx {
                    // Step by step, counting from 1.
                    let outside = |iy: usize| area.is_outside(x.x(ix), y.x(iy - 1));
                    let diagonal = (ratio * (ix + 1) as f64 * (x.dx / y.dx)).floor() as usize;
                    let above = (diagonal + 2..=ny).find(|&iy| outside(iy));
                    let below = (1..diagonal.min(ny)).rev().find(|&iy| outside(iy));
                    let below = below.filter(|_| ix > 0);
                    let end = above.map_or(ny, |iy| iy - 1);
                    let start = below.unwrap_or(0).min(end);
                    assert_eq!(area.reachable(ix), start..end, "{nx} {ny} {slope:?} {ix}");
                }
            }
        }
    }

    #[test]
    fn short_and_equal_sounds_give_a_path() {
        for (nx, ny) in [(1, 1), (1, 5), (2, 3), (4, 1), (30, 31), (100, 20)] {
            for slope in [Slope::Free, Slope::Third, Slope::Half, Slope::TwoThirds] {
                for (a, b) in [(1, 2), (3, 3)] {
                    let warp = warp(&frames(ny, a), &frames(nx, b), slope).unwrap();
                    assert!(!warp.path.is_empty());
                    assert!(warp.y_at(0.02).is_finite() && warp.x_at(0.02).is_finite());
                }
            }
        }
    }
}
