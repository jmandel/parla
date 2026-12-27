use super::{Array, Class, Struct, Text, Value};
use flate2::bufread::ZlibDecoder;
use praatrs_core::{Error, Result};
use std::io::{BufRead, BufReader, Read};

/// What to do with a field or variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    Keep,
    /// Read past it.
    Skip,
    /// Keep it if it is a struct (its fields are asked about in turn), else read past it.
    IfStruct,
    /// For a struct array at the top level: hand over its elements one by one instead of collecting them.
    OneByOne,
}

#[derive(Debug)]
pub enum Event {
    Variable {
        name: String,
        value: Value,
    },
    /// One element of a struct array for which `Wanted::OneByOne` was answered. `value` is a 1 by 1 struct.
    Element {
        variable: String,
        index: usize,
        count: usize,
        value: Value,
    },
}

/// Limits for files from untrusted sources, in bytes. Sizes stated in a file are never trusted: memory grows only
/// with data that arrived.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Kept at the same time.
    pub kept: usize,
    /// Read after decompression, kept or not.
    pub read: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            kept: 1 << 30,
            read: 16 << 30,
        }
    }
}

const MAX_DEPTH: usize = 24;

fn damaged(what: &str) -> Error {
    Error::Format {
        message: format!("This MATLAB file is damaged: {what}."),
        line: None,
    }
}

fn unreadable(message: &str) -> Error {
    Error::Format {
        message: message.into(),
        line: None,
    }
}

/// Reads a file from start to end. `wanted` is asked about every variable (`["data"]`) and field (`["data", "params"]`);
/// `sink` gets the results as they are complete.
pub fn read(
    file: impl Read,
    limits: Limits,
    wanted: &dyn Fn(&[&str]) -> Wanted,
    sink: &mut dyn FnMut(Event) -> Result<()>,
) -> Result<()> {
    let mut file = BufReader::with_capacity(1 << 16, file);
    let big_endian = header(&mut file)?;
    let mut budget = Budget {
        kept: limits.kept,
        read: limits.read,
    };
    loop {
        // The end of the file is allowed only here.
        if file.fill_buf().map_err(io)?.is_empty() {
            return Ok(());
        }
        let mut outer = Stream::new(&mut file, big_endian, &mut budget);
        let (kind, size, _) = outer.tag()?;
        match kind {
            COMPRESSED => {
                let mut inner = ZlibDecoder::new((&mut file).take(size));
                let mut stream = Stream::new(&mut inner, big_endian, &mut budget);
                let (kind, size, _) = stream.tag()?;
                if kind == MATRIX {
                    stream.variable(size, wanted, sink)?;
                }
                let mut rest = inner.into_inner();
                // What is left of the compressed data, such as its checksum.
                std::io::copy(&mut rest, &mut std::io::sink()).map_err(io)?;
                if rest.limit() > 0 {
                    return Err(damaged("it ends too early"));
                }
            }
            MATRIX => outer.variable(size, wanted, sink)?,
            _ => outer.skip(size.next_multiple_of(8))?,
        }
    }
}

/// Checks the first 128 bytes; returns whether numbers are stored with the most significant byte first.
fn header(file: &mut impl BufRead) -> Result<bool> {
    let mut head = [0u8; 128];
    let mut n = 0;
    while n < head.len() {
        match file.read(&mut head[n..]).map_err(io)? {
            0 => break,
            k => n += k,
        }
    }
    let head = &head[..n];
    if head.starts_with(b"MATLAB 7.3") || head.starts_with(b"\x89HDF\r\n\x1a\n") {
        return Err(unreadable(
            "This MATLAB file has version 7.3, which cannot be read here. In MATLAB, load it and save it again as version 7: \
             load data.mat; save('data.mat', 'data', '-v7').",
        ));
    }
    if head.starts_with(b"# Created by Octave") || head.starts_with(b"Octave-1-") {
        return Err(unreadable(
            "This file is in Octave's own format. Save it as a MATLAB file: save('-v7', 'data.mat', 'data').",
        ));
    }
    let order = head.get(126..128).unwrap_or(b"");
    let (big_endian, version) = match order {
        b"IM" => (false, u16::from_le_bytes([head[124], head[125]])),
        b"MI" => (true, u16::from_be_bytes([head[124], head[125]])),
        _ => {
            return Err(unreadable(
                "This is not a MATLAB file of version 5 or 7. If it is one of version 4, load it in MATLAB and save it again.",
            ))
        }
    };
    if version >> 8 != 1 {
        return Err(unreadable(
            "This MATLAB file has an unknown version. Save it again in MATLAB with the option '-v7'.",
        ));
    }
    Ok(big_endian)
}

fn io(e: std::io::Error) -> Error {
    match e.kind() {
        std::io::ErrorKind::UnexpectedEof => damaged("it ends too early"),
        // From the decompression.
        std::io::ErrorKind::InvalidInput | std::io::ErrorKind::InvalidData => {
            damaged("its compressed data is wrong")
        }
        _ => unreadable(&format!("The file could not be read: {e}")),
    }
}

const MATRIX: u32 = 14;
const COMPRESSED: u32 = 15;

struct Budget {
    kept: usize,
    read: u64,
}

impl Budget {
    fn keep(&mut self, bytes: usize) -> Result<()> {
        self.kept = self
            .kept
            .checked_sub(bytes)
            .ok_or_else(|| unreadable("The file holds too much data to open here."))?;
        Ok(())
    }
}

/// The contents of one top-level element.
struct Stream<'a, R> {
    source: &'a mut R,
    big_endian: bool,
    position: u64,
    budget: &'a mut Budget,
    buffer: Vec<u8>,
}

type Tag = (u32, u64, Option<[u8; 4]>);

impl<'a, R: Read> Stream<'a, R> {
    fn new(source: &'a mut R, big_endian: bool, budget: &'a mut Budget) -> Self {
        Stream {
            source,
            big_endian,
            position: 0,
            budget,
            buffer: Vec::new(),
        }
    }

    fn fill(&mut self, bytes: &mut [u8]) -> Result<()> {
        self.source.read_exact(bytes).map_err(io)?;
        self.advance(bytes.len() as u64)
    }

    fn advance(&mut self, n: u64) -> Result<()> {
        self.position += n;
        self.budget.read =
            self.budget.read.checked_sub(n).ok_or_else(|| {
                unreadable("The file expands to more data than can be opened here.")
            })?;
        Ok(())
    }

    fn skip(&mut self, mut n: u64) -> Result<()> {
        self.buffer.resize(1 << 16, 0);
        while n > 0 {
            let part = n.min(self.buffer.len() as u64) as usize;
            self.source
                .read_exact(&mut self.buffer[..part])
                .map_err(io)?;
            self.advance(part as u64)?;
            n -= part as u64;
        }
        Ok(())
    }

    fn u32(&self, b: [u8; 4]) -> u32 {
        if self.big_endian {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        }
    }

    /// Type and number of bytes. Up to four bytes of data can be inside the tag.
    fn tag(&mut self) -> Result<Tag> {
        let mut first = [0; 4];
        let mut second = [0; 4];
        self.fill(&mut first)?;
        self.fill(&mut second)?;
        let kind = self.u32(first);
        if kind >> 16 != 0 {
            let size = kind >> 16;
            if size > 4 {
                return Err(damaged("a short element is too long"));
            }
            return Ok((kind & 0xffff, u64::from(size), Some(second)));
        }
        Ok((kind, u64::from(self.u32(second)), None))
    }

    /// Reads one element of raw data that ends at `end` at the latest, a piece at a time.
    fn data(&mut self, end: u64, mut each: impl FnMut(u32, &[u8]) -> Result<()>) -> Result<()> {
        let (kind, size, short) = self.tag()?;
        if let Some(bytes) = short {
            if self.position > end {
                return Err(damaged("an element is larger than what contains it"));
            }
            return each(kind, &bytes[..size as usize]);
        }
        if size > end.saturating_sub(self.position) {
            return Err(damaged("an element is larger than what contains it"));
        }
        let mut buffer = std::mem::take(&mut self.buffer);
        buffer.resize(1 << 16, 0); // a multiple of every number's size
        let mut left = size;
        while left > 0 {
            let part = left.min(buffer.len() as u64) as usize;
            self.fill(&mut buffer[..part])?;
            each(kind, &buffer[..part])?;
            left -= part as u64;
        }
        self.buffer = buffer;
        // Some writers leave out the padding of the last element.
        let padding = (size.next_multiple_of(8) - size).min(end.saturating_sub(self.position));
        self.skip(padding)
    }

    /// Integers that the format itself uses. They have only a few bytes; more are an error.
    fn small(&mut self, end: u64) -> Result<Vec<u8>> {
        let mut all = Vec::new();
        self.data(end, |_, bytes| {
            if all.len() + bytes.len() > 1 << 16 {
                return Err(damaged("a header is too long"));
            }
            all.extend_from_slice(bytes);
            Ok(())
        })?;
        Ok(all)
    }

    fn integers(&mut self, end: u64) -> Result<Vec<u32>> {
        let bytes = self.small(end)?;
        let (words, _) = bytes.as_chunks::<4>();
        Ok(words.iter().map(|b| self.u32(*b)).collect())
    }

    fn variable(
        &mut self,
        size: u64,
        wanted: &dyn Fn(&[&str]) -> Wanted,
        sink: &mut dyn FnMut(Event) -> Result<()>,
    ) -> Result<()> {
        let end = self.position + size;
        let head = self.matrix_header(end)?;
        let name = head.name.clone();
        let kept = self.budget.kept;
        match wanted(&[&name]) {
            Wanted::Skip => {}
            Wanted::OneByOne if head.class == STRUCT => {
                let names = self.field_names(end)?;
                let count = head.elements()?;
                if !names.is_empty() {
                    for index in 0..count {
                        let mut values = Vec::new();
                        for field in &names {
                            values.push(self.matrix(end, &mut vec![&name, field], wanted)?);
                        }
                        self.budget.kept = kept;
                        sink(Event::Element {
                            variable: name.clone(),
                            index,
                            count,
                            value: Value::Struct(Struct {
                                dims: vec![1, 1],
                                names: names.clone(),
                                values,
                            }),
                        })?;
                    }
                }
            }
            _ => {
                let value = self.contents(end, head, &mut vec![&name], wanted)?;
                self.budget.kept = kept;
                sink(Event::Variable { name, value })?;
            }
        }
        self.finish(end)
    }

    fn finish(&mut self, end: u64) -> Result<()> {
        match end.checked_sub(self.position) {
            Some(left) => self.skip(left),
            None => Err(damaged("an array is larger than it says")),
        }
    }

    /// An array inside another one; `path` ends with its own name.
    fn matrix(
        &mut self,
        end_of_parent: u64,
        path: &mut Vec<&str>,
        wanted: &dyn Fn(&[&str]) -> Wanted,
    ) -> Result<Value> {
        let (kind, size, _) = self.tag()?;
        if kind != MATRIX {
            return Err(damaged("an array is missing"));
        }
        if size > end_of_parent.saturating_sub(self.position) {
            return Err(damaged("an array is larger than what contains it"));
        }
        let end = self.position + size;
        self.budget.keep(64)?;
        if size == 0 {
            return Ok(Value::empty());
        }
        let value = if path.len() > MAX_DEPTH {
            return Err(damaged("it is nested too deeply"));
        } else if wanted(path) == Wanted::Skip {
            Value::Skipped
        } else {
            let head = self.matrix_header(end)?;
            if wanted(path) == Wanted::IfStruct && head.class != STRUCT {
                Value::Skipped
            } else {
                self.contents(end, head, path, wanted)?
            }
        };
        self.finish(end)?;
        Ok(value)
    }

    fn matrix_header(&mut self, end: u64) -> Result<Header> {
        let flags = self.integers(end)?;
        let flags = *flags
            .first()
            .ok_or_else(|| damaged("an array has no class"))?;
        let class = (flags & 0xff) as u8;
        // Objects of newer classes have another layout from here on.
        if class == OPAQUE {
            return Ok(Header {
                class,
                ..Default::default()
            });
        }
        let dims = self.integers(end)?;
        if dims.len() > 32 {
            return Err(damaged("an array has too many dimensions"));
        }
        let name = self.small(end)?;
        Ok(Header {
            class,
            logical: flags & 0x200 != 0,
            complex: flags & 0x800 != 0,
            dims: dims.into_iter().map(|d| d as usize).collect(),
            name: String::from_utf8_lossy(&name).into_owned(),
        })
    }

    fn field_names(&mut self, end: u64) -> Result<Vec<String>> {
        let length = self.integers(end)?.first().copied().unwrap_or(0) as usize;
        let bytes = self.small(end)?;
        if length == 0 {
            return Ok(Vec::new());
        }
        let names = bytes.chunks_exact(length).map(|b| {
            let text = b.split(|&c| c == 0).next().unwrap_or(b"");
            String::from_utf8_lossy(text).into_owned()
        });
        Ok(names.collect())
    }

    fn contents(
        &mut self,
        end: u64,
        head: Header,
        path: &mut Vec<&str>,
        wanted: &dyn Fn(&[&str]) -> Wanted,
    ) -> Result<Value> {
        let count = head.elements()?;
        match head.class {
            CELL => {
                let mut values = Vec::new();
                for _ in 0..count {
                    path.push("{}");
                    let value = self.matrix(end, path, wanted);
                    path.pop();
                    values.push(value?);
                }
                Ok(Value::Cell {
                    dims: head.dims,
                    values,
                })
            }
            STRUCT => {
                let names = self.field_names(end)?;
                let mut values = Vec::new();
                for _ in 0..if names.is_empty() { 0 } else { count } {
                    for name in &names {
                        // Paths are borrowed for a shorter time than `path` lives.
                        let mut longer: Vec<&str> = path.clone();
                        longer.push(name);
                        values.push(self.matrix(end, &mut longer, wanted)?);
                    }
                }
                Ok(Value::Struct(Struct {
                    dims: head.dims,
                    names,
                    values,
                }))
            }
            CHAR => {
                let units = self.characters(end)?;
                // UTF-8 can have another number of units than the array says.
                let dims = if units.len() == count {
                    head.dims
                } else {
                    vec![1, units.len()]
                };
                Ok(Value::Text(Text { dims, units }))
            }
            6..=15 => {
                let class = CLASSES[usize::from(head.class - 6)];
                let real = self.numbers(end, count)?;
                let imaginary = if head.complex {
                    Some(self.numbers(end, count)?)
                } else {
                    None
                };
                Ok(Value::Numeric(Array {
                    class,
                    logical: head.logical,
                    dims: head.dims,
                    real,
                    imaginary,
                }))
            }
            other => Ok(Value::Unsupported(other)),
        }
    }

    fn numbers(&mut self, end: u64, count: usize) -> Result<Vec<f64>> {
        let big_endian = self.big_endian;
        let mut all: Vec<f64> = Vec::new();
        // `data` borrows self, so the budget is settled piece by piece in a local.
        let mut kept = self.budget.kept;
        let result = self.data(end, |kind, bytes| {
            let n = bytes.len() / size_of_number(kind)?;
            kept = kept
                .checked_sub(8 * n)
                .ok_or_else(|| unreadable("The file holds too much data to open here."))?;
            if all.len() + n > count {
                return Err(damaged("an array has more numbers than it says"));
            }
            all.reserve(n);
            convert(kind, bytes, big_endian, &mut all);
            Ok(())
        });
        self.budget.kept = kept;
        result?;
        if all.len() != count {
            return Err(damaged("an array has fewer numbers than it says"));
        }
        all.shrink_to_fit();
        Ok(all)
    }

    fn characters(&mut self, end: u64) -> Result<Vec<u16>> {
        let big_endian = self.big_endian;
        let mut kept = self.budget.kept;
        let mut units = Vec::new();
        let mut utf8 = Vec::new();
        let result = self.data(end, |kind, bytes| {
            kept = kept
                .checked_sub(2 * bytes.len())
                .ok_or_else(|| unreadable("The file holds too much data to open here."))?;
            if kind == UTF8 {
                utf8.extend_from_slice(bytes);
            } else {
                let mut numbers = Vec::new();
                size_of_number(kind)?;
                convert(kind, bytes, big_endian, &mut numbers);
                units.extend(numbers.iter().map(|&x| x as u16));
            }
            Ok(())
        });
        self.budget.kept = kept;
        result?;
        if !utf8.is_empty() {
            units = String::from_utf8_lossy(&utf8).encode_utf16().collect();
        }
        Ok(units)
    }
}

#[derive(Default)]
struct Header {
    class: u8,
    logical: bool,
    complex: bool,
    dims: Vec<usize>,
    name: String,
}

impl Header {
    fn elements(&self) -> Result<usize> {
        let product = self
            .dims
            .iter()
            .try_fold(1usize, |n, &d| n.checked_mul(d))
            .filter(|&n| n < 1 << 31);
        // 0 times a large number is 0.
        match product {
            _ if self.dims.contains(&0) => Ok(0),
            Some(n) => Ok(n),
            None => Err(damaged("an array is impossibly large")),
        }
    }
}

const CELL: u8 = 1;
const STRUCT: u8 = 2;
const CHAR: u8 = 4;
const OPAQUE: u8 = 17;
const UTF8: u32 = 16;
const CLASSES: [Class; 10] = [
    Class::Double,
    Class::Single,
    Class::Int8,
    Class::Uint8,
    Class::Int16,
    Class::Uint16,
    Class::Int32,
    Class::Uint32,
    Class::Int64,
    Class::Uint64,
];

fn size_of_number(kind: u32) -> Result<usize> {
    match kind {
        1 | 2 | UTF8 => Ok(1),
        3 | 4 | 17 => Ok(2),
        5 | 6 | 7 | 18 => Ok(4),
        9 | 12 | 13 => Ok(8),
        _ => Err(damaged("numbers have an unknown type")),
    }
}

/// Numbers are stored in the smallest type that holds them, whatever the class of the array.
fn convert(kind: u32, bytes: &[u8], big_endian: bool, out: &mut Vec<f64>) {
    macro_rules! each {
        ($t:ty) => {{
            const N: usize = std::mem::size_of::<$t>();
            let (chunks, _) = bytes.as_chunks::<N>();
            if big_endian {
                out.extend(chunks.iter().map(|b| <$t>::from_be_bytes(*b) as f64));
            } else {
                out.extend(chunks.iter().map(|b| <$t>::from_le_bytes(*b) as f64));
            }
        }};
    }
    match kind {
        1 => each!(i8),
        2 | UTF8 => each!(u8),
        3 => each!(i16),
        4 | 17 => each!(u16),
        5 => each!(i32),
        6 | 18 => each!(u32),
        7 => each!(f32),
        9 => each!(f64),
        12 => each!(i64),
        13 => each!(u64),
        _ => {}
    }
}
