//! Formants as points in time that can be moved, and sounds filtered with them: `FormantGrid.cpp`,
//! `FormantTier.cpp` and the one-formant filter of `Sound.cpp` (Paul Boersma).
use crate::{
    formant::{Formant, FormantFrame, FormantPoint},
    lpc::{self, LpcSettings},
    tier::{self, TierPoint},
    Error, Result, Sampled, Sound,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// For each formant its frequency and its bandwidth, in Hz: linear between points, constant before
/// the first and after the last. A formant without points in either tier does not filter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FormantGrid {
    pub xmin: f64,
    pub xmax: f64,
    /// In order of formant, not necessarily of frequency.
    pub formants: Vec<GridFormant>,
}

/// Both in ascending order of time: use [`tier::add_point`] and [`tier::remove_points_between`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GridFormant {
    pub frequency: Vec<TierPoint>,
    pub bandwidth: Vec<TierPoint>,
}

/// Praat's "Create FormantGrid".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GridSettings {
    pub formants: usize,
    pub first_frequency: f64,
    pub frequency_spacing: f64,
    pub first_bandwidth: f64,
    pub bandwidth_spacing: f64,
}

impl Default for GridSettings {
    fn default() -> Self {
        GridSettings {
            formants: 10,
            first_frequency: 550.0,
            frequency_spacing: 1100.0,
            first_bandwidth: 60.0,
            bandwidth_spacing: 50.0,
        }
    }
}

/// How far to move a formant.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shift {
    Hertz(f64),
    Factor(f64),
}

impl FormantGrid {
    /// Without any points.
    pub fn empty(xmin: f64, xmax: f64, formants: usize) -> Self {
        FormantGrid {
            xmin,
            xmax,
            formants: vec![GridFormant::default(); formants],
        }
    }

    /// Evenly spaced formants that do not change, such as those of a schwa.
    pub fn evenly_spaced(xmin: f64, xmax: f64, settings: &GridSettings) -> Result<Self> {
        if xmin >= xmax || !(xmax - xmin).is_finite() {
            return Err(Error::Setting("The end must come after the start.".into()));
        }
        if settings.formants == 0 || settings.formants > 1000 {
            return Err(Error::Setting(
                "The number of formants must lie between 1 and 1000.".into(),
            ));
        }
        let mut grid = Self::empty(xmin, xmax, settings.formants);
        let middle = 0.5 * (xmin + xmax);
        for (i, formant) in grid.formants.iter_mut().enumerate() {
            let i = i as f64;
            tier::add_point(
                &mut formant.frequency,
                middle,
                settings.first_frequency + i * settings.frequency_spacing,
            );
            tier::add_point(
                &mut formant.bandwidth,
                middle,
                settings.first_bandwidth + i * settings.bandwidth_spacing,
            );
        }
        Ok(grid)
    }

    /// One point for each measured formant, at the time of its frame: "Down to FormantGrid".
    /// There are at least `formants`, some perhaps without points because they were never found.
    pub fn from_formant(formant: &Formant, formants: usize) -> Self {
        let most = formant.frames.iter().map(|f| f.formants.len()).max();
        let axis = &formant.axis;
        let mut grid = Self::empty(axis.xmin, axis.xmax, most.unwrap_or(0).max(formants));
        for (i, frame) in formant.frames.iter().enumerate() {
            let time = axis.x(i);
            for (to, from) in grid.formants.iter_mut().zip(&frame.formants) {
                tier::add_point(&mut to.frequency, time, from.frequency);
                tier::add_point(&mut to.bandwidth, time, from.bandwidth);
            }
        }
        grid
    }

    /// The frequency and bandwidth of each formant at a time; `None` if it lacks points.
    pub fn values_at(&self, time: f64) -> impl Iterator<Item = Option<FormantPoint>> + '_ {
        self.formants.iter().map(move |f| {
            Some(FormantPoint {
                frequency: tier::value_at(&f.frequency, time)?,
                bandwidth: tier::value_at(&f.bandwidth, time)?,
            })
        })
    }

    /// The values at regular times: "To Formant". Where Praat writes an undefined formant, that
    /// one and those after it are left out, because the numbers of the others must not change.
    pub fn to_formant(&self, time_step: f64, intensity: f64) -> Result<Formant> {
        let frames = ((self.xmax - self.xmin) / time_step).floor() + 1.0;
        if !(time_step > 0.0 && (1.0..=1e8).contains(&frames)) {
            return Err(Error::Setting(
                "The time step must be a positive number, and not very small.".into(),
            ));
        }
        let axis = Sampled {
            xmin: self.xmin,
            xmax: self.xmax,
            nx: frames as usize,
            dx: time_step,
            x1: 0.5 * (self.xmin + self.xmax - (frames - 1.0) * time_step),
        };
        let frame = |i| FormantFrame {
            intensity,
            formants: self.values_at(axis.x(i)).map_while(|f| f).collect(),
        };
        Ok(Formant {
            axis,
            frames: (0..axis.nx).map(frame).collect(),
        })
    }

    /// The sound after resonating at these formants, with its peak at 0.99: "Filter".
    pub fn filter(&self, sound: &Sound) -> Result<Sound> {
        let mut result = self.filter_without_scaling(sound)?;
        result.scale_peak(0.99)?;
        Ok(result)
    }

    /// "Filter (no scale)". The result can be far louder than the sound.
    pub fn filter_without_scaling(&self, sound: &Sound) -> Result<Sound> {
        self.check_order()?;
        let mut result = sound.clone();
        self.apply(&mut result);
        result.check_finite()?;
        Ok(result)
    }

    /// How long a change takes to grow and to fade at the two ends of a stretch.
    fn ramps(&self, from: f64, to: f64) -> (f64, f64) {
        let ramp = f64::min(0.025, 0.25 * (to - from));
        let start = if from > self.xmin { ramp } else { 0.0 };
        let end = if to < self.xmax { ramp } else { 0.0 };
        (start, end)
    }

    /// Moves a formant (0 = F1) between two times, which should be those of a vowel: where F1 was not
    /// found, as in many consonants, the first formant is F2, and that is moved. At the edges the change grows and fades over 25 ms
    /// or a quarter of the stretch, inside it, except where the grid itself begins and ends: a sudden
    /// change is heard as a jump of the level. A few points that would fall below 50 Hz, because the
    /// formant was measured wrongly there, stay at 50 Hz or where they were; it is an error if half of
    /// them do.
    pub fn shift(&mut self, formant: usize, shift: Shift, from: f64, to: f64) -> Result<()> {
        let error = |message: String| Err(Error::Setting(message));
        let (from, to) = (from.max(self.xmin), to.min(self.xmax));
        if from >= to || (to - from).is_nan() {
            return error("Choose a stretch to change.".into());
        }
        let (start, end) = self.ramps(from, to);
        let name = format!("F{}", formant.saturating_add(1));
        let points = match self.formants.get_mut(formant).map(|f| &mut f.frequency) {
            Some(points) if !points.is_empty() => points,
            _ => return error(format!("{name} was not found.")),
        };
        for time in [from, from + start, to - end, to] {
            if let Some(value) = tier::value_at(points, time) {
                tier::add_point(points, time, value);
            }
        }
        let (mut moved, mut limited) = (0, 0);
        for p in points.iter_mut().filter(|p| (from..=to).contains(&p.time)) {
            let part = |distance: f64, ramp: f64| match ramp > 0.0 {
                true => (distance / ramp).min(1.0),
                false => 1.0,
            };
            let weight = part(p.time - from, start).min(part(to - p.time, end));
            let change = match shift {
                Shift::Hertz(hertz) => hertz,
                Shift::Factor(factor) => p.value * (factor - 1.0),
            };
            let value = p.value + weight * change;
            let lowest = p.value.min(50.0);
            moved += 1;
            limited += usize::from(value.is_nan() || value < lowest);
            p.value = value.max(lowest);
        }
        if 2 * limited >= moved {
            return error(format!("{name} would fall below 50 Hz."));
        }
        Ok(())
    }

    /// Filters whatever comes in, in the order of the formants.
    fn apply(&self, sound: &mut Sound) {
        let dx = sound.axis.dx;
        for formant in &self.formants {
            formant.filter(sound, |f, b| Some(resonance(f, b, dx)));
        }
    }

    fn check_order(&self) -> Result<()> {
        let mut lists = self
            .formants
            .iter()
            .flat_map(|f| [&f.frequency, &f.bandwidth]);
        if lists.all(|t| t.is_sorted_by(|a, b| a.time <= b.time)) {
            Ok(())
        } else {
            Err(Error::Setting(
                "Formant points must be in order of time.".into(),
            ))
        }
    }
}

/// How [`move_formants`] differs from Praat's filter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveSettings {
    /// Every formant passes 0 Hz with the same level, as in a vocal tract and in Klatt's synthesis.
    /// Then moving F1 by 100 Hz changes the level of natural vowels by about half a decibel; with
    /// Praat's filter it is 2 to 3 dB, and upside down: softer when F1 rises.
    pub same_level_at_zero: bool,
    /// Hz; narrower bandwidths count as this, before and after. A formant measured as very narrow is
    /// mostly a harmonic of the voice, and a resonance as narrow at another place would whistle.
    pub narrowest: f64,
    /// It is an error if the peak becomes this many times what it was. That takes formants on top of
    /// each other, or very far from where they were.
    pub loudest: f64,
}

impl MoveSettings {
    /// The same filter as in [`FormantGrid::filter_without_scaling`].
    pub const AS_PRAAT: Self = MoveSettings {
        same_level_at_zero: false,
        narrowest: 0.0,
        loudest: f64::INFINITY,
    };
}

impl Default for MoveSettings {
    fn default() -> Self {
        MoveSettings {
            same_level_at_zero: true,
            narrowest: 50.0,
            loudest: 10.0,
        }
    }
}

/// Moves the formants of a recording from where they were measured to where they should be, and
/// keeps the rest of the voice: "raise F1 by 100 Hz here". [`FormantGrid::shift`] makes such a grid.
///
/// This is ours, not a command of Praat. Praat's manual ("Source-filter synthesis 4") takes the
/// voice source from the recording by linear prediction at a lower sampling frequency and filters
/// that with the changed formants. But then even formants that were not changed give another sound:
/// linear prediction also takes away what is not a formant, and everything above the ceiling is
/// lost. Here the filter of `before` itself is undone and that of `after` applied, with the
/// recording as it is. So the result is the same recording where the formants are the same (some
/// time after a change, until its resonances have died out). If Praat made the recording with
/// `before`, the result is what Praat makes with `after`: by its Klatt synthesis with the standard
/// settings, by its formant filter with [`MoveSettings::AS_PRAAT`].
///
/// The result is not scaled, so that unchanged parts keep their level; its peak may be above 1.
pub fn move_formants(sound: &Sound, before: &FormantGrid, after: &FormantGrid) -> Result<Sound> {
    move_formants_with(sound, before, after, &MoveSettings::default())
}

pub fn move_formants_with(
    sound: &Sound,
    before: &FormantGrid,
    after: &FormantGrid,
    settings: &MoveSettings,
) -> Result<Sound> {
    before.check_order()?;
    after.check_order()?;
    if before.formants.len() != after.formants.len() {
        return Err(Error::Setting(
            "The formants must be as many as before.".into(),
        ));
    }
    let highest = 0.5 * sound.sample_rate();
    let mut frequencies = after.formants.iter().flat_map(|f| &f.frequency);
    if !frequencies.all(|p| p.value > 0.0 && p.value < highest) {
        return Err(Error::Setting(format!(
            "Formants must lie between 0 and {highest:.0} Hz."
        )));
    }
    let mut range: Option<(f64, f64)> = None;
    for (b, a) in before.formants.iter().zip(&after.formants) {
        for (b, a) in [(&b.frequency, &a.frequency), (&b.bandwidth, &a.bandwidth)] {
            if let Some((from, to)) = changed(b, a) {
                let (first, last) = range.unwrap_or((from, to));
                range = Some((first.min(from), last.max(to)));
            }
        }
    }
    let Some((from, to)) = range else {
        return Ok(sound.clone());
    };
    // To undo the filter takes two earlier samples for each formant. After the last change the
    // difference is less than rounding errors once the narrowest resonance has fallen by e^-40.
    let axis = &sound.axis;
    let bandwidths = after.formants.iter().flat_map(|f| &f.bandwidth);
    let narrowest = bandwidths.fold(f64::INFINITY, |m, p| m.min(p.value));
    let narrowest = narrowest.max(settings.narrowest);
    let tail = if narrowest > 0.0 {
        40.0 / (PI * narrowest)
    } else {
        f64::INFINITY
    };
    let start = axis.index(from).floor() - 2.0 * before.formants.len() as f64 - 1.0;
    let start = (start.max(0.0) as usize).min(axis.nx);
    let end = axis.index(to + tail).ceil().max(0.0) as usize;
    let end = end.min(axis.nx).max(start);
    let mut part = Sound {
        axis: Sampled {
            nx: end - start,
            x1: axis.x(start),
            ..*axis
        },
        channels: sound
            .channels
            .iter()
            .map(|c| c.get(start..end).unwrap_or_default().to_vec())
            .collect(),
    };
    let coefficients = |f: f64, b: f64| Some(resonance(f, b.max(settings.narrowest), axis.dx));
    for formant in before.formants.iter().rev() {
        formant.undo(&mut part, coefficients);
    }
    for formant in &after.formants {
        formant.filter(&mut part, coefficients);
    }
    if settings.same_level_at_zero {
        // On the result, not on the source: its high frequencies are very strong until the formants
        // weaken them, and changes of its level would turn them into loud clicks.
        let mut level = Sound {
            axis: part.axis,
            channels: vec![vec![1.0; part.axis.nx]],
        };
        for (before, after) in before.formants.iter().zip(&after.formants) {
            if before != after {
                before.run(&mut level, coefficients, |c, x, m| {
                    (x / c.level_at_zero(), m)
                });
                after.run(&mut level, coefficients, |c, x, m| {
                    (x * c.level_at_zero(), m)
                });
            }
        }
        let level = level.channels.iter().flatten();
        for channel in &mut part.channels {
            for (x, factor) in channel.iter_mut().zip(level.clone()) {
                *x *= factor;
            }
        }
    }
    part.check_finite()?;
    if part.peak() > settings.loudest * sound.peak() {
        return Err(Error::Analysis(format!(
            "The sound would become more than {:.0} times as loud: these formants are too close together, or too far \
             from where they were.",
            settings.loudest
        )));
    }
    let mut result = sound.clone();
    for (to, from) in result.channels.iter_mut().zip(&part.channels) {
        if let Some(to) = to.get_mut(start..end) {
            to.copy_from_slice(from);
        }
    }
    Ok(result)
}

/// What became of a formant between two times: medians, in Hz. `None` where it was not found.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MovedFormant {
    /// In the recording.
    pub before: Option<f64>,
    /// In the grid that [`move_formants`] was asked for.
    pub asked: Option<f64>,
    /// In the result.
    pub measured: Option<f64>,
}

/// F1 to F3 of a result of [`move_formants`], to show beside what was asked for. `original` and
/// `result` must be analysed with the same settings. The parts at the two ends of the stretch in
/// which [`FormantGrid::shift`] lets the change grow and fade do not count.
///
/// `measured` is typically 25 Hz from `asked` when F1 is moved, because linear prediction finds a
/// formant some way towards the nearest harmonic of the voice, before as well as after. Vowels made
/// with known formants at the same pitches show the same differences while their F1 is 10 to 15 Hz
/// from what was asked. So the difference is not corrected: moving the formants until the
/// measurement agrees left F1 as far from its target, and put F2 three times as far from it.
pub fn moved_formants(
    after: &FormantGrid,
    original: &Formant,
    result: &Formant,
    from: f64,
    to: f64,
) -> [MovedFormant; 3] {
    let (from, to) = (from.max(after.xmin), to.min(after.xmax));
    let (start, end) = after.ramps(from, to);
    let (from, to) = (from + start, to - end);
    let median = |mut values: Vec<f64>| {
        values.sort_by(f64::total_cmp);
        let middle = values.len() / 2;
        match values.len() % 2 {
            0 => Some(0.5 * (values.get(middle.checked_sub(1)?)? + values.get(middle)?)),
            _ => values.get(middle).copied(),
        }
    };
    std::array::from_fn(|n| {
        let found = |formant: &Formant| -> Vec<(f64, f64)> {
            formant
                .axis
                .window(from, to)
                .filter_map(|i| {
                    let point = formant.frames.get(i)?.formants.get(n)?;
                    Some((formant.axis.x(i), point.frequency))
                })
                .collect()
        };
        let frequencies = |found: &[(f64, f64)]| median(found.iter().map(|x| x.1).collect());
        let original = found(original);
        let asked = after.formants.get(n).map(|f| {
            let values = original.iter();
            values
                .filter_map(|&(time, _)| tier::value_at(&f.frequency, time))
                .collect()
        });
        MovedFormant {
            before: frequencies(&original),
            asked: asked.and_then(median),
            measured: frequencies(&found(result)),
        }
    })
}

/// The procedure of Praat's manual ("Source-filter synthesis 4") for changing the formants of a
/// recording: "Resample", "To LPC", "Filter (inverse)", and "Filter (no scale)" with the grid; Praat's
/// "Filter" is the same with its peak at 0.99. The result has twice [`LpcSettings::max_frequency`]
/// as its sampling frequency.
///
/// An unchanged grid does not give the recording back, see [`move_formants`].
pub fn change_formants_as_praat(
    sound: &Sound,
    settings: &LpcSettings,
    grid: &FormantGrid,
) -> Result<Sound> {
    let source =
        lpc::analyse(sound, settings)?.filter_inverse(&lpc::resampled(sound, settings)?)?;
    grid.filter_without_scaling(&source)
}

/// The range in which two lists of points give different values.
fn changed(before: &[TierPoint], after: &[TierPoint]) -> Option<(f64, f64)> {
    if before == after {
        return None;
    }
    let same = |(a, b): &(&TierPoint, &TierPoint)| a == b;
    let first = before.iter().zip(after).take_while(same).last();
    let last = before
        .iter()
        .rev()
        .zip(after.iter().rev())
        .take_while(same)
        .last();
    Some((
        first.map_or(f64::NEG_INFINITY, |(p, _)| p.time),
        last.map_or(f64::INFINITY, |(p, _)| p.time),
    ))
}

/// The output is `gain` times the input, minus `last` times the previous output, minus `before`
/// times the one before it.
#[derive(Clone, Copy)]
pub(crate) struct Resonance {
    pub gain: f64,
    pub last: f64,
    pub before: f64,
}

impl Resonance {
    /// The gain with which it does not change the level at 0 Hz.
    pub(crate) fn level_at_zero(&self) -> f64 {
        1.0 + self.last + self.before
    }
}

impl GridFormant {
    /// `resonance` gets a frequency and a bandwidth; without an answer the previous one stays.
    pub(crate) fn filter(
        &self,
        sound: &mut Sound,
        resonance: impl FnMut(f64, f64) -> Option<Resonance>,
    ) {
        self.run(sound, resonance, |c, x, [before, last]| {
            let y = c.gain * x - c.last * last - c.before * before;
            (y, [last, y])
        });
    }

    /// The opposite of `filter`: what comes out of one goes into the other.
    fn undo(&self, sound: &mut Sound, resonance: impl FnMut(f64, f64) -> Option<Resonance>) {
        self.run(sound, resonance, |c, x, [before, last]| {
            (x + c.last * last + c.before * before, [last, x])
        });
    }

    /// `step` gets the coefficients, a sample and two remembered ones, and gives the new sample and
    /// the two to remember.
    fn run(
        &self,
        sound: &mut Sound,
        mut resonance: impl FnMut(f64, f64) -> Option<Resonance>,
        step: impl Fn(&Resonance, f64, [f64; 2]) -> (f64, [f64; 2]),
    ) {
        let axis = sound.axis;
        let (mut frequency, mut bandwidth) =
            (Reader::new(&self.frequency), Reader::new(&self.bandwidth));
        let none = Resonance {
            gain: 1.0,
            last: 0.0,
            before: 0.0,
        };
        let mut current = (None, none);
        let mut memories = vec![[0.0; 2]; sound.channels.len()];
        let mut start = 0;
        while start < axis.nx {
            // Pieces small enough to keep the coefficients of one piece in the nearest memory.
            let end = (start + 512).min(axis.nx);
            let mut coefficients = [none; 512];
            for (c, i) in coefficients.iter_mut().zip(start..end) {
                let t = axis.x(i);
                let (Some(f), Some(b)) = (frequency.at(t), bandwidth.at(t)) else {
                    return;
                };
                if current.0 != Some((f, b)) {
                    current = (Some((f, b)), resonance(f, b).unwrap_or(current.1));
                }
                *c = current.1;
            }
            for (channel, memory) in sound.channels.iter_mut().zip(&mut memories) {
                let piece = channel.get_mut(start..end).unwrap_or_default();
                for (x, c) in piece.iter_mut().zip(&coefficients) {
                    (*x, *memory) = step(c, *x, *memory);
                }
            }
            start = end;
        }
    }
}

/// As in `Sound_FormantGrid_filter_inplace`.
fn resonance(frequency: f64, bandwidth: f64, dt: f64) -> Resonance {
    let cosine = (2.0 * PI * frequency * dt).cos();
    let r = (-PI * bandwidth * dt).exp();
    // A formant at 0 Hz or at half the sampling frequency is a single pole.
    let (last, before) = if cosine.abs() > 0.999999 {
        (-r, 0.0)
    } else {
        (-2.0 * r * cosine, r * r)
    };
    Resonance {
        gain: 1.0,
        last,
        before,
    }
}

/// [`tier::value_at`] for ascending times.
struct Reader<'a> {
    points: &'a [TierPoint],
    /// The number of points at or before the last time asked for.
    passed: usize,
}

impl<'a> Reader<'a> {
    fn new(points: &'a [TierPoint]) -> Self {
        Reader { points, passed: 0 }
    }

    fn at(&mut self, t: f64) -> Option<f64> {
        let points = self.points;
        while points.get(self.passed).is_some_and(|p| p.time <= t) {
            self.passed += 1;
        }
        let left = self.passed.checked_sub(1).and_then(|i| points.get(i));
        match (left, points.get(self.passed)) {
            (None, None) => None,
            (Some(only), None) | (None, Some(only)) => Some(only.value),
            (Some(l), Some(r)) => {
                Some(l.value + (t - l.time) * (r.value - l.value) / (r.time - l.time))
            }
        }
    }
}

/// Praat's "Filter (one formant)": one resonance over the whole sound, with the peak at 0.99.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OneFormantSettings {
    pub frequency: f64,
    pub bandwidth: f64,
}

impl Default for OneFormantSettings {
    fn default() -> Self {
        OneFormantSettings {
            frequency: 1000.0,
            bandwidth: 100.0,
        }
    }
}

pub fn filter_one_formant(sound: &Sound, settings: &OneFormantSettings) -> Result<Sound> {
    if !(settings.frequency >= 0.0 && settings.bandwidth >= 0.0) {
        return Err(Error::Setting(
            "The frequency and the bandwidth must not be negative.".into(),
        ));
    }
    let mut result = sound.clone();
    for channel in &mut result.channels {
        resonate(
            channel,
            sound.axis.dx,
            settings.frequency,
            settings.bandwidth,
        );
    }
    result.scale_peak(0.99)?;
    Ok(result)
}

/// `VECfilterSecondOrderSection_fb_inplace`.
pub(crate) fn resonate(samples: &mut [f64], dx: f64, frequency: f64, bandwidth: f64) {
    let r = (-PI * bandwidth * dx).exp();
    let a1 = 2.0 * r * (2.0 * PI * frequency * dx).cos();
    let a2 = (-2.0 * PI * bandwidth * dx).exp();
    let (mut before, mut last) = (0.0, 0.0);
    for x in samples {
        *x += a1 * last - a2 * before;
        (before, last) = (last, *x);
    }
}
