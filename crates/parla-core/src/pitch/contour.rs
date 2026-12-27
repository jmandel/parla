//! The contour as a whole: Pitch.cpp, by Paul Boersma. The results have one voiced candidate at most, as in Praat.
use super::{Candidate, Pitch, PitchFrame, PitchUnit};
use crate::{elementary::exp, spectrum, track::Accumulator, Error, Result, Sampled, Sound};

/// Praat's standard for "Smooth...", in Hz.
pub const SMOOTHING_BANDWIDTH: f64 = 10.0;

const VOICELESS: Candidate = Candidate {
    frequency: 0.0,
    strength: 0.0,
};

/// Praat's number, not exactly the square root of a half.
#[allow(clippy::approx_constant)]
const HALF_OCTAVE_DOWN: f64 = 0.7071;

/// How much the pitch moves: the sum of the steps between voiced frames, divided by the time from the first to the last
/// of them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slopes {
    /// Per second, in the order of `PitchUnit::ALL`.
    pub absolute: [f64; 4],
    /// Semitones per second: a step of more than half an octave counts as one the other way round after an octave jump.
    pub without_octave_jumps: f64,
}

impl Pitch {
    fn with_frames(&self, frame: impl Fn(usize) -> PitchFrame) -> Pitch {
        Pitch {
            axis: self.axis,
            ceiling: self.ceiling,
            max_candidates: 2,
            frames: (0..self.frames.len()).map(frame).collect(),
        }
    }

    /// `Pitch_killOctaveJumps`: moves each voiced frame by octaves until it is within half an octave of the one before;
    /// then all, if most have moved. The ceiling becomes twice as high, to make room.
    pub fn without_octave_jumps(&self) -> Pitch {
        let (mut voiced, mut up) = (0i64, 0i64);
        let mut last = 0.0;
        let mut frequencies = vec![0.0; self.frames.len()];
        for (i, result) in frequencies.iter_mut().enumerate() {
            let Some(mut f) = self.hertz(i) else { continue };
            voiced += 1;
            if last != 0.0 {
                let lowest = last * HALF_OCTAVE_DOWN;
                let highest = 2.0 * lowest;
                while f < lowest {
                    f *= 2.0;
                    up += 1;
                }
                while f > highest {
                    f *= 0.5;
                    up -= 1;
                }
            }
            last = f;
            *result = f;
        }
        let mut factor = 1.0;
        while up > voiced / 2 {
            factor *= 0.5;
            up -= voiced;
        }
        while up < -voiced / 2 {
            factor *= 2.0;
            up += voiced;
        }
        let mut result = self.with_frames(|i| PitchFrame {
            intensity: 0.0,
            candidates: vec![Candidate {
                frequency: frequencies[i] * factor,
                strength: self.frames[i]
                    .candidates
                    .first()
                    .map_or(0.0, |c| c.strength),
            }],
        });
        result.ceiling *= 2.0;
        result
    }

    /// `Pitch_interpolate`: a straight line in Hz through every voiceless stretch between voiced frames.
    pub fn interpolated(&self) -> Pitch {
        // The nearest voiced frame on each side.
        let mut before = vec![None; self.frames.len()];
        let mut last = None;
        for (i, before) in before.iter_mut().enumerate() {
            *before = last;
            last = self.hertz(i).map(|f| (i, f)).or(last);
        }
        let mut after = vec![None; self.frames.len()];
        let mut next = None;
        for (i, after) in after.iter_mut().enumerate().rev() {
            *after = next;
            next = self.hertz(i).map(|f| (i, f)).or(next);
        }
        self.with_frames(|i| {
            let line = || {
                let (left, from) = before[i]?;
                let (right, to) = after[i]?;
                // Praat's loops have gone one frame too far on each side when they stop, and it takes those places.
                let (i, left, right) = (i as f64, left as f64 - 1.0, right as f64 + 1.0);
                Some(((i - left) * to + (right - i) * from) / (right - left))
            };
            PitchFrame {
                intensity: 0.0,
                candidates: vec![Candidate {
                    frequency: self.hertz(i).or_else(line).unwrap_or(0.0),
                    strength: 0.9,
                }],
            }
        })
    }

    /// `Pitch_smooth`: a Gaussian filter that passes 1/e of the amplitude at `bandwidth` Hz, on the interpolated contour.
    /// Voiceless frames stay voiceless.
    pub fn smooth(&self, bandwidth: f64) -> Result<Pitch> {
        if !(bandwidth > 0.0 && bandwidth.is_finite()) {
            return Err(Error::Setting(
                "The bandwidth for smoothing the pitch must be positive.".into(),
            ));
        }
        let interpolated = self.interpolated();
        let line: Vec<f64> = (0..self.frames.len())
            .map(|i| interpolated.frames[i].candidates[0].frequency)
            .collect();
        let known = |f: &f64| *f != 0.0;
        let (first, last) = (line.iter().position(known), line.iter().rposition(known));
        let smoothed = match first.zip(last) {
            Some((first, last)) => {
                // Three times as long, with the first and the last frequency going on.
                let n = line.len();
                let mut long = vec![line[first]; n + first];
                long.extend(&line[first..=last]);
                long.resize(3 * n, line[last]);
                let axis = Sampled {
                    xmin: 0.0,
                    xmax: 3.0 * n as f64 * self.axis.dx,
                    nx: 3 * n,
                    dx: self.axis.dx,
                    x1: 0.5 * self.axis.dx,
                };
                let mut spectrum = spectrum::from_sound(&Sound {
                    axis,
                    channels: vec![long],
                })?;
                for (i, bin) in spectrum.bins.iter_mut().enumerate() {
                    let ratio = i as f64 * spectrum.axis.dx / bandwidth;
                    let factor = exp(-ratio * ratio);
                    *bin *= factor;
                }
                let mut sound = spectrum.to_padded_sound();
                sound.channels.swap_remove(0).split_off(n)
            }
            None => Vec::new(),
        };
        Ok(self.with_frames(|i| {
            let f = self.hertz(i).and_then(|_| smoothed.get(i).copied());
            let voiceless = Candidate {
                strength: 0.4,
                ..VOICELESS
            };
            match f.filter(|&f| f != 0.0) {
                Some(frequency) => PitchFrame {
                    intensity: 1.0,
                    candidates: vec![
                        Candidate {
                            frequency,
                            strength: 0.9,
                        },
                        voiceless,
                    ],
                },
                None => PitchFrame {
                    intensity: 0.0,
                    candidates: vec![voiceless],
                },
            }
        }))
    }

    /// `Pitch_getMeanAbsoluteSlope`, over the frames with centres in the range; `from >= to` means all, as in Praat.
    /// `None` with fewer than two voiced frames.
    pub fn slopes(&self, from: f64, to: f64) -> Option<Slopes> {
        let frames = if from >= to {
            0..self.frames.len()
        } else {
            self.axis.window(from, to)
        };
        let mut voiced = frames.filter_map(|i| Some((i, self.hertz(i)?)));
        let (first, mut before) = voiced.next()?;
        let mut last = None;
        let mut sums = [Accumulator::default(); 5];
        for (i, f) in voiced {
            for (sum, unit) in sums.iter_mut().zip(PitchUnit::ALL) {
                sum.add((unit.from_hertz(f) - unit.from_hertz(before)).abs());
            }
            let semitones = PitchUnit::Semitones;
            let step = (semitones.from_hertz(f) - semitones.from_hertz(before)).abs() % 12.0;
            sums[4].add(if step > 6.0 { 12.0 - step } else { step });
            before = f;
            last = Some(i);
        }
        let span = (last? - first) as f64 * self.axis.dx;
        let [hertz, mel, semitones, erb, robust] = sums.map(|sum| sum.value() / span);
        Some(Slopes {
            absolute: [hertz, mel, semitones, erb],
            without_octave_jumps: robust,
        })
    }
}
