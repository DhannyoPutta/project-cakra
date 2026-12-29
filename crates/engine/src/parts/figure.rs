//! What a part shows, in the numbers of the data and not in pixels. The page draws every figure in
//! the same way, so all of them have the same axes, colours and answers to the pointer.

use serde::{Deserialize, Serialize};

use super::certain::Estimate;
use super::comparing::{Band, Fall, Move, Rank, Slice, Tile};
use super::decision_tree::Node;
use super::dendrogram::Join;
use super::finding::{Field, Fit, Hill, Swarm};
use super::flowing::{Place, Stream};
use super::marked::{Images, MarkedText};
use super::network_graph::Knot;
use super::parallel_coordinates::Threads;
use super::quiver_plot::Arrow;
use super::sheet::Sheet;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Figure {
    /// What is measured. Stands below the title, unless the card has a note.
    pub about: String,
    /// What it does not show, because nobody may take a part for all of it.
    pub left_out: Vec<String>,
    #[serde(flatten)]
    pub body: Body,
    /// The values that matter most, for the line below.
    pub now: Vec<Said>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Body {
    Chart(Chart),
    Number(Large),
    Table(Sheet),
    Text(MarkedText),
    Images(Images),
    /// Why there is nothing to see, although nothing is wrong.
    Nothing {
        why: String,
    },
}

/// One large number, and what it is held against.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Large {
    pub value: Val,
    /// How much more than something else, such as the day before.
    pub change: Option<Change>,
    /// How it got there.
    pub line: Option<Trail>,
    /// What it should become.
    pub goal: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub by: Val,
    pub is_more: Option<bool>,
    /// What it is compared with.
    pub on: Val,
}

/// A small line without anything beside it. The pointer says the rest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trail {
    pub across: Axis,
    pub points: Vec<(f64, Option<f64>)>,
}

/// Marks between an axis from left to right and one that goes up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chart {
    pub across: Axis,
    pub up: Axis,
    /// How bars at the same place stand to each other.
    #[serde(default)]
    pub bars: Stand,
    /// What the pointer means.
    #[serde(default)]
    pub answers: Answers,
    /// Each series has a small chart of its own, all with the same axes.
    #[serde(default, skip_serializing_if = "is_no")]
    pub is_split: bool,
    /// Each line has a row of its own below the one before, and all bars together have the last
    /// one. All rows have the same scale, so that their sizes compare.
    #[serde(default, skip_serializing_if = "is_no")]
    pub is_below: bool,
    /// Which numbers are percentages, and are written so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<Percent>,
    /// What the bars measure, if each series is a group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub what: Option<String>,
    /// Each has its place in the legend.
    pub series: Vec<Series>,
    pub marks: Vec<Mark>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Percent {
    /// Those that go up.
    Up,
    /// Those on both axes.
    Both,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stand {
    #[default]
    Beside,
    /// On each other, as high as all of them together.
    Stacked,
    /// The same, but always up to 100%.
    Shares,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answers {
    /// Everything at the place from left to right.
    #[default]
    Place,
    /// Only the nearest mark.
    Nearest,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Axis {
    #[serde(flatten)]
    pub kind: Kind,
    /// Stands beside it, if it does not say itself what it is.
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Kind {
    Number {
        /// Where it ends. Nothing stands for as far as the marks go.
        from: Option<f64>,
        to: Option<f64>,
        /// There is nothing between 2 and 3.
        is_whole: bool,
    },
    /// In milliseconds since 1970.
    Time {
        /// Without the time of the day.
        is_day: bool,
    },
    /// One place for each. Marks count them from 0.
    Words { words: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Series {
    /// The page finds it by this, so nothing else belongs in here.
    pub name: String,
    pub colour: Colour,
    /// What stands beside the name, such as how good a model is.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Stands at each point of a line, if there are only a few.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign: Option<Sign>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sign {
    Dot,
}

/// The names that people write too. The theme says how each one looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Colour {
    /// What a chart is about.
    Blue,
    /// The second one, or what is wrong.
    Orange,
    Teal,
    Purple,
    /// What something is compared with.
    Grey,
    /// So calm that what is missing beside it stands out. Nobody can choose it.
    Calm,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Mark {
    Line(Line),
    Bars {
        series: usize,
        points: Vec<(f64, Option<f64>)>,
        /// How many rows each one is made of, if that does not say itself.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        rows: Vec<u64>,
    },
    Dots {
        series: usize,
        points: Vec<(f64, f64)>,
        /// What each one is, or nothing.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        names: Vec<String>,
        /// What each one says, if it is more than its two numbers.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        said: Vec<Vec<Said>>,
    },
    /// Dots with a size, the largest first.
    Bubbles {
        series: usize,
        bubbles: Vec<Bubble>,
        /// What the size stands for.
        size: String,
    },
    /// How many of very many points are where.
    Hexagons {
        /// What goes up.
        name: String,
        hexagons: Vec<Hexagon>,
        /// From one middle to the next one beside it, and to the next one straight above it.
        wide: f64,
        high: f64,
        /// How many rows there are together.
        all: u64,
        ramp: Ramp,
    },
    /// Where something goes from many places. All of them have the same scale.
    Arrows {
        series: usize,
        arrows: Vec<Arrow>,
    },
    /// Rows that become one after the other a whole. Each has a word of `up`, which goes down, and
    /// how far apart they are goes from right to left.
    Joins {
        series: usize,
        joins: Vec<Join>,
    },
    /// Questions below each other, the first one on top.
    Tree {
        nodes: Vec<Node>,
        /// What the amount of each node counts, or nothing.
        of: String,
    },
    /// Dots with lines between them. The words of `up` are their names.
    Links {
        knots: Vec<Knot>,
        links: Vec<Stream>,
    },
    /// Rows as lines over upright scales, one for each word of the axis from left to right.
    Threads(Threads),
    /// Between a lower and an upper edge.
    Area {
        series: usize,
        points: Vec<(f64, Option<f64>, Option<f64>)>,
        /// Both edges hold until the next place.
        #[serde(default, skip_serializing_if = "is_no")]
        is_steps: bool,
        /// It belongs to a line that says it too, so it does not answer the pointer.
        #[serde(default, skip_serializing_if = "is_no")]
        is_guide: bool,
    },
    /// The middle half of many numbers, and how far the others go.
    Boxes {
        series: usize,
        boxes: Vec<Spread>,
        #[serde(default)]
        style: Style,
    },
    /// Lying bars, one in each row of an `up` with words, which goes down. Those of several series
    /// stand below each other in it.
    Lengths {
        series: usize,
        lengths: Vec<Length>,
    },
    /// The same with a dot at the end of a thin line.
    Drops {
        series: usize,
        lengths: Vec<Length>,
    },
    /// The same, one after the other. The first thing that each says is its share of the one before.
    Stages {
        series: usize,
        lengths: Vec<Length>,
    },
    /// Of the two series, the first one is before and the second one after.
    Moves {
        moves: Vec<Move>,
    },
    Falls {
        falls: Vec<Fall>,
    },
    /// A ring. What is in its middle is `all` of `name`.
    Slices {
        slices: Vec<Slice>,
        all: f64,
        name: String,
    },
    /// One in each row of an `up` with words. The page finds a place for them.
    Tiles {
        series: usize,
        tiles: Vec<Tile>,
    },
    /// How much is empty, from the first row of a table to its last.
    Bands {
        bands: Vec<Band>,
    },
    /// From where to where the ends of lying bars could be.
    Reaches {
        reaches: Vec<Reach>,
    },
    /// A number on its range, one in each row of an `up` with words.
    Estimates {
        series: usize,
        estimates: Vec<Estimate>,
        /// Nothing differs at 1 and not at 0, and twice as much is as far from it as half of it.
        is_ratio: bool,
    },
    /// What goes from place to place. The words of `up` are their names.
    Streams {
        series: usize,
        places: Vec<Place>,
        streams: Vec<Stream>,
    },
    /// A line for each group through its places, the first one on top. The words of `up` are the
    /// names of the groups.
    Ranks {
        series: usize,
        ranks: Vec<Rank>,
    },
    /// How well the rows of one group fit it, with a thin lying bar for each row. The groups stand
    /// below each other.
    Fit(Fit),
    /// Points in each row of an `up` with words, beside each other where they would lie on each
    /// other.
    Swarms {
        swarms: Vec<Swarm>,
        /// What a point adds or takes away, and what says how low or high it is.
        adds: String,
        value: String,
    },
    /// How loud each pitch is at each time.
    Field(Field),
    /// A map with lines of the same height. The ground has the colour of what is under the first
    /// line.
    Hills {
        /// The lowest line first.
        hills: Vec<Hill>,
        /// The edges of the ground, without the places where nothing is known.
        ground: Vec<Vec<(f64, f64)>>,
        /// Where something is known: the places from left to right and up, and the number at each,
        /// row by row from the lowest on.
        across: Vec<f64>,
        up: Vec<f64>,
        values: Vec<Option<f64>>,
        /// Which of the values is the highest.
        top: usize,
        ramp: Ramp,
    },
    /// Bars beside each other without room between them.
    Bins {
        series: usize,
        bins: Vec<Bin>,
    },
    /// Each has a column of `across` and a row of `up`, which goes down here.
    Cells {
        cells: Vec<Cell>,
        /// What the colours stand for, if the cells do not say it themselves.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ramp: Option<Ramp>,
    },
    /// One cell for each day, in weeks from left to right with Monday on top.
    Days {
        days: Vec<Day>,
        ramp: Ramp,
    },
    /// Lying bars from one time to another, each in a row of an `up` with words.
    Spans {
        series: usize,
        spans: Vec<Span>,
    },
    /// A curve in each row of an `up` with words, a little over the row above it.
    Ridges {
        series: usize,
        ridges: Vec<Ridge>,
    },
    /// Upright, at the day on which somebody looks at it. Only the page knows that one.
    Today,
    /// From the axis that goes up to a place, and down from there, such as "9 of 10 within 6.4".
    Corner {
        series: usize,
        at: f64,
        up: f64,
        name: String,
    },
    Rule(Rule),
    /// Small charts of each column against each other one, with bars where one meets itself.
    Pairs {
        series: usize,
        columns: Vec<Column>,
        /// The number of each column in one row.
        rows: Vec<Vec<Option<f64>>>,
    },
}

/// One column of [`Mark::Pairs`], and how often which numbers come in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub name: String,
    pub bins: Vec<Bin>,
}

/// How the middle half of many numbers is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    #[default]
    Box,
    /// As wide as `curve` says.
    Violin,
    /// Filled, from where a price began to where it ended.
    Candle,
    /// Only the median, for points that are drawn themselves.
    Middle,
    /// A dot at the middle, on a line from the lowest to the highest.
    Range,
}

/// Without a number there was no row on that day, which is not the same as 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Day {
    /// In milliseconds since 1970, at midnight.
    pub at: f64,
    pub value: Option<f64>,
    pub said: Vec<Said>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Span {
    /// Its row.
    pub up: usize,
    pub from: f64,
    pub to: f64,
    pub said: Vec<Said>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ridge {
    /// Its row.
    pub up: usize,
    /// Where it is from left to right, and how high. The heights of all rows compare.
    pub points: Vec<(f64, f64)>,
    pub said: Vec<Said>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub series: usize,
    /// Without a value there is a gap.
    pub points: Vec<(f64, Option<f64>)>,
    /// How many rows each point is made of, if that does not say itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<u64>,
    /// What each point says, if it is more than its value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub said: Vec<Vec<Said>>,
    pub is_dashed: bool,
    /// Down to nothing. Several of them can stand on each other, like bars.
    #[serde(default, skip_serializing_if = "is_no")]
    pub is_filled: bool,
    /// Each value holds until the next place.
    #[serde(default, skip_serializing_if = "is_no")]
    pub is_steps: bool,
    /// Its steps come down from 100%, and not up from nothing.
    #[serde(default, skip_serializing_if = "is_no")]
    pub is_falling: bool,
    /// Only helps to read the others, so it does not answer the pointer.
    pub is_guide: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spread {
    pub at: f64,
    /// Where the line below the box ends.
    pub low: f64,
    pub from: f64,
    pub middle: f64,
    pub to: f64,
    pub high: f64,
    /// Those beyond both lines.
    pub far: Vec<f64>,
    /// Of a violin, how wide it is at which number, from 0 to 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curve: Vec<(f64, f64)>,
    pub said: Vec<Said>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Length {
    /// Its row.
    pub up: usize,
    pub value: f64,
    pub said: Vec<Said>,
}

/// The area is the size, and not the width.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bubble {
    pub at: f64,
    pub value: f64,
    pub size: f64,
    /// What it is, or nothing.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hexagon {
    /// Its middle.
    pub at: f64,
    pub value: f64,
    pub rows: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reach {
    /// The row of its bar.
    pub up: usize,
    pub from: f64,
    pub to: f64,
}

/// From the weakest colour to the strongest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ramp {
    pub from: f64,
    pub to: f64,
    /// Where the colours change from what is below it to what is above it, such as 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub middle: Option<f64>,
    pub name: String,
}

/// From `from` to `to` on the axis from left to right.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bin {
    pub from: f64,
    pub to: f64,
    pub value: f64,
    pub said: Vec<Said>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub across: usize,
    pub up: usize,
    pub tone: Tone,
    /// How strong its colour is, from 0 to 1.
    pub strength: f64,
    /// What stands in it, one below the other.
    pub words: Vec<Val>,
    /// What it is, for the pointer.
    pub name: String,
    pub said: Vec<Said>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Main,
    Wrong,
}

/// A line through the whole chart at one place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    /// On the axis from left to right. Otherwise it is on the one that goes up.
    pub is_upright: bool,
    pub at: f64,
    /// Stands beside it, with the place behind it if that is a number.
    pub name: String,
    /// Something that happened, which has the colour for "notice this".
    #[serde(default)]
    pub is_event: bool,
}

/// A value with its name, such as `Median 4.1`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Said {
    pub name: String,
    pub value: Val,
}

/// The page writes numbers, because the user can say how.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Val {
    Number(f64),
    Words(String),
    /// How many rows, which no format for the values changes.
    Rows {
        rows: f64,
    },
    /// So many out of so many, and of which whole that is, such as `row`.
    Share {
        count: f64,
        all: f64,
        of: String,
        /// Something with the unit of the values, such as money, and not a count of rows.
        #[serde(default)]
        is_amount: bool,
    },
    /// The same without the count.
    Percent {
        percent: f64,
    },
    Range {
        from: f64,
        to: f64,
    },
    /// A day, or a moment.
    When {
        time: f64,
        is_day: bool,
    },
}

fn is_no(yes: &bool) -> bool {
    !yes
}

impl Said {
    pub fn number(name: &str, value: f64) -> Self {
        Self {
            name: name.to_owned(),
            value: Val::Number(value),
        }
    }

    pub fn rows(name: &str, rows: u64) -> Self {
        Self {
            name: name.to_owned(),
            value: Val::Rows { rows: rows as f64 },
        }
    }

    pub fn words(name: &str, value: &str) -> Self {
        Self {
            name: name.to_owned(),
            value: Val::Words(value.to_owned()),
        }
    }

    pub fn share(name: &str, count: u64, all: u64, of: &str) -> Self {
        Self::of(name, (count as f64, all as f64), of, false)
    }

    /// The same for rows that were counted together with numbers.
    pub fn counted(name: &str, count: f64, all: f64, of: &str) -> Self {
        Self::of(name, (count, all), of, false)
    }

    /// The same for something that is not counted, such as money.
    pub fn part(name: &str, amount: f64, all: f64, of: &str) -> Self {
        Self::of(name, (amount, all), of, true)
    }

    fn of(name: &str, (count, all): (f64, f64), of: &str, is_amount: bool) -> Self {
        let value = Val::Share {
            count,
            all,
            of: of.to_owned(),
            is_amount,
        };
        Self {
            name: name.to_owned(),
            value,
        }
    }
}

impl Colour {
    /// Apart from each other for every kind of eye, in this order.
    pub const ALL: [Self; 5] = [
        Self::Blue,
        Self::Orange,
        Self::Teal,
        Self::Purple,
        Self::Grey,
    ];
}

impl Series {
    pub fn new(name: impl Into<String>, colour: Colour) -> Self {
        Self {
            name: name.into(),
            colour,
            note: String::new(),
            sign: None,
        }
    }

    /// One for each name, in the order of the colours.
    pub fn all(names: &[String]) -> Vec<Self> {
        let colours = Colour::ALL.into_iter().cycle();
        let all = names
            .iter()
            .zip(colours)
            .map(|(name, colour)| Self::new(name, colour));
        all.collect()
    }
}

impl Chart {
    /// Without any marks yet.
    pub fn new(across: Axis, up: Axis, series: Vec<Series>) -> Self {
        Self {
            across,
            up,
            bars: Stand::default(),
            answers: Answers::default(),
            is_split: false,
            is_below: false,
            percent: None,
            what: None,
            series,
            marks: Vec::new(),
        }
    }
}

impl Axis {
    pub fn named(self, name: &str) -> Self {
        Self {
            name: Some(name.to_owned()),
            ..self
        }
    }

    pub fn words(words: Vec<String>) -> Self {
        Self {
            kind: Kind::Words { words },
            name: None,
        }
    }

    /// What a place on it is called.
    pub fn at(&self, place: f64) -> Val {
        match &self.kind {
            // As it stands below the axis, where nobody wants 2,026 for a year.
            Kind::Number { .. } if place.fract() == 0.0 && place.abs() < 1e15 => {
                Val::Words(place.to_string())
            }
            Kind::Number { .. } => Val::Words(super::reading::plain(place)),
            Kind::Time { is_day } => Val::When {
                time: place,
                is_day: *is_day,
            },
            Kind::Words { words } => {
                Val::Words(words.get(place as usize).cloned().unwrap_or_default())
            }
        }
    }

    /// From one number to another one, or as far as the marks go.
    pub fn number(from: Option<f64>, to: Option<f64>) -> Self {
        Self {
            kind: Kind::Number {
                from,
                to,
                is_whole: false,
            },
            name: None,
        }
    }
}

impl Figure {
    /// Nothing is wrong, but there is nothing to see.
    pub fn nothing(why: impl Into<String>) -> Self {
        Self {
            about: String::new(),
            left_out: Vec::new(),
            body: Body::Nothing { why: why.into() },
            now: Vec::new(),
        }
    }
}
