//! The transform of `fftpack.rs` for whole recordings: the same arithmetic, so the same bits, in an order that needs
//! no second copy of the data, few tables, and few passes over memory that does not fit in the cache.
//!
//! `n = top * size` values, where `top` is 2 or 4. Part `p` holds the transform of every `top`th value from `p` on.
//! It starts as transforms of `SHORT` values each, and passes of radix 4 join these, in place. The last pass joins the
//! parts. For a filter, the last pass forward, the change of the spectrum and the first pass backward are one.
use crate::fftpack::{
    backward2, backward4, backward4_first, backward4_last, forward2, forward4, forward4_first,
    forward4_last, twiddle, Fftpack,
};
use crate::{Error, Result};
use std::ops::Range;

const SHORT: usize = 1024;
/// Short transforms done together, to use all of each cache line.
const TOGETHER: usize = 8;
/// Shorter transforms are not worth dividing.
const LONG: usize = 1 << 16;
/// Tables of twiddle factors for longer stretches would take more than 100 MB.
const LONGEST_TABLE: usize = 1 << 22;
/// Twiddle factors that are computed at a time if there is no table.
const CHUNK: usize = 1024;

pub(crate) fn too_long() -> Error {
    Error::Analysis(
        "There is not enough memory to analyse a recording of this length. Save a part of it as a recording of its own and analyse that."
            .into(),
    )
}

/// Room for `len` values, or an error instead of the end of the program.
pub(crate) fn reserve<T>(len: usize) -> Result<Vec<T>> {
    let mut room = Vec::new();
    room.try_reserve_exact(len).map_err(|_| too_long())?;
    Ok(room)
}

fn zeros(len: usize) -> Result<Vec<f64>> {
    let mut room = reserve(len)?;
    room.resize(len, 0.0);
    Ok(room)
}

/// Transforms `n` values, of which `signal` are those from place `lead` on and the others are 0, has the spectrum
/// changed, and transforms it back. Gives the values in the places of `signal`, times `n`.
///
/// `change` gets the elements of `[re 0, re 1, im 1, re 2, ..., re n/2]` in some order: the place of the first, and
/// the real and imaginary part of a bin, or one real value for the first and the last.
pub(crate) fn filter(
    signal: &[f64],
    lead: usize,
    n: usize,
    mut change: impl FnMut(usize, &mut [f64]),
) -> Result<Filtered> {
    let len = signal.len();
    assert!(n >= lead + len);
    if n < LONG {
        let mut data = vec![0.0; n];
        data[lead..lead + len].copy_from_slice(signal);
        let mut fft = Fftpack::new(n);
        fft.forward(&mut data);
        in_bins(&mut data, change);
        fft.backward(&mut data);
        let parts = vec![(0, data)];
        return Ok(Filtered { len, lead, parts });
    }
    let value = |i: usize| signal.get(i.wrapping_sub(lead)).copied().unwrap_or(0.0);
    let mut plan = Divided::new(n)?;
    let mut parts = plan.forward(value)?;
    plan.join(&mut parts, |place, bin| {
        change(place, bin);
    });
    let parts = plan.backward(parts, lead, len)?;
    Ok(Filtered { len, lead, parts })
}

/// A filtered recording. It stays in parts, because to put it in order would need as much memory again.
#[derive(Debug, Clone)]
pub(crate) struct Filtered {
    len: usize,
    /// Place of the first sample in the transform.
    lead: usize,
    /// Part `p` has the values in the places `p + i * parts.len()`, from the given `i` on.
    parts: Vec<(usize, Vec<f64>)>,
}

impl Filtered {
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn scale(&mut self, factor: f64) {
        for (_, values) in &mut self.parts {
            values.iter_mut().for_each(|x| *x *= factor);
        }
    }

    /// Adds the samples in this range, which must exist, to `to`.
    pub fn copy(&self, range: Range<usize>, to: &mut Vec<f64>) {
        let first = to.len();
        to.resize(first + range.len(), 0.0);
        let to = &mut to[first..];
        let count = self.parts.len();
        for (i, place) in (range.start + self.lead..).take(count).enumerate() {
            let (start, values) = &self.parts[place % count];
            // The range may end before it reaches this part.
            let values = values.get(place / count - start..).unwrap_or_default();
            for (to, value) in to.iter_mut().skip(i).step_by(count).zip(values) {
                *to = *value;
            }
        }
    }
}

/// Transforms `n` values and gives the spectrum to `take`, as `filter` does to `change`.
pub(crate) fn spectrum(
    n: usize,
    value: impl Fn(usize) -> f64,
    mut take: impl FnMut(usize, &[f64]),
) -> Result<()> {
    if n < LONG {
        let mut data = (0..n).map(value).collect();
        Fftpack::new(n).forward(&mut data);
        in_bins(&mut data, |place, bin| take(place, bin));
        return Ok(());
    }
    let mut plan = Divided::new(n)?;
    let mut parts = plan.forward(value)?;
    plan.join(&mut parts, |place, bin| take(place, bin));
    Ok(())
}

fn in_bins(data: &mut [f64], mut change: impl FnMut(usize, &mut [f64])) {
    let (first, rest) = data.split_at_mut(1);
    change(0, first);
    for (i, bin) in rest.chunks_mut(2).enumerate() {
        change(2 * i + 1, bin);
    }
}

/// For parts 1, 2 and 3; see `fftpack::twiddle`.
type Twiddles = [[f64; 2]; 3];

/// For joining four stretches of `len` values.
fn twiddles(n: usize, len: usize, k: usize) -> Twiddles {
    [1, 2, 3].map(|part| twiddle(n, part * (n / (4 * len)), k))
}

struct Divided {
    n: usize,
    /// Number of parts.
    top: usize,
    /// Values in each part: `SHORT` times a power of 4.
    size: usize,
    short: Fftpack,
    /// For the passes that join stretches of `SHORT`, `4 * SHORT`, ... values: the twiddles for `k = 1, 2, ...`
    /// The longest is missing if it would take too much memory.
    tables: Vec<Vec<Twiddles>>,
}

/// One pass over a stretch, for some bins `k` and those as far from the other end: `pass(stretch, first, low, high)`.
/// `low` are the twiddles for `k = first, first + 1, ...`, and `high` those for `len / 2 - k`, the last one first.
type Pass = fn(&mut [f64], usize, &[Twiddles], &[Twiddles]);

impl Divided {
    fn new(n: usize) -> Result<Self> {
        let top = if n.trailing_zeros().is_multiple_of(2) {
            4
        } else {
            2
        };
        let size = n / top;
        let mut tables: Vec<Vec<Twiddles>> = Vec::new();
        let mut len = (size / 4).min(LONGEST_TABLE);
        while len >= SHORT {
            let mut table = reserve(len / 2 - 1)?;
            match tables.last() {
                // Every fourth angle, with the same rounding.
                Some(longer) => table.extend(longer.iter().skip(3).step_by(4)),
                None => table.extend((1..len / 2).map(|k| twiddles(n, len, k))),
            }
            tables.push(table);
            len /= 4;
        }
        tables.reverse();
        Ok(Divided {
            n,
            top,
            size,
            short: Fftpack::new(SHORT),
            tables,
        })
    }

    fn table(&self, len: usize) -> Option<&Vec<Twiddles>> {
        self.tables.get((len / SHORT).trailing_zeros() as usize / 2)
    }

    /// The transforms of the parts.
    fn forward(&mut self, value: impl Fn(usize) -> f64) -> Result<Vec<Vec<f64>>> {
        let count = self.size / SHORT;
        let mut together = vec![vec![0.0; SHORT]; TOGETHER];
        let mut parts = Vec::new();
        for p in 0..self.top {
            let mut part = zeros(self.size)?;
            for first in (0..count).step_by(TOGETHER) {
                for i in 0..SHORT {
                    let row = p + self.top * (first + i * count);
                    for (k, values) in together.iter_mut().enumerate() {
                        values[i] = value(row + self.top * k);
                    }
                }
                for (k, values) in together.iter_mut().enumerate() {
                    self.short.forward(values);
                    let place = SHORT * reversed(first + k, count);
                    part[place..place + SHORT].copy_from_slice(values);
                }
            }
            for quarter in part.chunks_exact_mut(self.size / 4) {
                self.join_stretches(quarter);
            }
            parts.push(part);
        }
        self.longest_pass(&mut parts, forward_pass);
        for part in &mut parts {
            forward_ends(part);
        }
        Ok(parts)
    }

    /// The parts transformed back, with only the values in the places `lead..lead + len`: see `Filtered`.
    fn backward(
        &mut self,
        mut parts: Vec<Vec<f64>>,
        lead: usize,
        len: usize,
    ) -> Result<Vec<(usize, Vec<f64>)>> {
        self.longest_pass(&mut parts, backward_pass);
        let count = self.size / SHORT;
        let mut together = vec![vec![0.0; SHORT]; TOGETHER];
        let mut needed = Vec::new();
        // Each part makes room for the values from the next.
        for (p, mut part) in parts.into_iter().enumerate() {
            backward_ends(&mut part);
            for quarter in part.chunks_exact_mut(self.size / 4) {
                self.divide_stretches(quarter);
            }
            let place = |i: usize| i.saturating_sub(p).div_ceil(self.top);
            let range = place(lead)..place(lead + len);
            let mut values = zeros(range.len())?;
            for first in (0..count).step_by(TOGETHER) {
                for (k, short) in together.iter_mut().enumerate() {
                    let place = SHORT * reversed(first + k, count);
                    short.copy_from_slice(&part[place..place + SHORT]);
                    self.short.backward(short);
                }
                for i in 0..SHORT {
                    for (k, short) in together.iter().enumerate() {
                        let to = (first + k + i * count).wrapping_sub(range.start);
                        if let Some(to) = values.get_mut(to) {
                            *to = short[i];
                        }
                    }
                }
            }
            needed.push((range.start, values));
        }
        Ok(needed)
    }

    /// Joins a stretch from transforms of `SHORT` values, small stretches first, to stay in the cache.
    fn join_stretches(&self, stretch: &mut [f64]) {
        let len = stretch.len() / 4;
        if len < SHORT {
            return;
        }
        for quarter in stretch.chunks_exact_mut(len) {
            self.join_stretches(quarter);
        }
        if let Some(table) = self.table(len) {
            forward_pass(stretch, 1, &table[..len / 4], &table[len / 4 - 1..]);
        }
        forward_ends(stretch);
    }

    fn divide_stretches(&self, stretch: &mut [f64]) {
        let len = stretch.len() / 4;
        if len < SHORT {
            return;
        }
        if let Some(table) = self.table(len) {
            backward_pass(stretch, 1, &table[..len / 4], &table[len / 4 - 1..]);
        }
        backward_ends(stretch);
        for quarter in stretch.chunks_exact_mut(len) {
            self.divide_stretches(quarter);
        }
    }

    /// The pass over four quarters of each part. It serves all parts at once in case there is no table.
    fn longest_pass(&self, parts: &mut [Vec<f64>], pass: Pass) {
        let len = self.size / 4;
        let (mut low, mut high) = (Vec::new(), Vec::new());
        for first in (1..=len / 4).step_by(CHUNK) {
            let end = (first + CHUNK).min(len / 4 + 1);
            let mirrored = len / 2 + 1 - end..len / 2 + 1 - first;
            let (low, high) = match self.table(len) {
                Some(table) => (
                    &table[first - 1..end - 1],
                    &table[mirrored.start - 1..mirrored.end - 1],
                ),
                None => {
                    low.clear();
                    low.extend((first..end).map(|k| twiddles(self.n, len, k)));
                    high.clear();
                    high.extend(mirrored.map(|k| twiddles(self.n, len, k)));
                    (&low[..], &high[..])
                }
            };
            for part in parts.iter_mut() {
                pass(part, first, low, high);
            }
        }
    }

    /// The last pass forward, `change`, and the first pass backward.
    fn join(&self, parts: &mut [Vec<f64>], mut change: impl FnMut(usize, &mut [f64])) {
        let len = self.size;
        match parts {
            [a, b, c, d] => {
                let mut ends = forward4_first([a[0], b[0], c[0], d[0]]);
                let (first, last) = ends[0].split_at_mut(1);
                change(0, first);
                change(4 * len - 1, last);
                change(2 * len - 1, &mut ends[1]);
                let first = backward4_first(ends);
                let mut ends = forward4_last([a[len - 1], b[len - 1], c[len - 1], d[len - 1]]);
                change(len - 1, &mut ends[0]);
                change(3 * len - 1, &mut ends[1]);
                let last = backward4_last(ends);
                for (i, part) in [&mut *a, b, c, d].into_iter().enumerate() {
                    (part[0], part[len - 1]) = (first[i], last[i]);
                }
                let (a, b, c, d) = (bins(a), bins(b), bins(c), bins(d));
                for (i, (((a, b), c), d)) in a.iter_mut().zip(b).zip(c).zip(d).enumerate() {
                    let w = twiddles(self.n, len, i + 1);
                    let mut x = forward4(w, [*a, *b, *c, *d]);
                    let i = 2 * i + 2;
                    change(i - 1, &mut x[0]);
                    change(2 * len - i - 1, &mut x[1]);
                    change(2 * len + i - 1, &mut x[2]);
                    change(4 * len - i - 1, &mut x[3]);
                    [*a, *b, *c, *d] = backward4(w, x);
                }
            }
            [a, b] => {
                let mut outer = [a[0] + b[0], a[0] - b[0]];
                let mut middle = [a[len - 1], -b[len - 1]];
                let (first, last) = outer.split_at_mut(1);
                change(0, first);
                change(len - 1, &mut middle);
                change(2 * len - 1, last);
                (a[0], b[0]) = (outer[0] + outer[1], outer[0] - outer[1]);
                a[len - 1] = middle[0] + middle[0];
                b[len - 1] = -(middle[1] + middle[1]);
                for (i, (a, b)) in bins(a).iter_mut().zip(bins(b)).enumerate() {
                    let w = twiddle(self.n, 1, i + 1);
                    let mut x = forward2(w, [*a, *b]);
                    let i = 2 * i + 2;
                    change(i - 1, &mut x[0]);
                    change(2 * len - i - 1, &mut x[1]);
                    [*a, *b] = backward2(w, x);
                }
            }
            _ => unreachable!("2 or 4 parts"),
        }
    }
}

/// `k` with its digits to base 4 in reverse order, as a number below `count`.
fn reversed(mut k: usize, count: usize) -> usize {
    let mut reversed = 0;
    let mut place = count / 4;
    while place > 0 {
        reversed += k % 4 * place;
        k /= 4;
        place /= 4;
    }
    reversed
}

fn quarters(stretch: &mut [f64]) -> [&mut [f64]; 4] {
    let (ab, cd) = stretch.split_at_mut(stretch.len() / 2);
    let (a, b) = ab.split_at_mut(ab.len() / 2);
    let (c, d) = cd.split_at_mut(cd.len() / 2);
    [a, b, c, d]
}

/// The pairs of real and imaginary parts between the first and the last value.
fn bins(values: &mut [f64]) -> &mut [[f64; 2]] {
    values[1..].as_chunks_mut().0
}

/// The result for bin `k` of the four quarters goes to `k` and, from the other end, to `len / 2 - k`. Doing both of
/// these bins together, everything stays in place.
fn forward_pass(stretch: &mut [f64], first: usize, low: &[Twiddles], high: &[Twiddles]) {
    let [a, b, c, d] = quarters(stretch).map(bins);
    let last = a.len();
    for (i, (&w, &w_mirror)) in low.iter().zip(high.iter().rev()).enumerate() {
        let k = first - 1 + i;
        let mirror = last - 1 - k;
        let x = forward4(w, [a[k], b[k], c[k], d[k]]);
        let y = forward4(w_mirror, [a[mirror], b[mirror], c[mirror], d[mirror]]);
        [a[k], b[mirror], c[k], d[mirror]] = x;
        [a[mirror], b[k], c[mirror], d[k]] = y;
    }
}

fn backward_pass(stretch: &mut [f64], first: usize, low: &[Twiddles], high: &[Twiddles]) {
    let [a, b, c, d] = quarters(stretch).map(bins);
    let last = a.len();
    for (i, (&w, &w_mirror)) in low.iter().zip(high.iter().rev()).enumerate() {
        let k = first - 1 + i;
        let mirror = last - 1 - k;
        let x = backward4(w, [a[k], b[mirror], c[k], d[mirror]]);
        let y = backward4(w_mirror, [a[mirror], b[k], c[mirror], d[k]]);
        [a[k], b[k], c[k], d[k]] = x;
        [a[mirror], b[mirror], c[mirror], d[mirror]] = y;
    }
}

/// The first and last values of the quarters, which `forward_pass` leaves out.
fn forward_ends(stretch: &mut [f64]) {
    let [a, b, c, d] = quarters(stretch);
    let end = a.len() - 1;
    let first = forward4_first([a[0], b[0], c[0], d[0]]);
    let last = forward4_last([a[end], b[end], c[end], d[end]]);
    [[a[0], d[end]], [b[end], c[0]]] = first;
    [[a[end], b[0]], [c[end], d[0]]] = last;
}

fn backward_ends(stretch: &mut [f64]) {
    let [a, b, c, d] = quarters(stretch);
    let end = a.len() - 1;
    let first = backward4_first([[a[0], d[end]], [b[end], c[0]]]);
    let last = backward4_last([[a[end], b[0]], [c[end], d[0]]]);
    [a[0], b[0], c[0], d[0]] = first;
    [a[end], b[end], c[end], d[end]] = last;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn irregular(i: usize) -> f64 {
        ((i % 10007).pow(2) as f64 * 0.37).sin()
    }

    /// To the last bit, not only close.
    #[test]
    fn the_same_as_fftpack() {
        for (bits, length) in [(10, 700), (16, 40000), (17, 131000), (18, 200000), (19, 5)] {
            let (n, lead) = (1 << bits, if bits == 18 { 1000 } else { 3 });
            let signal: Vec<f64> = (0..length).map(irregular).collect();
            let change = |place: usize, x: f64| x * (place % 1013) as f64 * 1e-3;
            let mut expected = vec![0.0; n];
            expected[lead..lead + length].copy_from_slice(&signal);
            let mut fft = Fftpack::new(n);
            fft.forward(&mut expected);

            let mut found = vec![f64::NAN; n];
            let value = |i: usize| signal.get(i.wrapping_sub(lead)).copied().unwrap_or(0.0);
            spectrum(n, value, |place, bin| {
                found[place..place + bin.len()].copy_from_slice(bin)
            })
            .unwrap();
            assert!(found == expected, "spectrum of 2^{bits}");

            for (i, x) in expected.iter_mut().enumerate() {
                *x = change(i, *x);
            }
            fft.backward(&mut expected);
            let filtered = filter(&signal, lead, n, |place, bin| {
                for (i, x) in bin.iter_mut().enumerate() {
                    *x = change(place + i, *x);
                }
            });
            let filtered = filtered.unwrap();
            let mut samples = Vec::new();
            for start in (0..length).step_by(777) {
                filtered.copy(start..length.min(start + 777), &mut samples);
            }
            assert!(
                samples == expected[lead..lead + length],
                "filter of 2^{bits}"
            );
        }
    }

    /// Without a table for the longest pass.
    #[test]
    fn computed_twiddles_are_the_same() {
        let with = |tables: usize| {
            let mut plan = Divided::new(1 << 18).unwrap();
            plan.tables.truncate(tables);
            let parts = plan.forward(irregular).unwrap();
            plan.backward(parts, 0, 1 << 18).unwrap()
        };
        assert_eq!(Divided::new(1 << 18).unwrap().tables.len(), 3);
        assert!(with(3) == with(2));
    }

    #[test]
    fn too_much_memory_is_an_error() {
        assert!(zeros(usize::MAX / 8).is_err());
    }
}
