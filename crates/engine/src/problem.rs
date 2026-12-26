//! A mistake in the user's project, tied to the place that needs fixing.

use std::fmt;

use crate::similar::did_you_mean;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Problem {
    /// Path relative to the project folder, always with `/`.
    pub file: String,
    pub line: Option<usize>,
    pub message: String,
    /// The name that was probably meant, if this is about a wrong one.
    pub meant: Option<String>,
}

impl Problem {
    pub fn new(file: &str, line: impl Into<Option<usize>>, message: impl Into<String>) -> Self {
        Self {
            file: file.to_owned(),
            line: line.into(),
            message: message.into(),
            meant: None,
        }
    }

    /// Such as "Did you mean `trips`?", which comes after the message.
    pub fn suggestion(&self) -> Option<String> {
        self.meant.as_deref().map(did_you_mean)
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "{}:{line}: {}", self.file, self.message)?,
            None => write!(f, "{}: {}", self.file, self.message)?,
        }
        match self.suggestion() {
            Some(suggestion) => write!(f, " {suggestion}"),
            None => Ok(()),
        }
    }
}

/// The 1-based line that contains the byte at `offset`.
pub fn line_at(text: &str, offset: usize) -> usize {
    let end = offset.min(text.len());
    1 + text.as_bytes()[..end]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
}
