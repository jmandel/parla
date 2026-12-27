use super::{Array, Class, Value};
use flate2::{write::ZlibEncoder, Compression};
use std::io::Write;

/// A file of version 7: every variable compressed. `created` goes into the readable header.
pub fn write(variables: &[(&str, &Value)], created: &str) -> Vec<u8> {
    let mut file = header(created);
    for (name, value) in variables {
        let mut raw = Vec::new();
        matrix(&mut raw, name, value);
        // The tracks are noise in their last digits: more effort gains little.
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::new(3));
        // Writing to memory cannot fail.
        let _ = encoder.write_all(&raw);
        let packed = encoder.finish().unwrap_or_default();
        file.extend_from_slice(&15u32.to_le_bytes());
        file.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        file.extend_from_slice(&packed);
    }
    file
}

/// Without compression, as version 6.
pub fn write_plain(variables: &[(&str, &Value)]) -> Vec<u8> {
    let mut file = header("");
    for (name, value) in variables {
        matrix(&mut file, name, value);
    }
    file
}

fn header(created: &str) -> Vec<u8> {
    let mut file = Vec::new();
    let text = format!("MATLAB 5.0 MAT-file, Platform: praatrs, Created on: {created}");
    let text: Vec<u8> = text.bytes().filter(u8::is_ascii).take(116).collect();
    file.extend_from_slice(&text);
    file.resize(124, b' ');
    file[116..124].fill(0);
    file.extend_from_slice(&0x0100u16.to_le_bytes());
    file.extend_from_slice(b"IM");
    file
}

/// One element of raw data, padded to 8 bytes; at most 4 bytes go into the tag, as the format requires.
fn element(out: &mut Vec<u8>, kind: u32, bytes: &[u8]) {
    if (1..=4).contains(&bytes.len()) {
        out.extend_from_slice(&(kind | (bytes.len() as u32) << 16).to_le_bytes());
        out.extend_from_slice(bytes);
        out.resize(out.len() + 4 - bytes.len(), 0);
    } else {
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(bytes);
        out.resize(out.len().next_multiple_of(8), 0);
    }
}

fn integers(out: &mut Vec<u8>, kind: u32, values: impl Iterator<Item = u32>) {
    let bytes: Vec<u8> = values.flat_map(u32::to_le_bytes).collect();
    element(out, kind, &bytes);
}

fn matrix(out: &mut Vec<u8>, name: &str, value: &Value) {
    let start = out.len();
    out.extend_from_slice(&14u32.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    let mut head = |class: u32, flags: u32, dims: &[usize]| {
        integers(out, 6, [class | flags, 0].into_iter());
        // A matrix has at least two dimensions.
        let dims = dims.iter().copied().chain([1, 1]).take(dims.len().max(2));
        integers(out, 5, dims.map(|d| d as u32));
        element(out, 1, name.as_bytes());
    };
    match value {
        Value::Numeric(array) => {
            let flags =
                (u32::from(array.logical) << 9) | (u32::from(array.imaginary.is_some()) << 11);
            head(array.class as u32, flags, &array.dims);
            numbers(out, array, &array.real);
            if let Some(imaginary) = &array.imaginary {
                numbers(out, array, imaginary);
            }
        }
        Value::Text(text) => {
            head(4, 0, &text.dims);
            let bytes: Vec<u8> = text.units.iter().flat_map(|u| u.to_le_bytes()).collect();
            element(out, 4, &bytes);
        }
        Value::Cell { dims, values } => {
            head(1, 0, dims);
            values.iter().for_each(|v| matrix(out, "", v));
        }
        Value::Struct(s) => {
            head(2, 0, &s.dims);
            // MATLAB's limit for names is 63 characters; without long ones, files of old versions use 32 bytes.
            let longest = s.names.iter().map(String::len).max().unwrap_or(0);
            let length = if longest < 32 { 32 } else { 64 };
            integers(out, 5, [length as u32].into_iter());
            let mut names = vec![0u8; length * s.names.len()];
            for (slot, name) in names.chunks_exact_mut(length).zip(&s.names) {
                let n = name.len().min(length - 1);
                slot[..n].copy_from_slice(&name.as_bytes()[..n]);
            }
            element(out, 1, &names);
            s.values.iter().for_each(|v| matrix(out, "", v));
        }
        Value::Skipped | Value::Unsupported(_) => {
            head(6, 0, &[0, 0]);
            element(out, 9, &[]);
        }
    }
    let size = (out.len() - start - 8) as u32;
    out[start + 4..start + 8].copy_from_slice(&size.to_le_bytes());
}

fn numbers(out: &mut Vec<u8>, array: &Array, values: &[f64]) {
    macro_rules! all {
        ($t:ty) => {
            values
                .iter()
                .flat_map(|&x| (x as $t).to_le_bytes())
                .collect::<Vec<u8>>()
        };
    }
    let (kind, bytes) = match array.class {
        Class::Double => (9, all!(f64)),
        Class::Single => (7, all!(f32)),
        Class::Int8 => (1, all!(i8)),
        Class::Uint8 => (2, all!(u8)),
        Class::Int16 => (3, all!(i16)),
        Class::Uint16 => (4, all!(u16)),
        Class::Int32 => (5, all!(i32)),
        Class::Uint32 => (6, all!(u32)),
        Class::Int64 => (12, all!(i64)),
        Class::Uint64 => (13, all!(u64)),
    };
    element(out, kind, &bytes);
}
