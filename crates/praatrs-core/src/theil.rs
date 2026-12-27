//! Straight lines through points: least squares, and three kinds of median of slopes. `NUMfitLine_theil`
//! in `NUM2.cpp` and `SlopeSelector.cpp` (David Weenink); for the larger medians, the task is the same and the
//! method is another.

/// Slope and intercept.
pub(crate) fn least_squares(x: &[f64], y: &[f64]) -> (f64, f64) {
    // As in silence. Rounding errors would tilt the line, and with it decide where a flat cepstrum has its peak.
    if y.iter().all(|&other| other == y[0]) {
        return (0.0, y[0]);
    }
    let n = x.len() as f64;
    let (x_sum, y_sum) = (x.iter().sum::<f64>(), y.iter().sum::<f64>());
    let mean = x_sum / n;
    let (mut variance, mut slope) = (0.0, 0.0);
    for (x, y) in x.iter().zip(y) {
        variance += (x - mean) * (x - mean);
        slope += (x - mean) * y;
    }
    slope /= variance;
    (slope, (y_sum - x_sum * slope) / n)
}

/// Which slopes the slope of the line is the median of. The intercept is always the median of what
/// remains of the ordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Median {
    /// Of pairs of points that are half the range apart: Theil's incomplete method.
    HalfRange,
    /// Of all pairs: Theil's complete method.
    AllPairs,
    /// Of the medians for each point of its slopes to all others: Siegel's method.
    OfMedians,
}

/// Theil's line: the median of the slopes between all pairs of points, and the median intercept.
///
/// Praat selects the median from the `n (n - 1) / 2` slopes with Matoušek's randomised algorithm.
/// This does the same in another way. A pair of points has a slope below `s` if subtracting a line
/// of slope `s` reverses the order of their ordinates. So counting reversals ranks any `s`, and
/// sorting from the order at one `s` to the order at another visits exactly the pairs in between.
///
/// The result is always the median of the slopes as computed for each pair, whatever the starting
/// point. So it does not depend on which frames came before.
pub(crate) struct MedianSlope {
    /// Strictly ascending, at least two.
    pub x: Vec<f64>,
    /// `x` less its mean, divided by the sum of its squares.
    leverage: Vec<f64>,
    mean_x: f64,
    points: Vec<(f64, f64)>,
    /// The points in their own order, and the bin of each.
    keys: Vec<(u64, u32)>,
    /// The points in ascending order of their ordinates: see `Scale`.
    ranked: Vec<u64>,
    starts: Vec<u32>,
    seen: Vec<Seen>,
    slopes: Vec<f64>,
    candidates: Vec<f64>,
    /// For the points in their own order, how many of their slopes are below the one last ranked.
    ranks: Vec<u32>,
    previous: Option<Previous>,
}

/// What the previous fit tells about the next, if their points are similar.
#[derive(Clone, Copy)]
struct Previous {
    slope: f64,
    /// Number of slopes around it, per unit of slope and per point.
    density: f64,
    /// A quicker estimate of the slope for the same points.
    quick: f64,
    /// Mean distance of the ordinates from their mean.
    spread: f64,
}

/// What one pass over the ordinates of the points tells.
struct Summary {
    mean: f64,
    largest: f64,
    /// How many are equal to the next.
    equal: usize,
}

impl Summary {
    fn new(y: &[f64]) -> Self {
        let (mut sum, mut largest, mut equal) = (0.0, 0.0_f64, 0);
        for (i, &y0) in y.iter().enumerate() {
            sum += y0;
            largest = if y0.abs() > largest {
                y0.abs()
            } else {
                largest
            };
            equal += usize::from(y.get(i + 1) == Some(&y0));
        }
        Summary {
            mean: sum / y.len() as f64,
            largest,
            equal,
        }
    }
}

/// Which of up to 512 points have been passed.
#[derive(Clone, Copy, Default)]
struct Seen {
    /// One bit per point.
    points: [u64; 8],
    /// For each of these eight words, the number of points passed that belong to later ones: four
    /// numbers of 16 bits in each half.
    after: [u64; 2],
}

/// What a point in each word adds to `Seen::after`.
const EARLIER: [[u64; 2]; 8] = {
    const ALL: u64 = 0x0001_0001_0001_0001;
    [
        [0, 0],
        [ALL >> 48, 0],
        [ALL >> 32, 0],
        [ALL >> 16, 0],
        [ALL, 0],
        [ALL, ALL >> 48],
        [ALL, ALL >> 32],
        [ALL, ALL >> 16],
    ]
};

impl MedianSlope {
    pub fn new(x: Vec<f64>) -> Self {
        let mean = x.iter().sum::<f64>() / x.len() as f64;
        let squares: f64 = x.iter().map(|x| (x - mean) * (x - mean)).sum();
        MedianSlope {
            leverage: x.iter().map(|x| (x - mean) / squares).collect(),
            x,
            mean_x: mean,
            points: Vec::new(),
            keys: Vec::new(),
            ranked: Vec::new(),
            starts: Vec::new(),
            seen: Vec::new(),
            slopes: Vec::new(),
            candidates: Vec::new(),
            ranks: Vec::new(),
            previous: None,
        }
    }

    /// Slope and intercept.
    pub fn fit(&mut self, y: &[f64], method: Median) -> (f64, f64) {
        let slope = match method {
            Median::HalfRange => {
                self.half_range_slopes(y);
                median(&mut self.slopes)
            }
            Median::AllPairs => self.slope(y),
            Median::OfMedians => self.median_of_medians(y),
        };
        self.slopes.clear();
        self.slopes
            .extend(self.x.iter().zip(y).map(|(x, y)| y - slope * x));
        let n = self.slopes.len();
        // The points are ranked at a slope near this one, so that the median is near the middle.
        let near = |k: usize| {
            let point = self.ranked.get(k);
            point.map_or(f64::NAN, |&key| self.slopes[Scale::index(key)])
        };
        let around = (near(n / 2 - n / 32), near(n / 2 + n / 32));
        let intercept = self.middle_around(around, n.div_ceil(2), n / 2 + 1);
        (slope, intercept)
    }

    fn slope(&mut self, y: &[f64]) -> f64 {
        let n = y.len();
        let pairs = n * (n - 1) / 2;
        let (low, high) = (pairs.div_ceil(2), pairs / 2 + 1);

        let summary = Summary::new(y);
        self.points.clear();
        self.points
            .extend(self.x.iter().copied().zip(y.iter().copied()));
        // In silence many slopes are 0.
        if summary.equal > n / 4 {
            let count = |compare: fn(&f64, &f64) -> bool| -> usize {
                let pairs = |i| std::iter::repeat(&y[i]).zip(&y[i + 1..]);
                (0..n)
                    .map(|i| {
                        pairs(i)
                            .filter(|(first, second)| compare(second, first))
                            .count()
                    })
                    .sum()
            };
            if count(f64::lt) < low && count(f64::le) >= high {
                return 0.0;
            }
        }

        if let Some(start) = self.predict(y, &summary) {
            if let Some(slope) = self.search(y, &summary, start, low, high) {
                return slope;
            }
        }
        let start = self.rough_estimate(y, &summary);
        if let Some(slope) = self.search(y, &summary, start, low, high) {
            return slope;
        }
        self.slopes.clear();
        for j in 1..n {
            let x = &self.x;
            self.slopes
                .extend((0..j).map(|i| (y[j] - y[i]) / (x[j] - x[i])));
        }
        middle(&mut self.slopes, low, high)
    }

    /// Where to look first, going by the previous fit.
    fn predict(&self, y: &[f64], summary: &Summary) -> Option<Previous> {
        let previous = self.previous?;
        let (quick, spread) = self.quick_slope(y, summary, previous.slope, previous.spread);
        Some(Previous {
            // Both estimates change by about as much from one frame to the next.
            slope: previous.slope + (quick - previous.quick),
            quick,
            spread,
            ..previous
        })
    }

    /// Siegel's repeated median. Most points have a median that is clearly below or above the result,
    /// which their ranks at two slopes show; only the medians of the others are computed.
    fn median_of_medians(&mut self, y: &[f64]) -> f64 {
        let n = y.len();
        let summary = Summary::new(y);
        if summary.equal > n / 4 && self.is_flat(y) {
            return 0.0;
        }
        for first_try in [true, false] {
            let start = if first_try {
                self.predict(y, &summary)
            } else {
                // The medians are spread about as widely as the slopes across half the range.
                let rough = self.rough_estimate(y, &summary);
                let density = rough.density * 8.0 / n as f64;
                Some(Previous { density, ..rough })
            };
            let slope = start.and_then(|start| self.search_medians(y, &summary, start));
            if let Some(slope) = slope {
                return slope;
            }
        }
        let all = (f64::NEG_INFINITY, f64::INFINITY);
        let mut medians: Vec<f64> = (0..n - 1).map(|i| self.median_for(y, i, all)).collect();
        median(&mut medians)
    }

    /// Whether Siegel's slope is 0 because many ordinates are equal.
    fn is_flat(&self, y: &[f64]) -> bool {
        let n = y.len();
        let others = n - 1;
        let (low, high) = (others.div_ceil(2), others / 2 + 1);
        let (mut negative, mut zero, mut unclear) = (0, 0, 0);
        for i in 0..n - 1 {
            let count = |f: fn(&f64, &f64) -> bool, part: &[f64]| {
                part.iter().filter(|other| f(other, &y[i])).count()
            };
            let (before, after) = (&y[..i], &y[i + 1..]);
            let falling = count(f64::gt, before) + count(f64::lt, after);
            let not_rising = count(f64::ge, before) + count(f64::le, after);
            if falling >= high {
                negative += 1;
            } else if falling < low && not_rising >= high {
                zero += 1;
            } else if not_rising >= low {
                unclear += 1;
            }
        }
        let medians = n - 1;
        negative + unclear < medians.div_ceil(2) && medians / 2 < negative + zero
    }

    /// The median slope from point `i` to all others; quicker if it is in the given range.
    fn median_for(&mut self, y: &[f64], i: usize, range: (f64, f64)) -> f64 {
        let (x0, y0) = (self.x[i], y[i]);
        let slopes = |part: std::ops::Range<usize>| {
            let points = self.x[part.clone()].iter().zip(&y[part]);
            points.map(move |(x, y)| (y0 - y) / (x0 - x))
        };
        self.slopes.clear();
        self.slopes.extend(slopes(0..i));
        self.slopes.extend(slopes(i + 1..y.len()));
        let n = self.slopes.len();
        self.middle_around(range, n.div_ceil(2), n / 2 + 1)
    }

    /// As `search`, for the median of medians. Here the density is that of medians.
    fn search_medians(&mut self, y: &[f64], summary: &Summary, start: Previous) -> Option<f64> {
        let (n, x) = (y.len(), &self.x);
        let farthest = x[0].abs().max(x[n - 1].abs());
        let closest = (x[1] - x[0]).min(x[n - 1] - x[n - 2]);
        // For each point, the ranks of the slopes that its median is made of.
        let others = n - 1;
        let (low, high) = ((others.div_ceil(2)) as u32, (others / 2 + 1) as u32);
        // Praat leaves out the median of the last point: its array has one place too few.
        let medians = n - 1;
        let (first, last) = (medians.div_ceil(2), medians / 2 + 1);

        let step = 1.0 / (start.density * n as f64);
        if !(start.density > 0.0 && step.is_finite()) {
            return None;
        }
        // The larger the scale, the coarser; this one is for all slopes that may be tried.
        let reach = n as f64 * step;
        let scale = Scale::new(summary.largest + (start.slope.abs() + 4.0 * reach) * farthest);
        let margin = 4.0 * scale.resolution / closest;
        if step < 4.0 * margin {
            return None;
        }
        let mut rank_at = |s: f64| {
            let bulk = (summary.mean - s * self.mean_x, start.spread);
            self.rank(y, s, &scale, bulk);
            let ranks = self.ranks[..medians].to_vec();
            let below = ranks.iter().filter(|&&rank| rank >= high).count();
            (s, ranks, below)
        };
        // Rank one slope; from how many medians are below it follows about where the result is.
        let mut one = rank_at(start.slope);
        let mut boldness = 1.0;
        for _ in 0..12 {
            let up = first > one.2;
            let missing = if up { last - one.2 } else { one.2 + 1 - first };
            let more = boldness * (missing as f64 + 2.0 * (missing as f64).sqrt() + 2.0);
            let two = rank_at(one.0 + if up { more * step } else { -more * step });
            if (two.0 - start.slope).abs() > 3.0 * reach {
                return None;
            }
            let (from, to) = if up { (&one, &two) } else { (&two, &one) };
            let inside: Vec<usize> = (0..medians)
                .filter(|&i| from.1[i] < high && to.1[i] >= low)
                .collect();
            let below = from.2;
            if below >= first || last > below + inside.len() {
                one = two;
                boldness *= 1.5;
                continue;
            }
            let (from, to) = (from.0, to.0);
            let median_for = |&i| self.median_for(y, i, (from, to));
            let mut values: Vec<f64> = inside.iter().map(median_for).collect();
            values.sort_unstable_by(f64::total_cmp);
            let (lower, upper) = (values[first - below - 1], values[last - below - 1]);
            if lower - from > margin && to - upper > margin {
                let slope = lower + 0.5 * (upper - lower);
                let density = if values.len() > 10 {
                    values.len() as f64 / n as f64 / (to - from)
                } else {
                    start.density
                };
                self.previous = Some(Previous {
                    slope,
                    density,
                    ..start
                });
                return Some(slope);
            }
            return None;
        }
        None
    }

    /// Least squares, with the influence of points far from a line of slope `near` limited; also
    /// the spread around that line.
    fn quick_slope(&self, y: &[f64], summary: &Summary, near: f64, spread: f64) -> (f64, f64) {
        let mean = summary.mean - near * self.mean_x;
        let limit = 1.5 * spread;
        let (mut distance, mut slope, mut inside) = (0.0, 0.0, 0);
        for ((x, y), leverage) in self.x.iter().zip(y).zip(&self.leverage) {
            let o = y - near * x - mean;
            let limited = if o > limit { limit } else { o };
            let limited = if limited < -limit { -limit } else { limited };
            distance += o.abs();
            slope += limited * leverage;
            inside += u32::from(o.abs() < limit);
        }
        let n = y.len() as f64;
        (near + slope * n / f64::from(inside.max(1)), distance / n)
    }

    /// Slopes of the pairs that are half the range apart. An odd point in the middle has none.
    fn half_range_slopes(&mut self, y: &[f64]) {
        let (x, half) = (&self.x, y.len().div_ceil(2));
        self.slopes.clear();
        self.slopes
            .extend((half..x.len()).map(|j| (y[j] - y[j - half]) / (x[j] - x[j - half])));
    }

    /// Starts from the median slope of pairs that are half the range apart.
    fn rough_estimate(&mut self, y: &[f64], summary: &Summary) -> Previous {
        self.half_range_slopes(y);
        self.slopes.sort_unstable_by(f64::total_cmp);
        let last = self.slopes.len() - 1;
        let quantile = |q: usize| self.slopes[(q * self.slopes.len() / 4).min(last)];
        let (slope, range) = (quantile(2), quantile(3) - quantile(1));
        let (_, spread) = self.quick_slope(y, summary, slope, 0.0);
        let (quick, _) = self.quick_slope(y, summary, slope, spread);
        Previous {
            slope,
            density: 0.13 * y.len() as f64 / range,
            quick,
            spread,
        }
    }

    /// Finds the rank of the estimated slope, and from there collects slopes, up or down, until those
    /// with the given ranks are among them.
    fn search(
        &mut self,
        y: &[f64],
        summary: &Summary,
        start: Previous,
        low: usize,
        high: usize,
    ) -> Option<f64> {
        let (n, x) = (y.len(), &self.x);
        let farthest = x[0].abs().max(x[n - 1].abs());
        let closest = (x[1] - x[0]).min(x[n - 1] - x[n - 2]);
        // On average between two slopes, if they are distributed as in the previous fit.
        let step = 1.0 / (start.density * n as f64);
        if !(start.density > 0.0 && step.is_finite()) {
            return None;
        }
        let mut origin = start.slope;
        for _ in 0..4 {
            let reach = n as f64 * n as f64 * step;
            let scale = Scale::new(summary.largest + (origin.abs() + reach) * farthest);
            // Rounding of the ordinates may misplace a slope that is this near to the one ranked.
            let margin = 4.0 * scale.resolution / closest;
            if step * (n as f64) < 4.0 * margin {
                return None;
            }
            let bulk = (summary.mean - origin * self.mean_x, start.spread);
            let mut below = self.rank(y, origin, &scale, bulk);
            let up = low > below;
            self.slopes.clear();
            let mut end = origin;
            // Slopes still to collect. In the other direction, this has to include the lower one.
            let mut missing = if up { high - below } else { below + 1 - low };
            while missing > 0 && (end - origin).abs() < reach {
                // Rather a few too many than to come back for the last.
                let more = 1.1 * missing as f64 + 2.0 * (missing as f64).sqrt() + 4.0;
                end += if up { more * step } else { -more * step };
                let before = self.slopes.len();
                self.collect_up_to(end, &scale);
                let found = self.slopes.len() - before;
                missing = missing.saturating_sub(found);
                below -= if up { 0 } else { found };
            }
            let (from, to) = (origin.min(end), origin.max(end));
            let count = self.slopes.len();
            if missing == 0 && high <= below + count {
                // The slopes are spread nearly evenly over this short range.
                let (step, rank) = ((to - from) / count as f64, (low - below) as f64);
                let reach = 2.0 * (count as f64).sqrt();
                let around = (from + (rank - reach) * step, from + (rank + reach) * step);
                let slope = self.middle_around(around, low - below, high - below);
                if slope - from > margin && to - slope > margin {
                    let density = if count > n / 4 {
                        1.0 / (step * n as f64)
                    } else {
                        start.density
                    };
                    self.previous = Some(Previous {
                        slope,
                        density,
                        ..start
                    });
                    return Some(slope);
                }
            }
            // Just missed, or the density was wrong.
            origin = if missing > 0 { end } else { from } - 10.0 * step;
        }
        None
    }

    /// `middle` of `slopes`, which is quicker if the values it needs lie in the given range.
    fn middle_around(&mut self, (from, to): (f64, f64), low: usize, high: usize) -> f64 {
        let (mut below, mut inside) = (0, 0);
        self.candidates
            .resize(self.slopes.len().max(self.candidates.len()), 0.0);
        for &v in &self.slopes {
            below += usize::from(v < from);
            self.candidates[inside] = v;
            inside += usize::from(v >= from && v <= to);
        }
        if below < low && high <= below + inside {
            middle(&mut self.candidates[..inside], low - below, high - below)
        } else {
            middle(&mut self.slopes, low, high)
        }
    }

    /// Counts the slopes below `s`, and leaves the points in the order of their ordinates above a
    /// line of slope `s`.
    fn rank(&mut self, y: &[f64], s: f64, scale: &Scale, bulk: (f64, f64)) -> usize {
        self.sort_by_ordinate(y, s, scale, bulk);
        // A pair is reversed if the second point comes first.
        self.seen.clear();
        self.seen.resize(y.len().div_ceil(512), Seen::default());
        self.ranks.clear();
        self.ranks.resize(y.len(), 0);
        let mut reversals = 0;
        for (passed, &key) in self.ranked.iter().enumerate() {
            let i = Scale::index(key);
            // At standard settings there is only one group.
            let (group, word) = (i / 512, i / 64 % 8);
            for earlier in &mut self.seen[..group] {
                earlier.after[0] += 0x0001_0001_0001_0001;
                earlier.after[1] += 0x0001_0001_0001_0001;
            }
            let seen = &mut self.seen[group];
            // Points after this one that have been passed, and those before it that have not.
            let after = (seen.points[word] >> (i % 64)).count_ones() as usize
                + ((seen.after[word / 4] >> (16 * (word % 4))) as usize & 0xffff);
            reversals += after;
            self.ranks[i] = (2 * after + i - passed) as u32;
            seen.points[word] |= 1 << (i % 64);
            seen.after[0] += EARLIER[word][0];
            seen.after[1] += EARLIER[word][1];
        }
        reversals
    }

    /// Distributes the points over more bins than there are points, which leaves little for the
    /// insertion sort to do. The bins cover most points, given the mean of the ordinates and their
    /// spread; the first and last bin get the others.
    fn sort_by_ordinate(&mut self, y: &[f64], s: f64, scale: &Scale, (mean, spread): (f64, f64)) {
        let n = y.len();
        let bins = 2 * n;
        let lowest = scale.key(mean - 3.0 * spread, 0);
        let width = scale.key(mean + 3.0 * spread, 0).saturating_sub(lowest) / bins as u64;
        let shift = (width / 2 + 1).next_power_of_two().ilog2() + 1;
        let bin = |key: u64| (key.saturating_sub(lowest) >> shift).min(bins as u64 - 1) as usize;
        self.starts.clear();
        self.starts.resize(bins + 1, 0);
        self.keys.clear();
        self.keys
            .extend((0..).zip(&self.x).zip(y).map(|((i, x), y)| {
                let key = scale.key(y - s * x, i);
                let bin = bin(key);
                self.starts[bin + 1] += 1;
                (key, bin as u32)
            }));
        let mut sum = 0;
        for start in &mut self.starts {
            sum += *start;
            *start = sum;
        }
        self.ranked.clear();
        self.ranked.resize(n, 0);
        for &(key, bin) in &self.keys {
            let start = &mut self.starts[bin as usize];
            self.ranked[*start as usize] = key;
            *start += 1;
        }
        for k in 1..n {
            let key = self.ranked[k];
            insert(&mut self.ranked[..=k], key, |_| {});
        }
    }

    /// Adds the slopes between the one at which the points are ranked and `s`, on either side of it:
    /// an insertion sort to the order at `s`.
    fn collect_up_to(&mut self, s: f64, scale: &Scale) {
        let mut slopes = std::mem::take(&mut self.slopes);
        let points = &self.points;
        for k in 0..self.ranked.len() {
            let i = Scale::index(self.ranked[k]);
            let (xi, yi) = points[i];
            let key = scale.key(yi - s * xi, i);
            insert(&mut self.ranked[..=k], key, |other| {
                let (xj, yj) = points[Scale::index(other)];
                slopes.push((yi - yj) / (xi - xj));
            });
        }
        self.slopes = slopes;
    }
}

/// Puts a key in its place among sorted ones, of which the last element is free, and calls
/// `passed` for each larger key.
#[inline]
fn insert(sorted: &mut [u64], key: u64, mut passed: impl FnMut(u64)) {
    let Some((mut free, before)) = sorted.split_last_mut() else {
        return;
    };
    for other in before.iter_mut().rev() {
        if key > *other {
            break;
        }
        passed(*other);
        *free = *other;
        free = other;
    }
    *free = key;
}

/// Packs an ordinate, in fixed point, and the index of its point into one integer that sorts by
/// ordinate and then by index.
pub(crate) struct Scale {
    /// Added to an ordinate, this leaves the same exponent for all of them, and so the digits
    /// that differ in the last bits.
    offset: f64,
    resolution: f64,
}

impl Scale {
    pub const INDEX_BITS: u32 = 20;
    const ORDINATE_BITS: i32 = 64 - Self::INDEX_BITS as i32;

    /// For ordinates between `-largest` and `largest`.
    fn new(largest: f64) -> Self {
        // Four times as large, because the bins may reach that far. Then an ordinate plus `half`
        // lies between 0 and 2 * half.
        let half = 2.0_f64.powi((4.0 * largest).log2().ceil().clamp(-900.0, 900.0) as i32);
        let resolution = 2.0 * half * 2.0_f64.powi(-Self::ORDINATE_BITS);
        // Its last digit is worth `resolution`.
        let offset = 1.5 * 2.0_f64.powi(52) * resolution + half;
        Scale { offset, resolution }
    }

    #[inline]
    fn key(&self, ordinate: f64, index: usize) -> u64 {
        (ordinate + self.offset).to_bits() << Self::INDEX_BITS | index as u64
    }

    #[inline]
    fn index(key: u64) -> usize {
        (key & ((1 << Self::INDEX_BITS) - 1)) as usize
    }
}

fn median(values: &mut [f64]) -> f64 {
    let n = values.len();
    middle(values, n.div_ceil(2), n / 2 + 1)
}

/// Mean of the values with the given ranks, which start at 1; `high` is `low` or the next.
fn middle(values: &mut [f64], low: usize, high: usize) -> f64 {
    let (_, &mut lower, above) = values.select_nth_unstable_by(low - 1, f64::total_cmp);
    if high == low {
        return lower;
    }
    let upper = above.iter().copied().fold(f64::INFINITY, f64::min);
    lower + 0.5 * (upper - lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_pairs(x: &[f64], y: &[f64]) -> f64 {
        let mut slopes = Vec::new();
        for j in 1..x.len() {
            slopes.extend((0..j).map(|i| (y[j] - y[i]) / (x[j] - x[i])));
        }
        slopes.sort_by(f64::total_cmp);
        let n = slopes.len();
        let (low, high) = (slopes[(n - 1) / 2], slopes[n / 2]);
        low + 0.5 * (high - low)
    }

    /// As in Praat, without the median of the last point.
    fn siegel(x: &[f64], y: &[f64]) -> f64 {
        let slopes = |i: usize| {
            let others = (0..x.len()).filter(move |&j| j != i);
            others.map(move |j| (y[i] - y[j]) / (x[i] - x[j]))
        };
        let mut medians: Vec<f64> = (0..x.len() - 1)
            .map(|i| median(&mut slopes(i).collect::<Vec<_>>()))
            .collect();
        median(&mut medians)
    }

    /// Reproducible noise between 0 and 1.
    fn noise(seed: u64) -> impl FnMut() -> f64 {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1_u64 << 53) as f64
        }
    }

    #[test]
    fn median_slope_is_the_median_of_all_slopes() {
        for seed in 1..400 {
            let mut random = noise(seed);
            let n = 2 + (random() * random() * 300.0) as usize;
            let logarithmic = random() < 0.3;
            let x: Vec<f64> = (1..=n)
                .map(|i| i as f64 * 1e-4)
                .map(|q| if logarithmic { q.ln() } else { q })
                .collect();
            let mut lines = MedianSlope::new(x.clone());
            let mut repeated = MedianSlope::new(x.clone());
            let tilt = 1000.0 * (random() - 0.5);
            let outliers = random();
            let levels = 1.0 + 20.0 * random();
            for kind in 0..4 {
                let y: Vec<f64> = x
                    .iter()
                    .map(|x| match kind {
                        0 => tilt * x + random() + if random() < outliers { 30.0 } else { 0.0 },
                        // Few different values, so that many slopes are equal.
                        1 => (levels * random()).floor(),
                        // Mostly clipped at 0.
                        2 => (random() - outliers).max(0.0),
                        _ => tilt * x - 300.0,
                    })
                    .collect();
                let (got, want) = (lines.slope(&y), all_pairs(&x, &y));
                assert!(
                    got == want,
                    "seed {seed}, kind {kind}, {n} points: {got}, not {want}"
                );
                if n > 2 {
                    let (got, want) = (repeated.median_of_medians(&y), siegel(&x, &y));
                    assert!(
                        got == want,
                        "Siegel, seed {seed}, kind {kind}, {n} points: {got}, not {want}"
                    );
                }
            }
        }
    }

    #[test]
    fn odd_input_does_not_panic() {
        let x: Vec<f64> = (0..50).map(f64::from).collect();
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut y = x.clone();
            y[7] = bad;
            for method in [Median::HalfRange, Median::AllPairs, Median::OfMedians] {
                MedianSlope::new(x.clone()).fit(&y, method);
                MedianSlope::new(x.clone()).fit(&[bad; 50], method);
            }
        }
    }
}
