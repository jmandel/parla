//! Robust linear prediction: LPC/Sound_and_LPC.cpp and dwsys/NUMhuber.cpp, by David Weenink, after Lee (1988);
//! the error function is that of the GNU Scientific Library (specfunc/erfc.c, by J. Theiler and G. Jungman).
use super::LpcFrame;
use crate::{
    elementary::exp,
    formant::RobustSettings,
    longdouble::LongSums,
    pairwise::{mean, sum_of_squares, two_sum},
    svd::Svd,
};
use std::f64::consts::FRAC_1_SQRT_2;

/// What Praat takes for the smallest difference.
const NEGLIGIBLE: f64 = 2.3e-16;

/// Improves the coefficients of one frame after another.
pub(crate) struct Refiner {
    settings: RobustSettings,
    /// Variance of normally distributed numbers of which those beyond `settings.deviations` were moved there.
    clipped_variance: f64,
    errors: Vec<f64>,
    work: Vec<f64>,
    weights: Vec<f64>,
}

impl Refiner {
    pub fn new(settings: &RobustSettings) -> Self {
        let k = settings.deviations;
        let inside = 2.0 * (1.0 - 0.5 * erfc(FRAC_1_SQRT_2 * k)) - 1.0;
        const DENSITY: f64 = 0.398_942_280_401_432_7; // 1 / sqrt(2 pi)
        let density = DENSITY * exp(-0.5 * k * k);
        Refiner {
            settings: *settings,
            clipped_variance: inside + k * k * (1.0 - inside) - 2.0 * k * density,
            errors: Vec::new(),
            work: Vec::new(),
            weights: Vec::new(),
        }
    }

    /// Finds the coefficients again, up to `max_iterations` times, with weights that depend on how well the previous
    /// ones predicted each sample `x`. If that fails, `frame` stays as it is. The gain stays the same in any case.
    pub fn refine(&mut self, x: &[f64], frame: &mut LpcFrame) {
        let order = frame.coefficients.len();
        if order == 0 {
            return;
        }
        let mut a = frame.coefficients.clone();
        let mut scale = 1e308;
        for _ in 0..self.settings.max_iterations.max(1) {
            let previous = scale;
            predict(x, &a, &mut self.errors);
            let location;
            (location, scale) = self.location_and_scale();
            let limit = self.settings.deviations * scale;
            self.weights.clear();
            let weight = |e: &f64| (limit / (e - location).abs()).max(1.0);
            self.weights.extend(self.errors.iter().map(weight));

            let (matrix, right) = covariances(x, &self.weights, order);
            let Some(svd) = Svd::new(matrix, order) else {
                return;
            };
            a = svd.solve(&right);
            let least = (self.settings.tolerance * scale.abs()).max(NEGLIGIBLE);
            if (scale - previous).abs() <= least {
                break;
            }
        }
        frame.coefficients = a;
    }

    /// `NUMstatistics_huber` of the errors: their mean and standard deviation, where errors far from the mean count as
    /// if they were `deviations` away.
    fn location_and_scale(&mut self) -> (f64, f64) {
        const ITERATIONS: usize = 5;
        let RobustSettings {
            deviations,
            tolerance,
            ..
        } = self.settings;
        let work = &mut self.work;
        work.clone_from(&self.errors);
        let mut location = median(work);
        work.iter_mut().for_each(|x| *x = (*x - location).abs());
        let mut scale = 1.4826 * median(work);
        if scale > 0.0 {
            let freedom = (self.errors.len() - 1) as f64;
            for _ in 0..ITERATIONS {
                let previous = (location, scale);
                let (low, high) = (location - deviations * scale, location + deviations * scale);
                for (clipped, &e) in work.iter_mut().zip(&self.errors) {
                    *clipped = if e < low {
                        low
                    } else if e > high {
                        high
                    } else {
                        e
                    };
                }
                location = mean(work);
                work.iter_mut().for_each(|x| *x -= location);
                scale = (sum_of_squares(work) / (freedom * self.clipped_variance)).sqrt();
                let far = |now: f64, before: f64| {
                    (now - before).abs() > (tolerance * now.abs()).max(NEGLIGIBLE)
                };
                if !far(location, previous.0) && !far(scale, previous.1) {
                    break;
                }
            }
        }
        (location, scale)
    }
}

/// The errors of the prediction of each sample from the earlier ones in the frame: `VECfilterInverse_inplace`.
fn predict(x: &[f64], coefficients: &[f64], errors: &mut Vec<f64>) {
    errors.clear();
    errors.extend_from_slice(x);
    for (k, a) in coefficients.iter().enumerate() {
        for (e, earlier) in errors.iter_mut().skip(k + 1).zip(x) {
            *e += a * earlier;
        }
    }
}

/// Weighted covariances between the samples `i` and `j` earlier, for both from 1 to `order`; and minus those with the
/// sample itself.
fn covariances(x: &[f64], weights: &[f64], order: usize) -> (Vec<f64>, Vec<f64>) {
    let mut matrix = vec![0.0; order * order];
    let mut right = vec![0.0; order];
    if x.len() <= order {
        return (matrix, right);
    }
    let mut set = |i: usize, j: usize, sum: f64| {
        if i == 0 {
            right[j - 1] = -sum;
        } else {
            matrix[(i - 1) * order + j - 1] = sum;
            matrix[(j - 1) * order + i - 1] = sum;
        }
    };
    let lags = Lags::new(x, weights, order);

    // Many sums at once, for the vector instructions: those with the same distance between `i` and `j` read their
    // samples from neighbouring places.
    let mut uncertain = Vec::new();
    for distance in 0..=order {
        for first in (0..=order - distance).step_by(BLOCK) {
            let sums = lags.sums(first, first + distance);
            for (more, sum) in sums.into_iter().enumerate() {
                let (i, j) = (first + more, first + more + distance);
                match sum {
                    _ if j > order || (i, j) == (0, 0) => {} // nobody asked for these
                    Some(sum) => set(i, j, sum),
                    None => uncertain.push((i, j)),
                }
            }
        }
    }
    for some in uncertain.chunks(LANES) {
        let sums = lags.long_sums(some);
        for (&(i, j), sum) in some.iter().zip(sums) {
            set(i, j, sum);
        }
    }
    (matrix, right)
}

/// Pairs of `i` and `j` at a time.
const BLOCK: usize = 4;
/// The same for the slow sums.
const LANES: usize = 8;

/// Sums of products of a sample `i` and one `j` earlier and a weight.
struct Lags<'a> {
    /// Zeroes, so that every block is complete, and then the samples.
    padded: Vec<f64>,
    /// Of the samples from `order` on.
    weights: &'a [f64],
    order: usize,
    /// For each `i`, at least the sum of the squares of the samples `i` earlier, times the weights.
    energies: Vec<f64>,
}

impl<'a> Lags<'a> {
    fn new(x: &[f64], weights: &'a [f64], order: usize) -> Self {
        let padded: Vec<f64> = [0.0; BLOCK - 1].iter().chain(x).copied().collect();
        let weights = &weights[order..];
        let mut lags = Lags {
            padded,
            weights,
            order,
            energies: Vec::new(),
        };
        let blocks = (0..=order).step_by(BLOCK).flat_map(|i| {
            let mut sums = [0.0; BLOCK];
            for (x, w) in lags.earlier(i).zip(weights) {
                for (sum, x) in sums.iter_mut().zip(x) {
                    *sum += x * x * w;
                }
            }
            sums.into_iter().rev()
        });
        lags.energies = blocks.collect();
        lags
    }

    /// For each sample from `order` on, those `i + BLOCK - 1` to `i` earlier.
    fn earlier(&self, i: usize) -> impl Iterator<Item = &[f64; BLOCK]> {
        self.padded[self.order - i..].array_windows()
    }

    /// For `i` and `j` and some more of both, what Praat's sums in 80 bits must round to, if that is certain: the exact
    /// sums, unless Praat's rounding errors, of which the largest possible size is known, can make a difference.
    fn sums(&self, i: usize, j: usize) -> [Option<f64>; BLOCK] {
        // The terms are split at a digit so low that the sum of the upper parts is exact.
        let bounds: [f64; BLOCK] = std::array::from_fn(|l| {
            let more = BLOCK - 1 - l;
            let energy = |i: usize| self.energies.get(i + more).copied().unwrap_or(0.0);
            (energy(i) * energy(j)).sqrt()
        });
        let units = bounds.map(|bound| power(bound) / (1u64 << 49) as f64);
        let rounders = units.map(|unit| unit * 1.5 * (1u64 << 52) as f64);
        let (mut high, mut low, mut powers) = ([0.0; BLOCK], [0.0; BLOCK], [0.0; BLOCK]);
        for ((a, b), w) in self.earlier(i).zip(self.earlier(j)).zip(self.weights) {
            for l in 0..BLOCK {
                let term = a[l] * b[l] * w;
                let upper = (term + rounders[l]) - rounders[l];
                high[l] += upper;
                low[l] += term - upper;
                powers[l] += power(high[l]);
            }
        }
        let n = self.weights.len() as f64;
        std::array::from_fn(|l| {
            let l = BLOCK - 1 - l;
            let usual = (1e-250..1e250).contains(&bounds[l]);
            // Every addition is rounded at the 64th digit. The powers are those of sums that differ a little.
            let praats_errors = 1.01 * powers[l] / 2f64.powi(64) + units[l] * n / 2f64.powi(64);
            let error = praats_errors + n * n * f64::EPSILON * units[l];
            let (sum, rest) = two_sum(high[l], low[l]);
            // Less than half the last digit; below a power of two the digits are smaller.
            let certain = rest.abs() + error < power(sum) * 0.5 * f64::EPSILON;
            (usual && certain && sum != power(sum).copysign(sum)).then_some(sum)
        })
    }

    /// As Praat adds.
    fn long_sums(&self, pairs: &[(usize, usize)]) -> [f64; LANES] {
        let mut sums = LongSums::<LANES>::new();
        let pair = |l: usize| pairs.get(l).copied().unwrap_or((0, 0));
        let place = |i: usize| &self.padded[self.order - i + BLOCK - 1..][..self.weights.len()];
        let a: [&[f64]; LANES] = std::array::from_fn(|l| place(pair(l).0));
        let b: [&[f64]; LANES] = std::array::from_fn(|l| place(pair(l).1));
        for (k, w) in self.weights.iter().enumerate() {
            sums.add(std::array::from_fn(|l| a[l][k] * b[l][k] * w));
        }
        std::array::from_fn(|l| sums.rounded(l))
    }
}

/// The power of two at or below the size of a number.
#[inline(always)]
fn power(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & (0x7ff << 52))
}

/// Changes the order.
fn median(x: &mut [f64]) -> f64 {
    let n = x.len();
    if n < 2 {
        return x.first().copied().unwrap_or(0.0);
    }
    let place = 0.5 * n as f64 + 0.5;
    let left = (place.floor() as usize).clamp(1, n - 1);
    let (below, &mut high, _) = x.select_nth_unstable_by(left, f64::total_cmp);
    let low = below.iter().copied().max_by(f64::total_cmp).unwrap_or(high);
    low + (place - left as f64) * (high - low)
}

/// The complementary error function, for `x >= 0`, with the rounding of `gsl_sf_erfc`.
pub(crate) fn erfc(x: f64) -> f64 {
    // Chebyshev series, up to the order at which GSL stops.
    const TO_1: [f64; 20] = [
        1.060_734_164_217_699_7,
        -0.425_824_458_043_810_4,
        0.049_552_626_796_204_34,
        0.004_492_934_887_683_827,
        -0.001_291_941_046_584_969_6,
        -1.836_389_292_149_396_4e-5,
        2.211_114_704_099_526_4e-5,
        -5.233_374_852_342_572e-7,
        -2.781_847_888_335_379e-7,
        1.411_580_927_488_131_2e-8,
        2.725_712_963_305_617e-9,
        -2.063_439_048_720_706_3e-10,
        -2.142_739_919_967_853_5e-11,
        2.229_902_555_393_582e-12,
        1.362_500_746_506_983e-13,
        -1.951_440_109_222_931e-14,
        -6.856_271_692_317_046e-16,
        1.445_064_928_696_999_3e-16,
        2.459_353_064_605_365e-18,
        -9.295_995_612_205_234e-19,
    ];
    const TO_5: [f64; 25] = [
        0.440_458_320_243_381_1,
        -0.143_958_836_762_168_34,
        0.044_786_499_817_939_265,
        -0.013_343_124_200_271_21,
        0.003_824_682_739_750_47,
        -0.001_058_699_227_195_126_6,
        0.000_283_859_419_210_073_74,
        -7.390_617_066_220_676e-5,
        1.872_531_252_148_917_8e-5,
        -4.625_309_811_649_194_5e-6,
        1.115_586_572_444_328_7e-6,
        -2.630_986_626_508_341e-7,
        6.074_621_227_245_518e-8,
        -1.374_608_655_398_654_4e-8,
        3.051_570_519_054_751_6e-9,
        -6.651_747_897_203_107e-10,
        1.424_833_462_732_078e-10,
        -3.001_411_273_953_239e-11,
        6.221_717_926_453_481e-12,
        -1.269_946_392_256_685e-12,
        2.553_858_830_332_576e-13,
        -5.062_582_375_070_387e-14,
        9.897_054_094_783_273e-15,
        -1.906_859_787_891_922e-15,
        3.508_266_480_327_378_7e-16,
    ];
    const TO_10: [f64; 20] = [
        1.116_849_901_235_457,
        0.003_736_240_359_381_998_6,
        -0.000_916_623_948_045_470_2,
        0.000_199_094_325_044_940_83,
        -4.027_638_491_865_007e-5,
        7.765_152_646_970_611e-6,
        -1.444_647_942_066_890_8e-6,
        2.613_119_303_434_639_3e-7,
        -4.618_330_266_348_441_6e-8,
        8.002_531_115_129_436e-9,
        -1.362_911_148_627_930_2e-9,
        2.285_704_830_901_608_7e-10,
        -3.780_225_215_632_518e-11,
        6.172_536_838_745_282_5e-12,
        -9.960_192_909_553_168e-13,
        1.589_531_437_069_807_7e-13,
        -2.510_459_710_471_625e-14,
        3.926_078_289_891_258e-15,
        -6.079_706_193_841_603e-16,
        9.126_006_072_647_948e-17,
    ];
    let series = |c: &[f64], t: f64| {
        let y = (2.0 * t + 1.0 - 1.0) / 2.0; // GSL's rounding
        let (mut d, mut dd) = (0.0, 0.0);
        for c in c[1..].iter().rev() {
            (d, dd) = (2.0 * y * d - dd + c, d);
        }
        y * d - dd + 0.5 * c[0]
    };
    if x <= 1.0 {
        series(&TO_1, 2.0 * x - 1.0)
    } else if x <= 5.0 {
        exp(-x * x) * series(&TO_5, 0.5 * (x - 3.0))
    } else if x < 10.0 {
        exp(-x * x) / x * series(&TO_10, (2.0 * x - 15.0) / 5.0)
    } else {
        0.0 // below 1e-44, and only ever subtracted from 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_function() {
        for (x, known) in [
            (0.0, 1.0),
            (0.5, 0.479_500_122_186_953_5),
            (1.0, 0.157_299_207_050_285_13),
            (2.0, 0.004_677_734_981_047_266),
            (6.0, 2.151_973_671_249_891e-17),
        ] {
            assert!((erfc(x) - known).abs() < 1e-15 * known.max(1e-3), "{x}");
        }
    }

    #[test]
    fn unusual_frames_do_not_panic() {
        for settings in [
            RobustSettings::default(),
            RobustSettings {
                deviations: 1e-300,
                max_iterations: 0,
                tolerance: f64::NAN,
            },
        ] {
            let mut refiner = Refiner::new(&settings);
            for x in [
                vec![],
                vec![0.0; 5],
                vec![1.0; 50],
                vec![1e200; 50],
                vec![1e-200; 50],
                vec![f64::NAN; 50],
            ] {
                for order in [0, 1, 10, 60] {
                    let mut frame = LpcFrame {
                        gain: 1.0,
                        coefficients: vec![0.5; order],
                    };
                    refiner.refine(&x, &mut frame);
                    assert_eq!(frame.coefficients.len(), order);
                }
            }
        }
    }
}
