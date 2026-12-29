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
