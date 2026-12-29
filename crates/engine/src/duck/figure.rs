//! Counts what a ready-made part of a card shows.

use serde::{Deserialize, Serialize};

use super::table::tables;
use crate::parts::{self, Figure, Said, Show};
use crate::run::{Failure, Source};

/// A part with its tables, in the order in which it takes them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Showing {
    pub show: Show,
    /// What the user calls each, and where it is.
    pub tables: Vec<(String, Source)>,
}

pub(super) fn count(wanted: &Showing) -> Result<Figure, Failure> {
    let (duckdb, tables) = tables(&wanted.tables)?;
    parts::count(&duckdb, tables, &wanted.show)
}

/// What else the row of one point has.
pub(super) fn row(wanted: &Showing, at: (f64, f64)) -> Result<Vec<Said>, Failure> {
    let (duckdb, tables) = tables(&wanted.tables)?;
    parts::row(&duckdb, tables, &wanted.show, at)
}
