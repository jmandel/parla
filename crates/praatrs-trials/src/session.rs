//! What a session's files say: who said which word when, and the work done on it so far.
use crate::{
    free_speech,
    mat::{self, Event, Limits, Value, Wanted},
    wave_viewer::{Window, HIGHEST_ORDER, LOWEST_ORDER, STANDARD_THRESHOLD},
    Error, Result,
};
use praatrs_core::textgrid::{AnnotationTier, TextGrid};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io::Read};

/// Trials beyond this number are taken for damage. Real sessions have a few thousand at most.
const MAX_TRIALS: usize = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Voice {
    Male,
    Female,
    Child,
}

/// The settings that all trials of a vowel share.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VowelSettings {
    pub nlpc: usize,
    pub threshold: f64,
    pub preemph: f64,
    pub window: Window,
}

impl Default for VowelSettings {
    /// `get_sigproc_defaults`, except for the window, which the lab's manual asks to change.
    fn default() -> Self {
        VowelSettings {
            nlpc: 13,
            threshold: STANDARD_THRESHOLD,
            preemph: 0.0,
            window: Window::MoreNarrowband,
        }
    }
}

/// What is `None` follows the vowel.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TrialSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bad: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub onset: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preemph: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nlpc: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
}

/// Every decision about a session; `Settings` in types.ts.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub voice: Option<Voice>,
    pub vowels: BTreeMap<String, VowelSettings>,
    #[serde(default)]
    pub trials: BTreeMap<usize, TrialSettings>,
}

impl Settings {
    pub fn trial(&self, trial: usize) -> TrialSettings {
        self.trials.get(&trial).copied().unwrap_or_default()
    }

    /// The settings of a trial with its vowel's filled in.
    pub fn used(&self, trial: usize, vowel: &str) -> VowelSettings {
        let mut used = self.vowels.get(vowel).copied().unwrap_or_default();
        let own = self.trial(trial);
        used.nlpc = own.nlpc.unwrap_or(used.nlpc);
        used.nlpc = used.nlpc.clamp(LOWEST_ORDER, HIGHEST_ORDER);
        used.threshold = own.threshold.unwrap_or(used.threshold);
        used.preemph = own.preemph.unwrap_or(used.preemph);
        used
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Trial {
    /// From 1; the lab's number.
    pub number: usize,
    pub word: String,
    pub vowel: String,
    pub condition: String,
    pub shift_name: String,
    /// Magnitude (mel) and angle (radians; 0 = F1 up).
    pub shift: Option<(f64, f64)>,
    /// `trialparams` of trials/<n>.mat, kept so that fields that are not understood survive.
    pub params: Option<Value>,
    pub samples: usize,
    pub rate: f64,
    pub problem: Option<String>,
}

/// One planted error of a simulated session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Planted {
    pub trial: usize,
    /// "" for a trial without an error.
    #[serde(default)]
    pub what: String,
    #[serde(default)]
    pub f1: Option<f64>,
    #[serde(default)]
    pub f2: Option<f64>,
    #[serde(default)]
    pub onset: Option<f64>,
    #[serde(default)]
    pub offset: Option<f64>,
    #[serde(default)]
    pub exclude: bool,
}

/// simulated.json beside expt.mat.
#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Simulation {
    simulated: String,
    #[serde(default)]
    trials: Vec<Planted>,
}

#[derive(Debug, Clone, Default)]
pub struct Session {
    pub participant: Option<String>,
    pub experiment: Option<String>,
    pub date: Option<String>,
    pub voice: Option<Voice>,
    /// Ascending by number.
    pub trials: Vec<Trial>,
    pub stimulus_duration: Option<f64>,
    pub simulated: Option<String>,
    pub planted: Vec<Planted>,
    pub warnings: Vec<String>,
    /// `sigproc_params` of wave_viewer_params.mat.
    pub params: Option<Value>,
    /// The original `expt`, for indices of words, vowels, colours and conditions in dataVals.
    pub expt: Option<Value>,
    /// Edges from TextGrids or tables, for trials without settings of their own.
    marks: BTreeMap<usize, TrialSettings>,
    /// By trial, from tables and TextGrids.
    named: BTreeMap<usize, Named>,
}

#[derive(Debug, Clone, Default)]
struct Named {
    word: String,
    vowel: String,
    condition: String,
}

fn format_error(message: impl Into<String>) -> Error {
    Error::Format {
        message: message.into(),
        line: None,
    }
}

fn read_variable(
    file: impl Read,
    name: &str,
    wanted: &dyn Fn(&[&str]) -> Wanted,
) -> Result<Option<Value>> {
    let mut found = None;
    let limits = Limits {
        kept: 1 << 28,
        ..Default::default()
    };
    let wanted = |path: &[&str]| match path {
        [variable] if *variable != name => Wanted::Skip,
        _ => wanted(path),
    };
    mat::read(file, limits, &wanted, &mut |event| {
        if let Event::Variable { value, .. } = event {
            found = Some(value);
        }
        Ok(())
    })?;
    Ok(found)
}

impl Session {
    /// expt.mat
    pub fn read_experiment(&mut self, file: impl Read) -> Result<()> {
        let expt = read_variable(file, "expt", &|_| Wanted::Keep)?
            .ok_or_else(|| format_error("expt.mat does not contain the variable expt."))?;
        let text = |name: &str| {
            expt.get(name)
                .and_then(Value::as_text)
                .filter(|t| !t.is_empty())
        };
        self.participant = text("snum");
        self.experiment = text("name");
        self.date = text("date");
        self.voice = match text("gender").unwrap_or_default().to_lowercase().as_str() {
            "male" | "m" => Some(Voice::Male),
            "female" | "f" => Some(Voice::Female),
            _ => None,
        };
        self.stimulus_duration = expt
            .at(&["timing", "stimdur"])
            .and_then(Value::as_number)
            .filter(|d| *d > 0.0);

        let words = per_trial(&expt, "listWords", "allWords", "words");
        let mut vowels = per_trial(&expt, "listVowels", "allVowels", "vowels");
        // Experiments whose items are not single vowels say so; then every word is a group of its own.
        let ignored = expt.get("bIgnoreVowels").and_then(Value::as_number) == Some(1.0);
        if ignored || vowels.iter().all(|v| v == "null") {
            vowels.clear();
        }
        let conditions = per_trial(&expt, "listConds", "allConds", "conds");
        let shifts = per_trial(&expt, "listShiftNames", "allShiftNames", "shiftNames");
        let numbers = |name: &str| expt.get(name).and_then(Value::as_numbers).unwrap_or(&[]);
        let (mut sizes, angles) = (numbers("shiftMags"), numbers("shiftAngles"));
        // Shifts that depend on the vowel's place in the vowel plane are not in these lists, which are then all 0.
        let by_place = numbers("shiftScaleFact").iter().any(|s| *s != 0.0);
        if by_place && sizes.iter().all(|s| *s == 0.0) {
            sizes = &[];
        }
        let stated = expt
            .get("ntrials")
            .and_then(Value::as_number)
            .unwrap_or(0.0);
        let lists = words.len().max(vowels.len()).max(conditions.len());
        let count = if lists > 0 {
            lists
        } else {
            stated.max(0.0) as usize
        };
        if count > MAX_TRIALS {
            return Err(format_error(
                "expt.mat lists an impossible number of trials.",
            ));
        }
        let get = |list: &[String], i: usize| list.get(i).cloned().unwrap_or_default();
        self.trials = (0..count)
            .map(|i| Trial {
                number: i + 1,
                word: get(&words, i),
                vowel: get(&vowels, i),
                condition: get(&conditions, i),
                shift_name: get(&shifts, i),
                shift: sizes
                    .get(i)
                    .map(|s| (*s, angles.get(i).copied().unwrap_or(0.0))),
                ..Default::default()
            })
            .collect();
        self.expt = Some(expt);
        Ok(())
    }

    /// wave_viewer_params.mat
    pub fn read_parameters(&mut self, file: impl Read) -> Result<()> {
        self.params = read_variable(file, "sigproc_params", &|_| Wanted::Keep)?;
        Ok(())
    }

    /// trials/<n>.mat, without the tracks, which are computed again.
    pub fn read_trial(&mut self, number: usize, file: impl Read) -> Result<()> {
        let params = read_variable(file, "trialparams", &|_| Wanted::Keep)?;
        self.trial_mut(number)?.params = params;
        Ok(())
    }

    /// data.mat, or one file of temp_trials/ if `number` is given. `each` gets the recordings as they are found, at full
    /// scale 1, with their sampling rate.
    pub fn read_recordings(
        &mut self,
        file: impl Read,
        number: Option<usize>,
        each: &mut dyn FnMut(usize, usize, Vec<f64>, f64),
    ) -> Result<()> {
        let limits = Limits::default();
        let mut found = false;
        // In some experiments what Audapter returned is a field of its own, as in data.dataOut.signalIn.
        let wanted = |path: &[&str]| match path {
            ["data"] => Wanted::OneByOne,
            ["data", "signalIn" | "word"] | ["data", _, "signalIn"] => Wanted::Keep,
            ["data", _] | ["data", _, "params"] => Wanted::IfStruct,
            [.., "sr" | "fs" | "sRate"] => Wanted::Keep,
            _ => Wanted::Skip,
        };
        let mut last_rate = 0.0;
        mat::read(file, limits, &wanted, &mut |event| {
            let Event::Element {
                index,
                count,
                mut value,
                ..
            } = event
            else {
                return Ok(());
            };
            found = true;
            if count > MAX_TRIALS {
                return Err(format_error("data.mat has an impossible number of trials."));
            }
            let number = number.unwrap_or(index + 1);
            let word = value.get("word").and_then(Value::as_text);
            let returned = audapter_output(&mut value);
            let number_at = |v: &Value, name: &str| {
                let rate = v.at(&["params", name]).and_then(Value::as_number);
                rate.filter(|r| (1000.0..=400_000.0).contains(r))
            };
            let rate = ["fs", "sr", "sRate"]
                .iter()
                .find_map(|name| number_at(&returned, name).or_else(|| number_at(&value, name)));
            // Trials without a recording often lack its rate too.
            let rate = rate.unwrap_or(last_rate);
            last_rate = rate;
            let mut returned = returned;
            let samples = take_signal(&mut returned);
            if let Some(word) = word {
                let trial = self.trial_mut(number)?;
                if trial.word.is_empty() {
                    trial.word = word;
                }
            }
            self.add_recording(number, count, samples, rate, each)
        })?;
        if found {
            Ok(())
        } else {
            Err(format_error(
                "The file does not contain the variable data with recordings.",
            ))
        }
    }

    /// A recording that was found, whatever its source.
    pub fn add_recording(
        &mut self,
        number: usize,
        expected: usize,
        samples: Vec<f64>,
        rate: f64,
        each: &mut dyn FnMut(usize, usize, Vec<f64>, f64),
    ) -> Result<()> {
        let trial = self.trial_mut(number)?;
        trial.samples = samples.len();
        trial.rate = rate;
        trial.problem = if samples.is_empty() {
            Some("There is no recording.".to_string())
        } else if rate <= 0.0 {
            Some("The sampling rate is missing.".to_string())
        } else if samples.iter().any(|x| !x.is_finite()) {
            Some("The recording is damaged.".to_string())
        } else if samples.iter().all(|x| *x == samples[0]) {
            Some("The recording is silent.".to_string())
        } else if (samples.len() as f64) < 0.05 * rate {
            Some("The recording is too short.".to_string())
        } else {
            None
        };
        if trial.problem.is_none() {
            each(number, expected, samples, rate);
        }
        Ok(())
    }

    /// simulated.json: that the session is simulated, and what was planted.
    pub fn read_simulation(&mut self, file: &str) -> Result<()> {
        let simulation: Simulation = serde_json::from_str(file)
            .map_err(|e| format_error(format!("simulated.json cannot be read: {e}")))?;
        self.simulated = Some(simulation.simulated);
        self.planted = simulation.trials;
        Ok(())
    }

    /// A table with a header row. Known columns: trial or file (name of the recording), word, vowel, condition, onset, offset.
    /// `numbers` gives the trial of a file name without its ending.
    pub fn read_table(&mut self, text: &str, numbers: &BTreeMap<String, usize>) -> Result<()> {
        let mut rows = table(text).into_iter();
        let header: Vec<String> = rows
            .next()
            .unwrap_or_default()
            .iter()
            .map(|h| h.trim().to_lowercase())
            .collect();
        let column = |names: &[&str]| header.iter().position(|h| names.contains(&h.as_str()));
        let trial = column(&["trial", "token", "number"]);
        let file = column(&["file", "filename", "wav", "recording", "name"]);
        let columns = [
            column(&["word"]),
            column(&["vowel"]),
            column(&["condition", "cond", "phase"]),
            column(&["onset", "start"]),
            column(&["offset", "end"]),
        ];
        if trial.is_none() && file.is_none() {
            return Err(format_error(
                "The table needs a header row with a column \"trial\" or \"file\", and best also \"word\" and \"vowel\".",
            ));
        }
        for row in rows {
            let get = |c: Option<usize>| c.and_then(|c| row.get(c)).map_or("", |s| s.trim());
            let name = get(file).rsplit(['/', '\\']).next().unwrap_or("");
            let name = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
            let number = get(trial)
                .parse()
                .ok()
                .or_else(|| numbers.get(name).copied());
            let Some(number) = number.filter(|n| (1..=MAX_TRIALS).contains(n)) else {
                continue;
            };
            let named = Named {
                word: get(columns[0]).to_string(),
                vowel: get(columns[1]).to_string(),
                condition: get(columns[2]).to_string(),
            };
            self.named.insert(number, named);
            let time = |c: Option<usize>| get(c).parse::<f64>().ok().filter(|t| *t >= 0.0);
            self.mark(number, time(columns[3]), time(columns[4]));
        }
        Ok(())
    }

    /// The labels of one recording. A tier whose name begins with "word" gives the word, one that begins with "vowel" the vowel and
    /// its edges; failing that, the first labelled interval of the last tier does both.
    pub fn read_textgrid(&mut self, number: usize, grid: &TextGrid) {
        let tier = |prefix: &str| {
            grid.tiers.iter().find_map(|t| match t {
                AnnotationTier::Intervals { name, intervals }
                    if name.to_lowercase().starts_with(prefix) =>
                {
                    intervals.iter().find(|i| !i.text.trim().is_empty())
                }
                _ => None,
            })
        };
        let last = || {
            grid.tiers.iter().rev().find_map(|t| match t {
                AnnotationTier::Intervals { intervals, .. } => {
                    intervals.iter().find(|i| !i.text.trim().is_empty())
                }
                _ => None,
            })
        };
        let (word, vowel) = (tier("word"), tier("vowel"));
        let named = self.named.entry(number).or_default();
        if let Some(word) = word.or(if vowel.is_none() { last() } else { None }) {
            named.word = word.text.trim().to_string();
        }
        if let Some(vowel) = vowel {
            named.vowel = vowel.text.trim().to_string();
            self.mark(number, Some(vowel.start), Some(vowel.end));
        }
    }

    fn mark(&mut self, number: usize, onset: Option<f64>, offset: Option<f64>) {
        if let (Some(onset), Some(offset)) = (onset, offset) {
            if offset > onset {
                let mark = self.marks.entry(number).or_default();
                (mark.onset, mark.offset) = (Some(onset), Some(offset));
            }
        }
    }

    fn trial_mut(&mut self, number: usize) -> Result<&mut Trial> {
        if !(1..=MAX_TRIALS).contains(&number) {
            return Err(format_error("A trial has an impossible number."));
        }
        let at = match self.trials.binary_search_by_key(&number, |t| t.number) {
            Ok(at) => at,
            Err(at) => {
                let trial = Trial {
                    number,
                    ..Default::default()
                };
                self.trials.insert(at, trial);
                at
            }
        };
        Ok(&mut self.trials[at])
    }

    /// Call it when all files are read: drops trials that were planned but not recorded, and fills in names.
    pub fn finish(&mut self) -> Result<()> {
        for (number, named) in std::mem::take(&mut self.named) {
            if let Ok(at) = self.trials.binary_search_by_key(&number, |t| t.number) {
                let t = &mut self.trials[at];
                for (own, new) in [
                    (&mut t.word, named.word),
                    (&mut t.vowel, named.vowel),
                    (&mut t.condition, named.condition),
                ] {
                    if !new.is_empty() {
                        *own = new;
                    }
                }
            }
        }
        let last = self.trials.iter().rposition(|t| t.samples > 0);
        let Some(last) = last else {
            return Err(format_error("No recordings were found in this session."));
        };
        let planned = self.trials.len();
        self.trials.truncate(last + 1);
        if planned > self.trials.len() {
            self.warnings.push(format!(
                "The experiment planned {planned} trials; {} were recorded.",
                self.trials.len()
            ));
        }
        for t in &mut self.trials {
            if t.samples == 0 && t.problem.is_none() {
                t.problem = Some("There is no recording.".to_string());
            }
            if t.vowel.is_empty() {
                t.vowel = t.word.to_uppercase();
            }
        }
        let count = |f: &dyn Fn(&&Trial) -> bool| self.trials.iter().filter(f).count();
        let without = count(&|t| t.problem.is_some());
        let unnamed = count(&|t| t.word.is_empty());
        let sentences = count(&|t| t.word.split_whitespace().count() > 2);
        if sentences > 0 {
            self.warnings.push(format!(
                "{sentences} trials are phrases or sentences. This page measures one vowel in each trial, the loudest; set the marks yourself if you mean another."
            ));
        }
        if without > 0 {
            self.warnings.push(match without {
                1 => "1 trial has no usable recording.".to_string(),
                n => format!("{n} trials have no usable recording."),
            });
        }
        if unnamed > 0 {
            self.warnings.push(match unnamed {
                1 => "The word is not known for 1 trial.".to_string(),
                n => format!(
                    "The word is not known for {n} trials; they are compared with each other as if it were one word."
                ),
            });
        }
        Ok(())
    }

    /// The work found in the files, else the lab's defaults.
    pub fn settings(&self) -> Settings {
        let standard = self
            .params
            .as_ref()
            .map_or_else(VowelSettings::default, |p| {
                parameters(p, VowelSettings::default())
            });
        // A session in which the first good trial has events with names of vowels uses the names throughout.
        let by_name = self
            .trials
            .iter()
            .filter_map(|t| t.params.as_ref())
            .find(|p| is_good(p) && !event_names(p).is_empty())
            .is_some_and(|p| event_names(p).iter().any(|n| free_speech::names_a_vowel(n)));

        let mut settings = Settings {
            voice: self.voice,
            ..Default::default()
        };
        let own = |t: &Trial| {
            let p = t.params.as_ref()?.get("sigproc_params")?;
            (!p.is_empty()).then(|| parameters(p, standard))
        };
        for t in &self.trials {
            if !settings.vowels.contains_key(&t.vowel) {
                let of_vowel = self.trials.iter().filter(|o| o.vowel == t.vowel);
                let usual = most_common(of_vowel.filter_map(own)).unwrap_or(standard);
                settings.vowels.insert(t.vowel.clone(), usual);
            }
        }
        for t in &self.trials {
            let mut s = self.marks.get(&t.number).copied().unwrap_or_default();
            if let Some(p) = &t.params {
                let usual = settings.vowels[&t.vowel];
                if let Some(own) = own(t) {
                    s.nlpc = (own.nlpc != usual.nlpc).then_some(own.nlpc);
                    s.threshold = (own.threshold != usual.threshold).then_some(own.threshold);
                    s.preemph = (own.preemph != usual.preemph).then_some(own.preemph);
                }
                if let Some((onset, offset)) = edges(p, by_name) {
                    (s.onset, s.offset) = (Some(onset), offset);
                }
                if !is_good(p) {
                    s.bad = Some(true);
                }
            }
            if s != TrialSettings::default() {
                settings.trials.insert(t.number, s);
            }
        }
        settings
    }
}

/// The struct with `signalIn`: the element of data itself, or a field of it.
fn audapter_output(element: &mut Value) -> Value {
    let Value::Struct(s) = element else {
        return Value::Skipped;
    };
    if !s.names.iter().any(|n| n == "signalIn") {
        let inner = s.values.iter_mut().find(|v| v.get("signalIn").is_some());
        if let Some(inner) = inner {
            return std::mem::replace(inner, Value::Skipped);
        }
    }
    std::mem::replace(element, Value::Skipped)
}

/// `signalIn` of one element of data, as full scale 1. Recordings may be stored as 16-bit integers.
fn take_signal(value: &mut Value) -> Vec<f64> {
    let Value::Struct(s) = value else {
        return Vec::new();
    };
    let Some(at) = s.names.iter().position(|n| n == "signalIn") else {
        return Vec::new();
    };
    match s.values.get_mut(at) {
        Some(Value::Numeric(a)) => {
            let mut samples = std::mem::take(&mut a.real);
            if a.class == mat::Class::Int16 {
                samples.iter_mut().for_each(|x| *x /= 32768.0);
            }
            samples
        }
        _ => Vec::new(),
    }
}

/// Names by trial: a cell array of them, or indices into a list of names.
fn per_trial(expt: &Value, list: &str, indices: &str, names: &str) -> Vec<String> {
    let names = expt
        .get(names)
        .and_then(Value::as_texts)
        .unwrap_or_default();
    match (
        expt.get(list),
        expt.get(indices).and_then(Value::as_numbers),
    ) {
        (Some(v @ Value::Cell { .. }), _) if !v.is_empty() => v.as_texts().unwrap_or_default(),
        (_, Some(indices)) => {
            let name = |i: &f64| names.get((*i as usize).wrapping_sub(1)).cloned();
            indices
                .iter()
                .map(|i| name(i).unwrap_or_default())
                .collect()
        }
        _ => Vec::new(),
    }
}

fn parameters(p: &Value, fallback: VowelSettings) -> VowelSettings {
    let number = |name: &str| {
        p.get(name)
            .and_then(Value::as_number)
            .filter(|x| x.is_finite())
    };
    VowelSettings {
        nlpc: number("nlpc").map_or(fallback.nlpc, |n| {
            n.clamp(LOWEST_ORDER as f64, HIGHEST_ORDER as f64) as usize
        }),
        threshold: number("ampl_thresh4voicing").unwrap_or(fallback.threshold),
        preemph: number("preemph").unwrap_or(fallback.preemph),
        window: p
            .get("ms_framespec_form")
            .and_then(Value::as_text)
            .and_then(|name| Window::from_name(&name))
            .unwrap_or(fallback.window),
    }
}

fn most_common(all: impl Iterator<Item = VowelSettings>) -> Option<VowelSettings> {
    let mut counts: Vec<(VowelSettings, usize)> = Vec::new();
    for s in all {
        match counts.iter_mut().find(|c| c.0 == s) {
            Some(c) => c.1 += 1,
            None => counts.push((s, 1)),
        }
    }
    let most = counts.iter().map(|c| c.1).max()?;
    counts.into_iter().find(|c| c.1 == most).map(|c| c.0)
}

fn is_good(params: &Value) -> bool {
    let good = params.at(&["event_params", "is_good_trial"]);
    good.and_then(Value::as_number) != Some(0.0)
}

fn event_names(params: &Value) -> Vec<String> {
    let names = params.at(&["event_params", "user_event_names"]);
    names.and_then(Value::as_texts).unwrap_or_default()
}

/// The vowel's edges from user events, as `gen_dataVals_from_wave_viewer` takes them; without a second event, the offset
/// follows from the threshold.
fn edges(params: &Value, by_name: bool) -> Option<(f64, Option<f64>)> {
    let times = params
        .at(&["event_params", "user_event_times"])?
        .as_numbers()?;
    let mut events: Vec<(f64, String)> = times
        .iter()
        .copied()
        .zip(
            event_names(params)
                .into_iter()
                .chain(std::iter::repeat(String::new())),
        )
        .filter(|e| e.0.is_finite())
        .collect();
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    if by_name {
        let first = events
            .iter()
            .position(|e| free_speech::names_a_vowel(&e.1))?;
        return Some((events[first].0, events.get(first + 1).map(|e| e.0)));
    }
    let last = events.last()?.0;
    Some((events[0].0, (events.len() > 1).then_some(last)))
}

/// Rows of cells; the separator is the one of tab, semicolon and comma that the first line has most of.
fn table(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let first = text.lines().next().unwrap_or("");
    let separator = ['\t', ';', ',']
        .into_iter()
        .max_by_key(|s| first.matches(*s).count())
        .unwrap_or(',');
    let (mut rows, mut row, mut cell) = (Vec::new(), Vec::new(), String::new());
    let mut quoted = false;
    let mut characters = text.chars().peekable();
    while let Some(c) = characters.next() {
        match c {
            '"' if quoted && characters.peek() == Some(&'"') => {
                characters.next();
                cell.push('"');
            }
            '"' => quoted = !quoted,
            _ if quoted => cell.push(c),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c if c == separator => row.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows.retain(|r| r.iter().any(|c| !c.trim().is_empty()));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_can_have_quotes_and_several_separators() {
        let rows = table("file;word\r\n\"a;1.wav\";\"say \"\"bed\"\"\"\n\nb.wav;dad");
        assert_eq!(
            rows,
            [
                vec!["file", "word"],
                vec!["a;1.wav", "say \"bed\""],
                vec!["b.wav", "dad"]
            ]
        );
    }

    #[test]
    fn edges_follow_the_labs_two_ways_of_reading_events() {
        let params = |times: Vec<f64>, names: &[&str]| {
            let names = names.iter().map(|n| Value::text(n)).collect();
            Value::structure(vec![(
                "event_params".into(),
                Value::structure(vec![
                    ("user_event_times".into(), Value::row(times)),
                    ("user_event_names".into(), Value::cells(names)),
                ]),
            )])
        };
        let p = params(vec![0.5, 0.2, 0.7], &["d", "EH", "end"]);
        assert_eq!(edges(&p, false), Some((0.2, Some(0.7))));
        assert_eq!(edges(&p, true), Some((0.2, Some(0.5))));
        assert_eq!(
            edges(&params(vec![0.5], &["uev1"]), false),
            Some((0.5, None))
        );
        assert_eq!(edges(&params(vec![], &[]), false), None);
    }

    #[test]
    fn a_table_and_labels_name_sound_files() {
        let mut session = Session::default();
        let numbers = BTreeMap::from([("bed_1".to_string(), 1), ("x".to_string(), 2)]);
        let table = "File,Word,Vowel,onset,offset\nsub/bed_1.wav,bed,EH,0.1,0.3\nx.wav,dad,,,\nother.wav,no,,,\n";
        session.read_table(table, &numbers).unwrap();
        let grid = "File type = \"ooTextFile\"\nObject class = \"TextGrid\"\n0 1 <exists> 1 \"IntervalTier\" \"vowel\" 0 1 3 0 0.4 \"\" 0.4 0.6 \"AE\" 0.6 1 \"\"";
        session.read_textgrid(2, &praatrs_core::textgrid::parse(grid.as_bytes()).unwrap());
        let mut found = Vec::new();
        for n in 1..=3 {
            let samples: Vec<f64> = (0..16000).map(|i| f64::from(i % 100) * 0.001).collect();
            let samples = if n == 3 { vec![0.0; 16000] } else { samples };
            session
                .add_recording(n, 3, samples, 16000.0, &mut |n, _, _, _| found.push(n))
                .unwrap();
        }
        session.finish().unwrap();
        assert_eq!(found, [1, 2]);
        let names: Vec<_> = session
            .trials
            .iter()
            .map(|t| (t.word.as_str(), t.vowel.as_str()))
            .collect();
        assert_eq!(names, [("bed", "EH"), ("dad", "AE"), ("", "")]);
        assert!(session.trials[2].problem.is_some());
        let settings = session.settings();
        let edges = |n| (settings.trial(n).onset, settings.trial(n).offset);
        assert_eq!(edges(1), (Some(0.1), Some(0.3)));
        assert_eq!(edges(2), (Some(0.4), Some(0.6)));
    }
}
