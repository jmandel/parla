//! Aligning a text with a recording as Praat's "Align interval" does: fon/TextGrid_Sound.cpp and
//! dwtools/SpeechSynthesizer_and_TextGrid.cpp, by David Weenink and Paul Boersma.
//!
//! A synthesiser speaks the text, about as fast as the speaker. Then the sound is warped onto the recording, and the
//! times of the synthesiser's words and phones with it. The synthesiser is not here: [`Recording::words_per_minute`]
//! says how fast it should speak, and [`Recording::align`] takes what it gave.
//!
//! Praat tries up to five times if the result makes no sense, and eSpeak never speaks a text twice in exactly the same
//! way. [`align`] does the same.
use crate::{
    parallel::JobReader,
    textgrid::{AnnotationTier, Interval, TextGrid},
    Error, Result, Sampled, Sound,
};
use dtw::Slope;
use silences::{SilenceSettings, Trimmed};
use tier::{interval, IntervalTier};

pub mod dtw;
pub mod mfcc;
mod reference;
pub mod silences;
mod tier;

pub use reference::{Event, EventKind, Reference, Speech};
pub use tier::IntervalTier as Tier;

/// Of the recording. dB, s.
pub const RECORDING_SILENCES: SilenceSettings = SilenceSettings {
    threshold: -30.0,
    min_silence: 0.1,
    min_sounding: 0.1,
};

/// Of the synthesised sound, in which silences are nearly digital and a final plosive is short.
pub const REFERENCE_SILENCES: SilenceSettings = SilenceSettings {
    threshold: -40.0,
    min_silence: 0.05,
    min_sounding: 0.05,
};

/// How often Praat tries.
pub const TRIES: usize = 5;

/// Words and phones with times in the recording. Each tier covers the whole range without gaps.
#[derive(Debug, Clone, PartialEq)]
pub struct Alignment {
    pub words: Vec<Interval>,
    pub phones: Vec<Interval>,
    /// Where the sound starts and ends by its loudness. Praat does not tell: it gives the silence before to the first word
    /// and the silence after to the last.
    pub sounding: (f64, f64),
}

impl Alignment {
    /// Unlike Praat: the silence before the first word and after the last one gets intervals of its own without a label,
    /// in both tiers.
    pub fn without_outer_silence(mut self) -> Alignment {
        let (from, to) = self.sounding;
        for tier in [&mut self.words, &mut self.phones] {
            if let Some(first) = tier.first_mut().filter(|i| i.start < from && from < i.end) {
                let silence = interval(first.start, from, "");
                first.start = from;
                tier.insert(0, silence);
            }
            if let Some(last) = tier.last_mut().filter(|i| i.start < to && to < i.end) {
                let silence = interval(to, last.end, "");
                last.end = to;
                tier.push(silence);
            }
        }
        self
    }
}

/// Why there is no alignment.
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub error: Error,
    /// Another synthesis of the same text may do better.
    pub again: bool,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Failure { error, again: true }
    }
}

/// The part of a recording that is to be aligned.
pub struct Recording {
    /// In the time of the whole recording.
    sound: Sound,
    trimmed: Trimmed,
}

impl Recording {
    /// `from..to` of a recording with one channel.
    pub fn new(sound: &Sound, from: f64, to: f64) -> Result<Recording> {
        if sound.channels.len() != 1 {
            // Praat gives up too.
            return Err(Error::Analysis(
                "Only a sound with one channel can be aligned. Choose a channel or mix them first."
                    .into(),
            ));
        }
        sound.check_finite()?;
        Self::whole(part(sound, from, to)?)
    }

    fn whole(sound: Sound) -> Result<Recording> {
        let trimmed = silences::trim(&sound, &RECORDING_SILENCES)?;
        if trimmed.sound.axis.nx == 0 {
            return Err(Error::Analysis("There is no sound here.".into()));
        }
        Ok(Recording { sound, trimmed })
    }

    /// From what [`job`] gives.
    pub fn from_job(job: &[f64]) -> Result<Recording> {
        let mut job = JobReader(job);
        let axis = Sampled {
            xmin: job.number()?,
            xmax: job.number()?,
            nx: job.count()?,
            dx: job.number()?,
            x1: job.number()?,
        };
        let samples = job.numbers(axis.nx)?.to_vec();
        let valid = axis.nx > 0 && axis.dx > 0.0 && axis.xmax > axis.xmin && axis.x1.is_finite();
        if !valid || !job.0.is_empty() {
            return Err(JobReader::malformed());
        }
        let sound = Sound {
            axis,
            channels: vec![samples],
        };
        sound.check_finite()?;
        Self::whole(sound)
    }

    fn sample_rate(&self) -> f64 {
        // Rounded, as Praat gives it to the synthesiser.
        self.sound.sample_rate().round()
    }

    /// Without the silence before and after.
    pub fn trimmed(&self) -> &Trimmed {
        &self.trimmed
    }

    /// The speaking rate that the synthesiser should have: the mean of that by words and that by characters. eSpeak
    /// itself limits it to 80 to 450. An error if there is no text.
    pub fn words_per_minute(&self, text: &str) -> Result<i32> {
        let words = text.split_whitespace().count();
        if words == 0 {
            return Err(Error::Setting("There is no text to align.".into()));
        }
        let axis = &self.trimmed.sound.axis;
        let duration = axis.xmax - axis.xmin;
        let by_words = 60.0 * words as f64 / duration;
        let by_characters = 60.0 * (text.chars().count() as f64 / 5.0) / duration;
        Ok((0.5 * (by_words + by_characters)).floor() as i32)
    }

    /// Of `text` as the synthesiser spoke it.
    pub fn align(&self, text: &str, speech: &Speech) -> std::result::Result<Alignment, Failure> {
        let reference = Reference::new(speech, text, self.sample_rate())?;
        self.align_with(&reference)
    }

    /// With a reference that has the sampling frequency of the recording.
    pub fn align_with(&self, reference: &Reference) -> std::result::Result<Alignment, Failure> {
        let tiers = self.warped(reference)?;
        self.tidy(tiers)
    }

    fn warp_and_tiers(&self, reference: &Reference) -> Result<(dtw::Warp, [IntervalTier; 4])> {
        let trimmed = silences::trim(&reference.sound, &REFERENCE_SILENCES)?;
        let duration = |sound: &Sound| sound.axis.xmax - sound.axis.xmin;
        let ratio = duration(&self.trimmed.sound) / duration(&trimmed.sound);
        let ratio = if ratio > 1.0 { ratio } else { 1.0 / ratio };
        let slope = match ratio {
            r if r < 1.5 => Slope::TwoThirds,
            r if r < 2.0 => Slope::Half,
            r if r < 3.0 => Slope::Third,
            _ => Slope::Free,
        };
        let mfcc = |sound: &Sound| mfcc::analyse(sound, 0.02, 0.005);
        let mine = mfcc(self.trimmed.or(&self.sound))?;
        let warp = dtw::warp(&mine, &mfcc(trimmed.or(&reference.sound))?, slope)?;
        let tiers = if trimmed.is_shorter_than(&reference.sound) {
            let part = |tier: &IntervalTier| tier.part(trimmed.from, trimmed.to);
            reference.tiers.each_ref().map(part)
        } else {
            reference.tiers.clone()
        };
        Ok((warp, tiers))
    }

    /// `SpeechSynthesizer_Sound_TextInterval_align`.
    fn warped(&self, reference: &Reference) -> Result<[IntervalTier; 4]> {
        let axis = &self.sound.axis;
        let precision = axis.dx;
        let (warp, mut tiers) = self.warp_and_tiers(reference)?;
        for tier in &mut tiers {
            warp_tier(tier, &warp, precision)?;
        }
        if self.trimmed.is_shorter_than(&self.sound) {
            for tier in &mut tiers {
                if self.trimmed.from > axis.xmin && axis.xmin < tier.xmin {
                    let start = tier.intervals.first().map_or(tier.xmin, |i| i.start);
                    tier.insert(interval(axis.xmin, start, ""));
                    tier.xmin = axis.xmin;
                }
                let is_early = self.trimmed.to < axis.xmax || tier.xmax < axis.xmax;
                if is_early && axis.xmax > tier.xmax {
                    let end = tier.intervals.last().map_or(tier.xmax, |i| i.end);
                    tier.insert(interval(end, axis.xmax, ""));
                    tier.xmax = axis.xmax;
                }
            }
        }
        Ok(tiers)
    }

    /// The cleaning up in `TextGrid_anySound_alignInterval`.
    fn tidy(&self, tiers: [IntervalTier; 4]) -> std::result::Result<Alignment, Failure> {
        let (xmin, xmax) = (self.sound.axis.xmin, self.sound.axis.xmax);
        let [_, _, mut words, mut phones] = tiers;
        let out_of_order = |what: &str, again: bool| {
            Failure {
            error: Error::Analysis(format!(
                "The {what} could not be aligned: some got no time at all. Does the text match the sound?"
            )),
            again,
        }
        };
        for tier in [&mut words, &mut phones] {
            tier.xmax = xmax;
            if let Some(last) = tier.intervals.last_mut() {
                last.end = xmax;
            }
        }
        let stretch = |tier: &mut IntervalTier| {
            if let Some(first) = tier.intervals.first_mut() {
                first.start = xmin;
            }
            if let Some(last) = tier.intervals.last_mut() {
                last.end = xmax;
            }
        };
        if !words.is_in_order() {
            return Err(out_of_order("words", true));
        }
        remove_empty(&mut words, None);
        stretch(&mut words);
        if !words.is_in_order() {
            return Err(out_of_order("words", false));
        }
        if !phones.is_in_order() {
            return Err(out_of_order("phones", false));
        }
        remove_empty(&mut phones, Some(&words));
        stretch(&mut phones);
        if !phones.is_in_order() {
            return Err(out_of_order("phones", false));
        }
        Ok(Alignment {
            words: words.intervals,
            phones: phones.intervals,
            sounding: (self.trimmed.from, self.trimmed.to),
        })
    }
}

/// Aligns with one synthesis after the other. `speak` gets the text and the speaking rate in words per minute and must
/// go on from where eSpeak was, so that each synthesis differs a little.
pub fn align(
    recording: &Recording,
    text: &str,
    mut speak: impl FnMut(&str, i32) -> Result<Speech>,
) -> Result<Alignment> {
    let rate = recording.words_per_minute(text)?;
    let mut tries = 1;
    loop {
        match recording.align(text, &speak(text, rate)?) {
            Ok(alignment) => return Ok(alignment),
            Err(failure) if !failure.again || tries == TRIES => return Err(failure.error),
            Err(_) => tries += 1,
        }
    }
}

/// Everything that [`Recording::from_job`] needs of `from..to`, so that the alignment can go on in a program or worker that
/// has no recordings (docs/SPEC.md, "Several cores"). Of several channels, the mean, though Praat refuses these.
pub fn job(sound: &Sound, from: f64, to: f64) -> Result<Vec<f64>> {
    let part = part(sound, from, to)?;
    let axis = part.axis;
    let mut job = vec![axis.xmin, axis.xmax, axis.nx as f64, axis.dx, axis.x1];
    job.extend((0..axis.nx).map(|i| part.mono(i)));
    Ok(job)
}

/// `Sound_extractPart`, with the times of the recording.
fn part(sound: &Sound, from: f64, to: f64) -> Result<Sound> {
    let axis = &sound.axis;
    let (from, to) = axis
        .part(from, to)
        .ok_or_else(|| Error::Setting("The interval lies outside the recording.".into()))?;
    let samples = axis.window(from, to);
    if samples.is_empty() {
        return Err(Error::Analysis("There is no sound here.".into()));
    }
    let mut part = sound.clone();
    part.axis.xmin = from;
    part.axis.xmax = to;
    part.axis.nx = samples.len();
    part.axis.x1 = axis.x(samples.start);
    for channel in &mut part.channels {
        *channel = channel[samples.clone()].to_vec();
    }
    Ok(part)
}

/// `DTW_IntervalTier_to_IntervalTier`.
fn warp_tier(tier: &mut IntervalTier, warp: &dtw::Warp, precision: f64) -> Result<()> {
    let is_of = |axis: &crate::Sampled| {
        (axis.xmin - tier.xmin).abs() <= precision && (axis.xmax - tier.xmax).abs() <= precision
    };
    // Praat looks at the other sound first: two sounds with the same start and end are exchanged.
    let from_y = is_of(&warp.y);
    if !from_y && !is_of(&warp.x) {
        return Err(Error::Analysis(
            "The labels do not fit the synthesised sound.".into(),
        ));
    }
    let to = if from_y { &warp.x } else { &warp.y };
    let time = |t: f64| if from_y { warp.x_at(t) } else { warp.y_at(t) };
    let mut start = to.xmin;
    for interval in &mut tier.intervals {
        interval.start = start;
        interval.end = time(interval.end);
        start = interval.end;
    }
    (tier.xmin, tier.xmax) = (to.xmin, to.xmax);
    match tier.intervals.last_mut() {
        Some(last) => {
            last.end = to.xmax;
            if last.start < last.end {
                return Ok(());
            }
        }
        None => return Ok(()),
    }
    Err(Error::Analysis(
        "The end of the text could not be aligned.".into(),
    ))
}

/// `IntervalTier_removeEmptyIntervals`: the neighbours take the place of a pause, up to the middle or to a boundary of
/// `boss` in it.
fn remove_empty(tier: &mut IntervalTier, boss: Option<&IntervalTier>) {
    for i in (1..tier.intervals.len()).rev() {
        if tier.intervals[i].text.is_empty() && tier.intervals[i - 1].text.is_empty() {
            tier.join_with_previous(i);
        }
    }
    if tier.intervals.len() >= 2 && tier.intervals[0].text.is_empty() {
        tier.join_with_previous(1);
    }
    if tier.intervals.len() >= 2 && tier.intervals.last().is_some_and(|i| i.text.is_empty()) {
        tier.join_with_previous(tier.intervals.len() - 1);
    }
    for i in (1..tier.intervals.len().saturating_sub(1)).rev() {
        if !tier.intervals[i].text.is_empty() {
            continue;
        }
        let pause = tier.intervals.remove(i);
        let middle = 0.5 * (pause.start + pause.end);
        let boundary = boss
            .and_then(|boss| Some(boss.intervals[boss.index_at(pause.end, false)?].start))
            .filter(|&t| t > pause.start && t < pause.end)
            .unwrap_or(middle);
        tier.intervals[i - 1].end = boundary;
        tier.intervals[i].start = boundary;
    }
}

/// Puts the words and phones of an interval into a TextGrid as Praat does: in tiers named after that of the text,
/// with "/word" and "/phon", which are added below it unless they exist. What they had in this interval goes.
/// Without an alignment, that is all.
pub fn insert(
    grid: &mut TextGrid,
    tier: usize,
    index: usize,
    alignment: Option<&Alignment>,
) -> Result<()> {
    let setting = |message: &str| Err(Error::Setting(message.into()));
    let Some(AnnotationTier::Intervals { name, intervals }) = grid.tiers.get(tier) else {
        return setting("There is no interval tier with this number.");
    };
    let Some(text) = intervals.get(index) else {
        return setting("There is no interval with this number.");
    };
    if name.contains('/') {
        return setting("The name of the tier already has a slash (\"/\"): it seems to be a tier of words or phones itself.");
    }
    let (start, end) = (text.start, text.end);
    let names = ["/word", "/phon"].map(|ending| format!("{name}{ending}"));
    let is_taken = |t: &AnnotationTier| matches!(t, AnnotationTier::Points { name, .. } if names.contains(name));
    if grid.tiers.iter().any(is_taken) {
        return setting("There is a point tier with the name that the tier of words or phones should have. Rename it first.");
    }
    let parts = alignment.map(|a| [&a.words, &a.phones]);
    let mut above = tier;
    for (i, name) in names.into_iter().enumerate() {
        let existing = grid.tiers.iter().position(|t| match t {
            AnnotationTier::Intervals { name: other, .. }
            | AnnotationTier::Points { name: other, .. } => *other == name,
        });
        let place = existing.unwrap_or(above + 1);
        if existing.is_none() {
            let intervals = vec![interval(grid.xmin, grid.xmax, "")];
            let new = AnnotationTier::Intervals { name, intervals };
            grid.tiers.insert(place, new);
        }
        above = place;
        let AnnotationTier::Intervals { intervals, .. } = &mut grid.tiers[place] else {
            continue; // cannot be
        };
        let new = parts.map(|parts| parts[i].clone());
        replace(
            intervals,
            start,
            end,
            new.unwrap_or_else(|| vec![interval(start, end, "")]),
        );
    }
    Ok(())
}

/// Replaces what is between two times. Of an interval that is cut, the text stays with the part before the start, or
/// after the end.
fn replace(intervals: &mut Vec<Interval>, start: f64, end: f64, new: Vec<Interval>) {
    let mut before: Vec<Interval> = Vec::new();
    let mut after: Vec<Interval> = Vec::new();
    for old in intervals.drain(..) {
        if old.start < start {
            // One that goes on after the end leaves its text here only.
            if old.end > end {
                after.push(interval(end, old.end, ""));
            }
            before.push(interval(old.start, old.end.min(start), &old.text));
        } else if old.end > end {
            after.push(interval(old.start.max(end), old.end, &old.text));
        }
    }
    intervals.extend(before.into_iter().chain(new).chain(after));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> TextGrid {
        let tier = |name: &str, times: &[f64], texts: &[&str]| AnnotationTier::Intervals {
            name: name.into(),
            intervals: (0..texts.len())
                .map(|i| interval(times[i], times[i + 1], texts[i]))
                .collect(),
        };
        TextGrid {
            xmin: 0.0,
            xmax: 3.0,
            tiers: vec![
                tier("s", &[0.0, 1.0, 2.0, 3.0], &["", "a b", "c"]),
                tier("s/phon", &[0.0, 0.5, 3.0], &["old", "long"]),
                tier("other", &[0.0, 3.0], &["x"]),
            ],
        }
    }

    fn alignment() -> Alignment {
        Alignment {
            words: vec![interval(1.0, 1.5, "a"), interval(1.5, 2.0, "b")],
            phones: vec![interval(1.0, 2.0, "x")],
            sounding: (1.25, 1.75),
        }
    }

    fn tier(grid: &TextGrid, i: usize) -> (String, String) {
        match &grid.tiers[i] {
            AnnotationTier::Intervals { name, intervals } => {
                let list = intervals.iter().map(|i| format!("{}{}", i.start, i.text));
                (name.clone(), list.collect::<Vec<_>>().join(" "))
            }
            AnnotationTier::Points { name, .. } => (name.clone(), String::new()),
        }
    }

    #[test]
    fn goes_into_the_tiers_where_praat_puts_it() {
        let mut grid = grid();
        insert(&mut grid, 0, 1, Some(&alignment())).unwrap();
        assert_eq!(grid.tiers.len(), 4);
        assert_eq!(tier(&grid, 1), ("s/word".into(), "0 1a 1.5b 2".into()));
        // What an interval had before goes, except outside: there the text stays before the start.
        assert_eq!(
            tier(&grid, 2),
            ("s/phon".into(), "0old 0.5long 1x 2".into())
        );
        // Without a text there is only an empty interval.
        insert(&mut grid, 0, 1, None).unwrap();
        assert_eq!(tier(&grid, 1).1, "0 1 2");
        assert!(insert(&mut grid, 1, 0, None).is_err()); // has a slash
        assert!(insert(&mut grid, 0, 3, None).is_err());
        assert!(insert(&mut grid, 9, 0, None).is_err());
    }

    #[test]
    fn the_silence_outside_can_be_separate() {
        let ours = alignment().without_outer_silence();
        let texts = |tier: &[Interval]| tier.iter().map(|i| i.text.clone()).collect::<Vec<_>>();
        assert_eq!(texts(&ours.words), ["", "a", "b", ""]);
        assert_eq!(texts(&ours.phones), ["", "x", ""]);
        assert_eq!((ours.words[1].start, ours.words[2].end), (1.25, 1.75));
        assert_eq!((ours.words[0].start, ours.words[3].end), (1.0, 2.0));
        let mut all = alignment();
        all.sounding = (1.0, 2.0);
        assert_eq!(all.clone().without_outer_silence(), all);
    }

    #[test]
    fn unusual_input_gives_a_result_or_an_error() {
        let event = |kind, position, ms, name: &[u8]| {
            let mut bytes = [0; 8];
            bytes[..name.len()].copy_from_slice(name);
            Event::new(kind, position, ms, bytes).unwrap()
        };
        let speeches: Vec<Speech> = [
            vec![],
            vec![event(7, 1, 0, b"")],
            vec![
                event(7, -5, -5, b"a"),
                event(1, 900, 900_000, b""),
                event(5, 0, 1, b""),
            ],
            vec![
                event(2, 1, 0, b""),
                event(1, 1, 0, b""),
                event(7, 1, 0, b"a"),
                event(5, 2, 90, b""),
            ],
        ]
        .into_iter()
        .flat_map(|events| {
            [0, 1, 700, 1500, 9000].map(|n| Speech {
                sample_rate: 22050.0,
                samples: (0..n).map(|i| (i * 7919 % 20011) as i16).collect(),
                events: events.clone(),
            })
        })
        .collect();
        for rate in [900.0, 2000.0, 8000.0, 22050.0, 96000.0] {
            for n in [0, 1, 500, 700, 5000] {
                for sound in [vec![0.0; n], (0..n).map(|i| (i as f64).sin()).collect()] {
                    let sound = Sound::new(rate, vec![sound]);
                    for (from, to) in [(0.0, 0.0), (0.01, 0.0101), (5.0, 6.0), (f64::NAN, 1.0)] {
                        let Ok(recording) = Recording::new(&sound, from, to) else {
                            continue;
                        };
                        assert!(recording.words_per_minute(" \n").is_err());
                        for speech in &speeches {
                            if let Ok(ours) = recording.align("a", speech) {
                                assert!(ours.words.iter().all(|i| i.start < i.end));
                            }
                        }
                        let job = job(&sound, from, to).unwrap();
                        let same = Recording::from_job(&job).unwrap();
                        assert_eq!(same.trimmed, recording.trimmed);
                    }
                }
            }
        }
        for job in [
            &[][..],
            &[0.0; 4],
            &[0.0, 1.0, 3.0, 0.3, 0.1, 1.0],
            &[f64::NAN; 9],
        ] {
            assert!(Recording::from_job(job).is_err());
        }
    }
}
