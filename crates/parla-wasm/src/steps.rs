//! Reads the steps on the sound: `EditStep` and `EditSources` in web/src/engine/types.ts. Not by serde, whose reader for
//! them would make the module a quarter larger.
use crate::from_js;
use js_sys::{Array, Object, Reflect};
use parla_core::edit::{
    Band, Copied, End, Filter, FilterScale, NoiseSettings, Origin, Source, Sources, Span, Step,
};
use wasm_bindgen::prelude::*;

type Read<T> = Result<T, JsError>;

pub fn steps(value: &JsValue) -> Read<Vec<Step>> {
    let list: &Array = value.dyn_ref().ok_or_else(|| invalid("steps"))?;
    list.iter().map(|step| Fields(step).step()).collect()
}

pub fn sources(value: &JsValue) -> Read<Sources> {
    let table: &Object = value.dyn_ref().ok_or_else(|| invalid("sources"))?;
    let names = Object::keys(table)
        .into_iter()
        .filter_map(|name| name.as_string());
    let source = |name: String| {
        let source = Fields(Fields(value.clone()).get(&name)).source()?;
        Ok((name, source))
    };
    names.map(source).collect()
}

fn invalid(what: &str) -> JsError {
    JsError::new(&format!("The step has no valid \"{what}\"."))
}

struct Fields(JsValue);

impl Fields {
    fn get(&self, name: &str) -> JsValue {
        Reflect::get(&self.0, &name.into()).unwrap_or(JsValue::UNDEFINED)
    }

    fn inside(&self, name: &str) -> Fields {
        Fields(self.get(name))
    }

    fn number(&self, name: &str) -> Read<f64> {
        self.get(name).as_f64().ok_or_else(|| invalid(name))
    }

    fn count(&self, name: &str) -> Read<usize> {
        let number = self.number(name)?;
        let whole = number.fract() == 0.0 && (0.0..1e9).contains(&number);
        whole
            .then_some(number as usize)
            .ok_or_else(|| invalid(name))
    }

    fn text(&self, name: &str) -> Read<String> {
        self.get(name).as_string().ok_or_else(|| invalid(name))
    }

    fn step(&self) -> Read<Step> {
        let stretch = || Ok::<_, JsError>((self.number("from")?, self.number("to")?));
        let kind = self.text("kind")?;
        // Most are about a stretch.
        let on_stretch: Option<fn(f64, f64) -> Step> = match kind.as_str() {
            "cut" => Some(|from, to| Step::Cut { from, to }),
            "keep" => Some(|from, to| Step::Keep { from, to }),
            "silence" => Some(|from, to| Step::Silence { from, to }),
            "reverse" => Some(|from, to| Step::Reverse { from, to }),
            "fadeIn" => Some(|from, to| Step::FadeIn { from, to }),
            "fadeOut" => Some(|from, to| Step::FadeOut { from, to }),
            _ => None,
        };
        if let Some(step) = on_stretch {
            let (from, to) = stretch()?;
            return Ok(step(from, to));
        }
        Ok(match kind.as_str() {
            "paste" => {
                let (from, to) = stretch()?;
                let source = self.text("source")?;
                Step::Paste { from, to, source }
            }
            "insertSilence" => Step::InsertSilence {
                at: self.number("at")?,
                duration: self.number("duration")?,
            },
            "level" => {
                let (from, to) = stretch()?;
                let db = self.number("dB")?;
                Step::Level { from, to, db }
            }
            "multiply" => {
                let (from, to) = stretch()?;
                let factor = self.number("factor")?;
                Step::Multiply { from, to, factor }
            }
            "filter" => {
                let (from, to) = stretch()?;
                Step::Filter {
                    from,
                    to,
                    filter: self.inside("filter").filter()?,
                    scale: match self.text("scale")?.as_str() {
                        "none" => FilterScale::None,
                        "peak" => FilterScale::Peak,
                        "intensity" => FilterScale::Intensity,
                        _ => return Err(invalid("scale")),
                    },
                }
            }
            "reduceNoise" => {
                let (from, to) = stretch()?;
                let settings = self.inside("settings").noise()?;
                Step::ReduceNoise { from, to, settings }
            }
            "scalePeak" => Step::ScalePeak {
                peak: self.number("peak")?,
            },
            "scaleIntensity" => Step::ScaleIntensity {
                db: self.number("dB")?,
            },
            "subtractMean" => Step::SubtractMean,
            "resample" => Step::Resample {
                sample_rate: self.number("sampleRate")?,
                precision: self.count("precision")?,
            },
            "lengthen" => Step::Lengthen {
                factor: self.number("factor")?,
                floor: self.number("floor")?,
                ceiling: self.number("ceiling")?,
            },
            "append" => Step::Append {
                at: match self.text("at")?.as_str() {
                    "start" => End::Start,
                    "end" => End::End,
                    _ => return Err(invalid("at")),
                },
                source: self.text("source")?,
                overlap: self.number("overlap")?,
            },
            "extractChannel" => Step::ExtractChannel {
                channel: self.count("channel")?,
            },
            "mono" => Step::Mono,
            "addChannels" => Step::AddChannels {
                source: self.text("source")?,
            },
            "manipulation" => Step::Manipulation {
                settings: from_js(self.get("settings"))?,
                edits: from_js(self.get("edits"))?,
                pitch: from_js(self.get("pitch"))?,
                duration: from_js(self.get("duration"))?,
            },
            "formants" => {
                let lines: Array = self.get("lines").dyn_into().map_err(|_| invalid("lines"))?;
                Step::Formants {
                    settings: from_js(self.get("settings"))?,
                    lines: lines.iter().map(from_js).collect::<Read<_>>()?,
                }
            }
            _ => return Err(invalid("kind")),
        })
    }

    fn band(&self) -> Read<Band> {
        Ok(Band {
            from: self.number("from")?,
            to: self.number("to")?,
            smoothing: self.number("smoothing")?,
        })
    }

    fn filter(&self) -> Read<Filter> {
        Ok(match self.text("kind")?.as_str() {
            "passBand" => Filter::PassBand(self.band()?),
            "stopBand" => Filter::StopBand(self.band()?),
            "oneFormant" => Filter::OneFormant {
                frequency: self.number("frequency")?,
                bandwidth: self.number("bandwidth")?,
            },
            "preEmphasis" => Filter::PreEmphasis {
                from: self.number("from")?,
            },
            "deEmphasis" => Filter::DeEmphasis {
                from: self.number("from")?,
            },
            _ => return Err(invalid("filter")),
        })
    }

    fn noise(&self) -> Read<NoiseSettings> {
        let noise = self.inside("noise");
        Ok(NoiseSettings {
            noise: Span {
                from: noise.number("from")?,
                to: noise.number("to")?,
            },
            window_length: self.number("windowLength")?,
            band: self.inside("band").band()?,
            db: self.number("dB")?,
        })
    }

    fn source(&self) -> Read<Source> {
        let recording = match self.get("recording") {
            missing if missing.is_undefined() || missing.is_null() => None,
            _ => Some(self.count("recording")? as u32),
        };
        let origin = match (self.get("steps"), recording) {
            (none, Some(recording)) if none.is_undefined() => Origin::Recording { recording },
            (list, recording) => Origin::Copy(Copied {
                recording,
                steps: steps(&list)?,
                from: self.number("from")?,
                to: self.number("to")?,
            }),
        };
        Ok(Source {
            origin,
            convert: self.get("convert").is_truthy(),
        })
    }
}
