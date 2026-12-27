//! A recording with the analyses made of it. Each is made once, of the whole recording, when it
//! is first needed; everything drawn or measured comes from that one result.
use crate::{
    cepstrum::{self, CppsSettings},
    formant::{self, Formant, FormantSettings},
    harmonicity::{self, Harmonicity, HarmonicitySettings},
    intensity::{self, Averaging, Intensity, IntensitySettings},
    manipulation,
    parallel::map_ranges,
    pitch::{self, Pitch, PitchMethod, PitchSettings, PitchUnit},
    pulses::{self, Pulses},
    spectrogram::SpectrogramSettings,
    tier::Tier,
    track::Track,
    voice::{self, Voice, VoiceReport, VoiceSettings},
    Error, Result, Sound,
};
use serde::{Deserialize, Serialize};
use std::rc::Rc;

mod tasks;
pub use tasks::{compute, Kind, Request, Task};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings<P = PitchSettings> {
    pub pitch: P,
    pub formant: FormantSettings,
    pub intensity: IntensitySettings,
    pub harmonicity: HarmonicitySettings,
    pub spectrogram: SpectrogramSettings,
    pub cpps: CppsSettings,
    pub voice: VoiceSettings,
}

impl<P> Settings<P> {
    fn standard(pitch: P) -> Self {
        Settings {
            pitch,
            formant: Default::default(),
            intensity: Default::default(),
            harmonicity: Default::default(),
            spectrogram: Default::default(),
            cpps: Default::default(),
            voice: Default::default(),
        }
    }
}

/// Standard settings with the pitch method that Praat 7 recommends for intonation.
impl Default for Settings {
    fn default() -> Self {
        Settings::standard(PitchSettings::standard(PitchMethod::FilteredAc))
    }
}

/// Standard settings of every pitch method.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PitchDefaults {
    pub filtered_ac: PitchSettings,
    pub raw_ac: PitchSettings,
    pub filtered_cc: PitchSettings,
    pub raw_cc: PitchSettings,
}

impl Default for Settings<PitchDefaults> {
    fn default() -> Self {
        Settings::standard(PitchDefaults {
            filtered_ac: PitchSettings::standard(PitchMethod::FilteredAc),
            raw_ac: PitchSettings::standard(PitchMethod::RawAc),
            filtered_cc: PitchSettings::standard(PitchMethod::FilteredCc),
            raw_cc: PitchSettings::standard(PitchMethod::RawCc),
        })
    }
}

/// Results for the last few settings, the most recent one last.
struct Cache<S, T, const REMEMBERED: usize = 4>(Vec<(S, Rc<T>)>);

pub const CPPS_REMEMBERED: usize = 100;

impl<S: PartialEq + Copy, T, const REMEMBERED: usize> Cache<S, T, REMEMBERED> {
    fn knows(&self, settings: &S) -> bool {
        self.0.iter().any(|(s, _)| s == settings)
    }

    fn get(&mut self, settings: &S, compute: impl FnOnce() -> Result<T>) -> Result<Rc<T>> {
        let found = self.0.iter().position(|(s, _)| s == settings);
        let entry = match found {
            Some(i) => self.0.remove(i),
            None => (*settings, Rc::new(compute()?)),
        };
        if self.0.len() >= REMEMBERED {
            self.0.remove(0);
        }
        let result = Rc::clone(&entry.1);
        self.0.push(entry);
        Ok(result)
    }
}

fn part(sound: &Sound, from: f64, to: f64) -> Result<Sound> {
    let part = sound.part(from, to);
    part.ok_or_else(|| Error::Analysis("There are no samples in this range.".into()))
}

/// Raw autocorrelation, as in Praat's Manipulation: settings for another method give way to the standard ones.
fn for_manipulation(settings: &PitchSettings) -> PitchSettings {
    match settings.method {
        PitchMethod::RawAc => *settings,
        _ => PitchSettings::standard(PitchMethod::RawAc),
    }
}

fn untracked(settings: &FormantSettings) -> FormantSettings {
    FormantSettings {
        tracking: None,
        ..*settings
    }
}

pub struct Analyses {
    sound: Rc<Sound>,
    pitch: Cache<PitchSettings, Pitch>,
    voice: Cache<VoiceSettings, Voice>,
    /// Of ranges.
    reports: Cache<(VoiceSettings, f64, f64), VoiceReport>,
    manipulation: Cache<PitchSettings, (Pitch, Pulses)>,
    formants: Cache<FormantSettings, Formant>,
    intensity: Cache<IntensitySettings, Intensity>,
    harmonicity: Cache<HarmonicitySettings, Harmonicity>,
    /// Single numbers for ranges, so that clearing a selection shows the whole recording's at once.
    cpps: Cache<(CppsSettings, f64, f64), f64, CPPS_REMEMBERED>,
}

impl Analyses {
    pub fn new(sound: Sound) -> Self {
        Analyses {
            sound: Rc::new(sound),
            pitch: Cache(Vec::new()),
            voice: Cache(Vec::new()),
            reports: Cache(Vec::new()),
            manipulation: Cache(Vec::new()),
            formants: Cache(Vec::new()),
            intensity: Cache(Vec::new()),
            harmonicity: Cache(Vec::new()),
            cpps: Cache(Vec::new()),
        }
    }

    pub fn sound(&self) -> &Sound {
        &self.sound
    }

    pub fn pitch(&mut self, settings: &PitchSettings) -> Result<Rc<Pitch>> {
        self.pitch
            .get(settings, || pitch::analyse(&self.sound, settings))
    }

    /// Tracking is quick, so with other settings for it, the analysis itself is not made again.
    pub fn formants(&mut self, settings: &FormantSettings) -> Result<Rc<Formant>> {
        let untracked = untracked(settings);
        let formants = self
            .formants
            .get(&untracked, || formant::analyse(&self.sound, &untracked))?;
        match &settings.tracking {
            Some(tracking) => self.formants.get(settings, || formants.track(tracking)),
            None => Ok(formants),
        }
    }

    pub fn intensity(&mut self, settings: &IntensitySettings) -> Result<Rc<Intensity>> {
        self.intensity
            .get(settings, || intensity::analyse(&self.sound, settings))
    }

    pub fn harmonicity(&mut self, settings: &HarmonicitySettings) -> Result<Rc<Harmonicity>> {
        self.harmonicity
            .get(settings, || harmonicity::analyse(&self.sound, settings))
    }

    /// Smoothed cepstral peak prominence of part of the recording.
    pub fn cpps(&mut self, settings: &CppsSettings, from: f64, to: f64) -> Result<f64> {
        let result = self.cpps.get(&(*settings, from, to), || {
            cepstrum::cpps(&part(&self.sound, from, to)?, settings)
        })?;
        Ok(*result)
    }

    /// Has the CPPS of many ranges computed at the same time, for the next `measure` or `cpps` of
    /// each. At most `CPPS_REMEMBERED` ranges are worth asking for at once.
    pub fn prepare_cpps(&mut self, settings: &CppsSettings, ranges: &[(f64, f64)]) {
        let sound: &Sound = &self.sound;
        let results = map_ranges(ranges.len(), 1, |r| {
            Ok(ranges.get(r.start).and_then(|&(from, to)| {
                let part = sound.part(from, to)?;
                Some(((*settings, from, to), cepstrum::cpps(&part, settings).ok()?))
            }))
        });
        for (key, value) in results.into_iter().flatten().flatten() {
            // Remembering a number cannot fail.
            let _ = self.cpps.get(&key, || Ok(value));
        }
    }

    /// The voice report of part of the recording.
    pub fn voice(&mut self, settings: &VoiceSettings, from: f64, to: f64) -> Result<VoiceReport> {
        if from.is_nan() || to.is_nan() || from >= to {
            // The report would take this to mean the whole recording.
            return Err(Error::Analysis(
                "There is no voice in an empty range.".into(),
            ));
        }
        let voice = self
            .voice
            .get(settings, || voice::analyse(&self.sound, settings))?;
        let report = self.reports.get(&(*settings, from, to), || {
            Ok(voice.report(&self.sound, from, to))
        })?;
        Ok(VoiceReport::clone(&report))
    }

    /// The pitch and pulses for changing a recording: of the sound that is resynthesised.
    fn manipulation(&mut self, settings: &PitchSettings) -> Result<Rc<(Pitch, Pulses)>> {
        let settings = for_manipulation(settings);
        self.manipulation.get(&settings, || {
            let source = manipulation::source(&self.sound);
            let pitch = pitch::analyse(&source, &settings)?;
            let pulses = pulses::from_sound_and_pitch(&source, &pitch);
            Ok((pitch, pulses))
        })
    }

    /// The melody to edit, see `resynthesise`.
    pub fn pitch_tier(&mut self, settings: &PitchSettings) -> Result<Tier> {
        Ok(manipulation::pitch_tier(&self.manipulation(settings)?.0))
    }

    /// A new sound with this melody and timing. An empty duration tier leaves the timing as it is.
    pub fn resynthesise(
        &mut self,
        settings: &PitchSettings,
        pitch: &Tier,
        duration: &Tier,
    ) -> Result<Sound> {
        let analysis = self.manipulation(settings)?;
        manipulation::resynthesise(&self.sound, &analysis.1, pitch, duration)
    }

    /// Everything between two times, or at one time if they are equal, from the analyses of the
    /// whole recording. The times are clipped to the recording.
    pub fn measure(&mut self, settings: &Settings, from: f64, to: f64) -> Measurements {
        self.measure_what(settings, from, to, false)
    }

    /// As `measure`, without what takes long and was not analysed before; that is listed in `pending`.
    pub fn measure_quickly(&mut self, settings: &Settings, from: f64, to: f64) -> Measurements {
        self.measure_what(settings, from, to, true)
    }

    fn measure_what(
        &mut self,
        settings: &Settings,
        from: f64,
        to: f64,
        quickly: bool,
    ) -> Measurements {
        let clip = |t: f64| t.max(self.sound.axis.xmin).min(self.sound.axis.xmax);
        let (from, to) = (clip(from.min(to)), clip(from.max(to)));
        let span = Span { from, to };
        let mut problems = Problems::default();
        let note = |problem: &mut Option<String>, e: Error| *problem = Some(e.to_string());

        let pitch = match self.pitch(&settings.pitch) {
            Ok(pitch) => PitchMeasurements::new(&pitch, span),
            Err(e) => {
                note(&mut problems.pitch, e);
                PitchMeasurements::default()
            }
        };
        let formants = match self.formants(&settings.formant) {
            Ok(formant) => std::array::from_fn(|i| FormantMeasurement::new(&formant, i + 1, span)),
            Err(e) => {
                note(&mut problems.formants, e);
                Default::default()
            }
        };
        let intensity = match self.intensity(&settings.intensity) {
            Ok(intensity) => IntensityMeasurement::new(&intensity, span),
            Err(e) => {
                note(&mut problems.intensity, e);
                IntensityMeasurement::default()
            }
        };
        let mut pending = Vec::new();
        let harmonicity = if quickly && !self.harmonicity.knows(&settings.harmonicity) {
            pending.push(Quantity::Harmonicity);
            None
        } else {
            match self.harmonicity(&settings.harmonicity) {
                Ok(h) if span.is_cursor() => {
                    let track = Track {
                        axis: &h.axis,
                        value: |i: usize| h.db[i],
                    };
                    track.value_at(from, true)
                }
                Ok(h) => h.mean(from, to),
                Err(e) => {
                    note(&mut problems.harmonicity, e);
                    None
                }
            }
        };
        let (mut voice, mut cpps) = (None, None);
        if !span.is_cursor() {
            if quickly && !self.voice.knows(&settings.voice) {
                pending.push(Quantity::Voice);
            } else {
                match self.voice(&settings.voice, from, to) {
                    Ok(report) => voice = Some(report),
                    Err(e) => note(&mut problems.voice, e),
                }
            }
            if quickly && !self.cpps.knows(&(settings.cpps, from, to)) {
                pending.push(Quantity::Cpps);
            } else {
                match self.cpps(&settings.cpps, from, to) {
                    Ok(value) => cpps = Some(value),
                    Err(e) => note(&mut problems.cpps, e),
                }
            }
        }
        Measurements {
            from,
            to,
            pitch,
            formants,
            intensity,
            harmonicity,
            voice,
            cpps,
            problems,
            pending,
        }
    }
}

#[derive(Clone, Copy)]
struct Span {
    from: f64,
    to: f64,
}

impl Span {
    fn is_cursor(self) -> bool {
        self.from == self.to
    }
}

/// Fractions are 0..1. At a cursor, means are the values at that time, and the rest is undefined.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Measurements {
    pub from: f64,
    pub to: f64,
    pub pitch: PitchMeasurements,
    /// F1 to F5.
    pub formants: [FormantMeasurement; 5],
    pub intensity: IntensityMeasurement,
    pub harmonicity: Option<f64>,
    pub voice: Option<VoiceReport>,
    pub cpps: Option<f64>,
    pub problems: Problems,
    /// Not measured yet; see [`Analyses::measure_quickly`].
    pub pending: Vec<Quantity>,
}

/// The quantities that take long.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Quantity {
    Harmonicity,
    Voice,
    Cpps,
}

/// Why an analysis is missing.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Problems {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formants: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intensity: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub harmonicity: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpps: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct PitchMeasurements {
    pub hertz: PitchStatistics,
    pub mel: PitchStatistics,
    pub semitones: PitchStatistics,
    pub erb: PitchStatistics,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PitchStatistics {
    pub mean: Option<f64>,
    pub median: Option<f64>,
    pub standard_deviation: Option<f64>,
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
}

impl PitchMeasurements {
    fn new(pitch: &Pitch, span: Span) -> Self {
        let Span { from, to } = span;
        let statistics = |unit| {
            if span.is_cursor() {
                return PitchStatistics {
                    mean: pitch.value_at_time(from, unit, true),
                    ..Default::default()
                };
            }
            PitchStatistics {
                mean: pitch.mean(from, to, unit),
                median: pitch.quantile(from, to, 0.5, unit),
                standard_deviation: pitch.standard_deviation(from, to, unit),
                minimum: pitch.minimum(from, to, unit),
                maximum: pitch.maximum(from, to, unit),
            }
        };
        PitchMeasurements {
            hertz: statistics(PitchUnit::Hertz),
            mel: statistics(PitchUnit::Mel),
            semitones: statistics(PitchUnit::Semitones),
            erb: statistics(PitchUnit::Erb),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormantMeasurement {
    pub frequency: Option<f64>,
    /// Median over a range: Praat has a query for quantiles of the bandwidth, not for its mean.
    pub bandwidth: Option<f64>,
    pub median: Option<f64>,
    pub standard_deviation: Option<f64>,
}

impl FormantMeasurement {
    fn new(formant: &Formant, n: usize, span: Span) -> Self {
        let Span { from, to } = span;
        if span.is_cursor() {
            return FormantMeasurement {
                frequency: formant.value_at_time(n, from),
                bandwidth: formant.bandwidth_at_time(n, from),
                ..Default::default()
            };
        }
        let bandwidth = Track {
            axis: &formant.axis,
            value: |i: usize| formant.frames[i].formants.get(n - 1).map(|f| f.bandwidth),
        };
        FormantMeasurement {
            frequency: formant.mean(n, from, to),
            bandwidth: bandwidth.quantile(from, to, 0.5),
            median: formant.quantile(n, from, to, 0.5),
            standard_deviation: formant.standard_deviation(n, from, to),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct IntensityMeasurement {
    pub mean: Option<f64>,
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
}

impl IntensityMeasurement {
    fn new(intensity: &Intensity, span: Span) -> Self {
        let Span { from, to } = span;
        if span.is_cursor() {
            return IntensityMeasurement {
                mean: intensity.value_at_time(from),
                ..Default::default()
            };
        }
        IntensityMeasurement {
            mean: intensity.mean(from, to, Averaging::Energy),
            minimum: intensity.minimum(from, to),
            maximum: intensity.maximum(from, to),
        }
    }
}
