//! The best formant ceiling for one short stretch, such as a vowel: `Sound_to_Formant_interval` and
//! `Formants_getSmoothestInInterval` in LPC/FormantModeler.cpp, by David Weenink, after Escudero, Boersma, Rauber and
//! Bion (2009).
//!
//! In Praat 7.0.04 the commands To Formant (interval), its constrained and robust variants, Get optimal formant ceiling
//! and To OptimalCeilingTier stop with a fault, because `Sound_to_Formant_common` uses a sound before it exists. The
//! comparison with Praat uses the steps that they consist of, each of which is a command too.
use crate::{
    formant::{Formant, RobustSettings},
    formant_modeler::{Constraints, Modeler, ALL},
    formant_path::MARGIN,
    lpc::{self, LpcMethod, LpcSettings},
    parallel::map_ranges,
    resample::{resample, PRECISION},
    Error, Result, Sampled, Sound,
};
use serde::{Deserialize, Serialize};

/// The standard values are those of Praat's forms.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntervalSettings {
    /// Of the formant analysis, in seconds.
    pub window_length: f64,
    pub time_step: f64,
    /// Hz; there are `ceilings` of them at equal distances, from the lowest to the highest.
    pub lowest: f64,
    pub highest: f64,
    pub ceilings: usize,
    pub pre_emphasis_from: f64,
    pub smoothness: Smoothness,
    /// `None` = Burg's method.
    pub robust: Option<RobustSettings>,
}

/// What makes one analysis better than another.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Smoothness {
    /// Number of formants that count.
    pub tracks: usize,
    /// Of the curve through each: 1 = constant, 2 = straight line, 3 = parabola, 4 = cubic.
    pub coefficients: usize,
    /// Coefficients less than so many standard deviations from 0 are taken as 0.
    pub deviations: f64,
    /// Exponent of the weight of the variance of the coefficients.
    pub power: f64,
    /// Formants outside these regions count as less smooth.
    pub constraints: Option<Constraints>,
}

impl Default for Smoothness {
    fn default() -> Self {
        Smoothness {
            tracks: 4,
            coefficients: 4,
            deviations: 1.0,
            power: 1.5,
            constraints: None,
        }
    }
}

impl Default for IntervalSettings {
    fn default() -> Self {
        IntervalSettings {
            window_length: 0.015,
            time_step: 0.0025,
            lowest: 4500.0,
            highest: 6500.0,
            ceilings: 11,
            pre_emphasis_from: 50.0,
            smoothness: Smoothness::default(),
            robust: None,
        }
    }
}

impl IntervalSettings {
    /// What Praat uses for "To Formant (interval, constrained, robust)".
    pub fn standard_robust() -> RobustSettings {
        RobustSettings {
            deviations: 1.5,
            max_iterations: 3,
            tolerance: 1e-7,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Interval {
    pub ceilings: Vec<f64>,
    /// Lower is better. `None` if there are too few frames with formants.
    pub stresses: Vec<Option<f64>>,
    /// The index of the best ceiling.
    pub best: usize,
    /// With the best ceiling, the frames in the range.
    pub formant: Formant,
    /// With each ceiling, also the frames just before and after the range.
    pub candidates: Vec<Formant>,
}

/// Praat has no limit.
const MOST_CEILINGS: usize = 1000;

/// `from >= to` means the whole recording.
pub fn analyse(sound: &Sound, from: f64, to: f64, settings: &IntervalSettings) -> Result<Interval> {
    let Sampled { xmin, xmax, dx, .. } = sound.axis;
    let (from, to) = match from < to {
        true => (from.max(xmin), to.min(xmax)),
        false => (xmin, xmax),
    };
    let IntervalSettings {
        window_length,
        time_step,
        lowest,
        highest,
        ..
    } = *settings;
    if !(window_length > 0.0 && time_step > 0.0 && lowest > 0.0) {
        return Err(Error::Setting(
            "The window length, the time step and the lowest ceiling should be greater than 0."
                .into(),
        ));
    }
    if !(from < to && window_length.max(time_step) <= sound.axis.duration()) {
        return Err(Error::Analysis(
            "The range should be within the recording, and the window not longer than that.".into(),
        ));
    }
    if !(highest <= 0.5 / dx && lowest <= 0.5 / dx) {
        return Err(Error::Setting(format!(
            "The highest ceiling should not be above {:.0} Hz, half the sampling frequency of this recording.",
            0.5 / dx
        )));
    }
    if !(1..=MOST_CEILINGS).contains(&settings.ceilings) {
        return Err(Error::Setting(format!(
            "The number of ceilings should be from 1 to {MOST_CEILINGS}."
        )));
    }
    let ceilings: Vec<f64> = if lowest < highest && settings.ceilings > 1 {
        let step = (highest - lowest) / (settings.ceilings - 1) as f64;
        (0..settings.ceilings)
            .map(|i| lowest + i as f64 * step)
            .collect()
    } else {
        vec![lowest]
    };

    // Half a step later than the range, so that the frames are spread evenly in it.
    let part = padded_part(
        sound,
        from - window_length + time_step / 2.0,
        to + window_length + time_step / 2.0,
    )?;
    let part = resample(&part, 2.0 * highest, PRECISION)?;
    let lpc = LpcSettings {
        method: match settings.robust {
            Some(_) => LpcMethod::Robust,
            None => LpcMethod::Burg,
        },
        // Five formants, as in Praat.
        order: 10,
        window_length,
        time_step,
        pre_emphasis_from: settings.pre_emphasis_from,
        robust: settings.robust.unwrap_or_default(),
        ..Default::default()
    };
    let candidates = map_ranges(ceilings.len(), 1, |i| {
        let lpc = LpcSettings {
            max_frequency: Some(ceilings[i.start]),
            ..lpc
        };
        Ok(lpc::analyse(&part, &lpc)?.formants(MARGIN))
    })?;
    let stresses = settings.smoothness.of(&candidates, from, to)?;
    let best = least(&stresses).ok_or_else(|| {
        Error::Analysis(
            "No ceiling gives enough formants in this stretch. Choose a longer one, or fewer coefficients.".into(),
        )
    })?;
    Ok(Interval {
        formant: part_of(&candidates[best], from, to),
        ceilings,
        stresses,
        best,
        candidates,
    })
}

/// The index of the smoothest of several analyses of the same recording in a range; `from >= to` means all of it.
/// `None` if none can be judged. Those that have fewer formants than count in no frame at all do not take part.
pub fn smoothest(
    formants: &[Formant],
    from: f64,
    to: f64,
    smoothness: &Smoothness,
) -> Result<Option<usize>> {
    let mut domains = formants.iter().map(|f| (f.axis.xmin, f.axis.xmax));
    if let Some(first) = domains.next() {
        if !domains.all(|d| d == first) {
            return Err(Error::Analysis(
                "All analyses should start and end at the same times.".into(),
            ));
        }
        let inside = from >= to || (from >= first.0 && to <= first.1);
        if !inside {
            return Err(Error::Setting(
                "The range should be within the recording.".into(),
            ));
        }
    }
    let most = |f: &Formant| f.frames.iter().map(|f| f.formants.len()).max().unwrap_or(0);
    let enough = |f: &Formant| most(f) >= smoothness.tracks;
    if formants.len() > 1 && !formants.iter().any(enough) {
        return Err(Error::Analysis(format!(
            "None of the analyses has {} formants.",
            smoothness.tracks
        )));
    }
    if formants.len() == 1 {
        return Ok(Some(0));
    }
    let mut stresses = smoothness.of(formants, from, to)?;
    for (stress, formant) in stresses.iter_mut().zip(formants) {
        if !enough(formant) {
            *stress = None;
        }
    }
    Ok(least(&stresses))
}

/// The frames in a range, as `Formant_extractPart`.
pub fn part_of(formant: &Formant, from: f64, to: f64) -> Formant {
    let axis = formant.axis;
    let (from, to) = if from < to {
        (from, to)
    } else {
        (axis.xmin, axis.xmax)
    };
    let frames = axis.window(from, to);
    Formant {
        axis: Sampled {
            xmin: from,
            xmax: to,
            nx: frames.len(),
            x1: axis.x(frames.start),
            ..axis
        },
        frames: formant.frames.get(frames).unwrap_or_default().to_vec(),
    }
}

impl Smoothness {
    fn of(&self, formants: &[Formant], from: f64, to: f64) -> Result<Vec<Option<f64>>> {
        let tracks = match self.tracks {
            n @ 1..=MOST_TRACKS => vec![self.coefficients; n],
            _ => {
                return Err(Error::Setting(format!(
                    "The number of formant tracks should be from 1 to {MOST_TRACKS}."
                )))
            }
        };
        let mut modeler = Modeler::new(&tracks)?;
        let stress = |formant: &Formant| {
            let model = modeler.fit(&formant.axis, 0, &formant.frames, from, to)?;
            model.zero_uncertain(self.deviations);
            let factor = match &self.constraints {
                Some(constraints) => model.constraints_factor(constraints).ok_or_else(|| {
                    Error::Setting("The constraints need at least three formant tracks.".into())
                })?,
                None => 1.0,
            };
            Ok(model.stress(ALL, self.power).map(|s| s * factor))
        };
        formants.iter().map(stress).collect()
    }
}

const MOST_TRACKS: usize = 100;

/// The first of equal ones.
fn least(stresses: &[Option<f64>]) -> Option<usize> {
    let known = stresses.iter().enumerate();
    let known = known.filter_map(|(i, s)| Some((i, (*s)?)));
    known.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
}

/// `Sound_extractPart` with the same times as in the recording, and silence beyond its ends. The range must not be
/// much longer than the recording.
fn padded_part(sound: &Sound, from: f64, to: f64) -> Result<Sound> {
    let axis = sound.axis;
    let (first, last) = (axis.high_index(from), axis.low_index(to));
    let nx = usize::try_from(last - first + 1).unwrap_or(0);
    if nx == 0 {
        return Err(Error::Analysis(
            "There are no samples in this range.".into(),
        ));
    }
    let sample = |channel: &[f64], i: usize| {
        let i = usize::try_from(first + i as isize).ok();
        i.and_then(|i| channel.get(i).copied()).unwrap_or(0.0)
    };
    let channels = sound.channels.iter();
    Ok(Sound {
        axis: Sampled {
            xmin: from,
            xmax: to,
            nx,
            dx: axis.dx,
            x1: axis.x1 + first as f64 * axis.dx,
        },
        channels: channels
            .map(|c| (0..nx).map(|i| sample(c, i)).collect())
            .collect(),
    })
}
