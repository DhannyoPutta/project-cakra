//! The mark of parts that say how sure an estimate is.

use serde::{Deserialize, Serialize};

use super::figure::Said;

/// A number, and from where to where the true one could be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Estimate {
    /// Its row.
    pub up: usize,
    pub value: f64,
    pub from: f64,
    pub to: f64,
    /// It is made of all the others.
    pub is_overall: bool,
    pub said: Vec<Said>,
}
