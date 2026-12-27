//! Statistics of a sampled curve that may have gaps, over a time or frequency range:
//! `Sampled.cpp`, `Function.cpp` and `NUMquantile`, by Paul Boersma.
//!
//! As in Praat, `from >= to` means the whole domain.
use crate::Sampled;

/// Neumaier's compensated summation, in place of Praat's 80-bit accumulators. It is at least as accurate, but its
/// last digit can differ from theirs; for the one place where that matters there is `longdouble`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Accumulator {
    sum: f64,
    lost: f64,
}

impl Accumulator {
    pub fn add(&mut self, x: f64) {
        let sum = self.sum + x;
        // Knuth's form, which needs no comparison of the two.
        let added = sum - self.sum;
        self.lost += (self.sum - (sum - added)) + (x - added);
        self.sum = sum;
    }

    pub fn value(self) -> f64 {
        self.sum + self.lost
    }
}

impl Extend<f64> for Accumulator {
    fn extend<I: IntoIterator<Item = f64>>(&mut self, values: I) {
        values.into_iter().for_each(|v| self.add(v));
    }
}

impl FromIterator<f64> for Accumulator {
    fn from_iter<I: IntoIterator<Item = f64>>(values: I) -> Self {
        let mut a = Accumulator::default();
        a.extend(values);
        a
    }
}

/// Values on an axis; `value` returns `None` where the curve is undefined.
/// It is called only with indices in `0..axis.nx`.
#[derive(Clone, Copy)]
pub struct Track<'a, F> {
    pub axis: &'a Sampled,
    pub value: F,
}

/// Area under a curve, and the width over which it is defined, both in samples.
#[derive(Clone, Copy)]
struct Area {
    sum: f64,
    width: f64,
}

impl<F: Fn(usize) -> Option<f64>> Track<'_, F> {
    fn sample(&self, i: isize) -> Option<f64> {
        let i = usize::try_from(i).ok().filter(|&i| i < self.axis.nx)?;
        (self.value)(i)
    }

    /// First and last sample centres in the range; first > last if there are none.
    fn samples(&self, from: f64, to: f64) -> (isize, isize) {
        let first = self.axis.index(from).ceil().max(0.0) as isize;
        let last = self.axis.index(to).floor().min(self.axis.nx as f64 - 1.0) as isize;
        (first, last)
    }

    /// Praat's real-valued 1-based index. Its rounding decides which sample is nearest to an `x` halfway between two.
    fn position(&self, x: f64) -> f64 {
        self.axis.index(x) + 1.0
    }

    pub fn value_at(&self, x: f64, interpolate: bool) -> Option<f64> {
        if !(x >= self.axis.xmin && x <= self.axis.xmax) {
            return None;
        }
        let position = self.position(x);
        if !interpolate {
            return self.sample((position + 0.5).floor() as isize - 1);
        }
        let left = position.floor();
        let phase = position - left;
        let left = left as isize - 1;
        let (near, far, phase) = if phase < 0.5 {
            (left, left + 1, phase)
        } else {
            (left + 1, left, 1.0 - phase)
        };
        let near = self.sample(near)?;
        Some(match self.sample(far) {
            Some(far) => near + phase * (far - near),
            None => near,
        })
    }

    /// Defined values at sample centres in the range, in ascending order.
    pub fn sorted(&self, from: f64, to: f64) -> Vec<f64> {
        let Some((from, to)) = self.axis.part(from, to) else {
            return Vec::new();
        };
        let (first, last) = self.samples(from, to);
        let mut values: Vec<f64> = (first..=last).filter_map(|i| self.sample(i)).collect();
        values.sort_by(f64::total_cmp);
        values
    }

    pub fn quantile(&self, from: f64, to: f64, q: f64) -> Option<f64> {
        quantile(&self.sorted(from, to), q)
    }

    pub fn mean(&self, from: f64, to: f64, interpolate: bool) -> Option<f64> {
        let area = self.area(from, to, interpolate, |v| v);
        (area.width > 0.0).then(|| area.sum / area.width)
    }

    /// Area under the curve in units of the axis; gaps contribute nothing.
    pub fn integral(&self, from: f64, to: f64, interpolate: bool) -> f64 {
        self.area(from, to, interpolate, |v| v).sum * self.axis.dx
    }

    pub fn standard_deviation(&self, from: f64, to: f64, interpolate: bool) -> Option<f64> {
        let area = self.area(from, to, interpolate, |v| v);
        if area.width < 2.0 {
            return None;
        }
        let mean = area.sum / area.width;
        let squares = self.area(from, to, interpolate, |v| (v - mean) * (v - mean));
        Some((squares.sum / (squares.width - 1.0)).sqrt())
    }

    /// Area under the curve of `map(value)`. Outside `x1 - dx/2 .. xN + dx/2` it is undefined.
    fn area(&self, from: f64, to: f64, interpolate: bool, map: impl Fn(f64) -> f64) -> Area {
        let get = |i: isize| self.sample(i).map(&map);
        let mut sum = Accumulator::default();
        let mut width = Accumulator::default();
        // A stretch of width `w` (in samples) with average height `v`.
        let mut add = |w: f64, v: f64| {
            width.add(w);
            sum.add(w * v);
        };
        if let Some((from, to)) = self.axis.part(from, to) {
            if interpolate {
                self.add_interpolated(from, to, get, &mut add);
            } else {
                self.add_steps(from, to, get, &mut add);
            }
        }
        Area {
            sum: sum.value(),
            width: width.value(),
        }
    }

    /// The curve as line segments between sample centres, extended by at most half a sample into gaps.
    fn add_interpolated(
        &self,
        from: f64,
        to: f64,
        get: impl Fn(isize) -> Option<f64>,
        add: &mut impl FnMut(f64, f64),
    ) {
        let axis = self.axis;
        let centre = |i: isize| axis.x1 + i as f64 * axis.dx;
        let (first, last) = self.samples(from, to);
        if first <= last {
            for v in (first..=last).filter_map(&get) {
                add(1.0, v);
            }
            // The samples at either end each counted for half a sample beyond their centre.
            // Replace that by the actual distance, `phase`, from the centre to the edge of the range.
            let mut correct =
                |inside: Option<f64>, outside: Option<f64>, phase: f64| match (inside, outside) {
                    (Some(inside), Some(outside)) => {
                        add(-0.5, inside);
                        add(phase, inside + 0.5 * phase * (outside - inside));
                    }
                    (Some(inside), None) => {
                        add(-0.5, inside);
                        add(phase.min(0.5), inside);
                    }
                    (None, Some(outside)) if phase > 0.5 => add(phase - 0.5, outside),
                    _ => {}
                };
            let left_edge = axis.x1 - 0.5 * axis.dx;
            if from > left_edge {
                let phase = (centre(first) - from) / axis.dx;
                correct(get(first), get(first - 1), phase);
            }
            if to < left_edge + axis.nx as f64 * axis.dx {
                let phase = (to - centre(last)) / axis.dx;
                correct(get(last), get(last + 1), phase);
            }
        } else if first == last + 1 {
            // The range lies between two sample centres.
            let (left, right) = (get(last), get(first));
            let start = (from - centre(last)) / axis.dx;
            let end = (to - centre(last)) / axis.dx;
            match (left, right) {
                (Some(l), Some(r)) => add(end - start, l + 0.5 * (start + end) * (r - l)),
                (Some(l), None) if start < 0.5 => add(end.min(0.5) - start, l),
                (None, Some(r)) if end > 0.5 => add(end - start.max(0.5), r),
                _ => {}
            }
        }
    }

    /// Every sample is a step of width `dx` around its centre.
    fn add_steps(
        &self,
        from: f64,
        to: f64,
        get: impl Fn(isize) -> Option<f64>,
        add: &mut impl FnMut(f64, f64),
    ) {
        let nx = self.axis.nx as f64;
        let (from, to) = (self.position(from), self.position(to));
        if to < 0.5 || from >= nx + 0.5 {
            return;
        }
        let nearest = |position: f64| (position + 0.5).floor().clamp(0.0, nx + 1.0);
        let (first, last) = (nearest(from), nearest(to));
        let value = |position: f64| get(position as isize - 1);
        if first == last {
            if let Some(v) = value(first) {
                add(to - from, v);
            }
            return;
        }
        for v in (first as isize..last as isize - 1).filter_map(&get) {
            add(1.0, v);
        }
        if let Some(v) = value(first) {
            add(first - from + 0.5, v);
        }
        if let Some(v) = value(last) {
            add(to - last + 0.5, v);
        }
    }

    pub fn minimum(&self, from: f64, to: f64, interpolate: bool) -> Option<f64> {
        Some(self.extremum(from, to, interpolate, -1.0)?.1)
    }

    pub fn maximum(&self, from: f64, to: f64, interpolate: bool) -> Option<f64> {
        Some(self.extremum(from, to, interpolate, 1.0)?.1)
    }

    /// Where the maximum is, and its value.
    pub fn highest(&self, from: f64, to: f64, interpolate: bool) -> Option<(f64, f64)> {
        self.extremum(from, to, interpolate, 1.0)
    }

    pub fn lowest(&self, from: f64, to: f64, interpolate: bool) -> Option<(f64, f64)> {
        self.extremum(from, to, interpolate, -1.0)
    }

    /// With `interpolate`, a peak may lie between samples: it is taken from the parabola through the three around it.
    /// Of equal ones, the first.
    fn extremum(&self, from: f64, to: f64, interpolate: bool, sign: f64) -> Option<(f64, f64)> {
        let (from, to) = self.axis.part(from, to)?;
        let (first, last) = self.samples(from, to);
        let get = |i: isize| self.sample(i).map(|v| sign * v);
        let place = |i: isize, phase: f64| {
            let x = self.axis.x1 + (i as f64 + phase) * self.axis.dx;
            x.max(from).min(to)
        };
        let peaks = (first..=last).filter_map(|i| {
            let mid = get(i)?;
            let neighbours = get(i - 1).zip(get(i + 1)).filter(|_| interpolate);
            let Some((left, right)) = neighbours else {
                return Some((place(i, 0.0), mid));
            };
            (mid > left && mid >= right).then(|| {
                let dy = 0.5 * (right - left);
                let d2y = (mid - left) + (mid - right);
                (place(i, dy / d2y), mid + 0.5 * dy * dy / d2y)
            })
        });
        let edges = [from, to]
            .into_iter()
            .filter(|_| interpolate || first > last)
            .filter_map(|x| Some((x, sign * self.value_at(x, interpolate)?)));
        let (x, value) = peaks
            .chain(edges)
            .reduce(|best, next| if next.1 > best.1 { next } else { best })?;
        Some((x, sign * value))
    }
}

/// Quantile of values in ascending order: `NUMquantile`.
pub fn quantile(sorted: &[f64], q: f64) -> Option<f64> {
    if sorted.len() < 2 {
        return sorted.first().copied();
    }
    let place = q * sorted.len() as f64 + 0.5;
    let left = place.floor().max(1.0).min(sorted.len() as f64 - 1.0);
    let i = left as usize;
    let (low, high) = (sorted[i - 1], sorted[i]);
    Some(if low == high {
        low
    } else {
        low + (place - left) * (high - low)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const AXIS: Sampled = Sampled {
        xmin: 0.0,
        xmax: 5.0,
        nx: 5,
        dx: 1.0,
        x1: 0.5,
    };
    const VALUES: [Option<f64>; 5] = [Some(1.0), Some(3.0), None, Some(5.0), Some(4.0)];

    fn track() -> Track<'static, impl Fn(usize) -> Option<f64>> {
        Track {
            axis: &AXIS,
            value: |i| VALUES[i],
        }
    }

    #[test]
    fn gaps_do_not_count() {
        let t = track();
        assert_eq!(t.mean(0.0, 0.0, false), Some(3.25));
        assert_eq!(t.integral(0.0, 0.0, false), 13.0);
        assert_eq!(t.sorted(0.0, 5.0), [1.0, 3.0, 4.0, 5.0]);
        assert_eq!(t.quantile(0.0, 0.0, 0.5), Some(3.5));
        assert_eq!(t.value_at(2.5, true), None);
        assert_eq!(t.value_at(2.1, false), None);
        assert_eq!(t.mean(2.2, 2.8, true), None);
        assert_eq!(t.minimum(2.2, 2.8, true), None);
    }

    #[test]
    fn a_small_range_between_centres_reads_the_line() {
        let t = track();
        assert_eq!(t.mean(0.75, 1.25, true), Some(2.0));
        assert_eq!(t.maximum(0.75, 1.0, true), Some(2.0));
        assert_eq!(t.standard_deviation(0.75, 1.25, true), None);
    }

    #[test]
    fn odd_ranges_and_empty_tracks_are_harmless() {
        let t = track();
        let empty = Sampled {
            nx: 0,
            xmax: 0.0,
            ..AXIS
        };
        let empty = Track {
            axis: &empty,
            value: |_| None,
        };
        for (from, to) in [
            (7.0, 9.0),
            (-3.0, -1.0),
            (f64::NAN, 1.0),
            (f64::NAN, f64::NAN),
            (f64::NEG_INFINITY, f64::INFINITY),
            (1.0, f64::NAN),
        ] {
            for interpolate in [false, true] {
                t.mean(from, to, interpolate);
                t.standard_deviation(from, to, interpolate);
                t.minimum(from, to, interpolate);
                t.value_at(from, interpolate);
                assert_eq!(empty.mean(from, to, interpolate), None);
                assert_eq!(empty.maximum(from, to, interpolate), None);
                assert_eq!(empty.value_at(from, interpolate), None);
            }
            t.quantile(from, to, f64::NAN);
        }
        assert_eq!(t.mean(7.0, 9.0, true), None);
    }

    #[test]
    fn accumulator_keeps_small_terms() {
        let a: Accumulator = [1e16, 1.0, 1.0, -1e16].into_iter().collect();
        assert_eq!(a.value(), 2.0);
    }
}
