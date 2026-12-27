//! How loudness, spectrum and voicing change during a trial: what is needed to find the sound and the vowel in it.
use praatrs_core::{
    fft::RealFft,
    pitch::{self, PitchMethod, PitchSettings},
    Sound,
};
use std::{cell::RefCell, ops::Range, rc::Rc};

/// Transforms of the lengths used last: making one takes as long as using it many times, and trials have few lengths.
pub(crate) fn transform(n: usize) -> Rc<RealFft> {
    const KEPT: usize = 12;
    thread_local! {
        static MADE: RefCell<Vec<(usize, Rc<RealFft>)>> = const { RefCell::new(Vec::new()) };
    }
    MADE.with_borrow_mut(|made| {
        if let Some((_, fft)) = made.iter().find(|m| m.0 == n) {
            return fft.clone();
        }
        let fft = Rc::new(RealFft::new(n));
        if made.len() == KEPT {
            made.remove(0);
        }
        made.push((n, fft.clone()));
        fft
    })
}

/// Seconds between frames.
pub const STEP: f64 = 0.002;
const WINDOW: f64 = 0.020;
const PITCH_STEP: f64 = 0.004;

/// Level that stands for silence (dB re full scale).
const FLOOR: f32 = -120.0;

/// One value per frame, `STEP` apart; frame `i` is centred on `i * STEP`. Levels are in dB re full scale.
#[derive(Debug, Clone, Default)]
pub struct Contour {
    /// Everything above 60 Hz.
    pub level: Vec<f32>,
    /// 60 to 400 Hz: voicing, also through a closed mouth.
    pub low: Vec<f32>,
    /// 400 to 1000 Hz.
    pub middle: Vec<f32>,
    /// 1000 to 4000 Hz: only strong when the mouth is open.
    pub upper: Vec<f32>,
    /// Above 4000 Hz: friction and bursts.
    pub high: Vec<f32>,
    /// Strength of the periodicity, 0 to 1; 0 if voiceless.
    pub voicing: Vec<f32>,
    /// NaN if voiceless.
    pub f0: Vec<f32>,
}

const BANDS: [f64; 5] = [60.0, 400.0, 1000.0, 4000.0, 1e9];

impl Contour {
    pub fn new(samples: &[f64], rate: f64) -> Contour {
        let frames = (samples.len() as f64 / rate / STEP) as usize + 1;
        let spectra = Spectra::new(samples, rate, WINDOW);
        let mut c = Contour::default();
        let edges = BANDS.map(|f| ((f / spectra.bin_width).round() as usize).min(spectra.bins()));
        for i in 0..frames {
            let power = spectra.power_at(i as f64 * STEP);
            let band = |a: usize, b: usize| decibels(power[a..b.max(a)].iter().sum());
            c.low.push(band(edges[0], edges[1]));
            c.middle.push(band(edges[1], edges[2]));
            c.upper.push(band(edges[2], edges[3]));
            c.high.push(band(edges[3], edges[4]));
            c.level.push(band(edges[0], edges[4]));
        }
        c.voicing = vec![0.0; frames];
        c.f0 = vec![f32::NAN; frames];
        let settings = PitchSettings {
            time_step: Some(PITCH_STEP),
            // Creaky vowels of low voices go below the usual 75 Hz.
            floor: 60.0,
            ceiling: 500.0,
            max_candidates: 6,
            ..PitchSettings::standard(PitchMethod::RawAc)
        };
        // Too short for a pitch analysis: voiceless.
        if let Ok(p) = pitch::analyse(&Sound::new(rate, vec![samples.to_vec()]), &settings) {
            for i in 0..frames {
                let nearest = p.axis.nearest_index(i as f64 * STEP);
                let inside = usize::try_from(nearest).ok().filter(|n| *n < p.axis.nx);
                if let Some((n, f0)) = inside.and_then(|n| Some((n, p.hertz(n)?))) {
                    c.f0[i] = f0 as f32;
                    c.voicing[i] = p.frames[n]
                        .candidates
                        .first()
                        .map_or(0.0, |x| x.strength as f32);
                }
            }
        }
        c
    }

    /// Moments at which there is nothing but the room, at most `most`; none if the recording has less than 0.1 s of it.
    pub fn quiet_times(&self, most: usize) -> Vec<f64> {
        let mut sorted = self.level.clone();
        sorted.sort_by(f32::total_cmp);
        let (Some(low), Some(high)) = (sorted.get(sorted.len() / 20), sorted.last()) else {
            return Vec::new();
        };
        // A hum counts as voiced, so only the level tells.
        let quiet: Vec<usize> = (0..self.frames())
            .filter(|i| self.level[*i] < low + 3.0)
            .collect();
        if (quiet.len() as f64) * STEP < 0.1 || high - low < 10.0 {
            return Vec::new();
        }
        let step = quiet.len().div_ceil(most.max(1));
        quiet
            .into_iter()
            .step_by(step)
            .map(|i| self.time(i))
            .collect()
    }

    pub fn frames(&self) -> usize {
        self.level.len()
    }

    pub fn time(&self, frame: usize) -> f64 {
        frame as f64 * STEP
    }

    pub fn range(&self, from: f64, to: f64) -> Range<usize> {
        let limit = |t: f64| ((t / STEP).round().max(0.0) as usize).min(self.frames());
        limit(from)..limit(to).max(limit(from))
    }
}

pub fn decibels(power: f64) -> f32 {
    (10.0 * power.log10()).max(f64::from(FLOOR)) as f32
}

/// Short-term power spectra. The powers of a frame add up to the mean square of the signal around it.
struct Spectra<'a> {
    samples: &'a [f64],
    rate: f64,
    window: Vec<f64>,
    size: usize,
    fft: Rc<RealFft>,
    bin_width: f64,
}

impl<'a> Spectra<'a> {
    fn new(samples: &'a [f64], rate: f64, length: f64) -> Self {
        let n = ((length * rate) as usize).max(4);
        let mut window: Vec<f64> = (0..n)
            .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * (i as f64 + 0.5) / n as f64).cos())
            .collect();
        let size = n.next_power_of_two();
        // Parseval, and two sides of the spectrum.
        let energy: f64 = window.iter().map(|w| w * w).sum();
        let scale = (2.0 / (energy * size as f64)).sqrt();
        window.iter_mut().for_each(|w| *w *= scale);
        Spectra {
            samples,
            rate,
            window,
            size,
            fft: transform(size),
            bin_width: rate / size as f64,
        }
    }

    fn bins(&self) -> usize {
        self.size / 2 + 1
    }

    fn power_at(&self, t: f64) -> Vec<f64> {
        let start = (t * self.rate).round() as isize - self.window.len() as isize / 2;
        let frame: Vec<f64> = self
            .window
            .iter()
            .zip(start..)
            .map(|(w, i)| {
                usize::try_from(i)
                    .ok()
                    .and_then(|i| self.samples.get(i))
                    .map_or(0.0, |x| x * w)
            })
            .collect();
        self.fft
            .forward(&frame)
            .iter()
            .map(|b| b.norm_sqr())
            .collect()
    }
}

/// The mean spectrum of a stretch of sound, smoothed so that harmonics do not show: level (dB) by frequency.
#[derive(Debug, Clone, Default)]
pub struct Envelope {
    bin_width: f64,
    level: Vec<f32>,
}

impl Envelope {
    pub fn new(samples: &[f64], rate: f64, from: f64, to: f64, f0: Option<f64>) -> Envelope {
        let count = (((to - from) / 0.008) as usize).clamp(1, 200);
        let at = |i: usize| from + (to - from) * (i as f64 + 0.5) / count as f64;
        Envelope::at_times(samples, rate, &(0..count).map(at).collect::<Vec<_>>(), f0)
    }

    /// The mean around these moments.
    pub fn at_times(samples: &[f64], rate: f64, times: &[f64], f0: Option<f64>) -> Envelope {
        let spectra = Spectra::new(samples, rate, 0.032);
        let mut sum = vec![0.0; spectra.bins()];
        for t in times {
            let power = spectra.power_at(*t);
            sum.iter_mut()
                .zip(&power)
                .for_each(|(s, p)| *s += p / times.len() as f64);
        }
        // Wide enough to cover the distance between harmonics.
        let reach =
            (0.6 * f0.unwrap_or(150.0).clamp(100.0, 400.0) / spectra.bin_width).ceil() as usize;
        let level = (0..sum.len())
            .map(|i| {
                let (mut total, mut weights) = (0.0, 0.0);
                let first = i.saturating_sub(reach);
                for (j, power) in sum
                    .iter()
                    .enumerate()
                    .skip(first)
                    .take(i + reach + 1 - first)
                {
                    let w = 1.0 - i.abs_diff(j) as f64 / (reach + 1) as f64;
                    total += w * power;
                    weights += w;
                }
                decibels(total / weights)
            })
            .collect();
        Envelope {
            bin_width: spectra.bin_width,
            level,
        }
    }

    pub fn at(&self, frequency: f64) -> f64 {
        let i = (frequency / self.bin_width).round().max(0.0) as usize;
        f64::from(
            self.level
                .get(i)
                .or(self.level.last())
                .copied()
                .unwrap_or(FLOOR),
        )
    }

    /// The highest level between two frequencies, with 6 dB per octave added, as speech falls off at about that rate.
    pub fn highest(&self, from: f64, to: f64) -> f64 {
        let index = |f: f64| ((f / self.bin_width).round().max(1.0) as usize).min(self.level.len());
        (index(from)..index(to).max(index(from)))
            .map(|i| self.tilted(i as f64 * self.bin_width))
            .fold(f64::from(FLOOR), f64::max)
    }

    /// How far the clearest peak between two formants stands out on both sides (dB); 0 if there is none. A formant that was
    /// skipped shows there.
    pub fn peak_between(&self, lower: f64, upper: f64) -> f64 {
        let index = |f: f64| ((f / self.bin_width).round().max(1.0) as usize).min(self.level.len());
        let part: Vec<f64> = (index(lower)..index(upper).max(index(lower)))
            .map(|i| self.tilted(i as f64 * self.bin_width))
            .collect();
        let lowest_so_far = |levels: &mut dyn Iterator<Item = &f64>| -> Vec<f64> {
            levels
                .scan(f64::MAX, |low, l| {
                    *low = low.min(*l);
                    Some(*low)
                })
                .collect()
        };
        let before = lowest_so_far(&mut part.iter());
        let after = lowest_so_far(&mut part.iter().rev());
        let stands_out = part
            .iter()
            .zip(before.iter().zip(after.iter().rev()))
            .map(|(l, (a, b))| l - a.max(*b));
        stands_out.fold(0.0, f64::max)
    }

    pub fn tilted(&self, frequency: f64) -> f64 {
        self.at(frequency) + 6.0 * (frequency.max(50.0) / 1000.0).log2()
    }
}
