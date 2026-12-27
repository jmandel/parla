//! One flag for every setting, made from the settings themselves, so that names and standard
//! values cannot differ from the engine's.
use clap::{Arg, ArgMatches};
use parla_core::{
    analyses::{PitchDefaults, Settings, SpectrumBands},
    auditory::{CochleagramSettings, FilterBankSettings, MfccSettings},
    formant::{AutomaticCeiling, Tracking},
    formant_filter::FormantFilterSettings,
    gne::GneSettings,
    lpc::LpcSettings,
    ltas::{Band, LtasMeasureSettings, VoicedLtasSettings},
    pauses::{SilenceSettings, SpeechActivitySettings},
};
use serde_json::Value;

/// Names of groups of settings; they start the flags of a command that has several groups.
pub type Group = &'static str;
pub const PITCH: Group = "pitch";
pub const FORMANT: Group = "formant";
pub const INTENSITY: Group = "intensity";
pub const HARMONICITY: Group = "harmonicity";
pub const VOICE: Group = "voice";
pub const CPPS: Group = "cpps";
pub const LPC: Group = "lpc";
pub const FORMANT_FILTER: Group = "formantFilter";
pub const SILENCES: Group = "silences";
pub const SPEECH: Group = "speechActivity";
pub const BANDS: Group = "bands";
pub const LTAS: Group = "ltas";
pub const VOICED_LTAS: Group = "voicedLtas";
pub const GNE: Group = "gne";
pub const BARK: Group = "bark";
pub const MEL: Group = "mel";
pub const COCHLEAGRAM: Group = "cochleagram";
pub const MFCC: Group = "mfcc";

/// What the flags of all commands can set.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct All {
    #[serde(flatten)]
    pub analyses: Settings,
    pub lpc: LpcSettings,
    pub formant_filter: FormantFilterSettings,
    pub silences: SilenceSettings,
    pub speech_activity: SpeechActivitySettings,
    pub bands: SpectrumBands,
    pub ltas: LtasMeasureSettings,
    pub voiced_ltas: VoicedLtasSettings,
    pub gne: GneSettings,
    pub bark: FilterBankSettings,
    pub mel: FilterBankSettings,
    pub cochleagram: CochleagramSettings,
    pub mfcc: MfccSettings,
}

impl Default for All {
    fn default() -> Self {
        All {
            analyses: Default::default(),
            lpc: Default::default(),
            formant_filter: Default::default(),
            silences: Default::default(),
            speech_activity: Default::default(),
            bands: Default::default(),
            ltas: Default::default(),
            voiced_ltas: Default::default(),
            gne: Default::default(),
            bark: FilterBankSettings::BARK,
            mel: FilterBankSettings::MEL,
            cochleagram: Default::default(),
            mfcc: Default::default(),
        }
    }
}

/// What a setting means, by its name in the engine.
fn explain(group: &str, part: Option<&str>, name: &str) -> &'static str {
    match (part.unwrap_or(group), name) {
        ("robust", "deviations") => "of the robust method: prediction errors beyond this many standard deviations count less",
        ("robust", _) => "of the robust method",
        ("automaticCeiling", "steps") => {
            "with this, or with --ceiling auto, the ceiling is chosen in each frame, as in Praat's FormantPath: number of ceilings tried above and below --ceiling; Praat's standard is 4"
        }
        ("automaticCeiling", "step") => "ratio of neighbouring ceilings, as a natural logarithm",
        ("lpc", "method") => "autocorrelation, covariance, burg, marple or robust",
        ("lpc", "order") => "number of coefficients: two for each formant that is expected",
        ("lpc", "maxFrequency") => "Hz; the recording is resampled to twice this first; auto = not resampled",
        ("lpc", "tolerance1") => "of Marple's method: it stops when the error is below this part of the energy",
        ("lpc", "tolerance2") => "of Marple's method: it stops when a coefficient more lessens the error by less than this part",
        ("formantFilter", "firstFrequency") => "Hz; of the first filter",
        ("formantFilter", "frequencyStep") => "Hz; between the filters",
        ("formantFilter", "maxFrequency") => "Hz; 0 = as high as the recording goes",
        ("formantFilter", "relativeBandwidth") => "bandwidth of the filters divided by the pitch",
        ("formant", "method") => "burg, burg-keep-all, split-levinson or robust",
        ("pitch", "method") => "filtered-ac, raw-ac, filtered-cc or raw-cc",
        ("pitch", "ceiling") => "Hz; the highest pitch, or the \"top\" of the filtered methods",
        ("voice", "ceiling") => "Hz; the highest pitch",
        ("intensity", "floor") => "Hz; the lowest pitch, which determines the window",
        ("formant", "ceiling") => "Hz; about 5000 for men, 5500 for women, 8000 for young children; or auto: chosen in each frame, with 5500 in the middle",
        ("tracking", "tracks") => {
            "number of formants to follow, 1 to 5, as Praat's \"Track\"; the others are left out"
        }
        ("tracking", "references") => "Hz; expected frequency of each track, separated by commas",
        ("tracking", "frequencyCost") => "of the distance from the reference, per kHz",
        ("tracking", "bandwidthCost") => "of bandwidth / frequency",
        ("tracking", "transitionCost") => "of a change from one frame to the next, per octave",
        ("cpps", "timeAveraging") => "s",
        ("cpps", "quefrencyAveraging") => "s",
        ("cpps", "trendFrom" | "trendTo") => "s; quefrency range of the trend line",
        ("cpps", "trend") => "straight or exponential-decay",
        ("cpps", "fit") => "robust, least-squares, robust-slow or robust-siegel; Praat's names",
        ("cpps", "interpolation") => "of the peak: none, parabolic, cubic, sinc70 or sinc700",
        ("cpps", "peakFloor" | "peakCeiling") => "Hz; where to look for the peak",
        ("silences", "pitchFloor") => "Hz; the lowest pitch, which determines the window of the intensity",
        ("silences", "threshold") => "dB below the loudest moment, negative: what is softer is a pause",
        ("silences", "bandFilter") => "listens to 80 to 8000 Hz only, as Praat's command for a Sound; false = as its command for an Intensity",
        ("speechActivity", "longTermWindow") => "s; over which the flatness of the spectrum is measured",
        ("speechActivity", "shortTermWindow") => "s; over which the spectrum is averaged first",
        ("speechActivity", "flatnessThreshold") => "speech is where the spectrum is less flat than this",
        ("speechActivity", "silenceThreshold") => "dB below the loudest moment: what is softer is no speech either; at -50 or lower it does not count",
        (_, "shortestSilence" | "shortestSounding" | "shortestNonSpeech" | "shortestSpeech") => "s; shorter ones go to their neighbours",
        ("bands", "band") => "Hz; for the energy and the density",
        ("bands", "low" | "high") => "Hz; for the differences between two bands",
        ("ltas", "voiced") => "of the periods of the voice only, as \"To Ltas (pitch-corrected)\"",
        ("ltas", "bandwidth") => "Hz; of a band, unless it is of the voice only",
        ("ltas", "averaging") => "energy, sones or db",
        ("ltas", "low" | "high") => "Hz; the slope is the level of the high band minus that of the low one",
        ("ltas", "peak" | "environment") => "Hz; the peak height is the level of the peak above that of the environment beside it",
        ("trend", "band") => "Hz",
        ("trend", "logarithmic") => "a straight line over the logarithm of the frequency, in dB per decade",
        ("trend", "fit") => "robust or least-squares",
        ("voicedLtas", "shortestPeriod" | "longestPeriod") => "s",
        ("gne", "minFrequency" | "maxFrequency") => "Hz; the middle of the lowest and of the highest band",
        ("gne", "bandwidth" | "step") => "Hz; of the bands, and between them",
        ("bark" | "mel" | "mfcc", "first") => "centre of the first filter, in the units of the scale",
        ("bark" | "mel" | "mfcc", "spacing") => "between the centres of the filters",
        ("bark" | "mel" | "mfcc", "highest") => "where the filters end; auto = half the sampling frequency",
        ("cochleagram", "resolution") => "bark; width of a band",
        ("cochleagram", "forwardMasking") => "s in which the ear recovers from a sound; 0 = at once",
        (_, "floor") => "Hz; the lowest pitch",
        (_, "timeStep") => "s",
        (_, "windowLength") => "s",
        (_, "maxFormants") => "number of formants up to the ceiling, a multiple of 0.5",
        (_, "maxFrequency" | "minFrequency" | "pitchFloor" | "pitchCeiling" | "bandwidth") => "Hz",
        (_, "preEmphasisFrom") => "Hz",
        (_, "crossCorrelation") => "false = autocorrelation",
        (_, "maxPeriodFactor") => "largest ratio of neighbouring periods",
        (_, "maxAmplitudeFactor") => "largest ratio of neighbouring amplitudes",
        _ => "",
    }
}

fn kebab(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('-');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

fn camel(name: &str) -> String {
    let mut parts = name.split('-');
    let mut out = parts.next().unwrap_or("").to_owned();
    for part in parts {
        let mut chars = part.chars();
        out.extend(chars.next().map(|c| c.to_ascii_uppercase()));
        out.push_str(chars.as_str());
    }
    out
}

fn show(value: &Value) -> String {
    match value {
        Value::Null => "auto".into(),
        Value::String(s) => kebab(s),
        // 50, not 50.0.
        Value::Number(n) => n.as_f64().unwrap_or_default().to_string(),
        // A band.
        Value::Object(band) => format!("{}-{}", show(&band["from"]), show(&band["to"])),
        Value::Array(values) => values.iter().map(show).collect::<Vec<_>>().join(","),
        other => other.to_string(),
    }
}

fn json(settings: &impl serde::Serialize) -> Value {
    serde_json::to_value(settings).unwrap_or_default()
}

struct Flag {
    name: String,
    group: Group,
    /// The group inside the group.
    part: Option<&'static Part>,
    setting: String,
    /// The standard value; tells what kind of value the flag takes.
    standard: Value,
    help: String,
}

/// Settings inside a group of settings, which may be absent as a whole.
struct Part {
    name: &'static str,
    /// Starts the names of its flags.
    prefix: &'static str,
    /// The setting that switches the part on, if it is absent at first.
    switch: Option<&'static str>,
    /// Those that have a flag; all if empty.
    settings: &'static [&'static str],
}

const FORMANT_PARTS: &[Part] = &[
    Part {
        name: "robust",
        prefix: "robust-",
        switch: None,
        settings: &[],
    },
    Part {
        name: "automaticCeiling",
        prefix: "ceiling-",
        switch: Some("steps"),
        settings: &["steps", "step"],
    },
    Part {
        name: "tracking",
        prefix: "",
        switch: Some("tracks"),
        settings: &[],
    },
];

const LTAS_PARTS: &[Part] = &[Part {
    name: "trend",
    prefix: "trend-",
    switch: None,
    settings: &[],
}];

fn parts(group: Group) -> &'static [Part] {
    match group {
        LPC => &FORMANT_PARTS[..1],
        FORMANT => FORMANT_PARTS,
        LTAS => LTAS_PARTS,
        _ => &[],
    }
}

/// The standard values, also of the parts that are absent in the standard settings.
fn standard(group: Group, part: Option<&Part>) -> Value {
    match part.map(|p| p.name) {
        None => json(&All::default())[group].clone(),
        Some("tracking") => json(&Tracking::default()),
        Some("automaticCeiling") => json(&AutomaticCeiling::default()),
        Some(name) => json(&All::default())[group][name].clone(),
    }
}

fn flags(groups: &[Group]) -> Vec<Flag> {
    let raw = json(&Settings::<PitchDefaults>::default())["pitch"]["rawAc"].clone();
    let mut out = Vec::new();
    for &group in groups {
        for part in std::iter::once(None).chain(parts(group).iter().map(Some)) {
            let values = standard(group, part);
            for (setting, value) in values.as_object().into_iter().flatten() {
                let wanted = match part {
                    Some(p) => p.settings.is_empty() || p.settings.contains(&setting.as_str()),
                    // No command shows the levels of harmonics.
                    None if group == VOICED_LTAS && setting == "harmonics" => false,
                    None => parts(group).iter().all(|p| p.name != setting),
                };
                if !wanted {
                    continue;
                }
                let prefix = part.map_or("", |p| p.prefix);
                let name = match groups {
                    [_] => format!("{prefix}{}", kebab(setting)),
                    _ => format!("{}-{prefix}{}", kebab(group), kebab(setting)),
                };
                let is_switch = part.is_some_and(|p| p.switch == Some(setting));
                let shown = if is_switch {
                    "none".into()
                } else {
                    show(value)
                };
                let mut help = format!("[standard: {shown}");
                if group == PITCH && setting != "method" && &raw[setting] != value {
                    help += &format!("; raw methods: {}", show(&raw[setting]));
                }
                help += "]";
                let explanation = explain(group, part.map(|p| p.name), setting);
                if !explanation.is_empty() {
                    help = format!("{explanation} {help}");
                }
                out.push(Flag {
                    name,
                    group,
                    part,
                    setting: setting.clone(),
                    standard: value.clone(),
                    help,
                });
            }
        }
    }
    out
}

pub fn arguments(groups: &[Group]) -> Vec<Arg> {
    let argument = |flag: Flag| {
        Arg::new(flag.name.clone())
            .long(flag.name)
            .value_name(match flag.standard {
                Value::Array(_) => "F1,F2,...",
                Value::Object(_) => "FROM-TO",
                Value::String(_) => "NAME",
                Value::Bool(_) => "true|false",
                _ => "NUMBER",
            })
            .help(flag.help)
            .help_heading("Settings")
            .allow_negative_numbers(true)
    };
    flags(groups).into_iter().map(argument).collect()
}

/// The ceiling of the formants that is not a number: the settings have a part for it.
fn is_automatic(flag: &Flag, text: &str) -> bool {
    flag.group == FORMANT && flag.part.is_none() && flag.setting == "ceiling" && text == "auto"
}

/// The standard settings with the flags applied.
pub fn read(groups: &[Group], matches: &ArgMatches) -> Result<All, String> {
    let mut settings = json(&All::default());
    let mut given: Vec<(String, Flag)> = flags(groups)
        .into_iter()
        .filter_map(|f| Some((matches.get_one::<String>(&f.name)?.clone(), f)))
        .collect();
    // The method comes first, because it determines the other standard values for pitch; then
    // what switches a part on.
    given.sort_by_key(|(text, f)| {
        let is_switch = f.part.is_some_and(|p| p.switch == Some(&f.setting));
        f.setting != "method" && !is_switch && !is_automatic(f, text)
    });
    for (text, flag) in given {
        if is_automatic(&flag, &text) {
            let place = &mut settings[FORMANT]["automaticCeiling"];
            if place.is_null() {
                *place = json(&AutomaticCeiling::default());
            }
            continue;
        }
        let Flag {
            name,
            group,
            part,
            setting,
            ..
        } = &flag;
        let value = match (&flag.standard, text.as_str()) {
            (Value::String(_), text) if setting.ends_with("Label") => text.into(),
            (Value::String(_), text) => Value::String(camel(text)),
            (Value::Object(_), text) => {
                let number = |text: &str| text.trim().parse::<f64>().ok();
                let band = text.split_once('-');
                match band.map(|(from, to)| (number(from), number(to))) {
                    Some((Some(from), Some(to))) => json(&Band { from, to }),
                    _ => Value::Null,
                }
            }
            (Value::Null, "auto") => Value::Null,
            (Value::Bool(_), text) => text.parse().map(Value::Bool).unwrap_or_default(),
            // Those that are not given keep their standard value.
            (Value::Array(standard), text) => {
                let given: Vec<Option<f64>> = text.split(',').map(|x| x.parse().ok()).collect();
                let known = given.iter().map(json);
                let all: Vec<Value> = known
                    .chain(standard.iter().skip(given.len()).cloned())
                    .collect();
                Value::Array(all)
            }
            (Value::Number(n), text) if n.is_u64() => text.parse::<u64>().ok().into(),
            (_, text) => text.parse::<f64>().ok().into(),
        };
        let wrong = || {
            let help = explain(group, part.map(|p| p.name), setting);
            let hint = if help.is_empty() { "" } else { ": " };
            format!("\"{text}\" is not a possible value for --{name}{hint}{help}")
        };
        if value.is_null() && text != "auto" {
            return Err(wrong());
        }
        if *group == PITCH && setting == "method" {
            let defaults = json(&Settings::<PitchDefaults>::default());
            settings["pitch"] = match value.as_str().and_then(|v| defaults["pitch"].get(v)) {
                Some(pitch) => pitch.clone(),
                None => return Err(wrong()),
            };
            continue;
        }
        let place = match part {
            None => &mut settings[*group],
            Some(part) => {
                let place = &mut settings[*group][part.name];
                if let (true, Some(switch)) = (place.is_null(), part.switch) {
                    if setting != switch {
                        let switch = name.replace(&kebab(setting), &kebab(switch));
                        return Err(format!("--{name} needs --{switch}"));
                    }
                    *place = standard(group, Some(part));
                }
                place
            }
        };
        place[setting] = value;
        if serde_json::from_value::<All>(settings.clone()).is_err() {
            return Err(wrong());
        }
    }
    serde_json::from_value(settings).map_err(|e| e.to_string())
}
