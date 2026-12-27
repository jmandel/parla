//! How good the suggestions are on a session whose truth is known (simulated.json). Prints one table per question.
//!     cargo run --release -p praatrs-trials --example evaluate FOLDER [first trial] [last trial]
use praatrs_trials::{
    free_speech::median,
    review::{Desk, DoubtKind},
    session::{Session, Settings},
    trial::{Measurement, Trial},
    wave_viewer::LOWEST_ORDER,
};
use std::{collections::BTreeMap, fs::File, path::Path, sync::Mutex};

fn off(m: [Option<f64>; 2], truth: [f64; 2]) -> f64 {
    let one = |a: Option<f64>, b: f64| a.map_or(1.0, |a| (a / b).ln().abs());
    one(m[0], truth[0]).max(one(m[1], truth[1]))
}

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    let folder = Path::new(&arguments[1]);
    let limit = |i: usize, other: usize| arguments.get(i).map_or(other, |a| a.parse().unwrap());
    let range = limit(2, 1)..=limit(3, 100_000);

    let mut session = Session::default();
    session
        .read_experiment(File::open(folder.join("expt.mat")).unwrap())
        .unwrap();
    session
        .read_simulation(&std::fs::read_to_string(folder.join("simulated.json")).unwrap())
        .unwrap();
    let mut recordings = Vec::new();
    session
        .read_recordings(
            File::open(folder.join("data.mat")).unwrap(),
            None,
            &mut |n, _, y, rate| {
                recordings.push((n, y, rate));
            },
        )
        .unwrap();
    session.finish().unwrap();
    let settings = session.settings();
    let vowels: BTreeMap<usize, String> = session
        .trials
        .iter()
        .map(|t| (t.number, t.vowel.clone()))
        .collect();
    let truth: BTreeMap<usize, _> = session
        .planted
        .iter()
        .map(|p| (p.trial, p.clone()))
        .collect();
    let stimulus = session.stimulus_duration;
    let mut desk = Desk::new(session);

    let queue = Mutex::new(recordings.into_iter());
    let done = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| loop {
                let Some((n, y, rate)) = queue.lock().unwrap().next() else {
                    return;
                };
                let mut t = Trial::new(n, y, rate, stimulus);
                let used = settings.used(n, &vowels[&n]);
                let s = t.summary(&used, settings.voice).unwrap();
                done.lock().unwrap().push((t, s));
            });
        }
    });
    let mut trials: Vec<Trial> = Vec::new();
    for (t, s) in done.into_inner().unwrap() {
        desk.add_summary(s);
        trials.push(t);
    }
    trials.sort_by_key(|t| t.number);
    let measure = |desk: &mut Desk,
                   trials: &mut [Trial],
                   settings: &Settings|
     -> BTreeMap<usize, Measurement> {
        let mut all = BTreeMap::new();
        for t in trials {
            let m = t
                .measure(
                    &settings.used(t.number, &vowels[&t.number]),
                    &settings.trial(t.number),
                )
                .unwrap();
            desk.add_measurement(m.clone());
            all.insert(t.number, m);
        }
        all
    };
    measure(&mut desk, &mut trials, &settings);

    println!("VOWEL EDGES: error in ms, median / 90th percentile of the size; share within 20 ms");
    let clean = |n: &usize| range.contains(n) && truth[n].f1.is_some() && !truth[n].exclude;
    let edges = |name: &str, get: &dyn Fn(&Trial) -> Option<(f64, f64)>| {
        for (what, second) in [("onset", false), ("offset", true)] {
            let mut errors: Vec<f64> = trials
                .iter()
                .filter(|t| clean(&t.number))
                .map(|t| {
                    let p = &truth[&t.number];
                    get(t).map_or(1000.0, |(a, b)| {
                        1000.0
                            * if second {
                                b - p.offset.unwrap()
                            } else {
                                a - p.onset.unwrap()
                            }
                    })
                })
                .collect();
            let within =
                errors.iter().filter(|e| e.abs() <= 20.0).count() as f64 / errors.len() as f64;
            let bias = median(&mut errors).unwrap();
            let mut sizes: Vec<f64> = errors.iter().map(|e| e.abs()).collect();
            let middle = median(&mut sizes).unwrap();
            let high = sizes[sizes.len() * 9 / 10];
            println!(
                "  {name:<10} {what:<7} bias {bias:6.1}  {middle:6.1} / {high:6.1}   {:5.1} %",
                100.0 * within
            );
        }
    };
    edges("suggested", &|t| t.edges.vowel());
    let by_threshold: BTreeMap<usize, Option<(f64, f64)>> = (0..desk.session.trials.len())
        .filter_map(|i| desk.measurement(i))
        .map(|m| (m.trial, m.onset.zip(m.offset)))
        .collect();
    edges("threshold", &|t| by_threshold[&t.number]);

    if std::env::var_os("DETAIL").is_some() {
        for t in trials.iter().filter(|t| clean(&t.number)) {
            let p = &truth[&t.number];
            let (a, b) = t.edges.vowel().unwrap_or((-1.0, -1.0));
            if (a - p.onset.unwrap()).abs() > 0.02 || (b - p.offset.unwrap()).abs() > 0.03 {
                println!(
                    "  {} {}: {:.3} {:.3}, truth {:?} {:?}  {:?} {:?}",
                    t.number, p.what, a, b, p.onset, p.offset, t.edges.onset, t.edges.offset
                );
            }
        }
    }
    println!("\nLPC ORDER: share of values more than 10 % off (F1 or F2), and median error, by order, at the suggested edges");
    let mut suggested = settings.clone();
    let names: Vec<String> = settings.vowels.keys().cloned().collect();
    for vowel in &names {
        let s = desk.suggest_order(vowel, &settings).unwrap();
        println!(
            "  {vowel}: suggests {} ({:.2}): {}",
            s.nlpc, s.confidence, s.reason
        );
        let v = suggested.vowels.get_mut(vowel).unwrap();
        v.nlpc = s.nlpc;
        v.threshold = s.threshold;
        println!("    threshold {}", s.threshold);
        for c in &s.candidates {
            let mut errors: Vec<f64> = trials
                .iter_mut()
                .filter(|t| clean(&t.number) && vowels[&t.number] == *vowel)
                .map(|t| {
                    let p = &truth[&t.number];
                    let q = t
                        .summary(&settings.vowels[vowel], settings.voice)
                        .unwrap()
                        .orders
                        .get(c.nlpc - LOWEST_ORDER)
                        .copied()
                        .unwrap_or_default();
                    off([q.f1, q.f2], [p.f1.unwrap(), p.f2.unwrap()])
                })
                .collect();
            let wrong = errors.iter().filter(|e| **e > 0.1).count() as f64 / errors.len() as f64;
            if std::env::var_os("FEATURES").is_some() {
                let mut sum = [0.0; praatrs_trials::quality::FEATURES];
                let mut p = 0.0;
                let mut n = 0.0;
                for t in trials.iter_mut().filter(|t| clean(&t.number)) {
                    let q = t
                        .summary(&settings.vowels[vowel], settings.voice)
                        .unwrap()
                        .orders
                        .get(c.nlpc - LOWEST_ORDER)
                        .copied()
                        .unwrap_or_default();
                    sum.iter_mut().zip(q.features).for_each(|(s, x)| *s += x);
                    p += praatrs_trials::order::believable(&q, c.nlpc, settings.voice);
                    n += 1.0;
                }
                println!(
                    "    F1 {:.0?} F2 {:.0?} p {:.2} {:.2?}",
                    c.f1,
                    c.f2,
                    p / n,
                    sum.map(|s| s / n)
                );
            }
            println!(
                "    order {:2}  score {:.3}  jumps {:5.1} %  F3 {:5.1} %  off {:5.1} %  median error {:4.1} %",
                c.nlpc,
                c.score,
                100.0 * c.jumps,
                100.0 * c.jumps_f3,
                100.0 * wrong,
                100.0 * median(&mut errors).unwrap()
            );
        }
    }

    let mut marked = suggested.clone();
    for t in &trials {
        if let Some((onset, offset)) = t.edges.vowel() {
            let own = marked.trials.entry(t.number).or_default();
            (own.onset, own.offset) = (Some(onset), Some(offset));
        }
    }
    for (title, settings) in [
        ("the lab's defaults", &settings),
        ("the suggested orders and thresholds", &suggested),
        ("the suggested orders, thresholds and edges", &marked),
    ] {
        let all = measure(&mut desk, &mut trials, settings);
        let review = desk.review(settings);
        let queue: Vec<usize> = review.queue.iter().map(|q| q.trial).collect();
        // Wrong: to be left out, or a value more than 10 % off.
        let error = |n: &usize| {
            let (p, m) = (&truth[n], &all[n]);
            p.f1.zip(p.f2)
                .map_or(1.0, |(a, b)| off([m.f1, m.f2], [a, b]))
        };
        let wrong = |n: &usize| truth[n].exclude || error(n) > 0.1;
        let bad: Vec<usize> = all
            .keys()
            .copied()
            .filter(|n| range.contains(n) && wrong(n))
            .collect();
        let listed: Vec<usize> = all
            .iter()
            .filter(|m| m.1.check.is_some())
            .map(|m| *m.0)
            .collect();
        println!(
            "\nREVIEW with {title}: {} of {} trials need attention",
            bad.len(),
            all.len()
        );
        for (name, list) in [("queue", &queue), ("check_dataVals", &listed)] {
            let list: Vec<usize> = list.iter().copied().filter(|n| range.contains(n)).collect();
            let hits = bad.iter().filter(|n| list.contains(n)).count();
            println!(
                "  {name:<15} {:4} trials, finds {hits} of {}",
                list.len(),
                bad.len()
            );
        }
        for limit in [0.05, 0.1] {
            let share = |kept: &dyn Fn(&usize) -> bool| {
                let has_value =
                    |n: &usize| range.contains(n) && truth[n].f1.is_some() && !truth[n].exclude;
                let kept: Vec<usize> = all
                    .keys()
                    .copied()
                    .filter(|n| has_value(n) && kept(n))
                    .collect();
                let off = kept.iter().filter(|n| error(n) > limit).count();
                100.0 * off as f64 / kept.len().max(1) as f64
            };
            println!(
                "  values more than {:2.0} % off: {:4.1} % of all, {:4.1} % outside the queue, {:4.1} % of those that pass check_dataVals",
                100.0 * limit,
                share(&|_| true),
                share(&|n| !queue.contains(n)),
                share(&|n| !listed.contains(n))
            );
        }
        for n in bad
            .iter()
            .filter(|n| !queue.contains(n) || !truth[*n].what.is_empty())
        {
            let place = queue.iter().position(|q| q == n);
            let what: String = truth[n].what.chars().take(50).collect();
            println!(
                "    {n:4} {what:<50} off {:3.0} %  place {place:?}",
                100.0 * error(n)
            );
            if std::env::var_os("DETAIL").is_some() {
                let (m, p) = (&all[n], &truth[n]);
                println!(
                    "         {:.3?} {:.3?} {:.0?} {:.0?}, truth {:.3?} {:.3?} {:.0?} {:.0?}",
                    m.onset, m.offset, m.f1, m.f2, p.onset, p.offset, p.f1, p.f2
                );
                for d in desk.doubts_of(*n, settings) {
                    println!("         {:.2} {}", d.confidence, d.reason);
                }
            }
        }
        let mut kinds: BTreeMap<DoubtKind, (usize, usize, f64)> = BTreeMap::new();
        for q in review.queue.iter().filter(|q| range.contains(&q.trial)) {
            for d in &q.doubts {
                let k = kinds.entry(d.kind).or_default();
                k.0 += 1;
                k.1 += usize::from(wrong(&q.trial));
                k.2 += d.confidence;
            }
        }
        for (kind, (n, right, sum)) in kinds {
            println!(
                "  {kind:?}: {n} times, right {right}, said {:.2}",
                sum / n as f64
            );
        }
    }
}
