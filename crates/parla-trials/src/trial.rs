//! One trial: its recording, the analyses of it, and what they give at any settings.
use crate::{
    contour::{Contour, Envelope},
    edges::{self, Edges},
    free_speech::{self, CheckError, Checked, EdgeInput},
    order,
    quality::{self, Quality},
    session::{TrialSettings, Voice, VowelSettings},
    wave_viewer::{self, is_blank, Tracks, HIGHEST_ORDER, LOWEST_ORDER, STANDARD_THRESHOLD},
    Result,
};
use parla_core::Sampled;
use serde::{Deserialize, Serialize};
use std::ops::{Range, RangeInclusive};

pub struct Trial {
    pub number: usize,
    pub samples: Vec<f64>,
    pub rate: f64,
    pub stimulus: Option<f64>,
    /// wave_viewer's.
    pub amplitude: Vec<f64>,
    pub contour: Contour,
    pub edges: Edges,
    /// Of the room without speech.
    room: Option<Envelope>,
    analyses: Vec<Analysis>,
    /// Orders that are considered for the voice.
    compared: RangeInclusive<usize>,
}

/// At most this many analyses with other pre-emphasis or windows are kept, beside the first.
const KEPT_ANALYSES: usize = 7;
/// Frames this near (s) to a stretch are computed with it.
const AROUND: f64 = 0.05;
const EVERYTHING: [f64; 2] = [0.0, f64::MAX];

struct Analysis {
    tracks: Tracks,
    /// At the times of the frames.
    amplitudes: Vec<f64>,
}

impl Analysis {
    /// F1, F2 or F3 (`n` from 0), blank below the threshold.
    fn track(&self, order: usize, n: usize, threshold: f64) -> Vec<f64> {
        let value = |(f, a): (&wave_viewer::Frame, &f64)| {
            if is_blank(*a, threshold) {
                f64::NAN
            } else {
                f.frequency[n]
            }
        };
        self.tracks
            .at(order)
            .iter()
            .zip(&self.amplitudes)
            .map(value)
            .collect()
    }
}

/// The order and those on either side, which show how much depends on it.
fn near(order: usize) -> RangeInclusive<usize> {
    order.saturating_sub(1).max(LOWEST_ORDER)..=(order + 1).min(HIGHEST_ORDER)
}

/// Puts results for these orders at the places `order - LOWEST_ORDER`.
fn by_place<T: Default + Clone>(
    orders: &RangeInclusive<usize>,
    results: impl Iterator<Item = T>,
) -> Vec<T> {
    let mut all = vec![T::default(); orders.start().saturating_sub(LOWEST_ORDER)];
    all.extend(results);
    all
}

/// What the lab's tools would give, and what the doubts are based on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Measurement {
    pub trial: usize,
    pub bad: bool,
    pub onset: Option<f64>,
    pub offset: Option<f64>,
    pub edges: EdgeSource,
    pub duration: Option<f64>,
    pub f1: Option<f64>,
    pub f2: Option<f64>,
    pub f0: Option<f64>,
    pub used: VowelSettings,
    pub check: Option<CheckError>,
    #[serde(skip)]
    pub evidence: Evidence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EdgeSource {
    Set,
    Threshold,
}

/// Not shown, but reasons are made from it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    /// Largest steps between frames (Hz) in the vowel, and in its middle half.
    pub steps: [f64; 2],
    pub middle_steps: [f64; 2],
    /// Share of blank frames in the middle half.
    pub blank: f64,
    pub quality: Quality,
    /// The value with the edges that the signal suggests, everything else equal.
    pub at_suggested_edges: [Option<f64>; 2],
    /// How far the value could move (|ln|) if the suggested edges were at the ends of their plausible ranges.
    pub edge_effect: f64,
    /// Mean level in the vowel (dB re full scale).
    pub level: f64,
    /// Mean strength of the periodicity in the middle half, 0 to 1.
    pub voicing: f64,
    /// Another voice or an earlier attempt: see `edges::second_voice`.
    pub second_voice: Option<f64>,
    /// Level at F1 and F2 over that of the room (dB); large if the recording has no quiet part to compare with.
    pub over_room: [f64; 2],
    /// Share of the middle half's frames in which F1 or F2 is more than 15 % from the value.
    pub stray: f64,
    /// Samples at the limits of the recording, in runs of three or more.
    pub clipped: usize,
    /// There is a vowel in the signal, but nothing in it is louder than the threshold.
    pub too_quiet: bool,
    /// Seconds between the vowel's suggested edges and the ends of the recording.
    pub room: [f64; 2],
    /// The tracks in the vowel as they are drawn (between the edges that were set, or else those that are suggested), at the orders considered for the voice; the first place is for
    /// `LOWEST_ORDER`. Empty if not computed.
    pub orders: Vec<AsDrawn>,
}

/// One order between the vowel's edges.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AsDrawn {
    pub f1: Option<f64>,
    pub f2: Option<f64>,
    /// Whether F1, F2, F3 leave their course visibly anywhere in the vowel.
    pub jumps: [bool; wave_viewer::FORMANTS],
}

/// What does not depend on settings, except on the standard ones; for comparing trials with each other.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub trial: usize,
    pub edges: Edges,
    /// At the suggested edges, at the orders considered for the voice; the first place is for `LOWEST_ORDER`.
    pub orders: Vec<Quality>,
    pub f0: Option<f64>,
    pub level: f64,
    /// 10th percentile of the amplitude in the vowel, for choosing a threshold.
    pub quiet: f64,
}

/// Tracks to draw, blank below the threshold.
pub struct Drawn {
    pub axis: Sampled,
    pub orders: Vec<usize>,
    pub formants: [Vec<f32>; wave_viewer::FORMANTS],
}

impl Trial {
    pub fn new(number: usize, samples: Vec<f64>, rate: f64, stimulus: Option<f64>) -> Trial {
        let contour = Contour::new(&samples, rate);
        let edges = edges::find(&contour, samples.len() as f64 / rate);
        let quiet = contour.quiet_times(40);
        Trial {
            number,
            amplitude: wave_viewer::amplitude(&samples, rate),
            room: (!quiet.is_empty()).then(|| Envelope::at_times(&samples, rate, &quiet, None)),
            contour,
            edges,
            samples,
            rate,
            stimulus,
            analyses: Vec::new(),
            compared: order::considered(None),
        }
    }

    pub fn duration(&self) -> f64 {
        self.samples.len() as f64 / self.rate
    }

    /// The place in `analyses` of this window and pre-emphasis. The first analysis stays; it has the vowel's settings.
    fn analysis(&mut self, settings: &VowelSettings) -> Result<usize> {
        let same = |a: &Analysis| {
            a.tracks.window == settings.window && a.tracks.preemph == settings.preemph
        };
        if let Some(at) = self.analyses.iter().position(same) {
            return Ok(at);
        }
        if self.analyses.len() > KEPT_ANALYSES {
            self.analyses.remove(1);
        }
        let tracks = Tracks::new(&self.samples, self.rate, settings.window, settings.preemph)?;
        let at_time = |t: &f64| wave_viewer::amplitude_at(&self.amplitude, self.rate, *t);
        self.analyses.push(Analysis {
            amplitudes: tracks.times.iter().map(at_time).collect(),
            tracks,
        });
        Ok(self.analyses.len() - 1)
    }

    /// Computes what is missing at these orders between two times, where the amplitude reaches the threshold.
    fn complete(
        &mut self,
        at: usize,
        orders: RangeInclusive<usize>,
        threshold: f64,
        span: [f64; 2],
    ) -> Result<&Analysis> {
        let Analysis { tracks, amplitudes } = &mut self.analyses[at];
        let inside = |t: f64| t >= span[0] - AROUND && t <= span[1] + AROUND;
        let wanted: Vec<bool> = (tracks.times.iter().zip(&*amplitudes))
            .map(|(t, a)| inside(*t) && !is_blank(*a, threshold))
            .collect();
        if !tracks.has(&orders, |i| wanted[i]) {
            // More than asked for, so that a somewhat lower threshold needs no new analysis.
            let peak = amplitudes.iter().copied().fold(0.0, f64::max);
            let generous = (0.4 * threshold).min(0.03 * peak);
            let times = tracks.times.clone();
            tracks.require(&self.samples, self.rate, orders, |i| {
                inside(times[i]) && !is_blank(amplitudes[i], generous)
            })?;
        }
        Ok(&self.analyses[at])
    }

    /// The vowel's edges at these settings.
    fn edges_at(
        &self,
        own: &TrialSettings,
        threshold: f64,
        times: &[f64],
        amplitudes: &[f64],
    ) -> (Option<(f64, f64)>, EdgeSource) {
        let input = EdgeInput {
            amplitude: &self.amplitude,
            rate: self.rate,
            times,
            frame_amplitude: amplitudes,
            threshold,
        };
        let source = if own.onset.is_some() {
            EdgeSource::Set
        } else {
            EdgeSource::Threshold
        };
        let onset = own.onset.or_else(|| {
            free_speech::onset_from_amplitude(&input)
                .filter(|o| o.1)
                .map(|o| o.0)
        });
        let edges = onset.and_then(|onset| {
            let offset = own.offset;
            let offset = offset.or_else(|| free_speech::offset_from_amplitude(&input, onset))?;
            Some((onset, offset))
        });
        (edges, source)
    }

    pub fn measure(&mut self, used: &VowelSettings, own: &TrialSettings) -> Result<Measurement> {
        let suggested = self.edges.vowel();
        let (samples, rate, stimulus, number) =
            (self.samples.len(), self.rate, self.stimulus, self.number);
        let bad = own.bad == Some(true);
        let at = self.analysis(used)?;
        let analysis = &self.analyses[at];
        let times = analysis.tracks.times.clone();
        let (edges, source) = self.edges_at(own, used.threshold, &times, &analysis.amplitudes);
        let mut result = Measurement {
            trial: number,
            bad,
            onset: edges.map(|e| e.0),
            offset: edges.map(|e| e.1),
            edges: source,
            duration: edges.map(|e| e.1 - e.0),
            f1: None,
            f2: None,
            f0: None,
            used: *used,
            check: Some(if bad {
                CheckError::Bad
            } else {
                CheckError::MissingFormants
            }),
            evidence: Evidence {
                blank: 1.0,
                level: f64::from(crate::contour::decibels(0.0)),
                too_quiet: suggested.is_some(),
                ..Default::default()
            },
        };
        let Some((onset, offset)) = edges else {
            return Ok(result);
        };
        let mut span = [onset, offset];
        if let (Some(a), Some(b)) = (self.edges.onset, self.edges.offset) {
            span = [onset.min(a.range[0]), offset.max(b.range[1])];
        }
        let orders = near(used.nlpc);
        let analysis = self.complete(at, orders.clone(), used.threshold, span)?;
        let track = |n| analysis.track(used.nlpc, n, used.threshold);
        let (f1, f2) = (track(0), track(1));
        let frames = free_speech::frames_between(times.len(), |i| times[i], onset, offset);
        let (v1, v2) = (&f1[frames.clone()], &f2[frames.clone()]);
        let in_samples =
            free_speech::frames_between(self.amplitude.len(), |i| i as f64 / rate, onset, offset);
        let (first, last) = (
            in_samples.start,
            in_samples.end.saturating_sub(1).min(samples),
        );
        result.f1 = free_speech::summary(v1);
        result.f2 = free_speech::summary(v2);
        result.check = free_speech::check(&Checked {
            bad,
            f1: v1,
            f2: v2,
            first: first as f64 / rate,
            last: last as f64 / rate,
            duration: offset - onset,
            stimulus,
        });
        let middle = free_speech::middle_half(frames.len());
        let strays = |i: &usize| {
            let far = |v: f64, value: Option<f64>| {
                quality::ratio(Some(v), value).is_some_and(|r| r > 0.15)
            };
            far(v1[*i], result.f1) || far(v2[*i], result.f2)
        };
        let stray = middle.clone().filter(strays).count() as f64 / middle.len().max(1) as f64;
        let blank = v1[middle.clone()].iter().filter(|f| f.is_nan()).count();
        result.f0 = self.median_f0(onset, offset);
        let at_suggested_edges = suggested.map_or([None; 2], |(a, b)| {
            let part = free_speech::frames_between(times.len(), |i| times[i], a, b);
            [
                free_speech::summary(&f1[part.clone()]),
                free_speech::summary(&f2[part]),
            ]
        });
        let edge_effect = self.edge_effect(&times, &f1, &f2);
        let place = used.nlpc - orders.start();
        let quality =
            self.quality(at, used.threshold, orders, frames.clone(), [onset, offset])[place];
        let orders = if at == 0 {
            self.complete(at, self.compared.clone(), used.threshold, [onset, offset])?;
            // Where nobody set the edges, those that follow from the threshold take in parts of the consonants, where tracks break
            // at any order. The vowel itself is what an order is judged by.
            let mut vowel = frames;
            if let (EdgeSource::Threshold, Some((a, b))) = (source, suggested) {
                let proper = free_speech::frames_between(times.len(), |i| times[i], a, b);
                vowel = vowel.start.max(proper.start)
                    ..vowel.end.min(proper.end).max(vowel.start.max(proper.start));
            }
            self.as_drawn(at, used.threshold, vowel)
        } else {
            Vec::new()
        };
        result.evidence = Evidence {
            steps: [free_speech::largest_step(v1), free_speech::largest_step(v2)],
            middle_steps: [
                free_speech::largest_step(&v1[middle.clone()]),
                free_speech::largest_step(&v2[middle.clone()]),
            ],
            blank: blank as f64 / middle.len().max(1) as f64,
            quality,
            at_suggested_edges,
            edge_effect,
            level: self.level(onset, offset),
            voicing: self.voicing(onset, offset),
            over_room: self.over_room([result.f1, result.f2], onset, offset),
            stray,
            second_voice: edges::second_voice(&self.contour, onset, offset),
            clipped: self.clipped(onset, offset),
            too_quiet: false,
            room: self
                .edges
                .vowel()
                .map_or([f64::MAX; 2], |(a, b)| [a, self.duration() - b]),
            orders,
        };
        Ok(result)
    }

    /// About the value that `measure` would give between two times, from a quarter of the frames and without anything else.
    pub fn glance(
        &mut self,
        used: &VowelSettings,
        [onset, offset]: [f64; 2],
    ) -> Result<[Option<f64>; 2]> {
        let at = self.analysis(used)?;
        let Analysis { tracks, amplitudes } = &mut self.analyses[at];
        let times = tracks.times.clone();
        let frames = free_speech::frames_between(times.len(), |i| times[i], onset, offset);
        let middle = free_speech::middle_half(frames.len());
        let some: Vec<usize> = middle.step_by(4).map(|i| frames.start + i).collect();
        let order = used.nlpc..=used.nlpc;
        tracks.require(&self.samples, self.rate, order, |i| some.contains(&i))?;
        let value = |n: usize| {
            let open = some
                .iter()
                .filter(|i| !is_blank(amplitudes[**i], used.threshold));
            let mut all: Vec<f64> = open
                .map(|i| tracks.at(used.nlpc)[*i].frequency[n])
                .collect();
            all.retain(|f| !f.is_nan());
            free_speech::median(&mut all)
        };
        Ok([value(0), value(1)])
    }

    /// The frames must be computed.
    fn quality(
        &self,
        at: usize,
        threshold: f64,
        orders: RangeInclusive<usize>,
        frames: Range<usize>,
        [onset, offset]: [f64; 2],
    ) -> Vec<Quality> {
        let f0 = self.median_f0(onset, offset);
        let quarter = (offset - onset) / 4.0;
        let (from, to) = (onset + quarter, offset - quarter);
        let envelope = Envelope::new(&self.samples, self.rate, from, to, f0);
        let Analysis { tracks, amplitudes } = &self.analyses[at];
        quality::by_order(tracks, orders, amplitudes, threshold, frames, &envelope)
    }

    fn edge_effect(&self, times: &[f64], f1: &[f64], f2: &[f64]) -> f64 {
        let (Some(onset), Some(offset)) = (self.edges.onset, self.edges.offset) else {
            return 0.0;
        };
        let value = |a: f64, b: f64| {
            let part = free_speech::frames_between(times.len(), |i| times[i], a, b);
            [
                free_speech::summary(&f1[part.clone()]),
                free_speech::summary(&f2[part]),
            ]
        };
        let usual = value(onset.time, offset.time);
        let mut largest: f64 = 0.0;
        for a in onset.range {
            for b in offset.range {
                for (x, y) in value(a, b).into_iter().zip(usual) {
                    largest = largest.max(quality::ratio(x, y).unwrap_or(1.0));
                }
            }
        }
        largest
    }

    fn over_room(&self, values: [Option<f64>; 2], onset: f64, offset: f64) -> [f64; 2] {
        let Some(room) = &self.room else {
            return [99.0; 2];
        };
        let quarter = (offset - onset) / 4.0;
        let vowel = Envelope::new(
            &self.samples,
            self.rate,
            onset + quarter,
            offset - quarter,
            None,
        );
        values.map(|f| f.map_or(99.0, |f| vowel.at(f) - room.at(f)))
    }

    fn voicing(&self, onset: f64, offset: f64) -> f64 {
        let quarter = (offset - onset) / 4.0;
        let part = &self.contour.voicing[self.contour.range(onset + quarter, offset - quarter)];
        part.iter().map(|v| f64::from(*v)).sum::<f64>() / part.len().max(1) as f64
    }

    fn clipped(&self, onset: f64, offset: f64) -> usize {
        let peak = self.samples.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
        let index = |t: f64| ((t * self.rate) as usize).min(self.samples.len());
        let part = &self.samples[index(onset)..index(offset).max(index(onset))];
        // A recording can be clipped before it is scaled to the file, but not at a whisper.
        if peak < 0.3 {
            return 0;
        }
        let flat = part.chunk_by(|a, b| {
            (a >= &(0.999 * peak)) == (b >= &(0.999 * peak))
                && (a <= &(-0.999 * peak)) == (b <= &(-0.999 * peak))
        });
        flat.filter(|run| run.len() >= 3 && run[0].abs() >= 0.999 * peak)
            .map(<[f64]>::len)
            .sum()
    }

    fn as_drawn(&self, at: usize, threshold: f64, frames: Range<usize>) -> Vec<AsDrawn> {
        let one = |order: usize| {
            let part =
                |n: usize| self.analyses[at].track(order, n, threshold)[frames.clone()].to_vec();
            let all: [Vec<f64>; wave_viewer::FORMANTS] = std::array::from_fn(part);
            AsDrawn {
                f1: free_speech::summary(&all[0]),
                f2: free_speech::summary(&all[1]),
                jumps: std::array::from_fn(|n| quality::jumps(&all[n])),
            }
        };
        by_place(&self.compared, self.compared.clone().map(one))
    }

    fn median_f0(&self, onset: f64, offset: f64) -> Option<f64> {
        let mut f0: Vec<f64> = self.contour.f0[self.contour.range(onset, offset)]
            .iter()
            .filter(|f| !f.is_nan())
            .map(|f| f64::from(*f))
            .collect();
        free_speech::median(&mut f0)
    }

    fn level(&self, onset: f64, offset: f64) -> f64 {
        let levels = &self.contour.level[self.contour.range(onset, offset)];
        levels.iter().map(|l| f64::from(*l)).sum::<f64>() / levels.len().max(1) as f64
    }

    /// The trial by itself, with its suggested edges.
    pub fn summary(&mut self, settings: &VowelSettings, voice: Option<Voice>) -> Result<Summary> {
        self.compared = order::considered(voice);
        let orders = self.compared.clone();
        let used = VowelSettings {
            threshold: settings.threshold.min(STANDARD_THRESHOLD),
            ..*settings
        };
        let mut result = Summary {
            trial: self.number,
            edges: self.edges.clone(),
            orders: Vec::new(),
            f0: None,
            level: f64::from(crate::contour::decibels(0.0)),
            quiet: 0.0,
        };
        if let Some((onset, offset)) = self.edges.vowel() {
            let at = self.analysis(&used)?;
            let times = &self.analyses[at].tracks.times;
            let frames = free_speech::frames_between(times.len(), |i| times[i], onset, offset);
            let mut inside: Vec<f64> = self.analyses[at].amplitudes[frames.clone()].to_vec();
            inside.sort_by(f64::total_cmp);
            result.quiet = inside.get(inside.len() / 10).copied().unwrap_or(0.0);
            // A quiet voice is judged by its formants, not by the threshold, which can still be changed.
            let threshold = used.threshold.min(0.5 * result.quiet);
            // With what `measure` needs as long as nobody has set any edges, because one analysis is quicker than two.
            let analysis = &self.analyses[at];
            let (times, amplitudes) = (&analysis.tracks.times, &analysis.amplitudes);
            let plain = self.edges_at(
                &TrialSettings::default(),
                settings.threshold,
                times,
                amplitudes,
            );
            let (a, b) = plain.0.unwrap_or((onset, offset));
            let span = [onset.min(a), offset.max(b)];
            self.complete(at, orders.clone(), threshold, span)?;
            let found = self.quality(at, threshold, orders.clone(), frames, [onset, offset]);
            result.orders = by_place(&orders, found.into_iter());
            result.f0 = self.median_f0(onset, offset);
            result.level = self.level(onset, offset);
        }
        Ok(result)
    }

    /// The whole tracks as the lab's tools save them: times, F1, F2.
    pub fn values(&mut self, used: &VowelSettings) -> Result<(Vec<f64>, Vec<f64>, Vec<f64>)> {
        let at = self.analysis(used)?;
        let analysis = self.complete(at, used.nlpc..=used.nlpc, used.threshold, EVERYTHING)?;
        let track = |n| analysis.track(used.nlpc, n, used.threshold);
        Ok((analysis.tracks.times.clone(), track(0), track(1)))
    }

    /// What the lab's tools take for the vowel if nothing is above the threshold: from the start of the recording.
    pub fn edges_without_onset(&mut self, used: &VowelSettings) -> Result<Option<(f64, f64)>> {
        let at = self.analysis(used)?;
        let Analysis { tracks, amplitudes } = &self.analyses[at];
        let input = EdgeInput {
            amplitude: &self.amplitude,
            rate: self.rate,
            times: &tracks.times,
            frame_amplitude: amplitudes,
            threshold: used.threshold,
        };
        Ok(free_speech::offset_from_amplitude(&input, 0.0).map(|offset| (0.0, offset)))
    }

    /// The tracks at these orders, or only between two times.
    pub fn draw(
        &mut self,
        used: &VowelSettings,
        orders: &[usize],
        part: Option<[f64; 2]>,
    ) -> Result<Drawn> {
        let exist = |o: &usize| (LOWEST_ORDER..=HIGHEST_ORDER).contains(o);
        let orders: Vec<usize> = orders.iter().copied().filter(exist).collect();
        let at = self.analysis(used)?;
        if let (Some(first), Some(last)) = (orders.iter().min(), orders.iter().max()) {
            // Together, because they share most of the work.
            let part = part.unwrap_or(EVERYTHING);
            self.complete(at, *first..=*last, used.threshold, part)?;
        }
        let analysis = &self.analyses[at];
        let row = |order: &usize, n| {
            analysis
                .track(*order, n, used.threshold)
                .into_iter()
                .map(|f| f as f32)
        };
        Ok(Drawn {
            axis: analysis.tracks.axis,
            formants: std::array::from_fn(|n| orders.iter().flat_map(|o| row(o, n)).collect()),
            orders,
        })
    }
}
