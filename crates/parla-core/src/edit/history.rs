//! The opened recording after some steps, with what is needed to go back and forth between them.
use super::{
    operations::{self, stretch},
    Content, Copied, End, Origin, Source, Sources, Step, TimeChange,
};
use crate::{
    analyses::Analyses,
    formant_grid::{move_formants, FormantGrid},
    long_fft::{self, too_long},
    manipulation,
    resample::{self, resample},
    tier::{Tier, TierPoint},
    Error, Result, Sampled, Sound,
};
use std::{ops::Range, rc::Rc};

/// F1 to F5: the formants that can be moved.
const MOVABLE: usize = 5;
/// Half an hour at 48 kHz.
const MOST_INSERTED: f64 = 1e8;
const MOST_RATE: f64 = 1e6;
/// As in `resample`.
const MOST_PRECISION: usize = 700;

/// What the steps removed is kept up to this number of samples: 128 MB.
const MOST_SAMPLES: usize = 1 << 24;

/// What `go_to` has to be given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Opened,
    Recording(u32),
}

/// Another recording, by the number in its `Origin`.
pub type Recordings<'a> = &'a dyn Fn(u32) -> Option<Rc<Sound>>;

pub struct Edited {
    sound: Sound,
    history: History,
}

/// The steps that a sound has, without the sound.
#[derive(Default)]
pub struct History {
    /// The steps that were done, and after these those that were taken back.
    known: Vec<Known>,
    /// How many of them the sound has.
    at: usize,
}

impl History {
    /// For a sound that has these steps, but from which there is no way back.
    pub fn of(steps: &[Step], sources: &Sources, changes: Vec<Vec<TimeChange>>) -> Self {
        let known = steps.iter().zip(changes).map(|(step, changes)| Known {
            step: step.clone(),
            source: step.source().and_then(|s| sources.get(s)).cloned(),
            changes,
            other: None,
        });
        let known: Vec<Known> = known.collect();
        History {
            at: known.len(),
            known,
        }
    }

    /// What each step did to time.
    pub fn changes(&self) -> impl Iterator<Item = &[TimeChange]> {
        self.known[..self.at].iter().map(|k| k.changes.as_slice())
    }

    /// The number of steps that are the same as those known.
    pub fn common(&self, steps: &[Step], sources: &Sources) -> usize {
        let same = |(known, step): &(&Known, &Step)| {
            known.step == **step
                && known.source.as_ref() == step.source().and_then(|s| sources.get(s))
        };
        self.known.iter().zip(steps).take_while(same).count()
    }

    /// Whether there is a way to the sound after the first of its steps.
    pub fn can_reach(&self, step: usize) -> bool {
        let (from, to) = (step.min(self.at), step.max(self.at));
        self.known[from..to].iter().all(|k| k.other.is_some())
    }
}

struct Known {
    step: Step,
    /// What the name of its source stood for.
    source: Option<Source>,
    changes: Vec<TimeChange>,
    /// To take the step back, or to do it again if it was. `None` if that would take too much memory.
    other: Option<Other>,
}

/// What the sound has on the other side of a step.
struct Other {
    axis: Sampled,
    /// Of the sound as it is now: the samples in place of which it has others.
    place: Range<usize>,
    samples: Vec<Vec<f64>>,
}

impl Edited {
    pub fn new(sound: Sound) -> Self {
        Edited {
            sound,
            history: History::default(),
        }
    }

    pub fn sound(&self) -> &Sound {
        &self.sound
    }

    pub fn into_parts(self) -> (Sound, History) {
        (self.sound, self.history)
    }

    /// From what `into_parts` gave.
    pub fn from_parts(sound: Sound, history: History) -> Self {
        Edited { sound, history }
    }

    pub fn into_sound(self) -> Sound {
        self.sound
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    /// Takes steps back and does others, until the sound is the opened recording after `steps`.
    ///
    /// If something is missing for that, it says what: call again with it. Then, and after an error, the sound is after some
    /// other steps, from which the next call goes on.
    pub fn go_to(
        &mut self,
        steps: &[Step],
        sources: &Sources,
        recordings: Recordings,
        opened: Option<Rc<Sound>>,
    ) -> Result<Option<Missing>> {
        match self.go(
            steps,
            &Surroundings {
                sources,
                recordings,
                depth: 0,
            },
            opened,
        ) {
            Ok(()) => Ok(None),
            Err(Stop::Missing(missing)) => Ok(Some(missing)),
            Err(Stop::Failed(e)) => Err(e),
        }
    }

    fn go(&mut self, steps: &[Step], around: &Surroundings, opened: Option<Rc<Sound>>) -> Done<()> {
        if around.depth > around.sources.len() {
            return failed("A copied part contains itself.");
        }
        let common = self.history.common(steps, around.sources);
        let restart = !self.history.can_reach(common);
        let first = if restart { 0 } else { common };
        // What was copied after steps that are not among these, before those are forgotten.
        let mut copied = Vec::new();
        for step in &steps[first..] {
            copied.push(match around.source(step)?.map(|source| &source.origin) {
                Some(Origin::Copy(part))
                    if part.recording.is_none() && !steps.starts_with(&part.steps) =>
                {
                    Some(self.copy(part, around, &opened)?)
                }
                _ => None,
            });
        }
        if restart {
            let opened = opened.clone().ok_or(Stop::Missing(Missing::Opened))?;
            *self = Edited::new(Rc::unwrap_or_clone(opened));
        } else {
            self.travel(common);
            if common < steps.len() {
                self.history.known.truncate(common);
            }
        }
        for (step, copied) in steps[first..].iter().zip(copied) {
            let source = around.source(step)?;
            let sound = match (source.map(|source| &source.origin), copied) {
                (None, _) => None,
                (Some(Origin::Recording { recording }), _) => Some(around.recording(*recording)?),
                (Some(_), Some(copied)) => Some(Rc::new(copied)),
                (Some(Origin::Copy(part)), None) => {
                    Some(Rc::new(self.copy(part, around, &opened)?))
                }
            };
            let sound = match (source, sound) {
                (Some(source), Some(sound)) if source.convert => {
                    Some(Rc::new(self.converted(&sound)?))
                }
                (_, sound) => sound,
            };
            self.apply(step, source, sound.as_deref())?;
        }
        Ok(())
    }

    /// Leaves the sound as it is.
    fn copy(
        &mut self,
        part: &Copied,
        around: &Surroundings,
        opened: &Option<Rc<Sound>>,
    ) -> Done<Sound> {
        let common = self.history.common(&part.steps, around.sources);
        let own = part.recording.is_none();
        let sound = if own && common == part.steps.len() && self.history.can_reach(common) {
            let now = self.history.at;
            self.travel(common);
            let sound = self.sound.part(part.from, part.to);
            self.travel(now);
            sound
        } else {
            let opened = match part.recording {
                Some(recording) => around.recording(recording)?,
                None => Rc::clone(opened.as_ref().ok_or(Stop::Missing(Missing::Opened))?),
            };
            if part.steps.is_empty() {
                opened.part(part.from, part.to)
            } else {
                let mut other = Edited::new(Sound::clone(&opened));
                let around = Surroundings {
                    depth: around.depth + 1,
                    ..*around
                };
                other.go(&part.steps, &around, Some(opened))?;
                other.sound.part(part.from, part.to)
            }
        };
        sound.map_or_else(|| failed("The copied part is empty."), Ok)
    }

    /// To a step that it can reach.
    fn travel(&mut self, step: usize) {
        while self.history.at != step {
            let back = self.history.at > step;
            let i = if back {
                self.history.at - 1
            } else {
                self.history.at
            };
            if let Some(other) = &mut self.history.known[i].other {
                other.swap(&mut self.sound);
            }
            self.history.at = if back { i } else { i + 1 };
        }
    }

    /// Drops the oldest of what was removed, if it is too much.
    fn forget_old(&mut self) {
        let mut size = 0;
        for known in self.history.known.iter_mut().rev() {
            if let Some(other) = &known.other {
                size += other.samples.iter().map(Vec::len).sum::<usize>();
            }
            if size > MOST_SAMPLES {
                known.other = None;
            }
        }
    }

    /// With the sampling frequency and the number of channels of the edited sound.
    fn converted(&self, sound: &Sound) -> Result<Sound> {
        let mut sound = resample(sound, self.sound.sample_rate(), resample::PRECISION)?;
        let wanted = self.sound.channels.len();
        match sound.channels.len() {
            n if n == wanted => {}
            1 => sound.channels = vec![sound.channels.remove(0); wanted],
            _ if wanted == 1 => sound = sound.to_mono(),
            n => {
                return Err(Error::Setting(format!(
                    "One recording has {wanted} channels and the other {n}."
                )))
            }
        }
        sound.axis.dx = self.sound.axis.dx;
        Ok(sound)
    }

    fn apply(
        &mut self,
        step: &Step,
        source: Option<&Source>,
        pasted: Option<&Sound>,
    ) -> Result<()> {
        let (other, changes) = self.effect(step, pasted)?;
        debug_assert!(self
            .sound
            .channels
            .iter()
            .all(|c| c.len() == self.sound.axis.nx));
        self.history.known.push(Known {
            step: step.clone(),
            source: source.cloned(),
            changes,
            other,
        });
        self.history.at = self.history.known.len();
        self.forget_old();
        Ok(())
    }

    /// Does the step.
    fn effect(
        &mut self,
        step: &Step,
        pasted: Option<&Sound>,
    ) -> Result<(Option<Other>, Vec<TimeChange>)> {
        let axis = self.sound.axis;
        let pasted = || pasted.ok_or_else(|| Error::Setting("There is nothing to insert.".into()));
        match step {
            Step::Cut { from, to } => {
                let place = stretch(&axis, *from, *to)?;
                self.splice(place, Vec::new())
            }
            Step::Keep { from, to } => {
                let kept = stretch(&axis, *from, *to)?;
                let mut changes = vec![
                    axis.change(kept.end..axis.nx, 0),
                    axis.change(0..kept.start, 0),
                ];
                changes.retain(|c| c.from < c.to);
                let samples = self.sound.channels.iter().map(|c| c[kept.clone()].to_vec());
                let samples = samples.collect();
                let axis = Sampled::from_zero(kept.len(), axis.dx);
                Ok((self.replace_all(axis, samples), changes))
            }
            Step::Paste { from, to, .. } => {
                let sound = pasted()?;
                self.check_same(sound)?;
                if !(from <= to) {
                    return Err(Error::Setting("Choose a place first.".into()));
                }
                // Samples before the place, as Praat counts them.
                let before = |t: f64| (axis.low_index(t) + 1).clamp(0, axis.nx as isize) as usize;
                self.splice(before(*from)..before(*to), sound.channels.clone())
            }
            Step::InsertSilence { at, duration } => {
                let samples = (duration / axis.dx + 0.5).floor();
                if !(samples >= 1.0 && at.is_finite()) {
                    return Err(Error::Setting("The silence should be longer.".into()));
                }
                if samples > MOST_INSERTED {
                    return Err(Error::Setting("This silence is too long.".into()));
                }
                let before = (axis.low_index(*at) + 1).clamp(0, axis.nx as isize) as usize;
                let silence = vec![vec![0.0; samples as usize]; self.sound.channels.len()];
                self.splice(before..before, silence)
            }
            Step::Silence { from, to } => {
                let place = stretch(&axis, *from, *to)?;
                self.change(place, |sound, place| {
                    for channel in &mut sound.channels {
                        channel[place.clone()].fill(0.0);
                    }
                    Ok(())
                })
            }
            Step::Reverse { from, to } => {
                let place = stretch(&axis, *from, *to)?;
                self.change(place, |sound, place| {
                    let channels = sound.channels.iter_mut();
                    channels.for_each(|c| c[place.clone()].reverse());
                    Ok(())
                })
            }
            Step::FadeIn { from, to } | Step::FadeOut { from, to } => {
                let out = matches!(step, Step::FadeOut { .. });
                let (place, weights) = operations::fade(&axis, *from, *to, out)?;
                self.change(place, |sound, place| {
                    for channel in &mut sound.channels {
                        let samples = channel[place.clone()].iter_mut().zip(&weights);
                        samples.for_each(|(x, weight)| *x *= weight);
                    }
                    Ok(())
                })
            }
            Step::Level { from, to, .. } | Step::Multiply { from, to, .. } => {
                let factor = match step {
                    Step::Level { db, .. } => operations::factor_of(*db),
                    Step::Multiply { factor, .. } => *factor,
                    _ => 1.0,
                };
                let place = stretch(&axis, *from, *to)?;
                self.change(place, |sound, place| {
                    operations::multiply(sound, place, factor);
                    Ok(())
                })
            }
            Step::Filter {
                from,
                to,
                filter,
                scale,
            } => {
                let place = stretch(&axis, *from, *to)?;
                self.change(place, |sound, place| {
                    if place.len() == sound.axis.nx {
                        return operations::filter(sound, filter, *scale);
                    }
                    let part = sound.part(*from, *to);
                    let mut part = part.ok_or_else(nothing)?;
                    operations::filter(&mut part, filter, *scale)?;
                    for (channel, part) in sound.channels.iter_mut().zip(&part.channels) {
                        channel[place.clone()].copy_from_slice(part);
                    }
                    Ok(())
                })
            }
            Step::ReduceNoise { from, to, settings } => {
                let place = stretch(&axis, *from, *to)?;
                let samples = operations::reduce_noise(&self.sound, settings, place.clone())?;
                let mut other = Other {
                    axis,
                    place,
                    samples,
                };
                other.swap(&mut self.sound);
                Ok((Some(other), Vec::new()))
            }
            Step::ScalePeak { peak } => {
                if !(*peak > 0.0 && peak.is_finite()) {
                    return Err(Error::Setting("The peak should be greater than 0.".into()));
                }
                self.change(0..axis.nx, |sound, _| sound.scale_peak(*peak))
            }
            Step::ScaleIntensity { db } => {
                if !db.is_finite() {
                    return Err(Error::Setting("The intensity should be a number.".into()));
                }
                self.change(0..axis.nx, |sound, _| {
                    operations::scale_intensity(sound, *db);
                    Ok(())
                })
            }
            Step::SubtractMean => self.change(0..axis.nx, |sound, _| {
                operations::subtract_mean(sound);
                Ok(())
            }),
            Step::Resample {
                sample_rate,
                precision,
            } => {
                if !(1.0..=MOST_RATE).contains(sample_rate)
                    || !(1..=MOST_PRECISION).contains(precision)
                {
                    return Err(Error::Setting(format!(
                        "The sampling frequency should be from 1 to {MOST_RATE} Hz, and the precision from 1 to {MOST_PRECISION}."
                    )));
                }
                let sound = resample(&self.sound, *sample_rate, *precision)?;
                self.become_sound(sound)
            }
            Step::Lengthen {
                factor,
                floor,
                ceiling,
            } => {
                if self.sound.channels.len() != 1 {
                    return Err(Error::Setting(
                        "Only a recording with one channel can be lengthened. Make it mono, or extract a channel, first.".into(),
                    ));
                }
                let sound = manipulation::lengthen(&self.sound, *floor, *ceiling, *factor)?;
                let (other, _) = self.become_sound(sound)?;
                let change = TimeChange {
                    from: axis.xmin,
                    to: axis.xmax,
                    duration: self.sound.axis.xmax - axis.xmin,
                    content: Content::Stretched,
                };
                Ok((other, vec![change]))
            }
            Step::Append { at, overlap, .. } => {
                let sound = pasted()?;
                self.check_same(sound)?;
                self.append(sound, *at, *overlap)
            }
            Step::ExtractChannel { channel } => {
                let n = self.sound.channels.len();
                if *channel >= n {
                    return Err(Error::Setting(format!(
                        "There is no channel {}; this recording has {n}.",
                        channel + 1
                    )));
                }
                let samples = vec![self.sound.channels[*channel].clone()];
                Ok((self.replace_all(axis, samples), Vec::new()))
            }
            Step::Mono => {
                let mono = self.sound.to_mono();
                self.become_sound(mono)
            }
            Step::Manipulation {
                settings,
                edits,
                pitch,
                duration,
            } => {
                let tier = |points: &[TierPoint]| Tier {
                    points: points.to_vec(),
                    ..Tier::new(axis.xmin, axis.xmax)
                };
                let (pitch, duration) = (tier(pitch), tier(duration));
                let sound = self.analysed(|analyses| {
                    analyses.resynthesise(settings, edits.as_ref(), &pitch, &duration)
                })?;
                let (other, _) = self.become_sound(sound)?;
                Ok((other, stretches(&duration, axis.dx)))
            }
            Step::Formants { settings, lines } => {
                let sound = self.analysed(|analyses| {
                    let formants = analyses.formants(settings)?;
                    let before = FormantGrid::from_formant(&formants, MOVABLE.max(lines.len()));
                    let mut after = before.clone();
                    for (formant, line) in after.formants.iter_mut().zip(lines) {
                        if let Some(line) = line {
                            formant.frequency.clone_from(line);
                        }
                    }
                    move_formants(analyses.sound(), &before, &after)
                })?;
                self.become_sound(sound)
            }
            Step::AddChannels { .. } => {
                let sound = pasted()?;
                if sound.axis.dx != axis.dx {
                    return Err(different_rates());
                }
                let nx = axis.nx.max(sound.axis.nx);
                let mut channels = Vec::new();
                for channel in self.sound.channels.iter().chain(&sound.channels) {
                    let mut all = long_fft::reserve(nx)?;
                    all.extend_from_slice(channel);
                    all.resize(nx, 0.0);
                    channels.push(all);
                }
                let longer = Sampled {
                    xmax: axis.xmax.max(sound.axis.xmax),
                    nx,
                    x1: 0.5 * (axis.x1 + sound.axis.x1),
                    ..axis
                };
                let change = longer.nx > axis.nx;
                let change = change.then(|| axis.change(axis.nx..axis.nx, nx - axis.nx));
                Ok((
                    self.replace_all(longer, channels),
                    change.into_iter().collect(),
                ))
            }
        }
    }

    /// Lends the sound to an analysis.
    fn analysed<T>(&mut self, analyse: impl FnOnce(&mut Analyses) -> Result<T>) -> Result<T> {
        let empty = Sound::new(1.0, Vec::new());
        let mut analyses = Analyses::new(std::mem::replace(&mut self.sound, empty));
        let result = analyse(&mut analyses);
        self.sound = analyses.into_sound();
        result
    }

    fn check_same(&self, sound: &Sound) -> Result<()> {
        if sound.axis.dx != self.sound.axis.dx {
            return Err(different_rates());
        }
        let (own, other) = (self.sound.channels.len(), sound.channels.len());
        if own != other {
            return Err(Error::Setting(format!(
                "The sound to insert has {other} channel(s) and the recording {own}; these should be equal."
            )));
        }
        Ok(())
    }

    /// Changes samples without moving any.
    fn change(
        &mut self,
        place: Range<usize>,
        change: impl FnOnce(&mut Sound, Range<usize>) -> Result<()>,
    ) -> Result<(Option<Other>, Vec<TimeChange>)> {
        let sound = &mut self.sound;
        let size = place.len() * sound.channels.len();
        let mut other = None;
        if size <= MOST_SAMPLES {
            let samples = sound.channels.iter().map(|c| c[place.clone()].to_vec());
            other = Some(Other {
                axis: sound.axis,
                place: place.clone(),
                samples: samples.collect(),
            });
        }
        let done = change(sound, place.clone()).and_then(|()| {
            let mut changed = sound.channels.iter().flat_map(|c| &c[place.clone()]);
            if changed.all(|x| x.is_finite()) {
                Ok(())
            } else {
                Err(Error::Setting("The samples would become too large.".into()))
            }
        });
        if let Err(e) = done {
            match &mut other {
                Some(other) => other.swap(sound),
                // It is lost, and has to be made again.
                None => self.lose(),
            }
            return Err(e);
        }
        Ok((other, Vec::new()))
    }

    /// Leaves nothing from which the sound could be reached.
    fn lose(&mut self) {
        self.history.known.push(Known {
            step: Step::SubtractMean,
            source: None,
            changes: Vec::new(),
            other: None,
        });
        self.history.at = self.history.known.len();
    }

    /// Puts samples in place of others.
    fn splice(
        &mut self,
        place: Range<usize>,
        samples: Vec<Vec<f64>>,
    ) -> Result<(Option<Other>, Vec<TimeChange>)> {
        let axis = self.sound.axis;
        let inserted = samples.first().map_or(0, Vec::len);
        let nx = axis.nx - place.len() + inserted;
        if nx == 0 {
            return Err(Error::Setting(
                "This would cut everything away; something has to remain.".into(),
            ));
        }
        let channels = self.sound.channels.len();
        for channel in &mut self.sound.channels {
            let more = inserted.saturating_sub(place.len());
            channel.try_reserve_exact(more).map_err(|_| too_long())?;
        }
        let change = axis.change(place.clone(), inserted);
        let mut other = Other {
            axis: Sampled::from_zero(nx, axis.dx),
            place,
            samples,
        };
        other.samples.resize(channels, Vec::new());
        other.swap(&mut self.sound);
        Ok((Some(other), vec![change]))
    }

    fn become_sound(&mut self, sound: Sound) -> Result<(Option<Other>, Vec<TimeChange>)> {
        if sound.axis.nx == 0 {
            return Err(Error::Setting(
                "Nothing would be left of the recording.".into(),
            ));
        }
        sound.check_finite()?;
        Ok((self.replace_all(sound.axis, sound.channels), Vec::new()))
    }

    fn replace_all(&mut self, axis: Sampled, samples: Vec<Vec<f64>>) -> Option<Other> {
        let mut other = Other {
            axis,
            place: 0..self.sound.axis.nx,
            samples,
        };
        other.swap(&mut self.sound);
        Some(other)
    }

    /// `Sounds_concatenate` of two.
    fn append(
        &mut self,
        sound: &Sound,
        at: End,
        overlap: f64,
    ) -> Result<(Option<Other>, Vec<TimeChange>)> {
        let (own, added) = (self.sound.axis.nx, sound.axis.nx);
        let shared = (overlap / self.sound.axis.dx + 0.5).floor();
        if !(shared >= 0.0 && shared <= own.min(added) as f64) {
            return Err(Error::Setting(
                "The overlap should not be longer than the shorter of the two sounds.".into(),
            ));
        }
        let shared = shared as usize;
        let mut samples = Vec::new();
        for (own_samples, new) in self.sound.channels.iter().zip(&sound.channels) {
            let mut joined = long_fft::reserve(added)?;
            match at {
                End::End => {
                    joined.extend(operations::cross_fade(
                        &own_samples[own - shared..],
                        &new[..shared],
                    ));
                    joined.extend_from_slice(&new[shared..]);
                }
                End::Start => {
                    joined.extend_from_slice(&new[..added - shared]);
                    joined.extend(operations::cross_fade(
                        &new[added - shared..],
                        &own_samples[..shared],
                    ));
                }
            }
            samples.push(joined);
        }
        let (place, point) = match at {
            End::End => (own - shared..own, own),
            End::Start => (0..shared, 0),
        };
        let change = self.sound.axis.change(point..point, added - shared);
        let (other, _) = self.splice(place, samples)?;
        Ok((other, vec![change]))
    }
}

/// What the durations of a manipulation do to time. The relative duration changes linearly between its points, so
/// there the stretches are so short that none of their times is off by half a sample.
fn stretches(duration: &Tier, dx: f64) -> Vec<TimeChange> {
    let mut corners = vec![duration.xmin];
    corners.extend(duration.points.iter().map(|p| p.time));
    corners.push(duration.xmax);
    let mut changes = Vec::new();
    let mut shift = 0.0;
    for ends in corners.windows(2) {
        let (from, to) = (ends[0], ends[1]);
        let at = |t: f64| duration.value_at(t).unwrap_or(1.0);
        if !(from < to) || (at(from) == 1.0 && at(to) == 1.0) {
            continue;
        }
        // The curve of times bends away from a straight line by the difference times the length, divided by 8.
        let bend = (at(to) - at(from)).abs() * (to - from) / 8.0;
        let pieces = (bend / (0.5 * dx)).sqrt().ceil().clamp(1.0, 1e4);
        for i in 0..pieces as usize {
            let time = |i: usize| from + (to - from) * i as f64 / pieces;
            let (from, to) = (time(i), time(i + 1));
            let lasts = duration.area(from, to).unwrap_or(to - from);
            changes.push(TimeChange {
                from: from + shift,
                to: to + shift,
                duration: lasts,
                content: Content::Stretched,
            });
            shift += lasts - (to - from);
        }
    }
    changes
}

impl Other {
    /// Puts the samples in their place, and takes what was there.
    fn swap(&mut self, sound: &mut Sound) {
        std::mem::swap(&mut self.axis, &mut sound.axis);
        let inserted = self.samples.first().map_or(0, Vec::len);
        let channels = sound.channels.first().map_or(0, Vec::len);
        if self.place == (0..channels) || self.samples.len() != sound.channels.len() {
            std::mem::swap(&mut self.samples, &mut sound.channels);
        } else {
            for (own, channel) in self.samples.iter_mut().zip(&mut sound.channels) {
                if inserted == self.place.len() {
                    own.swap_with_slice(&mut channel[self.place.clone()]);
                } else {
                    let new = std::mem::take(own);
                    *own = channel.splice(self.place.clone(), new).collect();
                }
            }
        }
        self.place = self.place.start..self.place.start + inserted;
    }
}

impl Sampled {
    /// The axis of a sound that was cut or pasted: it begins at 0 and ends with its last sample.
    fn from_zero(nx: usize, dx: f64) -> Sampled {
        Sampled {
            xmin: 0.0,
            xmax: nx as f64 * dx,
            nx,
            dx,
            x1: 0.5 * dx,
        }
    }

    /// The change of time if these samples give way to a number of others. Times are at the edges of samples; at the ends, those of
    /// the sound itself.
    fn change(&self, place: Range<usize>, inserted: usize) -> TimeChange {
        let edge = |i: usize| match i {
            0 => self.xmin,
            i if i == self.nx => self.xmax,
            i => self.x(i) - 0.5 * self.dx,
        };
        TimeChange {
            from: edge(place.start),
            to: edge(place.end),
            duration: inserted as f64 * self.dx,
            content: Content::New,
        }
    }
}

fn nothing() -> Error {
    Error::Setting("There are no samples in this stretch.".into())
}

fn different_rates() -> Error {
    Error::Setting(
        "The two sounds have different sampling frequencies. Resample one of them first.".into(),
    )
}

/// What the steps refer to.
#[derive(Clone, Copy)]
struct Surroundings<'a> {
    sources: &'a Sources,
    recordings: Recordings<'a>,
    /// How many copies the current one is inside.
    depth: usize,
}

impl<'a> Surroundings<'a> {
    fn recording(&self, number: u32) -> Done<Rc<Sound>> {
        let sound = (self.recordings)(number);
        sound.ok_or(Stop::Missing(Missing::Recording(number)))
    }

    fn source(&self, step: &Step) -> Result<Option<&'a Source>> {
        let Some(name) = step.source() else {
            return Ok(None);
        };
        let source = self.sources.get(name);
        let missing = || Error::Setting(format!("There is no sound \"{name}\" to insert."));
        source.ok_or_else(missing).map(Some)
    }
}

enum Stop {
    Missing(Missing),
    Failed(Error),
}

impl From<Error> for Stop {
    fn from(e: Error) -> Self {
        Stop::Failed(e)
    }
}

type Done<T> = std::result::Result<T, Stop>;

fn failed<T>(message: &str) -> Done<T> {
    Err(Stop::Failed(Error::Setting(message.into())))
}
