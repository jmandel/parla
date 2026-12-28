//! What the model hears: 13 mel-frequency cepstral coefficients every 10 ms, less their mean, seven frames at a time through a
//! linear transform. After Kaldi's feat/feature-window.cc, feature-mfcc.cc, mel-computations.cc and transform/cmvn.cc, with the
//! settings of MFA's models. All functions are those of parla-core, so that WebAssembly gives the same bits as any other program.
use crate::model::Matrix;
use parla_core::{
    elementary::{cos, exp, log10, sin},
    fft::Fftpack,
};
use std::f64::consts::{LN_10, PI, TAU};

pub const SAMPLE_RATE: usize = 16000;
/// Frames in a second.
pub const RATE: f64 = 100.0;
const SHIFT_SAMPLES: usize = 160;
const LENGTH: usize = 400;
const PADDED: usize = 512;
const PREEMPHASIS: f32 = 0.97;
const BANDS: usize = 23;
const LOWEST: f32 = 20.0;
const HIGHEST: f32 = 7800.0;
pub const COEFFICIENTS: usize = 13;
const LIFTER: f64 = 22.0;
/// Frames on each side that are looked at together.
const CONTEXT: usize = 3;

/// The random numbers of the GNU C Library, `rand` after the start of a program and `rand_r`, always from the start. Kaldi adds noise of one unit of 16
/// bits to the sound, as when the model was trained. With the same numbers, the noise is that of MFA when it aligns one file.
pub struct Noise {
    state: [u32; 34],
    at: usize,
}

const MOST: f64 = 2147483647.0;

impl Default for Noise {
    fn default() -> Self {
        Self::new()
    }
}

impl Noise {
    pub fn new() -> Noise {
        let mut state = [0u32; 34];
        state[0] = 1;
        for i in 1..31 {
            state[i] = (16807 * u64::from(state[i - 1]) % 2147483647) as u32;
        }
        for i in 31..34 {
            state[i] = state[i - 31];
        }
        let mut noise = Noise { state, at: 0 };
        // The library leaves out the first 310; MFA 3.4.5 has used four more before it gets to the sound.
        for _ in 0..310 + 4 {
            noise.next();
        }
        noise
    }

    fn next(&mut self) -> u32 {
        // Each number is the sum of those 3 and 31 places before; the last 34 are kept.
        let value = self.state[(self.at + 31) % 34].wrapping_add(self.state[(self.at + 3) % 34]);
        self.state[self.at] = value;
        self.at = (self.at + 1) % 34;
        value >> 1
    }

    /// For one frame.
    fn add(&mut self, window: &mut [f32]) {
        let mut seed = self.next().wrapping_add(27437);
        let mut step = || {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            seed >> 16
        };
        let mut uniform = || {
            let mut bits = step() % 2048;
            bits = (bits << 10) ^ (step() % 1024);
            bits = (bits << 10) ^ (step() % 1024);
            ((f64::from(bits) + 1.0) / (MOST + 2.0)) as f32
        };
        for x in window {
            let (a, b) = (uniform(), uniform());
            *x += (-2.0 * ln(a)).sqrt() * cos(f64::from((TAU * f64::from(b)) as f32)) as f32;
        }
    }
}

/// With the same bits everywhere.
pub(crate) fn log(x: f64) -> f64 {
    log10(x) * LN_10
}

pub(crate) fn ln(x: f32) -> f32 {
    log(f64::from(x)) as f32
}

fn mel(frequency: f32) -> f32 {
    1127.0 * ln(1.0 + frequency / 700.0)
}

/// First line of the spectrum and weights of each band.
fn bands() -> Vec<(usize, Vec<f32>)> {
    let (lowest, highest) = (mel(LOWEST), mel(HIGHEST));
    let step = (highest - lowest) / (BANDS + 1) as f32;
    let width = SAMPLE_RATE as f32 / PADDED as f32;
    let band = |b: usize| {
        let [left, centre, right] = [0, 1, 2].map(|i| lowest + (b + i) as f32 * step);
        let weight = |line: usize| {
            let m = mel(width * line as f32);
            let weight = if m <= centre {
                (m - left) / (centre - left)
            } else {
                (right - m) / (right - centre)
            };
            (m > left && m < right).then_some(weight)
        };
        let first = (0..PADDED / 2).find(|&i| weight(i).is_some()).unwrap_or(0);
        (first, (first..PADDED / 2).map_while(weight).collect())
    };
    (0..BANDS).map(band).collect()
}

/// The coefficients of each frame. Frame `i` lies around the middle of the hundredth of a second that starts at `i` times 10 ms.
/// `samples` between -1 and 1, at 16 kHz.
pub fn mfcc(samples: &[f32], mut noise: Option<&mut Noise>) -> Matrix {
    // As if read from a file with 16 bits.
    let wave: Vec<f32> = samples
        .iter()
        .map(|&x| (x * 32768.0).round_ties_even())
        .collect();
    let n = wave.len() as i64;
    let mirrored = |mut i: i64| {
        while i < 0 || i >= n {
            i = if i < 0 { -i - 1 } else { 2 * n - 1 - i };
        }
        wave[i as usize]
    };
    let window: Vec<f32> = (0..LENGTH)
        .map(|i| {
            let hann = 0.5 - 0.5 * cos(TAU / (LENGTH - 1) as f64 * i as f64);
            exp(0.85 * log(hann)) as f32
        })
        .collect();
    let bands = bands();
    let cosine = |k: usize, n: usize| match k {
        0 => (1.0 / BANDS as f64).sqrt() as f32,
        _ => {
            let norm = f64::from((2.0 / BANDS as f64).sqrt() as f32);
            (norm * cos(PI / BANDS as f64 * (n as f64 + 0.5) * k as f64)) as f32
        }
    };
    let cosines: Vec<Vec<f32>> = (0..COEFFICIENTS)
        .map(|k| (0..BANDS).map(|n| cosine(k, n)).collect())
        .collect();
    let lifter = |k: usize| (1.0 + 0.5 * LIFTER * sin(PI * k as f64 / LIFTER)) as f32;
    let mut fft = Fftpack::new(PADDED);
    let mut data = Vec::new();
    for f in 0..(wave.len() + SHIFT_SAMPLES / 2) / SHIFT_SAMPLES {
        let start = (SHIFT_SAMPLES * f + SHIFT_SAMPLES / 2) as i64 - LENGTH as i64 / 2;
        let mut frame: Vec<f32> = (start..start + LENGTH as i64).map(mirrored).collect();
        if let Some(noise) = &mut noise {
            noise.add(&mut frame);
        }
        let mean = frame.iter().map(|&x| f64::from(x)).sum::<f64>() as f32 / LENGTH as f32;
        frame.iter_mut().for_each(|x| *x -= mean);
        for i in (1..LENGTH).rev() {
            frame[i] -= PREEMPHASIS * frame[i - 1];
        }
        frame[0] -= PREEMPHASIS * frame[0];
        let mut padded = vec![0.0; PADDED];
        for ((p, x), w) in padded.iter_mut().zip(&frame).zip(&window) {
            *p = f64::from(x * w);
        }
        fft.forward(&mut padded);
        // The first number is the line at 0 Hz; then come pairs.
        let mut lines = vec![(padded[0] * padded[0]) as f32];
        lines.extend(
            padded[1..PADDED - 1]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[re, im]| (re * re + im * im) as f32),
        );
        let energy = |(first, weights): &(usize, Vec<f32>)| {
            let sum: f32 = lines[*first..]
                .iter()
                .zip(weights)
                .map(|(l, w)| l * w)
                .sum();
            ln(sum.max(f32::EPSILON))
        };
        let energies: Vec<f32> = bands.iter().map(energy).collect();
        data.extend(cosines.iter().enumerate().map(|(k, row)| {
            row.iter().zip(&energies).map(|(c, e)| c * e).sum::<f32>() * lifter(k)
        }));
    }
    Matrix {
        columns: COEFFICIENTS,
        data,
    }
}

/// Takes the mean over the recording off each coefficient.
pub fn normalise(mfcc: &mut Matrix) {
    let n = mfcc.len() as f64;
    let mut sums = [0.0f64; COEFFICIENTS];
    for row in mfcc.rows() {
        for (sum, &x) in sums.iter_mut().zip(row) {
            *sum += f64::from(x);
        }
    }
    let means = sums.map(|s| (-s / n) as f32);
    for row in mfcc.data.as_chunks_mut::<COEFFICIENTS>().0 {
        for (x, mean) in row.iter_mut().zip(&means) {
            *x += mean;
        }
    }
}

/// Of each frame with its neighbours, through the linear transform of the model.
pub fn transform(mfcc: &Matrix, lda: &Matrix) -> Matrix {
    let last = mfcc.len().saturating_sub(1);
    let mut data = Vec::with_capacity(mfcc.len() * lda.len());
    for t in 0..mfcc.len() {
        let near = (t..=t + 2 * CONTEXT).map(|i| i.saturating_sub(CONTEXT).min(last));
        let spliced: Vec<f32> = near.flat_map(|i| mfcc.row(i)).copied().collect();
        data.extend(
            lda.rows()
                .map(|r| r.iter().zip(&spliced).map(|(a, x)| a * x).sum::<f32>()),
        );
    }
    Matrix {
        columns: lda.len(),
        data,
    }
}

/// All steps, for `Model::lda`.
pub fn features(samples: &[f32], lda: &Matrix, noise: Option<&mut Noise>) -> Matrix {
    let mut mfcc = mfcc(samples, noise);
    normalise(&mut mfcc);
    transform(&mfcc, lda)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a C program gets with the GNU C Library: `rand()` four times, then for each frame `seed = rand() + 27437` and
    /// `sqrtf(-2 * logf(u)) * cosf(2 * M_PI * u)`, where `u` is `(rand_r(&seed) + 1.0) / (RAND_MAX + 2.0)`.
    #[test]
    fn noise_is_that_of_the_c_library() {
        let mut noise = Noise::new();
        for expected in [
            [0.327888638, 0.385882318, -1.46769392],
            [0.842268467, 0.197471738, 1.46662188],
        ] {
            let mut frame = [0.0; 3];
            noise.add(&mut frame);
            for (ours, theirs) in frame.iter().zip(expected) {
                assert!((ours - theirs as f32).abs() < 2e-7, "{frame:?}");
            }
        }
    }

    #[test]
    fn a_frame_every_10_ms() {
        for (samples, frames) in [
            (0, 0),
            (79, 0),
            (80, 1),
            (160, 1),
            (239, 1),
            (240, 2),
            (16000, 100),
        ] {
            assert_eq!(mfcc(&vec![0.1; samples], None).len(), frames);
        }
    }
}
