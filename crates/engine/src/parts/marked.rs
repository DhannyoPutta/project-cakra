//! Words of a text, and places and lines in an image, that somebody or a model marked.

use serde::{Deserialize, Serialize};

use super::figure::{Said, Series, Val};
use super::reading::Reading;
use super::{Setting, Takes};
use crate::run::Failure;

/// One text in pieces, in the order in which one reads them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarkedText {
    pub series: Vec<Series>,
    /// What a series is, such as `kind`. Empty if there is only one.
    pub kind: String,
    pub pieces: Vec<Piece>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub text: String,
    /// Nothing for the words between two marks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<Label>,
}

/// What a mark says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Label {
    pub series: usize,
    pub said: Vec<Said>,
}

/// Images beside each other, or one with marked places.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Images {
    /// The result that has them. The page asks for each by this and by its file.
    pub of: String,
    pub images: Vec<Image>,
    /// The kinds of the marked places.
    pub series: Vec<Series>,
    /// What a series is, such as `kind`. Empty if there is only one.
    pub kind: String,
    pub unit: Unit,
    /// How long something in it is, for lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measure: Option<Measure>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measure {
    /// How much of `unit` one pixel is.
    pub each: f64,
    pub unit: String,
}

/// What the places in an image are counted in, from its upper left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    #[default]
    Pixels,
    /// From 0 to 1, of the whole width and height.
    Shares,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Image {
    /// Its name in the folder. Nothing if the result is the image.
    pub file: Option<String>,
    /// What stands below it.
    pub name: String,
    pub said: Vec<Said>,
    pub places: Vec<Region>,
    /// The longest one first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<Measured>,
}

/// From one point to another one, in pixels, and how long that is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub value: f64,
    #[serde(flatten)]
    pub mark: Label,
}

/// A marked rectangle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    #[serde(flatten)]
    pub mark: Label,
}

impl Image {
    pub fn new(file: Option<String>, name: &str) -> Self {
        Self {
            file,
            name: name.to_owned(),
            said: Vec::new(),
            places: Vec::new(),
            lines: Vec::new(),
        }
    }
}

pub(super) const SCORE: Setting = Setting::free(
    "score",
    Takes::Numbers,
    "the column that says how sure each is, from 0 to 1",
);

/// `0.91` as `91%`. What is no share stays the number that it is.
pub(super) fn sure(reading: &Reading<'_>, score: Option<f64>) -> Result<Option<Said>, Failure> {
    let Some(score) = score else { return Ok(None) };
    Ok(Some(Said {
        name: reading.column("score")?.name.clone(),
        value: match (0.0..=1.0).contains(&score) {
            true => Val::Percent {
                percent: score * 100.0,
            },
            false => Val::Number(score),
        },
    }))
}
