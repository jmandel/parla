//! Pauses and speech as labelled intervals: "To TextGrid (silences)" and "To TextGrid (speech activity, LTSF)",
//! from Sound_and_TextGrid_extensions.cpp, Intensity_extensions.cpp, Sound_extensions.cpp, Spectrogram_extensions.cpp
//! and TextGrid_extensions.cpp, by David Weenink.
use crate::{
    elementary::cos,
    intensity::{self, Intensity, IntensitySettings},
    long_fft,
    parallel::map_ranges,
    spectrogram::{self, Spectrogram, SpectrogramSettings, WindowShape},
    textgrid::Interval,
    track::Track,
    Error, Result, Sampled, Sound,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// By loudness.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SilenceSettings {
    /// Lowest pitch in the recording, Hz; determines the window of the intensity.
    pub pitch_floor: f64,
    /// Seconds; `None` = automatic (0.8 periods of the floor).
    pub time_step: Option<f64>,
    /// dB; how far below the loudest moment a silence begins. Negative.
    pub threshold: f64,
    pub shortest_silence: f64,
    pub shortest_sounding: f64,
    pub silent_label: String,
    pub sounding_label: String,
    /// Praat's command for a Sound first keeps only 80 to 8000 Hz; the one for an Intensity cannot.
    pub band_filter: bool,
}

impl Default for SilenceSettings {
    fn default() -> Self {
        SilenceSettings {
            pitch_floor: 100.0,
            time_step: None,
            threshold: -25.0,
            shortest_silence: 0.1,
            shortest_sounding: 0.1,
            silent_label: "silent".into(),
            sounding_label: "sounding".into(),
            band_filter: true,
        }
    }
}

impl SilenceSettings {
    /// Those that matter for [`silence_intensity`], with standard values in place of the others.
    pub(crate) fn of_intensity(&self) -> Self {
        SilenceSettings {
            pitch_floor: self.pitch_floor,
            time_step: self.time_step,
            band_filter: self.band_filter,
            ..Default::default()
        }
    }
}

/// By the shape of the spectrum: that of noise is flat over a longer time, that of speech is not.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechActivitySettings {
    /// Seconds; `None` = automatic (0.01).
    pub time_step: Option<f64>,
    /// Seconds over which the flatness is measured.
    pub long_term_window: f64,
    /// Seconds over which the spectrum is averaged first.
    pub short_term_window: f64,
    pub min_frequency: f64,
    pub max_frequency: f64,
    /// Speech is where the flatness is lower than this.
    pub flatness_threshold: f64,
    /// dB below the loudest moment; what is softer is no speech either. At -50 or lower it does not count.
    pub silence_threshold: f64,
    pub shortest_non_speech: f64,
    pub shortest_speech: f64,
    pub non_speech_label: String,
    pub speech_label: String,
}

impl Default for SpeechActivitySettings {
    fn default() -> Self {
        SpeechActivitySettings {
            time_step: None,
            long_term_window: 0.3,
            short_term_window: 0.1,
            min_frequency: 70.0,
            max_frequency: 6000.0,
            flatness_threshold: -10.0,
            silence_threshold: -35.0,
            shortest_non_speech: 0.1,
            shortest_speech: 0.1,
            non_speech_label: "non-speech".into(),
            speech_label: "speech".into(),
        }
    }
}

impl SpeechActivitySettings {
    /// Those that matter for [`Flatness`], with standard values in place of the others.
    pub(crate) fn of_flatness(&self) -> Self {
        SpeechActivitySettings {
            time_step: self.time_step,
            long_term_window: self.long_term_window,
            short_term_window: self.short_term_window,
            min_frequency: self.min_frequency,
            max_frequency: self.max_frequency,
            ..Default::default()
        }
    }
}

/// Labelled intervals that cover the whole recording.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pauses {
    pub intervals: Vec<Interval>,
    /// dB between the loudest and the softest moment. `None` if the recording is shorter than the shortest silence.
    /// Praat warns if it is less than 10.
    pub loudness_range: Option<f64>,
}

/// What Praat's speech activity detection gives: three tiers.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechActivity {
    /// The answer: speech where both others find it. Praat's tier "union".
    pub both: Pauses,
    /// By loudness; `None` if that did not count.
    pub silences: Option<Vec<Interval>>,
    /// By the flatness of the spectrum. Praat's tier "VAD".
    pub activity: Vec<Interval>,
}

/// "To TextGrid (silences)" of a Sound or, without the band filter, of an Intensity.
pub fn silences(sound: &Sound, settings: &SilenceSettings) -> Result<Pauses> {
    from_intensity(&silence_intensity(sound, settings)?, settings)
}

/// What [`from_intensity`] needs. It does not depend on the threshold, the durations and the labels.
pub fn silence_intensity(sound: &Sound, settings: &SilenceSettings) -> Result<Intensity> {
    let how = IntensitySettings {
        floor: settings.pitch_floor,
        time_step: settings.time_step,
        subtract_mean: true,
    };
    if settings.band_filter {
        // First, because the filter takes long.
        intensity::plan(sound, &how)?;
        intensity::analyse(&pass_band(sound, 80.0, 8000.0, 80.0)?, &how)
    } else {
        intensity::analyse(sound, &how)
    }
}

/// `Sound_filter_passHannBand`.
fn pass_band(sound: &Sound, from: f64, to: f64, smooth: f64) -> Result<Sound> {
    let axis = sound.axis;
    let n = axis.nx.next_power_of_two();
    let step = 1.0 / (axis.dx * n as f64);
    let highest = 0.5 / axis.dx;
    let per_hz = PI / (2.0 * smooth);
    let factor = |f: f64| {
        if f < from - smooth || f > to + smooth {
            0.0
        } else if f < from + smooth {
            0.5 - 0.5 * cos(per_hz * (f - (from - smooth)))
        } else if f > to - smooth && to < highest {
            0.5 + 0.5 * cos(per_hz * (f - (to - smooth)))
        } else {
            1.0
        }
    };
    let filter = |samples: &Vec<f64>| {
        let mut filtered = long_fft::filter(samples, 0, n, |place, bin| {
            let factor = factor(place.div_ceil(2) as f64 * step);
            bin.iter_mut().for_each(|x| *x *= factor);
        })?;
        filtered.scale(1.0 / n as f64);
        let mut samples = long_fft::reserve(axis.nx)?;
        filtered.copy(0..filtered.len(), &mut samples);
        Ok(samples)
    };
    Ok(Sound {
        axis,
        channels: sound.channels.iter().map(filter).collect::<Result<_>>()?,
    })
}

/// `Intensity_to_TextGrid_detectSilences`.
pub fn from_intensity(intensity: &Intensity, settings: &SilenceSettings) -> Result<Pauses> {
    let durations = Durations {
        off: settings.shortest_silence,
        on: settings.shortest_sounding,
    };
    durations.check()?;
    if !(settings.threshold < 0.0 && settings.threshold.is_finite()) {
        return Err(Error::Setting(
            "The silence threshold is relative to the loudest moment, so it should be a negative number.".into(),
        ));
    }
    let axis = &intensity.axis;
    let labels = Labels {
        off: &settings.silent_label,
        on: &settings.sounding_label,
    };
    let all = |loudness_range| Pauses {
        intervals: vec![labels.interval(axis.xmin, axis.xmax, true)],
        loudness_range,
    };
    if settings.shortest_silence > axis.xmax - axis.xmin {
        return Ok(all(None));
    }
    let extrema = (intensity.maximum(0.0, 0.0), intensity.minimum(0.0, 0.0));
    let (Some(loudest), Some(softest)) = extrema else {
        return Ok(all(None));
    };
    let loudness_range = Some(loudest - softest);
    let threshold = loudest - settings.threshold.abs();
    if threshold < softest {
        return Ok(all(loudness_range));
    }
    let is_on = |i: usize| intensity.db[i] >= threshold;
    Ok(Pauses {
        intervals: labels.intervals(axis, is_on, &durations),
        loudness_range,
    })
}

/// Of silences or no speech (`off`), and of sound or speech (`on`).
struct Labels<'a> {
    off: &'a str,
    on: &'a str,
}

/// The shortest intervals.
struct Durations {
    off: f64,
    on: f64,
}

impl Durations {
    fn check(&self) -> Result<()> {
        if self.off > 0.0 && self.on > 0.0 {
            return Ok(());
        }
        Err(Error::Setting(
            "The shortest intervals should last longer than 0 s.".into(),
        ))
    }
}

impl Labels<'_> {
    fn interval(&self, start: f64, end: f64, is_on: bool) -> Interval {
        let text = if is_on { self.on } else { self.off };
        Interval {
            start,
            end,
            text: text.into(),
        }
    }

    /// A boundary at each frame in which it goes on or off, and then without the short intervals.
    fn intervals(
        &self,
        axis: &Sampled,
        is_on: impl Fn(usize) -> bool,
        shortest: &Durations,
    ) -> Vec<Interval> {
        let mut intervals = Vec::new();
        let mut start = axis.xmin;
        let mut now = axis.nx > 0 && is_on(0);
        for i in 1..axis.nx {
            if is_on(i) != now {
                let time = axis.x(i);
                intervals.push(self.interval(start, time, now));
                (start, now) = (time, !now);
            }
        }
        intervals.push(self.interval(start, axis.xmax, now));
        // In this order, as Praat: a short sound within a silence disappears before the silence would.
        drop_short(&mut intervals, self.on, shortest.on);
        join(&mut intervals, self.off);
        drop_short(&mut intervals, self.off, shortest.off);
        join(&mut intervals, self.on);
        intervals
    }
}

/// `IntervalTier_cutIntervals_minimumDuration`: the interval before one that is too short takes its place, or if it
/// is the first, the one after it.
fn drop_short(intervals: &mut Vec<Interval>, label: &str, shortest: f64) {
    let mut i = 0;
    while let (Some(this), true) = (intervals.get(i), intervals.len() > 1) {
        if this.text != label || this.end - this.start >= shortest {
            i += 1;
            continue;
        }
        let removed = intervals.remove(i);
        match i.checked_sub(1) {
            Some(before) => intervals[before].end = removed.end,
            None => intervals[0].start = removed.start,
        }
    }
}

/// `IntervalTier_combineIntervalsOnLabelMatch`.
fn join(intervals: &mut Vec<Interval>, label: &str) {
    intervals.dedup_by(|next, this| {
        let same = this.text == label && next.text == label;
        if same {
            this.end = next.end;
        }
        same
    });
}

/// "To TextGrid (speech activity, LTSF)".
pub fn speech_activity(sound: &Sound, settings: &SpeechActivitySettings) -> Result<SpeechActivity> {
    Flatness::new(sound, settings)?.activity(settings)
}

/// How flat the spectrum is over a longer time, as in Ma and Nishihara (2013), "Efficient voice activity detection
/// algorithm using long-term spectral flatness measure", and the intensity of the same spectrum. They do not depend on
/// the thresholds, the durations and the labels.
#[derive(Debug, Clone, PartialEq)]
pub struct Flatness {
    axis: Sampled,
    /// Sum over the bands of the logarithm of the geometric mean divided by the arithmetic mean.
    values: Vec<f64>,
    intensity: Intensity,
}

impl Flatness {
    pub fn new(sound: &Sound, settings: &SpeechActivitySettings) -> Result<Flatness> {
        let SpeechActivitySettings {
            long_term_window,
            short_term_window,
            min_frequency,
            max_frequency,
            ..
        } = *settings;
        let positive = [
            long_term_window,
            short_term_window,
            min_frequency,
            max_frequency,
        ];
        if !positive.iter().all(|x| *x > 0.0 && x.is_finite()) {
            return Err(Error::Setting(
                "The windows and frequencies should be greater than 0.".into(),
            ));
        }
        if min_frequency >= max_frequency {
            return Err(Error::Setting(
                "The minimum frequency should be lower than the maximum frequency.".into(),
            ));
        }
        let time_step = settings.time_step.filter(|&t| t > 0.0).unwrap_or(0.01);
        let max_frequency = max_frequency.min(0.5 / sound.axis.dx);
        let spectrogram = spectrogram::analyse(
            sound,
            &SpectrogramSettings {
                window_length: f64::max(0.02, 2.0 * time_step),
                max_frequency,
                time_step,
                frequency_step: 20.0,
                window_shape: WindowShape::Hanning,
            },
        )?;
        let axis = spectrogram.time;
        let bands = spectrogram.frequency;
        let first = (min_frequency / bands.dx).floor().max(1.0) as usize - 1;
        let last = ((max_frequency / bands.dx).floor() as usize).min(bands.nx);
        if first + 1 >= last {
            return Err(Error::Setting(
                "There should be at least two frequency bands between the minimum and the maximum frequency."
                    .into(),
            ));
        }

        let long = (long_term_window / axis.dx + 0.5).floor() as usize;
        let short = (short_term_window / axis.dx).floor() > 1.0;
        let half = 0.5 * short_term_window;
        let average = |band: &[f64], i: usize| {
            let t = axis.x(i);
            let track = Track {
                axis: &axis,
                value: |i: usize| band.get(i).copied(),
            };
            track.mean(t - half, t + half, true).unwrap_or(0.0)
        };
        // An average is a sum with weights, which are the same for all bands. They differ from frame to frame, because
        // rounding decides whether the frame at the edge of a window counts a little or not at all. That matters next
        // to digital silence, where any power changes the geometric mean.
        let reach = (half / axis.dx).ceil().min(axis.nx as f64) as usize + 1;
        let weights: Vec<(usize, Vec<f64>)> = (0..if short { axis.nx } else { 0 })
            .map(|i| {
                let first = i.saturating_sub(reach);
                let end = (i + reach + 1).min(axis.nx);
                let t = axis.x(i);
                let weight = |j: usize| {
                    let track = Track {
                        axis: &axis,
                        value: |i: usize| Some(if i == j { 1.0 } else { 0.0 }),
                    };
                    track.mean(t - half, t + half, true).unwrap_or(0.0)
                };
                (first, (first..end).map(weight).collect())
            })
            .collect();
        let averages = |row: &[f64]| -> Vec<f64> {
            let average = |(first, weights): &(usize, Vec<f64>)| {
                let terms = weights.iter().zip(&row[*first..]);
                terms.map(|(weight, x)| weight * x).sum()
            };
            weights.iter().map(average).collect()
        };
        let row = |band: usize| -> Vec<f64> {
            let row = spectrogram.power.iter().skip(band).step_by(bands.nx);
            row.copied().collect()
        };
        let averaged = |band: usize| {
            let mut row = row(band);
            if short && band == 0 {
                // Praat puts every average in the lowest band, so there the next ones are made of averages.
                for i in 0..row.len() {
                    row[i] = average(&row, i);
                }
            } else if short {
                row = averages(&row);
            }
            row
        };
        let parts = map_ranges(last - first, 8, |range| {
            let mut sums = vec![0.0; axis.nx];
            for band in range {
                add_flatness(&averaged(first + band), long, &mut sums);
            }
            Ok(sums)
        })?;
        let values = (0..axis.nx).map(|i| parts.iter().map(|p| p[i]).sum());
        let values = values.collect();
        Ok(Flatness {
            axis,
            values,
            intensity: intensity_of(&spectrogram),
        })
    }

    pub fn activity(&self, settings: &SpeechActivitySettings) -> Result<SpeechActivity> {
        let axis = &self.axis;
        let durations = Durations {
            off: settings.shortest_non_speech,
            on: settings.shortest_speech,
        };
        durations.check()?;
        if settings.flatness_threshold.is_nan() || settings.silence_threshold.is_nan() {
            return Err(Error::Setting("The thresholds should be numbers.".into()));
        }
        let labels = Labels {
            off: &settings.non_speech_label,
            on: &settings.speech_label,
        };
        let alone = |activity: Vec<Interval>| SpeechActivity {
            both: Pauses {
                intervals: activity.clone(),
                loudness_range: None,
            },
            silences: None,
            activity,
        };
        if durations.off > axis.xmax - axis.xmin {
            return Ok(alone(vec![labels.interval(axis.xmin, axis.xmax, true)]));
        }
        let is_on = |i: usize| self.values[i] < settings.flatness_threshold;
        let activity = labels.intervals(axis, is_on, &durations);
        if settings.silence_threshold <= -50.0 {
            return Ok(alone(activity));
        }
        let silences = from_intensity(
            &self.intensity,
            &SilenceSettings {
                threshold: settings.silence_threshold,
                shortest_silence: durations.off,
                shortest_sounding: durations.on,
                silent_label: labels.off.into(),
                sounding_label: labels.on.into(),
                ..Default::default()
            },
        )?;
        Ok(SpeechActivity {
            both: Pauses {
                intervals: both(&silences.intervals, &activity, labels.off),
                loudness_range: silences.loudness_range,
            },
            silences: Some(silences.intervals),
            activity,
        })
    }
}

/// `Spectrogram_getLongtermSpectralFlatness` for one band: adds the values of all frames, each over the `long` frames
/// that end with it.
fn add_flatness(power: &[f64], long: usize, sums: &mut [f64]) {
    let n = power.len();
    let long = long.clamp(1, n.max(1));
    // Sums over the frames, for all ends of the window at the same time. Frames without power do not count.
    let window = |value: &dyn Fn(f64) -> f64| {
        let mut values = vec![0.0; long - 1];
        values.extend(power.iter().map(|&p| if p > 0.0 { value(p) } else { 0.0 }));
        let mut sums = vec![0.0; n];
        for earlier in 0..long {
            for (sum, value) in sums.iter_mut().zip(&values[earlier..]) {
                *sum += value;
            }
        }
        sums
    };
    let (logarithms, powers, counts) = (window(&f64::log10), window(&|p| p), window(&|_| 1.0));
    for (i, sum) in sums.iter_mut().enumerate() {
        if counts[i] > 0.0 {
            *sum += logarithms[i] / counts[i] - (powers[i] / counts[i]).log10();
        }
    }
}

/// `Spectrogram_to_Intensity_silenceDetection`.
fn intensity_of(spectrogram: &Spectrogram) -> Intensity {
    let axis = spectrogram.time;
    let bands = spectrogram.frequency;
    // Bands are at most 20 Hz wide, so this never includes the lowest one, which Praat has overwritten by now.
    let first = (80.0 / bands.dx).floor().max(1.0) as usize - 1;
    let last = ((8000.0 / bands.dx).ceil() as usize).min(bands.nx);
    let power = |frame: usize| {
        let bands = &spectrogram.power[frame * bands.nx..][..bands.nx];
        let sum: f64 = bands.get(first..last).unwrap_or_default().iter().sum();
        sum / 4.0e-10
    };
    let power: Vec<f64> = (0..axis.nx).map(power).collect();
    let half_window = 3.2 * 0.01;
    let level = |i: usize| {
        let track = Track {
            axis: &axis,
            value: |i: usize| power.get(i).copied(),
        };
        let mean = track.mean(axis.x(i) - half_window, axis.x(i) + half_window, true);
        match mean {
            Some(mean) if mean >= 1.0e-30 => 10.0 * mean.log10(),
            _ => -300.0,
        }
    };
    Intensity {
        axis,
        db: (0..axis.nx).map(level).collect(),
    }
}

/// The silences, and between them what the flatness says.
fn both(silences: &[Interval], activity: &[Interval], off: &str) -> Vec<Interval> {
    const MARGIN: f64 = 0.02;
    let is_off = |text: &str| text.to_lowercase() == off.to_lowercase();
    let mut result = Vec::new();
    let mut start = silences.first().map_or(0.0, |i| i.start);
    let mut add = |end: f64, text: &str| {
        result.push(Interval {
            start,
            end,
            text: text.into(),
        });
        start = end;
    };
    for silence in silences {
        if is_off(&silence.text) {
            add(silence.end, off);
            continue;
        }
        for part in activity.iter().filter(|a| a.end > silence.start) {
            if part.end > silence.end - MARGIN {
                add(silence.end, &part.text);
                break;
            }
            add(part.end, &part.text);
        }
    }
    join(&mut result, off);
    result
}
