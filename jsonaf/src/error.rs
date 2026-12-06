use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
    pub offset: usize,
}

impl Pos {
    pub(crate) fn of(src: &str, offset: usize) -> Self {
        let before = &src.as_bytes()[..offset];
        let start = before
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1);
        Self {
            line: before.split(|&b| b == b'\n').count(),
            col: 1 + src[start..offset].chars().count(),
            offset,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    Unexpected(char),
    End,
    Trailing,
    Number,
    Escape,
    Surrogate,
    Control,
    Expected(&'static str),
    Missing(&'static str),
    Unknown(String),
    Duplicate(&'static str),
    Range,
    Decimals,
    NonFinite,
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reason::Unexpected(c) => write!(f, "unexpected {c:?}"),
            Reason::End => f.write_str("unexpected end of input"),
            Reason::Trailing => f.write_str("data after the value"),
            Reason::Number => f.write_str("malformed number"),
            Reason::Escape => f.write_str("malformed escape"),
            Reason::Surrogate => f.write_str("unpaired surrogate"),
            Reason::Control => f.write_str("control character in string"),
            Reason::Expected(what) => write!(f, "expected {what}"),
            Reason::Missing(field) => write!(f, "missing field {field:?}"),
            Reason::Unknown(name) => write!(f, "unknown field or tag {name:?}"),
            Reason::Duplicate(field) => write!(f, "duplicate field {field:?}"),
            Reason::Range => f.write_str("number out of range"),
            Reason::Decimals => f.write_str("more decimals than the type holds"),
            Reason::NonFinite => f.write_str("non-finite float"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Inner {
    pos: Option<Pos>,
    path: String,
    reason: Reason,
}

// Boxed so Result<Token, Error> stays small on the hot path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(Box<Inner>);

impl Error {
    pub(crate) fn new(pos: Option<Pos>, reason: Reason) -> Self {
        Self(Box::new(Inner {
            pos,
            path: String::new(),
            reason,
        }))
    }

    pub(crate) fn print(reason: Reason) -> Self {
        Self::new(None, reason)
    }

    pub fn pos(&self) -> Option<Pos> {
        self.0.pos
    }

    pub fn path(&self) -> &str {
        &self.0.path
    }

    pub fn reason(&self) -> &Reason {
        &self.0.reason
    }

    fn prepend(mut self, seg: &str) -> Self {
        let path = &mut self.0.path;
        if !path.is_empty() && !path.starts_with('[') {
            path.insert(0, '.');
        }
        path.insert_str(0, seg);
        self
    }

    #[must_use]
    pub fn within_field(self, name: &str) -> Self {
        self.prepend(name)
    }

    #[must_use]
    pub fn within_index(self, i: usize) -> Self {
        self.prepend(&format!("[{i}]"))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(p) = self.0.pos {
            write!(f, "{}:{}: ", p.line, p.col)?;
        }
        if !self.0.path.is_empty() {
            write!(f, "{}: ", self.0.path)?;
        }
        write!(f, "{}", self.0.reason)
    }
}

impl std::error::Error for Error {}
