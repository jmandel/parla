//! The formant ceiling chosen anew for each moment: LPC/FormantPath.cpp, by David Weenink.
//!
//! The formants are computed with several ceilings, the candidates. The path finder chooses one in each frame, such
//! that the formants are narrow, move smoothly and change little from frame to frame; a person can overrule it.
use crate::{
    elementary::exp,
    formant::{
        self, AutomaticCeiling, CeilingChoice, Formant, FormantFrame, FormantMethod, FormantPoint,
        FormantSettings, PathFinder, TrackFit,
    },
    formant_modeler::{ChiSquared, Modeler, TrackModel, ALL},
    lpc::{self, LpcMethod, LpcSettings},
    parallel::{map_ranges, JobReader},
    resample::{resample, resampled_axis, PRECISION},
    track::Accumulator,
    Error, Result, Sampled, Sound,
};
use serde::Serialize;
use std::{ops::Range, rc::Rc};

/// The formants with an automatic ceiling. Without a path finder, see [`Corrected`].
pub fn analyse(sound: &Sound, settings: &FormantSettings) -> Result<Formant> {
    let AutomaticCeiling {
        finder, choices, ..
    } = settings.automatic_ceiling.clone().unwrap_or_default();
    let formant = if let Some(finder) = &finder {
        let ceilings = ceilings(sound, settings)?;
        let candidates = candidates(sound, settings, &ceilings)?;
        let path = FormantPath::new(ceilings, candidates, Some(finder))?;
        path.formant(&path.path(&choices)?)
    } else {
        let corrected = Corrected::new(sound, settings)?;
        let analyses = corrected.analyses.iter();
        let analyses = analyses.map(|settings| formant::analyse(sound, settings));
        corrected.formant(&analyses.collect::<Result<Vec<_>>>()?)
    };
    match &settings.tracking {
        Some(tracking) => formant.track(tracking),
        None => Ok(formant),
    }
}

/// An analysis with a fixed ceiling, in which a person chose other ceilings for some ranges. In those the formants are
/// what the analysis with that fixed ceiling gives, and everywhere else nothing changes.
pub(crate) struct Corrected {
    /// All with a fixed ceiling: that for the whole recording, then those for the choices.
    pub analyses: Vec<FormantSettings>,
    choices: Vec<CeilingChoice>,
}

impl Corrected {
    pub fn new(sound: &Sound, settings: &FormantSettings) -> Result<Self> {
        let whole = FormantSettings {
            automatic_ceiling: None,
            tracking: None,
            ..settings.clone()
        };
        let automatic = settings.automatic_ceiling.clone().unwrap_or_default();
        let mut analyses = vec![whole.clone()];
        let mut choices = automatic.choices;
        if !choices.is_empty() {
            let ceilings = ceilings(sound, settings)?;
            check_choices(&choices, ceilings.len())?;
            for choice in &mut choices {
                let other = FormantSettings {
                    ceiling: ceilings[choice.candidate],
                    ..whole.clone()
                };
                let known = analyses.iter().position(|s| *s == other);
                choice.candidate = known.unwrap_or(analyses.len());
                if known.is_none() {
                    analyses.push(other);
                }
            }
        }
        Ok(Corrected { analyses, choices })
    }

    /// From the results of `analyses`. Their frames may differ a little in time, as the sample rates do; the nearest
    /// one counts.
    pub fn formant(&self, results: &[impl std::borrow::Borrow<Formant>]) -> Formant {
        let mut formant = results[0].borrow().clone();
        let axis = formant.axis;
        let mut path = vec![0; axis.nx];
        choose(&mut path, &axis, &self.choices);
        for (i, frame) in formant.frames.iter_mut().enumerate() {
            if path[i] > 0 {
                let other = results[path[i]].borrow();
                let nearest = other.axis.nearest_index(axis.x(i)).max(0) as usize;
                if let Some(other) = other.frames.get(nearest).or(other.frames.last()) {
                    *frame = other.clone();
                }
            }
        }
        formant
    }
}

fn check_choices(choices: &[CeilingChoice], ceilings: usize) -> Result<()> {
    if choices.iter().any(|c| c.candidate >= ceilings) {
        return Err(Error::Setting(format!(
            "There are only {ceilings} ceilings to choose from."
        )));
    }
    Ok(())
}

/// Puts the choices into a path, a later one over an earlier one.
fn choose(path: &mut [usize], axis: &Sampled, choices: &[CeilingChoice]) {
    for choice in choices {
        for (i, chosen) in path.iter_mut().enumerate() {
            let t = axis.x(i);
            if choice.from >= choice.to || (choice.from <= t && t < choice.to) {
                *chosen = choice.candidate;
            }
        }
    }
}

/// The ceiling in each frame of an analysis without a path finder.
pub(crate) fn ceilings_chosen(
    sound: &Sound,
    settings: &FormantSettings,
    axis: &Sampled,
) -> Result<Vec<f64>> {
    let ceilings = ceilings(sound, settings)?;
    let automatic = settings.automatic_ceiling.clone().unwrap_or_default();
    check_choices(&automatic.choices, ceilings.len())?;
    let mut path = vec![ceilings.len() / 2; axis.nx];
    choose(&mut path, axis, &automatic.choices);
    Ok(path.into_iter().map(|i| ceilings[i]).collect())
}

/// The ceilings that `settings` asks for, from low to high. Refuses what Praat refuses.
pub fn ceilings(sound: &Sound, settings: &FormantSettings) -> Result<Vec<f64>> {
    let AutomaticCeiling { step, steps, .. } =
        settings.automatic_ceiling.clone().unwrap_or_default();
    if !(step > 0.0 && step.is_finite()) {
        return Err(Error::Setting(
            "The step between the ceilings should be greater than 0.".into(),
        ));
    }
    if !(1..=MOST_STEPS).contains(&steps) {
        return Err(Error::Setting(format!(
            "The number of ceilings above and below the middle one should be from 1 to {MOST_STEPS}."
        )));
    }
    let nyquist = 0.5 / sound.axis.dx;
    let middle = middle_ceiling(sound, settings);
    let steps = steps as i32;
    let ceilings: Vec<f64> = (-steps..=steps)
        .map(|k| match k {
            0 => middle,
            // Each sample after resampling has its place from the ceiling, so that an error here adds up, to ten thousand
            // times the rounding error of a sample.
            k => middle * exp(step * f64::from(k)),
        })
        .collect();
    let highest = ceilings.last().copied().unwrap_or(middle);
    if !(middle > 0.0 && highest <= nyquist) {
        return Err(Error::Setting(format!(
            "The highest ceiling would be {highest:.0} Hz, but this recording has nothing above {nyquist:.0} Hz. \
             Choose a lower middle ceiling, or fewer or smaller steps."
        )));
    }
    Ok(ceilings)
}

/// Praat has no limit. The path finder compares all pairs.
const MOST_STEPS: usize = 20;

/// Resonances closer than this (Hz) to 0 or to the ceiling are not formants.
pub(crate) const MARGIN: f64 = 50.0;

/// Praat's standard for this analysis; that of the others is a quarter of the window length.
const TIME_STEP: f64 = 0.005;

/// Of all ceilings together: about 700 MB, or 45 minutes with the standard settings.
const MOST_FRAMES: f64 = 5e6;

/// Samples that may be in memory at a time after resampling, 500 MB.
const MOST_SAMPLES: f64 = 64e6;

/// Frames done by a thread at a time.
const FRAMES_PER_PIECE: usize = 64;

/// The formants with each of the `ceilings`, all in the frames of the analysis with the middle one.
pub fn candidates(
    sound: &Sound,
    settings: &FormantSettings,
    ceilings: &[f64],
) -> Result<Vec<Formant>> {
    // Several ceilings at a time, so that all cores have work while recordings are resampled.
    let highest = ceilings.last().copied().unwrap_or(0.0);
    let samples = 2.0 * highest * sound.axis.duration() * sound.channels.len() as f64;
    let at_a_time = (MOST_SAMPLES / samples).max(1.0) as usize;
    let mut candidates = Vec::with_capacity(ceilings.len());
    for ceilings in ceilings.chunks(at_a_time) {
        let resampled = map_ranges(ceilings.len(), 1, |i| {
            resample(sound, 2.0 * ceilings[i.start], PRECISION)
        })?;
        let plan = Plan::new(sound, resampled, settings)?;
        let parts = map_ranges(plan.frames(), FRAMES_PER_PIECE, |range| {
            compute(&plan.job(range)?)
        })?;
        candidates.extend(plan.finish(&parts)?);
    }
    Ok(candidates)
}

/// The analyses with some of the ceilings, divided into jobs (see docs/SPEC.md, "Several cores").
pub struct Plan {
    axis: Sampled,
    analyses: Vec<lpc::Plan>,
}

impl Plan {
    /// `resampled`: the recording at twice each of some of the `ceilings`, from `resample` with a precision of 50.
    pub fn new(sound: &Sound, resampled: Vec<Sound>, settings: &FormantSettings) -> Result<Plan> {
        let step = settings.time_step.filter(|&t| t > 0.0);
        let step = step.unwrap_or(TIME_STEP);
        let steps = settings.automatic_ceiling.as_ref().map_or(4, |a| a.steps);
        let frames = sound.axis.duration() / step * (2 * steps + 1) as f64;
        if !(0.0..=MOST_FRAMES).contains(&frames) {
            return Err(Error::Setting(
                "This recording is too long to try so many formant ceilings at this time step. \
                 Choose fewer ceilings or a longer time step, or analyse a part of it."
                    .into(),
            ));
        }
        let lpc = LpcSettings {
            method: match settings.method {
                FormantMethod::Burg => LpcMethod::Burg,
                FormantMethod::Robust => LpcMethod::Robust,
                _ => return Err(Error::Setting(
                    "The automatic ceiling works with Burg's method and with the robust method."
                        .into(),
                )),
            },
            order: (2.0 * settings.max_formants + 0.5).floor() as usize,
            window_length: settings.window_length,
            time_step: step,
            pre_emphasis_from: settings.pre_emphasis_from,
            robust: settings.robust,
            ..Default::default()
        };
        let axis = frame_axis(sound, settings, step)?;
        let analysis = |mut sound: Sound| {
            sound.pre_emphasise(settings.pre_emphasis_from);
            // Praat's robust method emphasises the sound once more for its second step.
            let refined_on = (lpc.method == LpcMethod::Robust).then(|| {
                let mut sound = sound.clone();
                sound.pre_emphasise(settings.pre_emphasis_from);
                sound
            });
            lpc::Plan::prepared(sound, refined_on, axis, &lpc)
        };
        Ok(Plan {
            axis,
            analyses: resampled.into_iter().map(analysis).collect::<Result<_>>()?,
        })
    }

    /// Of all ceilings here together: first those of the first.
    pub fn frames(&self) -> usize {
        self.analyses.len() * self.axis.nx
    }

    /// Everything that [`compute`] needs for some of the frames: for each ceiling the length of a job of `lpc`,
    /// and that job.
    pub fn job(&self, range: Range<usize>) -> Result<Vec<f64>> {
        let mut job = Vec::new();
        for (i, analysis) in self.analyses.iter().enumerate() {
            if let Some(frames) = own_frames(&range, i, self.axis.nx) {
                let part = analysis.job(frames)?;
                job.push(part.len() as f64);
                job.extend(part);
            }
        }
        Ok(job)
    }

    fn formants_per_frame(&self) -> usize {
        let order = self.analyses.first().map_or(0, lpc::Plan::order);
        lpc::most_formants(order, MARGIN)
    }

    /// The formants for each of the ceilings here, from what `compute` gave for all frames, in order.
    pub fn finish(&self, parts: &[Vec<f64>]) -> Result<Vec<Formant>> {
        let size = 1 + 2 * self.formants_per_frame();
        let whole = parts.iter().all(|part| part.len().is_multiple_of(size));
        if !whole || parts.iter().map(Vec::len).sum::<usize>() != self.frames() * size {
            return Err(JobReader::malformed());
        }
        let frames = parts.iter().flat_map(|part| part.chunks_exact(size));
        let mut frames = frames.map(|values| FormantFrame {
            intensity: values[0],
            formants: read_formants(&values[1..]),
        });
        let formant = |_| Formant {
            axis: self.axis,
            frames: frames.by_ref().take(self.axis.nx).collect(),
        };
        Ok(self.analyses.iter().map(formant).collect())
    }
}

/// The costly part for some frames, from a job made by [`Plan::job`]: for each the numbers of `formant::compute`.
pub fn compute(job: &[f64]) -> Result<Vec<f64>> {
    let mut job = JobReader(job);
    let mut values = Vec::new();
    while !job.0.is_empty() {
        let length = job.count()?;
        values.extend(lpc::compute_formants(job.numbers(length)?, MARGIN)?);
    }
    Ok(values)
}

/// The frames of ceiling `i` in a range that counts the frames of all.
fn own_frames(range: &Range<usize>, i: usize, nx: usize) -> Option<Range<usize>> {
    let (start, end) = (range.start.max(i * nx), range.end.min((i + 1) * nx));
    (start < end).then(|| start - i * nx..end - i * nx)
}

/// Those of the analysis with the middle ceiling.
fn frame_axis(sound: &Sound, settings: &FormantSettings, step: f64) -> Result<Sampled> {
    let axis = sound.axis;
    if axis.nx == 0 || sound.channels.is_empty() {
        return Err(Error::Analysis("The recording is empty.".into()));
    }
    let middle = resampled_axis(&axis, 2.0 * middle_ceiling(sound, settings));
    let window = (2.0 * settings.window_length).min(axis.duration());
    Ok(Sampled {
        xmin: axis.xmin,
        xmax: axis.xmax,
        ..middle.short_term_frames(window, step)?
    })
}

fn middle_ceiling(sound: &Sound, settings: &FormantSettings) -> f64 {
    match settings.ceiling {
        0.0 => 0.5 / sound.axis.dx,
        ceiling => ceiling,
    }
}

/// Frequency and bandwidth of each formant, up to the first that is NaN.
fn read_formants(values: &[f64]) -> Vec<FormantPoint> {
    let formants = values.as_chunks().0.iter();
    formants
        .take_while(|[frequency, _]| !frequency.is_nan())
        .map(|&[frequency, bandwidth]| FormantPoint {
            frequency,
            bandwidth,
        })
        .collect()
}

/// The candidates and the path through them.
#[derive(Debug, Clone, PartialEq)]
pub struct FormantPath {
    ceilings: Vec<f64>,
    candidates: Rc<[Formant]>,
    /// For each frame, which candidate the path finder chose.
    found: Vec<usize>,
}

/// How well one candidate fits a stretch of time.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidateStress {
    pub ceiling: f64,
    /// Of all formants in the fit together; lower is better. `None` if there are too few frames with formants.
    pub stress: Option<f64>,
    /// Of F1 alone, F2 alone, ...
    pub each: Vec<Option<f64>>,
    /// Of F1, of F1 and F2, ...
    pub up_to: Vec<Option<f64>>,
    /// Sum of the variances of the coefficients.
    pub variance: f64,
    /// Of all tracks together.
    pub chi_squared: Option<ChiSquared>,
    /// Part of the variance of the formants that the curves explain.
    pub r_squared: f64,
}

impl FormantPath {
    /// `candidates`: the same frames analysed with each of the `ceilings`, which ascend. Without `finder`, the
    /// middle ceiling is the path.
    pub fn new(
        ceilings: Vec<f64>,
        candidates: impl Into<Rc<[Formant]>>,
        finder: Option<&PathFinder>,
    ) -> Result<FormantPath> {
        let candidates = candidates.into();
        let stresses = match finder {
            Some(finder) => Candidates::new(&ceilings, &candidates)?.stresses(finder)?,
            None => Vec::new(),
        };
        FormantPath::with_stresses(ceilings, candidates, finder, &stresses)
    }

    /// As `new`, with what `Candidates::stresses` or `finish_stresses` gave for this `finder`.
    pub fn with_stresses(
        ceilings: Vec<f64>,
        candidates: impl Into<Rc<[Formant]>>,
        finder: Option<&PathFinder>,
        stresses: &[Vec<Option<f64>>],
    ) -> Result<FormantPath> {
        let candidates = candidates.into();
        let all = Candidates::new(&ceilings, &candidates)?;
        let found = match finder {
            Some(finder) => all.find(finder, stresses)?.path,
            None => vec![ceilings.len() / 2; all.axis.nx],
        };
        Ok(FormantPath {
            ceilings,
            candidates,
            found,
        })
    }

    pub fn ceilings(&self) -> &[f64] {
        &self.ceilings
    }

    pub fn candidates(&self) -> &[Formant] {
        &self.candidates
    }

    /// The index of the ceiling in each frame: what the path finder found, except where a person chose. The later
    /// of two overlapping choices counts.
    pub fn path(&self, choices: &[CeilingChoice]) -> Result<Vec<usize>> {
        let axis = self.candidates[0].axis;
        let mut path = self.found.clone();
        check_choices(choices, self.candidates.len())?;
        choose(&mut path, &axis, choices);
        Ok(path)
    }

    /// The formants along a path from `path`.
    pub fn formant(&self, path: &[usize]) -> Formant {
        let frame = |(i, &candidate): (usize, &usize)| {
            let frame = self.candidates.get(candidate)?.frames.get(i)?;
            Some(frame.clone())
        };
        Formant {
            axis: self.candidates[0].axis,
            frames: path.iter().enumerate().filter_map(frame).collect(),
        }
    }

    /// For each candidate the stress in a range; `from >= to` means the whole recording.
    pub fn stresses(&self, from: f64, to: f64, fit: &TrackFit) -> Result<Vec<CandidateStress>> {
        let mut modeler = Modeler::new(&fit.coefficients)?;
        let candidates = self.ceilings.iter().zip(self.candidates.iter());
        candidates
            .map(|(&ceiling, formant)| {
                let model = modeler.fit(&formant.axis, 0, &formant.frames, from, to)?;
                let formants = 1..=fit.coefficients.len();
                let stress = |formants| model.stress(formants, fit.power);
                Ok(CandidateStress {
                    ceiling,
                    stress: stress(ALL),
                    each: formants.clone().map(|n| stress(n..=n)).collect(),
                    up_to: formants.map(|n| stress(1..=n)).collect(),
                    variance: model.tracks.iter().map(TrackModel::variance).sum(),
                    chi_squared: model.chi_squared(ALL),
                    r_squared: model.coefficient_of_determination(ALL),
                })
            })
            .collect()
    }

    /// The index of the ceiling with the least stress. `None` if no stress is known.
    pub fn best(stresses: &[CandidateStress]) -> Option<usize> {
        let known = stresses.iter().enumerate();
        let known = known.filter_map(|(i, s)| Some((i, s.stress?)));
        known.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    }
}

/// The stretches of a path in which the ceiling does not change, which end halfway between two frames.
pub fn stretches(axis: &Sampled, path: &[usize]) -> Vec<CeilingChoice> {
    let mut stretches: Vec<CeilingChoice> = Vec::new();
    for (i, &candidate) in path.iter().enumerate() {
        match stretches.last_mut() {
            Some(last) if last.candidate == candidate => continue,
            last => {
                let from = match last {
                    Some(last) => {
                        last.to = axis.x(i) - 0.5 * axis.dx;
                        last.to
                    }
                    None => axis.xmin,
                };
                stretches.push(CeilingChoice {
                    from,
                    to: axis.xmax,
                    candidate,
                });
            }
        }
    }
    stretches
}

/// The formants computed with each ceiling: at least one, all with the same frames.
#[derive(Clone, Copy)]
pub struct Candidates<'a> {
    axis: Sampled,
    ceilings: &'a [f64],
    formants: &'a [Formant],
}

/// The cheapest path, and what the paths cost that end in each candidate (rows) in each frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub path: Vec<usize>,
    pub costs: Vec<Vec<f64>>,
}

/// What in Praat is the cost of a path that is impossible.
const IMPOSSIBLE: f64 = 1e100;

/// Windows done by a thread at a time, about 5 ms.
const WINDOWS_PER_PIECE: usize = 4096;

impl<'a> Candidates<'a> {
    pub fn new(ceilings: &'a [f64], formants: &'a [Formant]) -> Result<Self> {
        let axis = formants.first().map(|f| f.axis);
        let same = |f: &Formant| Some(f.axis) == axis && f.frames.len() == f.axis.nx;
        match axis {
            Some(axis) if ceilings.len() == formants.len() && formants.iter().all(same) => {
                Ok(Candidates {
                    axis,
                    ceilings,
                    formants,
                })
            }
            _ => Err(Error::Analysis(
                "All ceilings should have formants, in the same frames.".into(),
            )),
        }
    }

    /// The stress around each frame of each candidate (rows), as far as the path finder needs it.
    pub fn stresses(&self, finder: &PathFinder) -> Result<Vec<Vec<Option<f64>>>> {
        let windows = self.windows(finder)?;
        let parts = map_ranges(windows, WINDOWS_PER_PIECE, |range| {
            let mut all = Vec::with_capacity(range.len());
            for (i, formant) in self.formants.iter().enumerate() {
                if let Some(windows) = own_frames(&range, i, self.axis.nx) {
                    let frames = Around {
                        axis: self.axis,
                        first: 0,
                        frames: &formant.frames,
                    };
                    all.extend(frames.stresses(finder.window_length, &finder.fit, windows)?);
                }
            }
            Ok(all)
        })?;
        self.finish_stresses(&parts)
    }

    /// The number of stresses that the path finder needs, those of the first candidate first; 0 if it needs none.
    pub fn windows(&self, finder: &PathFinder) -> Result<usize> {
        let wanted = finder.stress_weight > 0.0;
        if !wanted {
            return Ok(0);
        }
        let most = finder.fit.coefficients.iter().max().copied().unwrap_or(0);
        let frames = ((finder.window_length + 0.5 * self.axis.dx) / self.axis.dx).floor();
        if frames.is_nan() || frames < most as f64 {
            return Err(Error::Setting(format!(
                "The window of the path finder is too short: {most} coefficients need at least {most} frames."
            )));
        }
        // What the coefficients have to be.
        Modeler::new(&finder.fit.coefficients)?;
        Ok(self.axis.nx * self.formants.len())
    }

    /// Everything that [`compute_stresses`] needs for some of the `windows`. For each candidate: the numbers of the
    /// first window and of the one after the last; number, first position and step of the frames; the length of the
    /// windows, the power, the number of tracks, and the coefficients of each; the number of the first frame here,
    /// the number of frames here, and for each frame the frequencies and bandwidths of the tracks.
    pub fn stress_job(&self, finder: &PathFinder, range: Range<usize>) -> Vec<f64> {
        let mut job = Vec::new();
        let coefficients = &finder.fit.coefficients;
        for (i, formant) in self.formants.iter().enumerate() {
            let Some(windows) = own_frames(&range, i, self.axis.nx) else {
                continue;
            };
            let half = 0.5 * finder.window_length;
            let (from, to) = (self.axis.x(windows.start), self.axis.x(windows.end - 1));
            let needed = self.axis.window(from - half, to + half);
            job.extend([windows.start as f64, windows.end as f64]);
            job.extend([self.axis.nx as f64, self.axis.x1, self.axis.dx]);
            job.extend([finder.window_length, finder.fit.power]);
            job.push(coefficients.len() as f64);
            job.extend(coefficients.iter().map(|&n| n as f64));
            job.extend([needed.start as f64, needed.len() as f64]);
            for frame in &formant.frames[needed] {
                let formants = frame.formants.iter().map(|f| [f.frequency, f.bandwidth]);
                let absent = std::iter::repeat([f64::NAN; 2]);
                job.extend(formants.chain(absent).take(coefficients.len()).flatten());
            }
        }
        job
    }

    /// From what `compute_stresses` gave for all windows, in order.
    pub fn finish_stresses(&self, parts: &[impl AsRef<[f64]>]) -> Result<Vec<Vec<Option<f64>>>> {
        let values = parts.iter().flat_map(|p| p.as_ref().iter());
        let values: Vec<Option<f64>> = values.map(|&x| Some(x).filter(|x| !x.is_nan())).collect();
        let (nx, n) = (self.axis.nx, self.formants.len());
        if values.is_empty() {
            return Ok(vec![vec![None; nx]; n]);
        }
        if values.len() != nx * n {
            return Err(JobReader::malformed());
        }
        Ok(values.chunks(nx).map(<[_]>::to_vec).collect())
    }

    /// Mean of frequency / bandwidth over the first `tracks` formants; 0 without formants.
    pub fn quality(&self, candidate: usize, frame: usize, tracks: usize) -> f64 {
        let formants = &self.formants[candidate].frames[frame].formants;
        let formants = &formants[..tracks.min(formants.len())];
        let sum: Accumulator = formants.iter().map(|f| f.frequency / f.bandwidth).collect();
        if formants.is_empty() {
            0.0
        } else {
            sum.value() / formants.len() as f64
        }
    }

    /// `FormantPath_getOptimumPath`.
    pub fn find(&self, finder: &PathFinder, stresses: &[Vec<Option<f64>>]) -> Result<Found> {
        let weights = [
            finder.q_weight,
            finder.frequency_change_weight,
            finder.stress_weight,
            finder.ceiling_change_weight,
        ];
        if !weights.iter().all(|w| (0.0..=1.0).contains(w)) {
            return Err(Error::Setting(
                "The weights of the path finder should be from 0 to 1.".into(),
            ));
        }
        let (nx, n) = (self.axis.nx, self.formants.len());
        let tracks = finder.fit.coefficients.len();
        // What a candidate costs in a frame.
        let own: Vec<Vec<f64>> = (0..n)
            .map(|i| {
                let cost = |t: usize| {
                    let stress = stresses.get(i).and_then(|s| *s.get(t)?);
                    let stress = stress.map_or(0.0, |s| (s / 100.0).min(1.0));
                    let quality = (self.quality(i, t, tracks) / 20.0).min(1.0);
                    finder.stress_weight * stress - finder.q_weight * quality
                };
                (0..nx).map(cost).collect()
            })
            .collect();

        let loudness = self.loudness(finder.intensity_modulation_step);
        let mut costs = vec![vec![0.0; nx]; n];
        let mut origins = vec![vec![0; n]; nx];
        let span = self.ceilings[n - 1] - self.ceilings[0];
        let ceiling_change = |i: usize, j: usize| match (self.ceilings[i] - self.ceilings[j]).abs()
        {
            0.0 => 0.0,
            change => finder.ceiling_change_weight * (change / span),
        };
        for t in 0..nx {
            let frame = |i: usize, t: usize| &self.formants[i].frames[t];
            let now: Vec<f64> = (0..n).map(|i| loudness(frame(i, t)) * own[i][t]).collect();
            if t > 0 {
                // The cheapest way to each candidate, and where it comes from.
                let ways = |with_formants: bool| -> Vec<(f64, usize)> {
                    let way = |i: usize| {
                        let mut least = (IMPOSSIBLE, 0);
                        for (j, before) in costs.iter().enumerate() {
                            let mut cost = before[t - 1];
                            if with_formants && finder.frequency_change_weight > 0.0 {
                                let change = transition(frame(i, t), frame(j, t - 1), tracks);
                                // Two frames without a formant in common have no transition.
                                let Some(change) = change else { continue };
                                cost += finder.frequency_change_weight * (change / 100.0).min(1.0);
                            }
                            cost += ceiling_change(i, j);
                            if cost < least.0 {
                                least = (cost, j);
                            }
                        }
                        least
                    };
                    (0..n).map(way).collect()
                };
                let mut found = ways(true);
                // Without formants in any candidate, as in silence, Praat stops with a fault. Here the path goes on.
                if found.iter().all(|w| w.0 >= 0.5 * IMPOSSIBLE) {
                    found = ways(false);
                }
                for (i, (cost, origin)) in found.into_iter().enumerate() {
                    // Praat counts what a candidate costs once more here, without looking at the loudness.
                    costs[i][t] = cost + own[i][t];
                    origins[t][i] = origin;
                }
            }
            for (costs, now) in costs.iter_mut().zip(now) {
                costs[t] += now;
            }
        }

        // Praat takes the most expensive end, not the cheapest. From there the path soon joins the cheap ones, so
        // that only the last few frames suffer.
        let possible = (0..n).filter(|&i| nx > 0 && costs[i][nx - 1] < 0.5 * IMPOSSIBLE);
        let end = possible.fold(0, |end, i| {
            let (last, best) = (costs[i][nx - 1], costs[end][nx - 1]);
            if last > best || best >= 0.5 * IMPOSSIBLE {
                i
            } else {
                end
            }
        });
        let mut path = vec![end; nx];
        for t in (1..nx).rev() {
            path[t - 1] = origins[t][path[t]];
        }
        Ok(Found { path, costs })
    }

    /// From 0 in the softest to 1 in the loudest frames: how much a frame counts.
    fn loudness(&self, step: f64) -> impl Fn(&FormantFrame) -> f64 + 'static {
        let middle = &self.formants[(self.formants.len() - 1) / 2];
        let intensities = middle.frames.iter().map(|f| f.intensity);
        let (least, most) = intensities.fold((f64::MAX, f64::MIN), |(least, most), x| {
            (least.min(x), most.max(x))
        });
        let differs = step > 0.0 && most > least;
        let middle = 0.5 * 10.0 * (most * least).log10();
        move |frame| {
            if !differs {
                return 1.0;
            }
            if frame.intensity <= 0.0 {
                return 0.0;
            }
            let x = (10.0 * (frame.intensity / 2e-5).log10() - middle) / step;
            if x > 0.0 {
                1.0 / (1.0 + (-x).exp())
            } else {
                1.0 - 1.0 / (1.0 + x.exp())
            }
        }
    }
}

/// The stresses for a job made by [`Candidates::stress_job`]; NaN where there is none.
pub fn compute_stresses(job: &[f64]) -> Result<Vec<f64>> {
    let mut job = JobReader(job);
    let mut stresses = Vec::new();
    while !job.0.is_empty() {
        let windows = job.count()?..job.count()?;
        let axis = Sampled {
            xmin: 0.0, // not needed
            xmax: 0.0,
            nx: job.count()?,
            x1: job.number()?,
            dx: job.number()?,
        };
        let (length, power) = (job.number()?, job.number()?);
        let tracks = job.count()?;
        let coefficients = job.numbers(tracks)?.iter().map(|&n| n as usize).collect();
        let (first, frames) = (job.count()?, job.count()?);
        let values = job.numbers(
            frames
                .checked_mul(2 * tracks)
                .ok_or_else(JobReader::malformed)?,
        )?;
        let possible = windows.start <= windows.end
            && windows.end <= axis.nx
            && windows.len() <= frames
            && axis.dx > 0.0
            // A window has frames, and no more than are here.
            && length > 0.0
            && length / axis.dx <= frames as f64 * 4.0 + 4.0;
        if tracks == 0 || !possible {
            return Err(JobReader::malformed());
        }
        let frames = values.chunks_exact(2 * tracks).map(|values| FormantFrame {
            intensity: 0.0,
            formants: read_formants(values),
        });
        let around = Around {
            axis,
            first,
            frames: &frames.collect::<Vec<_>>(),
        };
        let fit = TrackFit {
            coefficients,
            power,
        };
        stresses.extend(around.stresses(length, &fit, windows)?);
    }
    Ok(stresses)
}

/// Frames of a candidate, the first of which has number `first` on the axis.
struct Around<'a> {
    axis: Sampled,
    first: usize,
    frames: &'a [FormantFrame],
}

impl Around<'_> {
    /// Around each of the frames `windows`; NaN if there is no stress.
    fn stresses(&self, length: f64, fit: &TrackFit, windows: Range<usize>) -> Result<Vec<f64>> {
        let mut modeler = Modeler::new(&fit.coefficients)?;
        let half = 0.5 * length;
        let stress = |i: usize| {
            let t = self.axis.x(i);
            let model = modeler.fit(&self.axis, self.first, self.frames, t - half, t + half)?;
            Ok(model.stress(ALL, fit.power).unwrap_or(f64::NAN))
        };
        windows.map(stress).collect()
    }
}

/// Mean relative change of the first `tracks` formants between two frames, times their bandwidth. `None` if they do
/// not have a formant in common.
pub fn transition(a: &FormantFrame, b: &FormantFrame, tracks: usize) -> Option<f64> {
    let (mut sum, mut n) = (0.0, 0.0);
    for (a, b) in a.formants.iter().zip(&b.formants).take(tracks) {
        let change = (a.frequency - b.frequency).abs() / (a.frequency + b.frequency);
        sum += (a.bandwidth * b.bandwidth).sqrt() * change;
        n += 1.0;
    }
    (n > 0.0).then(|| sum / n)
}
