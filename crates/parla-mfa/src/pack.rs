//! Model and dictionary in few bytes, for the web app. Each mean and variance of the Gaussians is rounded to a multiple of a step and
//! takes one byte, which compresses well since most lie close together; all other numbers are kept as they are. Sorted so that similar
//! bytes are neighbours. The server and the browser do the compression itself (gzip).
use crate::{
    features::ln,
    lexicon::{Lexicon, Pronunciation},
    model::{
        constant, Gaussians, HmmState, Matrix, Mixture, Mixtures, Model, Transitions, Tree,
        DIMENSION, PARAMETERS,
    },
};
use parla_core::elementary::exp;

type Result<T> = std::result::Result<T, String>;

const MODEL: &[u8] = b"parla-mfa model 1\n";
const DICTIONARY: &[u8] = b"parla-mfa dictionary 1\n";

/// How coarsely to round.
#[derive(Debug, Clone, Copy)]
pub struct Steps {
    /// Of means, in standard deviations typical of the feature.
    pub mean: f32,
    /// Of variances, as natural logarithms.
    pub variance: f32,
}

impl Steps {
    /// Chosen by measurement: docs/speech-models.md.
    pub const STANDARD: Steps = Steps {
        mean: 0.25,
        variance: 0.2,
    };
}

/// Of the logarithms of the weights within a mixture.
const WEIGHT_STEP: f32 = 0.05;

/// The Gaussians as they are in the file. They become numbers only when a mixture is used.
pub struct PackedGaussians {
    starts: Vec<u32>,
    /// One byte for each Gaussian: minus the logarithm of its weight.
    weights: Vec<u8>,
    /// Means of the first feature for all Gaussians, then of the second, and so on; then the variances.
    codes: Vec<u8>,
    /// Smallest value and step, for each of these.
    scales: Vec<[f32; 2]>,
}

impl PackedGaussians {
    pub fn number(&self) -> usize {
        self.starts.len() - 1
    }

    pub fn mixture(&self, i: usize) -> Mixture<'_> {
        let range = self.starts[i] as usize..self.starts[i + 1] as usize;
        let n = self.weights.len();
        let mut parameters = Vec::with_capacity(range.len() * PARAMETERS);
        let mut constants = Vec::with_capacity(range.len());
        for g in range {
            let value = |k: usize| {
                let [least, step] = self.scales[k];
                least + step * f32::from(self.codes[k * n + g])
            };
            // One divided by the variance.
            let sharpness: [f32; DIMENSION] =
                std::array::from_fn(|d| exp(f64::from(-value(DIMENSION + d))) as f32);
            let means: [f32; DIMENSION] = std::array::from_fn(|d| value(d) * sharpness[d]);
            let weight = exp(f64::from(-WEIGHT_STEP * f32::from(self.weights[g]))) as f32;
            constants.push(constant(weight, &means, &sharpness));
            parameters.extend(means);
            parameters.extend(sharpness);
        }
        Mixture {
            constants: constants.into(),
            parameters: parameters.into(),
        }
    }

    fn new(gaussians: &Gaussians, steps: Steps) -> PackedGaussians {
        let starts: Vec<u32> = gaussians.starts().to_vec();
        let all = gaussians.parameters.as_chunks::<PARAMETERS>().0;
        let mut codes = Vec::with_capacity(all.len() * PARAMETERS);
        let mut scales = Vec::new();
        let mut encode = |values: Vec<f32>, step: f32| {
            let least = values.iter().copied().fold(f32::INFINITY, f32::min);
            let most = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let step = step.max((most - least) / 255.0);
            codes.extend(values.iter().map(|v| ((v - least) / step).round() as u8));
            scales.push([least, step]);
        };
        for d in 0..DIMENSION {
            let mut variances: Vec<f32> = all.iter().map(|g| 1.0 / g[DIMENSION + d]).collect();
            let middle = variances.len() / 2;
            let typical = *variances.select_nth_unstable_by(middle, f32::total_cmp).1;
            encode(
                all.iter().map(|g| g[d] / g[DIMENSION + d]).collect(),
                steps.mean * typical.sqrt(),
            );
        }
        for d in 0..DIMENSION {
            encode(
                all.iter().map(|g| -ln(g[DIMENSION + d])).collect(),
                steps.variance,
            );
        }
        // The weight is what is left of the constant.
        let weight = |(g, c): (&[f32; PARAMETERS], &f32)| {
            let (means, sharpness) = g.split_at(DIMENSION);
            let log = c - constant(1.0, means, sharpness);
            (-log / WEIGHT_STEP).round().clamp(0.0, 255.0) as u8
        };
        PackedGaussians {
            starts,
            weights: all.iter().zip(&gaussians.constants).map(weight).collect(),
            codes,
            scales,
        }
    }
}

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn number(&mut self, n: usize) {
        self.0.extend((n as u32).to_le_bytes());
    }

    /// With their number before them.
    fn bytes(&mut self, bytes: &[u8]) {
        self.number(bytes.len());
        self.0.extend(bytes);
    }

    fn floats(&mut self, floats: impl IntoIterator<Item = f32>) {
        let bytes: Vec<u8> = floats.into_iter().flat_map(f32::to_le_bytes).collect();
        self.bytes(&bytes);
    }

    fn tree(&mut self, tree: &Tree) {
        match tree {
            Tree::None => self.0.push(0),
            Tree::Leaf(mixture) => {
                self.0.push(1);
                self.0.extend(mixture.to_le_bytes());
            }
            Tree::Table(key, table) => {
                self.0.extend([2, *key as u8, table.len() as u8]);
                table.iter().for_each(|t| self.tree(t));
            }
            Tree::Split(key, set, branches) => {
                self.0.extend([3, *key as u8]);
                self.0.extend(set.to_le_bytes());
                branches.iter().for_each(|t| self.tree(t));
            }
        }
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8], start: &[u8]) -> Result<Reader<'a>> {
        let rest = bytes.strip_prefix(start);
        rest.map(Reader)
            .ok_or("This is not a file for this aligner, or one of another version.".into())
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (head, rest) = self
            .0
            .split_at_checked(n)
            .ok_or("A file of the aligner is not complete.")?;
        self.0 = rest;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(std::array::from_fn({
            let bytes = self.take(N)?;
            move |i| bytes[i]
        }))
    }

    fn number(&mut self) -> Result<usize> {
        Ok(u32::from_le_bytes(self.array()?) as usize)
    }

    fn bytes(&mut self) -> Result<&'a [u8]> {
        let n = self.number()?;
        self.take(n)
    }

    fn floats(&mut self) -> Result<Vec<f32>> {
        Ok(self
            .bytes()?
            .as_chunks()
            .0
            .iter()
            .map(|&b| f32::from_le_bytes(b))
            .collect())
    }

    fn text(&mut self) -> Result<&'a str> {
        std::str::from_utf8(self.bytes()?).map_err(|_| "A file of the aligner is damaged.".into())
    }

    fn tree(&mut self) -> Result<Tree> {
        Ok(match self.array()? {
            [1] => Tree::Leaf(u16::from_le_bytes(self.array()?)),
            [2] => {
                let [key, n] = self.array()?;
                Tree::Table(
                    key as i8,
                    (0..n).map(|_| self.tree()).collect::<Result<_>>()?,
                )
            }
            [3] => {
                let [key] = self.array()?;
                let set = u128::from_le_bytes(self.array()?);
                Tree::Split(key as i8, set, Box::new([self.tree()?, self.tree()?]))
            }
            _ => Tree::None,
        })
    }
}

/// Of a model as `kaldi::read` gives it.
pub fn pack(model: &Model, steps: Steps) -> Vec<u8> {
    let Mixtures::Full(gaussians) = &model.mixtures else {
        unreachable!("only published models are packed")
    };
    let mut w = Writer(MODEL.to_vec());
    w.bytes(model.phones.join("\n").as_bytes());
    w.bytes(&model.topology_of);
    w.number(model.topologies.len());
    for topology in &model.topologies {
        w.number(topology.len());
        for state in topology {
            w.0.push(state.class.unwrap_or(u8::MAX));
            w.bytes(&state.next);
        }
    }
    w.tree(&model.tree);
    let mut transitions: Vec<_> = model.transitions.iter().collect();
    transitions.sort_by_key(|t| t.0);
    w.number(transitions.len());
    transitions
        .iter()
        .for_each(|((phone, state, _), _)| w.0.extend([*phone, *state]));
    transitions
        .iter()
        .for_each(|((_, _, mixture), _)| w.0.extend(mixture.to_le_bytes()));
    w.floats(transitions.iter().flat_map(|t| t.1).copied());
    w.floats(model.lda.data.iter().copied());
    let packed = PackedGaussians::new(gaussians, steps);
    w.bytes(
        &packed
            .starts
            .windows(2)
            .map(|s| (s[1] - s[0]) as u8)
            .collect::<Vec<u8>>(),
    );
    w.floats(packed.scales.iter().flatten().copied());
    w.bytes(&packed.weights);
    w.bytes(&packed.codes);
    w.0
}

pub fn unpack(bytes: &[u8]) -> Result<Model> {
    let damaged = || String::from("A file of the aligner is damaged.");
    let mut r = Reader::new(bytes, MODEL)?;
    let phones: Vec<String> = r.text()?.split('\n').map(str::to_owned).collect();
    let topology_of = r.bytes()?.to_vec();
    let topologies = (0..r.number()?)
        .map(|_| {
            let states = (0..r.number()?).map(|_| {
                let [class] = r.array()?;
                let next = r.bytes()?.to_vec();
                Ok(HmmState {
                    class: (class != u8::MAX).then_some(class),
                    next,
                })
            });
            states.collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    let tree = r.tree()?;
    let n = r.number()?;
    let phones_and_states = r.take(2 * n)?.as_chunks::<2>().0;
    let mixtures = r.take(2 * n)?.as_chunks::<2>().0;
    let logs = r.floats()?;
    let mut rest = &logs[..];
    let mut transitions = Transitions::with_capacity(n);
    for (&[phone, state], &mixture) in phones_and_states.iter().zip(mixtures) {
        let topology = topology_of
            .get(phone as usize)
            .and_then(|&t| topologies.get(t as usize));
        let state_ = topology
            .and_then(|t| t.get(state as usize))
            .ok_or_else(damaged)?;
        let (mine, others) = rest
            .split_at_checked(state_.next.len())
            .ok_or_else(damaged)?;
        transitions.insert((phone, state, u16::from_le_bytes(mixture)), mine.to_vec());
        rest = others;
    }
    let lda = r.floats()?;
    let mut starts = vec![0u32];
    for &count in r.bytes()? {
        starts.push(starts[starts.len() - 1] + u32::from(count));
    }
    let gaussians = PackedGaussians {
        starts,
        scales: r.floats()?.as_chunks().0.to_vec(),
        weights: r.bytes()?.to_vec(),
        codes: r.bytes()?.to_vec(),
    };
    let count = gaussians.weights.len();
    let fits = gaussians.starts.last() == Some(&(count as u32))
        && gaussians.scales.len() == PARAMETERS
        && gaussians.codes.len() == PARAMETERS * count
        && lda.len() == DIMENSION * 7 * crate::features::COEFFICIENTS;
    if !fits {
        return Err(damaged());
    }
    Ok(Model {
        phones,
        topology_of,
        topologies,
        transitions,
        tree,
        lda: Matrix {
            columns: lda.len() / DIMENSION,
            data: lda,
        },
        mixtures: Mixtures::Packed(gaussians),
    })
}

/// Of each word how much it shares with the one before, and the rest of it; then numbers and phones.
pub fn pack_lexicon(lexicon: &Lexicon) -> Vec<u8> {
    let (mut shared, mut rests) = (Vec::new(), Vec::new());
    let (mut counts, mut lengths, mut phones) = (Vec::new(), Vec::new(), Vec::new());
    let mut numbers: [Vec<u8>; 4] = Default::default();
    let mut before = "";
    for (word, pronunciations) in lexicon.iter() {
        let same = before
            .bytes()
            .zip(word.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        let same = (0..=same)
            .rev()
            .find(|&i| word.is_char_boundary(i))
            .unwrap_or(0);
        shared.push(same as u8);
        rests.extend(word[same..].bytes().chain(*b"\n"));
        before = word;
        counts.push(pronunciations.len() as u8);
        for p in pronunciations {
            lengths.push(p.phones.len() as u8);
            phones.extend(p.phones);
            for (list, number) in numbers.iter_mut().zip(p.hundredths) {
                list.extend(number.to_le_bytes());
            }
        }
    }
    let mut w = Writer(DICTIONARY.to_vec());
    [shared, rests, counts, lengths, phones]
        .iter()
        .for_each(|b| w.bytes(b));
    numbers.iter().for_each(|b| w.bytes(b));
    w.0
}

pub fn unpack_lexicon(bytes: &[u8]) -> Result<Lexicon> {
    let damaged = || String::from("The dictionary of the aligner is damaged.");
    let mut r = Reader::new(bytes, DICTIONARY)?;
    let shared = r.bytes()?;
    let mut rests = r.text()?.split('\n');
    let counts = r.bytes()?;
    let mut lengths = r.bytes()?.iter();
    let mut phones = Reader(r.bytes()?);
    let mut numbers =
        [r.bytes()?, r.bytes()?, r.bytes()?, r.bytes()?].map(|b| b.as_chunks::<2>().0.iter());
    let mut words: Vec<(String, Vec<Pronunciation>)> = Vec::with_capacity(shared.len());
    for (&same, &count) in shared.iter().zip(counts) {
        let before = words.last().map_or("", |w| &w.0);
        let word = before.get(..same as usize).ok_or_else(damaged)?.to_owned()
            + rests.next().ok_or_else(damaged)?;
        let pronunciations = (0..count).map(|_| {
            let mut hundredths = [0; 4];
            for (h, list) in hundredths.iter_mut().zip(&mut numbers) {
                *h = u16::from_le_bytes(*list.next().ok_or_else(damaged)?);
            }
            let length = *lengths.next().ok_or_else(damaged)?;
            Ok(Pronunciation {
                phones: phones.take(length as usize)?.to_vec(),
                hundredths,
            })
        });
        let pronunciations = pronunciations.collect::<Result<_>>()?;
        words.push((word, pronunciations));
    }
    Ok(Lexicon::new(words.iter().map(|(w, p)| (&w[..], p.clone()))))
}
