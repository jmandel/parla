//! The tracks that the program wave_viewer (Speech Motor Neuroscience Group) computes with Praat, from its documented
//! behaviour and compared with its results (tests/lab.rs). None of its code is used.
use crate::contour::transform;
use parla_core::{
    formant::{analyse_orders, Formant, FormantSettings},
    pitch::{self, PitchMethod, PitchSettings, PitchUnit},
    Result, Sampled, Sound,
};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

/// Highest formant frequency for every speaker; the sound is resampled to twice this.
const CEILING: f64 = 5500.0;
const PRE_EMPHASIS_FROM: f64 = 50.0;
/// Of the window that smooths the squared envelope.
const AMPLITUDE_WINDOW: f64 = 0.030;
/// `ampl_thresh4voicing`
pub const STANDARD_THRESHOLD: f64 = 0.0271;
/// Orders that wave_viewer offers.
pub const LOWEST_ORDER: usize = 7;
pub const HIGHEST_ORDER: usize = 20;
pub const ORDERS: usize = HIGHEST_ORDER - LOWEST_ORDER + 1;

/// `ms_framespec_form`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Window {
    #[serde(rename = "more narrowband")]
    MoreNarrowband,
    #[serde(rename = "narrowband")]
    Narrowband,
    #[serde(rename = "less narrowband")]
    LessNarrowband,
    #[serde(rename = "broadband")]
    Broadband,
    #[serde(rename = "more broadband")]
    MoreBroadband,
}

impl Window {
    const ALL: [(Window, &'static str, f64, f64); 5] = [
        (Window::MoreNarrowband, "more narrowband", 72.0, 3.0),
        (Window::Narrowband, "narrowband", 36.0, 3.0),
        (Window::LessNarrowband, "less narrowband", 18.0, 1.5),
        (Window::Broadband, "broadband", 4.0, 0.8),
        (Window::MoreBroadband, "more broadband", 2.0, 0.4),
    ];

    fn row(self) -> &'static (Window, &'static str, f64, f64) {
        &Self::ALL[self as usize]
    }

    pub fn name(self) -> &'static str {
        self.row().1
    }

    pub fn from_name(name: &str) -> Option<Window> {
        Self::ALL.iter().find(|w| w.1 == name).map(|w| w.0)
    }

    /// Effective length of the window in seconds.
    pub fn length(self) -> f64 {
        self.row().2 / 1000.0
    }

    pub fn step(self) -> f64 {
        self.row().3 / 1000.0
    }
}

/// First-order filters of the whole recording. The whole part of `amount` is the number of filters with coefficient
/// 0.99, the rest is the coefficient of one more. Negative amounts take away high frequencies instead.
pub fn pre_emphasise(samples: &[f64], amount: f64) -> Vec<f64> {
    let mut y = samples.to_vec();
    // wave_viewer's own range ends at 3; this keeps the loop short.
    let size = amount.abs().min(20.0);
    let full = size.floor();
    let mut filter = |coefficient: f64| {
        let mut before = 0.0;
        for v in &mut y {
            if amount > 0.0 {
                let own = *v;
                *v = own - coefficient * before;
                before = own;
            } else {
                *v -= coefficient * before;
                before = *v;
            }
        }
    };
    (0..full as usize).for_each(|_| filter(0.99));
    if size > full {
        filter(size - full);
    }
    y
}

/// As written to a 16-bit file by Octave: as 32-bit numbers, of which the lower half is dropped, so that values are
/// rounded down unless they are within a millionth of the next one. Cut off at full scale.
fn to_16_bits(samples: &[f64]) -> Vec<f64> {
    let round = |x: &f64| {
        let wide = (x * 2_147_483_648.0)
            .round()
            .clamp(-2_147_483_648.0, 2_147_483_647.0);
        (wide / 65536.0).floor() / 32768.0
    };
    samples.iter().map(round).collect()
}

/// The squared envelope, smoothed with a Hann window of 30 ms (whose weights add up to about 240 at 16 kHz). One value
/// per sample, except that the last is missing if the window has an even number of samples.
pub fn amplitude(samples: &[f64], rate: f64) -> Vec<f64> {
    let n = samples.len();
    let width = (rate * AMPLITUDE_WINDOW).round() as usize;
    if n == 0 || !(2..1 << 20).contains(&width) {
        return Vec::new();
    }
    // Hilbert transform: every component a quarter period later.
    let whole = transform(n);
    let mut bins = whole.forward(samples);
    let last = bins.len() - 1;
    for (i, bin) in bins.iter_mut().enumerate() {
        let edge = i == 0 || (n.is_multiple_of(2) && i == last);
        let turned = if edge { 0.0 } else { bin.im };
        *bin = parla_core::fft::C64::new(turned, if edge { 0.0 } else { -bin.re });
    }
    let quadrature = whole.inverse(&bins);
    let scale = 1.0 / n as f64;
    let squares: Vec<f64> = samples
        .iter()
        .zip(&quadrature)
        .map(|(x, q)| x * x + (q * scale) * (q * scale))
        .collect();

    let window: Vec<f64> = (0..width)
        .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / (width - 1) as f64).cos())
        .collect();
    let smooth = convolve(&squares, &window);
    let start = (width as f64 / 2.0).round() as usize - 1;
    let end = (smooth.len() + start + 1).saturating_sub(width);
    smooth
        .get(start..end)
        .map_or_else(Vec::new, |s| s.iter().map(|v| v.max(0.0)).collect())
}

fn convolve(a: &[f64], b: &[f64]) -> Vec<f64> {
    let n = a.len() + b.len() - 1;
    // Lengths of the form 2^k or 3 * 2^k are quick.
    let power = n.next_power_of_two();
    let size = if n <= power / 4 * 3 {
        power / 4 * 3
    } else {
        power
    }
    .max(2);
    let fft = transform(size);
    let mut bins = fft.forward(a);
    for (x, y) in bins.iter_mut().zip(fft.forward(b)) {
        *x *= y / size as f64;
    }
    let mut result = fft.inverse(&bins);
    result.truncate(n);
    result
}

/// Number of formants kept for each frame.
pub const FORMANTS: usize = 3;

/// The formants of one frame at one order; NaN = absent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub frequency: [f64; FORMANTS],
    pub bandwidth: [f32; FORMANTS],
}

const ABSENT: Frame = Frame {
    frequency: [f64::NAN; FORMANTS],
    bandwidth: [f32::NAN; FORMANTS],
};

/// A trial at one window and pre-emphasis. Frames and orders are computed when they are first needed: formants under
/// the amplitude threshold are blank in any case, and that is more than half of a trial.
#[derive(Debug, Clone)]
pub struct Tracks {
    pub window: Window,
    pub preemph: f64,
    pub axis: Sampled,
    /// Of each frame, as wave_viewer reads them from Praat's table with six decimals.
    pub times: Vec<f64>,
    /// By `order - LOWEST_ORDER`.
    orders: Vec<Order>,
}

#[derive(Debug, Clone, Default)]
struct Order {
    done: Vec<bool>,
    frames: Vec<Frame>,
}

impl Tracks {
    pub fn new(samples: &[f64], rate: f64, window: Window, preemph: f64) -> Result<Tracks> {
        let sound = prepared(samples, rate, preemph);
        // No frame: only to get the time axis.
        let axis = analyse_orders(&sound, &settings(window), &[LOWEST_ORDER], &|_| false)?
            .first()
            .map(|f| f.axis)
            .ok_or_else(|| crate::Error::Analysis("The recording is empty.".into()))?;
        let order = Order {
            done: vec![false; axis.nx],
            frames: vec![ABSENT; axis.nx],
        };
        Ok(Tracks {
            window,
            preemph,
            axis,
            times: (0..axis.nx).map(|i| table_time(axis.x(i))).collect(),
            orders: vec![order; ORDERS],
        })
    }

    /// Whether all frames that `wanted` names are known at these orders.
    pub fn has(&self, orders: &RangeInclusive<usize>, wanted: impl Fn(usize) -> bool) -> bool {
        let rows = &self.orders[orders.start() - LOWEST_ORDER..=orders.end() - LOWEST_ORDER];
        (0..self.axis.nx).all(|i| rows.iter().all(|o| o.done[i]) || !wanted(i))
    }

    /// Computes the frames that `wanted` names and that are not known yet, at orders within 7 to 20.
    pub fn require(
        &mut self,
        samples: &[f64],
        rate: f64,
        orders: RangeInclusive<usize>,
        wanted: impl Fn(usize) -> bool,
    ) -> Result<()> {
        let mut left: Vec<usize> = orders.collect();
        while let Some(&first) = left.first() {
            let row = |order: usize| &self.orders[order - LOWEST_ORDER].done;
            // Orders that lack the same frames are computed together.
            let (now, later): (Vec<usize>, Vec<usize>) =
                left.iter().partition(|o| row(**o) == row(first));
            left = later;
            let done = row(first);
            let missing: Vec<bool> = (0..done.len()).map(|i| !done[i] && wanted(i)).collect();
            if !missing.contains(&true) {
                continue;
            }
            let sound = prepared(samples, rate, self.preemph);
            let axis = self.axis;
            let is_missing = |t: f64| {
                let frame = axis.index(t).round();
                frame >= 0.0 && missing.get(frame as usize) == Some(&true)
            };
            let all = analyse_orders(&sound, &settings(self.window), &now, &is_missing)?;
            for (order, formant) in now.iter().zip(&all) {
                let kept = &mut self.orders[order - LOWEST_ORDER];
                for (i, _) in missing.iter().enumerate().filter(|m| *m.1) {
                    if let Some(frame) = read_table(formant, i) {
                        kept.frames[i] = frame;
                        kept.done[i] = true;
                    }
                }
            }
        }
        Ok(())
    }

    /// Frames of one order; `order` is limited to the orders that exist.
    pub fn at(&self, order: usize) -> &[Frame] {
        &self.orders[order.clamp(LOWEST_ORDER, HIGHEST_ORDER) - LOWEST_ORDER].frames
    }
}

fn prepared(samples: &[f64], rate: f64, preemph: f64) -> Sound {
    Sound::new(rate, vec![to_16_bits(&pre_emphasise(samples, preemph))])
}

fn settings(window: Window) -> FormantSettings {
    FormantSettings {
        time_step: Some(window.step()),
        max_formants: LOWEST_ORDER as f64 / 2.0,
        ceiling: CEILING,
        window_length: window.length(),
        pre_emphasis_from: PRE_EMPHASIS_FROM,
        ..FormantSettings::default()
    }
}

/// wave_viewer gets the values as text with three decimals.
fn read_table(formant: &Formant, frame: usize) -> Option<Frame> {
    let points = &formant.frames.get(frame)?.formants;
    let mut result = ABSENT;
    for (n, p) in points.iter().take(FORMANTS).enumerate() {
        result.frequency[n] = decimals(p.frequency, 1e3);
        result.bandwidth[n] = p.bandwidth as f32;
    }
    Some(result)
}

fn decimals(x: f64, power: f64) -> f64 {
    (x * power).round() / power
}

/// Six decimals, then to milliseconds and back.
fn table_time(t: f64) -> f64 {
    decimals(t, 1e6) * 1000.0 / 1000.0
}

/// wave_viewer's pitch settings that can differ between sessions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PitchLimits {
    pub floor: f64,
    pub ceiling: f64,
}

impl Default for PitchLimits {
    fn default() -> Self {
        PitchLimits {
            floor: 75.0,
            ceiling: 300.0,
        }
    }
}

/// The pitch track before blanking: times, and values in Hz (NaN = voiceless), with the decimals that wave_viewer keeps.
pub fn pitch(samples: &[f64], rate: f64, limits: PitchLimits) -> Result<(Vec<f64>, Vec<f64>)> {
    let peak = samples.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
    let gain = if peak > 0.99 { 0.99 / peak } else { 1.0 };
    let scaled: Vec<f64> = samples.iter().map(|x| x * gain).collect();
    let sound = Sound::new(rate, vec![to_16_bits(&scaled)]);
    let track = pitch::analyse(
        &sound,
        &PitchSettings {
            floor: limits.floor,
            ceiling: limits.ceiling,
            ..PitchSettings::standard(PitchMethod::RawAc)
        },
    )?;
    let times = (0..track.axis.nx).map(|i| decimals(track.axis.x(i), 1e5));
    let values = (0..track.axis.nx).map(|i| {
        track
            .hertz(i)
            .map_or(f64::NAN, |f| decimals(PitchUnit::Hertz.from_hertz(f), 1e2))
    });
    Ok((times.collect(), values.collect()))
}

/// Whether wave_viewer blanks a frame. Without a known amplitude (NaN, at the very ends) it does not.
pub fn is_blank(amplitude: f64, threshold: f64) -> bool {
    amplitude < threshold
}

/// The amplitude at time `t`, between samples on a straight line; NaN outside.
pub fn amplitude_at(amplitude: &[f64], rate: f64, t: f64) -> f64 {
    let x = t * rate;
    let i = x.floor();
    if i.is_nan() || i < 0.0 || i as usize >= amplitude.len() {
        return f64::NAN;
    }
    let i = i as usize;
    let y = amplitude[i];
    match amplitude.get(i + 1) {
        Some(next) => y + (x - i as f64) * (next - y),
        None if x == i as f64 => y,
        None => f64::NAN,
    }
}
