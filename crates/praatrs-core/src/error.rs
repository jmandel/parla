use std::fmt;

/// An error whose message is suitable for showing to the user as is.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The recording is too short or otherwise unsuitable for these settings.
    Analysis(String),
    /// A setting is out of range.
    Setting(String),
    /// A file could not be parsed; `line` is 1-based when known.
    Format {
        message: String,
        line: Option<usize>,
    },
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Analysis(m) | Error::Setting(m) => f.write_str(m),
            Error::Format {
                message,
                line: Some(n),
            } => write!(f, "{message} (line {n})"),
            Error::Format {
                message,
                line: None,
            } => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {}
