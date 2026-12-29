//! Views: pages of cards that explain the results of a project. Each is a file in `views/`,
//! which somebody can also write by hand:
//!
//! ```toml
//! title = "This week"
//!
//! [[card]]
//! title = "Next week"
//! value = "forecast.busiest"
//! note = "will be the busiest day"
//! across = "date"
//! draw = [
//!   { line = "cups", from = "daily", name = "Sold" },
//!   { line = "cups", from = "forecast.cups", name = "Forecast" },
//! ]
//! text = "Each coming day gets the average of the same weekday so far."
//! ```
//!
//! A view only names results. It has no code, none of its texts is more than text, and no step
//! ever runs because of it. A mistake in one card says its line and leaves the others alone.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::iter;
use std::ops::Range;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use toml_edit::{Document, Item, TableLike, Value};

use crate::approval::visible;
use crate::command::Type;
use crate::parts::look::{self, Step};
use crate::parts::{self, Given, Show, Takes};
use crate::problem::{Problem, line_at};
use crate::similar::{did_you_mean, similar};
use crate::store::{if_exists, refuse_link};

mod change;
pub mod charts;

pub(crate) use change::rename_card;
pub use change::{Change, change, rename, write_card};

pub const FOLDER: &str = "views";
const ENDING: &str = ".toml";

/// The longest file, in bytes. Nobody writes more by hand.
const LONGEST: u64 = 256 * 1024;
const MOST_VIEWS: usize = 50;
const MOST_CARDS: usize = 100;
const MOST_LAYERS: usize = 10;
/// Of a table on a card.
const MOST_ROWS: usize = 100;

const TITLE: &str = "title";
const CARD: &str = "card";
/// Which one a `show` is. Everything else in it is a setting.
const PART: &str = "part";
/// How the chart of a card looks, where it is not as usual.
const STYLE: &str = "style";
/// What a card can have, in the order in which it shows them, and what each of them is.
pub const CARD_HAS: &[(&str, &str)] = &[
    (
        TITLE,
        "what stands above it, best as a sentence with the answer",
    ),
    (
        "value",
        "a result with one number or word, in large letters, such as `forecast.cups`",
    ),
    (
        "note",
        "a text below the title, for what the reader has to know. Not on a card alone",
    ),
    (
        "across",
        "the column from left to right, together with `draw`",
    ),
    (
        "draw",
        "a chart made of layers, such as `[{ line = \"cups\", from = \"forecast.table\" }]`",
    ),
    (
        "show",
        "a ready-made part. `cakrawala parts` lists them. A card has either `draw` or `show`",
    ),
    ("picture", "a result with an image, such as `chart.plot`"),
    ("table", "a result with a table, as it is"),
    ("rows", "how many rows of that `table`"),
    (
        "text",
        "only words, for a card without anything to draw or below what it shows",
    ),
    (
        STYLE,
        "how the chart looks. `cakrawala parts style` says what can be there",
    ),
];
/// Only their names.
const KEYS: &[&str] = &{
    let mut keys = [""; CARD_HAS.len()];
    let mut i = 0;
    while i < keys.len() {
        keys[i] = CARD_HAS[i].0;
        i += 1;
    }
    keys
};
/// A whole file with two cards.
pub const EXAMPLE: &str = r#"title = "How it goes"

[[card]]
title = "Saturday is the longest day"
show = { part = "bar_chart", from = "visits", across = "day", of = "minutes", take = "average" }
note = "Counted from January to March."

[[card]]
title = "What is not here"
text = "Nobody wrote down who left before it was their turn."
"#;
const LAYER_KEYS: &[&str] = &["line", "bars", "points", "band", "from", "name", "colour"];
const ELSEWHERE: &str = "this folder is a link to elsewhere";
/// The skin says what they look like. Green, yellow and red are not here, because on the
/// board they mean something.
const COLOURS: &[&str] = &["blue", "orange", "teal", "purple", "grey"];

/// The results of each step, by its name and then by theirs.
pub type Results = BTreeMap<String, BTreeMap<String, Type>>;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    /// The folder of its file. Each chart of the canvas is one with a single card.
    #[serde(skip)]
    pub folder: &'static str,
    /// The name of its file without the ending.
    pub name: String,
    pub title: Option<String>,
    /// Another one as soon as anything in the file is different.
    pub version: String,
    /// Why nothing of it can be shown.
    pub mistake: Option<Mistake>,
    pub cards: Vec<Card>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Card {
    pub line: usize,
    pub mistake: Option<Mistake>,
    #[serde(flatten)]
    pub shows: Shows,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Mistake {
    pub line: Option<usize>,
    pub message: String,
}

/// What is on a card. Results are named as in a wire, such as `forecast.cups`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shows {
    pub title: Option<String>,
    /// The result that stands there in large letters.
    pub value: Option<String>,
    pub note: Option<String>,
    /// The column that goes from left to right.
    pub across: Option<String>,
    pub draw: Vec<Layer>,
    /// A ready-made part, instead of a chart made of layers.
    pub show: Option<Show>,
    pub picture: Option<String>,
    pub table: Option<String>,
    pub rows: Option<usize>,
    pub text: Option<String>,
    pub style: Option<Style>,
}

/// How a chart looks, as [`look`] describes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Style {
    /// The result of a step that says it, such as `style.look`.
    Named(String),
    Own(Map<String, Json>),
}

/// One thing in a chart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub way: Way,
    /// One, or the lower and the upper one of a band.
    pub columns: Vec<String>,
    pub from: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub colour: Option<String>,
    /// Where it is in the file.
    #[serde(default)]
    pub line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    Line,
    Bars,
    Points,
    Band,
}

impl Way {
    const ALL: &[Self] = &[Self::Line, Self::Bars, Self::Points, Self::Band];

    fn key(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Bars => "bars",
            Self::Points => "points",
            Self::Band => "band",
        }
    }
}

/// All views of a project, by name. Without `results`, nobody checks what they name.
pub fn all(project: &Path, results: Option<&Results>) -> Vec<View> {
    let folder = project.join(FOLDER);
    // It could lead anywhere.
    match if_exists(refuse_link(&folder)) {
        Ok(Some(())) => {}
        Ok(None) => return Vec::new(),
        Err(_) => {
            return vec![View::broken(FOLDER, None, ELSEWHERE)];
        }
    }
    let views = names(&folder, MOST_VIEWS).map(|name| match read(project, FOLDER, &name) {
        Ok(text) => View::read(&name, &text, results),
        Err(message) => View::broken(&name, None, message),
    });
    views.collect()
}

/// Everything that is wrong in the views and charts of a project, for whoever does not see them.
/// `views` are [`all`] of both.
pub fn problems(project: &Path, views: &[View]) -> Vec<Problem> {
    let of_view = |view: &View| {
        let is_elsewhere = if_exists(refuse_link(&project.join(view.folder))).is_err();
        let file = match is_elsewhere {
            true => view.folder.to_owned(),
            false => view.file(),
        };
        let cards = view.cards.iter().filter_map(|card| card.mistake.as_ref());
        let mistakes = view.mistake.iter().chain(cards);
        let problem = |one: &Mistake| Problem::new(&file, one.line, &one.message[..]);
        mistakes.map(problem).collect::<Vec<_>>()
    };
    views.iter().flat_map(of_view).collect()
}

/// A card that is a text of its own, such as one in a story.
pub fn card(text: &str, results: Option<&Results>) -> Card {
    let broken = |line, message| Card {
        line: 1,
        mistake: Some(Mistake { line, message }),
        shows: Shows::default(),
    };
    if text.len() as u64 > LONGEST {
        return broken(None, "this card is too long".to_owned());
    }
    match Document::parse(text) {
        Ok(document) => Reader { text, results }.card(document.as_table(), None),
        Err(error) => {
            let line = error.span().map(|span| line_at(text, span.start));
            broken(line, error.message().trim().to_owned())
        }
    }
}

fn names(folder: &Path, most: usize) -> impl Iterator<Item = String> + use<> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let names = entries.filter_map(|entry| entry.file_name().into_string().ok());
    let mut names: Vec<String> = names
        .filter_map(|name| Some(name.strip_suffix(ENDING)?.to_owned()))
        .filter(|name| !name.is_empty() && !name.starts_with('.'))
        .collect();
    names.sort();
    names.truncate(most);
    names.into_iter()
}

/// The files of all views, from the folder of the project on. Never anything behind a link.
pub(crate) fn files(project: &Path) -> Vec<String> {
    files_in(project, FOLDER, MOST_VIEWS)
}

fn files_in(project: &Path, own: &str, most: usize) -> Vec<String> {
    let folder = project.join(own);
    if !matches!(if_exists(refuse_link(&folder)), Ok(Some(()))) {
        return Vec::new();
    }
    let files = names(&folder, most).map(|name| name + ENDING);
    let is_file =
        |file: &String| fs::symlink_metadata(folder.join(file)).is_ok_and(|found| found.is_file());
    let files = files.filter(is_file);
    files.map(|file| format!("{own}/{file}")).collect()
}

/// The name of a view, by its file from the folder of the project on.
pub(crate) fn name_of(file: &str) -> Option<&str> {
    name_in(FOLDER, file)
}

fn name_in<'a>(own: &str, file: &'a str) -> Option<&'a str> {
    let name = file.strip_prefix(own)?.strip_prefix('/')?;
    let name = name.strip_suffix(ENDING)?;
    (!name.contains('/')).then_some(name)
}

/// The text of the file with this name in one of our folders. It has to be one that was listed.
fn read(project: &Path, own: &str, name: &str) -> Result<String, String> {
    let path = project.join(own).join(format!("{name}{ENDING}"));
    let trouble = |error: io::Error| format!("this file cannot be read: {error}");
    // Asked before it is opened. Something else than a file could never end.
    if !fs::symlink_metadata(&path).map_err(trouble)?.is_file() {
        return Err("this is no plain file".to_owned());
    }
    let mut bytes = Vec::new();
    let file = fs::File::open(&path).map_err(trouble)?;
    file.take(LONGEST + 1)
        .read_to_end(&mut bytes)
        .map_err(trouble)?;
    if bytes.len() as u64 > LONGEST {
        return Err("this file is too long to be shown".to_owned());
    }
    String::from_utf8(bytes).map_err(|_| "this file is no text".to_owned())
}

fn version_of(text: &str) -> String {
    blake3::hash(text.as_bytes()).to_string()
}

impl View {
    /// From the folder of the project on.
    pub fn file(&self) -> String {
        format!("{}/{}{ENDING}", self.folder, self.name)
    }

    fn broken(name: &str, line: Option<usize>, message: impl Into<String>) -> Self {
        let message = message.into();
        Self {
            folder: FOLDER,
            name: visible(name),
            title: None,
            version: String::new(),
            mistake: Some(Mistake { line, message }),
            cards: Vec::new(),
        }
    }

    fn read(name: &str, text: &str, results: Option<&Results>) -> Self {
        let version = version_of(text);
        let broken = |line, message: String| Self {
            version: version.clone(),
            ..Self::broken(name, line, message)
        };
        if let Some(at) = text.lines().position(|line| line.starts_with("<<<<<<<")) {
            let message = "two versions of this file were not merged yet".to_owned();
            return broken(Some(at + 1), message);
        }
        let reader = Reader { text, results };
        let line = |span: Option<Range<usize>>| span.map(|span| line_at(text, span.start));
        // The mark that some editors put at the start is read, but not counted.
        let document = match Document::parse(text) {
            Ok(document) => document,
            Err(error) => return broken(line(error.span()), error.message().trim().to_owned()),
        };
        let root = document.as_table();
        let read = || -> Result<(Option<String>, Vec<Card>), Mistake> {
            reader.only(root, &[TITLE, CARD], "a view")?;
            let title = reader.text(root, TITLE)?;
            let cards = match root.get(CARD) {
                None => Vec::new(),
                Some(Item::ArrayOfTables(cards)) => {
                    let cards = cards.iter().take(MOST_CARDS);
                    cards.map(|card| reader.card(card, card.span())).collect()
                }
                Some(item) => {
                    return Err(reader.wrong(item.span(), "begin each card with `[[card]]`"));
                }
            };
            Ok((title, cards))
        };
        match read() {
            Ok((title, cards)) => Self {
                folder: FOLDER,
                name: visible(name),
                title,
                version,
                mistake: None,
                cards,
            },
            Err(Mistake { line, message }) => broken(line, message),
        }
    }
}

/// Something plain, as a setting has it. Nothing for a list, a table or a date.
fn given(item: &Item) -> Option<Given> {
    let value = item.as_value()?;
    let number = || {
        value
            .as_integer()
            .map(|one| one as f64)
            .or_else(|| value.as_float())
    };
    let text = value.as_str().map(|text| Given::Text(text.to_owned()));
    text.or_else(|| value.as_bool().map(Given::Yes))
        .or_else(|| number().map(Given::Number))
}

/// The same as JSON has it. A day becomes text.
fn json_of(item: &Item) -> Option<Json> {
    match item {
        Item::None => None,
        Item::Value(value) => Some(json_of_value(value)),
        Item::Table(table) => Some(json_of_table(table)),
        Item::ArrayOfTables(all) => {
            let all = all.iter().map(|table| json_of_table(table));
            Some(Json::Array(all.collect()))
        }
    }
}

pub(crate) fn json_of_table(table: &dyn TableLike) -> Json {
    let all = table.iter();
    let all = all.filter_map(|(name, item)| Some((name.to_owned(), json_of(item)?)));
    Json::Object(all.collect())
}

fn json_of_value(value: &Value) -> Json {
    match value {
        Value::String(text) => text.value().as_str().into(),
        Value::Integer(number) => (*number.value()).into(),
        // Nothing for one that is infinite, which no setting takes.
        Value::Float(number) => (*number.value()).into(),
        Value::Boolean(yes) => (*yes.value()).into(),
        Value::Datetime(day) => day.value().to_string().into(),
        Value::Array(all) => Json::Array(all.iter().map(json_of_value).collect()),
        Value::InlineTable(table) => json_of_table(table),
    }
}

/// Where this is in the file, or else the closest around it.
fn place_of(item: &Item, path: &[Step]) -> Span {
    let Some((step, rest)) = path.split_first() else {
        return item.span();
    };
    let inside = match step {
        Step::Name(name) => {
            let table = item.as_table_like();
            let found = table.and_then(|table| table.get_key_value(name));
            found.and_then(|(key, item)| place_of(item, rest).or_else(|| key.span()))
        }
        Step::Place(at) => match item {
            Item::ArrayOfTables(all) => all.get(*at).and_then(|table| {
                let table = Item::Table(table.clone());
                place_of(&table, rest)
            }),
            _ => item.as_array().and_then(|all| {
                let value = Item::Value(all.get(*at)?.clone());
                place_of(&value, rest)
            }),
        },
    };
    inside.or_else(|| item.span())
}

struct Reader<'a> {
    text: &'a str,
    results: Option<&'a Results>,
}

type Span = Option<Range<usize>>;

impl Reader<'_> {
    fn wrong(&self, span: Span, message: impl Into<String>) -> Mistake {
        Mistake {
            line: span.map(|span| line_at(self.text, span.start)),
            message: message.into(),
        }
    }

    fn only(&self, table: &dyn TableLike, known: &[&str], what: &str) -> Result<(), Mistake> {
        let keys = table.iter().map(|(key, _)| key);
        let Some(key) = keys.into_iter().find(|key| !known.contains(key)) else {
            return Ok(());
        };
        let span = table.get_key_value(key).and_then(|(key, _)| key.span());
        let meant = similar(key, known.iter().copied());
        let all = || format!("It can have {}.", list(known));
        let help = meant.map_or_else(all, did_you_mean);
        Err(self.wrong(span, format!("{what} has no `{}`. {help}", visible(key))))
    }

    fn text(&self, table: &dyn TableLike, key: &str) -> Result<Option<String>, Mistake> {
        let Some(item) = table.get(key) else {
            return Ok(None);
        };
        match item.as_str() {
            Some(text) if !text.trim().is_empty() => Ok(Some(text.to_owned())),
            Some(_) => Err(self.wrong(item.span(), format!("`{key}` is empty"))),
            None => Err(self.wrong(item.span(), format!("`{key}` must be text in quotes"))),
        }
    }

    /// A mistake leaves what was read before it, so that its card still has its title.
    fn card(&self, table: &dyn TableLike, span: Span) -> Card {
        let mut shows = Shows::default();
        let read = self.shows(table, &mut shows, span.clone());
        Card {
            line: span.map_or(1, |span| line_at(self.text, span.start)),
            mistake: read.err(),
            shows,
        }
    }

    fn shows(&self, table: &dyn TableLike, card: &mut Shows, span: Span) -> Result<(), Mistake> {
        // First, because it says which card has the mistake.
        card.title = self.text(table, TITLE)?;
        // In a story, a block is one card. Whoever knows views writes it like there.
        if let Some((key, _)) = table.get_key_value(CARD) {
            let message = "this is one card already, so leave `card` out. Write `[style]` instead of \
                           `[card.style]`";
            return Err(self.wrong(key.span(), message));
        }
        self.only(table, KEYS, "a card")?;
        card.note = self.text(table, "note")?;
        card.across = self.text(table, "across")?;
        card.text = self.text(table, "text")?;
        card.value = self.result(table, "value", |kind| {
            let is_one = matches!(kind, Type::Value | Type::Choice);
            (is_one || kind.is_table()).then_some(()).ok_or("a value")
        })?;
        card.picture = self.result(table, "picture", |kind| {
            is_picture(kind).then_some(()).ok_or("a picture")
        })?;
        card.table = self.result(table, "table", |kind| {
            kind.is_table().then_some(()).ok_or("a table")
        })?;
        if let Some(item) = table.get("rows") {
            let rows = item
                .as_integer()
                .and_then(|rows| usize::try_from(rows).ok());
            let rows = rows.filter(|rows| (1..=MOST_ROWS).contains(rows));
            let message = || format!("`rows` must be a number from 1 to {MOST_ROWS}");
            card.rows = Some(rows.ok_or_else(|| self.wrong(item.span(), message()))?);
        }
        if let Some(item) = table.get("draw") {
            card.draw = self.draw(item)?;
            if card.across.is_none() {
                let message = "a chart needs `across`, the column that goes from left to right";
                return Err(self.wrong(item.span(), message));
            }
        }
        if let Some(item) = table.get("show") {
            card.show = Some(self.show(item)?);
            if !card.draw.is_empty() {
                let message =
                    "a card has either `draw` or `show`. Put one of them on a card of its own";
                return Err(self.wrong(item.span(), message));
            }
        }
        if let Some(item) = table.get(STYLE) {
            card.style = Some(self.style(table, item, card)?);
        }
        if card.is_empty() {
            let message = "this card is empty. Give it a `value`, `draw`, `show`, `picture`, `table` or `text`";
            return Err(self.wrong(span, message));
        }
        Ok(())
    }

    fn style(&self, table: &dyn TableLike, item: &Item, card: &Shows) -> Result<Style, Mistake> {
        if card.draw.is_empty() && card.show.is_none() {
            let message = "`style` is about a chart, and this card has no `draw` or `show`";
            return Err(self.wrong(item.span(), message));
        }
        if item.is_str() {
            let name = self.result(table, STYLE, |kind| match kind {
                Type::File(ending) if ending == "json" => Ok(()),
                _ => Err("JSON"),
            })?;
            return Ok(Style::Named(name.unwrap_or_default()));
        }
        let Some(Json::Object(own)) = json_of(item) else {
            let message =
                "`style` must be a table like `{ height = 240 }`, or name a result that is JSON";
            return Err(self.wrong(item.span(), message));
        };
        match look::check_for(&own, card.show.as_ref()) {
            Ok(()) => Ok(Style::Own(own)),
            Err(wrong) => Err(self.wrong(place_of(item, &wrong.path), wrong.message)),
        }
    }

    /// A ready-made part. The list in `parts` says what each one takes.
    fn show(&self, item: &Item) -> Result<Show, Mistake> {
        let wrong = |span: Span, message: String| self.wrong(span, message);
        let odd = || {
            let like = parts::HISTOGRAM.example;
            wrong(
                item.span(),
                format!("`show` must name a part, like `{like}`"),
            )
        };
        let table = item.as_table_like().ok_or_else(odd)?;
        let name = self.text(table, PART)?.ok_or_else(odd)?;
        let part = parts::find(&name).ok_or_else(|| {
            let at = table.get(PART).and_then(Item::span);
            wrong(at, parts::unknown(&name))
        })?;
        let known = part.settings.iter().map(|one| one.name);
        let known: Vec<&str> = iter::once(PART).chain(known).collect();
        self.only(table, &known, &format!("`{name}`"))?;
        let mut settings = BTreeMap::new();
        for setting in part.settings {
            let Some(item) = table.get(setting.name) else {
                if setting.is_needed {
                    return Err(wrong(item.span(), parts::missing_one(part, setting)));
                }
                continue;
            };
            let refuse = |why: String| wrong(item.span(), format!("`{}` {why}", setting.name));
            let given = given(item);
            setting.takes.refuse(given.as_ref()).map_err(refuse)?;
            let Some(given) = given else { continue };
            if setting.takes.is_result() {
                let what = match setting.takes {
                    Takes::Table => "a table",
                    _ => "a folder with images, or an image",
                };
                let fits = |kind: &Type| setting.takes.fits(kind).then_some(()).ok_or(what);
                self.result(table, setting.name, fits)?;
            }
            settings.insert(setting.name.to_owned(), given);
        }
        let show = Show {
            part: name,
            settings,
            line: item.span().map_or(1, |span| line_at(self.text, span.start)),
        };
        // Each of them is right, but maybe not together.
        match show.check() {
            Ok(_) => Ok(show),
            Err(why) => Err(wrong(item.span(), why)),
        }
    }

    fn draw(&self, item: &Item) -> Result<Vec<Layer>, Mistake> {
        let odd = || {
            self.wrong(
                item.span(),
                "`draw` must be a list, like `[{ line = \"cups\", from = \"daily\" }]`",
            )
        };
        let layers = item.as_array().ok_or_else(odd)?;
        if layers.is_empty() {
            return Err(odd());
        }
        if layers.len() > MOST_LAYERS {
            let message = format!("a chart can have {MOST_LAYERS} layers");
            return Err(self.wrong(item.span(), message));
        }
        let read = |layer: &Value| {
            let table = layer.as_inline_table().ok_or_else(odd)?;
            self.layer(table, layer.span())
        };
        layers.iter().map(read).collect()
    }

    fn layer(&self, table: &dyn TableLike, span: Span) -> Result<Layer, Mistake> {
        self.only(table, LAYER_KEYS, "a layer of a chart")?;
        let mut ways = Way::ALL.iter().filter(|way| table.contains_key(way.key()));
        let (Some(way), None) = (ways.next(), ways.next()) else {
            let message = "each layer needs one of `line`, `bars`, `points` and `band`";
            return Err(self.wrong(span, message));
        };
        let columns = match (way, table.get(way.key())) {
            (Way::Band, Some(item)) => {
                let both = item.as_array().into_iter().flatten();
                let both: Vec<_> = both.map(|name| name.as_str().map(str::to_owned)).collect();
                let both: Option<Vec<String>> = both.into_iter().collect();
                let message = "`band` needs two columns, like `[\"low\", \"high\"]`";
                let both = both.filter(|both| both.len() == 2);
                both.ok_or_else(|| self.wrong(item.span(), message))?
            }
            _ => self.text(table, way.key())?.into_iter().collect(),
        };
        let from = self.result(table, "from", |kind| {
            kind.is_table().then_some(()).ok_or("a table")
        })?;
        let from = from.ok_or_else(|| {
            let message = "each layer needs `from`, the result that has its numbers";
            self.wrong(span.clone(), message)
        })?;
        let colour = self.text(table, "colour")?;
        if let Some(colour) = &colour
            && !COLOURS.contains(&&colour[..])
        {
            let at = table.get("colour").and_then(Item::span);
            let message = format!(
                "there is no colour `{}` here. Use {}",
                visible(colour),
                list(COLOURS)
            );
            return Err(self.wrong(at, message));
        }
        Ok(Layer {
            way: *way,
            columns,
            from,
            name: self.text(table, "name")?,
            colour,
            line: span.map_or(1, |span| line_at(self.text, span.start)),
        })
    }

    /// The name of a result that is there and of the right kind. `fits` gives what it should
    /// have been.
    fn result(
        &self,
        table: &dyn TableLike,
        key: &str,
        fits: impl Fn(&Type) -> Result<(), &'static str>,
    ) -> Result<Option<String>, Mistake> {
        let Some(name) = self.text(table, key)? else {
            return Ok(None);
        };
        let Some(results) = self.results else {
            return Ok(Some(name));
        };
        let wrong = |message: String| self.wrong(table.get(key).and_then(Item::span), message);
        let kind = find(results, &name).map_err(&wrong)?;
        fits(kind).map_err(|wanted| {
            let is = kind.describe();
            wrong(format!(
                "`{}` is {is}, and this needs {wanted}",
                visible(&name)
            ))
        })?;
        Ok(Some(name))
    }
}

impl Shows {
    /// Every result that the card names, for whoever has to know what it needs.
    pub fn results(&self) -> Vec<&str> {
        let style = match &self.style {
            Some(Style::Named(name)) => Some(name),
            _ => None,
        };
        let alone = [&self.value, &self.picture, &self.table].into_iter();
        let alone = alone.filter_map(Option::as_ref).chain(style);
        let layers = self.draw.iter().map(|layer| &layer.from);
        let mut all: Vec<&str> = layers.chain(alone).map(String::as_str).collect();
        if let Some(show) = &self.show {
            all.extend(show.results().map(|(_, name)| name));
        }
        all
    }

    fn is_empty(&self) -> bool {
        let names = [&self.value, &self.picture, &self.table, &self.text];
        self.draw.is_empty() && self.show.is_none() && names.iter().all(|name| name.is_none())
    }
}

fn is_picture(kind: &Type) -> bool {
    let endings = ["png", "jpg", "jpeg", "gif", "webp", "svg"];
    matches!(kind, Type::File(ending) if endings.contains(&&ending[..]))
}

/// What kind of result this is. The name of a step alone is enough if it gives one.
fn find<'a>(results: &'a Results, name: &str) -> Result<&'a Type, String> {
    let (step, result) = match name.split_once('.') {
        Some((step, result)) => (step, Some(result)),
        None => (name, None),
    };
    let with_help = |message: String, meant: Option<String>| match meant {
        Some(meant) => format!("{message}. {}", did_you_mean(&meant)),
        None => message,
    };
    let gives = results.get(step).ok_or_else(|| {
        let meant = similar(step, results.keys().map(|step| &step[..]));
        let meant = meant.map(|step| match result {
            Some(result) => format!("{step}.{result}"),
            None => step.to_owned(),
        });
        with_help(format!("there is no step `{}`", visible(step)), meant)
    })?;
    let all = || gives.keys().map(|result| format!("{step}.{result}"));
    match (result, gives.len()) {
        (Some(result), _) => gives.get(result).ok_or_else(|| {
            let meant = similar(result, gives.keys().map(|result| &result[..]));
            let meant = meant.map(|result| format!("{step}.{result}"));
            let message = format!("`{step}` gives no result `{}`", visible(result));
            with_help(message, meant)
        }),
        (None, 1) => Ok(gives.values().next().expect("one")),
        (None, 0) => Err(format!("`{step}` gives no result")),
        (None, _) => {
            let all: Vec<String> = all().collect();
            let all: Vec<&str> = all.iter().map(|name| &name[..]).collect();
            Err(format!(
                "`{step}` gives several results. Name one of {}",
                list(&all)
            ))
        }
    }
}

fn list(names: &[&str]) -> String {
    let quoted: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => quoted.concat(),
    }
}
