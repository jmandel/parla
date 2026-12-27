//! Runs analyses from a list, for the comparisons with Praat on other recordings in `parity/review`.
#![allow(dead_code, clippy::unit_arg)]
use praatrs_core::*;
use std::io::Write;
use std::time::{Duration, Instant};
fn load(p: &str) -> Sound {
    audio::decode(&std::fs::read(p).unwrap()).unwrap()
}
fn put(path: &str, head: &[f64], v: &[f64]) {
    let mut o = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    for x in head.iter().chain(v) {
        o.write_all(&x.to_le_bytes()).unwrap();
    }
}
struct Rng(u64);
impl Rng {
    fn n(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.n() % n.max(1) as u64) as usize
    }
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let f = |i: usize| a[i].parse::<f64>().unwrap();
    match a[0].as_str() {
        // jobs from stdin: one per line, tab-separated
        "jobs" => {
            for l in std::io::stdin().lines() {
                let l = l.unwrap();
                let j: Vec<&str> = l.split('\t').collect();
                let n = |i: usize| j[i].parse::<f64>().unwrap();
                let s = match audio::decode(&std::fs::read(j[1]).unwrap()) {
                    Ok(s) => s,
                    Err(e) => {
                        println!("refused\t{e}");
                        continue;
                    }
                };
                let out = j[2];
                let r = std::panic::catch_unwind(|| match j[0] {
                    "spectrogram" => spectrogram::analyse(
                        &s,
                        &spectrogram::SpectrogramSettings {
                            window_shape: Default::default(),
                            window_length: n(3),
                            max_frequency: n(4),
                            time_step: n(5),
                            frequency_step: n(6),
                        },
                    )
                    .map(|g| {
                        put(
                            out,
                            &[
                                g.time.nx as f64,
                                g.time.dx,
                                g.time.x1,
                                g.frequency.nx as f64,
                                g.frequency.dx,
                                g.frequency.x1,
                            ],
                            &g.power,
                        )
                    }),
                    "ltas" => spectrum::ltas(&s, n(3))
                        .map(|g| put(out, &[g.axis.nx as f64, g.axis.dx, g.axis.x1], &g.db)),
                    "resample" => Ok({
                        let g = resample::resample(&s, n(3), n(4) as usize).unwrap();
                        put(
                            out,
                            &[
                                g.axis.nx as f64,
                                g.axis.dx,
                                g.axis.x1,
                                g.channels.len() as f64,
                            ],
                            &g.channels.concat(),
                        )
                    }),
                    "load" => Ok(put(
                        out,
                        &[s.axis.nx as f64, s.axis.xmax, s.channels.len() as f64],
                        &s.channels.concat(),
                    )),
                    // step floor ceiling pitchfactor(or 0: tier) durations t:v,...  pitchpoints
                    "manip" => {
                        let src = manipulation::source(&s);
                        let set = pitch::PitchSettings {
                            time_step: Some(n(3)),
                            floor: n(4),
                            ceiling: n(5),
                            ..pitch::PitchSettings::standard(pitch::PitchMethod::RawAc)
                        };
                        pitch::analyse(&src, &set).and_then(|p| {
                            let pu = pulses::from_sound_and_pitch(&src, &p);
                            let mut t = manipulation::pitch_tier(&p);
                            let pts = |x: &str| {
                                x.split(',')
                                    .filter(|x| !x.is_empty())
                                    .map(|x| {
                                        let (a, b) = x.split_once(':').unwrap();
                                        tier::TierPoint {
                                            time: a.parse().unwrap(),
                                            value: b.parse().unwrap(),
                                        }
                                    })
                                    .collect::<Vec<_>>()
                            };
                            if !j[8].is_empty() {
                                t.points = pts(j[8])
                            }
                            for p in &mut t.points {
                                p.value *= n(6)
                            }
                            let d = tier::Tier {
                                points: pts(j[7]),
                                ..t.clone()
                            };
                            manipulation::resynthesise_with_seed(&s, &pu, &t, &d, 1).map(|g| {
                                put(
                                    out,
                                    &[g.axis.nx as f64, g.axis.xmax, pu.times.len() as f64],
                                    &g.channels[0],
                                )
                            })
                        })
                    }
                    x => panic!("{x}"),
                });
                match r {
                    Ok(Ok(())) => println!("ok"),
                    Ok(Err(e)) => println!("refused\t{e}"),
                    Err(_) => println!("PANIC"),
                }
            }
        }
        "textgrid" => {
            for p in &a[2..] {
                let b = std::fs::read(p).unwrap();
                let o = format!(
                    "{}/{}",
                    a[1],
                    std::path::Path::new(p)
                        .file_name()
                        .unwrap()
                        .to_str()
                        .unwrap()
                );
                match textgrid::parse(&b) {
                    Ok(g) => {
                        let w = textgrid::write(&g);
                        assert_eq!(
                            textgrid::parse(w.as_bytes()).as_ref(),
                            Ok(&g),
                            "round trip {p}"
                        );
                        std::fs::write(&o, w).unwrap();
                        std::fs::write(o + ".json", serde_json::to_string(&g).unwrap()).unwrap();
                    }
                    Err(e) => std::fs::write(o + ".err", e.to_string()).unwrap(),
                }
            }
        }
        // fuzz SECONDS SEED files...
        "fuzz" => {
            let end = Instant::now() + Duration::from_secs_f64(f(1));
            let mut r = Rng(f(2) as u64 * 7919 + 1);
            let files: Vec<(String, Vec<u8>)> = a[3..]
                .iter()
                .map(|p| (p.clone(), std::fs::read(p).unwrap()))
                .collect();
            let (mut n, mut ok) = (0u64, 0u64);
            let mut worst = (Duration::ZERO, String::new());
            std::panic::set_hook(Box::new(|_| {}));
            while Instant::now() < end {
                let (name, b) = &files[r.below(files.len())];
                let mut b = b.clone();
                let grid = name.ends_with("TextGrid");
                for _ in 0..1 + r.below(6) {
                    if b.is_empty() {
                        break;
                    }
                    let head = if r.below(2) == 0 {
                        b.len()
                    } else {
                        b.len().min(200)
                    };
                    let i = r.below(head);
                    match r.below(8) {
                        0 => b[i] = r.n() as u8,
                        1 => b[i] ^= 1 << r.below(8),
                        2 => b.truncate(i),
                        3 => {
                            let e = (i + r.below(40)).min(b.len());
                            b.drain(i..e);
                        }
                        4 => {
                            let e = (i + r.below(200)).min(b.len());
                            let c = b[i..e].to_vec();
                            let at = r.below(b.len());
                            b.splice(at..at, c);
                        }
                        5 => {
                            for k in i..(i + 4).min(b.len()) {
                                b[k] = [0, 0xff, 0x7f, 0x80][r.below(4)]
                            }
                        }
                        6 => {
                            if grid {
                                let t: &[&[u8]] = &[
                                    b"\"",
                                    b"<exists>",
                                    b"1e999",
                                    b"-1",
                                    b"99999999999",
                                    b"18446744073709551616",
                                    b"NaN",
                                    b"!",
                                    b"\0",
                                    b"\"IntervalTier\"",
                                    b"1/0",
                                    b"0x10",
                                    b"\xff\xfe",
                                    b"--undefined--",
                                ];
                                let x = t[r.below(t.len())];
                                b.splice(i..i, x.iter().copied());
                            }
                        }
                        _ => {
                            let (_, o) = &files[r.below(files.len())];
                            let s = r.below(o.len());
                            let e = (s + r.below(64)).min(o.len());
                            let c = &o[s..e];
                            for (k, x) in c.iter().enumerate() {
                                if i + k < b.len() {
                                    b[i + k] = *x
                                }
                            }
                        }
                    }
                }
                let t = Instant::now();
                let res = std::panic::catch_unwind(|| {
                    if grid {
                        textgrid::parse(&b)
                            .map(|g| {
                                let w = textgrid::write(&g);
                                let again = textgrid::parse(w.as_bytes());
                                if again.as_ref() != Ok(&g) {
                                    panic!("round trip")
                                }
                            })
                            .is_ok()
                    } else {
                        audio::decode(&b).is_ok()
                    }
                });
                let d = t.elapsed();
                n += 1;
                if d > worst.0 {
                    worst = (d, name.clone());
                    if d > Duration::from_secs(2) {
                        std::fs::write(format!("slow_{}", n), &b).unwrap();
                    }
                }
                match res {
                    Ok(x) => ok += x as u64,
                    Err(e) => {
                        let m = e
                            .downcast_ref::<String>()
                            .cloned()
                            .or(e.downcast_ref::<&str>().map(|x| x.to_string()))
                            .unwrap_or_default();
                        let p = format!("crash_{}_{}", a[2], n);
                        std::fs::write(&p, &b).unwrap();
                        println!("PANIC {name} -> {p}: {m}")
                    }
                }
            }
            println!(
                "{n} inputs, {ok} accepted, slowest {:?} {}",
                worst.0, worst.1
            );
            let m = std::fs::read_to_string("/proc/self/status").unwrap();
            println!("{}", m.lines().find(|l| l.starts_with("VmHWM")).unwrap());
        }
        _ => panic!(),
    }
}
