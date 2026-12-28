//! The acoustic model: phones as hidden Markov models whose states are mixtures of Gaussians, chosen by a decision tree
//! from the phone and its neighbours.
use crate::features::{ln, log};
use std::{borrow::Cow, collections::HashMap, f64::consts::LN_2};

/// Features of a frame, after the linear transform.
pub const DIMENSION: usize = 40;
/// Numbers for each Gaussian: mean divided by variance and one divided by variance, for each feature.
pub const PARAMETERS: usize = 2 * DIMENSION;

/// Rows one after the other.
#[derive(Debug, Clone, PartialEq)]
pub struct Matrix {
    pub columns: usize,
    pub data: Vec<f32>,
}

impl Matrix {
    pub fn rows(&self) -> std::slice::ChunksExact<'_, f32> {
        self.data.chunks_exact(self.columns)
    }

    pub fn row(&self, i: usize) -> &[f32] {
        &self.data[i * self.columns..][..self.columns]
    }

    pub fn len(&self) -> usize {
        self.data.len() / self.columns
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

/// Which mixture a state of a phone has. Keys: -1 is the class of the state, 0, 1 and 2 are the phones before, here and after.
#[derive(Debug, Clone, PartialEq)]
pub enum Tree {
    None,
    Leaf(u16),
    /// A branch for each value.
    Table(i8, Vec<Tree>),
    /// The first branch for the values in the set, the second for the others.
    Split(i8, u128, Box<[Tree; 2]>),
}

impl Tree {
    fn mixture(&self, class: u8, phones: [u8; 3]) -> Option<u16> {
        let value = |key: i8| usize::try_from(key).map_or(class, |k| phones[k]);
        match self {
            Tree::None => None,
            Tree::Leaf(mixture) => Some(*mixture),
            Tree::Table(key, table) => table.get(value(*key) as usize)?.mixture(class, phones),
            Tree::Split(key, set, branches) => {
                branches[usize::from(set >> value(*key) & 1 == 0)].mixture(class, phones)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HmmState {
    /// Of its mixture, for the tree. The last state of a phone has none.
    pub class: Option<u8>,
    /// States that can follow.
    pub next: Vec<u8>,
}

/// Logarithms of the probabilities of a state's transitions, by phone, state and mixture.
pub type Transitions = HashMap<(u8, u8, u16), Vec<f32>>;

pub struct Model {
    /// By number; 0 stands for no phone.
    pub phones: Vec<String>,
    /// By phone.
    pub topology_of: Vec<u8>,
    pub topologies: Vec<Vec<HmmState>>,
    pub transitions: Transitions,
    pub tree: Tree,
    /// From seven frames of 13 cepstral coefficients to the features.
    pub lda: Matrix,
    pub mixtures: Mixtures,
}

/// A state with a mixture, of a phone between two others.
pub struct Emitting<'a> {
    pub mixture: u16,
    /// Where each transition goes, with the logarithm of its probability.
    pub next: Vec<(u8, f32)>,
    pub state: &'a HmmState,
}

impl Model {
    pub fn phone(&self, name: &str) -> Option<u8> {
        Some(self.phones.iter().position(|p| p == name)? as u8)
    }

    /// The states of the middle phone, without the last one, which has no sound. None if the model does not know the phone.
    pub fn states(&self, phones: [u8; 3]) -> Option<Vec<Emitting<'_>>> {
        let phone = phones[1];
        let topology = &self.topologies[*self.topology_of.get(phone as usize)? as usize];
        let states = topology.iter().enumerate();
        states
            .filter_map(|(i, state)| Some((i, state, state.class?)))
            .map(|(i, state, class)| {
                let mixture = self.tree.mixture(class, phones)?;
                let logs = self.transitions.get(&(phone, i as u8, mixture))?;
                let next = state.next.iter().copied().zip(logs.iter().copied());
                Some(Emitting {
                    mixture,
                    next: next.collect(),
                    state,
                })
            })
            .collect()
    }
}

/// The exponential between -20 and 0, to nine digits. Quicker than that of parla-core, which has all; the same bits everywhere.
fn exp_below_0(x: f64) -> f64 {
    let halvings = (-x / LN_2).round();
    let r = x + halvings * LN_2;
    let series = (1..=9)
        .rev()
        .fold(1.0, |sum, k| 1.0 + sum * r / f64::from(k));
    series * f64::from_bits((1023 - halvings as u64) << 52)
}

/// All mixtures, with 32 bits for each number.
#[derive(Debug, Clone, PartialEq)]
pub struct Gaussians {
    /// Where each mixture starts, and where the last one ends.
    starts: Vec<u32>,
    pub constants: Vec<f32>,
    pub parameters: Vec<f32>,
}

impl Default for Gaussians {
    fn default() -> Self {
        Gaussians {
            starts: vec![0],
            constants: Vec::new(),
            parameters: Vec::new(),
        }
    }
}

impl Gaussians {
    /// `means`: divided by the variance; `variances`: one divided by it.
    pub fn push(&mut self, weights: &[f32], means: &[f32], variances: &[f32]) {
        let (means, variances) = (means.chunks(DIMENSION), variances.chunks(DIMENSION));
        for ((&weight, mean), variance) in weights.iter().zip(means).zip(variances) {
            self.constants.push(constant(weight, mean, variance));
            self.parameters.extend(mean);
            self.parameters.extend(variance);
        }
        self.starts.push(self.constants.len() as u32);
    }

    pub fn number(&self) -> usize {
        self.starts.len() - 1
    }

    pub fn starts(&self) -> &[u32] {
        &self.starts
    }

    pub fn mixture(&self, i: usize) -> Mixture<'_> {
        let range = self.starts[i] as usize..self.starts[i + 1] as usize;
        Mixture {
            constants: self.constants[range.clone()].into(),
            parameters: self.parameters[range.start * PARAMETERS..range.end * PARAMETERS].into(),
        }
    }
}

/// `DiagGmm::ComputeGconsts`: what does not depend on the features.
pub fn constant(weight: f32, mean: &[f32], variance: &[f32]) -> f32 {
    let mut sum = ln(weight) - 0.5 * DIMENSION as f32 * ln(std::f32::consts::TAU);
    for (&m, &v) in mean.iter().zip(variance) {
        sum = (f64::from(sum) + 0.5 * f64::from(ln(v))
            - 0.5 * f64::from(m) * f64::from(m) / f64::from(v)) as f32;
    }
    sum
}

pub enum Mixtures {
    Full(Gaussians),
    Packed(crate::pack::PackedGaussians),
}

impl Mixtures {
    pub fn number(&self) -> usize {
        match self {
            Mixtures::Full(g) => g.number(),
            Mixtures::Packed(g) => g.number(),
        }
    }

    pub fn get(&self, i: usize) -> Mixture<'_> {
        match self {
            Mixtures::Full(g) => g.mixture(i),
            Mixtures::Packed(g) => g.mixture(i),
        }
    }
}

/// Shares of a mixture that are smaller than the last digit of the largest are left out.
const LOG_EPSILON: f32 = -15.942385;

/// One mixture, ready for computing.
pub struct Mixture<'a> {
    pub constants: Cow<'a, [f32]>,
    pub parameters: Cow<'a, [f32]>,
}

/// A frame's features and minus half their squares.
pub type Frame = [f32; PARAMETERS];

pub fn frame(features: &[f32]) -> Frame {
    let mut frame = [0.0; PARAMETERS];
    for (i, &x) in features.iter().enumerate() {
        frame[i] = x;
        frame[DIMENSION + i] = -0.5 * (x * x);
    }
    frame
}

impl Mixture<'_> {
    fn each<'a>(&'a self, frame: &'a Frame) -> impl Iterator<Item = f32> + 'a {
        let gaussians = self.parameters.as_chunks::<PARAMETERS>().0;
        gaussians
            .iter()
            .zip(&*self.constants)
            .map(move |(g, constant)| {
                // Sums side by side, for the processor's vectors.
                let mut sums = [0.0f32; 8];
                for (g, x) in g.as_chunks::<8>().0.iter().zip(frame.as_chunks::<8>().0) {
                    for i in 0..8 {
                        sums[i] += g[i] * x[i];
                    }
                }
                let [a, b, c, d, e, f, g, h] = sums;
                constant + (((a + e) + (b + f)) + ((c + g) + (d + h)))
            })
    }

    /// The logarithm of the density at this frame: `DecodableAmDiagGmmUnmapped::LogLikelihoodZeroBased`.
    pub fn log_likelihood(&self, frame: &Frame, scratch: &mut Vec<f32>) -> f32 {
        scratch.clear();
        scratch.extend(self.each(frame));
        let most = scratch.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let cutoff = most + LOG_EPSILON;
        let near = scratch.iter().filter(|&&x| x >= cutoff);
        let sum: f64 = near.map(|&x| exp_below_0(f64::from(x - most))).sum();
        (f64::from(most) + log(sum)) as f32
    }
}
