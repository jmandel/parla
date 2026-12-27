//! `parla ceiling`: the best formant ceiling for a stretch.
use crate::{
    columns,
    output::{number, Row},
};
use clap::{Arg, ArgAction, ArgMatches};
use parla_core::{
    analyses::Analyses,
    formant::{FormantMethod, FormantSettings, TrackFit},
    formant_interval::{self, IntervalSettings, Smoothness},
    formant_modeler::Constraints,
    formant_path::CandidateStress,
    Error, Result,
};
use serde_json::{json, Value};

pub fn arguments() -> Vec<Arg> {
    let fit = TrackFit::default();
    let numbers = fit.coefficients.iter().map(usize::to_string);
    let coefficients = numbers.collect::<Vec<_>>().join(",");
    let interval = IntervalSettings::default();
    let hertz = |name: &'static str, help: String| {
        Arg::new(name)
            .long(name)
            .value_name("HZ")
            .value_parser(clap::value_parser!(f64))
            .requires("interval")
            .help(help)
    };
    vec![
        Arg::new("best")
            .long("best")
            .action(ArgAction::SetTrue)
            .help("Only the row of the best ceiling"),
        Arg::new("coefficients")
            .long("coefficients")
            .value_name("N1,N2,...")
            .value_delimiter(',')
            .value_parser(clap::value_parser!(usize))
            .help(format!(
                "Of the curves through F1, F2, ...: 1 = constant, 2 = straight line, 3 = parabola; as many formants count as there are numbers [standard: {coefficients}]"
            )),
        Arg::new("power")
            .long("power")
            .value_name("NUMBER")
            .value_parser(clap::value_parser!(f64))
            .help(format!(
                "Weight of the uncertainty of the curves in the stress [standard: {}]",
                fit.power
            )),
        Arg::new("interval")
            .long("interval")
            .action(ArgAction::SetTrue)
            .conflicts_with_all([
                "coefficients",
                "power",
                "ceiling",
                "ceiling-step",
                "ceiling-steps",
                "max-formants",
                "time-step",
                "window-length",
            ])
            .help(
                "Praat's \"To Formant (interval)\" instead, for short stretches: analyses of the stretch alone, with short windows",
            ),
        hertz(
            "lowest",
            format!("The lowest of {} ceilings [standard: {}]", interval.ceilings, interval.lowest),
        ),
        hertz(
            "highest",
            format!("The highest ceiling [standard: {}]", interval.highest),
        ),
        Arg::new("constrained")
            .long("constrained")
            .action(ArgAction::SetTrue)
            .requires("interval")
            .help(
                "Praat's \"constrained\": prefers F1 from 100 to 1200, F2 to 5000 and F3 from 1000 Hz",
            ),
    ]
}

/// The rows for CSV and the same as a JSON object.
pub fn analyse(
    analyses: &mut Analyses,
    settings: &FormantSettings,
    matches: &ArgMatches,
    from: f64,
    to: f64,
) -> Result<(Vec<Row>, Value)> {
    let fits = if matches.get_flag("interval") {
        interval(analyses, settings, matches, from, to)?
    } else {
        let mut settings = settings.clone();
        let automatic = settings.automatic_ceiling.get_or_insert_default();
        // The path is not needed.
        automatic.finder = None;
        if let Some(numbers) = matches.get_many::<usize>("coefficients") {
            automatic.fit.coefficients = numbers.copied().collect();
        }
        if let Some(&power) = matches.get_one::<f64>("power") {
            automatic.fit.power = power;
        }
        analyses.ceiling_fits(&settings, from, to)?
    };
    let best = parla_core::formant_path::FormantPath::best(&fits);
    let only_best = matches.get_flag("best");
    if only_best && best.is_none() {
        return Err(Error::Analysis(
            "no ceiling gives enough formants for a curve here; choose a longer range or fewer coefficients".into(),
        ));
    }
    let row = |(i, fit): (usize, &CandidateStress)| -> Row {
        let chi = fit.chi_squared;
        let mut row = vec![
            number("ceiling", fit.ceiling),
            number("best", if best == Some(i) { 1.0 } else { 0.0 }),
            number("stress", fit.stress),
        ];
        let each = (1..).zip(&fit.each);
        row.extend(each.map(|(n, stress)| number(format!("stress_f{n}"), *stress)));
        if !fit.each.is_empty() {
            row.extend([
                number("variance", fit.variance),
                number("chi_squared", chi.map(|c| c.value)),
                number("degrees_of_freedom", chi.map(|c| c.degrees_of_freedom)),
                number("r_squared", fit.r_squared),
            ]);
        }
        row
    };
    let wanted = |i: &usize| !only_best || best == Some(*i);
    let rows = fits.iter().enumerate().filter(|(i, _)| wanted(i)).map(row);
    let rows: Vec<Row> = rows.collect();
    let mut value = columns(&rows);
    value["best"] = json!(best.map(|i| fits[i].ceiling));
    Ok((rows, value))
}

/// Only the ceilings and their stress; the other numbers are not known there.
fn interval(
    analyses: &Analyses,
    settings: &FormantSettings,
    matches: &ArgMatches,
    from: f64,
    to: f64,
) -> Result<Vec<CandidateStress>> {
    let robust = match settings.method {
        FormantMethod::Burg => None,
        FormantMethod::Robust => Some(IntervalSettings::standard_robust()),
        _ => {
            return Err(Error::Setting(
                "--interval works with the methods burg and robust".into(),
            ))
        }
    };
    let standard = IntervalSettings::default();
    let given = |name, standard| matches.get_one::<f64>(name).copied().unwrap_or(standard);
    let settings = IntervalSettings {
        lowest: given("lowest", standard.lowest),
        highest: given("highest", standard.highest),
        pre_emphasis_from: settings.pre_emphasis_from,
        smoothness: Smoothness {
            constraints: matches.get_flag("constrained").then(Constraints::default),
            ..standard.smoothness
        },
        robust,
        ..standard
    };
    let interval = formant_interval::analyse(analyses.sound(), from, to, &settings)?;
    let fits = interval.ceilings.into_iter().zip(interval.stresses);
    Ok(fits
        .map(|(ceiling, stress)| CandidateStress {
            ceiling,
            stress,
            each: Vec::new(),
            up_to: Vec::new(),
            variance: 0.0,
            chi_squared: None,
            r_squared: 0.0,
        })
        .collect())
}
