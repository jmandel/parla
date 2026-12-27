//! Pitch candidates of single frames, by auto- or cross-correlation: `Sound_into_PitchFrame` in
//! `Sound_to_Pitch.cpp`, by Paul Boersma.
use crate::correlators::{Autocorrelator, CrossCorrelator, SHORT_LAG};
use crate::interpolate::{
    improve_maximum, improve_maximum_fast, value_at, PeakBound, PeakInterpolation,
};
use crate::parallel::JobReader;
use crate::pitch::{log2, Analysis, Candidate};
use crate::{Error, Result, Sampled};
use std::ops::Range;

/// What the search for candidates needs to know, for all frames of a recording.
#[derive(Debug, Clone)]
pub(crate) struct Search {
    cross: bool,
    accurate: bool,
    strongest_only: bool,
    periods_per_window: f64,
    floor: f64,
    /// At most half the sampling rate.
    pub ceiling: f64,
    max_candidates: usize,
    silence_threshold: f64,
    voicing_threshold: f64,
    octave_cost: f64,
    /// Highest absolute value in the recording, after subtracting the mean of the channel.
    pub global_peak: f64,
    /// Sampling period, time of the first sample and number of samples of the whole recording. All positions are
    /// computed from these, so a frame does not depend on which part of the samples is given.
    dx: f64,
    x1: f64,
    nx: usize,
}

/// Lengths in samples, except the duration.
#[derive(Debug, Clone, Copy)]
struct Geometry {
    needed_duration: f64,
    /// The longest one.
    period: usize,
    half_window: usize,
    maximum_lag: usize,
    /// The correlation is known up to this lag, for interpolating between lags.
    interpolation_lag: usize,
}

impl Search {
    /// Without the global peak. The settings must have been checked.
    pub fn new(analysis: &Analysis, sampling: &Sampled) -> Result<Self> {
        let search = Search {
            cross: analysis.cross,
            accurate: analysis.accurate,
            strongest_only: analysis.strongest_only,
            periods_per_window: analysis.periods_per_window,
            floor: analysis.floor,
            ceiling: analysis.ceiling.min(0.5 / sampling.dx),
            max_candidates: analysis
                .max_candidates
                .max((analysis.ceiling / analysis.floor).min(1e6) as usize),
            silence_threshold: analysis.silence_threshold,
            voicing_threshold: analysis.voicing_threshold,
            octave_cost: analysis.octave_cost,
            global_peak: 0.0,
            dx: sampling.dx,
            x1: sampling.x1,
            nx: sampling.nx,
        };
        let geometry = search.geometry();
        let duration = sampling.duration();
        let lowest_floor = search.window_periods() / duration;
        if search.floor < lowest_floor {
            return Err(Error::Analysis(format!(
                "The recording is too short for a pitch floor of {} Hz: the floor must be at least {lowest_floor:.1} Hz.",
                search.floor
            )));
        }
        if geometry.half_window < 2 {
            return Err(Error::Setting(
                "The analysis window is too short: choose a lower pitch floor.".into(),
            ));
        }
        Ok(search)
    }

    pub fn write(&self, job: &mut Vec<f64>) {
        job.extend([self.cross, self.accurate, self.strongest_only].map(f64::from));
        job.extend([self.periods_per_window, self.floor, self.ceiling]);
        job.push(self.max_candidates as f64);
        job.extend([self.silence_threshold, self.voicing_threshold]);
        job.extend([self.octave_cost, self.global_peak, self.dx, self.x1]);
        job.push(self.nx as f64);
    }

    pub fn read(job: &mut JobReader) -> Result<Self> {
        let search = Search {
            cross: job.count()? == 1,
            accurate: job.count()? == 1,
            strongest_only: job.count()? == 1,
            periods_per_window: job.number()?,
            floor: job.number()?,
            ceiling: job.number()?,
            max_candidates: job.count()?,
            silence_threshold: job.number()?,
            voicing_threshold: job.number()?,
            octave_cost: job.number()?,
            global_peak: job.number()?,
            dx: job.number()?,
            x1: job.number()?,
            nx: job.count()?,
        };
        let sound = search.max_candidates >= 2
            && search.periods_per_window >= 1.0
            && search.floor > 0.0
            && search.dx > 0.0
            && search.geometry().half_window >= 2;
        if sound {
            Ok(search)
        } else {
            Err(JobReader::malformed())
        }
    }

    fn sampling_rate(&self) -> f64 {
        1.0 / self.dx
    }

    /// The Gaussian window, for accurate autocorrelation, is twice as long.
    fn window_periods(&self) -> f64 {
        if self.accurate && !self.cross {
            2.0 * self.periods_per_window
        } else {
            self.periods_per_window
        }
    }

    fn geometry(&self) -> Geometry {
        let periods = self.window_periods();
        let window_duration = periods / self.floor;
        let half_window = ((window_duration / self.dx).floor() as usize / 2).saturating_sub(1);
        let window = half_window.saturating_mul(2);
        let interpolation_depth = match (self.cross, self.accurate) {
            (true, _) => 1.0,
            (false, false) => 0.5,
            // Of twice the length.
            (false, true) => 0.25,
        };
        Geometry {
            needed_duration: if self.cross {
                1.0 / self.floor + window_duration
            } else {
                window_duration
            },
            period: (1.0 / self.dx / self.floor).floor() as usize,
            half_window,
            maximum_lag: ((window as f64 / periods).floor() as usize)
                .saturating_add(2)
                .min(window),
            interpolation_lag: (window as f64 * interpolation_depth).floor() as usize,
        }
    }

    /// Duration of the sound around the centre of a frame that is needed.
    pub fn needed_duration(&self) -> f64 {
        self.geometry().needed_duration
    }

    fn low_index(&self, time: f64) -> isize {
        let sampling = Sampled {
            xmin: 0.0,
            xmax: 0.0,
            nx: self.nx,
            dx: self.dx,
            x1: self.x1,
        };
        sampling.low_index(time)
    }

    /// Number of the first sample after the centre of a frame.
    fn centre(&self, time: f64) -> usize {
        usize::try_from(self.low_index(time).saturating_add(1)).unwrap_or(0)
    }

    /// The samples to correlate. The window is the first part; together with its shifted copies it is centred on the frame.
    fn cross_window(&self, geometry: &Geometry, time: f64) -> Range<usize> {
        let start = self.low_index(time - 0.5 * geometry.needed_duration);
        let start = usize::try_from(start).unwrap_or(0);
        let length = geometry.maximum_lag + 2 * geometry.half_window;
        start..start.saturating_add(length).min(self.nx)
    }

    /// All samples of the recording that a frame needs.
    pub fn samples(&self, time: f64) -> Range<usize> {
        let geometry = self.geometry();
        let (centre, reach) = (self.centre(time), geometry.half_window.max(geometry.period));
        let mut samples = centre.saturating_sub(reach)..centre.saturating_add(reach).min(self.nx);
        if self.cross {
            let cross = self.cross_window(&geometry, time);
            samples = samples.start.min(cross.start)..samples.end.max(cross.end);
        }
        samples
    }

    /// Strength of the voiceless candidate.
    pub fn unvoiced_strength(&self, intensity: f64) -> f64 {
        let silence = if self.silence_threshold <= 0.0 {
            0.0
        } else {
            2.0 - intensity / (self.silence_threshold / (1.0 + self.voicing_threshold))
        };
        self.voicing_threshold + silence.max(0.0)
    }
}

/// Finds the candidates of one frame after another, reusing its buffers.
pub(crate) struct Candidates<'a> {
    search: &'a Search,
    geometry: Geometry,
    /// Of each channel, the samples from number `offset` on.
    channels: &'a [&'a [f64]],
    offset: usize,
    correlator: Correlator,
    /// Of each channel, the part around the current frame, minus the local mean.
    segments: Vec<Vec<f64>>,
    means: Vec<f64>,
    /// Correlation from `-interpolation_lag` to `+interpolation_lag`.
    correlation: Vec<f64>,
    candidates: Vec<Candidate>,
    /// Lag in whole samples of each candidate; 0 for the voiceless one.
    lags: Vec<usize>,
    /// For `keep_strongest`.
    peak_bound: PeakBound,
    bounds: Vec<(f64, usize)>,
    kept: Vec<(usize, Candidate)>,
}

enum Correlator {
    Auto(Autocorrelator),
    Cross(CrossCorrelator),
}

fn too_short() -> Error {
    Error::Analysis("The recording is too short.".into())
}

impl<'a> Candidates<'a> {
    pub fn new(search: &'a Search, channels: &'a [&'a [f64]], offset: usize) -> Result<Self> {
        let geometry = search.geometry();
        let window = 2 * geometry.half_window;
        // Before reserving memory for it.
        if channels.iter().any(|channel| channel.len() < window) {
            return Err(too_short());
        }
        let correlator = if search.cross {
            let threshold = 0.5 * search.voicing_threshold;
            let maximum_lag = geometry.maximum_lag;
            let harmonicity = search.strongest_only;
            Correlator::Cross(CrossCorrelator::new(
                window,
                maximum_lag,
                threshold,
                harmonicity,
            ))
        } else {
            let maximum_lag = geometry.interpolation_lag;
            Correlator::Auto(Autocorrelator::new(window, maximum_lag, search.accurate))
        };
        Ok(Candidates {
            search,
            geometry,
            channels,
            offset,
            correlator,
            segments: vec![Vec::new(); channels.len()],
            means: vec![0.0; channels.len()],
            correlation: vec![0.0; 2 * geometry.interpolation_lag + 1],
            candidates: Vec::new(),
            lags: Vec::new(),
            peak_bound: PeakBound::default(),
            bounds: Vec::new(),
            kept: Vec::new(),
        })
    }

    /// Adds the intensity, the number of candidates, and the frequency and strength of each.
    pub fn add_frame(&mut self, time: f64, part: &mut Vec<f64>) -> Result<()> {
        let intensity = self.load(time)?;
        self.candidates.clear();
        self.lags.clear();
        self.candidates.push(Candidate {
            frequency: 0.0,
            strength: 0.0,
        });
        self.lags.push(0);
        if intensity > 0.0 {
            self.correlate(time)?;
            self.pick_peaks();
            if self.search.strongest_only {
                self.keep_strongest(intensity);
            } else {
                self.refine();
            }
        }
        part.extend([intensity, self.candidates.len() as f64]);
        part.extend(
            self.candidates
                .iter()
                .flat_map(|c| [c.frequency, c.strength]),
        );
        Ok(())
    }

    /// Where these samples of the recording are in the given ones.
    fn given(&self, samples: Range<usize>) -> Result<Range<usize>> {
        let start = samples.start.checked_sub(self.offset);
        let end = samples.end.checked_sub(self.offset);
        let inside = |given: &Range<usize>| {
            given.start <= given.end && self.channels.iter().all(|c| given.end <= c.len())
        };
        let given = start.zip(end).map(|(start, end)| start..end);
        given.filter(inside).ok_or_else(too_short)
    }

    /// Copies the window around `time`, minus the mean over one longest period on either side,
    /// and multiplied by the window function for autocorrelation.
    /// Returns the peak within half a period, relative to that of the whole sound.
    fn load(&mut self, time: f64) -> Result<f64> {
        let Geometry {
            period,
            half_window,
            ..
        } = self.geometry;
        let centre = self.search.centre(time);
        let around = |half: usize| {
            let start = centre.checked_sub(half).ok_or_else(too_short)?;
            self.given(start..centre.saturating_add(half))
        };
        let (window, periods) = (around(half_window)?, around(period)?);
        let half_period = period / 2 + 1;
        let middle = half_window.saturating_sub(half_period)
            ..(half_window + half_period).min(2 * half_window);
        let mut peak = 0.0_f64;
        let channels = self.channels.iter().zip(&mut self.segments);
        for ((channel, segment), mean) in channels.zip(&mut self.means) {
            *mean = channel[periods.clone()].iter().sum::<f64>() / (2 * period) as f64;
            segment.clear();
            segment.extend(channel[window.clone()].iter().map(|x| x - *mean));
            if let Correlator::Auto(auto) = &self.correlator {
                auto.apply_window(segment);
            }
            let near = segment[middle.clone()].iter();
            peak = near.fold(peak, |peak, x| peak.max(x.abs()));
        }
        Ok(if peak > self.search.global_peak {
            1.0
        } else if peak > 0.0 {
            peak / self.search.global_peak
        } else {
            0.0
        })
    }

    fn correlate(&mut self, time: f64) -> Result<()> {
        if self.search.cross {
            let samples = self.given(self.search.cross_window(&self.geometry, time))?;
            if samples.len() < 2 * self.geometry.half_window {
                return Err(too_short());
            }
            let channels = self.channels.iter().zip(&mut self.segments);
            for ((channel, segment), mean) in channels.zip(&self.means) {
                segment.clear();
                segment.extend(channel[samples.clone()].iter().map(|x| x - mean));
            }
        }
        match &mut self.correlator {
            Correlator::Auto(auto) => auto.correlate(&self.segments, &mut self.correlation),
            Correlator::Cross(cross) => cross.correlate(&self.segments, &mut self.correlation),
        }
        Ok(())
    }

    /// The strongest maxima of the correlation become candidates.
    fn pick_peaks(&mut self) {
        let sample_rate = self.search.sampling_rate();
        let centre = self.geometry.interpolation_lag;
        let r = &self.correlation[centre..];
        let threshold = 0.5 * self.search.voicing_threshold;
        let Geometry {
            maximum_lag,
            interpolation_lag,
            ..
        } = self.geometry;
        for i in 2..maximum_lag.min(interpolation_lag) {
            if r[i] > threshold && r[i] > r[i - 1] && r[i] >= r[i + 1] {
                let slope = 0.5 * (r[i + 1] - r[i - 1]);
                // Not 2 r[i] - r[i-1] - r[i+1], whose rounding errors can make it 0.
                let curvature = (r[i] - r[i - 1]) + (r[i] - r[i + 1]);
                self.candidates.push(Candidate {
                    frequency: sample_rate / (i as f64 + slope / curvature),
                    strength: 0.0,
                });
                self.lags.push(i);
            }
        }
        if self.candidates.len() > self.search.max_candidates {
            self.drop_weakest();
        }
    }

    /// Each peak too many replaces the weakest one before it, or is dropped if it is weaker still.
    fn drop_weakest(&mut self) {
        let sample_rate = self.search.sampling_rate();
        let floor = self.search.floor;
        // High frequencies are favoured, or else a perfectly periodic sound would be ambiguous.
        let rank = |c: &Candidate| c.strength - self.search.octave_cost * log2(floor / c.frequency);
        for c in &mut self.candidates[1..] {
            let position = sample_rate / c.frequency + self.geometry.interpolation_lag as f64;
            c.strength = reflect(value_at(&self.correlation, position, 30).unwrap_or(0.0));
        }
        for i in self.search.max_candidates..self.candidates.len() {
            let mut weakest = (0, 2.0);
            for (place, c) in self.candidates[..self.search.max_candidates]
                .iter()
                .enumerate()
                .skip(1)
            {
                let rank = rank(c);
                if rank < weakest.1 {
                    weakest = (place, rank);
                }
            }
            if weakest.0 > 0 && rank(&self.candidates[i]) > weakest.1 {
                self.candidates[weakest.0] = self.candidates[i];
                self.lags[weakest.0] = self.lags[i];
            }
        }
        self.candidates.truncate(self.search.max_candidates);
        self.lags.truncate(self.search.max_candidates);
    }

    /// Finds the exact top of each peak by sinc interpolation.
    fn refine(&mut self) {
        for i in 1..self.candidates.len() {
            self.candidates[i] = self.refined(i);
        }
    }

    fn refined(&self, i: usize) -> Candidate {
        let sample_rate = self.search.sampling_rate();
        let centre = self.geometry.interpolation_lag;
        let candidate = self.candidates[i];
        let method = if self.search.accurate || candidate.frequency > 0.3 * sample_rate {
            PeakInterpolation::Sinc700
        } else {
            PeakInterpolation::Sinc70
        };
        let peak = centre + self.lags[i];
        let slow = || improve_maximum(&self.correlation, peak, method);
        // At short lags the tolerance of the search is a large part of the lag, so follow Praat's steps exactly.
        let found = if self.lags[i] < SHORT_LAG && !self.search.strongest_only {
            slow()
        } else {
            match improve_maximum_fast(&self.correlation, peak, method) {
                // The harmonicity of an almost perfectly periodic sound depends on the last bits, through 1 - r.
                Some((_, strength)) if (strength - 1.0).abs() < 1e-6 => slow(),
                found => found,
            }
        };
        found.map_or(candidate, |(x, strength)| Candidate {
            frequency: sample_rate / (x - centre as f64),
            strength: reflect(strength),
        })
    }

    /// Refines only the peaks that can be the highest, and keeps only the highest: enough if there are no costs.
    fn keep_strongest(&mut self, intensity: f64) {
        // The path finder adds up strengths, which rounds differences smaller than this.
        const ALMOST_EQUAL: f64 = 1e-9;
        let mut best = self.search.unvoiced_strength(intensity);
        self.bounds.clear();
        if best <= 1.0 + ALMOST_EQUAL {
            let margin = PeakBound::margin(&self.correlation);
            for (i, lag) in self.lags.iter().enumerate().skip(1) {
                let peak = self.geometry.interpolation_lag + lag;
                let bound = self.peak_bound.highest_point(&self.correlation, peak) + margin;
                // One above 1 is reflected, so its bound says nothing.
                self.bounds
                    .push((if bound > 1.0 { f64::INFINITY } else { bound }, i));
            }
        }
        self.bounds.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        self.kept.clear();
        for &(bound, i) in &self.bounds {
            if bound < best - ALMOST_EQUAL {
                break;
            }
            let candidate = self.refined(i);
            if candidate.frequency < self.search.ceiling {
                best = best.max(candidate.strength);
                self.kept.push((i, candidate));
            }
        }
        self.kept.sort_unstable_by_key(|kept| kept.0);
        self.candidates.truncate(1);
        let strongest = self.kept.iter().map(|kept| kept.1);
        self.candidates
            .extend(strongest.filter(|c| c.strength >= best - ALMOST_EQUAL));
    }
}

/// Short windows can give correlations above 1.
fn reflect(strength: f64) -> f64 {
    if strength > 1.0 {
        1.0 / strength
    } else {
        strength
    }
}
