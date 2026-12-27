//! Annotations and Praat's TextGrid files: `abcio.cpp`, `MelderReadText.cpp`, `TextGrid_files.cpp`,
//! `TextGrid.cpp` (Paul Boersma, David Weenink).
use crate::{Error, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Interval {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub time: f64,
    pub text: String,
}

/// Intervals always cover the whole time range without gaps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AnnotationTier {
    Intervals {
        name: String,
        intervals: Vec<Interval>,
    },
    Points {
        name: String,
        points: Vec<Point>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextGrid {
    pub xmin: f64,
    pub xmax: f64,
    pub tiers: Vec<AnnotationTier>,
}

/// Praat's text formats (long, short and chronological) in UTF-8 or UTF-16 with either byte order;
/// other bytes are taken as Windows Latin-1.
///
/// Gaps in an interval tier are filled with empty intervals, also at the ends.
pub fn parse(bytes: &[u8]) -> Result<TextGrid> {
    let text = praat_text(bytes, "TextGrid")?;
    let mut reader = Reader::new(&text);
    let grid = if text.trim_start().starts_with(CHRONOLOGICAL) {
        chronological(&mut reader)?
    } else {
        long_or_short(&mut reader)?
    };
    tidy(grid)
}

const CHRONOLOGICAL: &str = "\"Praat chronological TextGrid text file\"";

fn error(message: impl Into<String>) -> Error {
    Error::Format {
        message: message.into(),
        line: None,
    }
}

/// The text of a file that Praat wrote; `class` is what it should hold.
pub(crate) fn praat_text(bytes: &[u8], class: &str) -> Result<String> {
    if bytes.starts_with(b"ooBinaryFile") {
        return Err(error(format!(
            "This is a binary Praat file. In Praat, save the {class} as a text file."
        )));
    }
    Ok(to_text(bytes))
}

fn to_text(bytes: &[u8]) -> String {
    let utf16 = |bytes: &[u8], unit: fn([u8; 2]) -> u16| {
        let units = bytes.as_chunks::<2>().0.iter().map(|&b| unit(b));
        char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    };
    let text: String = match bytes {
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0, _, ..] => utf16(bytes, u16::from_be_bytes),
        [_, 0, ..] => utf16(bytes, u16::from_le_bytes),
        _ => {
            let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
            match std::str::from_utf8(bytes) {
                Ok(text) => text.to_owned(),
                Err(_) => bytes.iter().map(|&b| latin1(b)).collect(),
            }
        }
    };
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Windows code page 1252, which has letters where ISO Latin-1 has control characters.
fn latin1(byte: u8) -> char {
    const HIGH: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8D}Ž\u{8F}\u{90}‘’“”•–—˜™š›œ\u{9D}žŸ";
    match byte {
        0x80..=0x9F => HIGH.chars().nth(byte as usize - 0x80).unwrap_or('\u{FFFD}'),
        _ => byte as char,
    }
}

/// Praat's free-form text: only numbers, quoted strings and <flags> count. Every other word is a
/// comment, as is the rest of a line after an exclamation mark.
pub(crate) struct Reader<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    line: usize,
}

pub(crate) enum Token {
    Number(String),
    Text(String),
    Flag(String),
}

impl Token {
    fn describe(&self) -> String {
        match self {
            Token::Number(n) => format!("the number {n}"),
            Token::Text(t) => format!("the text \"{}\"", shorten(t)),
            Token::Flag(f) => format!("<{f}>"),
        }
    }
}

fn shorten(text: &str) -> String {
    let mut chars = text.chars();
    let mut short: String = chars.by_ref().take(40).collect();
    if chars.next().is_some() {
        short.push('…');
    }
    short
}

impl<'a> Reader<'a> {
    pub fn new(text: &'a str) -> Self {
        // A null character ends a text in Praat.
        let end = text.find('\0').unwrap_or(text.len());
        Reader {
            chars: text[..end].chars().peekable(),
            line: 1,
        }
    }

    pub fn fail<T>(&self, message: impl Into<String>) -> Result<T> {
        Err(Error::Format {
            message: message.into(),
            line: Some(self.line),
        })
    }

    /// The start of a file that should hold an object of this class; its version may follow the name.
    pub fn header(&mut self, class: &str) -> Result<()> {
        let other = || error(format!("This is not a {class} file."));
        let kind = self.text("the file type").map_err(|_| other())?;
        // Old versions of Praat wrote "ooTextFile short".
        if !kind.contains("ooTextFile") {
            return Err(other());
        }
        let found = self.text("the object class")?;
        if found.split(' ').next() != Some(class) {
            return Err(error(format!(
                "This Praat file holds a {}, not a {class}.",
                shorten(&found)
            )));
        }
        Ok(())
    }

    fn next_char(&mut self) -> Option<char> {
        let c = self.chars.next();
        if c == Some('\n') {
            self.line += 1;
        }
        c
    }

    /// The rest of the current word; leaves the white space after it.
    fn word(&mut self, first: char) -> String {
        let mut word = String::from(first);
        while let Some(c) = self.chars.next_if(|c| !c.is_whitespace()) {
            word.push(c);
        }
        word
    }

    /// `None` at the end of the file.
    fn token(&mut self) -> Result<Option<Token>> {
        while let Some(c) = self.next_char() {
            match c {
                '!' => while self.next_char().is_some_and(|c| c != '\n') {},
                '"' => return self.quoted().map(|t| Some(Token::Text(t))),
                '<' => return self.flag().map(|f| Some(Token::Flag(f))),
                '+' | '-' | '0'..='9' => return Ok(Some(Token::Number(self.word(c)))),
                c if c.is_whitespace() => {}
                c => {
                    self.word(c);
                }
            }
        }
        Ok(None)
    }

    fn quoted(&mut self) -> Result<String> {
        let mut text = String::new();
        loop {
            match self.next_char() {
                None => return self.fail("The file ends inside a quoted text"),
                Some('"') => match self.chars.peek() {
                    Some('"') => {
                        self.chars.next();
                        text.push('"');
                    }
                    Some(&c) if !c.is_whitespace() => {
                        return self.fail(format!(
                            "There is a \"{c}\" directly after a closing quote. A quote inside a text must be doubled"
                        ))
                    }
                    _ => return Ok(text),
                },
                Some(c) => text.push(c),
            }
        }
    }

    fn flag(&mut self) -> Result<String> {
        let mut flag = String::new();
        loop {
            match self.next_char() {
                Some('>') => return Ok(flag),
                Some(c) if (c == ' ' || !c.is_whitespace()) && flag.len() < 40 => flag.push(c),
                _ => return self.fail("There is a \"<\" without a matching \">\""),
            }
        }
    }

    fn expect(&mut self, what: &str) -> Result<Token> {
        match self.token()? {
            Some(token) => Ok(token),
            None => self.fail(format!("The file ends where {what} should follow")),
        }
    }

    fn unexpected<T>(&self, what: &str, found: &Token) -> Result<T> {
        self.fail(format!("Expected {what} but found {}", found.describe()))
    }

    fn text(&mut self, what: &str) -> Result<String> {
        match self.expect(what)? {
            Token::Text(text) => Ok(text),
            other => self.unexpected(what, &other),
        }
    }

    pub fn real(&mut self, what: &str) -> Result<f64> {
        let token = self.expect(what)?;
        let value = match &token {
            Token::Number(n) => match n.split_once('/') {
                Some((a, b)) => a
                    .parse()
                    .ok()
                    .zip(b.parse().ok())
                    .map(|(a, b): (f64, f64)| a / b),
                None => n.parse().ok(),
            },
            _ => None,
        };
        match value {
            Some(x) if x.is_finite() => Ok(x),
            _ => self.unexpected(what, &token),
        }
    }

    pub fn count(&mut self, what: &str) -> Result<usize> {
        let token = self.expect(what)?;
        match &token {
            Token::Number(n) => n.parse().or_else(|_| self.unexpected(what, &token)),
            _ => self.unexpected(what, &token),
        }
    }
}

fn long_or_short(r: &mut Reader) -> Result<TextGrid> {
    r.header("TextGrid")?;
    let mut grid = TextGrid {
        xmin: r.real("the start time")?,
        xmax: r.real("the end time")?,
        tiers: Vec::new(),
    };
    match r.expect("<exists>")? {
        Token::Flag(f) if f == "exists" => {}
        Token::Flag(f) if f == "absent" => return Ok(grid),
        other => return r.unexpected("<exists>", &other),
    }
    // Counts come from the file, so they never reserve memory: a wrong one runs into the end of the file.
    for _ in 0..r.count("the number of tiers")? {
        let mut tier = tier_header(r)?;
        match &mut tier {
            AnnotationTier::Intervals { intervals, .. } => {
                for _ in 0..r.count("the number of intervals")? {
                    intervals.push(interval(r)?);
                }
            }
            AnnotationTier::Points { points, .. } => {
                for _ in 0..r.count("the number of points")? {
                    points.push(point(r)?);
                }
            }
        }
        grid.tiers.push(tier);
    }
    Ok(grid)
}

/// Every interval and point carries the number of its tier; they are in order of time.
fn chronological(r: &mut Reader) -> Result<TextGrid> {
    r.text("the file type")?;
    let mut grid = TextGrid {
        xmin: r.real("the start time")?,
        xmax: r.real("the end time")?,
        tiers: Vec::new(),
    };
    for _ in 0..r.count("the number of tiers")? {
        grid.tiers.push(tier_header(r)?);
    }
    while let Some(token) = r.token()? {
        let number = match &token {
            Token::Number(n) => n.parse::<usize>().ok(),
            _ => None,
        };
        match number.and_then(|n| grid.tiers.get_mut(n.checked_sub(1)?)) {
            Some(AnnotationTier::Intervals { intervals, .. }) => intervals.push(interval(r)?),
            Some(AnnotationTier::Points { points, .. }) => points.push(point(r)?),
            None => return r.unexpected("the number of a tier", &token),
        }
    }
    Ok(grid)
}

/// The class, name and time range of a tier, without contents.
fn tier_header(r: &mut Reader) -> Result<AnnotationTier> {
    let class = r.text("the class of a tier")?;
    let name = r.text("the name of a tier")?;
    // Tiers have the same time range as the TextGrid.
    r.real("the start time of a tier")?;
    r.real("the end time of a tier")?;
    match class.as_str() {
        "IntervalTier" => Ok(AnnotationTier::Intervals {
            name,
            intervals: Vec::new(),
        }),
        "TextTier" => Ok(AnnotationTier::Points {
            name,
            points: Vec::new(),
        }),
        _ => r.fail(format!(
            "A tier has the unknown class \"{}\"",
            shorten(&class)
        )),
    }
}

fn interval(r: &mut Reader) -> Result<Interval> {
    Ok(Interval {
        start: r.real("the start time of an interval")?,
        end: r.real("the end time of an interval")?,
        text: r.text("the text of an interval")?,
    })
}

fn point(r: &mut Reader) -> Result<Point> {
    Ok(Point {
        time: r.real("the time of a point")?,
        text: r.text("the text of a point")?,
    })
}

/// Rounding in other programs can leave neighbouring intervals this far apart, in seconds.
const ROUNDING: f64 = 1e-9;

/// Sorts everything in time and makes interval tiers cover the whole range.
/// Praat's `v_repair` fills gaps between intervals; the ends are filled here as well.
fn tidy(mut grid: TextGrid) -> Result<TextGrid> {
    for tier in &mut grid.tiers {
        match tier {
            AnnotationTier::Intervals { intervals, .. } => {
                intervals.sort_by(|a, b| a.start.total_cmp(&b.start));
                for i in intervals {
                    grid.xmin = grid.xmin.min(i.start);
                    grid.xmax = grid.xmax.max(i.end);
                }
            }
            AnnotationTier::Points { points, .. } => {
                points.sort_by(|a, b| a.time.total_cmp(&b.time));
                for p in points {
                    grid.xmin = grid.xmin.min(p.time);
                    grid.xmax = grid.xmax.max(p.time);
                }
            }
        }
    }
    if grid.xmin >= grid.xmax {
        return Err(error("The TextGrid has no duration."));
    }
    for tier in &mut grid.tiers {
        if let AnnotationTier::Intervals { name, intervals } = tier {
            *intervals = without_gaps(name, std::mem::take(intervals), grid.xmin, grid.xmax)?;
        }
    }
    Ok(grid)
}

fn without_gaps(name: &str, intervals: Vec<Interval>, from: f64, to: f64) -> Result<Vec<Interval>> {
    let mut out: Vec<Interval> = Vec::new();
    let mut now = from;
    for mut i in intervals {
        if i.end < i.start {
            return Err(error(format!(
                "In tier \"{}\", an interval ends before it starts (at {} s).",
                shorten(name),
                number(i.start)
            )));
        }
        if i.start < now - ROUNDING {
            return Err(error(format!(
                "In tier \"{}\", two intervals overlap (at {} s).",
                shorten(name),
                number(i.start)
            )));
        }
        if i.start > now + ROUNDING {
            out.push(empty(now, i.start));
        } else {
            i.start = now;
            i.end = i.end.max(now);
        }
        now = i.end;
        out.push(i);
    }
    match out.last_mut() {
        Some(last) if to - now <= ROUNDING => last.end = to,
        _ => out.push(empty(now, to)),
    }
    Ok(out)
}

fn empty(start: f64, end: f64) -> Interval {
    Interval {
        start,
        end,
        text: String::new(),
    }
}

/// Long text format, UTF-8.
pub fn write(grid: &TextGrid) -> String {
    let mut out = String::from("File type = \"ooTextFile\"\nObject class = \"TextGrid\"\n\n");
    let mut line = |indent: usize, text: String| {
        out.push_str(&" ".repeat(indent));
        out.push_str(&text);
        out.push('\n');
    };
    let quote = |text: &str| format!("\"{}\"", text.replace('"', "\"\""));
    let (xmin, xmax) = (number(grid.xmin), number(grid.xmax));
    line(0, format!("xmin = {xmin} "));
    line(0, format!("xmax = {xmax} "));
    line(0, "tiers? <exists> ".into());
    line(0, format!("size = {} ", grid.tiers.len()));
    let none = if grid.tiers.is_empty() { "(empty)" } else { "" };
    line(0, format!("item []: {none}"));
    for (i, tier) in grid.tiers.iter().enumerate() {
        let (class, name) = match tier {
            AnnotationTier::Intervals { name, .. } => ("IntervalTier", name),
            AnnotationTier::Points { name, .. } => ("TextTier", name),
        };
        line(4, format!("item [{}]:", i + 1));
        line(8, format!("class = \"{class}\" "));
        line(8, format!("name = {} ", quote(name)));
        line(8, format!("xmin = {xmin} "));
        line(8, format!("xmax = {xmax} "));
        match tier {
            AnnotationTier::Intervals { intervals, .. } => {
                line(8, format!("intervals: size = {} ", intervals.len()));
                for (k, interval) in intervals.iter().enumerate() {
                    line(8, format!("intervals [{}]:", k + 1));
                    line(12, format!("xmin = {} ", number(interval.start)));
                    line(12, format!("xmax = {} ", number(interval.end)));
                    line(12, format!("text = {} ", quote(&interval.text)));
                }
            }
            AnnotationTier::Points { points, .. } => {
                line(8, format!("points: size = {} ", points.len()));
                for (k, point) in points.iter().enumerate() {
                    line(8, format!("points [{}]:", k + 1));
                    line(12, format!("number = {} ", number(point.time)));
                    line(12, format!("mark = {} ", quote(&point.text)));
                }
            }
        }
    }
    out
}

/// As Praat's `Melder_double`: C's `%.15g`, or 16 or 17 digits if needed to read back the same number.
pub(crate) fn number(x: f64) -> String {
    (15..17)
        .map(|digits| general(x, digits))
        .find(|s| s.parse() == Ok(x))
        .unwrap_or_else(|| general(x, 17))
}

/// C's `%.*g`.
fn general(x: f64, digits: usize) -> String {
    let scientific = format!("{:.*e}", digits - 1, x);
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let trim = |s: &str| match s.contains('.') {
        true => s.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => s.to_owned(),
    };
    if exponent < -4 || exponent >= digits as i32 {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{}e{sign}{:02}", trim(mantissa), exponent.abs())
    } else {
        trim(&format!(
            "{:.*}",
            (digits as i32 - 1 - exponent) as usize,
            x
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_look_like_c() {
        for (x, s) in [
            (0.0, "0"),
            (1.0 / 3.0, "0.3333333333333333"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1234567.0, "1234567"),
            (0.0001, "0.0001"),
            (0.00001, "1e-05"),
            (-2.5e-7, "-2.5e-07"),
            (1e15, "1e+15"),
            (1.5e300, "1.5e+300"),
        ] {
            assert_eq!(number(x), s);
        }
    }

    #[test]
    fn gaps_are_filled_and_overlaps_refused() {
        let grid = |body: &str| {
            parse(
                format!(
                    "\"ooTextFile\" \"TextGrid\" 0 4 <exists> 1 \"IntervalTier\" \"t\" 0 4 {body}"
                )
                .as_bytes(),
            )
        };
        let Ok(TextGrid { tiers, .. }) = grid("2 1 2 \"a\" 3 4 \"b\"") else {
            panic!()
        };
        let AnnotationTier::Intervals { intervals, .. } = &tiers[0] else {
            panic!()
        };
        let all: Vec<_> = intervals
            .iter()
            .map(|i| (i.start, i.end, &i.text[..]))
            .collect();
        assert_eq!(
            all,
            [
                (0.0, 1.0, ""),
                (1.0, 2.0, "a"),
                (2.0, 3.0, ""),
                (3.0, 4.0, "b")
            ]
        );
        let overlap = grid("2 1 3 \"a\" 2 4 \"b\"").unwrap_err().to_string();
        assert!(overlap.contains("overlap"), "{overlap}");
        assert!(grid("1 3 2 \"a\"").is_err());
        assert!(grid("4000000000 1 2 \"a\"").is_err());
    }
}
