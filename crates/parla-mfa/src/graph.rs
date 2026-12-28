//! Everything that a text can sound like: each word's pronunciations with a silence or none between the words, as one network of
//! the model's states. It has the costs that MFA's network has (Kalpy's fstext/lexicon.py for words and silences, Kaldi's
//! hmm/hmm-utils.cc for the states), but is written down directly instead of being composed of transducers.
use crate::{
    features::{ln, log},
    lexicon::{Pronunciation, FINAL_SILENCE, FINAL_WORD, INITIAL_SILENCE},
    model::Model,
};
use parla_core::elementary::exp;

/// How much the probabilities of staying in a state count (MFA's `self_loop_scale`); those of moving on count in full.
const STAYING: f32 = 0.1;

/// A phone at its place in the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Phone {
    pub phone: u8,
    /// Number of the word in the text and of its pronunciation; none for silence.
    pub word: Option<(u32, u8)>,
}

/// A state of the model, of a phone in one of its surroundings.
#[derive(Debug, Clone)]
pub struct State {
    pub mixture: u16,
    /// Index in `Graph::phones`.
    pub phone: u32,
    /// Cost of ending the recording here.
    pub end: Option<f64>,
    arcs: std::ops::Range<u32>,
}

#[derive(Debug, Clone, Copy)]
pub struct Arc {
    pub to: u32,
    pub cost: f64,
}

#[derive(Default)]
pub struct Graph {
    pub phones: Vec<Phone>,
    pub states: Vec<State>,
    arcs: Vec<Arc>,
    /// Where the first frame can be.
    pub start: Vec<Arc>,
}

/// Phones with the costs of going from one to the next.
#[derive(Default)]
struct Sequence {
    phones: Vec<Phone>,
    /// From, to, cost. None: the start or the end.
    steps: Vec<(Option<usize>, Option<usize>, f64)>,
}

impl Sequence {
    fn phone(&mut self, phone: Phone) -> usize {
        self.phones.push(phone);
        self.phones.len() - 1
    }

    fn new(words: &[Vec<Pronunciation>], silence: u8) -> Sequence {
        let mut s = Sequence::default();
        let quiet = Phone {
            phone: silence,
            word: None,
        };
        let mut pause = s.phone(quiet);
        s.steps.push((None, Some(pause), -log(INITIAL_SILENCE)));
        // Last phones of the words before, with the cost of going on without silence.
        let mut open = vec![(None, -log(1.0 - INITIAL_SILENCE))];
        for (w, pronunciations) in words.iter().enumerate() {
            let mut ends = Vec::new();
            let mut pauses = Vec::new();
            for (i, p) in pronunciations.iter().enumerate() {
                let costs = p.costs();
                let word = Some((w as u32, i as u8));
                let ids: Vec<usize> = p
                    .phones
                    .iter()
                    .map(|&phone| s.phone(Phone { phone, word }))
                    .collect();
                let (Some(&first), Some(&last)) = (ids.first(), ids.last()) else {
                    continue;
                };
                s.steps
                    .push((Some(pause), Some(first), costs.after_silence));
                s.steps.extend(
                    open.iter()
                        .map(|&(o, cost)| (o, Some(first), cost + costs.after_word)),
                );
                s.steps
                    .extend(ids.windows(2).map(|p| (Some(p[0]), Some(p[1]), 0.0)));
                ends.push((Some(last), costs.word_follows));
                pauses.push((Some(last), costs.silence_follows));
            }
            pause = s.phone(quiet);
            s.steps.extend(
                pauses
                    .into_iter()
                    .map(|(from, cost)| (from, Some(pause), cost)),
            );
            open = ends;
        }
        s.steps.push((Some(pause), None, -log(FINAL_SILENCE)));
        s.steps.extend(
            open.iter()
                .map(|&(o, cost)| (o, None, cost - log(FINAL_WORD))),
        );
        s
    }
}

/// A phone between two others. Where the states do not depend on these, one stands for all.
struct Place {
    phone: usize,
    before: Option<u8>,
    after: Option<u8>,
    first_state: u32,
}

impl Graph {
    /// `words`: the pronunciations of each word; none may be empty. An error names a phone that the model does not have.
    pub fn new(model: &Model, words: &[Vec<Pronunciation>], silence: u8) -> Result<Graph, String> {
        let sequence = Sequence::new(words, silence);
        let n = sequence.phones.len();
        let label = |i: Option<usize>| i.map_or(0, |i| sequence.phones[i].phone);
        let mut before = vec![Vec::new(); n];
        let mut after = vec![Vec::new(); n];
        // Steps by where they come from.
        let mut steps = vec![Vec::new(); n];
        for &(from, to, cost) in &sequence.steps {
            if let Some(from) = from {
                steps[from].push((to, cost));
                after[from].push(label(to));
            }
            if let Some(to) = to {
                before[to].push(label(from));
            }
        }
        let mut graph = Graph::default();
        let mut places: Vec<Place> = Vec::new();
        let mut places_of = vec![0..0; n];
        // For each state, its transitions within the phone and out of it.
        let mut inner: Vec<Vec<(u32, f64)>> = Vec::new();
        let mut leaving: Vec<Option<f64>> = Vec::new();
        for i in 0..n {
            let phone = sequence.phones[i].phone;
            let first_place = places.len();
            for list in [&mut before[i], &mut after[i]] {
                list.sort_unstable();
                list.dedup();
            }
            let around = before[i]
                .iter()
                .flat_map(|&b| after[i].iter().map(move |&a| (b, a)));
            let mut variants = Vec::new();
            for (b, a) in around {
                let states = model.states([b, phone, a]);
                let states = states.ok_or_else(|| {
                    format!(
                        "The model does not know the phone {}.",
                        model.phones[phone as usize]
                    )
                })?;
                variants.push((Some(b), Some(a), states));
            }
            let mixtures = |v: &(_, _, Vec<crate::model::Emitting>)| -> Vec<u16> {
                v.2.iter().map(|s| s.mixture).collect()
            };
            if variants
                .windows(2)
                .all(|v| mixtures(&v[0]) == mixtures(&v[1]))
            {
                variants.truncate(1);
                variants.iter_mut().for_each(|v| (v.0, v.1) = (None, None));
            }
            for (before, after, states) in variants {
                let first_state = graph.states.len() as u32;
                places.push(Place {
                    phone: i,
                    before,
                    after,
                    first_state,
                });
                let count = states.len() as u8;
                for (s, state) in states.iter().enumerate() {
                    let stays = state.next.iter().find(|n| n.0 == s as u8).map(|n| n.1);
                    // `GetScaledTransitionLogProb`.
                    let moves = stays.map_or(0.0, |log| ln(1.0 - exp(f64::from(log)) as f32));
                    let mut arcs = Vec::new();
                    let mut out = None;
                    for &(to, log) in &state.next {
                        let log = if to == s as u8 {
                            STAYING * log
                        } else {
                            STAYING * moves + (log - moves)
                        };
                        if to < count {
                            arcs.push((first_state + u32::from(to), -f64::from(log)));
                        } else {
                            out = Some(-f64::from(log));
                        }
                    }
                    inner.push(arcs);
                    leaving.push(out);
                    graph.states.push(State {
                        mixture: state.mixture,
                        phone: i as u32,
                        end: None,
                        arcs: 0..0,
                    });
                }
            }
            places_of[i] = first_place..places.len();
        }
        let fits = |wanted: Option<u8>, is: u8| wanted.is_none_or(|w| w == is);
        for &(from, to, cost) in sequence.steps.iter().filter(|s| s.0.is_none()) {
            let starts = to.map_or(&[][..], |to| &places[places_of[to].clone()]);
            graph.start.extend(
                starts
                    .iter()
                    .filter(|p| fits(p.before, label(from)))
                    .map(|p| Arc {
                        to: p.first_state,
                        cost,
                    }),
            );
        }
        for (p, place) in places.iter().enumerate() {
            let last = places
                .get(p + 1)
                .map_or(graph.states.len(), |p| p.first_state as usize);
            for s in place.first_state as usize..last {
                let first_arc = graph.arcs.len() as u32;
                graph
                    .arcs
                    .extend(inner[s].iter().map(|&(to, cost)| Arc { to, cost }));
                for &(to, cost) in leaving[s].iter().flat_map(|_| &steps[place.phone]) {
                    let cost = cost + leaving[s].unwrap_or_default();
                    if !fits(place.after, label(to)) {
                        continue;
                    }
                    let Some(to) = to else {
                        graph.states[s].end = Some(cost);
                        continue;
                    };
                    let next = places[places_of[to].clone()].iter();
                    let mine = sequence.phones[place.phone].phone;
                    graph
                        .arcs
                        .extend(next.filter(|n| fits(n.before, mine)).map(|n| Arc {
                            to: n.first_state,
                            cost,
                        }));
                }
                graph.states[s].arcs = first_arc..graph.arcs.len() as u32;
            }
        }
        graph.phones = sequence.phones;
        Ok(graph)
    }

    /// Of a state, with the one that stays there.
    pub fn arcs(&self, state: usize) -> &[Arc] {
        let range = &self.states[state].arcs;
        &self.arcs[range.start as usize..range.end as usize]
    }
}
