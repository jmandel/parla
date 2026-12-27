//! MATLAB files of version 5 and 7 (`save -v6`, `save -v7`), written from the published description of the format
//! ("MAT-File Format", The MathWorks). Version 7.3 is HDF5 and is recognised, not read.
mod read;
mod write;

pub use read::{read, Event, Limits, Wanted};
pub use write::{write, write_plain};

/// The classes of numeric arrays, with the numbers that the format gives them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Double = 6,
    Single = 7,
    Int8 = 8,
    Uint8 = 9,
    Int16 = 10,
    Uint16 = 11,
    Int32 = 12,
    Uint32 = 13,
    Int64 = 14,
    Uint64 = 15,
}

/// A MATLAB value. Arrays are in MATLAB's order, first index fastest.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Numeric(Array),
    Text(Text),
    Cell {
        dims: Vec<usize>,
        values: Vec<Value>,
    },
    Struct(Struct),
    /// Something that the caller did not want.
    Skipped,
    /// A class that this reader does not know: sparse arrays, objects, function handles.
    Unsupported(u8),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Array {
    pub class: Class,
    pub logical: bool,
    pub dims: Vec<usize>,
    /// 64-bit integers beyond 2^53 are rounded.
    pub real: Vec<f64>,
    pub imaginary: Option<Vec<f64>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub dims: Vec<usize>,
    /// UTF-16, in MATLAB's order.
    pub units: Vec<u16>,
}

/// A struct or a struct array.
#[derive(Debug, Clone, PartialEq)]
pub struct Struct {
    pub dims: Vec<usize>,
    pub names: Vec<String>,
    /// All fields of the first element, then of the second, and so on.
    pub values: Vec<Value>,
}

impl Value {
    pub fn number(x: f64) -> Value {
        Value::numbers(vec![1, 1], vec![x])
    }

    pub fn logical(x: bool) -> Value {
        Value::Numeric(Array {
            class: Class::Uint8,
            logical: true,
            dims: vec![1, 1],
            real: vec![f64::from(u8::from(x))],
            imaginary: None,
        })
    }

    pub fn numbers(dims: Vec<usize>, real: Vec<f64>) -> Value {
        debug_assert_eq!(dims.iter().product::<usize>(), real.len());
        Value::Numeric(Array {
            class: Class::Double,
            logical: false,
            dims,
            real,
            imaginary: None,
        })
    }

    pub fn row(real: Vec<f64>) -> Value {
        Value::numbers(vec![1, real.len()], real)
    }

    pub fn column(real: Vec<f64>) -> Value {
        Value::numbers(vec![real.len(), 1], real)
    }

    /// `[]`
    pub fn empty() -> Value {
        Value::numbers(vec![0, 0], Vec::new())
    }

    /// A row of characters; `''` is 0 by 0, as in MATLAB.
    pub fn text(s: &str) -> Value {
        let units: Vec<u16> = s.encode_utf16().collect();
        Value::Text(Text {
            dims: vec![usize::from(!units.is_empty()), units.len()],
            units,
        })
    }

    /// A row of cells.
    pub fn cells(values: Vec<Value>) -> Value {
        Value::Cell {
            dims: vec![1, values.len()],
            values,
        }
    }

    pub fn structure(fields: Vec<(String, Value)>) -> Value {
        let (names, values) = fields.into_iter().unzip();
        Value::Struct(Struct {
            dims: vec![1, 1],
            names,
            values,
        })
    }

    /// A field of a struct; of the first element if it is an array.
    pub fn get(&self, name: &str) -> Option<&Value> {
        match self {
            Value::Struct(s) => s.get(0, name),
            _ => None,
        }
    }

    pub fn at(&self, path: &[&str]) -> Option<&Value> {
        path.iter().try_fold(self, |v, name| v.get(name))
    }

    /// The numbers of a numeric or logical array.
    pub fn as_numbers(&self) -> Option<&[f64]> {
        match self {
            Value::Numeric(a) => Some(&a.real),
            _ => None,
        }
    }

    /// The first number.
    pub fn as_number(&self) -> Option<f64> {
        self.as_numbers()?.first().copied()
    }

    /// Text in one row (or column); a cell with one text counts, since `x{1}` and `x(1)` are easily confused.
    pub fn as_text(&self) -> Option<String> {
        match self {
            Value::Text(t) => Some(String::from_utf16_lossy(&t.units)),
            Value::Cell { values, .. } if values.len() == 1 => values[0].as_text(),
            _ => None,
        }
    }

    /// The texts of a cell array of them; what is not text is "". One text is a list of one.
    pub fn as_texts(&self) -> Option<Vec<String>> {
        match self {
            Value::Cell { values, .. } => Some(
                values
                    .iter()
                    .map(|v| v.as_text().unwrap_or_default())
                    .collect(),
            ),
            Value::Text(_) => Some(vec![self.as_text()?]),
            _ => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Value::Numeric(a) => a.real.is_empty(),
            Value::Text(t) => t.units.is_empty(),
            Value::Cell { values, .. } => values.is_empty(),
            Value::Struct(s) => s.dims.contains(&0),
            Value::Skipped | Value::Unsupported(_) => true,
        }
    }

    /// Sets a field of a 1 by 1 struct, adding it at the end if it is new. Does nothing to other values.
    pub fn set(&mut self, name: &str, value: Value) {
        if let Value::Struct(s) = self {
            if let Some(i) = s.names.iter().position(|n| n == name) {
                if let Some(old) = s.values.get_mut(i) {
                    *old = value;
                }
            } else if s.values.len() == s.names.len() {
                s.names.push(name.to_string());
                s.values.push(value);
            }
        }
    }
}

impl Struct {
    pub fn len(&self) -> usize {
        self.values.len().checked_div(self.names.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, element: usize, name: &str) -> Option<&Value> {
        let field = self.names.iter().position(|n| n == name)?;
        let index = element.checked_mul(self.names.len())?.checked_add(field)?;
        self.values.get(index)
    }
}
