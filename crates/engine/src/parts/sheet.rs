//! A table to read, where a cell can also be a bar, a small histogram or a colour.

use serde::{Deserialize, Serialize};

use super::figure::{Axis, Bin, Said, Val};

/// The first column says what each row is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    /// One for each column, also for the first one. Without any, there is no line for them.
    pub heads: Vec<Head>,
    pub rows: Vec<SheetRow>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Head {
    pub name: String,
    /// Stands on the right.
    pub is_number: bool,
    /// All of the others together.
    #[serde(default)]
    pub is_all: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetRow {
    pub name: String,
    pub kind: RowKind,
    /// One for each column after the first one.
    pub cells: Vec<SheetCell>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowKind {
    #[default]
    Plain,
    /// All of the others together.
    All,
    /// These three have a colour. A cell of the row says the same in words.
    Changed,
    Gone,
    New,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetCell {
    #[serde(flatten)]
    pub shows: Shows,
    /// What the pointer says, if that is more than what stands there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub said: Vec<Said>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Shows {
    Value {
        value: Val,
        weight: Weight,
    },
    /// There is a row, but no value in it.
    Empty,
    /// There is nothing that could have a value.
    None,
    /// From one part of the width to another one, both from 0 to 1.
    Bar {
        from: f64,
        to: f64,
    },
    /// A small histogram.
    Bins {
        across: Axis,
        bins: Vec<Bin>,
    },
    /// Lighter for more.
    Amount {
        value: f64,
        /// From 0 to 1.
        strength: f64,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weight {
    #[default]
    Plain,
    Strong,
    Soft,
}

impl Head {
    pub fn words(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    pub fn number(name: impl Into<String>) -> Self {
        Self {
            is_number: true,
            ..Self::words(name)
        }
    }
}

impl SheetRow {
    pub fn new(name: impl Into<String>, cells: Vec<SheetCell>) -> Self {
        Self {
            name: name.into(),
            kind: RowKind::Plain,
            cells,
        }
    }
}

impl SheetCell {
    pub fn value(value: Val) -> Self {
        Self::weighted(value, Weight::Plain)
    }

    pub fn weighted(value: Val, weight: Weight) -> Self {
        Self::from(Shows::Value { value, weight })
    }

    pub fn or_empty(value: Option<Val>) -> Self {
        value.map_or_else(|| Self::from(Shows::Empty), Self::value)
    }

    pub fn saying(self, said: Vec<Said>) -> Self {
        Self { said, ..self }
    }
}

impl From<Shows> for SheetCell {
    fn from(shows: Shows) -> Self {
        Self {
            shows,
            said: Vec::new(),
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::parts::{Body, Figure};

    pub fn sheet(figure: &Figure) -> &Sheet {
        match &figure.body {
            Body::Table(sheet) => sheet,
            other => panic!("{other:?}"),
        }
    }

    pub fn names(sheet: &Sheet) -> Vec<&str> {
        sheet.rows.iter().map(|row| &row.name[..]).collect()
    }

    pub fn heads(sheet: &Sheet) -> Vec<&str> {
        sheet.heads.iter().map(|head| &head.name[..]).collect()
    }

    /// The number in a cell, or nothing if it is empty.
    pub fn number(cell: &SheetCell) -> Option<f64> {
        match &cell.shows {
            Shows::Value {
                value: Val::Number(number) | Val::Rows { rows: number },
                ..
            }
            | Shows::Amount { value: number, .. } => Some(*number),
            Shows::Empty | Shows::None => None,
            other => panic!("{other:?}"),
        }
    }
}
