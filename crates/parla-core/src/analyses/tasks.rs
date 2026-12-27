//! Analyses in steps, for a program that divides them over workers itself: the web app.
//! See docs/SPEC.md, "Several cores".
use super::{for_manipulation, part, untracked, Analyses, Cache};
use crate::{
    cepstrum::{self, CppsSettings},
    formant::{self, FormantSettings},
    harmonicity::{self, HarmonicitySettings},
    intensity::IntensitySettings,
    manipulation,
    pitch::{self, PitchSettings},
    resample,
    voice::{Voice, VoiceSettings},
    Result, Sound,
};
use std::{ops::Range, rc::Rc};

/// An analysis whose result the caller will need.
#[derive(Debug, Clone, Copy)]
pub enum Request {
    Pitch(PitchSettings),
    Formants(FormantSettings),
    Intensity(IntensitySettings),
    Harmonicity(HarmonicitySettings),
    Voice(VoiceSettings),
    /// For `pitch_tier` and `resynthesise`.
    Manipulation(PitchSettings),
    /// Of a range.
    Cpps(CppsSettings, f64, f64),
}

/// An analysis that was prepared and waits for the results of its jobs.
pub struct Task(Step);

enum Step {
    /// The recording is resampled first, one channel at a time.
    Resample(Resampled, Rc<Sound>, f64),
    Pitch(PitchSettings, pitch::Plan),
    Formants(FormantSettings, formant::Plan),
    Harmonicity(HarmonicitySettings, harmonicity::Plan),
    Voice(VoiceSettings, pitch::Plan),
    Cpps((CppsSettings, f64, f64), cepstrum::Plan),
    /// With the sound that is resynthesised.
    Manipulation(PitchSettings, Box<Sound>, pitch::Plan),
}

/// What is made of a resampled recording.
#[derive(Clone, Copy)]
enum Resampled {
    Formants(FormantSettings),
    Cpps(CppsSettings, f64, f64),
}

impl Task {
    /// Number of frames to compute; in a first stage that prepares the recording, its channels.
    pub fn frames(&self) -> usize {
        match &self.0 {
            Step::Resample(_, sound, _) => sound.channels.len(),
            Step::Pitch(_, plan) | Step::Voice(_, plan) | Step::Manipulation(_, _, plan) => {
                plan.axis().nx
            }
            Step::Harmonicity(_, plan) => plan.axis().nx,
            Step::Formants(_, plan) => plan.axis.nx,
            Step::Cpps(_, plan) => plan.time.nx,
        }
    }

    /// Everything that [`compute`] needs for some of the frames.
    pub fn job(&self, analyses: &Analyses, frames: Range<usize>) -> Result<Vec<f64>> {
        let sound = &analyses.sound;
        match &self.0 {
            Step::Resample(_, sound, rate) => resample::job(sound, *rate, frames),
            Step::Pitch(_, plan) | Step::Voice(_, plan) => plan.job(sound, frames),
            Step::Harmonicity(_, plan) => plan.job(sound, frames),
            Step::Formants(_, plan) => plan.job(frames),
            Step::Cpps(_, plan) => plan.job(frames),
            Step::Manipulation(_, source, plan) => plan.job(source, frames),
        }
    }

    /// Which `compute` the jobs are for.
    pub fn kind(&self) -> Kind {
        match &self.0 {
            Step::Resample(..) => Kind::Resample,
            Step::Formants(..) => Kind::Formants,
            Step::Cpps(..) => Kind::Cpps,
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
    Cpps,
    Resample,
}

/// The costly step for some frames. It needs neither the recording nor the task.
pub fn compute(kind: Kind, job: &[f64]) -> Result<Vec<f64>> {
    match kind {
        Kind::Pitch => pitch::compute(job),
        Kind::Formants => formant::compute(job),
        Kind::Cpps => cepstrum::compute(job),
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
        let sound = &self.sound;
        let step = match request {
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
                    _ => Step::Formants(s, formant::Plan::new(sound, &s)?),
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
            Request::Harmonicity(s) if !self.harmonicity.knows(s) => {
                Step::Harmonicity(*s, harmonicity::Plan::new(sound, s)?)
            }
            Request::Voice(s) if !self.voice.knows(s) => {
                Step::Voice(*s, pitch::Plan::new(sound, &s.pitch())?)
            }
            Request::Manipulation(s) if !self.manipulation.knows(&for_manipulation(s)) => {
                let settings = for_manipulation(s);
                let source = manipulation::source(sound);
                let plan = pitch::Plan::new(&source, &settings)?;
                Step::Manipulation(settings, Box::new(source), plan)
            }
            Request::Intensity(s) => return self.intensity(s).map(|_| None),
            _ => return Ok(None),
        };
        Ok(Some(Task(step)))
    }

    /// Takes the results of all jobs in order of time, and remembers the result. An analysis with
    /// another stage returns that.
    pub fn finish(&mut self, task: Task, parts: &[Vec<f64>]) -> Result<Option<Task>> {
        match task.0 {
            Step::Resample(what, sound, rate) => {
                let sound = resample::finish(&sound, rate, parts)?;
                return Ok(Some(Task(match what {
                    Resampled::Formants(s) => {
                        Step::Formants(s, formant::Plan::from_resampled(sound, &s)?)
                    }
                    Resampled::Cpps(s, from, to) => {
                        Step::Cpps((s, from, to), cepstrum::Plan::from_resampled(sound, &s)?)
                    }
                })));
            }
            Step::Pitch(s, plan) => remember(&mut self.pitch, &s, plan.finish(parts)?),
            Step::Formants(s, plan) => remember(&mut self.formants, &s, plan.finish(parts)?),
            Step::Cpps(key, plan) => {
                let cpps = cepstrum::mean_prominence(&plan.finish(parts)?.1);
                remember(&mut self.cpps, &key, cpps)
            }
            Step::Harmonicity(s, plan) => remember(&mut self.harmonicity, &s, plan.finish(parts)?),
            Step::Voice(s, plan) => {
                let voice = Voice::new(&self.sound, plan.finish(parts)?, &s);
                remember(&mut self.voice, &s, voice)
            }
            Step::Manipulation(s, source, plan) => {
                let pitch = plan.finish(parts)?;
                let pulses = crate::pulses::from_sound_and_pitch(&source, &pitch);
                remember(&mut self.manipulation, &s, (pitch, pulses))
            }
        }?;
        Ok(None)
    }
}

fn remember<S: PartialEq + Copy, T, const N: usize>(
    cache: &mut Cache<S, T, N>,
    settings: &S,
    result: T,
) -> Result<()> {
    cache.get(settings, || Ok(result)).map(|_| ())
}
