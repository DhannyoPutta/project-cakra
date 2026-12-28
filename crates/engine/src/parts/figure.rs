//! What a part shows, in the numbers of the data and not in pixels. The page draws every figure in
//! the same way, so all of them have the same axes, colours and answers to the pointer.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Figure {
    /// What is measured. Stands below the title.
    pub about: String,
    #[serde(flatten)]
    pub body: Body,
    /// The values that matter most, for the line below.
    pub now: Vec<Said>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Body {
    Chart(Chart),
    /// Why there is nothing to see, although nothing is wrong.
    Nothing {
        why: String,
    },
}

/// Marks between an axis from left to right and one that goes up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chart {
    pub across: Axis,
    pub up: Axis,
    /// Each has its place in the legend.
    pub series: Vec<Series>,
    pub marks: Vec<Mark>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Axis {
    Number {
        /// Where it ends. Nothing stands for as far as the marks go.
        from: Option<f64>,
        to: Option<f64>,
    },
    /// One place for each. Marks count them from 0.
    Words { words: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Series {
    pub name: String,
    pub colour: Colour,
}

/// What a colour is for. The theme says which one it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Colour {
    /// What the chart is about.
    Main,
    Wrong,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Mark {
    Bars {
        series: usize,
        bars: Vec<Bar>,
    },
    /// Each has a column of `across` and a row of `up`, which goes down here.
    Cells {
        cells: Vec<Cell>,
    },
    Rule(Rule),
}

/// From `from` to `to` on the axis from left to right.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bar {
    pub from: f64,
    pub to: f64,
    pub value: f64,
    pub said: Vec<Said>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub across: usize,
    pub up: usize,
    pub tone: Tone,
    /// How strong its colour is, from 0 to 1.
    pub strength: f64,
    /// What stands in it, one below the other.
    pub words: Vec<Val>,
    /// What it is, for the pointer.
    pub name: String,
    pub said: Vec<Said>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Main,
    Wrong,
}

/// A line through the whole chart at one place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    /// On the axis from left to right. Otherwise it is on the one that goes up.
    pub is_upright: bool,
    pub at: f64,
    /// Stands beside it, with the place behind it.
    pub name: String,
}

/// A value with its name, such as `Median 4.1`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Said {
    pub name: String,
    pub value: Val,
}

/// The page writes numbers, because the user can say how.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Val {
    Number(f64),
    Words(String),
    /// So many out of so many, and of which whole that is, such as `of this row`.
    Share {
        count: f64,
        all: f64,
        of: String,
    },
    /// The same without the count.
    Percent {
        percent: f64,
    },
}

impl Said {
    pub fn number(name: &str, value: f64) -> Self {
        Self {
            name: name.to_owned(),
            value: Val::Number(value),
        }
    }

    pub fn share(name: &str, count: u64, all: u64, of: &str) -> Self {
        let value = Val::Share {
            count: count as f64,
            all: all as f64,
            of: of.to_owned(),
        };
        Self {
            name: name.to_owned(),
            value,
        }
    }
}

impl Figure {
    /// Nothing is wrong, but there is nothing to see.
    pub fn nothing(why: impl Into<String>) -> Self {
        Self {
            about: String::new(),
            body: Body::Nothing { why: why.into() },
            now: Vec::new(),
        }
    }
}
