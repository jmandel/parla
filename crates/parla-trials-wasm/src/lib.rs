//! WebAssembly bindings of parla-trials. Two classes for two kinds of worker (web/src/trials/engine/worker.ts): one `Desk`
//! knows the session but keeps no recordings; each `Bench` keeps the recordings of some trials and does the computing.
//! Errors are messages for the user.
use js_sys::{Array, Float32Array, Float64Array, Function, Object, Reflect, Uint8Array};
use parla_core::{
    spectrogram::{self, SpectrogramSettings},
    textgrid, Error, Sampled, Sound,
};
use parla_trials::{
    export,
    fixes::{self, FixKind},
    mat::Value,
    review::{self, Expected},
    session::{Session, Settings, TrialSettings, Voice, VowelSettings},
    trial::{Evidence, Measurement, Summary, Trial},
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{collections::BTreeMap, io::Read};
use wasm_bindgen::prelude::*;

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

/// By way of JSON, both ways: the settings have objects whose keys are numbers, and browsers are quick at it.
fn to_js(value: &impl Serialize) -> JsResult {
    let json = serde_json::to_string(value)?;
    js_sys::JSON::parse(&json).map_err(|_| JsError::new("JSON"))
}

fn parse<T: DeserializeOwned>(json: &str) -> Result<T, JsError> {
    Ok(serde_json::from_str(json)?)
}

fn object(fields: impl IntoIterator<Item = (&'static str, JsValue)>) -> JsResult {
    let object = Object::new();
    for (key, value) in fields {
        Reflect::set(&object, &key.into(), &value).map_err(|_| JsError::new("object"))?;
    }
    Ok(object.into())
}

/// A file that JavaScript reads in parts: `read(position, length)` returns a Uint8Array, shorter at the end.
struct JsFile<'a> {
    read: &'a Function,
    position: f64,
    part: Vec<u8>,
    used: usize,
}

const PART: f64 = (1 << 20) as f64;

impl Read for JsFile<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.used == self.part.len() {
            let arguments = (&self.position.into(), &PART.into());
            let part = self
                .read
                .call2(&JsValue::NULL, arguments.0, arguments.1)
                .map_err(|e| {
                    std::io::Error::other(
                        e.as_string()
                            .unwrap_or_else(|| "the browser refused it".into()),
                    )
                })?;
            self.part = Uint8Array::new(&part).to_vec();
            self.position += self.part.len() as f64;
            self.used = 0;
        }
        let n = buffer.len().min(self.part.len() - self.used);
        buffer[..n].copy_from_slice(&self.part[self.used..self.used + n]);
        self.used += n;
        Ok(n)
    }
}

fn js_file(read: &Function) -> JsFile<'_> {
    JsFile {
        read,
        position: 0.0,
        part: Vec::new(),
        used: 0,
    }
}

/// `each(trial, expected trials, samples, sampling rate)`
fn hand_over(each: &Function) -> impl FnMut(usize, usize, Vec<f64>, f64) + '_ {
    move |trial, expected, samples, rate| {
        let arguments = Array::of4(
            &trial.into(),
            &expected.into(),
            &Float64Array::from(&samples[..]).into(),
            &rate.into(),
        );
        let _ = each.apply(&JsValue::NULL, &arguments);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TrialInfo<'a> {
    trial: usize,
    word: &'a str,
    vowel: &'a str,
    duration: f64,
    problem: Option<&'a str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionInfo<'a> {
    participant: Option<&'a str>,
    experiment: Option<&'a str>,
    date: Option<&'a str>,
    voice: Option<Voice>,
    sample_rate: f64,
    trials: Vec<TrialInfo<'a>>,
    simulated: Option<&'a str>,
    warnings: &'a [String],
    already_checked: Vec<usize>,
    stimulus: Option<f64>,
}

/// A measurement with what only the engine needs.
#[derive(Serialize, Deserialize)]
struct Full {
    measurement: Measurement,
    evidence: Evidence,
}

#[wasm_bindgen]
#[derive(Default)]
pub struct Desk {
    session: Session,
    desk: review::Desk,
}

#[wasm_bindgen]
impl Desk {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Desk {
        Desk::default()
    }

    #[wasm_bindgen(js_name = readExperiment)]
    pub fn read_experiment(&mut self, read: &Function) -> Result<(), JsError> {
        self.session.read_experiment(js_file(read)).map_err(failure)
    }

    #[wasm_bindgen(js_name = readParameters)]
    pub fn read_parameters(&mut self, read: &Function) -> Result<(), JsError> {
        self.session.read_parameters(js_file(read)).map_err(failure)
    }

    #[wasm_bindgen(js_name = readTrial)]
    pub fn read_trial(&mut self, trial: usize, read: &Function) -> Result<(), JsError> {
        self.session
            .read_trial(trial, js_file(read))
            .map_err(failure)
    }

    #[wasm_bindgen(js_name = readSimulation)]
    pub fn read_simulation(&mut self, text: &str) -> Result<(), JsError> {
        self.session.read_simulation(text).map_err(failure)
    }

    /// `numbers`: trial by name of the recording, as JSON.
    #[wasm_bindgen(js_name = readTable)]
    pub fn read_table(&mut self, text: &str, numbers: &str) -> Result<(), JsError> {
        let numbers: BTreeMap<String, usize> = parse(numbers)?;
        self.session.read_table(text, &numbers).map_err(failure)
    }

    #[wasm_bindgen(js_name = readTextGrid)]
    pub fn read_textgrid(&mut self, trial: usize, bytes: &[u8]) -> Result<(), JsError> {
        let grid = textgrid::parse(bytes).map_err(failure)?;
        self.session.read_textgrid(trial, &grid);
        Ok(())
    }

    /// data.mat, or a file of temp_trials/ with its number.
    #[wasm_bindgen(js_name = readRecordings)]
    pub fn read_recordings(
        &mut self,
        trial: Option<usize>,
        read: &Function,
        each: &Function,
    ) -> Result<(), JsError> {
        self.session
            .read_recordings(js_file(read), trial, &mut hand_over(each))
            .map_err(failure)
    }

    /// A sound file; channels are averaged.
    #[wasm_bindgen(js_name = readSound)]
    pub fn read_sound(
        &mut self,
        trial: usize,
        expected: usize,
        bytes: &[u8],
        each: &Function,
    ) -> Result<(), JsError> {
        let sound = parla_core::audio::decode(bytes).map_err(failure)?.to_mono();
        let rate = sound.sample_rate().round();
        let samples = sound.channels.into_iter().next().unwrap_or_default();
        self.session
            .add_recording(trial, expected, samples, rate, &mut hand_over(each))
            .map_err(failure)
    }

    /// After the last file.
    pub fn finish(&mut self) -> JsResult {
        self.session.finish().map_err(failure)?;
        self.desk = review::Desk::new(std::mem::take(&mut self.session));
        let s = &self.desk.session;
        let text = |t: &'_ Option<String>| t.clone();
        let (participant, experiment, date) =
            (text(&s.participant), text(&s.experiment), text(&s.date));
        let info = SessionInfo {
            participant: participant.as_deref(),
            experiment: experiment.as_deref(),
            date: date.as_deref(),
            voice: s.voice,
            sample_rate: s
                .trials
                .iter()
                .map(|t| t.rate)
                .find(|r| *r > 0.0)
                .unwrap_or(0.0),
            trials: s
                .trials
                .iter()
                .map(|t| TrialInfo {
                    trial: t.number,
                    word: &t.word,
                    vowel: &t.vowel,
                    duration: if t.rate > 0.0 {
                        t.samples as f64 / t.rate
                    } else {
                        0.0
                    },
                    problem: t.problem.as_deref(),
                })
                .collect(),
            simulated: s.simulated.as_deref(),
            warnings: &s.warnings,
            already_checked: s
                .trials
                .iter()
                .filter(|t| t.params.is_some())
                .map(|t| t.number)
                .collect(),
            stimulus: s.stimulus_duration,
        };
        to_js(&info)
    }

    pub fn settings(&self) -> JsResult {
        to_js(&self.desk.session.settings())
    }

    pub fn conditions(&self) -> JsResult {
        let trials = &self.desk.session.trials;
        let texts = |f: fn(&parla_trials::session::Trial) -> &str| -> Array {
            trials.iter().map(|t| JsValue::from_str(f(t))).collect()
        };
        let part = |f: fn(f64) -> f64| -> Array {
            let value =
                |t: &parla_trials::session::Trial| t.shift.map(|(size, angle)| size * f(angle));
            trials
                .iter()
                .map(|t| value(t).map_or(JsValue::NULL, JsValue::from))
                .collect()
        };
        object([
            ("condition", texts(|t| &t.condition).into()),
            ("shift", texts(|t| &t.shift_name).into()),
            ("shiftF1", part(f64::cos).into()),
            ("shiftF2", part(f64::sin).into()),
        ])
    }

    pub fn planted(&self) -> JsResult {
        let session = &self.desk.session;
        if session.simulated.is_none() {
            return Ok(JsValue::NULL);
        }
        to_js(
            &session
                .planted
                .iter()
                .filter(|p| !p.what.is_empty())
                .collect::<Vec<_>>(),
        )
    }

    #[wasm_bindgen(js_name = addSummary)]
    pub fn add_summary(&mut self, summary: &str) -> Result<(), JsError> {
        self.desk.add_summary(parse(summary)?);
        Ok(())
    }

    /// A list.
    #[wasm_bindgen(js_name = addMeasurements)]
    pub fn add_measurements(&mut self, measurements: &str) -> Result<(), JsError> {
        for full in parse::<Vec<Full>>(measurements)? {
            self.desk.add_measurement(Measurement {
                evidence: full.evidence,
                ..full.measurement
            });
        }
        Ok(())
    }

    #[wasm_bindgen(js_name = suggestOrder)]
    pub fn suggest_order(&self, vowel: &str, settings: &str) -> JsResult {
        to_js(&self.desk.suggest_order(vowel, &parse(settings)?))
    }

    /// What `Bench.view` needs to know about the other trials, as JSON.
    pub fn context(&self, trial: usize, settings: &str) -> Result<String, JsError> {
        let settings: Settings = parse(settings)?;
        let context = Context {
            expected: self.desk.expected_of(trial, &settings),
            doubts: self.desk.doubts_of(trial, &settings),
        };
        Ok(serde_json::to_string(&context)?)
    }

    pub fn review(&self, settings: &str) -> JsResult {
        to_js(&self.desk.review(&parse(settings)?))
    }

    /// Which of the vowels' orders and thresholds came with the files, so that nothing suggested replaces them.
    #[wasm_bindgen(js_name = vowelsFromFiles)]
    pub fn vowels_from_files(&self) -> JsResult {
        let s = &self.desk.session;
        let has = |t: &&parla_trials::session::Trial| {
            t.params
                .as_ref()
                .and_then(|p| p.at(&["sigproc_params", "nlpc"]))
                .is_some()
        };
        let mut vowels: Vec<&str> = s
            .trials
            .iter()
            .filter(has)
            .map(|t| t.vowel.as_str())
            .collect();
        if s.params.is_some() {
            vowels.extend(s.trials.iter().map(|t| t.vowel.as_str()));
        }
        vowels.sort_unstable();
        vowels.dedup();
        to_js(&vowels)
    }

    /// `trialparams` for `Bench.export`.
    #[wasm_bindgen(js_name = trialParameters)]
    pub fn trial_parameters(&self, trial: usize, settings: &str) -> Result<Vec<u8>, JsError> {
        let params = export::trial_parameters(&self.desk.session, trial, &parse(settings)?);
        Ok(export::pack(&params.unwrap_or_else(Value::empty)))
    }

    /// The file of a trial that has no recording: `{file, row}`.
    #[wasm_bindgen(js_name = emptyTrial)]
    pub fn empty_trial(&self, params: &[u8], created: &str) -> JsResult {
        let (file, row) =
            export::empty_trial_file(&export::unpack(params).map_err(failure)?, created);
        file_and_row(&file, &row)
    }

    #[wasm_bindgen(js_name = parameterFile)]
    pub fn parameter_file(&self, settings: &str, created: &str) -> Result<Vec<u8>, JsError> {
        Ok(export::parameter_file(
            &self.desk.session,
            &parse(settings)?,
            created,
        ))
    }

    /// dataVals.mat; `rows` are those of the trials' files, in the order of the trials.
    #[wasm_bindgen(js_name = dataValuesFile)]
    pub fn data_values_file(
        &self,
        settings: &str,
        rows: Vec<Uint8Array>,
        created: &str,
    ) -> Result<Vec<u8>, JsError> {
        let rows: Result<Vec<Value>, JsError> = rows
            .iter()
            .map(|r| export::unpack(&r.to_vec()).map_err(failure))
            .collect();
        Ok(export::data_values_file(
            &self.desk,
            &parse(settings)?,
            rows?,
            created,
        ))
    }

    pub fn table(&self, settings: &str) -> Result<String, JsError> {
        Ok(export::table(&self.desk, &parse(settings)?))
    }
}

fn file_and_row(file: &[u8], row: &Value) -> JsResult {
    object([
        ("file", Uint8Array::from(file).into()),
        ("row", Uint8Array::from(&export::pack(row)[..]).into()),
    ])
}

#[derive(Serialize, Deserialize)]
struct Context {
    expected: Expected,
    doubts: Vec<review::Doubt>,
}

#[derive(Deserialize)]
struct How {
    voice: Option<Voice>,
    used: VowelSettings,
    own: TrialSettings,
    stimulus: Option<f64>,
}

/// Keeps some of the trials and computes.
#[wasm_bindgen]
#[derive(Default)]
pub struct Bench {
    trials: BTreeMap<usize, Trial>,
}

/// Peaks in a sketch.
const SKETCH: usize = 60;

#[wasm_bindgen]
impl Bench {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Bench {
        Bench::default()
    }

    /// Takes in a trial and analyses it: `{sketch: TrialSketch, summary, measured}`; the last two are JSON for the desk.
    /// `how` is JSON: `{voice, used, own, stimulus}`.
    pub fn analyse(&mut self, trial: usize, samples: Vec<f64>, rate: f64, how: &str) -> JsResult {
        let how: How = parse(how)?;
        let mut t = Trial::new(trial, samples, rate, how.stimulus);
        let summary: Summary = t.summary(&how.used, how.voice).map_err(failure)?;
        let measured = full(t.measure(&how.used, &how.own).map_err(failure)?)?;
        let sound = sound(&t)?;
        let mut peaks = Vec::with_capacity(2 * SKETCH);
        let (from, to) = (t.edges.from * rate, t.edges.to * rate);
        for i in 0..SKETCH {
            let at = |i: usize| (from + (to - from) * i as f64 / SKETCH as f64) as usize;
            let part = t
                .samples
                .get(at(i)..at(i + 1).min(t.samples.len()))
                .unwrap_or(&[]);
            let (low, high) = part
                .iter()
                .fold((0.0f64, 0.0f64), |(a, b), x| (a.min(*x), b.max(*x)));
            peaks.extend([low as f32, high as f32]);
        }
        let sketch = object([
            ("trial", trial.into()),
            ("sound", sound),
            ("peaks", Float32Array::from(&peaks[..]).into()),
        ])?;
        self.trials.insert(trial, t);
        object([
            ("sketch", sketch),
            ("summary", serde_json::to_string(&summary)?.into()),
            ("measured", measured.into()),
        ])
    }

    fn trial(&mut self, trial: usize) -> Result<&mut Trial, JsError> {
        self.trials
            .get_mut(&trial)
            .ok_or_else(|| JsError::new("This trial has no usable recording."))
    }

    /// JSON for `Desk.addSummary`, for another voice.
    pub fn summary(&mut self, trial: usize, voice: &str, used: &str) -> Result<String, JsError> {
        let used = parse(used)?;
        let summary = self.trial(trial)?.summary(&used, parse(voice)?);
        Ok(serde_json::to_string(&summary.map_err(failure)?)?)
    }

    /// JSON for `Desk.addMeasurements`.
    pub fn measure(&mut self, trial: usize, used: &str, own: &str) -> Result<String, JsError> {
        let (used, own) = (parse(used)?, parse(own)?);
        full(self.trial(trial)?.measure(&used, &own).map_err(failure)?)
    }

    pub fn preview(&mut self, trial: usize, used: &str, own: &str) -> JsResult {
        let (used, own) = (parse(used)?, parse(own)?);
        let t = self.trial(trial)?;
        measured_with_tracks(t, &used, &own)
    }

    /// `context` comes from the desk.
    pub fn view(&mut self, trial: usize, used: &str, own: &str, context: &str) -> JsResult {
        let (used, own): (VowelSettings, TrialSettings) = (parse(used)?, parse(own)?);
        let context: Context = parse(context)?;
        let t = self.trial(trial)?;
        let measurement = t.measure(&used, &own).map_err(failure)?;
        let found = if context.doubts.is_empty() || measurement.bad {
            Vec::new()
        } else {
            fixes::propose(t, &used, &own, &context.expected, &context.doubts)
        };
        let list = Array::new();
        for fix in &found {
            let mut with = used;
            with.threshold = fix.settings.threshold.unwrap_or(with.threshold);
            with.preemph = fix.settings.preemph.unwrap_or(with.preemph);
            let kind = match fix.kind {
                FixKind::Preemph => "preemph",
                FixKind::Edges => "edges",
                FixKind::Threshold => "threshold",
                FixKind::Bad => "bad",
            };
            list.push(&object([
                ("kind", kind.into()),
                ("reason", fix.reason.as_str().into()),
                ("resolves", fix.resolves.into()),
                ("settings", to_js(&fix.settings)?),
                ("measurement", to_js(&fix.measurement)?),
                (
                    "tracks",
                    tracks(
                        t,
                        &with,
                        &[with.nlpc],
                        fix.measurement.onset.zip(fix.measurement.offset),
                    )?,
                ),
                ("score", fix.score.into()),
            ])?);
        }
        // One value per millisecond.
        let step = (t.rate / 1000.0).round().max(1.0) as usize;
        let amplitude: Vec<f32> = t
            .amplitude
            .iter()
            .step_by(step)
            .map(|a| *a as f32)
            .collect();
        let axis = Sampled {
            xmin: 0.0,
            xmax: t.duration(),
            nx: amplitude.len(),
            dx: step as f64 / t.rate,
            x1: 0.0,
        };
        object([
            ("measurement", to_js(&measurement)?),
            ("tracks", tracks(t, &used, &[used.nlpc], None)?),
            (
                "amplitude",
                object([
                    ("axis", to_js(&axis)?),
                    ("values", Float32Array::from(&amplitude[..]).into()),
                ])?,
            ),
            ("sound", sound(t)?),
            ("doubts", to_js(&context.doubts)?),
            ("fixes", list.into()),
        ])
    }

    pub fn orders(&mut self, trial: usize, used: &str, orders: Vec<usize>) -> JsResult {
        let used = parse(used)?;
        tracks(self.trial(trial)?, &used, &orders, None)
    }

    pub fn spectrogram(&mut self, trial: usize) -> JsResult {
        let t = self.trial(trial)?;
        let sound = Sound::new(t.rate, vec![t.samples.clone()]);
        let settings = SpectrogramSettings::default();
        let s = spectrogram::analyse(&sound, &settings).map_err(failure)?;
        let db: Vec<f32> = s
            .power
            .iter()
            .map(|p| (10.0 * (p / 4e-10).log10()) as f32)
            .collect();
        object([
            ("time", to_js(&s.time)?),
            ("frequency", to_js(&s.frequency)?),
            ("db", Float32Array::from(&db[..]).into()),
        ])
    }

    /// `{file, row}`: trials/<n>.mat, and the trial's part of dataVals.
    pub fn export(
        &mut self,
        trial: usize,
        used: &str,
        own: &str,
        params: &[u8],
        created: &str,
    ) -> JsResult {
        let (used, own) = (parse(used)?, parse(own)?);
        let params = export::unpack(params).map_err(failure)?;
        let t = self.trial(trial)?;
        let (file, row) = export::trial_file(t, &used, &own, &params, created).map_err(failure)?;
        file_and_row(&file, &row)
    }
}

fn full(measurement: Measurement) -> Result<String, JsError> {
    let evidence = measurement.evidence.clone();
    Ok(serde_json::to_string(&Full {
        measurement,
        evidence,
    })?)
}

fn sound(t: &Trial) -> JsResult {
    object([("from", t.edges.from.into()), ("to", t.edges.to.into())])
}

fn measured_with_tracks(t: &mut Trial, used: &VowelSettings, own: &TrialSettings) -> JsResult {
    let measurement = t.measure(used, own).map_err(failure)?;
    object([
        ("measurement", to_js(&measurement)?),
        ("tracks", tracks(t, used, &[used.nlpc], None)?),
    ])
}

fn tracks(
    t: &mut Trial,
    used: &VowelSettings,
    orders: &[usize],
    part: Option<(f64, f64)>,
) -> JsResult {
    let drawn = t
        .draw(used, orders, part.map(<[f64; 2]>::from))
        .map_err(failure)?;
    let row = |n: usize| Float32Array::from(&drawn.formants[n][..]).into();
    object([
        ("axis", to_js(&drawn.axis)?),
        ("orders", to_js(&drawn.orders)?),
        ("f1", row(0)),
        ("f2", row(1)),
        ("f3", row(2)),
    ])
}
