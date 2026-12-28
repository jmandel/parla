//! Analyses in steps, for a program that divides them over workers itself: the web app.
//! See docs/SPEC.md, "Several cores".
use super::{
    ceiling_settings, for_manipulation, part, path_settings, untracked, Analyses, Cache, Ceilings,
    Melody,
};
use crate::{
    cepstrum::{self, CppsSettings},
    formant::{self, AutomaticCeiling, Formant, FormantSettings, PathFinder},
    formant_path::{self, Corrected, FormantPath},
    gne::{self, GneSettings},
    harmonicity::{self, HarmonicitySettings},
    intensity::IntensitySettings,
    lpc::{self, LpcSettings},
    manipulation,
    parallel::JobReader,
    pitch::{self, PitchSettings},
    resample,
    voice::{Voice, VoiceSettings},
    Result, Sound,
};
use std::{ops::Range, rc::Rc};

/// An analysis whose result the caller will need.
#[derive(Debug, Clone)]
pub enum Request {
    Pitch(PitchSettings),
    Formants(FormantSettings),
    /// The formants with several ceilings, for `ceilings`.
    Ceilings(FormantSettings),
    Intensity(IntensitySettings),
    Harmonicity(HarmonicitySettings),
    Voice(VoiceSettings),
    /// For `pitch_tier` and `resynthesise`.
    Manipulation(PitchSettings),
    Lpc(LpcSettings),
    /// Of a range.
    Cpps(CppsSettings, f64, f64),
    Gne(GneSettings, f64, f64),
}

/// An analysis that was prepared and waits for the results of its jobs.
pub struct Task {
    step: Step,
    /// What is made of it and of other analyses.
    correction: Option<Box<Correction>>,
}

impl From<Step> for Task {
    fn from(step: Step) -> Task {
        Task {
            step,
            correction: None,
        }
    }
}

/// Formants of several analyses, one after the other.
struct Correction {
    settings: FormantSettings,
    corrected: Corrected,
    done: Vec<Rc<Formant>>,
    resample_elsewhere: bool,
}

enum Step {
    /// The recording is resampled first, one channel at a time.
    Resample(Resampled, Rc<Sound>, f64),
    Pitch(PitchSettings, pitch::Plan),
    Formants(FormantSettings, Box<formant::Plan>),
    /// The recording is resampled for some of the ceilings.
    CeilingSounds(Box<CeilingWork>),
    CeilingFormants(Box<CeilingWork>, formant_path::Plan),
    /// For the path finder: how smooth the formants are around each frame.
    Stresses(FormantSettings, PathFinder, Rc<Ceilings>),
    Lpc(LpcSettings, lpc::Plan),
    Harmonicity(HarmonicitySettings, harmonicity::Plan),
    Voice(VoiceSettings, pitch::Plan),
    Cpps((CppsSettings, f64, f64), cepstrum::Plan),
    /// One job, so that the analysis worker need not do it.
    Gne((GneSettings, f64, f64), Sound),
    /// With the sound that is resynthesised.
    Manipulation(PitchSettings, Box<Sound>, pitch::Plan),
}

/// What is made of a resampled recording.
#[derive(Clone)]
enum Resampled {
    Formants(FormantSettings),
    Cpps(CppsSettings, f64, f64),
}

/// Formants with several ceilings. Of a long recording, few ceilings are done at a time, to save memory.
struct CeilingWork {
    /// See `ceiling_settings`.
    settings: FormantSettings,
    /// When also the path through them is wanted.
    path: Option<FormantSettings>,
    sound: Rc<Sound>,
    resample_elsewhere: bool,
    ceilings: Vec<f64>,
    /// With the ceilings that are done.
    formants: Vec<Formant>,
}

/// Samples in memory after resampling, 128 MB.
const MOST_SAMPLES: f64 = 16e6;

impl CeilingWork {
    /// The sample rates for the next ceilings.
    fn rates(&self) -> Vec<f64> {
        let highest = self.ceilings.last().copied().unwrap_or(0.0);
        let sound = &self.sound;
        let samples = 2.0 * highest * sound.axis.duration() * sound.channels.len() as f64;
        let at_a_time = (MOST_SAMPLES / samples).max(1.0) as usize;
        let left = self.ceilings.iter().skip(self.formants.len());
        left.take(at_a_time).map(|ceiling| 2.0 * ceiling).collect()
    }

    fn next(self: Box<Self>) -> Result<Step> {
        if self.resample_elsewhere {
            return Ok(Step::CeilingSounds(self));
        }
        let resampled = |rate| resample::resample(&self.sound, rate, resample::PRECISION);
        let sounds = self.rates().into_iter().map(resampled);
        let sounds = sounds.collect::<Result<_>>()?;
        self.with_sounds(sounds)
    }

    fn with_sounds(self: Box<Self>, sounds: Vec<Sound>) -> Result<Step> {
        let plan = formant_path::Plan::new(&self.sound, sounds, &self.settings)?;
        Ok(Step::CeilingFormants(self, plan))
    }
}

impl Task {
    /// Number of frames to compute; in a stage that prepares the recording, channels.
    pub fn frames(&self) -> usize {
        match &self.step {
            Step::Resample(_, sound, _) => sound.channels.len(),
            Step::Pitch(_, plan) | Step::Voice(_, plan) | Step::Manipulation(_, _, plan) => {
                plan.axis().nx
            }
            Step::Harmonicity(_, plan) => plan.axis().nx,
            Step::Lpc(_, plan) => plan.axis.nx,
            Step::Formants(_, plan) => plan.axis.nx,
            Step::CeilingSounds(work) => work.rates().len() * work.sound.channels.len(),
            Step::CeilingFormants(_, plan) => plan.frames(),
            Step::Stresses(_, _, ceilings) => {
                ceilings.formants.iter().map(|f| f.frames.len()).sum()
            }
            Step::Cpps(_, plan) => plan.time.nx,
            Step::Gne(..) => 1,
        }
    }

    /// Everything that [`compute`] needs for some of the frames.
    pub fn job(&self, analyses: &Analyses, frames: Range<usize>) -> Result<Vec<f64>> {
        let sound = &analyses.sound;
        match &self.step {
            Step::Resample(_, sound, rate) => resample::job(sound, &[*rate], frames),
            Step::Pitch(_, plan) | Step::Voice(_, plan) => plan.job(sound, frames),
            Step::Harmonicity(_, plan) => plan.job(sound, frames),
            Step::Lpc(_, plan) => plan.job(frames),
            Step::Formants(_, plan) => plan.job(frames),
            Step::CeilingSounds(work) => resample::job(&work.sound, &work.rates(), frames),
            Step::CeilingFormants(_, plan) => plan.job(frames),
            Step::Stresses(_, finder, ceilings) => {
                Ok(ceilings.candidates()?.stress_job(finder, frames))
            }
            Step::Cpps(_, plan) => plan.job(frames),
            Step::Gne((settings, ..), part) => Ok(gne::job(part, settings)),
            Step::Manipulation(_, source, plan) => plan.job(source, frames),
        }
    }

    /// Which `compute` the jobs are for.
    pub fn kind(&self) -> Kind {
        match &self.step {
            Step::Resample(..) | Step::CeilingSounds(..) => Kind::Resample,
            Step::Formants(..) => Kind::Formants,
            Step::CeilingFormants(..) => Kind::Ceilings,
            Step::Stresses(..) => Kind::Stresses,
            Step::Cpps(..) => Kind::Cpps,
            Step::Gne(..) => Kind::Gne,
            Step::Lpc(..) => Kind::Lpc,
            _ => Kind::Pitch,
        }
    }
}

/// The costly steps. Several analyses share one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Also for harmonicity, voice quality and manipulation.
    Pitch,
    Formants,
    /// Formants with several ceilings.
    Ceilings,
    /// Of the formants with several ceilings, for the path finder.
    Stresses,
    Lpc,
    Cpps,
    Gne,
    /// A frame is a channel, a long piece of work.
    Resample,
}

/// The costly step for some frames. It needs neither the recording nor the task.
pub fn compute(kind: Kind, job: &[f64]) -> Result<Vec<f64>> {
    match kind {
        Kind::Pitch => pitch::compute(job),
        Kind::Formants => formant::compute(job),
        Kind::Ceilings => formant_path::compute(job),
        Kind::Stresses => formant_path::compute_stresses(job),
        Kind::Lpc => lpc::compute(job),
        Kind::Cpps => cepstrum::compute(job),
        Kind::Gne => gne::compute(job),
        Kind::Resample => resample::compute(job),
    }
}

impl Analyses {
    /// Prepares an analysis. `None` if the result is known, which includes analyses that are so
    /// quick that they are made here.
    ///
    /// If the recording has to be resampled first, that is a stage of its own with `resample_elsewhere`,
    /// which takes several times the memory of the recording there, and done here without.
    /// The filter for pitch is always done here: as a job it is no quicker, because of the copying.
    pub fn start(&mut self, request: &Request, resample_elsewhere: bool) -> Result<Option<Task>> {
        if let Request::Formants(s) = request {
            // Made when they are asked for.
            if s.audapter.is_some() {
                return Ok(None);
            }
            if let Some(AutomaticCeiling { finder: None, .. }) = s.automatic_ceiling {
                let settings = untracked(s);
                if self.formants.knows(&settings) {
                    return Ok(None);
                }
                return self.correct(Box::new(Correction {
                    corrected: Corrected::new(&self.sound, &settings)?,
                    settings,
                    done: Vec::new(),
                    resample_elsewhere,
                }));
            }
            if s.automatic_ceiling.is_some() {
                return self.start_ceilings(s, true, resample_elsewhere);
            }
        }
        let sound = &self.sound;
        let step = match request {
            Request::Ceilings(s) => return self.start_ceilings(s, false, resample_elsewhere),
            Request::Pitch(s) if !self.pitch.knows(s) => {
                Step::Pitch(*s, pitch::Plan::new(sound, s)?)
            }
            // Their tracking follows when they are asked for.
            Request::Formants(s) if !self.formants.knows(&untracked(s)) => {
                let s = untracked(s);
                match formant::Plan::sample_rate(sound, &s)? {
                    Some(rate) if resample_elsewhere && resample::is_job(sound, rate) => {
                        Step::Resample(Resampled::Formants(s), Rc::clone(sound), rate)
                    }
                    _ => {
                        let plan = formant::Plan::new(sound, &s)?;
                        Step::Formants(s, Box::new(plan))
                    }
                }
            }
            Request::Cpps(s, from, to) if !self.cpps.knows(&(*s, *from, *to)) => {
                let part = part(sound, *from, *to)?;
                match cepstrum::Plan::sample_rate(&part, s)? {
                    Some(rate) if resample_elsewhere && resample::is_job(&part, rate) => {
                        Step::Resample(Resampled::Cpps(*s, *from, *to), Rc::new(part), rate)
                    }
                    _ => Step::Cpps((*s, *from, *to), cepstrum::Plan::new(&part, s)?),
                }
            }
            Request::Gne(s, from, to) if !self.gne.knows(&(*s, *from, *to)) => {
                Step::Gne((*s, *from, *to), part(sound, *from, *to)?.to_mono())
            }
            Request::Lpc(s) if !self.lpc.knows(s) => Step::Lpc(*s, lpc::Plan::new(sound, s)?),
            Request::Harmonicity(s) if !self.harmonicity.knows(s) => {
                Step::Harmonicity(*s, harmonicity::Plan::new(sound, s)?)
            }
            Request::Voice(s) if !self.voice.knows(s) => {
                Step::Voice(*s, pitch::Plan::new(sound, &s.pitch())?)
            }
            Request::Manipulation(s) if !self.manipulation.knows(&(for_manipulation(s), None)) => {
                let settings = for_manipulation(s);
                let source = manipulation::source(sound);
                let plan = pitch::Plan::new(&source, &settings)?;
                Step::Manipulation(settings, Box::new(source), plan)
            }
            Request::Intensity(s) => return self.intensity(s).map(|_| None),
            _ => return Ok(None),
        };
        Ok(Some(step.into()))
    }

    /// Starts the next analysis of a correction that is not known, or finishes it.
    fn correct(&mut self, mut correction: Box<Correction>) -> Result<Option<Task>> {
        let elsewhere = correction.resample_elsewhere;
        while let Some(settings) = correction.corrected.analyses.get(correction.done.len()) {
            if let Some(task) = self.start(&Request::Formants(settings.clone()), elsewhere)? {
                return Ok(Some(Task {
                    correction: Some(correction),
                    ..task
                }));
            }
            let known = self.formants(settings)?;
            correction.done.push(known);
        }
        let formant = correction.corrected.formant(&correction.done);
        remember(&mut self.formants, &correction.settings, formant)?;
        Ok(None)
    }

    fn start_ceilings(
        &mut self,
        settings: &FormantSettings,
        with_path: bool,
        resample_elsewhere: bool,
    ) -> Result<Option<Task>> {
        let path = with_path.then(|| path_settings(settings));
        if path.as_ref().is_some_and(|path| self.paths.knows(path)) {
            return Ok(None);
        }
        let settings = ceiling_settings(settings);
        if self.ceilings.knows(&settings) {
            return match path {
                Some(path) => self.start_path(path),
                None => Ok(None),
            };
        }
        let work = CeilingWork {
            ceilings: formant_path::ceilings(&self.sound, &settings)?,
            settings,
            path,
            sound: Rc::clone(&self.sound),
            resample_elsewhere,
            formants: Vec::new(),
        };
        Ok(Some(Box::new(work).next()?.into()))
    }

    /// From the formants with all ceilings, which are known.
    fn start_path(&mut self, settings: FormantSettings) -> Result<Option<Task>> {
        let ceilings = self.ceilings(&settings)?;
        let automatic = settings.automatic_ceiling.as_ref();
        if let Some(finder) = automatic.and_then(|a| a.finder.clone()) {
            if ceilings.candidates()?.windows(&finder)? > 0 {
                return Ok(Some(Step::Stresses(settings, finder, ceilings).into()));
            }
        }
        self.path(&settings)?;
        Ok(None)
    }

    /// Takes the results of all jobs in order of time, and remembers the result. An analysis with
    /// another stage returns that.
    pub fn finish(&mut self, task: Task, parts: &[Vec<f64>]) -> Result<Option<Task>> {
        let Task { step, correction } = task;
        match (self.finish_step(step, parts)?, correction) {
            (Some(task), correction) => Ok(Some(Task { correction, ..task })),
            (None, Some(correction)) => self.correct(correction),
            (None, None) => Ok(None),
        }
    }

    fn finish_step(&mut self, step: Step, parts: &[Vec<f64>]) -> Result<Option<Task>> {
        match step {
            Step::Resample(what, sound, rate) => {
                let mut sounds = resample::finish(&sound, &[rate], parts)?;
                let sound = sounds.pop().ok_or_else(JobReader::malformed)?;
                let step = match what {
                    Resampled::Formants(s) => {
                        let plan = formant::Plan::from_resampled(sound, &s)?;
                        Step::Formants(s, Box::new(plan))
                    }
                    Resampled::Cpps(s, from, to) => {
                        Step::Cpps((s, from, to), cepstrum::Plan::from_resampled(sound, &s)?)
                    }
                };
                return Ok(Some(step.into()));
            }
            Step::Pitch(s, plan) => remember(&mut self.pitch, &s, plan.finish(parts)?),
            Step::Formants(s, plan) => remember(&mut self.formants, &s, plan.finish(parts)?),
            Step::CeilingSounds(work) => {
                let sounds = resample::finish(&work.sound, &work.rates(), parts)?;
                return Ok(Some(work.with_sounds(sounds)?.into()));
            }
            Step::CeilingFormants(mut work, plan) => {
                work.formants.extend(plan.finish(parts)?);
                drop(plan);
                if work.formants.len() < work.ceilings.len() {
                    return Ok(Some(work.next()?.into()));
                }
                let result = Ceilings {
                    ceilings: work.ceilings,
                    formants: work.formants.into(),
                };
                remember(&mut self.ceilings, &work.settings, result)?;
                return match work.path {
                    Some(path) => self.start_path(path),
                    None => Ok(None),
                };
            }
            Step::Stresses(s, finder, ceilings) => {
                let stresses = ceilings.candidates()?.finish_stresses(parts)?;
                let path = FormantPath::with_stresses(
                    ceilings.ceilings.clone(),
                    Rc::clone(&ceilings.formants),
                    Some(&finder),
                    &stresses,
                )?;
                remember(&mut self.paths, &s, path)
            }
            Step::Cpps(key, plan) => {
                let cpps = cepstrum::mean_prominence(&plan.finish(parts)?.1);
                remember(&mut self.cpps, &key, cpps)
            }
            Step::Gne(key, _) => match parts {
                [part] if part.len() == 1 => remember(&mut self.gne, &key, part[0]),
                _ => Err(JobReader::malformed()),
            },
            Step::Lpc(s, plan) => remember(&mut self.lpc, &s, plan.finish(parts)?),
            Step::Harmonicity(s, plan) => remember(&mut self.harmonicity, &s, plan.finish(parts)?),
            Step::Voice(s, plan) => {
                let voice = Voice::new(&self.sound, plan.finish(parts)?, &s);
                remember(&mut self.voice, &s, voice)
            }
            Step::Manipulation(s, source, plan) => {
                let pitch = plan.finish(parts)?;
                let pulses = crate::pulses::from_sound_and_pitch(&source, &pitch);
                let melody = Melody {
                    pitch: Rc::new(pitch),
                    pulses,
                };
                remember(&mut self.manipulation, &(s, None), melody)
            }
        }?;
        Ok(None)
    }
}

fn remember<S: PartialEq + Clone, T, const N: usize>(
    cache: &mut Cache<S, T, N>,
    settings: &S,
    result: T,
) -> Result<()> {
    cache.get(settings, || Ok(result)).map(|_| ())
}
