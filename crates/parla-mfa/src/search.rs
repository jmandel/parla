//! The best path of a recording through the network, frame by frame. As in Kaldi's decoder/faster-decoder.cc, only paths are
//! followed that are not much worse than the best one so far, which costs little and is what MFA does.
use crate::{
    graph::Graph,
    model::{frame, Matrix, Mixture, Model},
};

/// How much the sound counts beside the network (MFA's `acoustic_scale`).
const SOUND: f32 = 0.1;
/// How much worse than the best a path may be; the second when the first finds no way to the end.
pub const BEAMS: [f64; 2] = [10.0, 40.0];
/// For the app. MFA's search now and then loses the path that would be the best by its own measure. In the end, everything is tried.
pub const WIDE_BEAMS: [f64; 3] = [40.0, 200.0, f64::INFINITY];
/// So many paths are followed in any case, and a little more than the last of them allows.
const LEAST_PATHS: usize = 20;
const MARGIN: f64 = 0.5;

/// The state of each frame.
pub struct Path {
    /// Indices of `Graph::states`.
    pub states: Vec<u32>,
    /// Frames where a phone begins, with its index in `Graph::phones`.
    pub phones: Vec<(usize, u32)>,
    /// Logarithm of the likelihood, for a scale of 1.
    pub likelihood: f64,
}

/// The entry of a path into a state.
#[derive(Clone, Copy)]
struct Entry {
    before: u32,
    state: u32,
    frame: u32,
}

const NOTHING: u32 = u32::MAX;

/// Entries that no path leads back to are thrown away when there are so many.
const MANY: usize = 1 << 20;
/// 12 bytes each. A search that needs more is given up.
const TOO_MANY: usize = 40 << 20;

/// Keeps the entries that lead to the tokens of the active states.
fn tidy(entries: &mut Vec<Entry>, active: &[u32], tokens: &mut [Token]) {
    let mut place = vec![NOTHING; entries.len()];
    for &state in active {
        let mut entry = tokens[state as usize].entry;
        while entry != NOTHING && place[entry as usize] == NOTHING {
            place[entry as usize] = 0;
            entry = entries[entry as usize].before;
        }
    }
    let mut kept = 0;
    for i in 0..entries.len() {
        if place[i] == NOTHING {
            continue;
        }
        // Those before it have their new places already.
        let Entry {
            before,
            state,
            frame,
        } = entries[i];
        let before = place.get(before as usize).copied().unwrap_or(NOTHING);
        entries[kept] = Entry {
            before,
            state,
            frame,
        };
        place[i] = kept as u32;
        kept += 1;
    }
    entries.truncate(kept);
    for &state in active {
        let token = &mut tokens[state as usize];
        token.entry = place[token.entry as usize];
    }
}

#[derive(Clone, Copy)]
struct Token {
    cost: f64,
    entry: u32,
    /// Comes from another state in this frame, so that `entry` is that of the state before.
    is_new: bool,
}

const NO_TOKEN: Token = Token {
    cost: f64::INFINITY,
    entry: NOTHING,
    is_new: false,
};

/// Likelihoods of the mixtures at one frame, computed when they are needed.
struct Sound<'a> {
    model: &'a Model,
    mixtures: Vec<Option<Mixture<'a>>>,
    known: Vec<(u32, f64)>,
    scratch: Vec<f32>,
}

impl Sound<'_> {
    fn cost(&mut self, mixture: u16, t: u32, frame: &[f32; crate::model::PARAMETERS]) -> f64 {
        let i = mixture as usize;
        if self.known[i].0 != t {
            let mixture = self.mixtures[i].get_or_insert_with(|| self.model.mixtures.get(i));
            let likelihood = mixture.log_likelihood(frame, &mut self.scratch);
            self.known[i] = (t, f64::from(-SOUND * likelihood));
        }
        self.known[i].1
    }
}

/// None if no path within `beam` of the best one gets to the end of the text.
pub fn best_path(model: &Model, graph: &Graph, features: &Matrix, beam: f64) -> Option<Path> {
    let count = model.mixtures.number();
    let mut sound = Sound {
        model,
        mixtures: (0..count).map(|_| None).collect(),
        known: vec![(NOTHING, 0.0); count],
        scratch: Vec::new(),
    };
    let mut now = vec![NO_TOKEN; graph.states.len()];
    let mut next = now.clone();
    let mut active: Vec<u32> = Vec::new();
    let mut reached: Vec<u32> = Vec::new();
    let mut entries: Vec<Entry> = Vec::new();
    let mut many = MANY;
    let mut costs: Vec<f64> = Vec::new();
    for (t, features) in features.rows().enumerate() {
        let frame = frame(features);
        let t = t as u32;
        // `FasterDecoder::GetCutoff`.
        costs.clear();
        costs.extend(active.iter().map(|&s| now[s as usize].cost));
        let least = costs.iter().copied().fold(f64::INFINITY, f64::min);
        let (mut cutoff, mut beam) = (least + beam, beam);
        let enough = match costs.len() > LEAST_PATHS {
            true => *costs.select_nth_unstable_by(LEAST_PATHS, f64::total_cmp).1,
            false => f64::INFINITY,
        };
        if enough > cutoff {
            (cutoff, beam) = (enough, enough - least + MARGIN);
        }
        let mut best = f64::INFINITY;
        let mut step = |to: u32, cost: f64, entry: u32, is_new: bool| {
            let cost = cost + sound.cost(graph.states[to as usize].mixture, t, &frame);
            if cost >= best + beam {
                return;
            }
            best = best.min(cost);
            let token = &mut next[to as usize];
            if token.cost == f64::INFINITY {
                reached.push(to);
            }
            if cost < token.cost {
                *token = Token {
                    cost,
                    entry,
                    is_new,
                };
            }
        };
        if t == 0 {
            graph
                .start
                .iter()
                .for_each(|a| step(a.to, a.cost, NOTHING, true));
        }
        for &state in &active {
            let token = now[state as usize];
            if token.cost >= cutoff {
                continue;
            }
            for arc in graph.arcs(state as usize) {
                step(arc.to, token.cost + arc.cost, token.entry, arc.to != state);
            }
        }
        active.iter().for_each(|&s| now[s as usize] = NO_TOKEN);
        active.clear();
        for state in reached.drain(..) {
            let token = &mut next[state as usize];
            if token.cost < best + beam {
                if token.is_new {
                    entries.push(Entry {
                        before: token.entry,
                        state,
                        frame: t,
                    });
                    token.entry = entries.len() as u32 - 1;
                }
                active.push(state);
            } else {
                *token = NO_TOKEN;
            }
        }
        std::mem::swap(&mut now, &mut next);
        if entries.len() > many {
            tidy(&mut entries, &active, &mut now);
            many = MANY.max(2 * entries.len());
            if entries.len() > TOO_MANY {
                return None;
            }
        }
    }

    let ends = active.iter().filter_map(|&s| {
        let token = now[s as usize];
        Some((token.cost + graph.states[s as usize].end?, token.entry))
    });
    let (cost, mut entry) = ends.min_by(|a, b| a.0.total_cmp(&b.0))?;
    let mut path = Path {
        states: vec![0; features.len()],
        phones: Vec::new(),
        likelihood: -cost / f64::from(SOUND),
    };
    let mut end = features.len();
    while let Some(&Entry {
        before,
        state,
        frame,
    }) = entries.get(entry as usize)
    {
        let start = frame as usize;
        path.states[start..end].fill(state);
        let phone = |s: u32| graph.states[s as usize].phone;
        if entries
            .get(before as usize)
            .is_none_or(|b| phone(b.state) != phone(state))
        {
            path.phones.push((start, phone(state)));
        }
        end = start;
        entry = before;
    }
    path.phones.reverse();
    Some(path)
}
