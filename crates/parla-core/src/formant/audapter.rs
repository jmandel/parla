//! Audapter's formant tracker: TransShiftMex/lpc_formant.cpp and the choice of voiced sound in Audapter.cpp
//! (https://github.com/shanqing-cai/audapter_mex, version of 9 July 2021), by Shanqing Cai, Marc Boucek, Satrajit
//! Ghosh, Kevin Reilly and Virgilio Villacorta. The standard settings are those of getDefaultParams.m.
//!
//! Audapter works while a person speaks. Here it gets a finished recording, resampled to its 12 kHz with Praat's
//! method and scaled to a peak of 0.9, because its threshold for silence depends on the level.
use super::{Formant, FormantFrame, FormantPoint, MAX_FRAMES};
use crate::{
    elementary::cos,
    fftpack::Fftpack,
    parallel::map_ranges,
    resample::{resample, PRECISION},
    roots::RootFinder,
    Error, Result, Sampled, Sound,
};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, f64::consts::PI};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudapterSettings {
    /// `None` = 13 for a man and 11 for others.
    pub order: Option<u8>,
    /// Cepstral liftering, which smooths the harmonics away before linear prediction.
    pub liftering: bool,
    pub past: Past,
}

impl Default for AudapterSettings {
    fn default() -> Self {
        AudapterSettings {
            order: None,
            liftering: true,
            past: Past::Average,
        }
    }
}

/// How earlier snapshots take part in the choice of the formants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Past {
    /// As in Audapter: the distance from a fading average of its own choices.
    Average,
    /// Not in Audapter: a Viterbi search over the snapshots so far. Each choice is made at once, as Audapter has to.
    Viterbi,
    /// Not in Audapter: every snapshot by itself.
    Nothing,
}

const RATE: f64 = 12000.0;
/// Samples from one snapshot to the next.
const STEP: usize = 16;
/// Of a snapshot, in steps, on each side of the one in the middle.
const SIDE: usize = 6;
const WINDOW: usize = STEP * (2 * SIDE + 1);
const FFT: usize = 1024;
const PRE_EMPHASIS: f64 = 0.98;
const PEAK: f64 = 0.9;
/// Of the smoothed level.
const SILENCE: f64 = 0.02;
/// Of the level to that of the pre-emphasised sound; below it is a fricative.
const FRICATIVE: f64 = 1.3;
const LEVEL_KEPT: f64 = 0.9;

const TRACKS: usize = 4;
/// In the original, one more than it says there: the last places can hold leftovers of earlier snapshots.
const PLACES: usize = 7;
const MOST_POLES: usize = 20;
const MINIMA: [f64; TRACKS] = [0.0, 350.0, 1200.0, 2000.0];
const MAXIMA: [f64; TRACKS] = [1500.0, 3500.0, 4500.0, 5000.0];
const START: [f64; TRACKS] = [500.0, 1500.0, 2500.0, 3500.0];
const BANDWIDTH_COST: f64 = 1.0;
const DISTANCE_COST: f64 = 0.8;
const JUMP_COST: f64 = 1.0;
/// Snapshots are 1.3 ms apart, so a jump from one to the next has to cost more than one from the average.
const VITERBI_JUMP_COST: f64 = 50.0;
const AVERAGE_KEPT: f64 = 0.95;
/// Snapshots in the mean at the end.
const SMOOTHED: usize = 8;

/// A resonance in one snapshot.
#[derive(Debug, Clone, Copy, Default)]
struct Pole {
    frequency: f64,
    /// 0 = nothing is there.
    radius: f64,
}

impl Pole {
    fn bandwidth(self) -> f64 {
        -self.radius.ln() * RATE / PI
    }
}

struct Voice {
    order: usize,
    /// Kept of the cepstrum.
    lifter: Option<usize>,
    references: [f64; TRACKS],
}

impl Voice {
    fn new(settings: &AudapterSettings, ceiling: f64) -> Result<Voice> {
        // The app's setting for a man is a ceiling of 5000 Hz.
        let man = ceiling > 0.0 && ceiling < 5250.0;
        let (order, lifter, f1, f2) = if man {
            (13, 50, 591.0, 1314.0)
        } else {
            (11, 30, 675.0, 1392.0)
        };
        let order = settings.order.map_or(order, usize::from);
        if !(2 * TRACKS..=MOST_POLES).contains(&order) {
            return Err(Error::Setting(format!(
                "The LPC order for Audapter's method should be from {} to {MOST_POLES}.",
                2 * TRACKS
            )));
        }
        Ok(Voice {
            order,
            lifter: settings.liftering.then_some(lifter),
            references: [f1, f2, START[2], START[3]],
        })
    }

    fn own_cost(&self, pole: Pole, track: usize) -> f64 {
        BANDWIDTH_COST * pole.bandwidth()
            + DISTANCE_COST * (pole.frequency - self.references[track]).abs()
    }
}

/// What does not depend on `AudapterSettings::past`, and takes nearly all the time.
pub(crate) struct Resonances {
    voice: Voice,
    axis: Sampled,
    snapshots: Vec<Snapshot>,
}

struct Snapshot {
    /// Largest squared sample.
    intensity: f64,
    /// The level in the middle and the resonances from low to high; `None` in silence and in fricatives.
    voiced: Option<(f64, Vec<Pole>)>,
}

impl Resonances {
    pub fn new(sound: &Sound, settings: &AudapterSettings, ceiling: f64) -> Result<Resonances> {
        let voice = Voice::new(settings, ceiling)?;
        if sound.axis.nx == 0 || sound.channels.is_empty() {
            return Err(Error::Analysis("The recording is empty.".into()));
        }
        let mut sound = sound.to_mono();
        if (sound.sample_rate() / RATE - 1.0).abs() > 1e-12 {
            sound = resample(&sound, RATE, PRECISION)?;
        }
        let axis = sound.axis;
        if axis.nx < WINDOW {
            return Err(Error::Analysis(
                "The recording is too short for Audapter's method.".into(),
            ));
        }
        let nx = (axis.nx - WINDOW) / STEP + 1;
        if nx as f64 > MAX_FRAMES {
            return Err(Error::Analysis(
                "The recording is too long for Audapter's method.".into(),
            ));
        }
        let peak = sound.peak();
        let mut samples = sound.channels.pop().unwrap_or_default();
        if peak > 0.0 {
            samples.iter_mut().for_each(|x| *x *= PEAK / peak);
        }
        let emphasised: Vec<f64> = std::iter::once(0.0)
            .chain(samples.iter().copied())
            .zip(&samples)
            .map(|(before, x)| x - PRE_EMPHASIS * before)
            .collect();
        let levels = levels(&samples, &emphasised, nx);
        let snapshots = map_ranges(nx, 128, |range| {
            let mut prediction = Prediction::new(&voice);
            let snapshot = |i: usize| {
                let window = &emphasised[i * STEP..i * STEP + WINDOW];
                Snapshot {
                    intensity: window.iter().fold(0.0, |most, x| f64::max(most, x * x)),
                    voiced: levels[i].map(|level| (level, prediction.poles(window))),
                }
            };
            Ok(range.map(snapshot).collect::<Vec<_>>())
        })?;
        Ok(Resonances {
            voice,
            axis: Sampled {
                nx,
                dx: STEP as f64 * axis.dx,
                x1: axis.x1 + 0.5 * (WINDOW - 1) as f64 * axis.dx,
                ..axis
            },
            snapshots: snapshots.into_iter().flatten().collect(),
        })
    }

    pub fn formants(&self, past: Past) -> Formant {
        let mut chooser = Chooser::new(past);
        let mut smoothing = Smoothing::default();
        let mut frame = |snapshot: &Snapshot| {
            let formants = match &snapshot.voiced {
                Some((level, poles)) => chooser
                    .choose(&self.voice, poles)
                    .map_or_else(Vec::new, |chosen| smoothing.next(*level, chosen)),
                None => {
                    chooser.silence();
                    smoothing = Smoothing::default();
                    Vec::new()
                }
            };
            FormantFrame {
                intensity: snapshot.intensity,
                formants,
            }
        };
        Formant {
            axis: self.axis,
            frames: self.snapshots.iter().map(&mut frame).collect(),
        }
    }
}

/// The level in the middle step of each snapshot; `None` in silence and in fricatives.
fn levels(samples: &[f64], emphasised: &[f64], nx: usize) -> Vec<Option<f64>> {
    let (mut smooth, mut smooth_emphasised) = (0.0, 0.0);
    (0..nx)
        .map(|i| {
            let middle = (i + SIDE) * STEP..(i + SIDE + 1) * STEP;
            let level = |x: &[f64]| (x.iter().map(|x| x * x).sum::<f64>() / STEP as f64).sqrt();
            let now = level(&samples[middle.clone()]);
            smooth = (1.0 - LEVEL_KEPT) * now + LEVEL_KEPT * smooth;
            smooth_emphasised =
                (1.0 - LEVEL_KEPT) * level(&emphasised[middle]) + LEVEL_KEPT * smooth_emphasised;
            let least = if smooth >= 2.0 * SILENCE {
                FRICATIVE / 1.3
            } else {
                FRICATIVE
            };
            (smooth >= SILENCE && smooth / smooth_emphasised >= least).then_some(now)
        })
        .collect()
}

/// Linear prediction by autocorrelation, and its resonances.
struct Prediction {
    order: usize,
    lifter: Option<usize>,
    window: Vec<f64>,
    fft: Fftpack,
    roots: RootFinder,
}

impl Prediction {
    fn new(voice: &Voice) -> Prediction {
        let turn = 2.0 * PI / (WINDOW + 1) as f64;
        Prediction {
            order: voice.order,
            lifter: voice.lifter,
            window: (1..=WINDOW)
                .map(|i| 0.5 - 0.5 * cos(turn * i as f64))
                .collect(),
            fft: Fftpack::new(FFT),
            roots: RootFinder::default(),
        }
    }

    /// From low to high.
    fn poles(&mut self, emphasised: &[f64]) -> Vec<Pole> {
        let mut x: Vec<f64> = emphasised
            .iter()
            .zip(&self.window)
            .map(|(x, w)| x * w)
            .collect();
        if let Some(kept) = self.lifter {
            x = self.without_harmonics(&x, kept);
        }
        let correlation: Vec<f64> = (0..=self.order)
            .map(|lag| x[lag..].iter().zip(&x).map(|(a, b)| a * b).sum())
            .collect();
        let mut coefficients = levinson(&correlation);
        coefficients.reverse();
        let mut poles: Vec<Pole> = self
            .roots
            .find_quickly(&coefficients)
            .iter()
            .map(|z| Pole {
                frequency: z.im.atan2(z.re) * RATE / (2.0 * PI),
                radius: z.norm(),
            })
            .collect();
        poles.sort_by(|a, b| a.frequency.total_cmp(&b.frequency));
        poles
    }

    /// The sound with the same spectrum but for its harmonics, and with all its waves in phase in the middle.
    fn without_harmonics(&mut self, x: &[f64], kept: usize) -> Vec<f64> {
        let mut data = x.to_vec();
        data.resize(FFT, 0.0);
        // Here and below as `Fftpack` has them: 0, then the real and the imaginary part of each bin, then the last.
        self.fft.forward(&mut data);
        let loudness = |power: f64| 0.5 * power.max(f64::MIN_POSITIVE).ln();
        data[0] = loudness(data[0] * data[0]);
        let (pairs, last) = data[1..].as_chunks_mut::<2>();
        for pair in pairs {
            *pair = [loudness(pair[0] * pair[0] + pair[1] * pair[1]), 0.0];
        }
        last.iter_mut().for_each(|x| *x = loudness(*x * *x));
        self.fft.backward(&mut data);
        // The cepstrum.
        for (i, c) in data.iter_mut().enumerate() {
            let low = i < kept || i > FFT - kept;
            *c = if low { *c / FFT as f64 } else { 0.0 };
        }
        self.fft.forward(&mut data);
        data[0] = data[0].exp();
        let (pairs, last) = data[1..].as_chunks_mut::<2>();
        for pair in pairs {
            *pair = [pair[0].exp(), 0.0];
        }
        last.iter_mut().for_each(|x| *x = x.exp());
        self.fft.backward(&mut data);
        let middle = WINDOW / 2;
        let mut result = vec![0.0; WINDOW];
        for i in 0..middle {
            result[middle + i] = data[i] / FFT as f64;
            result[middle - i] = result[middle + i];
        }
        result
    }
}

/// 1, a1, a2, ... of the filter that leaves the prediction error.
fn levinson(r: &[f64]) -> Vec<f64> {
    let mut a = vec![0.0; r.len()];
    a[0] = 1.0;
    let mut error = r[0];
    if error == 0.0 {
        return a;
    }
    for i in 1..r.len() {
        let sum: f64 = (0..i).map(|j| a[j] * r[i - j]).sum();
        let k = -sum / error;
        error *= 1.0 - k * k;
        let before = a.clone();
        for j in 1..i {
            a[j] += k * before[i - j];
        }
        a[i] = k;
    }
    a
}

type Chosen = [Pole; TRACKS];

enum Chooser {
    Average {
        average: [f64; TRACKS],
        /// Of the original, where they outlive the snapshot.
        places: [Pole; PLACES],
    },
    Viterbi {
        /// The choices of the last snapshot with the cheapest total of each.
        totals: Vec<(Chosen, f64)>,
    },
    Nothing,
}

impl Chooser {
    fn new(past: Past) -> Chooser {
        match past {
            Past::Average => Chooser::Average {
                average: START,
                places: Default::default(),
            },
            Past::Viterbi => Chooser::Viterbi { totals: Vec::new() },
            Past::Nothing => Chooser::Nothing,
        }
    }

    /// The average lasts through silence, as in the original.
    fn silence(&mut self) {
        match self {
            Chooser::Average { places, .. } => {
                places[..TRACKS].iter_mut().for_each(|p| p.radius = 0.0)
            }
            Chooser::Viterbi { totals } => totals.clear(),
            Chooser::Nothing => {}
        }
    }

    fn choose(&mut self, voice: &Voice, poles: &[Pole]) -> Option<Chosen> {
        match self {
            Chooser::Average { average, places } => {
                for (place, pole) in places.iter_mut().zip(poles) {
                    *place = *pole;
                }
                let chosen = assign(voice, places, average);
                places[..TRACKS].copy_from_slice(&chosen);
                for (average, pole) in average.iter_mut().zip(chosen) {
                    *average = (1.0 - AVERAGE_KEPT) * pole.frequency + AVERAGE_KEPT * *average;
                }
                Some(chosen)
            }
            Chooser::Viterbi { totals } => {
                let now: Vec<(Chosen, f64)> = choices(poles)
                    .into_iter()
                    .map(|chosen| {
                        let before = totals.iter().map(|(earlier, total)| {
                            let jumps = earlier.iter().zip(&chosen);
                            let jump: f64 =
                                jumps.map(|(a, b)| (a.frequency - b.frequency).abs()).sum();
                            total + VITERBI_JUMP_COST * jump
                        });
                        let before = before.reduce(f64::min).unwrap_or(0.0);
                        (chosen, before + own_costs(voice, &chosen))
                    })
                    .collect();
                // Totals would grow with the recording.
                let least = now.iter().map(|c| c.1).fold(f64::INFINITY, f64::min);
                *totals = now
                    .into_iter()
                    .map(|(chosen, total)| (chosen, total - least))
                    .collect();
                cheapest(totals.iter().copied())
            }
            Chooser::Nothing => cheapest(
                choices(poles)
                    .into_iter()
                    .map(|c| (c, own_costs(voice, &c))),
            ),
        }
    }
}

fn own_costs(voice: &Voice, chosen: &Chosen) -> f64 {
    let costs = chosen.iter().enumerate();
    costs
        .map(|(track, pole)| voice.own_cost(*pole, track))
        .sum()
}

fn cheapest(choices: impl Iterator<Item = (Chosen, f64)>) -> Option<Chosen> {
    choices.min_by(|a, b| a.1.total_cmp(&b.1)).map(|c| c.0)
}

/// All ways to take four resonances in order and within the limits; without any, the lowest four.
fn choices(poles: &[Pole]) -> Vec<Chosen> {
    fn extend(poles: &[Pole], chosen: Chosen, track: usize, all: &mut Vec<Chosen>) {
        if track == TRACKS {
            return all.push(chosen);
        }
        for (i, pole) in poles.iter().enumerate() {
            if pole.frequency > MINIMA[track] && pole.frequency < MAXIMA[track] {
                let mut chosen = chosen;
                chosen[track] = *pole;
                extend(&poles[i + 1..], chosen, track + 1, all);
            }
        }
    }
    let mut all = Vec::new();
    extend(poles, Chosen::default(), 0, &mut all);
    if all.is_empty() {
        all.extend(poles.first_chunk::<TRACKS>());
    }
    all
}

/// `trackPhi`: the cheapest way to give the resonances to the four formants, found formant by formant.
fn assign(voice: &Voice, places: &[Pole; PLACES], average: &[f64; TRACKS]) -> Chosen {
    const ROWS: usize = PLACES - TRACKS + 1;
    const NEVER: f64 = 1e7;
    // The cheapest total up to this formant if it takes this place or a lower one; for the last formant, this place.
    let mut totals = [[NEVER; ROWS]; TRACKS];
    for track in 0..TRACKS {
        let mut least = NEVER;
        for row in 0..ROWS {
            let pole = places[row + track];
            let mut total = NEVER;
            if pole.frequency > MINIMA[track] && pole.frequency < MAXIMA[track] {
                let jump = JUMP_COST * (pole.frequency - average[track]).abs();
                total = voice.own_cost(pole, track) + jump;
                if track > 0 {
                    total += totals[track - 1][row];
                }
                least = least.min(total);
            }
            totals[track][row] = if track < TRACKS - 1 { least } else { total };
        }
    }
    let mut rows = [0; TRACKS];
    let mut bound = ROWS;
    let mut row = 0;
    for track in (0..TRACKS).rev() {
        let mut least = NEVER;
        for (i, &total) in totals[track][..bound].iter().enumerate() {
            if total < least {
                (least, row) = (total, i);
            }
        }
        if row == 0 {
            break;
        }
        bound = row + 1;
        rows[track] = row;
    }
    std::array::from_fn(|track| places[rows[track] + track])
}

/// The mean of the last snapshots, in which loud ones count more.
#[derive(Default)]
struct Smoothing(VecDeque<(f64, Chosen)>);

impl Smoothing {
    fn next(&mut self, level: f64, chosen: Chosen) -> Vec<FormantPoint> {
        self.0.push_back((level, chosen));
        if self.0.len() > SMOOTHED {
            self.0.pop_front();
        }
        let sum: f64 = self.0.iter().map(|s| s.0).sum();
        if sum <= 1e-7 {
            return Vec::new();
        }
        (0..TRACKS)
            .map(|track| FormantPoint {
                frequency: self
                    .0
                    .iter()
                    .map(|(level, c)| level * c[track].frequency)
                    .sum::<f64>()
                    / sum,
                bandwidth: chosen[track].bandwidth(),
            })
            .collect()
    }
}
