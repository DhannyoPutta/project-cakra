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
use crate::images;
use crate::run::Failure;
use crate::similar::{did_you_mean, similar};

mod annotated_image;
mod annotated_text;
mod area_chart;
mod bar_chart;
mod box_plot;
mod bubble_chart;
mod bump_chart;
mod calendar_heatmap;
mod calibration_curve;
mod candlestick_chart;
mod certain;
mod column_profile;
mod comparing;
mod confusion_matrix;
mod contour_plot;
mod correlation_matrix;
mod crossed;
mod curves;
mod decision_tree;
mod dendrogram;
mod density_plot;
mod dumbbell_chart;
mod ecdf_plot;
mod error_bar_plot;
mod feature_importance;
mod figure;
mod finding;
mod flowing;
mod forest_plot;
mod funnel_chart;
mod gantt_chart;
mod heatmap;
mod heights;
mod hexbin_plot;
mod histogram;
mod image_grid;
mod image_measurements;
mod kaplan_meier_curve;
mod key_facts;
mod learning_curve;
mod line_chart;
pub mod look;
mod marked;
mod missing_values;
mod model_comparison;
mod network_graph;
mod normal;
mod numbers;
mod optimization_history;
mod ordered;
mod pair_plot;
mod parallel_coordinates;
mod precision_recall_curve;
mod predicted;
mod q_q_plot;
mod quiver_plot;
mod ranking;
mod reading;
mod ridgeline_plot;
mod roc_curve;
mod rows;
mod sankey_diagram;
mod scatter_plot;
mod scores;
mod seasonal_decomposition;
mod shap_beeswarm_plot;
mod shares;
mod sheet;
mod silhouette_plot;
mod small_multiples;
mod spectrogram;
mod strip_plot;
mod student;
mod table_diff;
#[cfg(test)]
mod testing;
mod violin_plot;
mod waterfall_chart;

pub use certain::*;
pub use comparing::*;
pub use decision_tree::Node;
pub use dendrogram::{Branch, Join};
pub use figure::*;
pub use flowing::*;
pub use marked::*;
pub use network_graph::Knot;
pub use parallel_coordinates::Threads;
pub use quiver_plot::Arrow;
pub(crate) use reading::{Listing, Reading};
pub use sheet::*;

/// Every part, in the order in which people see them.
pub const ALL: &[Part] = &[
    numbers::WITH_CHANGE,
    numbers::WITH_LINE,
    numbers::PROGRESS,
    bar_chart::PART,
    ranking::PART,
    ranking::DOTS,
    dumbbell_chart::PART,
    waterfall_chart::PART,
    shares::DONUT,
    shares::TREEMAP,
    funnel_chart::PART,
    key_facts::PART,
    ranking::BAR_TABLE,
    crossed::COLOURED,
    crossed::PIVOT,
    column_profile::PART,
    missing_values::PART,
    table_diff::PART,
    line_chart::PART,
    area_chart::PART,
    small_multiples::PART,
    bump_chart::PART,
    seasonal_decomposition::PART,
    calendar_heatmap::PART,
    gantt_chart::PART,
    candlestick_chart::PART,
    spectrogram::PART,
    histogram::PART,
    density_plot::PART,
    box_plot::PART,
    violin_plot::PART,
    strip_plot::PART,
    ridgeline_plot::PART,
    ecdf_plot::PART,
    q_q_plot::PART,
    scatter_plot::PART,
    bubble_chart::PART,
    hexbin_plot::PART,
    quiver_plot::PART,
    heatmap::PART,
    contour_plot::PART,
    correlation_matrix::PART,
    pair_plot::PART,
    parallel_coordinates::PART,
    dendrogram::PART,
    confusion_matrix::PART,
    roc_curve::PART,
    precision_recall_curve::PART,
    calibration_curve::PART,
    learning_curve::PART,
    feature_importance::PART,
    shap_beeswarm_plot::PART,
    predicted::REAL,
    predicted::RESIDUALS,
    model_comparison::PART,
    optimization_history::PART,
    silhouette_plot::PART,
    decision_tree::PART,
    error_bar_plot::PART,
    forest_plot::PART,
    kaplan_meier_curve::PART,
    sankey_diagram::PART,
    network_graph::PART,
    annotated_text::PART,
    annotated_image::PART,
    image_measurements::PART,
    image_grid::PART,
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
    Certainty,
    Other,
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
    /// A result that is a folder with images, or one image.
    Images,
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
    let start = format!("{}_", name.to_lowercase());
    let mut longer = ALL.iter().filter(|part| part.name.starts_with(&start));
    let meant = match (longer.next(), longer.next()) {
        (Some(only), None) => Some(only.name),
        _ => similar(name, ALL.iter().map(|part| part.name)),
    };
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
            Self::Certainty => "How sure it is",
            Self::Other => "Flows, texts and images",
        }
    }
}

impl Takes {
    /// What to write, in a few words.
    pub fn describe(self) -> String {
        match self {
            Self::Table => "a result that is a table".to_owned(),
            Self::Images => "a result that is a folder with images, or one image".to_owned(),
            Self::Numbers => "a column with numbers".to_owned(),
            Self::Column => "a column".to_owned(),
            Self::Whole { from, to } => format!("a whole number from {from} to {to}"),
            Self::Number => "a number".to_owned(),
            Self::Yes => "`true` or `false`".to_owned(),
            Self::Text => "text".to_owned(),
            Self::OneOf { words } => either(words),
        }
    }

    /// Whether it is the name of a result.
    pub fn is_result(self) -> bool {
        matches!(self, Self::Table | Self::Images)
    }

    /// Whether a result with this type fits.
    pub fn fits(self, kind: &Type) -> bool {
        match self {
            Self::Table => kind.is_table(),
            Self::Images => images::fits(kind),
            _ => false,
        }
    }

    /// What is wrong with a value, as the end of a sentence that begins with its name. Nothing
    /// was given if it is of a kind that no setting takes.
    pub fn refuse(self, given: Option<&Given>) -> Result<(), String> {
        let is_text = matches!(given, Some(Given::Text(text)) if !text.trim().is_empty());
        match self {
            Self::Table | Self::Images if is_text => Ok(()),
            Self::Table | Self::Images => Err("must be the name of a result, in quotes".to_owned()),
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
        self.tables().chain(self.images())
    }

    /// Those that are tables.
    pub fn tables(&self) -> impl Iterator<Item = (&'static str, &str)> {
        self.named(Takes::Table)
    }

    /// Those that are images.
    pub fn images(&self) -> impl Iterator<Item = (&'static str, &str)> {
        self.named(Takes::Images)
    }

    fn named(&self, takes: Takes) -> impl Iterator<Item = (&'static str, &str)> {
        let settings = find(&self.part).map_or(&[][..], |part| part.settings);
        let named = settings.iter().filter(move |one| one.takes == takes);
        named.filter_map(|one| Some((one.name, self.text(one.name)?)))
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

/// Counts what a part shows. `tables` are those of [`Show::tables`] and `images` those of
/// [`Show::images`], in that order.
pub(crate) fn count(
    duckdb: &duckdb::Connection,
    tables: Vec<Table>,
    images: Vec<Listing>,
    show: &Show,
) -> Result<Figure, Failure> {
    let part = show.check().map_err(Failure::new)?;
    (part.count)(&reading(duckdb, tables, images, show))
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
    let reading = reading(duckdb, tables, Vec::new(), show);
    let (place, at) = match part.name {
        "scatter_plot" | "bubble_chart" => {
            (scatter_plot::place(&reading, scatter_plot::WANTED)?, at)
        }
        // How far to the side it stands says nothing.
        "strip_plot" => {
            let place = scatter_plot::place(&reading, strip_plot::wanted(&reading))?;
            (place, (at.0.round(), at.1))
        }
        // Where it is from left to right follows from its number.
        "q_q_plot" => (q_q_plot::place(&reading)?, (0.0, at.1)),
        "actual_vs_predicted" => (predicted::real_place(&reading)?, at),
        "residual_plot" => (predicted::residual_place(&reading)?, at),
        "optimization_history" => (optimization_history::place(&reading)?, at),
        _ => return Ok(Vec::new()),
    };
    scatter_plot::row(&reading, &place, at)
}

fn reading<'a>(
    duckdb: &'a duckdb::Connection,
    tables: Vec<Table>,
    images: Vec<Listing>,
    show: &'a Show,
) -> Reading<'a> {
    let names = show.tables().map(|(setting, _)| setting);
    Reading {
        duckdb,
        tables: names.zip(tables).collect(),
        images: images.into_iter().next(),
        show,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The list is what an AI goes by, so nothing in it may be missing or wrong.
    /// So nobody has to learn a second name for the files (D55).
    /// Many know these charts without the word at the end.
    #[test]
    fn a_name_without_its_last_word_is_understood() {
        for (short, long) in [
            ("bar", "bar_chart"),
            ("scatter", "scatter_plot"),
            ("Line", "line_chart"),
            ("scater_plot", "scatter_plot"),
        ] {
            let help = format!("there is no part `{short}`. Did you mean `{long}`?");
            assert_eq!(unknown(short), help);
        }
        for other in ["", "chart", "number"] {
            assert!(unknown(other).ends_with("lists all of them"), "{other}");
        }
    }

    #[test]
    fn a_part_is_named_in_a_file_like_its_title() {
        for part in ALL {
            let title = part.title.to_lowercase();
            let words = title.split(|sign: char| !sign.is_alphanumeric());
            let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
            assert_eq!(part.name, words.join("_"));
        }
    }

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
                let names = match part.setting("from").or(part.setting("images")) {
                    Some(_) => ["from", "with"],
                    None => ["before", "after"],
                };
                assert_eq!(
                    setting.takes == Takes::Images,
                    setting.name == "images",
                    "{} {}",
                    part.name,
                    setting.name
                );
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

    /// DuckDB takes a real column before a name that a query gives. So a column of a project that is
    /// called like one of ours may change nothing.
    #[test]
    fn a_column_can_have_a_name_that_a_part_uses_itself() {
        use testing::{expected, figure, figure_of_image};
        const OURS: &[&str] = &[
            "w", "p", "s", "n", "g", "v", "f", "i", "o", "c", "t", "k", "x", "y", "a", "b", "c0",
            "c1", "ix", "iy", "size", "place", "low", "high", "own", "at", "below", "is_there",
        ];
        let ours: Vec<String> = OURS
            .iter()
            .map(|name| format!("NULL::VARCHAR AS {name}"))
            .collect();
        for (data, columns, show) in [
            (
                "bump",
                "",
                "bump_chart, across = \"month\", by = \"tea\", of = \"cups\"",
            ),
            ("q_q_plot", "*", "q_q_plot, of = \"minutes\""),
            (
                "seasonal_decomposition_7",
                "x AS day, n AS cups",
                "seasonal_decomposition, across = \"day\", of = \"cups\", period = 7",
            ),
            ("silhouette_plot", "*", "silhouette_plot, by = \"group\""),
            (
                "shap_beeswarm_plot",
                "*",
                "shap_beeswarm_plot, by = \"feature\", of = \"adds\", value = \"value\"",
            ),
            (
                "spectrogram",
                "*",
                "spectrogram, across = \"second\", of = \"level\"",
            ),
            (
                "contour_plot",
                "*",
                "contour_plot, across = \"east\", by = \"north\", of = \"height\"",
            ),
            (
                "quiver_plot",
                "x AS east, y AS north, a AS to_east, b AS to_north",
                "quiver_plot, across = \"east\", of = \"north\", to_right = \"to_east\", to_up = \"to_north\"",
            ),
            (
                "parallel_coordinates",
                "*",
                "parallel_coordinates, by = \"country\"",
            ),
            ("dendrogram", "*", "dendrogram, by = \"bean\""),
            (
                "decision_tree",
                "*",
                "decision_tree, node = \"node\", parent = \"parent\", text = \"asks\", by = \"says\", of = \"rows\", score = \"sure\"",
            ),
            (
                "network_graph",
                "a AS one, b AS other, n AS times",
                "network_graph, source = \"one\", target = \"other\", of = \"times\"",
            ),
            (
                "image_measurements",
                "a AS left_x, b AS left_y, c AS right_x, d AS right_y",
                "image_measurements, x1 = \"left_x\", y1 = \"left_y\", x2 = \"right_x\", y2 = \"right_y\"",
            ),
        ] {
            let sql = match data {
                "bump" => "SELECT i % 3 AS month, 'tea ' || i % 14 AS tea, i * 7 % 11 AS cups FROM range(42) AS r(i)".to_owned(),
                _ => format!("SELECT {columns} FROM ({})", expected(data).0),
            };
            let with_ours = format!("SELECT *, {} FROM ({sql})", ours.join(", "));
            let figure = match data {
                "image_measurements" => figure_of_image,
                _ => figure,
            };
            let plain = figure(&sql, show).expect(data);
            assert_eq!(figure(&with_ours, show).as_ref(), Ok(&plain), "{data}");
        }
    }
}
