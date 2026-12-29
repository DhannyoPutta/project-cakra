//! The library of ready-made parts for a card, such as a histogram:
//!
//! ```toml
//! show = { part = "histogram", from = "visits", of = "minutes" }
//! ```
//!
//! [`ALL`] is the only list of them. The reader of the files, the form on the board, the list
//! for people and agents, and the counting all go by it. A part names columns and has settings,
//! and all of these are only data. DuckDB counts, and what comes out is a [`Figure`], which the
//! page draws without knowing which part it is.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::approval::visible;
use crate::command::Type;
use crate::duck::table::Table;
use crate::run::Failure;
use crate::similar::{did_you_mean, similar};

mod area;
mod bars;
mod before_after;
mod box_plot;
mod bubbles;
mod calendar;
mod calibration;
mod candlestick;
mod column_profile;
mod compare_models;
mod compare_tables;
mod comparing;
mod confusion_matrix;
mod correlations;
mod crossed;
mod cumulative_share;
mod curves;
mod density;
mod every_point;
mod facts;
mod figure;
mod funnel;
mod heatmap;
mod hexbin;
mod histogram;
mod importance;
mod learning_curve;
mod line;
pub mod look;
mod missing;
mod numbers;
mod ordered;
mod pair_plot;
mod points;
mod precision_recall;
mod predicted;
mod ranking;
mod reading;
mod ridges;
mod roc_curve;
mod rows;
mod scores;
mod shares;
mod sheet;
mod small_multiples;
#[cfg(test)]
mod testing;
mod timeline;
mod tuning;
mod violin;
mod waterfall;

pub use comparing::*;
pub use figure::*;
pub(crate) use reading::Reading;
pub use sheet::*;

/// Every part, in the order in which people see them.
pub const ALL: &[Part] = &[
    numbers::WITH_CHANGE,
    numbers::WITH_LINE,
    numbers::PROGRESS,
    bars::PART,
    ranking::PART,
    ranking::DOTS,
    before_after::PART,
    waterfall::PART,
    shares::DONUT,
    shares::TREEMAP,
    funnel::PART,
    facts::PART,
    ranking::BAR_TABLE,
    crossed::COLOURED,
    crossed::PIVOT,
    column_profile::PART,
    missing::PART,
    compare_tables::PART,
    line::PART,
    area::PART,
    small_multiples::PART,
    calendar::PART,
    timeline::PART,
    candlestick::PART,
    histogram::PART,
    density::PART,
    box_plot::PART,
    violin::PART,
    every_point::PART,
    ridges::PART,
    cumulative_share::PART,
    points::PART,
    bubbles::PART,
    hexbin::PART,
    heatmap::PART,
    correlations::PART,
    pair_plot::PART,
    confusion_matrix::PART,
    roc_curve::PART,
    precision_recall::PART,
    calibration::PART,
    learning_curve::PART,
    importance::PART,
    predicted::REAL,
    predicted::RESIDUALS,
    compare_models::PART,
    tuning::PART,
];

/// The one that messages take as an example.
pub(crate) const HISTOGRAM: &Part = &histogram::PART;

/// A ready-made part.
#[derive(Debug, Serialize)]
pub struct Part {
    /// What stands in the file.
    pub name: &'static str,
    /// What people call it.
    pub title: &'static str,
    pub group: Group,
    /// What it shows and when to take it, in one or two sentences.
    pub about: &'static str,
    pub settings: &'static [Setting],
    /// How it is written in a file.
    pub example: &'static str,
    /// What of its look can be changed, from [`look::ALL`].
    pub looks: &'static [&'static [&'static str]],
    /// What is wrong with settings that do not fit to each other.
    #[serde(skip)]
    clash: fn(&Show) -> Option<&'static str>,
    #[serde(skip)]
    count: fn(&Reading<'_>) -> Result<Figure, Failure>,
}

/// For a part whose settings always fit to each other.
const NO_CLASH: fn(&Show) -> Option<&'static str> = |_| None;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Number,
    Compare,
    Table,
    Time,
    Spread,
    Relation,
    Model,
}

/// Something that a part takes.
#[derive(Debug, Serialize)]
pub struct Setting {
    pub name: &'static str,
    pub about: &'static str,
    pub takes: Takes,
    /// Without it, there is nothing to show.
    pub is_needed: bool,
}

impl Setting {
    const fn needed(name: &'static str, takes: Takes, about: &'static str) -> Self {
        Self {
            name,
            about,
            takes,
            is_needed: true,
        }
    }

    const fn free(name: &'static str, takes: Takes, about: &'static str) -> Self {
        Self {
            name,
            about,
            takes,
            is_needed: false,
        }
    }
}

const FROM: Setting = Setting::needed("from", Takes::Table, "the result with the rows");

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Takes {
    /// A result that is a table.
    Table,
    /// A column with numbers.
    Numbers,
    /// A column with anything.
    Column,
    /// A whole number between these two.
    Whole {
        from: u64,
        to: u64,
    },
    Number,
    /// `true` or `false`, which is what counts if nobody says anything.
    Yes,
    /// Any words.
    Text,
    /// One of these words. The first one counts if nobody says anything, unless the setting says
    /// otherwise.
    OneOf {
        words: &'static [&'static str],
    },
}

/// What somebody gave for a setting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Given {
    Yes(bool),
    Number(f64),
    Text(String),
}

/// A part on a card, with its settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Show {
    pub part: String,
    #[serde(default)]
    pub settings: BTreeMap<String, Given>,
    /// Where it is in the file.
    #[serde(default)]
    pub line: usize,
}

pub fn find(name: &str) -> Option<&'static Part> {
    ALL.iter().find(|part| part.name == name)
}

/// What to say about a name that no part has.
pub fn unknown(name: &str) -> String {
    let meant = similar(name, ALL.iter().map(|part| part.name));
    let help = meant.map_or_else(
        || "`cakrawala parts` lists all of them".to_owned(),
        did_you_mean,
    );
    format!("there is no part `{}`. {help}", visible(name))
}

impl Part {
    /// What it shows, for a list of all.
    #[must_use]
    pub fn in_short(&self) -> &'static str {
        let mut sentences = self.about.split_inclusive(". ");
        sentences.next().unwrap_or(self.about).trim_end()
    }

    pub fn takes_look(&self, name: &str) -> bool {
        self.looks.iter().any(|some| some.contains(&name))
    }

    pub fn setting(&self, name: &str) -> Option<&'static Setting> {
        self.settings.iter().find(|setting| setting.name == name)
    }
}

impl Group {
    /// What people call it.
    pub fn title(self) -> &'static str {
        match self {
            Self::Number => "One number",
            Self::Compare => "Compare",
            Self::Table => "Tables",
            Self::Time => "Over time",
            Self::Spread => "How numbers spread",
            Self::Relation => "How two things go together",
            Self::Model => "Judge a model",
        }
    }
}

impl Takes {
    /// What to write, in a few words.
    pub fn describe(self) -> String {
        match self {
            Self::Table => "a result that is a table".to_owned(),
            Self::Numbers => "a column with numbers".to_owned(),
            Self::Column => "a column".to_owned(),
            Self::Whole { from, to } => format!("a whole number from {from} to {to}"),
            Self::Number => "a number".to_owned(),
            Self::Yes => "`true` or `false`".to_owned(),
            Self::Text => "text".to_owned(),
            Self::OneOf { words } => either(words),
        }
    }

    /// Whether a result with this type fits, and nothing if it takes no result.
    pub fn fits(self, kind: &Type) -> Option<bool> {
        matches!(self, Self::Table).then(|| kind.is_table())
    }

    /// What is wrong with a value, as the end of a sentence that begins with its name. Nothing
    /// was given if it is of a kind that no setting takes.
    pub fn refuse(self, given: Option<&Given>) -> Result<(), String> {
        let is_text = matches!(given, Some(Given::Text(text)) if !text.trim().is_empty());
        match self {
            Self::Table if is_text => Ok(()),
            Self::Table => Err("must be the name of a result, in quotes".to_owned()),
            Self::Numbers | Self::Column if is_text => Ok(()),
            Self::Numbers | Self::Column => {
                Err("must be the name of a column, in quotes".to_owned())
            }
            Self::Whole { from, to } => match given {
                Some(Given::Number(number))
                    if number.fract() == 0.0 && (from as f64..=to as f64).contains(number) =>
                {
                    Ok(())
                }
                _ => Err(format!("must be a whole number from {from} to {to}")),
            },
            Self::Number => match given {
                Some(Given::Number(number)) if number.is_finite() => Ok(()),
                _ => Err("must be a number".to_owned()),
            },
            Self::Yes => match given {
                Some(Given::Yes(_)) => Ok(()),
                _ => Err("must be `true` or `false`".to_owned()),
            },
            Self::Text if is_text => Ok(()),
            Self::Text => Err("must be a text in quotes".to_owned()),
            Self::OneOf { words } => match given {
                Some(Given::Text(word)) if words.contains(&&word[..]) => Ok(()),
                _ => Err(format!("must be {}", either(words))),
            },
        }
    }
}

/// `"row"`, `"column"` or `"all"`.
fn either(words: &[&str]) -> String {
    let quoted: Vec<String> = words.iter().map(|word| format!("`\"{word}\"`")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => quoted.concat(),
    }
}

impl Show {
    pub fn text(&self, name: &str) -> Option<&str> {
        match self.settings.get(name) {
            Some(Given::Text(text)) => Some(text),
            _ => None,
        }
    }

    /// The results that it reads, each with the setting that names it.
    pub fn results(&self) -> impl Iterator<Item = (&'static str, &str)> {
        let settings = find(&self.part).map_or(&[][..], |part| part.settings);
        let tables = settings.iter().filter(|one| one.takes == Takes::Table);
        tables.filter_map(|one| Some((one.name, self.text(one.name)?)))
    }

    /// What is wrong with it. Somebody who does not write a file by hand can send anything.
    pub fn check(&self) -> Result<&'static Part, String> {
        let part = find(&self.part).ok_or_else(|| format!("there is no part `{}`", self.part))?;
        for (name, given) in &self.settings {
            let setting = part.setting(name);
            let setting = setting.ok_or_else(|| format!("`{}` has no `{name}`", part.name))?;
            let refused = setting.takes.refuse(Some(given));
            refused.map_err(|why| format!("`{name}` {why}"))?;
        }
        let mut needed = part.settings.iter().filter(|setting| setting.is_needed);
        match needed.find(|setting| !self.settings.contains_key(setting.name)) {
            Some(missing) => Err(missing_one(part, missing)),
            None => match (part.clash)(self) {
                Some(why) => Err(format!("`{}` {why}", part.name)),
                None => Ok(part),
            },
        }
    }
}

/// What to say if something is not there that has to be.
pub(crate) fn missing_one(part: &Part, setting: &Setting) -> String {
    format!(
        "`{}` needs `{}`, {}",
        part.name, setting.name, setting.about
    )
}

/// Counts what a part shows. `tables` are those of [`Show::results`], in that order.
pub(crate) fn count(
    duckdb: &duckdb::Connection,
    tables: Vec<Table>,
    show: &Show,
) -> Result<Figure, Failure> {
    let part = show.check().map_err(Failure::new)?;
    (part.count)(&reading(duckdb, tables, show))
}

/// What else the row of a point has, by the two numbers of the point. For a part without a mark
/// for each row there is nothing to say.
pub(crate) fn row(
    duckdb: &duckdb::Connection,
    tables: Vec<Table>,
    show: &Show,
    at: (f64, f64),
) -> Result<Vec<Said>, Failure> {
    let part = show.check().map_err(Failure::new)?;
    let reading = reading(duckdb, tables, show);
    let (place, at) = match part.name {
        "points" | "bubbles" => (points::place(&reading, points::WANTED)?, at),
        // How far to the side it stands says nothing.
        "every_point" => {
            let place = points::place(&reading, every_point::wanted(&reading))?;
            (place, (at.0.round(), at.1))
        }
        "real_predicted" => (predicted::real_place(&reading)?, at),
        "residuals" => (predicted::residual_place(&reading)?, at),
        "tuning" => (tuning::place(&reading)?, at),
        _ => return Ok(Vec::new()),
    };
    points::row(&reading, &place, at)
}

fn reading<'a>(duckdb: &'a duckdb::Connection, tables: Vec<Table>, show: &'a Show) -> Reading<'a> {
    let names = show.results().map(|(setting, _)| setting);
    Reading {
        duckdb,
        tables: names.zip(tables).collect(),
        show,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The list is what an AI goes by, so nothing in it may be missing or wrong.
    #[test]
    fn every_part_has_an_example_that_can_be_read() {
        for part in ALL {
            let example: toml_edit::DocumentMut = part.example.parse().expect(part.name);
            let table = example["show"].as_inline_table().expect(part.name);
            assert_eq!(table["part"].as_str(), Some(part.name));
            for setting in part.settings {
                let is_there = table.contains_key(setting.name);
                assert!(
                    is_there || !setting.is_needed,
                    "{} {}",
                    part.name,
                    setting.name
                );
                // The page finds the results that a card needs by these names.
                let names = match part.setting("from") {
                    Some(_) => ["from", "with"],
                    None => ["before", "after"],
                };
                assert_eq!(
                    setting.takes == Takes::Table,
                    names.contains(&setting.name),
                    "{} {}",
                    part.name,
                    setting.name
                );
                assert!(
                    !setting.about.ends_with('.'),
                    "{} {}",
                    part.name,
                    setting.name
                );
            }
            assert!(part.about.ends_with('.'), "{}", part.name);
            for look in part.looks.concat() {
                let is_known = look::ALL.iter().any(|field| field.name == look);
                assert!(is_known, "{} {look}", part.name);
            }
            assert_eq!(ALL.iter().filter(|one| one.name == part.name).count(), 1);
        }
    }
}
