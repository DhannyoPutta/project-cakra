//! The marks of parts that show what a model or a calculation found: groups that fit or not, reasons
//! for a guess, pitches and hills.

use serde::{Deserialize, Serialize};

use super::figure::Said;

/// How well the rows of one group fit it, from -1 to 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fit {
    /// Has the name of the group.
    pub series: usize,
    pub rows: u64,
    pub average: f64,
    /// The best one first. Of many, some that are evenly apart, always with the first and the last.
    pub values: Vec<f64>,
    /// What each row says besides its own number.
    pub said: Vec<Said>,
}

/// Points of one thing that a model looks at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Swarm {
    /// Its row.
    pub up: usize,
    pub points: Vec<Reason>,
}

/// How much one value added to a guess.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reason {
    pub adds: f64,
    pub value: Option<f64>,
    /// From 0 for a low value to 1 for a high one. Without a value there is none.
    pub strength: Option<f64>,
}

/// Colours on a grid without room between the cells.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    /// Where the first column begins, and how wide each one is.
    pub from: f64,
    pub wide: f64,
    pub columns: usize,
    /// Where the lowest row begins, and how high each one is.
    pub low: f64,
    pub high: f64,
    pub rows: usize,
    /// How many decibels quieter than the loudest each cell is, column by column from the lowest
    /// row on.
    pub quieter: Vec<u8>,
    /// What is as quiet as this or even quieter has the darkest colour.
    pub quietest: u8,
    /// What the rows are, such as `hertz`.
    pub unit: String,
}

/// All that is higher than a line on a map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hill {
    pub level: f64,
    /// The edges of the ground that is higher. One inside another is a hole in it.
    pub edges: Vec<Vec<(f64, f64)>>,
    /// The line itself, which does not go along the edges of the map.
    pub lines: Vec<Vec<(f64, f64)>>,
}
