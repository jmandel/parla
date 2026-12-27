//! WebAssembly bindings; the TypeScript contract is in docs/SPEC.md and web/src/engine/types.ts.
//! Runs in a worker (web/src/engine/worker.ts). Errors are messages for the user.
use js_sys::{Array, Float32Array, Float64Array, Object, Reflect, Uint8Array};
use parla_core::{
    analyses::{self, Analyses, Kind, MoreSettings, PitchDefaults, Request, Settings, Task},
    audio,
    auditory::AuditoryDefaults,
    edit,
    formant::{AutomaticCeiling, FormantSettings, Tracking},
    formant_grid::{move_formants, moved_formants, FormantGrid},
    intensity::IntensitySettings,
    lpc::LpcSettings,
    ltas::TrendSettings,
    manipulation,
    pauses::{SilenceSettings, SpeechActivitySettings},
    pitch::PitchSettings,
    spectrogram::{self, SpectrogramSettings},
    spectrum, textgrid,
    tier::{Tier, TierPoint},
    vowel_sound::{self, vowel_sound, VowelLimits, VowelPlace, VowelSoundSettings},
    vowels::{self, FrequencyScale, VowelMark, VowelPart},
    Error, Sampled, Sound,
};
use peaks::Peaks;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

mod peaks;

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

struct Recording {
    analyses: Analyses,
    /// One for each channel.
    peaks: Vec<Peaks>,
}

#[wasm_bindgen]
#[derive(Default)]
pub struct Engine {
    recordings: HashMap<u32, Recording>,
    /// Analyses in progress, with their recording.
    tasks: HashMap<u32, (u32, Task)>,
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
            lpc: LpcSettings,
            vowel_sound: VowelSoundSettings,
            vowel_limits: VowelLimits,
            ltas_bandwidth: f64,
            silences: SilenceSettings,
            speech_activity: SpeechActivitySettings,
            more: MoreSettings,
            trend_line: TrendSettings,
            auditory: AuditoryDefaults,
            edit: edit::Defaults,
        }
        to_js(&Defaults {
            settings: Default::default(),
            tracking: Default::default(),
            automatic_ceiling: Default::default(),
            lpc: Default::default(),
            vowel_sound: Default::default(),
            vowel_limits: Default::default(),
            ltas_bandwidth: spectrum::LTAS_BANDWIDTH,
            silences: Default::default(),
            speech_activity: Default::default(),
            more: Default::default(),
            trend_line: TrendSettings::LINE,
            auditory: Default::default(),
            edit: Default::default(),
        })
    }

    fn add(&mut self, id: u32, sound: Sound) -> JsResult {
        let info = object([
            ("id", id.into()),
            ("sampleRate", sound.sample_rate().into()),
            ("channels", (sound.channels.len() as u32).into()),
            ("duration", (sound.axis.xmax - sound.axis.xmin).into()),
        ]);
        let peaks = sound.channels.iter().map(|c| Peaks::new(c)).collect();
        let analyses = Analyses::new(sound);
        self.recordings.insert(id, Recording { analyses, peaks });
        info
    }

    /// Adds a recording that was made here. Returns its description, and its axis and samples (one channel after
    /// the other) for `openExact` in other workers.
    fn add_exact(&mut self, id: u32, sound: Sound) -> JsResult {
        let samples = sound.channels.concat();
        object([
            ("axis", to_js(&sound.axis)?),
            ("samples", Float64Array::from(&samples[..]).into()),
            ("info", self.add(id, sound)?),
        ])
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
        let time = plan.time;
        let frame = |t: f64| (time.index(t).ceil().max(0.0) as usize).min(time.nx);
        let first = frame(from);
        let range = Sampled {
            nx: frame(to).saturating_sub(first),
            x1: time.x(first),
            ..time
        };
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
                    Kind::Lpc => "lpc".into(),
                    Kind::Resample => "resample".into(),
                },
            ),
        ]);
        self.tasks.insert(number, (id, task));
        stage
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
        let pitch = self.analyses(id)?.pitch(&settings).map_err(failure)?;
        let strength = |f: &parla_core::pitch::PitchFrame| f.candidates.first().map(|c| c.strength);
        object([
            ("axis", to_js(&pitch.axis)?),
            ("hz", doubles((0..pitch.axis.nx).map(|i| pitch.hertz(i)))),
            ("strength", doubles(pitch.frames.iter().map(strength))),
        ])
    }

    #[wasm_bindgen(js_name = editedPitch)]
    pub fn edited_pitch(&mut self) -> JsResult {
        Err(JsError::new("Not available yet."))
    }

    #[wasm_bindgen(js_name = pitchCandidates)]
    pub fn pitch_candidates(&mut self) -> JsResult {
        Err(JsError::new("Not available yet."))
    }

    #[wasm_bindgen(js_name = changePitch)]
    pub fn change_pitch(&mut self) -> JsResult {
        Err(JsError::new("Not available yet."))
    }

    #[wasm_bindgen(js_name = fitPitchEdits)]
    pub fn fit_pitch_edits(&mut self) -> JsResult {
        Err(JsError::new("Not available yet."))
    }

    #[wasm_bindgen(js_name = writePitch)]
    pub fn write_pitch(&mut self) -> JsResult {
        Err(JsError::new("Not available yet."))
    }

    #[wasm_bindgen(js_name = changePulses)]
    pub fn change_pulses(&mut self) -> JsResult {
        Err(JsError::new("Not available yet."))
    }

    #[wasm_bindgen(js_name = fitPulseEdits)]
    pub fn fit_pulse_edits(&mut self) -> JsResult {
        Err(JsError::new("Not available yet."))
    }

    #[wasm_bindgen(js_name = pulses)]
    pub fn pulses(&mut self) -> JsResult {
        Err(JsError::new("Not available yet."))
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
        let ltas = spectrum::ltas(&part, bandwidth).map_err(failure)?;
        object([
            ("axis", to_js(&ltas.axis)?),
            ("db", doubles(ltas.db.into_iter().map(Some))),
        ])
    }

    fn part(&mut self, id: u32, from: f64, to: f64) -> Result<Sound, JsError> {
        let part = self.analyses(id)?.sound().part(from, to);
        part.ok_or_else(|| JsError::new("There are no samples in this range."))
    }

    /// The measurements for which the analyses are known; the others are listed in `pending`.
    #[wasm_bindgen(js_name = measureQuickly)]
    pub fn measure_quickly(&mut self, id: u32, settings: JsValue, from: f64, to: f64) -> JsResult {
        let settings: Settings = from_js(settings)?;
        to_js(&self.analyses(id)?.measure_quickly(&settings, from, to))
    }

    /// Adds a recording exactly as it was in another module: made by `resynthesise` or decoded by parla-decode.
    #[wasm_bindgen(js_name = openExact)]
    pub fn open_exact(&mut self, id: u32, axis: JsValue, samples: &[f64]) -> JsResult {
        let axis: Sampled = from_js(axis)?;
        if axis.nx == 0 || !samples.len().is_multiple_of(axis.nx) {
            return Err(JsError::new("The recording is not valid."));
        }
        let channels = samples.chunks(axis.nx).map(<[f64]>::to_vec).collect();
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
    ) -> JsResult {
        let settings: PitchSettings = from_js(settings)?;
        let analyses = self.analyses(id)?;
        let axis = analyses.sound().axis;
        let (pitch, duration) = (
            tier(&axis, from_js(pitch)?),
            tier(&axis, from_js(duration)?),
        );
        let sound = analyses
            .resynthesise(&settings, &pitch, &duration)
            .map_err(failure)?;
        self.add_exact(new_id, sound)
    }

    #[wasm_bindgen(js_name = pitchPoints)]
    pub fn pitch_points(&mut self, id: u32, settings: JsValue, stylise: Option<f64>) -> JsResult {
        let settings: PitchSettings = from_js(settings)?;
        let mut tier = self.analyses(id)?.pitch_tier(&settings).map_err(failure)?;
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
