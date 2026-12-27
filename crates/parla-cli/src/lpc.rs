//! `parla lpc`, `parla formant-filter`, and the levels of formants.
use crate::{
    columns, frames,
    output::{number, Row},
    Range,
};
use clap::{Arg, ArgMatches};
use parla_core::{
    analyses::Analyses,
    formant_filter::{self, FormantFilterSettings},
    lpc::{self, Damping, LpcSettings, SliceSettings},
    pitch::{self, PitchMethod, PitchSettings},
    Error, Result,
};
use serde_json::{json, Value};

pub fn arguments() -> Vec<Arg> {
    let slice = SliceSettings::default();
    let number = |name: &'static str, value_name: &'static str, help: String| {
        Arg::new(name)
            .long(name)
            .value_name(value_name)
            .value_parser(clap::value_parser!(f64))
            .help(help)
    };
    vec![
        Arg::new("show")
            .long("show")
            .value_parser(["coefficients", "spectrum", "formants", "tract"])
            .default_value("coefficients")
            .help("Coefficients of all frames; or of one moment: the spectrum of the filter, its resonances, or the vocal tract that would have them"),
        number(
            "time",
            "SECONDS",
            "The moment, for all but the coefficients [standard: the middle of the range or interval]".into(),
        )
        .conflicts_with("tier"),
        number(
            "resolution",
            "HZ",
            format!("Of the spectrum: at most so far apart are its points [standard: {}]", slice.resolution),
        ),
        number(
            "bandwidth-reduction",
            "HZ",
            format!("Of the spectrum: makes its peaks narrower [standard: {}]", slice.bandwidth_reduction),
        )
        .allow_negative_numbers(true),
        number(
            "de-emphasis-from",
            "HZ",
            format!("Of the spectrum: undoes the pre-emphasis [standard: {}]", slice.de_emphasis_from),
        ),
        Arg::new("tract-length")
            .long("tract-length")
            .value_name("M|auto")
            .value_parser(|text: &str| match text {
                "auto" => Ok(None),
                text => text.parse::<f64>().map(Some).map_err(|_| "a length in m, or auto"),
            })
            .help(format!(
                "Length of the vocal tract; auto = the one that fits the first two resonances, as Praat's \"special\" [standard: {}]",
                lpc::TRACT_LENGTH
            )),
    ]
}

pub fn analyse(
    analyses: &mut Analyses,
    settings: &LpcSettings,
    matches: &ArgMatches,
    range: &Range,
) -> Result<(Vec<Row>, Value)> {
    let lpc = analyses.lpc(settings)?;
    let show = matches.get_one::<String>("show").map(String::as_str);
    if show == Some("coefficients") {
        return Ok(frames(&lpc.axis, range, |i| {
            let frame = &lpc.frames[i];
            let mut row = vec![number("gain", frame.gain)];
            let coefficient = |n: usize| frame.coefficients.get(n - 1).copied();
            row.extend((1..=lpc.order).map(|n| number(format!("a{n}"), coefficient(n))));
            row
        }));
    }
    let given = |name| matches.get_one::<f64>(name).copied();
    let time = given("time").unwrap_or(0.5 * (range.from + range.to));
    if !(lpc.axis.xmin..=lpc.axis.xmax).contains(&time) {
        return Err(Error::Setting(format!(
            "There is nothing at {time} s: the recording lasts from {} to {} s.",
            lpc.axis.xmin, lpc.axis.xmax
        )));
    }
    let mut rows: Vec<Row> = match show {
        Some("spectrum") => {
            let standard = SliceSettings::default();
            let settings = SliceSettings {
                resolution: given("resolution").unwrap_or(standard.resolution),
                bandwidth_reduction: given("bandwidth-reduction")
                    .unwrap_or(standard.bandwidth_reduction),
                de_emphasis_from: given("de-emphasis-from").unwrap_or(standard.de_emphasis_from),
            };
            let spectrum = lpc.spectrum_at(time, &settings)?;
            let level = |i| Some(spectrum.db(i)).filter(|x: &f64| x.is_finite());
            (0..spectrum.axis.nx)
                .map(|i| {
                    vec![
                        number("frequency", spectrum.axis.x(i)),
                        number("level", level(i)),
                    ]
                })
                .collect()
        }
        Some("formants") => {
            let frame = lpc.formants_at(time, 50.0)?;
            let formants = frame.formants.iter();
            formants
                .map(|f| {
                    vec![
                        number("frequency", f.frequency),
                        number("bandwidth", f.bandwidth),
                    ]
                })
                .collect()
        }
        _ => {
            let tract = match matches.get_one::<Option<f64>>("tract-length") {
                Some(None) => lpc.vocal_tract_with_length(time, &Damping::default())?,
                Some(Some(length)) => lpc.vocal_tract(time, *length)?,
                None => lpc.vocal_tract(time, lpc::TRACT_LENGTH)?,
            };
            let areas = tract.areas.iter().enumerate();
            areas
                .map(|(i, &area)| vec![number("distance", tract.axis.x(i)), number("area", area)])
                .collect()
        }
    };
    let frame = lpc.axis.nearest_index(time).max(0) as usize;
    let time = lpc.axis.x(frame.min(lpc.axis.nx.saturating_sub(1)));
    let mut value = columns(&rows);
    value["time"] = json!(time);
    for row in &mut rows {
        row.insert(0, number("time", time));
    }
    Ok((rows, value))
}

pub fn filter_arguments() -> [Arg; 2] {
    let pitch = PitchSettings::standard(PitchMethod::RawAc);
    let hertz = |name: &'static str, help: &str, standard: f64| {
        Arg::new(name)
            .long(name)
            .value_name("HZ")
            .value_parser(clap::value_parser!(f64))
            .help(format!("{help} pitch [standard: {standard}]"))
    };
    [
        hertz("pitch-floor", "The lowest", pitch.floor),
        hertz("pitch-ceiling", "The highest", pitch.ceiling),
    ]
}

/// One row for each frame, with the level at each frequency.
pub fn formant_filter(
    analyses: &mut Analyses,
    settings: &FormantFilterSettings,
    matches: &ArgMatches,
    range: &Range,
) -> Result<(Vec<Row>, Value)> {
    let standard = PitchSettings::standard(PitchMethod::RawAc);
    let given = |name| matches.get_one::<f64>(name).copied();
    let pitch = pitch::analyse(
        analyses.sound(),
        &PitchSettings {
            time_step: Some(settings.time_step),
            floor: given("pitch-floor").unwrap_or(standard.floor),
            ceiling: given("pitch-ceiling").unwrap_or(standard.ceiling),
            ..standard
        },
    )?;
    let result = formant_filter::analyse(analyses.sound(), &pitch, settings)?;
    let n = result.frequency.nx;
    let level = |frame: usize, band: usize| formant_filter::db(result.power[frame * n + band]);
    let (rows, _) = frames(&result.time, range, |i| {
        let name = |band: usize| format!("hz_{}", result.frequency.x(band));
        (0..n)
            .map(|band| number(name(band), level(i, band)))
            .collect()
    });
    let frames = result.time.window(range.from, range.to);
    let value = json!({
        "time": frames.clone().map(|i| result.time.x(i)).collect::<Vec<_>>(),
        "frequency": (0..n).map(|band| result.frequency.x(band)).collect::<Vec<_>>(),
        "level": frames
            .map(|i| (0..n).map(|band| level(i, band)).collect::<Vec<_>>())
            .collect::<Vec<_>>(),
    });
    Ok((rows, value))
}
