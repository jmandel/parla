//! Vowels in the plane of F1 and F2: measuring them in labelled intervals, frequency scales (melder/NUMear.cpp, by Paul
//! Boersma), and means and ellipses for each vowel as "Draw ellipses" of a Table draws them (dwtools/SSCP.cpp and
//! Table_extensions.cpp, by David Weenink).
use crate::{formant::Formant, track::Accumulator};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, f64::consts::TAU};

/// Where in an interval a vowel is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VowelPart {
    /// Median over the middle half.
    MiddleHalf,
    /// The value at the middle, interpolated between frames.
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct VowelMeasurement {
    pub start: f64,
    pub end: f64,
    pub duration: f64,
    /// F1 to F4 in Hz; `None` where the analysis has no such formant.
    pub formants: [Option<f64>; 4],
}

pub fn measure(formant: &Formant, start: f64, end: f64, part: VowelPart) -> VowelMeasurement {
    let duration = end - start;
    let value = |i: usize| {
        let n = i + 1;
        match part {
            VowelPart::Middle => formant.value_at_time(n, 0.5 * (start + end)),
            // An empty range would mean the whole recording.
            VowelPart::MiddleHalf if duration > 0.0 => {
                let quarter = 0.25 * duration;
                formant.quantile(n, start + quarter, end - quarter, 0.5)
            }
            VowelPart::MiddleHalf => None,
        }
    };
    VowelMeasurement {
        start,
        end,
        duration,
        formants: std::array::from_fn(value),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FrequencyScale {
    Hertz,
    Bark,
    Mel,
    Erb,
    /// To base 10.
    Logarithmic,
}

impl FrequencyScale {
    /// `None` for frequencies that are not on the scale.
    pub fn from_hertz(self, hertz: f64) -> Option<f64> {
        let value = match self {
            _ if hertz.is_nan() || hertz < 0.0 => return None,
            FrequencyScale::Hertz => hertz,
            FrequencyScale::Bark => {
                let r = hertz / 650.0;
                7.0 * (r + (1.0 + r * r).sqrt()).ln()
            }
            FrequencyScale::Mel => 550.0 * (1.0 + hertz / 550.0).ln(),
            FrequencyScale::Erb => 11.17 * ((hertz + 312.0) / (hertz + 14680.0)).ln() + 43.0,
            FrequencyScale::Logarithmic => hertz.log10(),
        };
        value.is_finite().then_some(value)
    }

    pub fn to_hertz(self, value: f64) -> Option<f64> {
        let hertz = match self {
            FrequencyScale::Logarithmic => 10f64.powf(value),
            _ if value.is_nan() || value < 0.0 => return None,
            FrequencyScale::Hertz => value,
            FrequencyScale::Bark => 650.0 * (value / 7.0).sinh(),
            FrequencyScale::Mel => 550.0 * ((value / 550.0).exp() - 1.0),
            FrequencyScale::Erb => {
                let r = ((value - 43.0) / 11.17).exp();
                (14680.0 * r - 312.0) / (1.0 - r)
            }
        };
        (hertz.is_finite() && hertz >= 0.0).then_some(hertz)
    }
}

/// How large an ellipse is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EllipseSize {
    /// Standard deviations. One holds 39% of a normal distribution, two hold 86%.
    Sigmas(f64),
    /// From 0 to 1; Praat's "confidence ellipse": for many vowels, the share of a normal distribution that it holds.
    Confidence(f64),
}

/// A vowel in the plane, in Hz.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VowelMark {
    pub label: String,
    pub f1: f64,
    pub f2: f64,
}

/// All marks with one label. In the plane, x is F2 and y is F1, in the units of the scale.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VowelGroup {
    pub label: String,
    pub count: usize,
    /// The mean, converted back to Hz.
    pub f1: f64,
    pub f2: f64,
    pub mean: Place,
    /// `None` for a single mark.
    pub covariance: Option<Covariance>,
    pub ellipse: Option<Ellipse>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Place {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Covariance {
    pub xx: f64,
    pub xy: f64,
    pub yy: f64,
}

/// Around the mean.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Ellipse {
    /// Half the length of the axes, the longer one first.
    pub semiaxes: [f64; 2],
    /// Of the longer axis with the direction of x, in radians.
    pub angle: f64,
}

/// Points in the outline that Praat draws, of which the last is the first again.
const OUTLINE: usize = 101;

impl Ellipse {
    pub fn outline(&self, centre: Place) -> Vec<Place> {
        let [a, b] = self.semiaxes;
        let (sin, cos) = self.angle.sin_cos();
        (0..OUTLINE)
            .map(|i| {
                let phi = i as f64 * (TAU / (OUTLINE - 1) as f64);
                let (x, y) = (a * phi.cos(), b * phi.sin());
                Place {
                    x: centre.x + cos * x - sin * y,
                    y: centre.y + sin * x + cos * y,
                }
            })
            .collect()
    }
}

/// Mean, covariance and ellipse for each label, in the order of the labels. Marks that are not on the scale do not count.
pub fn summarise(marks: &[VowelMark], scale: FrequencyScale, size: EllipseSize) -> Vec<VowelGroup> {
    let mut groups: BTreeMap<&str, Vec<Place>> = BTreeMap::new();
    for mark in marks {
        if let (Some(x), Some(y)) = (scale.from_hertz(mark.f2), scale.from_hertz(mark.f1)) {
            groups.entry(&mark.label).or_default().push(Place { x, y });
        }
    }
    let group = |(label, places): (&str, Vec<Place>)| {
        let n = places.len();
        let sum = |value: &dyn Fn(&Place) -> f64| {
            let sum: Accumulator = places.iter().map(value).collect();
            sum.value()
        };
        let mean = Place {
            x: sum(&|p| p.x) / n as f64,
            y: sum(&|p| p.y) / n as f64,
        };
        let products = |a: fn(&Place) -> f64, b: fn(&Place) -> f64| {
            sum(&|p| (a(p) - a(&mean)) * (b(p) - b(&mean))) / (n - 1) as f64
        };
        let covariance = (n > 1).then(|| Covariance {
            xx: products(|p| p.x, |p| p.x),
            xy: products(|p| p.x, |p| p.y),
            yy: products(|p| p.y, |p| p.y),
        });
        Some(VowelGroup {
            label: label.to_owned(),
            count: n,
            f1: scale.to_hertz(mean.y)?,
            f2: scale.to_hertz(mean.x)?,
            mean,
            covariance,
            ellipse: covariance.and_then(|c| ellipse(&c, n, size)),
        })
    };
    groups.into_iter().filter_map(group).collect()
}

/// `None` if the size makes none, as "confidence" does for two vowels.
fn ellipse(c: &Covariance, n: usize, size: EllipseSize) -> Option<Ellipse> {
    let factor = match size {
        EllipseSize::Sigmas(sigmas) => sigmas,
        EllipseSize::Confidence(share) => {
            // Praat takes the confidence region of a mean (Johnson 1998) with the sums of squares in place of the
            // covariances, which makes it a region for single vowels.
            let rest = n.checked_sub(2).filter(|&m| m > 0)? as f64;
            let n = n as f64;
            (inverse_fisher_q(1.0 - share, rest)? * 2.0 * (n - 1.0) * (n - 1.0) / (n * rest)).sqrt()
        }
    };
    if !(factor > 0.0 && factor.is_finite()) {
        return None;
    }
    // Eigenvalues and the direction of the first eigenvector.
    let half_sum = 0.5 * (c.xx + c.yy);
    let half_difference = 0.5 * (c.xx - c.yy);
    let root = half_difference.hypot(c.xy);
    let large = half_sum + root;
    // As the quotient of the determinant this is exact also for narrow ellipses.
    let small = if large > 0.0 {
        ((c.xx * c.yy - c.xy * c.xy) / large).max(0.0)
    } else {
        0.0
    };
    Some(Ellipse {
        semiaxes: [factor * large.sqrt(), factor * small.sqrt()],
        angle: 0.5 * c.xy.atan2(half_difference),
    })
}

/// The value that an F ratio with 2 and `m` degrees of freedom exceeds with probability `q`.
fn inverse_fisher_q(q: f64, m: f64) -> Option<f64> {
    (q > 0.0 && q <= 1.0).then(|| 0.5 * m * (q.powf(-2.0 / m) - 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(label: &str, f1: f64, f2: f64) -> VowelMark {
        VowelMark {
            label: label.into(),
            f1,
            f2,
        }
    }

    #[test]
    fn scales_go_both_ways() {
        use FrequencyScale::*;
        for scale in [Hertz, Bark, Mel, Erb, Logarithmic] {
            for hertz in [50.0, 440.0, 1000.0, 5500.0] {
                let back = scale.to_hertz(scale.from_hertz(hertz).unwrap()).unwrap();
                assert!((back / hertz - 1.0).abs() < 1e-12, "{scale:?} {hertz}");
            }
            assert_eq!(scale.from_hertz(-1.0), None);
            assert_eq!(scale.from_hertz(f64::NAN), None);
            assert_eq!(scale.to_hertz(f64::NAN), None);
        }
        assert_eq!(Logarithmic.from_hertz(0.0), None);
        assert_eq!(Erb.to_hertz(43.0), None);
    }

    #[test]
    fn few_or_equal_marks_have_no_or_a_flat_ellipse() {
        let size = EllipseSize::Sigmas(2.0);
        let scale = FrequencyScale::Hertz;
        let one = summarise(&[mark("a", 700.0, 1300.0)], scale, size);
        assert_eq!((one[0].covariance, one[0].ellipse), (None, None));
        let two = [mark("a", 700.0, 1300.0), mark("a", 800.0, 1500.0)];
        let flat = summarise(&two, scale, size)[0].ellipse.unwrap();
        assert!(flat.semiaxes[0] > 300.0 && flat.semiaxes[1] < 1e-3);
        assert_eq!(
            summarise(&two, scale, EllipseSize::Confidence(0.95))[0].ellipse,
            None
        );
        let same = vec![mark("a", 700.0, 1300.0); 5];
        let point = summarise(&same, scale, size)[0].ellipse.unwrap();
        assert_eq!(point.semiaxes, [0.0, 0.0]);
        assert!(summarise(&two, scale, EllipseSize::Sigmas(f64::NAN))[0]
            .ellipse
            .is_none());
        assert!(summarise(&[], scale, size).is_empty());
        assert!(summarise(&[mark("a", f64::NAN, 1.0)], scale, size).is_empty());
    }
}
