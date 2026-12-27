//! CSV with one header for all files, or one JSON array with an object for every file and range.
use serde_json::Value;
use std::io::{self, Write};

#[derive(Clone, Copy, PartialEq)]
pub enum Format {
    Csv,
    Json,
}

/// The values of one row, each with the name of its column.
pub type Row = Vec<(String, Cell)>;

#[derive(Clone)]
pub enum Cell {
    Text(String),
    Number(Option<f64>),
}

pub fn number(name: impl Into<String>, value: impl Into<Option<f64>>) -> (String, Cell) {
    (name.into(), Cell::Number(value.into()))
}

pub fn text(name: impl Into<String>, value: impl Into<String>) -> (String, Cell) {
    (name.into(), Cell::Text(value.into()))
}

/// The output for one file, made while other files may still be busy.
#[derive(Default)]
pub struct Part {
    header: Option<String>,
    /// Lines of CSV, or JSON objects.
    items: Vec<String>,
}

impl Part {
    pub fn json(&mut self, item: &Value) {
        self.items.push(item.to_string());
    }

    /// A command gives every row the same columns.
    pub fn csv(&mut self, row: &Row) {
        self.header.get_or_insert_with(|| {
            let names: Vec<&str> = row.iter().map(|(name, _)| name.as_str()).collect();
            names.join(",")
        });
        let cells: Vec<String> = row.iter().map(|(_, cell)| show(cell)).collect();
        self.items.push(cells.join(","));
    }
}

pub struct Output<W: Write> {
    out: W,
    format: Format,
    items: usize,
}

impl<W: Write> Output<W> {
    pub fn new(out: W, format: Format) -> Self {
        Output {
            out,
            format,
            items: 0,
        }
    }

    pub fn add(&mut self, part: &Part) -> io::Result<()> {
        if let (0, Some(header)) = (self.items, &part.header) {
            writeln!(self.out, "{header}")?;
        }
        for item in &part.items {
            match self.format {
                Format::Csv => writeln!(self.out, "{item}")?,
                Format::Json => {
                    let before = if self.items == 0 { "[\n" } else { ",\n" };
                    write!(self.out, "{before}{item}")?;
                }
            }
            self.items += 1;
        }
        self.out.flush()
    }

    pub fn finish(mut self) -> io::Result<()> {
        if self.format == Format::Json {
            let start = if self.items == 0 { "[" } else { "" };
            writeln!(self.out, "{start}\n]")?;
        }
        self.out.flush()
    }
}

/// Undefined numbers are empty.
fn show(cell: &Cell) -> String {
    match cell {
        Cell::Number(x) => x.map(|x| x.to_string()).unwrap_or_default(),
        Cell::Text(t) if t.contains([',', '"', '\n', '\r']) => {
            format!("\"{}\"", t.replace('"', "\"\""))
        }
        Cell::Text(t) => t.clone(),
    }
}
