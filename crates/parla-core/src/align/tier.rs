//! Interval tiers while they are being made, when Praat lets them have gaps, overlaps and intervals without length:
//! fon/TextGrid.cpp, dwtools/TextGrid_extensions.cpp and sys/Collection.h, by Paul Boersma and David Weenink.
use crate::textgrid::Interval;

#[derive(Debug, Clone, PartialEq)]
pub struct IntervalTier {
    pub xmin: f64,
    pub xmax: f64,
    pub intervals: Vec<Interval>,
}

pub(super) fn interval(start: f64, end: f64, text: &str) -> Interval {
    Interval {
        start,
        end,
        text: text.to_owned(),
    }
}

impl IntervalTier {
    pub(super) fn new(xmin: f64, xmax: f64) -> Self {
        IntervalTier {
            xmin,
            xmax,
            intervals: vec![interval(xmin, xmax, "")],
        }
    }

    /// `addItem_move`: at its place in time. Nothing happens if another interval starts at the same time.
    pub(super) fn insert(&mut self, new: Interval) {
        // Not `binary_search`: Praat looks at the last and the first one before it bisects, which matters if they are
        // out of order.
        let intervals = &self.intervals;
        let start = |i: usize| intervals[i].start;
        let place = match intervals.len() {
            0 => 0,
            n if new.start > start(n - 1) => n,
            n if new.start == start(n - 1) => return,
            _ if new.start < start(0) => 0,
            n => {
                let (mut left, mut right) = (0, n - 1);
                while left + 1 < right {
                    let middle = (left + right) / 2;
                    if new.start >= start(middle) {
                        left = middle;
                    } else {
                        right = middle;
                    }
                }
                if new.start == start(left) || new.start == start(right) {
                    return;
                }
                right
            }
        };
        self.intervals.insert(place, new);
    }

    /// Ends the last interval at `time` and adds one from there to the end: `IntervalTier_addBoundaryUnsorted`.
    /// `None` if the time is not inside the tier, for which Praat gives up.
    pub(super) fn split_last(&mut self, time: f64) -> Option<&mut [Interval; 2]> {
        if !(time > self.xmin && time < self.xmax) {
            return None;
        }
        self.intervals.last_mut()?.end = time;
        self.intervals.push(interval(time, self.xmax, ""));
        self.intervals.last_chunk_mut()
    }

    /// `CollectionOf::sort`, a heap sort. Intervals that start at the same time change places in it, so it has to be
    /// this one.
    pub(super) fn sort(&mut self) {
        let a = &mut self.intervals;
        let n = a.len();
        let less = |x: &Interval, y: &Interval| x.start < y.start;
        let sift = |a: &mut [Interval], mut i: usize| {
            // Counted from 1, the children of i are 2 i and 2 i + 1.
            loop {
                let mut child = 2 * i + 1;
                if child >= a.len() {
                    break;
                }
                if child + 1 < a.len() && less(&a[child], &a[child + 1]) {
                    child += 1;
                }
                if !less(&a[i], &a[child]) {
                    break;
                }
                a.swap(i, child);
                i = child;
            }
        };
        for i in (0..n / 2).rev() {
            sift(a, i);
        }
        for end in (1..n).rev() {
            a.swap(0, end);
            sift(&mut a[..end], 0);
        }
    }

    /// `IntervalTier_timeToLowIndex`, `IntervalTier_timeToHighIndex` if `high`: of the interval with this time, which
    /// at a boundary is the later one, or the earlier one if `high`.
    pub(super) fn index_at(&self, time: f64, high: bool) -> Option<usize> {
        let (first, last) = (self.intervals.first()?, self.intervals.last()?);
        let outside = if high {
            time <= first.start || time > last.end
        } else {
            time < first.start || time >= last.end
        };
        if outside {
            return None;
        }
        let (mut left, mut right) = (0, self.intervals.len() - 1);
        while left < right {
            let middle = (left + right) / 2;
            let end = self.intervals[middle].end;
            if time > end || (time == end && !high) {
                left = middle + 1;
            } else {
                right = middle;
            }
        }
        Some(left)
    }

    /// `IntervalTier_removeLeftBoundary`: joins interval `i` to the one before it, and the texts too.
    pub(super) fn join_with_previous(&mut self, i: usize) {
        if i > 0 && i < self.intervals.len() {
            let right = self.intervals.remove(i);
            let left = &mut self.intervals[i - 1];
            left.end = right.end;
            left.text.push_str(&right.text);
        }
    }

    /// `IntervalTier_check`: every interval has a length and starts where the one before it ends.
    pub(super) fn is_in_order(&self) -> bool {
        self.intervals.iter().all(|i| i.start < i.end)
            && self.intervals.windows(2).all(|w| w[0].end == w[1].start)
    }

    /// `IntervalTier_extractPart` with the times kept.
    pub(super) fn part(&self, from: f64, to: f64) -> Self {
        let inside = |i: &&Interval| i.start < to && i.end > from;
        let clipped = |i: &Interval| interval(i.start.max(from), i.end.min(to), &i.text);
        IntervalTier {
            xmin: from,
            xmax: to,
            intervals: self.intervals.iter().filter(inside).map(clipped).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tier(starts: &[f64]) -> IntervalTier {
        let numbered = starts.iter().enumerate();
        IntervalTier {
            xmin: 0.0,
            xmax: 10.0,
            intervals: numbered
                .map(|(i, &t)| interval(t, t + 1.0, &i.to_string()))
                .collect(),
        }
    }

    #[test]
    fn sorts_as_praat_does() {
        for n in 0..40u32 {
            let starts: Vec<f64> = (0..n).map(|i| (i * 7 % 11) as f64).collect();
            let mut sorted = tier(&starts);
            sorted.sort();
            assert!(sorted.intervals.is_sorted_by_key(|i| i.start));
            assert_eq!(sorted.intervals.len(), n as usize);
        }
        // Worked out by hand with the program in Collection.h.
        let mut equal = tier(&[0.0, 1.0, 1.0, 2.0]);
        equal.sort();
        let texts: Vec<&str> = equal.intervals.iter().map(|i| &i.text[..]).collect();
        assert_eq!(texts, ["0", "2", "1", "3"]);
    }

    #[test]
    fn finds_the_interval_at_a_time() {
        let t = tier(&[0.0, 1.0, 2.0, 3.0, 4.0]);
        for (time, low, high) in [
            (-1.0, None, None),
            (0.0, Some(0), None),
            (0.5, Some(0), Some(0)),
            (2.0, Some(2), Some(1)),
            (5.0, None, Some(4)),
            (5.1, None, None),
        ] {
            assert_eq!(t.index_at(time, false), low, "{time}");
            assert_eq!(t.index_at(time, true), high, "{time}");
        }
    }

    #[test]
    fn insert_refuses_a_second_interval_at_the_same_time() {
        let mut t = tier(&[0.0, 2.0, 4.0]);
        for (start, len) in [(2.0, 3), (0.0, 3), (4.0, 3), (3.0, 4), (-1.0, 5), (9.0, 6)] {
            t.insert(interval(start, 10.0, "x"));
            assert_eq!(t.intervals.len(), len);
            assert!(t.intervals.is_sorted_by_key(|i| i.start));
        }
    }
}
