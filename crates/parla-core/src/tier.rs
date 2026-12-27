//! Time-value points, used for pitch and duration editing: `RealTier.cpp`, `AnyTier.cpp` (Paul Boersma).
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TierPoint {
    pub time: f64,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tier {
    pub xmin: f64,
    pub xmax: f64,
    /** Ascending in time. */
    pub points: Vec<TierPoint>,
}

/// Adds a point in its place, unless there is one at exactly this time: `RealTier_addPoint`.
pub fn add_point(points: &mut Vec<TierPoint>, time: f64, value: f64) {
    let i = points.partition_point(|p| p.time < time);
    if points.get(i).is_none_or(|p| p.time != time) {
        points.insert(i, TierPoint { time, value });
    }
}

/// `AnyTier_removePointsBetween`; the ends are included.
pub fn remove_points_between(points: &mut Vec<TierPoint>, from: f64, to: f64) {
    points.retain(|p| !(from..=to).contains(&p.time));
}

/// Linear between points, constant outside; `None` if empty.
pub fn value_at(points: &[TierPoint], t: f64) -> Option<f64> {
    let (first, last) = (points.first()?, points.last()?);
    if t <= first.time {
        return Some(first.value);
    }
    if t >= last.time {
        return Some(last.value);
    }
    let right = points.partition_point(|p| p.time <= t);
    let (l, r) = (points.get(right.checked_sub(1)?)?, points.get(right)?);
    Some(l.value + (t - l.time) * (r.value - l.value) / (r.time - l.time))
}

impl Tier {
    pub fn new(xmin: f64, xmax: f64) -> Self {
        Tier {
            xmin,
            xmax,
            points: Vec::new(),
        }
    }

    pub fn add(&mut self, time: f64, value: f64) {
        add_point(&mut self.points, time, value);
    }

    /// Linear between points, constant outside; `None` if empty.
    pub fn value_at(&self, t: f64) -> Option<f64> {
        value_at(&self.points, t)
    }

    /// Integral of the interpolated curve; `None` if empty.
    ///
    /// `to` may precede `from` (resynthesis asks for this when two voiced stretches overlap);
    /// the result is then as in Praat, including 0 if there is a point in between.
    pub fn area(&self, from: f64, to: f64) -> Option<f64> {
        let (first, last) = (self.points.first()?, self.points.last()?);
        if last.time <= from {
            return Some((to - from) * last.value);
        }
        if to <= first.time {
            return Some((to - from) * first.value);
        }
        let begin = self.points.partition_point(|p| p.time <= from);
        let end = self.points.partition_point(|p| p.time < to);
        let Some(inner) = self.points.get(begin..end) else {
            return Some(0.0);
        };
        let mut left = (from, self.value_at(from)?);
        let last = (to, self.value_at(to)?);
        let mut area = 0.0;
        for right in inner.iter().map(|p| (p.time, p.value)).chain([last]) {
            area += 0.5 * (left.1 + right.1) * (right.0 - left.0);
            left = right;
        }
        Some(area)
    }

    /// Mean of the interpolated curve; `None` if empty.
    pub fn mean_of_curve(&self, from: f64, to: f64) -> Option<f64> {
        (to > from)
            .then(|| self.area(from, to))?
            .map(|a| a / (to - from))
    }

    /// Mean of the points in `[from, to]`; `None` if there are none.
    pub fn mean_of_points(&self, from: f64, to: f64) -> Option<f64> {
        let first = self.points.partition_point(|p| p.time < from);
        let end = self.points.partition_point(|p| p.time <= to);
        let inside = self.points.get(first..end).filter(|p| !p.is_empty())?;
        Some(inside.iter().map(|p| p.value).sum::<f64>() / inside.len() as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tier(points: &[(f64, f64)]) -> Tier {
        Tier {
            xmin: 0.0,
            xmax: 10.0,
            points: points
                .iter()
                .map(|&(time, value)| TierPoint { time, value })
                .collect(),
        }
    }

    #[test]
    fn interpolates_inside_and_extends_outside() {
        let t = tier(&[(1.0, 100.0), (3.0, 200.0), (4.0, 50.0)]);
        assert_eq!(t.value_at(0.0), Some(100.0));
        assert_eq!(t.value_at(2.0), Some(150.0));
        assert_eq!(t.value_at(3.0), Some(200.0));
        assert_eq!(t.value_at(3.5), Some(125.0));
        assert_eq!(t.value_at(9.0), Some(50.0));
        assert_eq!(tier(&[]).value_at(1.0), None);
    }

    #[test]
    fn area_is_exact_for_piecewise_lines() {
        let t = tier(&[(1.0, 100.0), (3.0, 200.0), (4.0, 50.0)]);
        assert_eq!(t.area(0.0, 1.0), Some(100.0));
        assert_eq!(t.area(0.0, 5.0), Some(100.0 + 300.0 + 125.0 + 50.0));
        assert_eq!(t.area(1.5, 2.5), Some(150.0));
        assert_eq!(t.area(4.0, 6.0), Some(100.0));
        assert_eq!(t.mean_of_curve(1.0, 3.0), Some(150.0));
        assert_eq!(tier(&[]).area(0.0, 1.0), None);
    }

    #[test]
    fn mean_of_points_counts_the_edges() {
        let t = tier(&[(1.0, 100.0), (3.0, 200.0), (4.0, 60.0)]);
        assert_eq!(t.mean_of_points(1.0, 4.0), Some(120.0));
        assert_eq!(t.mean_of_points(1.5, 2.5), None);
    }
}
