//! One flag for every setting, made from the settings themselves, so that names and standard
//! values cannot differ from the engine's.
use clap::{Arg, ArgMatches};
use praatrs_core::{
    analyses::{PitchDefaults, Settings},
    formant::Tracking,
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

/// What a setting means, by its name in the engine.
fn explain(group: &str, name: &str) -> &'static str {
    match (group, name) {
        ("pitch", "method") => "filtered-ac, raw-ac, filtered-cc or raw-cc",
        ("pitch", "ceiling") => "Hz; the highest pitch, or the \"top\" of the filtered methods",
        ("voice", "ceiling") => "Hz; the highest pitch",
        ("intensity", "floor") => "Hz; the lowest pitch, which determines the window",
        ("formant", "ceiling") => "Hz; about 5000 for men, 5500 for women, 8000 for young children",
        ("formant", "tracks") => {
            "number of formants to follow, 1 to 5, as Praat's \"Track\"; the others are left out"
        }
        ("formant", "references") => "Hz; expected frequency of each track, separated by commas",
        ("formant", "frequencyCost") => "of the distance from the reference, per kHz",
        ("formant", "bandwidthCost") => "of bandwidth / frequency",
        ("formant", "transitionCost") => "of a change from one frame to the next, per octave",
        ("cpps", "timeAveraging") => "s",
        ("cpps", "quefrencyAveraging") => "s",
        ("cpps", "trendFrom" | "trendTo") => "s; quefrency range of the trend line",
        ("cpps", "trend") => "straight or exponential-decay",
        ("cpps", "fit") => "robust, least-squares, robust-slow or robust-siegel; Praat's names",
        ("cpps", "interpolation") => "of the peak: none, parabolic, cubic, sinc70 or sinc700",
        ("cpps", "peakFloor" | "peakCeiling") => "Hz; where to look for the peak",
        (_, "floor") => "Hz; the lowest pitch",
        (_, "timeStep") => "s",
        (_, "windowLength") => "s",
        (_, "maxFormants") => "number of formants up to the ceiling, a multiple of 0.5",
        (_, "maxFrequency") => "Hz",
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
        Value::Array(values) => values.iter().map(show).collect::<Vec<_>>().join(","),
        other => other.to_string(),
    }
}

fn json(settings: &impl serde::Serialize) -> Value {
    serde_json::to_value(settings).unwrap_or_default()
}

/// Name of the flag, setting, and explanation.
fn flags(groups: &[Group]) -> Vec<(String, Group, String, String)> {
    let standard = json(&<Settings>::default());
    let raw = json(&Settings::<PitchDefaults>::default())["pitch"]["rawAc"].clone();
    let mut out = Vec::new();
    for &group in groups {
        let Some(fields) = standard[group].as_object() else {
            continue;
        };
        // Tracking is off, or a group of settings of its own.
        let tracking = json(&Tracking::default());
        let tracking = tracking.as_object().filter(|_| group == FORMANT);
        let fields = fields
            .iter()
            .filter(|(name, _)| *name != "tracking")
            .chain(tracking.into_iter().flatten());
        for (name, value) in fields {
            let flag = match groups {
                [_] => kebab(name),
                _ => format!("{group}-{}", kebab(name)),
            };
            let standard = match name.as_str() {
                "tracks" => "none".into(),
                _ => show(value),
            };
            let mut help = format!("[standard: {standard}");
            if group == PITCH && name != "method" && &raw[name] != value {
                help += &format!("; raw methods: {}", show(&raw[name]));
            }
            help += "]";
            let explanation = explain(group, name);
            if !explanation.is_empty() {
                help = format!("{explanation} {help}");
            }
            out.push((flag, group, name.clone(), help));
        }
    }
    out
}

pub fn arguments(groups: &[Group]) -> Vec<Arg> {
    flags(groups)
        .into_iter()
        .map(|(flag, _, name, help)| {
            Arg::new(flag.clone())
                .long(flag)
                .value_name(match name.as_str() {
                    "references" => "F1,F2,...",
                    "method" | "trend" | "fit" | "interpolation" => "NAME",
                    "veryAccurate"
                    | "subtractMean"
                    | "crossCorrelation"
                    | "subtractTrendBeforeSmoothing" => "true|false",
                    _ => "NUMBER",
                })
                .help(help)
                .help_heading("Settings")
                .allow_negative_numbers(true)
        })
        .collect()
}

/// The standard settings with the flags applied.
pub fn read(groups: &[Group], matches: &ArgMatches) -> Result<Settings, String> {
    let mut settings = json(&<Settings>::default());
    let mut tracking = json(&Tracking::default());
    let mut given: Vec<_> = flags(groups)
        .into_iter()
        .filter_map(|f| Some((matches.get_one::<String>(&f.0)?.clone(), f)))
        .collect();
    // The method comes first, because it determines the other standard values for pitch.
    // The number of tracks turns the tracking on.
    given.sort_by_key(|(_, (_, _, name, _))| name != "method" && name != "tracks");
    for (text, (flag, group, name, _)) in given {
        let of_tracking = group == FORMANT && !tracking[&name].is_null();
        let place = if of_tracking {
            &mut tracking
        } else {
            &mut settings[group]
        };
        let before = place[&name].clone();
        let value = match (&before, text.as_str()) {
            (Value::String(_), text) => Value::String(camel(text)),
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
            let help = explain(group, &name);
            let hint = if help.is_empty() { "" } else { ": " };
            format!("\"{text}\" is not a possible value for --{flag}{hint}{help}")
        };
        if value.is_null() && text != "auto" {
            return Err(wrong());
        }
        if group == PITCH && name == "method" {
            let defaults = json(&Settings::<PitchDefaults>::default());
            settings["pitch"] = match value.as_str().and_then(|v| defaults["pitch"].get(v)) {
                Some(pitch) => pitch.clone(),
                None => return Err(wrong()),
            };
            continue;
        }
        if of_tracking {
            tracking[&name] = value;
            if name != "tracks" && settings[FORMANT]["tracking"].is_null() {
                let tracks = flag.replace(&kebab(&name), "tracks");
                return Err(format!("--{flag} needs --{tracks}"));
            }
            settings[FORMANT]["tracking"] = tracking.clone();
        } else {
            settings[group][&name] = value;
        }
        if serde_json::from_value::<Settings>(settings.clone()).is_err() {
            return Err(wrong());
        }
    }
    serde_json::from_value(settings).map_err(|e| e.to_string())
}
