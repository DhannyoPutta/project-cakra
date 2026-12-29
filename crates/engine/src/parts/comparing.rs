//! The marks of parts that compare groups or show what a whole is made of.

use serde::{Deserialize, Serialize};

use super::figure::Said;

/// Two values of one row, with a line between them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Move {
    /// Its row.
    pub up: usize,
    pub before: f64,
    pub after: f64,
    pub said: Vec<Said>,
}

/// A bar that begins where the one before it ends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fall {
    /// Says whether it is more, less or a whole.
    pub series: usize,
    pub at: usize,
    pub from: f64,
    pub to: f64,
    pub said: Vec<Said>,
}

/// A part of a ring.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Slice {
    pub series: usize,
    pub value: f64,
    pub said: Vec<Said>,
}

/// A box that is as large as its amount.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tile {
    /// Its name is this word of the axis that goes up.
    pub up: usize,
    pub value: f64,
    /// How much it is of the largest one, from 0 to 1.
    pub strength: f64,
    /// Many small ones together.
    pub is_rest: bool,
    pub said: Vec<Said>,
}

/// Some rows of a table that follow each other.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Band {
    /// The first of them, from 1.
    pub first: u64,
    pub rows: u64,
    /// How many are empty in each column of the axis from left to right.
    pub empty: Vec<u64>,
}

/// The places of one group, such as 1 for the one that is ahead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rank {
    /// Which of the names it has.
    pub up: usize,
    /// Where it is from left to right, and its place there. Where it has none, there is a gap.
    pub points: Vec<(f64, usize)>,
    /// What each point says.
    pub said: Vec<Vec<Said>>,
}
