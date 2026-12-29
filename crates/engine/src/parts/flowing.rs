//! The marks of a part that shows where things go.

use serde::{Deserialize, Serialize};

use super::figure::{Colour, Said};

/// Somewhere that things come from or go to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// Its name is this word of the axis that goes up.
    pub up: usize,
    /// How many steps it is from the beginning.
    pub stage: usize,
    pub value: f64,
    pub colour: Colour,
    pub said: Vec<Said>,
}

/// What goes from one place to another one. Both are words of the axis that goes up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stream {
    pub from: usize,
    pub to: usize,
    pub value: f64,
    pub said: Vec<Said>,
}
