//! WebAssembly bindings; the TypeScript contract is in docs/SPEC.md and web/src/engine/types.ts.
//! Runs in a worker (web/src/engine/worker.ts). Errors are messages for the user.
use js_sys::{
    Array, Float32Array, Float64Array, Object, Reflect, Uint16Array, Uint32Array, Uint8Array,
};
use parla_core::{
    align,
    analyses::{
        self, Analyses, Edits, Kind, MoreQuantity, MoreSettings, PitchDefaults, Request, Settings,
        Task,
    },
    audio,
    auditory::{AuditoryDefaults, AuditorySettings, MfccSettings},
    edit::{self, Edited, History, Missing, TimeChange},
    formant::{AudapterSettings, AutomaticCeiling, FormantSettings, Tracking},
    formant_grid::{move_formants, moved_formants, FormantGrid},
    intensity::IntensitySettings,
    lpc::LpcSettings,
    ltas::TrendSettings,
    manipulation,
    pauses::{SilenceSettings, SpeechActivitySettings},
    pitch::{Pitch, PitchChange, PitchEdits, PitchFrame, PitchSettings},
    pulses::{PulseChange, PulseEdits},
    resample::resample,
    spectrogram::{self, SpectrogramSettings},
    spectrum::{self, Ltas},
    textgrid,
    tier::{Tier, TierPoint},
    voice::VoiceSettings,
    vowel_sound::{self, vowel_sound, VowelLimits, VowelPlace, VowelSoundSettings},
    vowels::{self, FrequencyScale, VowelMark, VowelPart},
    Error, Sampled, Sound,
};
use peaks::Peaks;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{collections::HashMap, rc::Rc};
use wasm_bindgen::prelude::*;

mod peaks;
mod steps;

type JsResult = Result<JsValue, JsError>;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(message: &str);
}

/// A panic ends this instance; the client starts a new one. The message goes to the console.
#[wasm_bindgen(start)]
fn start() {
    std::panic::set_hook(Box::new(|info| console_error(&info.to_string())));
}

fn failure(e: Error) -> JsError {
    JsError::new(&e.to_string())
}

/// Only if the worker was restarted in between.
fn interrupted() -> JsError {
    JsError::new("The analysis was interrupted. Please try again.")
}

fn to_js(value: &impl Serialize) -> JsResult {
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();
    Ok(value.serialize(&serializer)?)
}

fn from_js<T: DeserializeOwned>(value: JsValue) -> Result<T, JsError> {
    Ok(serde_wasm_bindgen::from_value(value)?)
}

fn object(fields: impl IntoIterator<Item = (&'static str, JsValue)>) -> JsResult {
    let object = Object::new();
    for (key, value) in fields {
        Reflect::set(&object, &key.into(), &value).map_err(|_| JsError::new("object"))?;
    }
    Ok(object.into())
}

fn doubles(values: impl IntoIterator<Item = Option<f64>>) -> JsValue {
    let values: Vec<f64> = values.into_iter().map(|v| v.unwrap_or(f64::NAN)).collect();
    Float64Array::from(&values[..]).into()
}

fn description(id: u32, sound: &Sound) -> [(&'static str, JsValue); 4] {
    [
        ("id", id.into()),
        ("sampleRate", sound.sample_rate().into()),
        ("channels", (sound.channels.len() as u32).into()),
        ("duration", (sound.axis.xmax - sound.axis.xmin).into()),
    ]
}

/// Axis and samples, one channel after the other, and `more`.
fn exact(sound: &Sound, more: impl IntoIterator<Item = (&'static str, JsValue)>) -> JsResult {
    let nx = sound.axis.nx;
    let samples = Float64Array::new_with_length((nx * sound.channels.len()) as u32);
    for (i, channel) in sound.channels.iter().enumerate() {
        let place = i * nx;
        let part = samples.subarray(place as u32, (place + nx) as u32);
        part.copy_from(channel);
    }
    let fields = [("axis", to_js(&sound.axis)?), ("samples", samples.into())];
    object(fields.into_iter().chain(more))
}

fn ltas_to_js(ltas: Ltas) -> JsResult {
    object([
        ("axis", to_js(&ltas.axis)?),
        ("db", Float64Array::from(&ltas.db[..]).into()),
    ])
}

/// The frames whose centres lie in `[from, to)`, so that adjacent ranges join, and the number of the first one.
fn frames_between(time: &Sampled, from: f64, to: f64) -> (Sampled, usize) {
    let frame = |t: f64| (time.index(t).ceil().max(0.0) as usize).min(time.nx);
    let first = frame(from);
    let range = Sampled {
        nx: frame(to).saturating_sub(first),
        x1: time.x(first),
        ..*time
    };
    (range, first)
}

/// The chosen candidate of each frame, and `more`.
fn contour(pitch: &Pitch, more: impl IntoIterator<Item = (&'static str, JsValue)>) -> JsResult {
    let strength = |f: &PitchFrame| f.candidates.first().map(|c| c.strength);
    let fields = [
        ("axis", to_js(&pitch.axis)?),
        ("hz", doubles((0..pitch.axis.nx).map(|i| pitch.hertz(i)))),
        ("strength", doubles(pitch.frames.iter().map(strength))),
    ];
    object(fields.into_iter().chain(more))
}

struct Recording {
    analyses: Analyses,
    /// Of an edited one: how to get to other steps.
    history: Option<History>,
    /// One for each channel.
    peaks: Vec<Peaks>,
}

#[wasm_bindgen]
#[derive(Default)]
pub struct Engine {
    recordings: HashMap<u32, Recording>,
    /// Analyses in progress, with their recording.
    tasks: HashMap<u32, (u32, Task)>,
    /// An edited recording that waits for something it needs, with its number.
    unfinished: Option<(u32, Edited)>,
}

#[wasm_bindgen]
impl Engine {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Engine {
        Engine::default()
    }

    pub fn defaults(&self) -> JsResult {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Defaults {
            #[serde(flatten)]
            settings: Settings<PitchDefaults>,
            tracking: Tracking,
            automatic_ceiling: AutomaticCeiling,
            audapter: AudapterSettings,
            lpc: LpcSettings,
            vowel_sound: VowelSoundSettings,
            vowel_limits: VowelLimits,
            ltas_bandwidth: f64,
            silences: SilenceSettings,
            speech_activity: SpeechActivitySettings,
            more: MoreSettings,
            trend_line: TrendSettings,
            auditory: AuditoryDefaults,
            mfcc: MfccSettings,
            edit: edit::Defaults,
        }
        to_js(&Defaults {
            settings: Default::default(),
            tracking: Default::default(),
            automatic_ceiling: Default::default(),
            audapter: Default::default(),
            lpc: Default::default(),
            vowel_sound: Default::default(),
            vowel_limits: Default::default(),
            ltas_bandwidth: spectrum::LTAS_BANDWIDTH,
            silences: Default::default(),
            speech_activity: Default::default(),
            more: Default::default(),
            trend_line: TrendSettings::LINE,
            auditory: Default::default(),
            mfcc: Default::default(),
            edit: Default::default(),
        })
    }

    fn add(&mut self, id: u32, sound: Sound) -> JsResult {
        let info = object(description(id, &sound));
        let peaks = sound.channels.iter().map(|c| Peaks::new(c)).collect();
        let analyses = Analyses::new(sound);
        let history = None;
        self.recordings.insert(
            id,
            Recording {
                analyses,
                history,
                peaks,
            },
        );
        info
    }

    /// Adds a recording that was made here. Returns its description, and its axis and samples (one channel after
    /// the other) for `openExact` in other workers.
    fn add_exact(&mut self, id: u32, sound: Sound) -> JsResult {
        let result = exact(&sound, [("info", object(description(id, &sound))?)]);
        self.add(id, sound)?;
        result
    }

    fn recording(&mut self, id: u32) -> Result<&mut Recording, JsError> {
        self.recordings
            .get_mut(&id)
            .ok_or_else(|| JsError::new("This recording is not open."))
    }

    fn analyses(&mut self, id: u32) -> Result<&mut Analyses, JsError> {
        Ok(&mut self.recording(id)?.analyses)
    }

    /// The caller chooses the number, so that it stays valid when the engine is restarted.
    pub fn open(&mut self, id: u32, bytes: &[u8]) -> JsResult {
        let sound = audio::decode(bytes).map_err(failure)?;
        self.add(id, sound)
    }

    #[wasm_bindgen(js_name = openSamples)]
    pub fn open_samples(&mut self, id: u32, channels: Array, sample_rate: f64) -> JsResult {
        let channels: Vec<Vec<f64>> = channels
            .iter()
            .map(|c| Float32Array::new(&c).to_vec())
            .map(|c| c.into_iter().map(f64::from).collect())
            .collect();
        let length = channels.first().map_or(0, Vec::len);
        if length == 0 || channels.iter().any(|c| c.len() != length) {
            return Err(JsError::new("The recording contains no sound."));
        }
        let valid = channels.iter().flatten().all(|x| x.is_finite());
        if !valid || sample_rate.is_nan() || sample_rate < 1.0 {
            return Err(JsError::new("The recording is not valid."));
        }
        self.add(id, Sound::new(sample_rate, channels))
    }

    /// Makes recording `new_id`: the opened one after `steps`. It uses up the earlier result `from`, or without one the
    /// recording `opened`, if `take` says so. Sources of the kind `recording` have the numbers of recordings here.
    ///
    /// Returns -1, the number of a recording that has to be opened here first, or -2 if that is the opened one; then call it
    /// again with the same `new_id`. After an error `from` is gone.
    #[allow(clippy::too_many_arguments)]
    pub fn edit(
        &mut self,
        new_id: u32,
        from: Option<u32>,
        opened: Option<u32>,
        take: bool,
        steps: JsValue,
        sources: JsValue,
    ) -> Result<f64, JsError> {
        let (steps, sources) = (steps::steps(&steps)?, steps::sources(&sources)?);
        let mut edited = None;
        if let Some((id, waiting)) = self.unfinished.take() {
            edited = (id == new_id).then_some(waiting);
        }
        if let (None, Some(id)) = (&edited, from) {
            let earlier = self.recordings.remove(&id).ok_or_else(interrupted)?;
            // They have the sound too, which would then have to be copied.
            self.tasks.retain(|_, (recording, _)| *recording != id);
            let history = earlier.history.unwrap_or_default();
            edited = Some(Edited::from_parts(earlier.analyses.into_sound(), history));
        }
        let mut opened_sound = None;
        if let Some(id) = opened {
            if take {
                self.tasks.retain(|_, (recording, _)| *recording != id);
                let taken = self.recordings.remove(&id).ok_or_else(interrupted)?;
                opened_sound = Some(Rc::new(taken.analyses.into_sound()));
            } else {
                opened_sound = Some(self.analyses(id)?.shared_sound());
            }
        }
        let mut edited = match (edited, &mut opened_sound) {
            (Some(edited), _) => edited,
            // An empty history needs no copy of the opened recording.
            (None, sound) => match sound.take() {
                Some(opened) => {
                    if steps.iter().any(|s| s.source().is_some()) {
                        *sound = Some(Rc::clone(&opened));
                    }
                    Edited::new(Rc::unwrap_or_clone(opened))
                }
                None => return Ok(-2.0),
            },
        };
        let recordings = |id: u32| Some(self.recordings.get(&id)?.analyses.shared_sound());
        let missing = edited
            .go_to(&steps, &sources, &recordings, opened_sound)
            .map_err(failure)?;
        if let Some(missing) = missing {
            self.unfinished = Some((new_id, edited));
            return Ok(match missing {
                Missing::Opened => -2.0,
                Missing::Recording(id) => id.into(),
            });
        }
        let (sound, history) = edited.into_parts();
        self.add(new_id, sound)?;
        self.recording(new_id)?.history = Some(history);
        Ok(-1.0)
    }

    /// The description of an edited recording, with the change of time of each step.
    #[wasm_bindgen(js_name = editedInfo)]
    pub fn edited_info(&mut self, id: u32) -> JsResult {
        let recording = self.recording(id)?;
        let changes: Vec<_> = recording
            .history
            .iter()
            .flat_map(History::changes)
            .collect();
        let (changes, sound) = (to_js(&changes)?, recording.analyses.sound());
        let fields = description(id, sound).into_iter();
        object(fields.chain([("changes", changes)]))
    }

    /// Axis and samples for `openEdited` in another worker.
    #[wasm_bindgen(js_name = exactSamples)]
    pub fn exact_samples(&mut self, id: u32) -> JsResult {
        let sound = self.analyses(id)?.sound();
        exact(sound, [])
    }

    /// An edited recording that another worker made.
    #[wasm_bindgen(js_name = openEdited)]
    pub fn open_edited(
        &mut self,
        id: u32,
        axis: JsValue,
        samples: Float64Array,
        steps: JsValue,
        sources: JsValue,
        changes: JsValue,
    ) -> Result<(), JsError> {
        self.open_exact(id, axis, samples)?;
        let (steps, sources) = (steps::steps(&steps)?, steps::sources(&sources)?);
        let history = History::of(&steps, &sources, from_js(changes)?);
        self.recording(id)?.history = Some(history);
        Ok(())
    }

    /// One channel of a recording as a recording.
    #[wasm_bindgen(js_name = oneChannel)]
    pub fn one_channel(&mut self, new_id: u32, id: u32, channel: usize) -> JsResult {
        let sound = self.analyses(id)?.sound().one_channel(channel);
        let sound = sound.ok_or_else(|| JsError::new("There is no such channel."))?;
        self.add(new_id, sound)
    }

    #[wasm_bindgen(js_name = nearestZeroCrossings)]
    pub fn nearest_zero_crossings(&mut self, id: u32, channel: usize, times: &[f64]) -> JsResult {
        let sound = self.analyses(id)?.sound();
        let crossing = |&t: &f64| sound.nearest_zero_crossing(channel, t);
        Ok(doubles(times.iter().map(crossing)))
    }

    #[wasm_bindgen(js_name = followEdit)]
    pub fn follow_edit(&self, grid: JsValue, changes: JsValue, inserted: JsValue) -> JsResult {
        let changes: Vec<TimeChange> = from_js(changes)?;
        let inserted: Option<textgrid::TextGrid> = from_js(inserted)?;
        let (grid, lost) =
            edit::follow(&from_js(grid)?, &changes, inserted.as_ref()).map_err(failure)?;
        object([("grid", to_js(&grid)?), ("lost", to_js(&lost)?)])
    }

    #[wasm_bindgen(js_name = followTimes)]
    pub fn follow_times(&self, times: &[f64], changes: JsValue) -> JsResult {
        let changes: Vec<TimeChange> = from_js(changes)?;
        let followed = times.iter().map(|&t| edit::follow_time(t, &changes));
        Ok(doubles(followed))
    }

    #[wasm_bindgen(js_name = textGridPart)]
    pub fn text_grid_part(&self, grid: JsValue, from: f64, to: f64) -> JsResult {
        let grid: textgrid::TextGrid = from_js(grid)?;
        to_js(&edit::extract_part(&grid, from, to).map_err(failure)?)
    }

    pub fn close(&mut self, id: u32) {
        self.recordings.remove(&id);
        self.tasks.retain(|_, (recording, _)| *recording != id);
    }

    pub fn peaks(
        &mut self,
        id: u32,
        channel: usize,
        from: f64,
        to: f64,
        columns: usize,
    ) -> JsResult {
        let recording = self.recording(id)?;
        let sound = recording.analyses.sound();
        let (Some(samples), Some(peaks)) =
            (sound.channels.get(channel), recording.peaks.get(channel))
        else {
            return Err(JsError::new("The recording has no such channel."));
        };
        if from.is_nan() || to.is_nan() || from >= to || columns > 1 << 16 {
            return Err(JsError::new("This range cannot be drawn."));
        }
        let (from, to) = (sound.axis.index(from), sound.axis.index(to));
        let columns = peaks.columns(samples, from, to, columns);
        Ok(Float32Array::from(&columns[..]).into())
    }

    pub fn samples(&mut self, id: u32, from: f64, to: f64) -> JsResult {
        let sound = self.analyses(id)?.sound();
        let range = sound.axis.window(from, to);
        let channels = sound.channels.iter().map(|c| {
            let samples: Vec<f32> = c[range.clone()].iter().map(|&x| x as f32).collect();
            Float32Array::from(&samples[..])
        });
        Ok(channels.collect::<Array>().into())
    }

    /// Axes of the frames whose centres lie in `[from, to)`, so that adjacent ranges join, and the
    /// number of the first one in the whole recording.
    #[wasm_bindgen(js_name = spectrogramPlan)]
    pub fn spectrogram_plan(&mut self, id: u32, settings: JsValue, from: f64, to: f64) -> JsResult {
        let settings: SpectrogramSettings = from_js(settings)?;
        let sound = self.analyses(id)?.sound();
        let plan = spectrogram::Plan::new(sound, &settings).map_err(failure)?;
        let (range, first) = frames_between(&plan.time, from, to);
        object([
            ("time", to_js(&range)?),
            ("frequency", to_js(&plan.frequency)?),
            ("first", (first as f64).into()),
        ])
    }

    fn spectrogram_job(
        &mut self,
        id: u32,
        settings: JsValue,
        from: usize,
        to: usize,
    ) -> Result<Vec<f64>, JsError> {
        let settings: SpectrogramSettings = from_js(settings)?;
        let sound = self.analyses(id)?.sound();
        let plan = spectrogram::Plan::new(sound, &settings).map_err(failure)?;
        plan.job(sound, from..to).map_err(failure)
    }

    /// For `compute`: frames `from..to` of the whole recording.
    #[wasm_bindgen(js_name = spectrogramJob)]
    pub fn spectrogram_job_js(
        &mut self,
        id: u32,
        settings: JsValue,
        from: usize,
        to: usize,
    ) -> JsResult {
        let job = self.spectrogram_job(id, settings, from, to)?;
        Ok(Float64Array::from(&job[..]).into())
    }

    /// The same frames computed here.
    #[wasm_bindgen(js_name = spectrogramPart)]
    pub fn spectrogram_part(
        &mut self,
        id: u32,
        settings: JsValue,
        from: usize,
        to: usize,
    ) -> JsResult {
        let job = self.spectrogram_job(id, settings, from, to)?;
        self.compute("spectrogram", &job)
    }

    /// The costly step of an analysis, for some frames. It needs neither the recording nor the task.
    pub fn compute(&self, kind: &str, job: &[f64]) -> JsResult {
        let kind = match kind {
            "spectrogram" => {
                let power = spectrogram::compute(job).map_err(failure)?;
                // As Praat draws it: re (20 µPa)², with a tiny number added so that silence stays finite.
                // Only for drawing, so 32 bits are enough; their logarithm is much quicker.
                let db = |&p: &f64| 10.0 * ((p / 4e-10) as f32 + 1e-37).log10();
                let db: Vec<f32> = power.iter().map(db).collect();
                return Ok(Float32Array::from(&db[..]).into());
            }
            "pitch" => Kind::Pitch,
            "formants" => Kind::Formants,
            "ceilings" => Kind::Ceilings,
            "stresses" => Kind::Stresses,
            "cpps" => Kind::Cpps,
            "gne" => Kind::Gne,
            "lpc" => Kind::Lpc,
            "resample" => Kind::Resample,
            _ => return Err(JsError::new("Unknown analysis.")),
        };
        let part = analyses::compute(kind, job).map_err(failure)?;
        Ok(Float64Array::from(&part[..]).into())
    }

    /// Prepares an analysis under the number `task`. Returns how many frames have to be computed,
    /// and which `compute` does that; `null` if the result is known.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        task: u32,
        id: u32,
        analysis: &str,
        settings: JsValue,
        from: f64,
        to: f64,
        resample_elsewhere: bool,
    ) -> JsResult {
        let request = match analysis {
            "pitch" => Request::Pitch(from_js(settings)?),
            "formants" => Request::Formants(from_js(settings)?),
            "ceilings" => Request::Ceilings(from_js(settings)?),
            "intensity" => Request::Intensity(from_js(settings)?),
            "harmonicity" => Request::Harmonicity(from_js(settings)?),
            "lpc" => Request::Lpc(from_js(settings)?),
            "voice" => Request::Voice(from_js(settings)?),
            "manipulation" => Request::Manipulation(from_js(settings)?),
            "cpps" => Request::Cpps(from_js(settings)?, from, to),
            "gne" => Request::Gne(from_js(settings)?, from, to),
            _ => return Err(JsError::new("Unknown analysis.")),
        };
        let started = self
            .analyses(id)?
            .start(&request, resample_elsewhere)
            .map_err(failure)?;
        self.keep(task, id, started)
    }

    fn keep(&mut self, number: u32, id: u32, task: Option<Task>) -> JsResult {
        let Some(task) = task else {
            return Ok(JsValue::NULL);
        };
        let frames = task.frames();
        let stage = object([
            ("frames", (frames as f64).into()),
            (
                "kind",
                match task.kind() {
                    Kind::Pitch => "pitch".into(),
                    Kind::Formants => "formants".into(),
                    Kind::Ceilings => "ceilings".into(),
                    Kind::Stresses => "stresses".into(),
                    Kind::Cpps => "cpps".into(),
                    Kind::Gne => "gne".into(),
                    Kind::Lpc => "lpc".into(),
                    Kind::Resample => "resample".into(),
                },
            ),
        ]);
        self.tasks.insert(number, (id, task));
        stage
    }

    /// For the aligner (crates/parla-align), a module of its own: the part of the recording that it needs.
    #[wasm_bindgen(js_name = alignJob)]
    pub fn align_job(&mut self, id: u32, from: f64, to: f64) -> JsResult {
        let sound = self.analyses(id)?.sound();
        let job = align::job(sound, from, to).map_err(failure)?;
        Ok(Float64Array::from(&job[..]).into())
    }

    /// For the recogniser (crates/parla-transcribe), a module of its own: the part of the recording at 16 kHz, one channel.
    #[wasm_bindgen(js_name = transcribeJob)]
    pub fn transcribe_job(&mut self, id: u32, from: f64, to: f64) -> JsResult {
        let sound = self.analyses(id)?.sound();
        let part = sound
            .part(from, to)
            .ok_or_else(|| JsError::new("There is no sound here."))?;
        let mixed = (0..part.axis.nx).map(|i| part.mono(i)).collect();
        let sound = Sound {
            axis: part.axis,
            channels: vec![mixed],
        };
        let sound = resample(&sound, 16000.0, 50).map_err(failure)?;
        let samples: Vec<f32> = sound.channels[0].iter().map(|&s| s as f32).collect();
        Ok(Float32Array::from(&samples[..]).into())
    }

    /// For `compute`: some frames of an analysis that was started.
    pub fn job(&mut self, task: u32, from: usize, to: usize) -> JsResult {
        let (id, task) = self.tasks.get(&task).ok_or_else(interrupted)?;
        let recording = self.recordings.get(id).ok_or_else(interrupted)?;
        let job = task.job(&recording.analyses, from..to).map_err(failure)?;
        Ok(Float64Array::from(&job[..]).into())
    }

    /// Takes what `compute` gave for all jobs, in order of time. Returns the next stage, as `start`.
    pub fn finish(&mut self, task: u32, parts: Vec<Float64Array>) -> JsResult {
        let (id, started) = self.tasks.remove(&task).ok_or_else(interrupted)?;
        let parts: Vec<Vec<f64>> = parts.iter().map(Float64Array::to_vec).collect();
        let next = self
            .analyses(id)?
            .finish(started, &parts)
            .map_err(failure)?;
        self.keep(task, id, next)
    }

    /// Drops an analysis that is not wanted any more.
    pub fn forget(&mut self, task: u32) {
        self.tasks.remove(&task);
    }

    pub fn pitch(&mut self, id: u32, settings: JsValue) -> JsResult {
        let settings: PitchSettings = from_js(settings)?;
        contour(&*self.analyses(id)?.pitch(&settings).map_err(failure)?, [])
    }

    #[wasm_bindgen(js_name = editedPitch)]
    pub fn edited_pitch(&mut self, id: u32, settings: JsValue, edits: JsValue) -> JsResult {
        let (settings, edits): (PitchSettings, PitchEdits) = (from_js(settings)?, from_js(edits)?);
        let edited = self.analyses(id)?.edited_pitch(&settings, &edits);
        let edited = edited.map_err(failure)?;
        let origins: Vec<u8> = edited.origins.iter().map(|&o| o as u8).collect();
        contour(
            &edited.pitch,
            [("edited", Uint8Array::from(&origins[..]).into())],
        )
    }

    #[wasm_bindgen(js_name = pitchCandidates)]
    pub fn pitch_candidates(
        &mut self,
        id: u32,
        settings: JsValue,
        edits: JsValue,
        from: f64,
        to: f64,
    ) -> JsResult {
        let settings: PitchSettings = from_js(settings)?;
        let edits: Option<PitchEdits> = from_js(edits)?;
        let pitch = self.analyses(id)?.pitch(&settings).map_err(failure)?;
        let range = pitch.axis.window(from, to);
        let frames = &pitch.frames[range.clone()];
        let choices = match &edits {
            Some(edits) => pitch.choices(&edits.corrections).map_err(failure)?,
            None => vec![0; pitch.frames.len()],
        };
        let mut starts = vec![0u32];
        let (mut hz, mut strength) = (Vec::new(), Vec::new());
        for frame in frames {
            hz.extend(frame.candidates.iter().map(|c| c.frequency as f32));
            strength.extend(frame.candidates.iter().map(|c| c.strength as f32));
            starts.push(hz.len() as u32);
        }
        let chosen: Vec<u16> = choices[range.clone()].iter().map(|&c| c as u16).collect();
        let axis = Sampled {
            nx: range.len(),
            x1: pitch.axis.x(range.start),
            ..pitch.axis
        };
        object([
            ("axis", to_js(&axis)?),
            ("first", (range.start as f64).into()),
            ("starts", Uint32Array::from(&starts[..]).into()),
            ("hz", Float32Array::from(&hz[..]).into()),
            ("strength", Float32Array::from(&strength[..]).into()),
            ("chosen", Uint16Array::from(&chosen[..]).into()),
        ])
    }

    #[wasm_bindgen(js_name = changePitch)]
    pub fn change_pitch(
        &mut self,
        id: u32,
        settings: JsValue,
        edits: JsValue,
        change: JsValue,
    ) -> JsResult {
        let settings: PitchSettings = from_js(settings)?;
        let edits: Option<PitchEdits> = from_js(edits)?;
        let change: PitchChange = from_js(change)?;
        let pitch = self.analyses(id)?.pitch(&settings).map_err(failure)?;
        let changed = pitch.change(&edits.unwrap_or_default(), change, settings.octave_cost);
        to_js(&changed.map_err(failure)?)
    }

    #[wasm_bindgen(js_name = fitPitchEdits)]
    pub fn fit_pitch_edits(&mut self, id: u32, settings: JsValue, edits: JsValue) -> JsResult {
        let (settings, edits): (PitchSettings, PitchEdits) = (from_js(settings)?, from_js(edits)?);
        let pitch = self.analyses(id)?.pitch(&settings).map_err(failure)?;
        let (corrections, lost) = pitch.fitting(&edits.corrections);
        let edits = PitchEdits {
            corrections,
            ..edits
        };
        object([("edits", to_js(&edits)?), ("lost", to_js(&lost)?)])
    }

    /// Short, because it is for programs and an hour of speech takes 100 MB with the names of all numbers.
    #[wasm_bindgen(js_name = writePitch)]
    pub fn write_pitch(
        &mut self,
        id: u32,
        settings: JsValue,
        edits: JsValue,
    ) -> Result<String, JsError> {
        let settings: PitchSettings = from_js(settings)?;
        let edits: Option<PitchEdits> = from_js(edits)?;
        let edited = self
            .analyses(id)?
            .edited_pitch(&settings, &edits.unwrap_or_default());
        Ok(edited.map_err(failure)?.pitch.to_praat(true))
    }

    pub fn pulses(
        &mut self,
        id: u32,
        settings: JsValue,
        edits: JsValue,
        from: f64,
        to: f64,
    ) -> JsResult {
        let settings: VoiceSettings = from_js(settings)?;
        let edits: Option<PulseEdits> = from_js(edits)?;
        let edits = edits.unwrap_or_default();
        let voice = self.analyses(id)?.voice_analysis(&settings);
        let voice = voice.map_err(failure)?;
        let edited = voice.pulses().edited(&edits).map_err(failure)?;
        let times = &edited.times[edited.window(from, to)];
        let added = |t: &f64| u8::from(edits.added.binary_search_by(|x| x.total_cmp(t)).is_ok());
        let added: Vec<u8> = times.iter().map(added).collect();
        let removed = edits.removed.iter().copied();
        let removed: Vec<f64> = removed.filter(|t| (from..=to).contains(t)).collect();
        object([
            ("times", Float64Array::from(times).into()),
            ("added", Uint8Array::from(&added[..]).into()),
            ("removed", Float64Array::from(&removed[..]).into()),
        ])
    }

    #[wasm_bindgen(js_name = changePulses)]
    pub fn change_pulses(
        &mut self,
        id: u32,
        settings: JsValue,
        edits: JsValue,
        change: JsValue,
    ) -> JsResult {
        let settings: VoiceSettings = from_js(settings)?;
        let edits: Option<PulseEdits> = from_js(edits)?;
        let change: PulseChange = from_js(change)?;
        let voice = self.analyses(id)?.voice_analysis(&settings);
        let voice = voice.map_err(failure)?;
        let changed = voice.pulses().change(&edits.unwrap_or_default(), change);
        to_js(&changed.map_err(failure)?)
    }

    #[wasm_bindgen(js_name = fitPulseEdits)]
    pub fn fit_pulse_edits(&mut self, id: u32, settings: JsValue, edits: JsValue) -> JsResult {
        let (settings, edits): (VoiceSettings, PulseEdits) = (from_js(settings)?, from_js(edits)?);
        let voice = self.analyses(id)?.voice_analysis(&settings);
        let (edits, lost) = voice.map_err(failure)?.pulses().fitting(&edits);
        object([("edits", to_js(&edits)?), ("lost", to_js(&lost)?)])
    }

    pub fn formants(&mut self, id: u32, settings: JsValue) -> JsResult {
        let settings: FormantSettings = from_js(settings)?;
        let analyses = self.analyses(id)?;
        let formant = analyses.formants(&settings).map_err(failure)?;
        let ceiling = analyses.ceiling_in_frames(&settings).map_err(failure)?;
        let frames = &formant.frames;
        let per_frame = frames.iter().map(|f| f.formants.len()).max().unwrap_or(0);
        let slots = || {
            let slot = move |f| (0..per_frame).map(move |n| (f, n));
            frames.iter().flat_map(slot)
        };
        let point =
            |(f, n): (&parla_core::formant::FormantFrame, usize)| f.formants.get(n).copied();
        object([
            ("axis", to_js(&formant.axis)?),
            (
                "ceiling",
                ceiling.map_or(JsValue::NULL, |c| Float64Array::from(&c[..]).into()),
            ),
            ("perFrame", (per_frame as u32).into()),
            ("hz", doubles(slots().map(|s| Some(point(s)?.frequency)))),
            (
                "bandwidth",
                doubles(slots().map(|s| Some(point(s)?.bandwidth))),
            ),
            (
                "intensity",
                doubles(frames.iter().map(|f| Some(f.intensity))),
            ),
        ])
    }

    /// After `start` with "formants" if there is a path finder, otherwise with "ceilings".
    pub fn ceilings(&mut self, id: u32, settings: JsValue, from: f64, to: f64) -> JsResult {
        let settings: FormantSettings = from_js(settings)?;
        let analyses = self.analyses(id)?;
        let stresses = analyses.ceiling_stresses(&settings, from, to);
        to_js(&stresses.map_err(failure)?)
    }

    pub fn intensity(&mut self, id: u32, settings: JsValue) -> JsResult {
        let settings: IntensitySettings = from_js(settings)?;
        let intensity = self.analyses(id)?.intensity(&settings).map_err(failure)?;
        object([
            ("axis", to_js(&intensity.axis)?),
            ("db", doubles(intensity.db.iter().copied().map(Some))),
        ])
    }

    pub fn spectrum(&mut self, id: u32, from: f64, to: f64) -> JsResult {
        let part = self.part(id, from, to)?;
        let spectrum = spectrum::from_sound(&part).map_err(failure)?;
        object([
            ("axis", to_js(&spectrum.axis)?),
            (
                "db",
                doubles((0..spectrum.axis.nx).map(|i| Some(spectrum.db(i)))),
            ),
            ("moments", to_js(&spectrum.moments(2.0))?),
        ])
    }

    pub fn ltas(&mut self, id: u32, bandwidth: f64, from: f64, to: f64) -> JsResult {
        let part = self.part(id, from, to)?;
        ltas_to_js(spectrum::ltas(&part, bandwidth).map_err(failure)?)
    }

    pub fn silences(&mut self, id: u32, settings: JsValue) -> JsResult {
        let settings: SilenceSettings = from_js(settings)?;
        to_js(&self.analyses(id)?.silences(&settings).map_err(failure)?)
    }

    #[wasm_bindgen(js_name = speechActivity)]
    pub fn speech_activity(&mut self, id: u32, settings: JsValue) -> JsResult {
        let settings: SpeechActivitySettings = from_js(settings)?;
        let activity = self.analyses(id)?.speech_activity(&settings);
        to_js(&activity.map_err(failure)?.both)
    }

    #[wasm_bindgen(js_name = measureMore)]
    pub fn measure_more(
        &mut self,
        id: u32,
        settings: JsValue,
        from: f64,
        to: f64,
        what: JsValue,
    ) -> JsResult {
        let (settings, what): (MoreSettings, Vec<MoreQuantity>) =
            (from_js(settings)?, from_js(what)?);
        to_js(&self.analyses(id)?.measure_more(&settings, from, to, &what))
    }

    #[wasm_bindgen(js_name = nearestPeak)]
    pub fn nearest_peak(&mut self, id: u32, from: f64, to: f64, frequency: f64) -> JsResult {
        let peak = self.analyses(id)?.nearest_peak(from, to, frequency);
        match peak.map_err(failure)? {
            Some((frequency, level)) => {
                object([("frequency", frequency.into()), ("level", level.into())])
            }
            None => Ok(JsValue::NULL),
        }
    }

    #[wasm_bindgen(js_name = voicedLtas)]
    pub fn voiced_ltas(&mut self, id: u32, settings: JsValue, from: f64, to: f64) -> JsResult {
        let ltas = self
            .analyses(id)?
            .voiced_ltas(&from_js(settings)?, from, to);
        ltas_to_js(ltas.map_err(failure)?)
    }

    #[wasm_bindgen(js_name = harmonicLtas)]
    pub fn harmonic_ltas(&mut self, id: u32, settings: JsValue, from: f64, to: f64) -> JsResult {
        let ltas = self
            .analyses(id)?
            .harmonic_ltas(&from_js(settings)?, from, to);
        ltas_to_js(ltas.map_err(failure)?)
    }

    #[wasm_bindgen(js_name = trendLine)]
    pub fn trend_line(
        &mut self,
        id: u32,
        trend: JsValue,
        settings: JsValue,
        from: f64,
        to: f64,
    ) -> JsResult {
        let (trend, settings) = (from_js(trend)?, from_js(settings)?);
        let line = self.analyses(id)?.trend_line(&trend, &settings, from, to);
        ltas_to_js(line.map_err(failure)?)
    }

    /// The frames whose centres lie in `[from, to)`, of the analysis of the whole recording.
    #[wasm_bindgen(js_name = auditorySpectrogram)]
    pub fn auditory_spectrogram(
        &mut self,
        id: u32,
        settings: JsValue,
        from: f64,
        to: f64,
    ) -> JsResult {
        let settings: AuditorySettings = from_js(settings)?;
        let all = self.analyses(id)?.auditory(&settings).map_err(failure)?;
        let (time, first) = frames_between(&all.time, from, to);
        let bands = all.bands.nx;
        let cells = (first..first + time.nx).flat_map(|i| (0..bands).map(move |b| (i, b)));
        let values: Vec<f32> = cells.map(|(i, b)| all.level(i, b) as f32).collect();
        let (scale, unit) = match settings {
            AuditorySettings::Bark(_) => ("bark", "dB"),
            AuditorySettings::Mel(_) => ("mel", "dB"),
            AuditorySettings::Cochleagram(_) => ("bark", "phon"),
        };
        object([
            ("time", to_js(&time)?),
            ("bands", to_js(&all.bands)?),
            ("scale", scale.into()),
            ("hertz", Float64Array::from(&all.hertz[..]).into()),
            ("unit", unit.into()),
            ("values", Float32Array::from(&values[..]).into()),
            ("maximum", all.maximum().into()),
        ])
    }

    pub fn mfcc(&mut self, id: u32, settings: JsValue) -> JsResult {
        let mfcc = self
            .analyses(id)?
            .mfcc(&from_js(settings)?)
            .map_err(failure)?;
        object([
            ("axis", to_js(&mfcc.axis)?),
            ("coefficients", (mfcc.coefficients as u32).into()),
            ("values", Float64Array::from(&mfcc.values[..]).into()),
        ])
    }

    fn part(&mut self, id: u32, from: f64, to: f64) -> Result<Sound, JsError> {
        let part = self.analyses(id)?.sound().part(from, to);
        part.ok_or_else(|| JsError::new("There are no samples in this range."))
    }

    /// The measurements for which the analyses are known; the others are listed in `pending`.
    #[wasm_bindgen(js_name = measureQuickly)]
    pub fn measure_quickly(&mut self, id: u32, settings: JsValue, from: f64, to: f64) -> JsResult {
        let edits: Edits = from_js(settings.clone())?;
        let settings: Settings = from_js(settings)?;
        let analyses = self.analyses(id)?;
        to_js(&analyses.measure_quickly(&settings, &edits, from, to))
    }

    /// Adds a recording exactly as it was in another module: made by `resynthesise` or decoded by parla-decode.
    #[wasm_bindgen(js_name = openExact)]
    pub fn open_exact(&mut self, id: u32, axis: JsValue, samples: Float64Array) -> JsResult {
        let axis: Sampled = from_js(axis)?;
        let length = samples.length() as usize;
        if axis.nx == 0 || !length.is_multiple_of(axis.nx) {
            return Err(JsError::new("The recording is not valid."));
        }
        // Straight into place, without a copy of all of them.
        let starts = (0..length).step_by(axis.nx);
        let channel = |i: usize| samples.subarray(i as u32, (i + axis.nx) as u32).to_vec();
        let channels = starts.map(channel).collect();
        self.add(id, Sound { axis, channels })
    }

    /// Adds the result as recording `new_id`, see `add_exact`.
    pub fn resynthesise(
        &mut self,
        new_id: u32,
        id: u32,
        settings: JsValue,
        pitch: JsValue,
        duration: JsValue,
        edits: JsValue,
    ) -> JsResult {
        let settings: PitchSettings = from_js(settings)?;
        let edits: Option<PitchEdits> = from_js(edits)?;
        let analyses = self.analyses(id)?;
        let axis = analyses.sound().axis;
        let (pitch, duration) = (
            tier(&axis, from_js(pitch)?),
            tier(&axis, from_js(duration)?),
        );
        let sound = analyses
            .resynthesise(&settings, edits.as_ref(), &pitch, &duration)
            .map_err(failure)?;
        self.add_exact(new_id, sound)
    }

    #[wasm_bindgen(js_name = pitchPoints)]
    pub fn pitch_points(
        &mut self,
        id: u32,
        settings: JsValue,
        stylise: Option<f64>,
        edits: JsValue,
    ) -> JsResult {
        let settings: PitchSettings = from_js(settings)?;
        let edits: Option<PitchEdits> = from_js(edits)?;
        let tier = self.analyses(id)?.pitch_tier(&settings, edits.as_ref());
        let mut tier = tier.map_err(failure)?;
        if let Some(semitones) = stylise {
            manipulation::stylise(&mut tier, semitones);
        }
        to_js(&tier.points)
    }

    #[wasm_bindgen(js_name = simplifyPoints)]
    pub fn simplify_points(&self, points: JsValue, semitones: f64) -> JsResult {
        let points: Vec<TierPoint> = from_js(points)?;
        let mut tier = Tier {
            xmin: points.first().map_or(0.0, |p| p.time),
            xmax: points.last().map_or(0.0, |p| p.time),
            points,
        };
        manipulation::stylise(&mut tier, semitones);
        to_js(&tier.points)
    }

    #[wasm_bindgen(js_name = encodeWav)]
    pub fn encode_wav(&mut self, id: u32, from: f64, to: f64) -> JsResult {
        let (bytes, clipped) = audio::encode_wav(&self.part(id, from, to)?);
        object([
            ("bytes", Uint8Array::from(&bytes[..]).into()),
            ("clipped", (clipped as f64).into()),
        ])
    }

    // Vowels, docs/VOWELS.md.

    /// `intervals`: start and end alternating.
    pub fn vowels(
        &mut self,
        id: u32,
        settings: JsValue,
        intervals: &[f64],
        part: JsValue,
    ) -> JsResult {
        let settings: FormantSettings = from_js(settings)?;
        let part: VowelPart = from_js(part)?;
        let formants = self.analyses(id)?.formants(&settings).map_err(failure)?;
        let measure = |[start, end]: &[f64; 2]| vowels::measure(&formants, *start, *end, part);
        let all: Vec<_> = intervals.as_chunks().0.iter().map(measure).collect();
        to_js(&all)
    }

    #[wasm_bindgen(js_name = summariseVowels)]
    pub fn summarise_vowels(&self, marks: JsValue, scale: JsValue, size: JsValue) -> JsResult {
        let marks: Vec<VowelMark> = from_js(marks)?;
        let groups = Array::new();
        for group in vowels::summarise(&marks, from_js(scale)?, from_js(size)?) {
            let js = to_js(&group)?;
            let outline = group.ellipse.map_or(JsValue::NULL, |e| {
                let points = e.outline(group.mean);
                doubles(points.iter().flat_map(|p| [Some(p.x), Some(p.y)]))
            });
            Reflect::set(&js, &"ellipse".into(), &outline).map_err(|_| JsError::new("object"))?;
            groups.push(&js);
        }
        Ok(groups.into())
    }

    /// To play: 32-bit samples and their rate.
    #[wasm_bindgen(js_name = vowelSound)]
    pub fn vowel_sound(&self, settings: JsValue, path: JsValue, duration: f64) -> JsResult {
        let settings: VowelSoundSettings = from_js(settings)?;
        let path: Vec<VowelPlace> = from_js(path)?;
        let sound = vowel_sound(&settings, &path, duration).map_err(failure)?;
        let samples: Vec<f32> = sound.channels.iter().flatten().map(|&x| x as f32).collect();
        object([
            ("samples", Float32Array::from(&samples[..]).into()),
            ("sampleRate", sound.sample_rate().into()),
        ])
    }

    /// The same as recording `new_id`; returns what `resynthesise` returns.
    #[wasm_bindgen(js_name = vowelRecording)]
    pub fn vowel_recording(
        &mut self,
        new_id: u32,
        settings: JsValue,
        path: JsValue,
        duration: f64,
    ) -> JsResult {
        let settings: VowelSoundSettings = from_js(settings)?;
        let path: Vec<VowelPlace> = from_js(path)?;
        let sound = vowel_sound(&settings, &path, duration).map_err(failure)?;
        self.add_exact(new_id, sound)
    }

    #[wasm_bindgen(js_name = changeVowelPath)]
    pub fn change_vowel_path(&self, path: JsValue, change: JsValue) -> JsResult {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        enum Change {
            Reverse,
            Shift { f1: f64, f2: f64 },
            Extend { f1: f64, f2: f64, seconds: f64 },
            Duration(f64),
        }
        let mut path: Vec<VowelPlace> = from_js(path)?;
        match from_js(change)? {
            Change::Reverse => vowel_sound::reverse(&mut path),
            Change::Shift { f1, f2 } => vowel_sound::shift(&mut path, f1, f2),
            Change::Extend { f1, f2, seconds } => {
                vowel_sound::extend(&mut path, f1, f2, seconds, &Default::default())
            }
            Change::Duration(seconds) => vowel_sound::change_duration(&mut path, seconds),
        }
        to_js(&path)
    }

    /// Adds the result as recording `new_id`, see `add_exact`.
    #[wasm_bindgen(js_name = voiceSource)]
    pub fn voice_source(&mut self, new_id: u32, id: u32, settings: JsValue) -> JsResult {
        let source = self.analyses(id)?.voice_source(&from_js(settings)?);
        self.add_exact(new_id, source.map_err(failure)?)
    }

    /// F1 to F5 of the analysis.
    #[wasm_bindgen(js_name = formantGrid)]
    pub fn formant_grid(&mut self, id: u32, settings: JsValue) -> JsResult {
        let settings: FormantSettings = from_js(settings)?;
        let formants = self.analyses(id)?.formants(&settings).map_err(failure)?;
        to_js(&FormantGrid::from_formant(&formants, 5))
    }

    /// Adds the result as recording `new_id`, see `add_exact`.
    #[wasm_bindgen(js_name = changeFormants)]
    pub fn change_formants(
        &mut self,
        new_id: u32,
        id: u32,
        before: JsValue,
        after: JsValue,
    ) -> JsResult {
        let (before, after) = (from_js(before)?, from_js(after)?);
        let sound = self.analyses(id)?.sound();
        let sound = move_formants(sound, &before, &after).map_err(failure)?;
        self.add_exact(new_id, sound)
    }

    /// What became of the formants in the result `new_id` of `change_formants`; after `start` with "formants" for both.
    #[wasm_bindgen(js_name = movedFormants)]
    pub fn moved_formants(
        &mut self,
        id: u32,
        new_id: u32,
        after: JsValue,
        settings: JsValue,
        from: f64,
        to: f64,
    ) -> JsResult {
        let settings: FormantSettings = from_js(settings)?;
        let original = self.analyses(id)?.formants(&settings).map_err(failure)?;
        let result = self.analyses(new_id)?.formants(&settings);
        let result = result.map_err(failure)?;
        let after: FormantGrid = from_js(after)?;
        to_js(&moved_formants(&after, &original, &result, from, to))
    }

    /// A grid with a formant moved between two times.
    #[wasm_bindgen(js_name = shiftFormant)]
    pub fn shift_formant(
        &self,
        grid: JsValue,
        formant: usize,
        shift: JsValue,
        from: f64,
        to: f64,
    ) -> JsResult {
        let mut grid: FormantGrid = from_js(grid)?;
        grid.shift(formant, from_js(shift)?, from, to)
            .map_err(failure)?;
        to_js(&grid)
    }

    /// After `start` with "lpc".
    #[wasm_bindgen(js_name = vocalTract)]
    pub fn vocal_tract(&mut self, id: u32, settings: JsValue, time: f64) -> JsResult {
        let settings: LpcSettings = from_js(settings)?;
        let at = self.analyses(id)?.vocal_tract(&settings, time);
        let at = at.map_err(failure)?;
        let db = (0..at.spectrum.bins.len()).map(|i| Some(at.spectrum.db(i)));
        object([
            ("time", at.time.into()),
            (
                "spectrum",
                object([("axis", to_js(&at.spectrum.axis)?), ("db", doubles(db))])?,
            ),
            ("formants", to_js(&at.formants)?),
            (
                "tract",
                object([
                    ("axis", to_js(&at.tract.axis)?),
                    ("area", doubles(at.tract.areas.into_iter().map(Some))),
                ])?,
            ),
        ])
    }

    /// Of many frequencies; NaN where there is no value on the scale.
    #[wasm_bindgen(js_name = toScale)]
    pub fn to_scale(&self, hertz: &[f64], scale: JsValue) -> JsResult {
        let scale: FrequencyScale = from_js(scale)?;
        Ok(doubles(hertz.iter().map(|&x| scale.from_hertz(x))))
    }

    #[wasm_bindgen(js_name = fromScale)]
    pub fn from_scale(&self, values: &[f64], scale: JsValue) -> JsResult {
        let scale: FrequencyScale = from_js(scale)?;
        Ok(doubles(values.iter().map(|&x| scale.to_hertz(x))))
    }

    #[wasm_bindgen(js_name = parseTextGrid)]
    pub fn parse_text_grid(&self, bytes: &[u8]) -> JsResult {
        to_js(&textgrid::parse(bytes).map_err(failure)?)
    }

    #[wasm_bindgen(js_name = writeTextGrid)]
    pub fn write_text_grid(&self, grid: JsValue) -> Result<String, JsError> {
        Ok(textgrid::write(&from_js(grid)?))
    }

    /// Bytes of memory that this instance occupies.
    pub fn memory(&self) -> f64 {
        let memory: js_sys::WebAssembly::Memory = wasm_bindgen::memory().unchecked_into();
        Uint8Array::new(&memory.buffer()).length() as f64
    }

    /// For testing that the client recovers.
    pub fn panic(&self) {
        panic!("requested by a test");
    }
}

fn tier(axis: &Sampled, mut points: Vec<TierPoint>) -> Tier {
    points.sort_by(|a, b| a.time.total_cmp(&b.time));
    Tier {
        xmin: axis.xmin,
        xmax: axis.xmax,
        points,
    }
}
