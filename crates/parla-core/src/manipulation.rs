//! Changing pitch and duration by overlap-add: `Manipulation.cpp`, `PitchTier.cpp`,
//! `Pitch_to_PitchTier.cpp`, `PitchTier_to_PointProcess.cpp` (Paul Boersma), and the Mersenne
//! Twister of `NUMrandom.cpp` (Takuji Nishimura and Makoto Matsumoto).
//!
//! Praat's "To Manipulation..." finds pulses with its raw autocorrelation at standard settings
//! (`PitchSettings::standard(PitchMethod::RawAc)`, with the user's time step, floor and ceiling),
//! applied to [`source`], not to the recording itself. Any other pitch analysis may be used
//! instead, as with its "Sound & Pitch: To Manipulation".
use crate::{
    pitch::{self, Pitch, PitchMethod, PitchSettings},
    pulses::{self, Pulses},
    tier::{Tier, TierPoint},
    Error, Result, Sound,
};
use std::f64::consts::PI;

/// Pulses further apart than this are not in the same voiced stretch, except in `lengthen`.
const LONGEST_PERIOD: f64 = 0.02000000001;

/// Duration changes copy voiceless stretches in pieces of random length. Praat's differ from
/// run to run; a fixed seed makes the result depend on the input only.
const SEED: u64 = 1;

/// What is resynthesised: the mean of the channels, without its own mean.
pub fn source(sound: &Sound) -> Sound {
    let mut mono = sound.to_mono();
    if let [x] = mono.channels.as_mut_slice() {
        let mean = x.iter().sum::<f64>() / x.len() as f64;
        x.iter_mut().for_each(|x| *x -= mean);
    }
    mono
}

/// `Pitch_to_PitchTier`.
pub fn pitch_tier(pitch: &Pitch) -> Tier {
    let point = |i| {
        Some(TierPoint {
            time: pitch.axis.x(i),
            value: pitch.hertz(i)?,
        })
    };
    Tier {
        xmin: pitch.axis.xmin,
        xmax: pitch.axis.xmax,
        points: (0..pitch.axis.nx).filter_map(point).collect(),
    }
}

/// `PitchTier_stylize`, in semitones: repeatedly remove the point that lies closest to the line
/// between its neighbours, until all lie at least the given distance from it.
pub fn stylise(tier: &mut Tier, resolution_semitones: f64) {
    let deviation = |p: &[TierPoint], i: usize| {
        let (Some(l), Some(r)) = (i.checked_sub(1).and_then(|h| p.get(h)), p.get(i + 1)) else {
            return f64::INFINITY;
        };
        let m = p[i];
        let expected = l.value + (r.value - l.value) / (r.time - l.time) * (m.time - l.time);
        let semitones = 12.0 * (m.value / expected).log2().abs();
        if semitones.is_nan() {
            f64::INFINITY
        } else {
            semitones
        }
    };
    let points = &mut tier.points;
    let mut deviations: Vec<f64> = (0..points.len()).map(|i| deviation(points, i)).collect();
    while let Some((i, &least)) = deviations
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(b.1))
    {
        if least == f64::INFINITY || least > resolution_semitones {
            break;
        }
        points.remove(i);
        deviations.remove(i);
        // An inner point has neighbours on both sides.
        deviations[i - 1] = deviation(points, i - 1);
        deviations[i] = deviation(points, i);
    }
}

/// `Sound_Point_Pitch_Duration_to_Sound`; an empty duration tier means unchanged duration, and
/// then voiceless stretches are copied unchanged. The result is one channel of [`source`].
pub fn resynthesise(
    sound: &Sound,
    pulses: &Pulses,
    pitch: &Tier,
    duration: &Tier,
) -> Result<Sound> {
    resynthesise_with_seed(sound, pulses, pitch, duration, SEED)
}

/// As [`resynthesise`], with the seed that Praat was given.
#[doc(hidden)]
pub fn resynthesise_with_seed(
    sound: &Sound,
    pulses: &Pulses,
    pitch: &Tier,
    duration: &Tier,
    seed: u64,
) -> Result<Sound> {
    let axis = &sound.axis;
    let mut points = pitch.points.iter().chain(&duration.points);
    if !points.all(|p| p.time >= axis.xmin && p.time <= axis.xmax) {
        return Err(Error::Setting(
            "Pitch and duration points must lie within the recording.".into(),
        ));
    }
    let nyquist = 0.5 * sound.sample_rate();
    if !pitch
        .points
        .iter()
        .all(|p| p.value > 0.0 && p.value <= nyquist)
    {
        return Err(Error::Setting(format!(
            "Pitch points must lie between 0 and {nyquist:.0} Hz."
        )));
    }
    if !duration
        .points
        .iter()
        .all(|p| p.value >= 0.0 && p.value.is_finite())
    {
        return Err(Error::Setting(
            "Relative durations must not be negative.".into(),
        ));
    }
    let source = source(sound);
    let Some(input) = source.channels.first().filter(|x| !x.is_empty()) else {
        return Err(Error::Analysis("The recording is empty.".into()));
    };
    if duration.points.is_empty() {
        let samples = change_pitch(&source, input, pulses, pitch);
        return Ok(Sound {
            axis: source.axis,
            channels: vec![samples],
        });
    }
    let longest = LONGEST_PERIOD;
    change_pitch_and_duration(&source, input, pulses, pitch, duration, longest, seed)
}

/// Lengthens the mean of the channels without changing the pitch: `Sound_lengthen_overlapAdd` (fon/Sound_enhance.cpp).
pub fn lengthen(sound: &Sound, floor: f64, ceiling: f64, factor: f64) -> Result<Sound> {
    if !(floor > 0.0 && floor < ceiling && ceiling.is_finite()) {
        return Err(Error::Setting(
            "The pitch ceiling should be greater than the pitch floor, and the floor greater than 0.".into(),
        ));
    }
    if !(factor > 0.0 && factor.is_finite()) {
        return Err(Error::Setting(
            "The factor should be greater than 0.".into(),
        ));
    }
    let source = source(sound);
    let settings = PitchSettings {
        time_step: Some(0.8 / floor),
        floor,
        ceiling,
        ..PitchSettings::standard(PitchMethod::RawAc)
    };
    let pitch = pitch::analyse(&source, &settings)?;
    let pulses = pulses::from_sound_and_pitch(&source, &pitch);
    let mut duration = Tier::new(source.axis.xmin, source.axis.xmax);
    duration.add(0.5 * (source.axis.xmin + source.axis.xmax), factor);
    let Some(input) = source.channels.first().filter(|x| !x.is_empty()) else {
        return Err(Error::Analysis("The recording is empty.".into()));
    };
    let (melody, longest) = (pitch_tier(&pitch), 1.5 / floor);
    change_pitch_and_duration(&source, input, &pulses, &melody, &duration, longest, SEED)
}

/// `Sound_Point_Point_to_Sound`, with the target pulses of `PitchTier_Point_to_PointProcess`.
fn change_pitch(source: &Sound, input: &[f64], pulses: &Pulses, pitch: &Tier) -> Vec<f64> {
    let target: Vec<f64> = pulses_at_pitch(pitch)
        .into_iter()
        .filter(|&t| is_voiced(pulses, t))
        .collect();
    if pulses.times.len() < 2 || target.len() < 2 {
        return input.to_vec();
    }
    let mut out = Output::new(source, input, input.len(), LONGEST_PERIOD);
    for (i, &middle) in target.iter().enumerate() {
        let left = if i > 0 {
            target[i - 1]
        } else {
            source.axis.xmin
        };
        let right = target.get(i + 1).copied();
        let (is_first, is_last) = (i == 0, right.is_none());
        let right = right.unwrap_or(source.axis.xmax);
        let (mut left_width, mut right_width) = (middle - left, right - middle);
        let left_voiced = !is_first && left_width <= LONGEST_PERIOD;
        let right_voiced = !is_last && right_width <= LONGEST_PERIOD;
        // A voiceless neighbour is copied from halfway to this pulse, or all of it at the edges.
        let flat_from = if is_first {
            left
        } else {
            (left + middle) / 2.0
        };
        let flat_to = if is_last {
            right
        } else {
            (middle + right) / 2.0
        };
        if !left_voiced && !right_voiced {
            out.flat(flat_from, flat_to);
            continue;
        }
        if !left_voiced {
            left_width = right_width;
        }
        if !right_voiced {
            right_width = left_width;
        }
        out.period(pulses, middle, left_width, right_width, middle);
        if !left_voiced {
            let end = middle - left_width;
            out.flat(flat_from, end);
            out.fall(end, middle, end);
        } else if !right_voiced {
            let start = middle + right_width;
            out.rise(middle, start, start);
            out.flat(start, flat_to);
        }
    }
    out.samples
}

/// `Sound_Point_Pitch_Duration_to_Sound`; pulses further apart than `longest` are not in the same voiced stretch.
fn change_pitch_and_duration(
    source: &Sound,
    input: &[f64],
    pulses: &Pulses,
    pitch: &Tier,
    duration: &Tier,
    longest: f64,
    seed: u64,
) -> Result<Sound> {
    let axis = source.axis;
    // The tier is not empty, so there is always an area.
    let stretched = |from: f64, to: f64| duration.area(from, to).unwrap_or(to - from);
    let new_duration = stretched(axis.xmin, axis.xmax);
    if new_duration > 3.0 * (axis.xmax - axis.xmin) * (1.0 + 1e-9) {
        // Praat would cut off the end.
        return Err(Error::Setting(
            "The result can be at most three times as long as the original.".into(),
        ));
    }
    let mut out = Output::new(source, input, 3 * input.len(), longest);
    let mut random = Random::new(seed);
    // Time in the source that a target time in a stretch corresponds to.
    let source_time = |from: f64, to: f64, target_from: f64, target: f64| {
        let (mut left, mut right) = (from, to);
        for _ in 0..15 {
            let middle = 0.5 * (left + right);
            if target_from + stretched(from, middle) < target {
                left = middle;
            } else {
                right = middle;
            }
        }
        0.5 * (left + right)
    };
    let mut copy_noise = |out: &mut Output, from: f64, to: f64, shift: f64| {
        let target_from = from + shift;
        let target_to = target_from + stretched(from, to);
        let mut width = random.uniform(0.008, 0.012);
        let mut target = target_from + 0.5 * width;
        while target < target_to {
            let time = source_time(from, to, target_from, target);
            out.bell(time, width, width, target);
            width = random.uniform(0.008, 0.012);
            target += width;
        }
        shift + ((target_to - target_from) - (to - from))
    };

    let (mut shift, mut handled) = (0.0, axis.xmin);
    let mut rest = pulses.times.as_slice();
    while let (Some(&first), false) = (rest.first(), pitch.points.is_empty()) {
        let period_at = |t: f64| 1.0 / pitch.value_at(t).unwrap_or(f64::NAN);
        let count = 1 + rest
            .windows(2)
            .take_while(|w| w[1] - w[0] <= longest)
            .count();
        let last = rest[count - 1];
        rest = &rest[count..];

        // The first and last pulse are in the middle of their periods.
        let from = first - 0.5 * period_at(first);
        let to = last + 0.5 * period_at(last);
        shift = copy_noise(&mut out, handled, from, shift);
        let target_from = from + shift;
        let target_to = target_from + stretched(from, to);
        let mut target = target_from + 0.5 * period_at(first);
        while target < target_to {
            let time = source_time(from, to, target_from, target);
            let period = period_at(time);
            out.period(pulses, time, period, period, target);
            target += period;
        }
        shift += (target_to - target_from) - (to - from);
        handled = to;
    }
    copy_noise(&mut out, handled, axis.xmax, shift);

    let mut axis = axis;
    let xmax = axis.xmin + new_duration;
    if (xmax - axis.xmax).abs() >= 1e-12 {
        axis.xmax = xmax;
    }
    axis.nx = (axis.low_index(axis.xmax) + 1).clamp(0, out.samples.len() as isize) as usize;
    out.samples.truncate(axis.nx);
    if axis.nx == 0 {
        return Err(Error::Analysis(
            "Nothing would be left of the recording.".into(),
        ));
    }
    Ok(Sound {
        axis,
        channels: vec![out.samples],
    })
}

/// `PitchTier_to_PointProcess`: one pulse for every unit of area under the pitch curve. There can be
/// at most `highest` pulses per second.
pub fn pitch_tier_pulses(pitch: &Tier, highest: f64) -> Result<Pulses> {
    if !(pitch.xmin.is_finite() && pitch.xmax.is_finite())
        || !pitch.points.iter().all(|p| {
            p.value > 0.0 && p.value <= highest && p.time >= pitch.xmin && p.time <= pitch.xmax
        })
    {
        return Err(Error::Setting(format!(
            "Pitch points must lie between 0 and {highest:.0} Hz, and within the time range."
        )));
    }
    Ok(Pulses {
        xmin: pitch.xmin,
        xmax: pitch.xmax,
        times: pulses_at_pitch(pitch),
    })
}

/// See [`pitch_tier_pulses`].
fn pulses_at_pitch(pitch: &Tier) -> Vec<f64> {
    let mut times = Vec::new();
    let (Some(first), Some(last)) = (pitch.points.first(), pitch.points.last()) else {
        return times;
    };
    let mut corners = vec![(pitch.xmin, first.value)];
    corners.extend(pitch.points.iter().map(|p| (p.time, p.value)));
    corners.push((pitch.xmax, last.value));
    let mut area = 0.5;
    for w in corners.windows(2) {
        let ((t1, f1), (t2, f2)) = (w[0], w[1]);
        area += (t2 - t1) * 0.5 * (f1 + f2);
        while area >= 1.0 {
            let slope = (f2 - f1) / (t2 - t1);
            area -= 1.0;
            let discriminant = f2 * f2 - 2.0 * area * slope;
            times.push(t2 - 2.0 * area / (f2 + discriminant.max(0.0).sqrt()));
        }
    }
    times
}

/// Whether `t` is in a voiced stretch, or within half a period of one.
fn is_voiced(pulses: &Pulses, t: f64) -> bool {
    let Some(i) = pulses.nearest_index(t) else {
        return false;
    };
    let middle = pulses.times[i];
    let near = |other: Option<&f64>| {
        let half = 0.5 * (other? - middle);
        (2.0 * half.abs() <= LONGEST_PERIOD).then_some(half)
    };
    let left = near(i.checked_sub(1).and_then(|h| pulses.times.get(h)));
    let right = near(pulses.times.get(i + 1));
    left.is_some_and(|half| t <= middle || t < middle - half)
        || right.is_some_and(|half| t >= middle || t > middle - half)
}

/// The sound being built, on the time axis of the source.
struct Output<'a> {
    source: &'a Sound,
    input: &'a [f64],
    samples: Vec<f64>,
    longest: f64,
}

impl<'a> Output<'a> {
    fn new(source: &'a Sound, input: &'a [f64], length: usize, longest: f64) -> Self {
        Output {
            source,
            input,
            samples: vec![0.0; length],
            longest,
        }
    }

    /// Input samples from `from` up to but not including `to`, so that adjacent stretches do not overlap.
    fn stretch(&self, from: f64, to: f64) -> &'a [f64] {
        let axis = &self.source.axis;
        let begin = axis.high_index(from).max(0) as usize;
        let end = axis.high_index(to).clamp(0, self.input.len() as isize) as usize;
        self.input.get(begin..end).unwrap_or_default()
    }

    /// Adds samples, of which the first goes to index `at`; `weight` gets the phase from 0 to pi.
    fn add(&mut self, stretch: &[f64], at: isize, weight: fn(f64) -> f64) {
        let step = PI / stretch.len() as f64;
        for (i, x) in stretch.iter().enumerate() {
            let sample = usize::try_from(at + i as isize)
                .ok()
                .and_then(|k| self.samples.get_mut(k));
            if let Some(y) = sample {
                *y += x * weight(step * (i as f64 + 0.5));
            }
        }
    }

    /// `from..to` with increasing weight, ending at `target_end`.
    fn rise(&mut self, from: f64, to: f64, target_end: f64) {
        let stretch = self.stretch(from, to);
        let at = self.source.axis.high_index(target_end) - stretch.len() as isize;
        self.add(stretch, at, |phase| 0.5 * (1.0 - phase.cos()));
    }

    /// `from..to` with decreasing weight, starting at `target_start`.
    fn fall(&mut self, from: f64, to: f64, target_start: f64) {
        let at = self.source.axis.high_index(target_start);
        self.add(self.stretch(from, to), at, |phase| {
            0.5 * (1.0 + phase.cos())
        });
    }

    fn bell(&mut self, middle: f64, left_width: f64, right_width: f64, target: f64) {
        self.rise(middle - left_width, middle, target);
        self.fall(middle, middle + right_width, target);
    }

    /// The period around the pulse nearest to `time`, no wider than the original periods.
    fn period(&mut self, pulses: &Pulses, time: f64, left: f64, right: f64, target: f64) {
        let Some(i) = pulses.nearest_index(time) else {
            return;
        };
        let middle = pulses.times[i];
        let narrow = |width: f64, neighbour: Option<&f64>| {
            let distance = neighbour.map_or(f64::INFINITY, |t| (t - middle).abs());
            if distance <= self.longest {
                width.min(distance)
            } else {
                width
            }
        };
        let previous = i.checked_sub(1).and_then(|h| pulses.times.get(h));
        let left = narrow(left, previous);
        let right = narrow(right, pulses.times.get(i + 1));
        self.bell(middle, left, right, target);
    }

    /// Copies a stretch unchanged to the same time, replacing what is there.
    fn flat(&mut self, from: f64, to: f64) {
        let stretch = self.stretch(from, to);
        let begin = self.source.axis.high_index(from).max(0) as usize;
        if let Some(target) = self.samples.get_mut(begin..begin + stretch.len()) {
            target.copy_from_slice(stretch);
        }
    }
}

/// MT19937-64, so that results can be compared with Praat's for the same seed.
struct Random {
    state: [u64; Self::N],
    index: usize,
}

impl Random {
    const N: usize = 312;
    const M: usize = 156;

    fn new(seed: u64) -> Self {
        let mut state = [seed; Self::N];
        for i in 1..Self::N {
            let previous = state[i - 1];
            state[i] = 6364136223846793005_u64
                .wrapping_mul(previous ^ (previous >> 62))
                .wrapping_add(i as u64);
        }
        Random {
            state,
            index: Self::N,
        }
    }

    fn uniform(&mut self, low: f64, high: f64) -> f64 {
        if self.index == Self::N {
            for i in 0..Self::N {
                let x = (self.state[i] & 0xFFFF_FFFF_8000_0000)
                    | (self.state[(i + 1) % Self::N] & 0x7FFF_FFFF);
                let magic = if x & 1 == 1 { 0xB502_6F5A_A966_19E9 } else { 0 };
                self.state[i] = self.state[(i + Self::M) % Self::N] ^ (x >> 1) ^ magic;
            }
            self.index = 0;
        }
        let mut x = self.state[self.index];
        self.index += 1;
        x ^= (x >> 29) & 0x5555_5555_5555_5555;
        x ^= (x << 17) & 0x71D6_7FFF_EDA6_0000;
        x ^= (x << 37) & 0xFFF7_EEE0_0000_0000;
        x ^= x >> 43;
        low + (high - low) * ((x >> 11) as f64 / (1_u64 << 53) as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tier(points: &[(f64, f64)]) -> Tier {
        Tier {
            xmin: 0.0,
            xmax: 0.5,
            points: points
                .iter()
                .map(|&(time, value)| TierPoint { time, value })
                .collect(),
        }
    }

    fn tone() -> (Sound, Pulses) {
        let x = (0..5000)
            .map(|i| (i as f64 * 0.0628).sin() + 0.25)
            .collect();
        let pulses = Pulses {
            xmin: 0.0,
            xmax: 0.5,
            times: (0..50).map(|i| 0.0025 + 0.01 * i as f64).collect(),
        };
        (Sound::new(10000.0, vec![x]), pulses)
    }

    #[test]
    fn impossible_settings_are_refused() {
        let (sound, pulses) = tone();
        let good = tier(&[(0.1, 100.0)]);
        for bad in [0.0, -100.0, f64::NAN, f64::INFINITY, 6000.0] {
            assert!(resynthesise(&sound, &pulses, &tier(&[(0.1, bad)]), &tier(&[])).is_err());
        }
        for bad in [-1.0, f64::NAN, f64::INFINITY, 3.5] {
            assert!(resynthesise(&sound, &pulses, &good, &tier(&[(0.1, bad)])).is_err());
        }
        for bad in [-1.0, 0.6, f64::NAN, f64::INFINITY] {
            assert!(resynthesise(&sound, &pulses, &tier(&[(bad, 100.0)]), &tier(&[])).is_err());
            assert!(resynthesise(&sound, &pulses, &good, &tier(&[(bad, 1.0)])).is_err());
        }
        assert!(resynthesise(&sound, &pulses, &good, &tier(&[(0.1, 0.0)])).is_err());
        let empty = Sound::new(10000.0, vec![vec![]]);
        assert!(resynthesise(&empty, &pulses, &tier(&[]), &tier(&[])).is_err());
    }

    #[test]
    fn nothing_voiced_is_still_a_sound() {
        let (sound, mut pulses) = tone();
        for times in [vec![], vec![0.2], vec![0.1, 0.4]] {
            pulses.times = times;
            for pitch in [tier(&[]), tier(&[(0.1, 100.0)])] {
                let same = resynthesise(&sound, &pulses, &pitch, &tier(&[])).unwrap();
                assert_eq!(same.axis, sound.axis);
                let twice = resynthesise(&sound, &pulses, &pitch, &tier(&[(0.1, 2.0)])).unwrap();
                assert_eq!(twice.axis.nx, 10000);
                assert!(twice.channels[0].iter().all(|x| x.is_finite()));
            }
        }
    }

    #[test]
    fn stylising_keeps_the_ends() {
        let mut t = tier(&[(0.0, 100.0), (0.1, 124.0), (0.2, 150.0), (0.3, 99.0)]);
        stylise(&mut t, 1.0);
        assert_eq!(t.points.len(), 3);
        stylise(&mut t, f64::INFINITY);
        assert_eq!(t.points.len(), 2);
        stylise(&mut t, f64::NAN);
        stylise(&mut tier(&[]), 1.0);
        stylise(&mut tier(&[(0.0, 1.0)]), 1.0);
    }
}
