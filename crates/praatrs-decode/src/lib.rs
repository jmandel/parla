//! The decoders for FLAC, MP3, OGG and M4A as a WebAssembly module of their own, because they are
//! nearly half of the engine's size and most recordings are WAV. The web client loads it when needed.
use js_sys::{Array, Float64Array};
use wasm_bindgen::prelude::*;

/// Returns xmin, xmax, nx, dx and x1 of the time axis, and the samples of all channels one after the other.
#[wasm_bindgen]
pub fn decode(bytes: &[u8]) -> Result<Array, JsError> {
    let sound = praatrs_core::audio::decode(bytes).map_err(|e| JsError::new(&e.to_string()))?;
    let out = Array::new();
    let axis = &sound.axis;
    for number in [axis.xmin, axis.xmax, axis.nx as f64, axis.dx, axis.x1] {
        out.push(&number.into());
    }
    out.push(&Float64Array::from(&sound.channels.concat()[..]));
    Ok(out)
}
