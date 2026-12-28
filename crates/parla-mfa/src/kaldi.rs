//! Reads the files of a published MFA model: Kaldi's binary formats (hmm/transition-model.cc, hmm/hmm-topology.cc,
//! tree/event-map.cc, gmm/am-diag-gmm.cc, gmm/diag-gmm.cc, matrix/kaldi-matrix.cc). Only for programs that prepare a model
//! and for tests; the app gets the packed form of `pack.rs`.
use crate::model::{Gaussians, HmmState, Matrix, Mixtures, Model, Transitions, Tree, DIMENSION};
use std::collections::HashMap;

type Result<T> = std::result::Result<T, String>;

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Result<Reader<'a>> {
        let rest = bytes.strip_prefix(b"\0B");
        rest.map(Reader).ok_or("not a binary Kaldi file".into())
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n).ok_or("the file ends early")?;
        self.0 = rest;
        Ok(head)
    }

    fn token(&mut self) -> Result<&'a str> {
        let n = self.0.iter().position(|&b| b == b' ');
        let token = self.take(n.ok_or("the file ends early")? + 1)?;
        std::str::from_utf8(&token[..token.len() - 1]).map_err(|e| e.to_string())
    }

    fn expect(&mut self, wanted: &str) -> Result<()> {
        match self.token()? {
            t if t == wanted => Ok(()),
            t => Err(format!("expected {wanted}, found {t}")),
        }
    }

    fn four(&mut self) -> Result<[u8; 4]> {
        Ok(self.take(4)?.try_into().expect("four bytes"))
    }

    /// With the byte for the size that Kaldi puts before it.
    fn int(&mut self) -> Result<i32> {
        match self.take(1)?[0] {
            4 | 0xfc => Ok(i32::from_le_bytes(self.four()?)),
            _ => Err("expected a number of 4 bytes".into()),
        }
    }

    fn float(&mut self) -> Result<f32> {
        match self.take(1)?[0] {
            4 => Ok(f32::from_le_bytes(self.four()?)),
            _ => Err("expected a number of 4 bytes".into()),
        }
    }

    fn count(&mut self) -> Result<usize> {
        usize::try_from(self.int()?).map_err(|_| "a negative count".into())
    }

    /// One byte for the size, once; then the number of items and the items without such bytes.
    fn ints(&mut self) -> Result<Vec<i32>> {
        if self.take(1)?[0] != 4 {
            return Err("expected numbers of 4 bytes".into());
        }
        let n = i32::from_le_bytes(self.four()?) as usize;
        let bytes = self.take(4 * n)?;
        Ok(bytes
            .as_chunks()
            .0
            .iter()
            .map(|&b| i32::from_le_bytes(b))
            .collect())
    }

    fn floats(&mut self, n: usize) -> Result<Vec<f32>> {
        let bytes = self.take(4 * n)?;
        Ok(bytes
            .as_chunks()
            .0
            .iter()
            .map(|&b| f32::from_le_bytes(b))
            .collect())
    }

    fn vector(&mut self) -> Result<Vec<f32>> {
        self.expect("FV")?;
        let n = self.count()?;
        self.floats(n)
    }

    fn matrix(&mut self) -> Result<Matrix> {
        self.expect("FM")?;
        let (rows, columns) = (self.count()?, self.count()?);
        Ok(Matrix {
            columns,
            data: self.floats(rows * columns)?,
        })
    }

    fn tree(&mut self) -> Result<Tree> {
        match self.token()? {
            "NULL" => Ok(Tree::None),
            "CE" => Ok(Tree::Leaf(self.int()? as u16)),
            "TE" => {
                let key = self.int()? as i8;
                let n = self.count()?;
                self.expect("(")?;
                let table = (0..n).map(|_| self.tree()).collect::<Result<_>>()?;
                self.expect(")")?;
                Ok(Tree::Table(key, table))
            }
            "SE" => {
                let key = self.int()? as i8;
                let mut set = 0u128;
                for value in self.ints()? {
                    set |= 1u128
                        .checked_shl(value as u32)
                        .ok_or("more than 128 phones")?;
                }
                self.expect("{")?;
                let branches = [self.tree()?, self.tree()?];
                self.expect("}")?;
                Ok(Tree::Split(key, set, Box::new(branches)))
            }
            t => Err(format!("unknown part of a tree: {t}")),
        }
    }
}

fn mixtures(r: &mut Reader) -> Result<Gaussians> {
    r.expect("<DIMENSION>")?;
    if r.count()? != DIMENSION {
        return Err(format!("only models with {DIMENSION} features are known"));
    }
    r.expect("<NUMPDFS>")?;
    let n = r.count()?;
    let mut all = Gaussians::default();
    for _ in 0..n {
        r.expect("<DiagGMM>")?;
        r.expect("<GCONSTS>")?;
        r.vector()?;
        r.expect("<WEIGHTS>")?;
        let weights = r.vector()?;
        r.expect("<MEANS_INVVARS>")?;
        let means = r.matrix()?;
        r.expect("<INV_VARS>")?;
        let variances = r.matrix()?;
        r.expect("</DiagGMM>")?;
        all.push(&weights, &means.data, &variances.data);
    }
    Ok(all)
}

/// `final.mdl` or `final.alimdl`, with the `tree`, `lda.mat` and `phones.txt` that belong to it.
pub fn read(model: &[u8], tree: &[u8], lda: &[u8], phones: &str) -> Result<Model> {
    let mut r = Reader::new(model)?;
    r.expect("<TransitionModel>")?;
    r.expect("<Topology>")?;
    r.ints()?;
    let topology_of: Vec<u8> = r.ints()?.iter().map(|&i| i.max(0) as u8).collect();
    let topologies = (0..r.count()?)
        .map(|_| {
            (0..r.count()?)
                .map(|_| {
                    let class = r.int()?;
                    let next = (0..r.count()?).map(|_| {
                        let to = r.int()?;
                        r.float()?;
                        Ok(to as u8)
                    });
                    let next = next.collect::<Result<_>>()?;
                    let class = u8::try_from(class).ok();
                    Ok(HmmState { class, next })
                })
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    r.expect("</Topology>")?;
    r.expect("<Triples>")?;
    let triples = (0..r.count()?)
        .map(|_| Ok((r.int()? as u8, r.int()? as u8, r.int()? as u16)))
        .collect::<Result<Vec<_>>>()?;
    r.expect("</Triples>")?;
    r.expect("<LogProbs>")?;
    let probabilities = r.vector()?;
    r.expect("</LogProbs>")?;
    r.expect("</TransitionModel>")?;
    // Of each triple, the transitions of its state, in order; the first number stands for nothing.
    let mut rest = probabilities.get(1..).unwrap_or_default();
    let mut transitions: Transitions = HashMap::new();
    for key @ (phone, state, _) in triples {
        let topology = topology_of
            .get(phone as usize)
            .and_then(|&t| topologies.get(t as usize));
        let state = topology
            .and_then(|t| t.get(state as usize))
            .ok_or("an unknown state")?;
        let (mine, others) = rest
            .split_at_checked(state.next.len())
            .ok_or("too few transitions")?;
        transitions.insert(key, mine.to_vec());
        rest = others;
    }
    let gaussians = mixtures(&mut r)?;

    let mut r = Reader::new(tree)?;
    r.expect("ContextDependency")?;
    if (r.int()?, r.int()?) != (3, 1) {
        return Err("only models with one phone of context on each side are known".into());
    }
    r.expect("ToPdf")?;
    let tree = r.tree()?;
    r.expect("EndContextDependency")?;

    let phones = phones.lines().filter_map(|l| l.split_whitespace().next());
    Ok(Model {
        phones: phones.map(str::to_owned).collect(),
        topology_of,
        topologies,
        transitions,
        tree,
        lda: Reader::new(lda)?.matrix()?,
        mixtures: Mixtures::Full(gaussians),
    })
}
