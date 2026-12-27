//! Dividing frames over threads. In WebAssembly there is one thread; there the web client divides the work over workers.
use crate::Result;
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};

/// 0 = as many as there are cores.
static THREADS: AtomicUsize = AtomicUsize::new(0);

/// The most threads that one analysis may use. For programs that run several analyses at once.
pub fn set_threads(n: usize) {
    THREADS.store(n, Ordering::Relaxed);
}

/// Number of cores, or what `set_threads` said.
pub fn threads() -> usize {
    match THREADS.load(Ordering::Relaxed) {
        0 => std::thread::available_parallelism().map_or(1, |c| c.get()),
        n => n,
    }
}

/// The numbers in a job (see docs/SPEC.md, "Several cores"), read in order. Every read is checked.
pub(crate) struct JobReader<'a>(pub &'a [f64]);

impl<'a> JobReader<'a> {
    pub fn malformed() -> crate::Error {
        crate::Error::Analysis("The job is malformed.".into())
    }

    pub fn number(&mut self) -> Result<f64> {
        let (&first, rest) = self.0.split_first().ok_or_else(Self::malformed)?;
        self.0 = rest;
        Ok(first)
    }

    pub fn count(&mut self) -> Result<usize> {
        let x = self.number()?;
        // Exact in f64, and small enough for any sum of a few of them.
        if x >= 0.0 && x.fract() == 0.0 && x < (1u64 << 31) as f64 {
            Ok(x as usize)
        } else {
            Err(Self::malformed())
        }
    }

    #[allow(dead_code)]
    pub fn numbers(&mut self, n: usize) -> Result<&'a [f64]> {
        let (taken, rest) = self.0.split_at_checked(n).ok_or_else(Self::malformed)?;
        self.0 = rest;
        Ok(taken)
    }
}

/// Runs `work` for consecutive ranges that make up `0..n`, on `threads()` threads,
/// and returns the results in order. A range has at most `longest` frames.
pub(crate) fn map_ranges<T: Send>(
    n: usize,
    longest: usize,
    work: impl Fn(Range<usize>) -> Result<T> + Sync,
) -> Result<Vec<T>> {
    let longest = longest.max(1);
    let ranges = n.div_ceil(longest);
    let range = |i: usize| i * longest..n.min((i + 1) * longest);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let threads = threads().min(ranges);
        if threads > 1 {
            let next = AtomicUsize::new(0);
            let run = || {
                let mut done = Vec::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= ranges {
                        return done;
                    }
                    done.push((i, work(range(i))));
                }
            };
            let mut all: Vec<(usize, Result<T>)> = std::thread::scope(|scope| {
                let handles: Vec<_> = (0..threads).map(|_| scope.spawn(run)).collect();
                let results = handles.into_iter().map(|h| match h.join() {
                    Ok(done) => done,
                    Err(panic) => std::panic::resume_unwind(panic),
                });
                results.flatten().collect()
            });
            all.sort_by_key(|(i, _)| *i);
            return all.into_iter().map(|(_, result)| result).collect();
        }
    }
    (0..ranges).map(|i| work(range(i))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_come_in_order() {
        for (n, longest) in [(0, 5), (1, 5), (1000, 7), (10, 0)] {
            let parts = map_ranges(n, longest, |r| Ok(r.collect::<Vec<_>>())).unwrap();
            assert_eq!(parts.concat(), (0..n).collect::<Vec<_>>());
        }
        let fails = map_ranges(1000, 7, |r| match r.contains(&500) {
            true => Err(JobReader::malformed()),
            false => Ok(()),
        });
        assert!(fails.is_err());
    }
}
