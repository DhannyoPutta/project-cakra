//! Counts what a ready-made part of a card shows.

use serde::{Deserialize, Serialize};

use super::table::tables;
use crate::approval::visible;
use crate::images::{self, Place};
use crate::parts::{self, Figure, Listing, Said, Show};
use crate::run::{Failure, Source};

/// A part with its tables and images, in the order in which it takes them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Showing {
    pub show: Show,
    /// What the user calls each, and where it is.
    pub tables: Vec<(String, Source)>,
    pub images: Vec<(String, Place)>,
}

pub(super) fn count(wanted: &Showing) -> Result<Figure, Failure> {
    let (duckdb, tables) = tables(&wanted.tables)?;
    let images = wanted.images.iter().map(|(called, place)| {
        let names = match place {
            Place::Alone(_) => Ok(None),
            Place::Folder(folder) => images::list(folder).map(Some),
        };
        let trouble = |error| {
            format!(
                "Could not read the images of `{}`: {error}",
                visible(called)
            )
        };
        Ok(Listing {
            called: called.clone(),
            names: names.map_err(|error| Failure::new(trouble(error)))?,
        })
    });
    let images = images.collect::<Result<_, Failure>>()?;
    parts::count(&duckdb, tables, images, &wanted.show)
}

/// What else the row of one point has.
pub(super) fn row(wanted: &Showing, at: (f64, f64)) -> Result<Vec<Said>, Failure> {
    let (duckdb, tables) = tables(&wanted.tables)?;
    parts::row(&duckdb, tables, &wanted.show, at)
}
