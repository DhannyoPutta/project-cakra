//! How a chart looks where somebody wants something else than the defaults (D54):
//!
//! ```toml
//! [card.style]
//! colours.Sat = "orange"
//! up = { to = 8, name = "minutes" }
//! ```
//!
//! A step can give the same as JSON. [`ALL`] is the only list of what there is. The reader of the
//! files, that of a result and the list for people and agents go by it. A look is only data, and
//! the page puts it on a chart.

use serde::Serialize;
use serde_json::{Map, Value};

use super::{Show, find};
use crate::approval::visible;
use crate::similar::{did_you_mean, similar};

/// The longest look that a step can give, in bytes.
pub const LONGEST: u64 = 256 * 1024;
/// In one list or table. A chart has room for less.
const MOST: usize = 500;
/// The colours of the theme. They change with the skin.
pub const COLOURS: &[&str] = &[
    "blue", "orange", "teal", "purple", "grey", "green", "yellow", "red",
];

/// A whole card with a look, because the place of the table is easier to see than to say.
pub const ON_A_CARD: &str = r#"[[card]]
title = "Minutes each day"
show = { part = "bar_chart", from = "visits", across = "day", of = "minutes" }

[card.style]
colours = { Sat = "orange" }
up = { from = 0, name = "minutes" }
"#;
/// Which names a look wants. A file with `yes` and `no` has `true` and `false` once it is read.
pub const WHICH_NAMES: &str = "Write each group as it is called in the result, also when `names` gives it another \
     name. `yes` and `no` from a CSV are `true` and `false` there.";

/// Something about the look that can be set.
#[derive(Debug, Serialize)]
pub struct Field {
    pub name: &'static str,
    pub about: &'static str,
    pub wants: Wants,
    /// How it is written in a file, for those that are not inside of another one.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub example: &'static str,
}

impl Field {
    /// Those inside of it, such as `to` of `up`.
    pub fn inside(&self) -> &'static [Field] {
        match self.wants {
            Wants::Table { fields } => fields,
            Wants::List {
                of: Wants::Table { fields },
            } => fields,
            _ => &[],
        }
    }
}

/// What a value has to be.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Wants {
    /// `true` or `false`.
    Yes,
    Number {
        from: f64,
        to: f64,
    },
    Text,
    /// One of [`COLOURS`], or six digits like `#c58af9`.
    Colour,
    /// Where something is on the axis from left to right: a number, a day like `2026-01-15`, or
    /// the name of a group.
    Place,
    /// How numbers or days are written.
    NumberFormat,
    Format,
    OneOf {
        words: &'static [&'static str],
    },
    /// A table with any names, such as those of groups.
    Each {
        of: &'static Wants,
    },
    List {
        of: &'static Wants,
    },
    Table {
        fields: &'static [Field],
    },
}

const fn field(name: &'static str, wants: Wants, about: &'static str) -> Field {
    Field {
        name,
        about,
        wants,
        example: "",
    }
}

/// One that is not inside of another one.
const fn setting(
    name: &'static str,
    wants: Wants,
    about: &'static str,
    example: &'static str,
) -> Field {
    Field {
        name,
        about,
        wants,
        example,
    }
}

const ANY: Wants = Wants::Number {
    from: f64::MIN,
    to: f64::MAX,
};

const UP: &[Field] = &[
    field("from", ANY, "where it begins"),
    field("to", ANY, "where it ends"),
    field("name", Wants::Text, "what stands beside it"),
    field("ticks", Wants::List { of: &ANY }, "the numbers beside it"),
    field(
        "scale",
        Wants::OneOf {
            words: &["even", "log"],
        },
        "`log` makes each step ten times as large as the one before",
    ),
    field(
        "format",
        Wants::NumberFormat,
        "how the numbers beside it are written, if not like the values",
    ),
];

const ACROSS: &[Field] = &[
    field("from", Wants::Place, "where it begins"),
    field("to", Wants::Place, "where it ends"),
    field("name", Wants::Text, "what stands below it"),
    field(
        "ticks",
        Wants::List { of: &Wants::Place },
        "what stands below it, and where",
    ),
    field(
        "scale",
        Wants::OneOf {
            words: &["even", "log"],
        },
        "`log` makes each step ten times as large as the one before",
    ),
    field(
        "format",
        Wants::Format,
        "how its numbers or its days are written",
    ),
];

const LINE: &[Field] = &[
    field("at", ANY, "how high it is"),
    field(
        "across",
        Wants::Place,
        "or where it stands from left to right",
    ),
    field("name", Wants::Text, "what stands beside it"),
    field("colour", Wants::Colour, "its colour"),
];

const AREA: &[Field] = &[
    field("from", ANY, "its lower edge"),
    field("to", ANY, "its upper edge"),
    field(
        "across",
        Wants::List { of: &Wants::Place },
        "or its left and its right edge",
    ),
    field("name", Wants::Text, "what stands in it"),
    field("colour", Wants::Colour, "its colour"),
];

const NOTE: &[Field] = &[
    field("across", Wants::Place, "where it is from left to right"),
    field("up", ANY, "how high it is"),
    field("text", Wants::Text, "what stands there"),
];

const AMOUNTS: &[Field] = &[
    field("colour", Wants::Colour, "the colour of a large amount"),
    field(
        "below",
        Wants::Colour,
        "with `middle`, the colour of what is far below it",
    ),
    field("from", ANY, "the amount with the weakest colour"),
    field("to", ANY, "the amount with the strongest colour"),
    field(
        "middle",
        ANY,
        "the amount without a colour, if there are two directions, such as zero",
    ),
];

/// Everything that can be set, in the order in which people see it.
pub const ALL: &[Field] = &[
    setting(
        "colours",
        Wants::Each { of: &Wants::Colour },
        "the colour of a group or a bar, by its name",
        r##"colours = { Sat = "orange", Sun = "#c58af9" }"##,
    ),
    setting(
        "names",
        Wants::Each { of: &Wants::Text },
        "another name for a group or a column",
        r##"names = { cups = "Sold" }"##,
    ),
    setting(
        "order",
        Wants::List { of: &Wants::Text },
        "which groups to show, and in which order",
        r##"order = ["Sat", "Sun"]"##,
    ),
    setting(
        "up",
        Wants::Table { fields: UP },
        "the axis that goes up",
        r##"up = { from = 0, to = 8, name = "minutes", ticks = [0, 4, 8], scale = "even", format = "0.0" }"##,
    ),
    setting(
        "across",
        Wants::Table { fields: ACROSS },
        "the axis from left to right. Its column stands in `show`",
        r##"across = { from = "2026-01-01", to = "2026-02-01", name = "day", ticks = ["2026-01-15"], format = "%d %b" }"##,
    ),
    setting(
        "format",
        Wants::NumberFormat,
        "how the values are written",
        r##"format = "$0,0.00""##,
    ),
    setting(
        "values",
        Wants::Yes,
        "whether the value stands on each bar or cell",
        "values = true",
    ),
    setting(
        "lines",
        Wants::List {
            of: &Wants::Table { fields: LINE },
        },
        "lines through the whole chart, such as a goal",
        r##"lines = [{ at = 5, name = "goal", colour = "yellow" }, { across = "2026-01-15" }]"##,
    ),
    setting(
        "areas",
        Wants::List {
            of: &Wants::Table { fields: AREA },
        },
        "shaded ranges behind the chart",
        r##"areas = [{ from = 1, to = 2 }, { across = ["2026-01-08", "2026-01-13"], name = "holidays" }]"##,
    ),
    setting(
        "notes",
        Wants::List {
            of: &Wants::Table { fields: NOTE },
        },
        "texts at one place of the chart",
        r##"notes = [{ across = "2026-01-15", up = 5, text = "rain" }]"##,
    ),
    setting(
        "amounts",
        Wants::Table { fields: AMOUNTS },
        "the colours for amounts, and where they begin and end",
        r##"amounts = { colour = "teal", below = "orange", middle = 0, from = -10, to = 10 }"##,
    ),
    setting(
        "legend",
        Wants::OneOf {
            words: &["top", "right", "bottom", "none"],
        },
        "where the names of the colours stand",
        r##"legend = "right""##,
    ),
    setting(
        "grid",
        Wants::Yes,
        "whether there are lines across",
        "grid = false",
    ),
    setting(
        "height",
        Wants::Number {
            from: 80.0,
            to: 1200.0,
        },
        "how high the chart is, in pixels. Without it, 162",
        "height = 240",
    ),
    setting(
        "thick",
        Wants::Number {
            from: 0.5,
            to: 12.0,
        },
        "how thick lines are, in pixels",
        "thick = 3",
    ),
    setting(
        "dashes",
        Wants::List { of: &Wants::Text },
        "the names of the groups whose line has dashes",
        r##"dashes = ["Forecast"]"##,
    ),
    setting(
        "marks",
        Wants::Each {
            of: &Wants::OneOf { words: MARKS },
        },
        "the shape of the points of a group, by its name. A line shows its points then",
        r##"marks = { Coffee = "square", Tea = "ring" }"##,
    ),
    setting(
        "opacity",
        Wants::Number {
            from: 0.05,
            to: 1.0,
        },
        "how much shines through: 1 is nothing",
        "opacity = 0.5",
    ),
];

const MARKS: &[&str] = &["dot", "ring", "square", "triangle", "cross"];

impl Wants {
    /// What to write, in a few words.
    pub fn describe(self) -> String {
        match self {
            Self::Yes => "`true` or `false`".to_owned(),
            Self::Number { from, .. } if from == f64::MIN => "a number".to_owned(),
            Self::Number { from, to } => format!("a number from {from} to {to}"),
            Self::Text => "text".to_owned(),
            Self::Colour => {
                let names = listed(COLOURS.iter().copied());
                format!("a colour: {names}, or six digits like `#c58af9`")
            }
            Self::Place => "a number, a day like `2026-01-15` or a group".to_owned(),
            Self::NumberFormat => "like `0.0`, `0%`, `$0,0` or `0.0 kg`".to_owned(),
            Self::Format => "like `0.0` for numbers, or `%d %b` for days".to_owned(),
            Self::OneOf { words } => format!("one of {}", listed(words.iter().copied())),
            Self::Each { of } => format!("for each name, {}", of.describe()),
            Self::List {
                of: Self::Table { .. },
            } => "a list of tables".to_owned(),
            Self::List { of } => format!("a list, and each is {}", of.describe()),
            Self::Table { .. } => "a table".to_owned(),
        }
    }
}

/// What a chart between two axes can have.
pub(super) const AXES: &[&str] = &[
    "colours", "names", "up", "across", "format", "lines", "areas", "notes", "legend", "grid",
    "height", "opacity",
];
pub(super) const GROUPS: &[&str] = &["order", "values"];
pub(super) const LINES: &[&str] = &["thick", "dashes", "marks"];
pub(super) const POINTS: &[&str] = &["marks"];
pub(super) const LYING: &[&str] = &["colours", "names", "order", "format"];
pub(super) const CELLS: &[&str] = &["names", "order", "amounts", "format", "values"];
/// Many small charts beside each other.
pub(super) const SPLIT: &[&str] = &[
    "colours", "names", "order", "up", "across", "format", "grid", "thick", "opacity",
];
pub(super) const DAYS: &[&str] = &["names", "amounts", "format"];
/// What the page of a table can change.
pub(super) const TABLE: &[&str] = &["names", "order", "format"];
pub(super) const FALLS: &[&str] = &["colours", "names", "format", "legend", "grid", "height"];
pub(super) const SHARES: &[&str] = &["colours", "names", "order", "format", "height"];
pub(super) const CLASSES: &[&str] = &["colours", "names", "order", "legend"];
pub(super) const NUMBER: &[&str] = &["format"];

/// What is wrong with a look, and where in it.
#[derive(Debug, PartialEq)]
pub struct Wrong {
    /// The names and places from the outside to the inside.
    pub path: Vec<Step>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Name(String),
    Place(usize),
}

/// Checks a look that is written on a card. A part must take all of it, because otherwise nobody
/// would know why nothing changes. A chart made of layers takes everything.
pub fn check_for(look: &Map<String, Value>, show: Option<&Show>) -> Result<(), Wrong> {
    check(look)?;
    let Some((show, part)) = show.and_then(|show| Some((show, find(&show.part)?))) else {
        return Ok(());
    };
    let wrong = |key: &str, message: String| Wrong {
        path: vec![Step::Name(key.to_owned())],
        message,
    };
    if let Some(key) = look.keys().find(|key| !part.takes_look(key)) {
        let known = ALL.iter().map(|field| field.name);
        let known = listed(known.filter(|name| part.takes_look(name)));
        let message = format!("`{}` does not take `{key}`. It takes {known}", part.name);
        return Err(wrong(key, message));
    }
    // Only the area of a single group has a line at its top.
    let is_stacked = part.name == "area_chart" && show.settings.contains_key("by");
    match look.keys().find(|key| LINES.contains(&key.as_str())) {
        Some(key) if is_stacked => Err(wrong(
            key,
            format!("`{key}` changes nothing here. Areas of several groups have no lines"),
        )),
        _ => Ok(()),
    }
}

/// Checks a look that can be meant for several charts.
pub fn check(look: &Map<String, Value>) -> Result<(), Wrong> {
    table(look, ALL, "a style", &mut Vec::new())
}

/// What a step gave as a look.
pub fn read(text: &str) -> Result<Map<String, Value>, String> {
    let text = text.trim_start_matches('\u{feff}');
    let look: Value = serde_json::from_str(text).map_err(|error| format!("is no JSON: {error}"))?;
    let Value::Object(look) = look else {
        return Err(
            "must be a table with names, like `{\"colours\": {\"Sat\": \"orange\"}}`".to_owned(),
        );
    };
    check(&look).map_err(|wrong| {
        // There is no line that anybody could look up, so the names say where.
        let mut place = String::new();
        for step in &wrong.path {
            match step {
                Step::Name(name) if place.is_empty() => place = visible(name),
                Step::Name(name) => place = format!("{place}.{}", visible(name)),
                Step::Place(at) => place = format!("{place}[{at}]"),
            }
        }
        match place.is_empty() {
            true => format!("cannot be used: {}", wrong.message),
            false => format!("cannot be used, in `{place}`: {}", wrong.message),
        }
    })?;
    Ok(look)
}

fn table(
    given: &Map<String, Value>,
    fields: &'static [Field],
    what: &str,
    path: &mut Vec<Step>,
) -> Result<(), Wrong> {
    for (name, value) in given {
        path.push(Step::Name(name.clone()));
        let Some(field) = fields.iter().find(|field| field.name == name) else {
            let known = || fields.iter().map(|field| field.name);
            let help = match similar(name, known()) {
                Some(meant) => did_you_mean(meant),
                None => format!("It can have {}", listed(known())),
            };
            let message = format!("{what} has no `{}`. {help}", visible(name));
            return Err(wrong(path, message));
        };
        value_of(value, field.wants, name, path)?;
        path.pop();
    }
    Ok(())
}

fn value_of(given: &Value, wants: Wants, name: &str, path: &mut Vec<Step>) -> Result<(), Wrong> {
    let refuse = |path: &[Step], what: String| {
        Err(wrong(path, format!("`{}` must be {what}", visible(name))))
    };
    let text = given.as_str().filter(|text| !text.trim().is_empty());
    match wants {
        Wants::Yes if given.is_boolean() => Ok(()),
        Wants::Yes => refuse(path, "`true` or `false`".to_owned()),
        Wants::Number { from, to } => match given.as_f64() {
            Some(number) if number.is_finite() && (from..=to).contains(&number) => Ok(()),
            _ if from == f64::MIN => refuse(path, "a number".to_owned()),
            _ => refuse(path, format!("a number from {from} to {to}")),
        },
        Wants::Text if text.is_some() => Ok(()),
        Wants::Text => refuse(path, "text in quotes".to_owned()),
        Wants::Colour if text.is_some_and(is_colour) => Ok(()),
        Wants::Colour => refuse(
            path,
            format!(
                "a colour: {}, or six digits like `#c58af9`",
                listed(COLOURS.iter().copied())
            ),
        ),
        Wants::Place if text.is_some() || given.as_f64().is_some_and(f64::is_finite) => Ok(()),
        Wants::Place => refuse(
            path,
            "a number, a day like `2026-01-15` or the name of a group".to_owned(),
        ),
        Wants::NumberFormat if text.is_some_and(is_number_format) => Ok(()),
        Wants::NumberFormat => refuse(path, "like `0.0`, `0%`, `$0,0` or `0.0 kg`".to_owned()),
        Wants::Format
            if text.is_some_and(|text| is_number_format(text) || is_time_format(text)) =>
        {
            Ok(())
        }
        Wants::Format => refuse(
            path,
            "like `0.0` for numbers or `%d %b` for days".to_owned(),
        ),
        Wants::OneOf { words } if text.is_some_and(|text| words.contains(&text)) => Ok(()),
        Wants::OneOf { words } => refuse(path, format!("one of {}", listed(words.iter().copied()))),
        Wants::Each { of } => {
            let Some(all) = given.as_object().filter(|all| all.len() <= MOST) else {
                return refuse(
                    path,
                    format!("a table with at most {MOST} names, like `{{ Sat = … }}`"),
                );
            };
            for (name, value) in all {
                path.push(Step::Name(name.clone()));
                value_of(value, *of, name, path)?;
                path.pop();
            }
            Ok(())
        }
        Wants::List { of } => {
            let Some(all) = given.as_array().filter(|all| all.len() <= MOST) else {
                return refuse(
                    path,
                    format!("a list with at most {MOST} entries, like `[…]`"),
                );
            };
            for (at, value) in all.iter().enumerate() {
                path.push(Step::Place(at));
                value_of(value, *of, name, path)?;
                path.pop();
            }
            Ok(())
        }
        Wants::Table { fields } => match given.as_object() {
            Some(given) => {
                table(given, fields, &format!("`{}`", visible(name)), path)?;
                whole(name, given).map_or(Ok(()), |why| Err(wrong(path, why.to_owned())))
            }
            None => refuse(path, "a table, like `{ name = \"minutes\" }`".to_owned()),
        },
    }
}

/// What is missing in a table whose fields are all right.
fn whole(name: &str, given: &Map<String, Value>) -> Option<&'static str> {
    let has = |key: &str| given.contains_key(key);
    let number = |key: &str| given.get(key).and_then(Value::as_f64);
    match name {
        "lines" if has("at") == has("across") => {
            Some("each of `lines` needs either `at`, how high it is, or `across`, where it stands")
        }
        "areas" if has("across") => match given["across"].as_array() {
            Some(both) if both.len() == 2 && !has("from") && !has("to") => None,
            _ => Some("`across` of an area needs two places, like `[2, 5]`, and no `from` or `to`"),
        },
        "areas" if !has("from") && !has("to") => {
            Some("each of `areas` needs `from` and `to`, or `across` with two places")
        }
        "notes" if !has("text") || !has("across") || !has("up") => {
            Some("each of `notes` needs `text`, and `across` and `up` for where it stands")
        }
        "up" | "across" | "amounts" | "areas" => {
            let (from, to) = (number("from")?, number("to")?);
            (from >= to).then_some("`from` must be less than `to`")
        }
        _ => None,
    }
}

fn wrong(path: &[Step], message: String) -> Wrong {
    Wrong {
        path: path.to_vec(),
        message,
    }
}

pub(crate) fn is_colour(text: &str) -> bool {
    let digits = text.strip_prefix('#');
    let is_own = digits.is_some_and(|digits| {
        digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
    });
    is_own || COLOURS.contains(&text)
}

/// One number written as `0`, `0.00` or `0,0`, with a few words around it. The page reads it the
/// same way (`parts/chart/format.ts`).
fn is_number_format(text: &str) -> bool {
    if text.chars().count() > 40 {
        return false;
    }
    let Some(from) = text.find('0') else {
        return false;
    };
    let rest = &text[from..];
    let to = rest
        .find(|one: char| !matches!(one, '0' | '.' | ','))
        .unwrap_or(rest.len());
    let (number, behind) = rest.split_at(to);
    // A point behind the number belongs to the words.
    let number = number.trim_end_matches('.');
    let (whole, digits) = number.split_once('.').unwrap_or((number, ""));
    ["0", "0,0"].contains(&whole)
        && digits.len() <= 10
        && digits.bytes().all(|digit| digit == b'0')
        && !behind.contains('0')
}

/// As in `strftime` of Python and DuckDB, as far as a chart needs it.
fn is_time_format(text: &str) -> bool {
    const KNOWN: &str = "dejmbByYHMSaAp-I%";
    let mut signs = text.chars();
    let mut has_one = false;
    while let Some(sign) = signs.next() {
        if sign != '%' {
            continue;
        }
        let mut next = signs.next();
        if next == Some('-') {
            next = signs.next();
        }
        if !next.is_some_and(|next| next != '-' && KNOWN.contains(next)) {
            return false;
        }
        has_one = true;
    }
    has_one && text.chars().count() <= 40
}

fn listed<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let quoted: Vec<String> = names.map(|name| format!("`{name}`")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => quoted.concat(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn said(look: &Value) -> String {
        read(&look.to_string()).expect_err(&look.to_string())
    }

    #[test]
    fn everything_in_the_list_can_be_set() {
        let look = json!({
            "colours": { "Sat": "orange", "Sun": "#c58af9", "Mon": "red" },
            "names": { "cups": "Sold" },
            "order": ["Sat", "Sun"],
            "up": { "from": 0, "to": 8.5, "name": "minutes", "ticks": [0, 4, 8], "scale": "even", "format": "0%" },
            "across": { "from": "2026-01-01", "format": "%-d %b", "ticks": ["2026-01-01"], "name": "day", "to": "2026-02-01", "scale": "even" },
            "format": "$0,0.00",
            "values": true,
            "lines": [{ "at": 5, "name": "goal" }, { "across": "Sat", "colour": "yellow" }],
            "areas": [{ "from": 1, "to": 2 }, { "across": [2, 5], "name": "night", "colour": "grey" }],
            "notes": [{ "across": "Sat", "up": 5, "text": "rain" }],
            "amounts": { "colour": "teal", "below": "orange", "from": -1, "to": 1, "middle": 0 },
            "legend": "right",
            "grid": false,
            "height": 240,
            "thick": 3,
            "dashes": ["Forecast"],
            "marks": { "Tea": "square" },
            "opacity": 0.5,
        });
        let look = read(&look.to_string()).expect("a look");
        for field in ALL {
            assert!(look.contains_key(field.name), "{}", field.name);
            assert!(!field.about.ends_with('.'), "{}", field.name);
            let example = field.example.parse::<toml_edit::DocumentMut>();
            let example = example.unwrap_or_else(|error| panic!("{}: {error}", field.name));
            let example = crate::views::json_of_table(example.as_table());
            read(&example.to_string()).unwrap_or_else(|why| panic!("{}: {why}", field.name));
            assert!(example.get(field.name).is_some(), "{}", field.name);
        }
    }

    #[test]
    fn a_mistake_says_where_it_is() {
        for (look, why) in [
            (
                json!({ "colour": 1 }),
                "in `colour`: a style has no `colour`. Did you mean `colours`?",
            ),
            (
                json!({ "colours": { "Sat": "pink" } }),
                "in `colours.Sat`: `Sat` must be a colour: `blue`",
            ),
            (
                json!({ "colours": { "Sat": "#fff" } }),
                "six digits like `#c58af9`",
            ),
            (json!({ "colours": "red" }), "`colours` must be a table"),
            (
                json!({ "up": { "nmae": "x" } }),
                "in `up.nmae`: `up` has no `nmae`. Did you mean `name`?",
            ),
            (
                json!({ "up": { "from": 8, "to": 1 } }),
                "`from` must be less than `to`",
            ),
            (
                json!({ "lines": [{ "at": 1 }, { "name": "x" }] }),
                "in `lines[1]`: each of `lines` needs either",
            ),
            (json!({ "areas": [{ "across": [1] }] }), "needs two places"),
            (
                json!({ "notes": [{ "text": "x" }] }),
                "needs `text`, and `across` and `up`",
            ),
            (
                json!({ "height": 5 }),
                "`height` must be a number from 80 to 1200",
            ),
            (
                json!({ "legend": "left" }),
                "must be one of `top`, `right`, `bottom` and `none`",
            ),
            (json!({ "values": 1 }), "must be `true` or `false`"),
            (json!([1]), "must be a table with names"),
        ] {
            let got = said(&look);
            assert!(got.contains(why), "{look}: {got}");
        }
        assert!(read("{").expect_err("broken").starts_with("is no JSON"));
        let many: Map<String, Value> = (0..501).map(|i| (i.to_string(), json!("x"))).collect();
        assert!(said(&json!({ "names": many })).contains("at most 500"));
    }

    #[test]
    fn numbers_and_days_can_be_written_in_many_ways() {
        for good in [
            "0",
            "0.0",
            "0%",
            "$0,0",
            "0,0.00 kg",
            "€ 0",
            "0.",
            "about 0.0!",
        ] {
            assert!(is_number_format(good), "{good}");
        }
        for bad in ["", "%", "00", "0 of 0", "0,00", "1", "#", "0.0.0"] {
            assert!(!is_number_format(bad), "{bad}");
        }
        for good in ["%d %b", "%-d %B %Y", "%H:%M", "100%% of %Y"] {
            assert!(is_time_format(good), "{good}");
        }
        for bad in ["d", "%", "%q", "%-", "%--d"] {
            assert!(!is_time_format(bad), "{bad}");
        }
    }
}
