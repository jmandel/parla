//! `Sound_resample` and `Sound_upsample` (fon/Sound.cpp) and `NUM_interpolate_sinc` (melder/NUMinterpol.cpp), by Paul Boersma.
use crate::{
    elementary::{cos, sin, sin_cos},
    fftpack::Fftpack,
    interpolate::value_at,
    long_fft::{filter, reserve, Filtered},
    parallel::JobReader,
    Result, Sampled, Sound,
};
use std::{f64::consts::PI, ops::Range};

/// Silence added at both ends before filtering, so that the ends do not leak into each other.
const PADDING: usize = 1000;

/// More than this (6 hours at 48 kHz) can only come from a nonsensical rate, and would exhaust memory.
const MAX_SAMPLES: f64 = 1e9;

/// Praat's resampling; `precision` is the sinc depth (50 in all of Praat's analyses; at most 700).
/// The result is empty if not even one sample remains, or if the rate is absurd. An error if the memory does not suffice.
pub fn resample(sound: &Sound, sample_rate: f64, precision: usize) -> Result<Sound> {
    let axis = sound.axis;
    let factor = sample_rate * axis.dx;
    if (factor - 2.0).abs() < 1e-6 {
        return Ok(upsample(sound));
    }
    if (factor - 1.0).abs() < 1e-6 {
        return Ok(sound.clone());
    }
    let out_axis = resampled_axis(&axis, sample_rate);
    let nx = out_axis.nx;
    if nx == 0 {
        return Ok(Sound {
            axis: out_axis,
            channels: vec![Vec::new(); sound.channels.len()],
        });
    }

    // 1-based, as in Praat: the rounding decides on which side of a sample a position is.
    let position = |i: usize| axis.index(out_axis.x(i)) + 1.0;
    let mut sinc = SincTable::new(precision);
    let mut between = |y: &[f64], outputs: Range<usize>, offset: f64, values: &mut Vec<f64>| {
        if precision <= 1 {
            values.extend(outputs.map(|i| linear_or_zero(y, position(i) - offset)));
        } else {
            sinc.interpolate(y, outputs, |i| position(i) - offset - 1.0, values);
        }
    };
    let channels = sound.channels.iter().map(|channel| {
        let mut values = reserve(nx)?;
        if factor >= 1.0 {
            between(channel, 0..nx, 0.0, &mut values);
            return Ok(values);
        }
        // The filtered samples are not in one piece, so take what some outputs need at a time.
        let filtered = low_pass(channel, factor)?;
        let mut y = Vec::new();
        for first in (0..nx).step_by(OUTPUTS) {
            let outputs = first..nx.min(first + OUTPUTS);
            // One sample more on each side than can take part in the interpolation.
            let reach = precision + 2;
            let start = (position(first) as usize).saturating_sub(reach);
            let end = (position(outputs.end - 1) as usize).saturating_add(reach);
            let samples = start.min(filtered.len())..end.min(filtered.len());
            let offset = samples.start as f64;
            y.clear();
            filtered.copy(samples, &mut y);
            between(&y, outputs, offset, &mut values);
        }
        Ok(values)
    });
    Ok(Sound {
        axis: out_axis,
        channels: channels.collect::<Result<_>>()?,
    })
}

/// Of what `resample` gives, except for a rate twice as high.
pub(crate) fn resampled_axis(axis: &Sampled, sample_rate: f64) -> Sampled {
    if (sample_rate * axis.dx - 1.0).abs() < 1e-6 {
        return *axis;
    }
    let wanted = ((axis.xmax - axis.xmin) * sample_rate + 0.5).floor();
    let sensible = sample_rate > 0.0 && axis.nx > 0 && (1.0..=MAX_SAMPLES).contains(&wanted);
    let nx = if sensible { wanted as usize } else { 0 };
    Sampled {
        xmin: axis.xmin,
        xmax: axis.xmax,
        nx,
        dx: 1.0 / sample_rate,
        x1: 0.5 * (axis.xmin + axis.xmax - (nx as f64 - 1.0) / sample_rate),
    }
}

/// Depth of the interpolation in all of Praat's analyses.
pub(crate) const PRECISION: usize = 50;

/// Whether resampling can be a job of its own (see docs/SPEC.md, "Several cores"). Upsampling is quick.
pub(crate) fn is_job(sound: &Sound, sample_rate: f64) -> bool {
    let factor = sample_rate * sound.axis.dx;
    factor < 1.0 - 1e-6 && resampled_axis(&sound.axis, sample_rate).nx > 0
}

/// Some of the channels at each of several rates: a job has the new rate, the axis of the recording and the samples,
/// for each channel in `range`, which counts the channels at the first rate, then those at the second, ...
pub(crate) fn job(sound: &Sound, sample_rates: &[f64], range: Range<usize>) -> Result<Vec<f64>> {
    let Sampled {
        xmin,
        xmax,
        nx,
        dx,
        x1,
    } = sound.axis;
    let mut job = reserve((6 + nx) * range.len())?;
    let mut all = sample_rates
        .iter()
        .flat_map(|rate| sound.channels.iter().map(move |channel| (rate, channel)))
        .skip(range.start);
    for _ in range {
        let (&rate, channel) = all.next().ok_or_else(JobReader::malformed)?;
        job.extend([rate, xmin, xmax, nx as f64, dx, x1]);
        job.extend_from_slice(channel);
    }
    Ok(job)
}

/// The new samples of the channels in a job, one channel after the other.
pub(crate) fn compute(job: &[f64]) -> Result<Vec<f64>> {
    let mut job = JobReader(job);
    let mut samples = Vec::new();
    while !job.0.is_empty() {
        let sample_rate = job.number()?;
        let axis = Sampled {
            xmin: job.number()?,
            xmax: job.number()?,
            nx: job.count()?,
            dx: job.number()?,
            x1: job.number()?,
        };
        if axis.nx == 0 {
            return Err(JobReader::malformed());
        }
        let channels = vec![job.numbers(axis.nx)?.to_vec()];
        let result = resample(&Sound { axis, channels }, sample_rate, PRECISION)?;
        samples.extend(result.channels.into_iter().flatten());
    }
    Ok(samples)
}

/// The recording at each of the rates, none of them higher than its own, from what `compute` gave for all channels.
pub(crate) fn finish(
    sound: &Sound,
    sample_rates: &[f64],
    parts: &[Vec<f64>],
) -> Result<Vec<Sound>> {
    let mut parts = parts.iter();
    let mut part: &[f64] = &[];
    let at_rate = |&rate: &f64| {
        let axis = resampled_axis(&sound.axis, rate);
        let channel = |_: &Vec<f64>| {
            if axis.nx == 0 {
                return Ok(Vec::new());
            }
            if part.is_empty() {
                part = parts.next().ok_or_else(JobReader::malformed)?;
            }
            let (channel, rest) = part
                .split_at_checked(axis.nx)
                .ok_or_else(JobReader::malformed)?;
            part = rest;
            Ok(channel.to_vec())
        };
        let channels = sound.channels.iter().map(channel).collect::<Result<_>>()?;
        Ok(Sound { axis, channels })
    };
    sample_rates.iter().map(at_rate).collect()
}

/// Outputs that are interpolated from one copy of a part of the filtered samples.
const OUTPUTS: usize = 4096;

/// Removes everything above `factor` times the Nyquist frequency.
fn low_pass(channel: &[f64], factor: f64) -> Result<Filtered> {
    let nfft = (channel.len() + 2 * PADDING).next_power_of_two();
    let scale = 1.0 / nfft as f64;
    // Praat's spectrum has the Nyquist component as its second element, so relative to ours the elements between
    // are one place later. The cut can fall between the real and imaginary parts of a bin.
    let first_removed = ((factor * nfft as f64).floor() as usize).max(3) - 2;
    let mut filtered = filter(channel, PADDING, nfft, |place, bin| {
        let kept = first_removed.saturating_sub(place).min(bin.len());
        bin[kept..].fill(0.0);
    })?;
    filtered.scale(scale);
    Ok(filtered)
}

/// Doubles the sampling frequency in the frequency domain. Old samples keep their values but are labelled a
/// quarter of an old sampling period earlier, because Praat aligns the edges of the first samples, not their centres.
fn upsample(sound: &Sound) -> Sound {
    let axis = sound.axis;
    let nfft = (axis.nx + 2 * PADDING).next_power_of_two();
    let (mut forward, mut backward) = (Fftpack::new(nfft), Fftpack::new(2 * nfft));
    let ramp_start = (nfft as f64 * 0.95).floor();
    let mut data = Vec::with_capacity(2 * nfft);
    let channels = sound
        .channels
        .iter()
        .map(|channel| {
            pad(channel, nfft, &mut data);
            forward.forward(&mut data);
            for (i, value) in data.iter_mut().enumerate().skip(ramp_start as usize - 1) {
                // Place in Praat's spectrum, from 1; see `low_pass`.
                let place = (i + 2) as f64;
                if place > ramp_start {
                    *value *= (nfft as f64 - place) / (nfft as f64 - ramp_start);
                }
            }
            data[nfft - 1] = 0.0;
            data.resize(2 * nfft, 0.0);
            backward.backward(&mut data);
            unpad(&data[2 * PADDING..2 * (PADDING + axis.nx)], nfft)
        })
        .collect();
    let dx = axis.dx / 2.0;
    Sound {
        axis: Sampled {
            nx: 2 * axis.nx,
            dx,
            x1: axis.x1 - 0.5 * (axis.dx - dx),
            ..axis
        },
        channels,
    }
}

fn pad(channel: &[f64], nfft: usize, data: &mut Vec<f64>) {
    data.clear();
    data.resize(PADDING, 0.0);
    data.extend_from_slice(channel);
    data.resize(nfft, 0.0);
}

fn unpad(samples: &[f64], nfft: usize) -> Vec<f64> {
    let factor = 1.0 / nfft as f64;
    samples.iter().map(|v| v * factor).collect()
}

fn linear_or_zero(y: &[f64], x: f64) -> f64 {
    let left = x.floor();
    if left < 1.0 || left >= y.len() as f64 {
        return 0.0;
    }
    let (phase, left) = (x - left, left as usize);
    (1.0 - phase) * y[left - 1] + phase * y[left]
}

/// Outputs computed at the same time. An output is a sum in a fixed order, so its additions have to wait for each
/// other; those of different outputs do not.
const LANES: usize = 4;

/// `interpolate::value_at` for many positions, with the same results. Between common sampling frequencies the distance
/// to the nearest sample takes few different values (110 from 44.1 to 11 kHz, times a few because of rounding),
/// so the weights that belong to them are kept.
struct SincTable {
    depth: usize,
    /// Distance to the sample on the left (as bits) and its place in `weights`; open addressing. 0 = free, since
    /// a distance of 0 needs no interpolation.
    places: Vec<(u64, u32)>,
    /// For each distance, `depth` weights for the samples to the left and to the right, nearest first.
    weights: Vec<[f64; 2]>,
}

impl SincTable {
    /// Distances to keep. The weights for a depth of 50 then take 1.6 MB, and for 500 at most 16 MB.
    const ROWS: usize = 2048;

    fn new(depth: usize) -> Self {
        SincTable {
            depth,
            places: vec![(0, 0); 2 * Self::ROWS],
            weights: Vec::new(),
        }
    }

    /// Adds the values at ascending positions (0-based real indices).
    fn interpolate(
        &mut self,
        y: &[f64],
        outputs: Range<usize>,
        position: impl Fn(usize) -> f64,
        values: &mut Vec<f64>,
    ) {
        let depth = self.depth;
        if !(3..=500).contains(&depth) || y.len() <= 2 * depth {
            values.extend(outputs.map(|i| value_at(y, position(i), depth).unwrap_or(0.0)));
            return;
        }
        // Where the full depth fits; outside, fewer samples take part.
        let inside = depth as f64 - 1.0..(y.len() - depth) as f64;
        let mut i = outputs.start;
        while i < outputs.end {
            let x: [f64; LANES] = std::array::from_fn(|lane| position(i + lane));
            let usual = |&x: &f64| inside.contains(&x) && x != x.floor();
            if i + LANES > outputs.end || !x.iter().all(usual) {
                values.push(value_at(y, x[0], depth).unwrap_or(0.0));
                i += 1;
                continue;
            }
            if self.weights.len() >= (Self::ROWS - LANES) * depth {
                self.weights.clear();
                self.places.fill((0, 0));
            }
            let rows = x.map(|x| self.row(x));
            let weights = rows.map(|row| &self.weights[row * depth..][..depth]);
            let left = x.map(|x| x as usize + 1);
            let before = left.map(|left| &y[left - depth..left]);
            let after = left.map(|left| &y[left..left + depth]);
            let mut sums = [0.0; LANES];
            for k in 0..depth {
                for lane in 0..LANES {
                    sums[lane] += before[lane][depth - 1 - k] * weights[lane][k][0];
                }
            }
            for k in 0..depth {
                for lane in 0..LANES {
                    sums[lane] += after[lane][k] * weights[lane][k][1];
                }
            }
            values.extend(sums);
            i += LANES;
        }
    }

    /// Place of the weights for position `x`, which are computed if they are new.
    fn row(&mut self, x: f64) -> usize {
        let left = x.floor();
        let key = (x - left).to_bits();
        let size = self.places.len();
        let mut place = (key.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40) as usize % size;
        loop {
            let (found, row) = self.places[place];
            if found == key {
                return row as usize;
            }
            if found == 0 {
                break;
            }
            place = (place + 1) % size;
        }
        let row = self.weights.len() / self.depth;
        self.places[place] = (key, row as u32);
        let distances = [x - left, left + 1.0 - x];
        self.weights.extend(sinc_weights(distances, self.depth));
        row
    }
}

/// A sinc under a raised cosine, at these distances (left and right) from its centre and 1, 2, ... further: the
/// weights in `NUM_interpolate_sinc`, with its rounding.
fn sinc_weights(distances: [f64; 2], depth: usize) -> impl Iterator<Item = [f64; 2]> {
    let width = depth as f64 + 0.5;
    let (step_sin, step_cos) = sin_cos(PI / width);
    let mut phase = distances.map(|d| PI * d);
    let mut half_sin = phase.map(|p| 0.5 * sin(p));
    let mut sin = phase.map(|p| sin(p / width));
    let mut cos = phase.map(|p| cos(p / width));
    (0..depth).map(move |_| {
        std::array::from_fn(|side| {
            let weight = half_sin[side] / phase[side] * (1.0 + cos[side]);
            phase[side] += PI;
            half_sin[side] = -half_sin[side];
            (sin[side], cos[side]) = (
                cos[side] * step_sin + sin[side] * step_cos,
                cos[side] * step_cos - sin[side] * step_sin,
            );
            weight
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wave(rate: f64, n: usize) -> Sound {
        let y = |i: usize| (2.0 * PI * 300.0 * (i as f64 + 0.5) / rate).sin();
        Sound::new(rate, vec![(0..n).map(y).collect()])
    }

    #[test]
    fn a_tone_keeps_its_shape() {
        // Doubling puts samples a quarter of an old sampling period early, as in Praat: 0.03 at 300 Hz.
        for (from, to, tolerance) in [
            (44100.0, 11000.0, 0.01),
            (16000.0, 32000.0, 0.03),
            (8000.0, 11000.0, 0.01),
        ] {
            let out = resample(&wave(from, from as usize), to, 50).unwrap();
            assert_eq!(out.axis.nx, to as usize);
            for i in out.axis.nx / 3..out.axis.nx / 2 {
                let expected = (2.0 * PI * 300.0 * out.axis.x(i)).sin();
                assert!(
                    (out.channels[0][i] - expected).abs() < tolerance,
                    "{from} {to}"
                );
            }
        }
    }

    #[test]
    fn odd_input_does_not_panic() {
        for n in [0, 1, 2, 3, 10] {
            for rate in [
                0.0,
                -5.0,
                f64::NAN,
                f64::INFINITY,
                1e300,
                1.0,
                8000.0,
                16000.0,
                7999.0,
            ] {
                for precision in [0, 1, 2, 3, 50] {
                    let out = resample(&wave(8000.0, n), rate, precision).unwrap();
                    assert_eq!(out.channels[0].len(), out.axis.nx);
                    assert!(out.channels[0].iter().all(|v| v.is_finite()));
                }
            }
        }
    }

    #[test]
    fn kept_weights_give_the_same_bits() {
        let y = wave(44100.0, 60000).channels.remove(0);
        for step in [4.0090909090909, 44100.0 / 11000.0, 1.37, 0.734693877551] {
            let position = |i: usize| i as f64 * step - 3.0;
            let nx = (y.len() as f64 / step) as usize + 10;
            for depth in [50, 500] {
                let mut values = Vec::new();
                SincTable::new(depth).interpolate(&y, 0..nx, position, &mut values);
                assert_eq!(values.len(), nx);
                for (i, value) in values.iter().enumerate() {
                    assert_eq!(Some(*value), value_at(&y, position(i), depth));
                }
            }
        }
    }
}
