//! A recording with the analyses made of it. Each is made once, of the whole recording, when it
//! is first needed; everything drawn or measured comes from that one result.
use crate::{
    auditory::{self, AuditorySettings, AuditorySpectrogram, Mfcc, MfccSettings},
    cepstrum::{self, CppsSettings},
    formant::{
        self, AudapterSettings, AutomaticCeiling, Formant, FormantPoint, FormantSettings, Past,
        Resonances, TrackFit, SAFETY_MARGIN,
    },
    formant_path::{self, CandidateStress, Candidates, Corrected, FormantPath},
    gne::GneSettings,
    harmonicity::{self, Harmonicity, HarmonicitySettings},
    intensity::{self, Averaging, Intensity, IntensitySettings},
    lpc::{self, Lpc, LpcSettings, SliceSettings, VocalTract, TRACT_LENGTH},
    ltas::VoicedLtasSettings,
    manipulation,
    parallel::map_ranges,
    pauses::{self, Flatness, Pauses, SilenceSettings, SpeechActivity, SpeechActivitySettings},
    pitch::{self, Origin, Pitch, PitchEdits, PitchMethod, PitchSettings, PitchUnit, Slopes},
    pulses::{self, PulseEdits, Pulses},
    spectrogram::SpectrogramSettings,
    spectrum::{Ltas, Spectrum},
    tier::Tier,
    track::Track,
    voice::{self, Voice, VoiceReport, VoiceSettings},
    Error, Result, Sound,
};
use serde::{Deserialize, Serialize};
use std::rc::Rc;

mod more;
mod tasks;
pub use more::{MoreMeasurements, MoreQuantity, MoreSettings, SpectrumBands};
pub use tasks::{compute, Kind, Request, Task};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

/// A person's corrections, which are not settings but belong to one document. `None` = the analysis as it is.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Edits {
    pub pitch_edits: Option<PitchEdits>,
    pub pulse_edits: Option<PulseEdits>,
}

/// A contour with a person's edits.
pub struct EditedPitch {
    pub pitch: Rc<Pitch>,
    /// Of each frame.
    pub origins: Vec<Origin>,
}

/// What `resynthesise` changes.
struct Melody {
    pitch: Rc<Pitch>,
    /// Of `manipulation::source`.
    pulses: Pulses,
}

/// Results for the last few settings, the most recent one last.
struct Cache<S, T, const REMEMBERED: usize = 4>(Vec<(S, Rc<T>)>);

pub const CPPS_REMEMBERED: usize = 100;

impl<S: PartialEq + Clone, T, const REMEMBERED: usize> Cache<S, T, REMEMBERED> {
    fn knows(&self, settings: &S) -> bool {
        self.0.iter().any(|(s, _)| s == settings)
    }

    fn get(&mut self, settings: &S, compute: impl FnOnce() -> Result<T>) -> Result<Rc<T>> {
        let found = self.0.iter().position(|(s, _)| s == settings);
        let entry = match found {
            Some(i) => self.0.remove(i),
            None => (settings.clone(), Rc::new(compute()?)),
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
        audapter: None,
        ..settings.clone()
    }
}

/// What decides the formants with each of the ceilings.
fn ceiling_settings(settings: &FormantSettings) -> FormantSettings {
    let mut settings = path_settings(settings);
    let mut automatic = settings.automatic_ceiling.unwrap_or_default();
    automatic.finder = None;
    settings.automatic_ceiling = Some(automatic);
    settings
}

/// What decides the path through the ceilings before a person changes it.
fn path_settings(settings: &FormantSettings) -> FormantSettings {
    let mut settings = untracked(settings);
    if let Some(automatic) = &mut settings.automatic_ceiling {
        automatic.choices = Vec::new();
        automatic.fit = TrackFit::default();
    }
    settings
}

/// The formants with each of several ceilings.
struct Ceilings {
    ceilings: Vec<f64>,
    formants: Rc<[Formant]>,
}

impl Ceilings {
    fn candidates(&self) -> Result<Candidates<'_>> {
        Candidates::new(&self.ceilings, &self.formants)
    }
}

/// How well each ceiling fits a range.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CeilingStresses {
    pub ceilings: Vec<f64>,
    /// The misfit of smooth curves through the formants; `None` where there are too few.
    pub stresses: Vec<Option<f64>>,
    /// Index of the lowest stress.
    pub best: Option<usize>,
    /// Index of the ceiling in the middle of the range.
    pub current: usize,
}

/// One frame of a linear prediction.
pub struct TractAt {
    pub time: f64,
    pub spectrum: Spectrum,
    pub formants: Vec<FormantPoint>,
    pub tract: VocalTract,
}

pub struct Analyses {
    sound: Rc<Sound>,
    pitch: Cache<PitchSettings, Pitch>,
    /// Few, because each holds all candidates.
    edited_pitch: Cache<(PitchSettings, PitchEdits), EditedPitch, 2>,
    voice: Cache<VoiceSettings, Voice>,
    edited_pulses: Cache<(VoiceSettings, PulseEdits), Pulses, 2>,
    /// Of ranges.
    reports: Cache<(VoiceSettings, PulseEdits, f64, f64), VoiceReport>,
    /// Without edits, from the settings of `for_manipulation`.
    manipulation: Cache<(PitchSettings, Option<PitchEdits>), Melody>,
    /// Many, because corrected ones are made of analyses with several ceilings.
    formants: Cache<FormantSettings, Formant, 16>,
    /// With the ceiling, which says who speaks.
    audapter: Cache<(AudapterSettings, f64), Formant>,
    /// The same with the standard `past`, which comes after them.
    resonances: Cache<(AudapterSettings, f64), Resonances, 2>,
    /// By `ceiling_settings`.
    ceilings: Cache<FormantSettings, Ceilings, 2>,
    /// By `path_settings`.
    paths: Cache<FormantSettings, FormantPath, 2>,
    intensity: Cache<IntensitySettings, Intensity>,
    harmonicity: Cache<HarmonicitySettings, Harmonicity>,
    lpc: Cache<LpcSettings, Lpc, 2>,
    /// Single numbers for ranges, so that clearing a selection shows the whole recording's at once.
    cpps: Cache<(CppsSettings, f64, f64), f64, CPPS_REMEMBERED>,
    gne: Cache<(GneSettings, f64, f64), f64, CPPS_REMEMBERED>,
    voiced_ltas: Cache<(VoicedLtasSettings, f64, f64), Ltas>,
    /// By the settings that do not come after it, so that others give a result at once.
    silence_intensity: Cache<SilenceSettings, Intensity, 2>,
    flatness: Cache<SpeechActivitySettings, Flatness, 2>,
    auditory: Cache<AuditorySettings, AuditorySpectrogram, 2>,
    mfcc: Cache<MfccSettings, Mfcc, 2>,
}

impl Analyses {
    pub fn new(sound: Sound) -> Self {
        Analyses {
            sound: Rc::new(sound),
            pitch: Cache(Vec::new()),
            edited_pitch: Cache(Vec::new()),
            voice: Cache(Vec::new()),
            edited_pulses: Cache(Vec::new()),
            reports: Cache(Vec::new()),
            manipulation: Cache(Vec::new()),
            formants: Cache(Vec::new()),
            audapter: Cache(Vec::new()),
            resonances: Cache(Vec::new()),
            ceilings: Cache(Vec::new()),
            paths: Cache(Vec::new()),
            intensity: Cache(Vec::new()),
            harmonicity: Cache(Vec::new()),
            lpc: Cache(Vec::new()),
            cpps: Cache(Vec::new()),
            gne: Cache(Vec::new()),
            voiced_ltas: Cache(Vec::new()),
            silence_intensity: Cache(Vec::new()),
            flatness: Cache(Vec::new()),
            auditory: Cache(Vec::new()),
            mfcc: Cache(Vec::new()),
        }
    }

    pub fn sound(&self) -> &Sound {
        &self.sound
    }

    pub fn shared_sound(&self) -> Rc<Sound> {
        Rc::clone(&self.sound)
    }

    pub fn into_sound(self) -> Sound {
        Rc::unwrap_or_clone(self.sound)
    }

    pub fn pitch(&mut self, settings: &PitchSettings) -> Result<Rc<Pitch>> {
        self.pitch
            .get(settings, || pitch::analyse(&self.sound, settings))
    }

    /// The contour with a person's edits. An error if they belong to another analysis.
    pub fn edited_pitch(
        &mut self,
        settings: &PitchSettings,
        edits: &PitchEdits,
    ) -> Result<Rc<EditedPitch>> {
        let measured = self.pitch(settings)?;
        self.edited_pitch.get(&(*settings, edits.clone()), || {
            if *edits == PitchEdits::default() {
                return Ok(EditedPitch {
                    origins: vec![Origin::Measured; measured.axis.nx],
                    pitch: measured,
                });
            }
            let (pitch, origins) = measured.edited(edits)?;
            Ok(EditedPitch {
                pitch: Rc::new(pitch),
                origins,
            })
        })
    }

    fn pitch_with(
        &mut self,
        settings: &PitchSettings,
        edits: Option<&PitchEdits>,
    ) -> Result<Rc<Pitch>> {
        match edits {
            Some(edits) => Ok(Rc::clone(&self.edited_pitch(settings, edits)?.pitch)),
            None => self.pitch(settings),
        }
    }

    /// Tracking is quick, so with other settings for it, the analysis itself is not made again.
    pub fn formants(&mut self, settings: &FormantSettings) -> Result<Rc<Formant>> {
        if let Some(own) = settings.audapter {
            let key = (own, settings.ceiling);
            let measured = AudapterSettings {
                past: Past::Average,
                ..own
            };
            let resonances = self.resonances.get(&(measured, settings.ceiling), || {
                Resonances::new(&self.sound, &own, settings.ceiling)
            })?;
            return self
                .audapter
                .get(&key, || Ok(resonances.formants(own.past)));
        }
        let untracked = untracked(settings);
        let formants = match &settings.automatic_ceiling {
            Some(AutomaticCeiling { finder: None, .. }) if !self.formants.knows(&untracked) => {
                let corrected = Corrected::new(&self.sound, &untracked)?;
                let analyses = corrected.analyses.iter().map(|s| self.formants(s));
                let analyses = analyses.collect::<Result<Vec<_>>>()?;
                self.formants
                    .get(&untracked, || Ok(corrected.formant(&analyses)))?
            }
            Some(automatic) if !self.formants.knows(&untracked) => {
                let path = self.path(settings)?;
                let chosen = path.path(&automatic.choices)?;
                self.formants
                    .get(&untracked, || Ok(path.formant(&chosen)))?
            }
            _ => self
                .formants
                .get(&untracked, || formant::analyse(&self.sound, &untracked))?,
        };
        match &settings.tracking {
            Some(tracking) => self.formants.get(settings, || formants.track(tracking)),
            None => Ok(formants),
        }
    }

    /// The formants with each ceiling, which do not depend on the path finder and on choices.
    fn ceilings(&mut self, settings: &FormantSettings) -> Result<Rc<Ceilings>> {
        let settings = ceiling_settings(settings);
        self.ceilings.get(&settings, || {
            let ceilings = formant_path::ceilings(&self.sound, &settings)?;
            Ok(Ceilings {
                formants: formant_path::candidates(&self.sound, &settings, &ceilings)?.into(),
                ceilings,
            })
        })
    }

    /// The path through the ceilings before a person changes it.
    fn path(&mut self, settings: &FormantSettings) -> Result<Rc<FormantPath>> {
        let settings = path_settings(settings);
        if !self.paths.knows(&settings) {
            let Ceilings { ceilings, formants } = &*self.ceilings(&settings)?;
            let automatic = settings.automatic_ceiling.as_ref();
            let finder = automatic.and_then(|a| a.finder.as_ref());
            let path = FormantPath::new(ceilings.clone(), Rc::clone(formants), finder)?;
            return self.paths.get(&settings, || Ok(path));
        }
        // Without an analysis, because it is known.
        self.paths.get(&settings, || {
            Err(Error::Analysis("There is no path.".into()))
        })
    }

    /// The ceiling in each frame of `formants`; `None` if it is fixed.
    pub fn ceiling_in_frames(&mut self, settings: &FormantSettings) -> Result<Option<Vec<f64>>> {
        let Some(automatic) = &settings.automatic_ceiling else {
            return Ok(None);
        };
        if settings.audapter.is_some() {
            return Ok(None);
        }
        if automatic.finder.is_none() {
            let axis = self.formants(settings)?.axis;
            return formant_path::ceilings_chosen(&self.sound, settings, &axis).map(Some);
        }
        let path = self.path(settings)?;
        let chosen = path.path(&automatic.choices)?;
        let ceilings = path.ceilings();
        Ok(Some(chosen.iter().map(|&i| ceilings[i]).collect()))
    }

    /// How well each ceiling fits a range; `from >= to` means the whole recording. With a fixed ceiling, that is
    /// the middle one of the standard ones around it.
    pub fn ceiling_stresses(
        &mut self,
        settings: &FormantSettings,
        from: f64,
        to: f64,
    ) -> Result<CeilingStresses> {
        let standard = Default::default();
        let automatic = settings.automatic_ceiling.as_ref().unwrap_or(&standard);
        let path = self.path_or_standard(settings)?;
        let stresses = path.stresses(from, to, &automatic.fit)?;
        let axis = path.candidates()[0].axis;
        let (from, to) = if from < to {
            (from.max(axis.xmin), to.min(axis.xmax))
        } else {
            (axis.xmin, axis.xmax)
        };
        let middle = axis.nearest_index(0.5 * (from + to)).max(0) as usize;
        let chosen = path.path(&automatic.choices)?;
        Ok(CeilingStresses {
            ceilings: path.ceilings().to_vec(),
            best: FormantPath::best(&stresses),
            stresses: stresses.into_iter().map(|s| s.stress).collect(),
            current: chosen.get(middle).or(chosen.last()).copied().unwrap_or(0),
        })
    }

    fn path_or_standard(&mut self, settings: &FormantSettings) -> Result<Rc<FormantPath>> {
        match settings.automatic_ceiling {
            Some(_) => self.path(settings),
            None => self.path(&ceiling_settings(settings)),
        }
    }

    /// As `ceiling_stresses`, with more about each ceiling.
    pub fn ceiling_fits(
        &mut self,
        settings: &FormantSettings,
        from: f64,
        to: f64,
    ) -> Result<Vec<CandidateStress>> {
        let standard = Default::default();
        let automatic = settings.automatic_ceiling.as_ref().unwrap_or(&standard);
        let path = self.path_or_standard(settings)?;
        path.stresses(from, to, &automatic.fit)
    }

    pub fn intensity(&mut self, settings: &IntensitySettings) -> Result<Rc<Intensity>> {
        self.intensity
            .get(settings, || intensity::analyse(&self.sound, settings))
    }

    pub fn harmonicity(&mut self, settings: &HarmonicitySettings) -> Result<Rc<Harmonicity>> {
        self.harmonicity
            .get(settings, || harmonicity::analyse(&self.sound, settings))
    }

    /// With other thresholds, durations or labels than the last time, this takes next to no time.
    pub fn silences(&mut self, settings: &SilenceSettings) -> Result<Pauses> {
        let intensity = self.silence_intensity.get(&settings.of_intensity(), || {
            pauses::silence_intensity(&self.sound, settings)
        })?;
        pauses::from_intensity(&intensity, settings)
    }

    /// As `silences`.
    pub fn speech_activity(&mut self, settings: &SpeechActivitySettings) -> Result<SpeechActivity> {
        let flatness = self.flatness.get(&settings.of_flatness(), || {
            Flatness::new(&self.sound, settings)
        })?;
        flatness.activity(settings)
    }

    pub fn auditory(&mut self, settings: &AuditorySettings) -> Result<Rc<AuditorySpectrogram>> {
        self.auditory
            .get(settings, || auditory::analyse(&self.sound, settings))
    }

    pub fn mfcc(&mut self, settings: &MfccSettings) -> Result<Rc<Mfcc>> {
        self.mfcc
            .get(settings, || auditory::mfcc(&self.sound, settings))
    }

    pub fn lpc(&mut self, settings: &LpcSettings) -> Result<Rc<Lpc>> {
        self.lpc
            .get(settings, || lpc::analyse(&self.sound, settings))
    }

    /// The recording without its formants, at the sample rate of the linear prediction.
    pub fn voice_source(&mut self, settings: &LpcSettings) -> Result<Sound> {
        let resampled = lpc::resampled(&self.sound, settings)?;
        self.lpc(settings)?.filter_inverse(&resampled)
    }

    /// What the linear prediction says about the frame nearest to `time`.
    pub fn vocal_tract(&mut self, settings: &LpcSettings, time: f64) -> Result<TractAt> {
        let lpc = self.lpc(settings)?;
        let spectrum = lpc.spectrum_at(time, &SliceSettings::default())?;
        let frame = lpc.axis.nearest_index(time).max(0) as usize;
        Ok(TractAt {
            time: lpc.axis.x(frame.min(lpc.axis.nx.saturating_sub(1))),
            formants: lpc.formants_at(time, SAFETY_MARGIN)?.formants,
            tract: lpc.vocal_tract(time, TRACT_LENGTH)?,
            spectrum,
        })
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

    /// The analysis behind the voice report, of the whole recording.
    pub fn voice_analysis(&mut self, settings: &VoiceSettings) -> Result<Rc<Voice>> {
        self.voice
            .get(settings, || voice::analyse(&self.sound, settings))
    }

    /// The voice report of part of the recording.
    pub fn voice(&mut self, settings: &VoiceSettings, from: f64, to: f64) -> Result<VoiceReport> {
        self.voice_with(settings, &PulseEdits::default(), from, to)
    }

    /// The same with the pulses that a person corrected. The pitch in it is the measured one, as in Praat.
    pub fn voice_with(
        &mut self,
        settings: &VoiceSettings,
        edits: &PulseEdits,
        from: f64,
        to: f64,
    ) -> Result<VoiceReport> {
        if from.is_nan() || to.is_nan() || from >= to {
            // The report would take this to mean the whole recording.
            return Err(Error::Analysis(
                "There is no voice in an empty range.".into(),
            ));
        }
        let voice = self.voice_analysis(settings)?;
        let pulses = self
            .edited_pulses
            .get(&(*settings, edits.clone()), || voice.pulses().edited(edits))?;
        let report = self
            .reports
            .get(&(*settings, edits.clone(), from, to), || {
                Ok(voice.report_with(&self.sound, &pulses, from, to))
            })?;
        Ok(VoiceReport::clone(&report))
    }

    /// The pitch and pulses for changing a recording: of the sound that is resynthesised. With edits, those of the edited
    /// contour, as Praat's "To Manipulation" from a Sound and a Pitch.
    fn manipulation(
        &mut self,
        settings: &PitchSettings,
        edits: Option<&PitchEdits>,
    ) -> Result<Rc<Melody>> {
        let given = match edits {
            Some(edits) => Some(self.pitch_with(settings, Some(edits))?),
            None => None,
        };
        let settings = match edits {
            Some(_) => *settings,
            None => for_manipulation(settings),
        };
        self.manipulation.get(&(settings, edits.cloned()), || {
            let source = manipulation::source(&self.sound);
            let pitch = match given {
                Some(pitch) => pitch,
                None => Rc::new(pitch::analyse(&source, &settings)?),
            };
            Ok(Melody {
                pulses: pulses::from_sound_and_pitch(&source, &pitch),
                pitch,
            })
        })
    }

    /// The melody to edit, see `resynthesise`.
    pub fn pitch_tier(
        &mut self,
        settings: &PitchSettings,
        edits: Option<&PitchEdits>,
    ) -> Result<Tier> {
        // Without the pulses, which take longer.
        match edits {
            Some(_) => Ok(manipulation::pitch_tier(
                &*self.pitch_with(settings, edits)?,
            )),
            None => Ok(manipulation::pitch_tier(
                &self.manipulation(settings, None)?.pitch,
            )),
        }
    }

    /// A new sound with this melody and timing. An empty duration tier leaves the timing as it is.
    pub fn resynthesise(
        &mut self,
        settings: &PitchSettings,
        edits: Option<&PitchEdits>,
        pitch: &Tier,
        duration: &Tier,
    ) -> Result<Sound> {
        let analysis = self.manipulation(settings, edits)?;
        manipulation::resynthesise(&self.sound, &analysis.pulses, pitch, duration)
    }

    /// Everything between two times, or at one time if they are equal, from the analyses of the
    /// whole recording. The times are clipped to the recording.
    pub fn measure(&mut self, settings: &Settings, from: f64, to: f64) -> Measurements {
        self.measure_what(settings, &Edits::default(), from, to, false)
    }

    /// The same with a person's corrections.
    pub fn measure_with(
        &mut self,
        settings: &Settings,
        edits: &Edits,
        from: f64,
        to: f64,
    ) -> Measurements {
        self.measure_what(settings, edits, from, to, false)
    }

    /// As `measure_with`, without what takes long and was not analysed before; that is listed in `pending`.
    pub fn measure_quickly(
        &mut self,
        settings: &Settings,
        edits: &Edits,
        from: f64,
        to: f64,
    ) -> Measurements {
        self.measure_what(settings, edits, from, to, true)
    }

    fn measure_what(
        &mut self,
        settings: &Settings,
        edits: &Edits,
        from: f64,
        to: f64,
        quickly: bool,
    ) -> Measurements {
        let clip = |t: f64| t.max(self.sound.axis.xmin).min(self.sound.axis.xmax);
        let (from, to) = (clip(from.min(to)), clip(from.max(to)));
        let span = Span { from, to };
        let mut problems = Problems::default();
        let note = |problem: &mut Option<String>, e: Error| *problem = Some(e.to_string());

        let mut pitch_slope_without_octave_jumps = None;
        let pitch = match self.pitch_with(&settings.pitch, edits.pitch_edits.as_ref()) {
            Ok(pitch) => {
                let slopes = match span.is_cursor() {
                    true => None,
                    false => pitch.slopes(from, to),
                };
                pitch_slope_without_octave_jumps = slopes.map(|s| s.without_octave_jumps);
                PitchMeasurements::new(&pitch, span, slopes)
            }
            Err(e) => {
                note(&mut problems.pitch, e);
                PitchMeasurements::default()
            }
        };
        let mut formant_count = None;
        let formants = match self.formants(&settings.formant) {
            Ok(formant) => {
                if !span.is_cursor() {
                    let count = formant.number_of_formants(from, to);
                    formant_count = count.map(|(minimum, maximum)| Count { minimum, maximum });
                }
                std::array::from_fn(|i| FormantMeasurement::new(&formant, i + 1, span))
            }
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
                let edits = edits.pulse_edits.clone().unwrap_or_default();
                match self.voice_with(&settings.voice, &edits, from, to) {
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
            pitch_slope_without_octave_jumps,
            formants,
            formant_count,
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
#[serde(rename_all = "camelCase")]
pub struct Measurements {
    pub from: f64,
    pub to: f64,
    pub pitch: PitchMeasurements,
    /// Semitones per second.
    pub pitch_slope_without_octave_jumps: Option<f64>,
    /// F1 to F5.
    pub formants: [FormantMeasurement; 5],
    /// Formants in a frame.
    pub formant_count: Option<Count>,
    pub intensity: IntensityMeasurement,
    pub harmonicity: Option<f64>,
    pub voice: Option<VoiceReport>,
    pub cpps: Option<f64>,
    pub problems: Problems,
    /// Not measured yet; see [`Analyses::measure_quickly`].
    pub pending: Vec<Quantity>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Count {
    pub minimum: usize,
    pub maximum: usize,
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
    /// Per second, over the voiced frames.
    pub mean_absolute_slope: Option<f64>,
}

impl PitchMeasurements {
    fn new(pitch: &Pitch, span: Span, slopes: Option<Slopes>) -> Self {
        let Span { from, to } = span;
        let slopes = slopes.map_or([None; 4], |s| s.absolute.map(Some));
        let [hertz, mel, semitones, erb] = slopes;
        let statistics = |unit, mean_absolute_slope| {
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
                mean_absolute_slope,
            }
        };
        PitchMeasurements {
            hertz: statistics(PitchUnit::Hertz, hertz),
            mel: statistics(PitchUnit::Mel, mel),
            semitones: statistics(PitchUnit::Semitones, semitones),
            erb: statistics(PitchUnit::Erb, erb),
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
    pub minimum: Option<f64>,
    pub time_of_minimum: Option<f64>,
    pub maximum: Option<f64>,
    pub time_of_maximum: Option<f64>,
    /// Hz/s, from the start to the end of the range.
    pub slope: Option<f64>,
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
        let (minimum, maximum) = (formant.minimum(n, from, to), formant.maximum(n, from, to));
        // Too few frames with this formant is no problem of the analysis.
        let slope = formant.slope(n, from, to).ok().flatten();
        FormantMeasurement {
            frequency: formant.mean(n, from, to),
            bandwidth: formant.quantile_of_bandwidth(n, from, to, 0.5),
            median: formant.quantile(n, from, to, 0.5),
            standard_deviation: formant.standard_deviation(n, from, to),
            time_of_minimum: minimum.map(|m| m.0),
            minimum: minimum.map(|m| m.1),
            time_of_maximum: maximum.map(|m| m.0),
            maximum: maximum.map(|m| m.1),
            slope: slope.map(|s| s.average),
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
