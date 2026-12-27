//! Annotation and times after a step on the sound. `TextGrid_extractPart` and `TextGrids_concatenate` (fon/TextGrid.cpp,
//! by Paul Boersma; dwtools/TextGrid_extensions.cpp, by David Weenink) give the rules.
use super::{Content, TimeChange};
use crate::{
    textgrid::{AnnotationTier, Interval, Point, TextGrid},
    Error, Result,
};
use serde::Serialize;

/// The edges of a change lie between two samples, and those of labels where a person put them. So those that are closer
/// to each other than this (seconds) are the same; otherwise a cut word would leave a splinter with its label.
const SAME: f64 = 1e-4;

/// A label that has no place any more.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lost {
    /// Name of the tier.
    pub tier: String,
    pub text: String,
    pub start: f64,
    pub end: f64,
}

/// `TextGrid_extractPart`, with times from 0. A part that is not in the annotation is an error.
pub fn extract_part(grid: &TextGrid, from: f64, to: f64) -> Result<TextGrid> {
    if !(from < to && from < grid.xmax && to > grid.xmin) {
        return Err(Error::Setting(
            "This stretch is not in the annotation.".into(),
        ));
    }
    let (from, to) = (from.max(grid.xmin), to.min(grid.xmax));
    let shifted = |t: f64| if t == from { 0.0 } else { t - from };
    let tier = |tier: &AnnotationTier| match tier {
        AnnotationTier::Intervals { name, intervals } => {
            let inside = intervals.iter().filter(|i| i.start < to && i.end > from);
            AnnotationTier::Intervals {
                name: name.clone(),
                intervals: inside
                    .map(|i| Interval {
                        start: shifted(i.start.max(from)),
                        end: shifted(i.end.min(to)),
                        text: i.text.clone(),
                    })
                    .collect(),
            }
        }
        AnnotationTier::Points { name, points } => {
            let inside = points.iter().filter(|p| (from..=to).contains(&p.time));
            AnnotationTier::Points {
                name: name.clone(),
                points: inside
                    .map(|p| Point {
                        time: shifted(p.time),
                        text: p.text.clone(),
                    })
                    .collect(),
            }
        }
    };
    Ok(TextGrid {
        xmin: 0.0,
        xmax: shifted(to),
        tiers: grid.tiers.iter().map(tier).collect(),
    })
}

/// `TextGrids_concatenate`: the result starts at 0, with the names of the tiers of the first.
pub fn concatenate(grids: &[TextGrid]) -> Result<TextGrid> {
    let Some((first, others)) = grids.split_first() else {
        return Err(Error::Setting("There is nothing to join.".into()));
    };
    let mut joined = first.clone();
    for grid in others {
        if grid.tiers.len() != joined.tiers.len() {
            return Err(Error::Setting(
                "To join annotations, their numbers of tiers should be equal.".into(),
            ));
        }
        let xmax = joined.xmax + (grid.xmax - grid.xmin);
        for (tier, added) in joined.tiers.iter_mut().zip(&grid.tiers) {
            let shift = joined.xmax - grid.xmin;
            match (tier, added) {
                (
                    AnnotationTier::Intervals { intervals, .. },
                    AnnotationTier::Intervals {
                        intervals: added, ..
                    },
                ) => {
                    let mut start = joined.xmax;
                    for interval in added {
                        let end = interval.end + shift;
                        if start < end {
                            let text = interval.text.clone();
                            intervals.push(Interval { start, end, text });
                            start = end;
                        }
                    }
                    if let Some(last) = intervals.last_mut() {
                        last.end = xmax;
                    }
                }
                (
                    AnnotationTier::Points { points, .. },
                    AnnotationTier::Points { points: added, .. },
                ) => points.extend(added.iter().map(|p| Point {
                    time: p.time + shift,
                    text: p.text.clone(),
                })),
                _ => {
                    return Err(Error::Setting(
                        "To join annotations, their tiers should be of the same kinds.".into(),
                    ))
                }
            }
        }
        joined.xmax = xmax;
    }
    let from = joined.xmin;
    if from != 0.0 {
        move_times(&mut joined, |t| if t == from { 0.0 } else { t - from });
    }
    Ok(joined)
}

fn move_times(grid: &mut TextGrid, new: impl Fn(f64) -> f64) {
    grid.xmin = new(grid.xmin);
    grid.xmax = new(grid.xmax);
    for tier in &mut grid.tiers {
        match tier {
            AnnotationTier::Intervals { intervals, .. } => {
                for i in intervals {
                    (i.start, i.end) = (new(i.start), new(i.end));
                }
            }
            AnnotationTier::Points { points, .. } => {
                points.iter_mut().for_each(|p| p.time = new(p.time));
            }
        }
    }
}

/// Times after some changes; `None` for those that are gone.
pub fn follow_time(time: f64, changes: &[TimeChange]) -> Option<f64> {
    changes.iter().try_fold(time, |t, change| {
        let TimeChange {
            from, to, duration, ..
        } = *change;
        match change.content {
            _ if t.is_nan() => None,
            _ if t <= from => Some(t),
            _ if t >= to => Some(from + duration + (t - to)),
            Content::Stretched => Some(from + (t - from) * (duration / (to - from))),
            Content::New => None,
        }
    })
}

/// The annotation after some changes, and the labels that they removed. `inserted` belongs to what the last of them
/// put in; its tiers go to those of the same name and kind.
///
/// It is what "Extract part" and "Concatenate" would make, except that an interval stays one if a cut or an insertion went
/// through it: Praat would give both halves the label.
pub fn follow(
    grid: &TextGrid,
    changes: &[TimeChange],
    inserted: Option<&TextGrid>,
) -> Result<(TextGrid, Vec<Lost>)> {
    let mut grid = grid.clone();
    let mut lost = Vec::new();
    for (i, change) in changes.iter().enumerate() {
        let valid = change.from.is_finite() && change.to >= change.from && change.to.is_finite();
        if !(valid && change.duration >= 0.0 && change.duration.is_finite()) {
            return Err(Error::Setting("This is not a change of time.".into()));
        }
        match change.content {
            Content::Stretched => stretch(&mut grid, change),
            Content::New => {
                let inserted = inserted.filter(|_| i + 1 == changes.len());
                grid = replace(&grid, change, inserted, &mut lost)?;
            }
        }
    }
    Ok((grid, lost))
}

fn stretch(grid: &mut TextGrid, change: &TimeChange) {
    let end = grid.xmax;
    let last = end - change.to < SAME;
    move_times(grid, |t| {
        if last && t == end {
            return change.from + change.duration;
        }
        // Every time stays.
        follow_time(t, std::slice::from_ref(change)).unwrap_or(t)
    });
}

fn replace(
    grid: &TextGrid,
    change: &TimeChange,
    inserted: Option<&TextGrid>,
    lost: &mut Vec<Lost>,
) -> Result<TextGrid> {
    let near = |t: f64, edge: f64| (t - edge).abs() < SAME;
    // The edges of the annotation itself count as those of the sound.
    let within = |t: f64| match t {
        t if t < grid.xmin || near(t, grid.xmin) => grid.xmin,
        t if t > grid.xmax || near(t, grid.xmax) => grid.xmax,
        t => t,
    };
    let (from, to) = (within(change.from), within(change.to));
    let snapped = |t: f64| match t {
        t if near(t, from) => from,
        t if near(t, to) => to,
        t => t,
    };
    let mut parts = Vec::new();
    let mut before = Vec::new();
    let mut after = Vec::new();
    let mut between = Vec::new();
    // For each interval tier, the interval that goes on over the change.
    let mut through = Vec::new();
    for tier in &grid.tiers {
        match tier {
            AnnotationTier::Intervals { name, intervals } => {
                let mut own = intervals.clone();
                for i in &mut own {
                    (i.start, i.end) = (snapped(i.start), snapped(i.end));
                }
                own.retain(|i| i.start < i.end);
                through.push(own.iter().any(|i| i.start < from && i.end > to));
                for i in own
                    .iter()
                    .filter(|i| from < to && i.start >= from && i.end <= to)
                {
                    lose(lost, name, &i.text, i.start, i.end);
                }
                let part = |clip: &dyn Fn(&Interval) -> (f64, f64)| {
                    let clipped = own.iter().map(|i| {
                        let (start, end) = clip(i);
                        Interval {
                            start,
                            end,
                            text: i.text.clone(),
                        }
                    });
                    AnnotationTier::Intervals {
                        name: name.clone(),
                        intervals: clipped.filter(|i| i.start < i.end).collect(),
                    }
                };
                before.push(part(&|i| (i.start, i.end.min(from))));
                after.push(part(&|i| (i.start.max(to), i.end)));
            }
            AnnotationTier::Points { name, points } => {
                through.push(false);
                let mut sides = [Vec::new(), Vec::new()];
                for p in points {
                    // One at an edge of the change stays, on its side.
                    let time = snapped(p.time);
                    if time > from && time < to {
                        lose(lost, name, &p.text, p.time, p.time);
                        continue;
                    }
                    let text = p.text.clone();
                    sides[usize::from(time > from)].push(Point { time, text });
                }
                for (points, all) in sides.into_iter().zip([&mut before, &mut after]) {
                    let name = name.clone();
                    all.push(AnnotationTier::Points { name, points });
                }
            }
        }
    }
    let mut used = Vec::new();
    for (tier, through) in grid.tiers.iter().zip(&mut through) {
        let same = |other: &&AnnotationTier| {
            other.name() == tier.name() && other.has_intervals() == tier.has_intervals()
        };
        let place = inserted.and_then(|grid| grid.tiers.iter().position(|other| same(&other)));
        let new = place.zip(inserted).map(|(place, inserted)| {
            used.push(place);
            fitted(&inserted.tiers[place], inserted.xmin, change.duration)
        });
        // A label inside another one divides it.
        *through &= new.as_ref().is_none_or(AnnotationTier::is_blank);
        let blank = || match tier {
            AnnotationTier::Intervals { name, .. } => AnnotationTier::Intervals {
                name: name.clone(),
                intervals: vec![Interval {
                    start: 0.0,
                    end: change.duration,
                    text: String::new(),
                }],
            },
            AnnotationTier::Points { name, .. } => AnnotationTier::Points {
                name: name.clone(),
                points: Vec::new(),
            },
        };
        between.push(new.unwrap_or_else(blank));
    }
    for (i, tier) in inserted.iter().flat_map(|g| g.tiers.iter().enumerate()) {
        if !used.contains(&i) {
            tier.labels()
                .for_each(|(text, start, end)| lose(lost, tier.name(), text, start, end));
        }
    }
    for (xmin, xmax, tiers) in [
        (grid.xmin, from, before),
        (0.0, change.duration, between),
        (to, grid.xmax, after),
    ] {
        if xmin < xmax {
            parts.push(TextGrid { xmin, xmax, tiers });
        }
    }
    let mut joined = concatenate(&parts)?;
    // The first part may be missing.
    let start = if grid.xmin < from {
        from - grid.xmin
    } else {
        0.0
    };
    let end = start + change.duration;
    for (tier, through) in joined.tiers.iter_mut().zip(through) {
        if let (AnnotationTier::Intervals { intervals, .. }, true) = (tier, through) {
            let first = intervals.iter().position(|i| near(i.end, start));
            let last = intervals.iter().rposition(|i| near(i.start, end));
            if let (Some(first), Some(last)) = (first, last) {
                intervals[first].end = intervals[last].end;
                intervals.drain(first + 1..=last);
            }
        }
    }
    if grid.xmin != 0.0 {
        move_times(&mut joined, |t| t + grid.xmin);
    }
    Ok(joined)
}

fn lose(lost: &mut Vec<Lost>, tier: &str, text: &str, start: f64, end: f64) {
    if !text.trim().is_empty() {
        lost.push(Lost {
            tier: tier.to_owned(),
            text: text.to_owned(),
            start,
            end,
        });
    }
}

/// From 0 to `duration`, however long it was.
fn fitted(tier: &AnnotationTier, xmin: f64, duration: f64) -> AnnotationTier {
    let mut tier = tier.clone();
    let time = |t: f64| (t - xmin).clamp(0.0, duration);
    match &mut tier {
        AnnotationTier::Intervals { intervals, .. } => {
            for i in intervals.iter_mut() {
                (i.start, i.end) = (time(i.start), time(i.end));
            }
            intervals.retain(|i| i.start < i.end);
            match intervals.last_mut() {
                Some(last) if duration - last.end < SAME => last.end = duration,
                last => {
                    let start = last.map_or(0.0, |last| last.end);
                    intervals.push(Interval {
                        start,
                        end: duration,
                        text: String::new(),
                    });
                }
            }
        }
        AnnotationTier::Points { points, .. } => {
            points.iter_mut().for_each(|p| p.time = time(p.time));
        }
    }
    tier
}

impl AnnotationTier {
    fn name(&self) -> &str {
        match self {
            AnnotationTier::Intervals { name, .. } | AnnotationTier::Points { name, .. } => name,
        }
    }

    fn has_intervals(&self) -> bool {
        matches!(self, AnnotationTier::Intervals { .. })
    }

    /// Text, start and end.
    fn labels(&self) -> Box<dyn Iterator<Item = (&str, f64, f64)> + '_> {
        match self {
            AnnotationTier::Intervals { intervals, .. } => {
                Box::new(intervals.iter().map(|i| (i.text.as_str(), i.start, i.end)))
            }
            AnnotationTier::Points { points, .. } => {
                Box::new(points.iter().map(|p| (p.text.as_str(), p.time, p.time)))
            }
        }
    }

    fn is_blank(&self) -> bool {
        self.labels().all(|(text, ..)| text.trim().is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(words: &[(&str, f64)], points: &[(&str, f64)]) -> TextGrid {
        let mut start = 0.0;
        let intervals = words.iter().map(|&(text, end)| Interval {
            start: std::mem::replace(&mut start, end),
            end,
            text: text.into(),
        });
        TextGrid {
            tiers: vec![
                AnnotationTier::Intervals {
                    name: "words".into(),
                    intervals: intervals.collect(),
                },
                AnnotationTier::Points {
                    name: "tones".into(),
                    points: points
                        .iter()
                        .map(|&(text, time)| Point {
                            time,
                            text: text.into(),
                        })
                        .collect(),
                },
            ],
            xmin: 0.0,
            xmax: words.last().unwrap().1,
        }
    }

    fn new(from: f64, to: f64, duration: f64) -> TimeChange {
        TimeChange {
            from,
            to,
            duration,
            content: Content::New,
        }
    }

    /// Edges of labels go to those of the change, at most 0.00003 s away in these tests.
    fn same(a: &TextGrid, b: &TextGrid) {
        let times = |g: &TextGrid| -> Vec<(String, f64, f64)> {
            let labels = g.tiers.iter().flat_map(|t| t.labels());
            labels.map(|(t, a, b)| (t.to_owned(), a, b)).collect()
        };
        let (x, y) = (times(a), times(b));
        assert_eq!(x.len(), y.len(), "{x:?} {y:?}");
        for (x, y) in x.iter().zip(&y) {
            let close = (x.1 - y.1).abs() < 3e-5 && (x.2 - y.2).abs() < 3e-5;
            assert!(x.0 == y.0 && close, "{x:?} {y:?}");
        }
        assert!((a.xmax - b.xmax).abs() < 3e-5);
    }

    #[test]
    fn a_cut() {
        let g = grid(
            &[("a", 1.0), ("b", 2.0), ("c", 3.0)],
            &[("H", 0.5), ("L", 1.5), ("%", 2.0)],
        );
        // Exactly one word, with edges between samples.
        let (after, lost) = follow(&g, &[new(1.00001, 1.99999, 0.0)], None).unwrap();
        same(
            &after,
            &grid(&[("a", 1.0), ("c", 2.0)], &[("H", 0.5), ("%", 1.0)]),
        );
        let names: Vec<&str> = lost.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(names, ["b", "L"]);
        assert!((lost[0].start - 1.0).abs() < 3e-5 && lost[0].tier == "words");
        // Inside one word, which stays one; and from one into another.
        let (after, lost) = follow(&g, &[new(1.2, 1.4, 0.0)], None).unwrap();
        same(
            &after,
            &grid(
                &[("a", 1.0), ("b", 1.8), ("c", 2.8)],
                &[("H", 0.5), ("L", 1.3), ("%", 1.8)],
            ),
        );
        assert!(lost.is_empty());
        let (after, lost) = follow(&g, &[new(0.8, 2.5, 0.0)], None).unwrap();
        same(&after, &grid(&[("a", 0.8), ("c", 1.3)], &[("H", 0.5)]));
        assert_eq!(lost.len(), 3);
        // At the start and at the end, whose times differ a little from those of the sound.
        let (after, _) = follow(&g, &[new(2.0, 3.00003, 0.0), new(0.0, 1.0, 0.0)], None).unwrap();
        same(&after, &grid(&[("b", 1.0)], &[("L", 0.5), ("%", 1.0)]));
    }

    #[test]
    fn an_insertion() {
        let g = grid(&[("a", 1.0), ("b", 2.0)], &[("H", 1.0)]);
        let (after, lost) = follow(&g, &[new(1.0, 1.0, 0.5)], None).unwrap();
        same(
            &after,
            &grid(&[("a", 1.0), ("", 1.5), ("b", 2.5)], &[("H", 1.0)]),
        );
        assert!(lost.is_empty());
        let (after, _) = follow(&g, &[new(1.5, 1.5, 0.5)], None).unwrap();
        same(&after, &grid(&[("a", 1.0), ("b", 2.5)], &[("H", 1.0)]));
        // With annotation of its own, over part of a word and all of another.
        let mut own = grid(&[("x", 0.2), ("", 0.4)], &[("L", 0.1)]);
        let (after, lost) = follow(&g, &[new(0.5, 2.0, 0.4)], Some(&own)).unwrap();
        same(
            &after,
            &grid(&[("a", 0.5), ("x", 0.7), ("", 0.9)], &[("L", 0.6)]),
        );
        assert_eq!(lost.len(), 2);
        // Inside a word it divides that, as Praat does.
        let (after, _) = follow(&g, &[new(1.5, 1.5, 0.4)], Some(&own)).unwrap();
        let words = [("a", 1.0), ("b", 1.5), ("x", 1.7), ("", 1.9), ("b", 2.4)];
        same(&after, &grid(&words, &[("H", 1.0), ("L", 1.6)]));
        // A tier that has no place here.
        if let AnnotationTier::Intervals { name, .. } = &mut own.tiers[0] {
            *name = "phones".into();
        }
        let (_, lost) = follow(&g, &[new(1.5, 1.5, 0.4)], Some(&own)).unwrap();
        assert_eq!((lost.len(), lost[0].text.as_str()), (1, "x"));
    }

    /// As in `IntervalTiers_append_inplace`.
    #[test]
    fn joined_tiers_have_no_empty_intervals_and_end_where_the_annotation_ends() {
        let a = grid(&[("a", 0.1), ("b", 0.3)], &[]);
        let b = grid(&[("too short", 1e-18), ("c", 0.7), ("d", 1.1)], &[]);
        let joined = concatenate(&[a.clone(), b, a]).unwrap();
        let AnnotationTier::Intervals { intervals, .. } = &joined.tiers[0] else {
            panic!()
        };
        let texts: Vec<&str> = intervals.iter().map(|i| i.text.as_str()).collect();
        assert_eq!(texts, ["a", "b", "c", "d", "a", "b"]);
        assert!(intervals.windows(2).all(|w| w[0].end == w[1].start));
        assert_eq!(intervals[5].end, joined.xmax);
        // Whatever the rounding, also when a part does not begin at 0.
        for i in 1..50 {
            let first = grid(&[("a", 0.37 * i as f64)], &[]);
            let mut second = grid(&[("b", 100.3)], &[]);
            move_times(&mut second, |t| t + 0.1 * i as f64);
            let joined = concatenate(&[first, second]).unwrap();
            let (_, _, end) = joined.tiers[0].labels().last().unwrap();
            assert_eq!(end, joined.xmax);
        }
    }

    #[test]
    fn times_and_stretches() {
        let twice = TimeChange {
            content: Content::Stretched,
            ..new(1.0, 2.0, 2.0)
        };
        let g = grid(&[("a", 1.0), ("b", 1.5), ("c", 3.0)], &[("H", 1.25)]);
        let (after, lost) = follow(&g, &[twice], None).unwrap();
        same(
            &after,
            &grid(&[("a", 1.0), ("b", 2.0), ("c", 4.0)], &[("H", 1.5)]),
        );
        assert!(lost.is_empty());
        let after = |t: f64| follow_time(t, &[new(1.0, 2.0, 0.25)]);
        assert_eq!(
            [0.5, 1.0, 1.5, 2.0, 3.0].map(after),
            [Some(0.5), Some(1.0), None, Some(1.25), Some(2.25)]
        );
        assert_eq!(follow_time(1.5, &[twice]), Some(2.0));
        assert_eq!(follow_time(f64::NAN, &[]).map(f64::is_nan), Some(true));
        assert!(follow(&g, &[new(2.0, 1.0, 0.0)], None).is_err());
        assert!(follow(&g, &[new(0.0, 3.0, 0.0)], None).is_err());
    }
}
