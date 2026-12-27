//! How loud a formant is: `Formant_Spectrogram_to_IntensityTier` (LPC/Formant_extensions.cpp), by David Weenink.
use super::Formant;
use crate::{
    spectrogram::Spectrogram,
    tier::{Tier, TierPoint},
    Error, Result, Sampled,
};

impl Formant {
    /// The power density of the spectrogram, in dB/Hz, at the frequency of formant `n` over time; -213 where there is no
    /// such formant. A point where it changes; none in between where it stays the same. Of a spectrogram of the
    /// same recording.
    pub fn intensity(&self, n: usize, spectrogram: &Spectrogram) -> Result<Tier> {
        let domain = |axis: &Sampled| (axis.xmin, axis.xmax);
        if domain(&self.axis) != domain(&spectrogram.time) {
            return Err(Error::Analysis(
                "The formants and the spectrogram are not of the same recording.".into(),
            ));
        }
        if n == 0 {
            return Err(Error::Setting("Formants are numbered from 1.".into()));
        }
        let (step, mut points) = (self.axis.dx, Vec::new());
        let mut previous: Option<TierPoint> = None;
        for (i, frame) in self.frames.iter().enumerate() {
            let time = self.axis.x(i);
            let power = frame
                .formants
                .get(n - 1)
                .and_then(|f| spectrogram.power_at(time, f.frequency));
            let value = 10.0 * ((power.unwrap_or(0.0) + 1e-30) / 4.0e-10).log10();
            if previous.is_none_or(|p| p.value != value) {
                // The end of a stretch without changes.
                if let Some(p) = previous.filter(|p| p.time < time - 1.5 * step) {
                    points.push(TierPoint {
                        time: time - step,
                        value: p.value,
                    });
                }
                let point = TierPoint { time, value };
                points.push(point);
                previous = Some(point);
            }
        }
        Ok(Tier {
            xmin: self.axis.xmin,
            xmax: self.axis.xmax,
            points,
        })
    }
}
