//! Changes views for the board. Only what changes is written again, so comments and the way
//! somebody writes stay.

use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::Path;

use serde::Deserialize;
use serde_json::{Map, Value as Json};
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, TableLike, Value};

use super::{
    CARD, ENDING, FOLDER, KEYS, Layer, MOST_VIEWS, PART, Results, STYLE, Shows, Style, TITLE, View,
    Way, all, names, read,
};
use crate::edit::draft;
use crate::files::is_device;
use crate::parts::{self, Given, Show};
use crate::proposal::side::with_ends_of;
use crate::store::{if_exists, refuse_link};

/// The longest name of a file made from a title.
const LONGEST_NAME: usize = 40;

/// One thing that somebody did on the board. `version` is the one that they saw.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    AddView {
        title: String,
    },
    DeleteView {
        view: String,
        version: String,
    },
    AddCard {
        view: String,
        shows: Shows,
    },
    /// `at` counts the cards from 0.
    SetCard {
        view: String,
        version: String,
        at: usize,
        shows: Shows,
    },
    DeleteCard {
        view: String,
        version: String,
        at: usize,
    },
}

/// Does it, or says why nothing is different. Gives the name of the view.
pub fn change(
    project: &Path,
    change: &Change,
    results: Option<&Results>,
) -> Result<String, String> {
    match change {
        Change::AddView { title } => add_view(project, title.trim()),
        Change::DeleteView { view, version } => {
            let (_, old) = open(project, view, Some(version))?;
            let now = View::read(view, &old, None);
            // It can have cards that were not read.
            if now.mistake.is_some() {
                return Err(MISTAKE.to_owned());
            }
            if !now.cards.is_empty() {
                return Err("This view still has cards. Delete them first".to_owned());
            }
            let path = path_of(project, view);
            fs::remove_file(path).map_err(|error| format!("Could not delete it: {error}"))?;
            // Only if it is empty.
            let _ = fs::remove_dir(project.join(FOLDER));
            Ok(view.clone())
        }
        Change::AddCard { view, shows } => {
            let (mut file, old) = open(project, view, None)?;
            let cards = cards_of(&mut file)?;
            let at = cards.len();
            let mut card = Table::new();
            card.decor_mut().set_prefix("\n");
            fill(&mut card, &Shows::default(), shows);
            cards.push(card);
            save(project, view, &old, &file, Some(at), results)
        }
        Change::SetCard {
            view,
            version,
            at,
            shows,
        } => {
            let (mut file, old) = open(project, view, Some(version))?;
            let before = View::read(view, &old, None);
            let before = before.cards.get(*at).ok_or(NO_CARD)?;
            if before.mistake.is_some() {
                return Err("This card has a mistake. Correct it in the file first".to_owned());
            }
            let card = cards_of(&mut file)?.get_mut(*at).ok_or(NO_CARD)?;
            fill(card, &before.shows, shows);
            save(project, view, &old, &file, Some(*at), results)
        }
        Change::DeleteCard { view, version, at } => {
            let (mut file, old) = open(project, view, Some(version))?;
            let cards = cards_of(&mut file)?;
            if *at >= cards.len() {
                return Err(NO_CARD.to_owned());
            }
            cards.remove(*at);
            save(project, view, &old, &file, None, results)
        }
    }
}

const NO_CARD: &str = "This card is not there any more";
const MISTAKE: &str = "This view has a mistake. Correct it in the file first";

/// Lets views go along when a step gets another name. Those that cannot be read stay as they
/// are, and say that there is no such step. One that cannot be written holds up no other.
pub fn rename(project: &Path, old: &str, new: &str) -> Result<(), String> {
    let mut trouble = Ok(());
    for View { name, mistake, .. } in all(project, None) {
        let Ok((mut file, text)) = open(project, &name, None) else {
            continue;
        };
        if mistake.is_some() {
            continue;
        }
        let mut is_new = false;
        for card in cards_of(&mut file)?.iter_mut() {
            is_new |= rename_in(card, old, new);
        }
        if is_new {
            trouble = trouble.and(write(project, &name, &text, &file));
        }
    }
    trouble
}

/// The same for the text of one card, if it is different then.
pub(crate) fn rename_card(text: &str, old: &str, new: &str) -> Option<String> {
    let mut card = text.parse::<DocumentMut>().ok()?;
    let is_new = super::card(text, None).mistake.is_none() && rename_in(&mut card, old, new);
    is_new.then(|| card.to_string())
}

fn rename_in(card: &mut Table, old: &str, new: &str) -> bool {
    let renamed = |name: &str| {
        let rest = name.strip_prefix(old)?;
        (rest.is_empty() || rest.starts_with('.')).then(|| format!("{new}{rest}"))
    };
    let mut is_new = false;
    let mut change = |value: &mut Value| {
        if let Some(name) = value.as_str().and_then(renamed) {
            replace(value, name.into());
            is_new = true;
        }
    };
    for key in ["value", "picture", "table", STYLE] {
        card.get_mut(key)
            .and_then(Item::as_value_mut)
            .map(&mut change);
    }
    if let Some(show) = card.get_mut("show").and_then(Item::as_table_like_mut) {
        let part = show.get(PART).and_then(Item::as_str).and_then(parts::find);
        for setting in part.map_or(&[][..], |part| part.settings) {
            if setting.takes.is_result() {
                let name = show.get_mut(setting.name).and_then(Item::as_value_mut);
                name.map(&mut change);
            }
        }
    }
    let layers = card.get_mut("draw").and_then(Item::as_array_mut);
    for layer in layers.into_iter().flat_map(Array::iter_mut) {
        let layer = layer.as_inline_table_mut();
        layer
            .and_then(|layer| layer.get_mut("from"))
            .map(&mut change);
    }
    is_new
}

/// The text of one card, with what is different written into the old one.
pub fn write_card(old: &str, shows: &Shows, results: Option<&Results>) -> Result<String, String> {
    let before = super::card(old, None);
    if before.mistake.is_some() && !old.trim().is_empty() {
        return Err("This card has a mistake. Correct it in the text first".to_owned());
    }
    let file = old.parse::<DocumentMut>();
    let mut file = file.map_err(|error| sentence(error.message()))?;
    fill(&mut file, &before.shows, shows);
    let new = file.to_string();
    match super::card(&new, results).mistake {
        Some(mistake) => Err(sentence(&mistake.message)),
        None => Ok(new),
    }
}

fn path_of(project: &Path, view: &str) -> std::path::PathBuf {
    project.join(FOLDER).join(format!("{view}{ENDING}"))
}

/// The file of a view that is there. The name came from the page, so it is only used if it is
/// one of those that were listed.
fn open(
    project: &Path,
    view: &str,
    version: Option<&str>,
) -> Result<(DocumentMut, String), String> {
    // A link is listed too, as a mistake with the name of the folder.
    let is_link = refuse_link(&project.join(FOLDER)).is_err();
    let is_there = all(project, None).iter().any(|one| one.name == view);
    if is_link || !is_there || !is_plain(view) {
        return Err("This view is not there any more".to_owned());
    }
    let text = read(project, FOLDER, view)?;
    if version.is_some_and(|version| version != super::version_of(&text)) {
        return Err(
            "Somebody changed this view in the meantime. Look at it again first".to_owned(),
        );
    }
    let file = text.parse::<DocumentMut>();
    let file = file.map_err(|_| MISTAKE.to_owned())?;
    Ok((file, text))
}

/// Whether it can be a part of a path and is what it looks like.
fn is_plain(view: &str) -> bool {
    let is_fine = |c: char| !matches!(c, '/' | '\\' | ':') && !c.is_control();
    crate::approval::visible(view) == view && view.chars().all(is_fine)
}

fn cards_of(file: &mut DocumentMut) -> Result<&mut ArrayOfTables, String> {
    let cards = file
        .entry(CARD)
        .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
    let cards = cards.as_array_of_tables_mut();
    cards.ok_or_else(|| MISTAKE.to_owned())
}

/// Checks the card that is new, if there is one, and only then writes.
fn save(
    project: &Path,
    view: &str,
    old: &str,
    file: &DocumentMut,
    at: Option<usize>,
    results: Option<&Results>,
) -> Result<String, String> {
    let new = View::read(view, &file.to_string(), results);
    if let Some(mistake) = new.mistake {
        return Err(sentence(&mistake.message));
    }
    if let Some(at) = at {
        let card = new.cards.get(at);
        // The reader stops there.
        let card = card.ok_or("There are too many cards in this view. Make another view")?;
        if let Some(mistake) = &card.mistake {
            return Err(sentence(&mistake.message));
        }
    }
    write(project, view, old, file)?;
    Ok(view.to_owned())
}

pub(super) fn sentence(message: &str) -> String {
    let mut letters = message.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

fn write(project: &Path, view: &str, old: &str, file: &DocumentMut) -> Result<(), String> {
    let path = path_of(project, view);
    let trouble = |error| format!("Could not write `{FOLDER}/{view}{ENDING}`: {error}");
    let draft = draft(&path, &with_ends_of(old, file.to_string())).map_err(trouble)?;
    // The disk can have taken its time.
    if read(project, FOLDER, view)? != old {
        return Err(
            "Somebody changed this view in the meantime. Look at it again first".to_owned(),
        );
    }
    draft.persist(&path).map_err(|error| trouble(error.error))?;
    Ok(())
}

fn add_view(project: &Path, title: &str) -> Result<String, String> {
    if title.is_empty() {
        return Err("A view needs a title".to_owned());
    }
    let folder = project.join(FOLDER);
    let trouble = |error| format!("Could not write in `{FOLDER}`: {error}");
    if if_exists(refuse_link(&folder)).map_err(trouble)?.is_none() {
        fs::create_dir(&folder).map_err(trouble)?;
    }
    // One more would be shown nowhere.
    if names(&folder, MOST_VIEWS).count() >= MOST_VIEWS {
        return Err(format!(
            "A project can have {MOST_VIEWS} views. Delete one first"
        ));
    }
    let mut file = DocumentMut::new();
    file[TITLE] = title.into();
    let name = name_of(title, "view");
    new_file(&folder, &name, &file.to_string()).map_err(trouble)
}

/// Writes a file that is not there yet, with a number if its name is taken. Gives its name.
pub(super) fn new_file(folder: &Path, name: &str, text: &str) -> std::io::Result<String> {
    for number in 1.. {
        let name = match number {
            1 => name.to_owned(),
            number => format!("{name}_{number}"),
        };
        match File::create_new(folder.join(format!("{name}{ENDING}"))) {
            Ok(mut new) => {
                new.write_all(text.as_bytes())?;
                return Ok(name);
            }
            // Of any kind, also a link.
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    unreachable!("the numbers do not end")
}

/// The name of the file for a title, such as `this_week_at_the_cafe`. `what` it is stands in for
/// a title without any letters.
pub(super) fn name_of(title: &str, what: &str) -> String {
    let mut name = String::new();
    for c in title.chars().flat_map(char::to_lowercase) {
        match c {
            'a'..='z' | '0'..='9' => name.push(c),
            'à'..='å' => name.push('a'),
            'æ' => name.push_str("ae"),
            'ç' => name.push('c'),
            'è'..='ë' => name.push('e'),
            'ì'..='ï' => name.push('i'),
            'ñ' => name.push('n'),
            'ò'..='ö' | 'ø' => name.push('o'),
            'ù'..='ü' => name.push('u'),
            'ý' | 'ÿ' => name.push('y'),
            'ß' => name.push_str("ss"),
            _ if name.is_empty() || name.ends_with('_') => {}
            _ => name.push('_'),
        }
        if name.len() >= LONGEST_NAME {
            break;
        }
    }
    let name = name.trim_end_matches('_');
    match name {
        "" => what.to_owned(),
        name if is_device(name) => format!("{name}_{what}"),
        name => name.to_owned(),
    }
}

/// Writes into the card what is different.
fn fill(card: &mut Table, old: &Shows, new: &Shows) {
    let is_done = card
        .get_mut("draw")
        .and_then(Item::as_array_mut)
        .is_some_and(|place| fill_layers(place, &old.draw, &new.draw));
    let is_shown = card
        .get_mut("show")
        .and_then(Item::as_table_like_mut)
        .is_some_and(|place| fill_show(place, old.show.as_ref(), new.show.as_ref()));
    if old.style != new.style {
        fill_style(card, old.style.as_ref(), new.style.as_ref());
    }
    let (old, new) = (values(old), values(new));
    let mut is_longer = false;
    for ((key, old), (_, new)) in old.into_iter().zip(new) {
        if (key == "draw" && is_done) || (key == "show" && is_shown) {
            continue;
        }
        if old.as_ref().map(ToString::to_string) == new.as_ref().map(ToString::to_string) {
            continue;
        }
        match (new, card.get_mut(key).and_then(Item::as_value_mut)) {
            (Some(new), Some(place)) => replace(place, new),
            (Some(new), None) => {
                card.insert(key, new.into());
                is_longer = true;
            }
            (None, _) => drop(card.remove(key)),
        }
    }
    if is_longer {
        let place = |key: &str| KEYS.iter().position(|one| *one == key);
        card.sort_values_by(|one, _, other, _| place(one.get()).cmp(&place(other.get())));
    }
}

/// A comment behind the old one stays.
fn replace(place: &mut Value, mut new: Value) {
    *new.decor_mut() = place.decor().clone();
    *place = new;
}

fn values(shows: &Shows) -> Vec<(&'static str, Option<Value>)> {
    let text = |text: &Option<String>| {
        let text = text.as_deref().map(str::trim);
        text.filter(|text| !text.is_empty()).map(Value::from)
    };
    let rows = shows.rows.and_then(|rows| i64::try_from(rows).ok());
    // The style has its own way.
    let keys = KEYS.iter().filter(|key| **key != STYLE);
    keys.map(|key| {
        let value = match *key {
            TITLE => text(&shows.title),
            "value" => text(&shows.value),
            "note" => text(&shows.note),
            "across" => text(&shows.across),
            "draw" => (!shows.draw.is_empty()).then(|| layers(&shows.draw)),
            "show" => shows
                .show
                .as_ref()
                .map(|show| Value::InlineTable(show_of(show))),
            "picture" => text(&shows.picture),
            "table" => text(&shows.table),
            "rows" => rows.map(Value::from),
            "text" => text(&shows.text),
            other => unreachable!("`{other}` is written nowhere"),
        };
        (*key, value)
    })
    .collect()
}

fn fill_style(card: &mut Table, old: Option<&Style>, new: Option<&Style>) {
    if let (Some(Style::Own(old)), Some(Style::Own(new))) = (old, new)
        && let Some(place) = card.get_mut(STYLE).and_then(Item::as_table_like_mut)
    {
        fill_table(place, old, new);
        return;
    }
    // Also what was a table and is a name now has another place in the file.
    card.remove(STYLE);
    match new {
        Some(Style::Named(name)) => drop(card.insert(STYLE, name.trim().into())),
        Some(Style::Own(own)) if !own.is_empty() => {
            let mut table = Table::new();
            fill_table(&mut table, &Map::new(), own);
            table.decor_mut().set_prefix("\n");
            card.insert(STYLE, Item::Table(table));
        }
        _ => {}
    }
}

/// Writes only what is different, also in the tables inside.
fn fill_table(place: &mut dyn TableLike, old: &Map<String, Json>, new: &Map<String, Json>) {
    for key in old.keys().filter(|key| !new.contains_key(*key)) {
        place.remove(key);
    }
    for (key, value) in new {
        let before = old.get(key);
        if before == Some(value) {
            continue;
        }
        let now = place.get_mut(key);
        if let (Some(Json::Object(before)), Json::Object(value)) = (before, value)
            && let Some(inner) = now.and_then(Item::as_table_like_mut)
        {
            fill_table(inner, before, value);
            continue;
        }
        let Some(value) = toml_of(value) else {
            continue;
        };
        match place.get_mut(key) {
            Some(Item::Value(now)) => replace(now, value),
            Some(now) => *now = Item::Value(value),
            None => drop(place.insert(key, Item::Value(value))),
        }
    }
}

/// Nothing for `null`, which TOML does not have.
fn toml_of(value: &Json) -> Option<Value> {
    Some(match value {
        Json::Null => return None,
        Json::Bool(yes) => (*yes).into(),
        Json::Number(number) => value_of(&Given::Number(number.as_f64()?)),
        Json::String(text) => text.as_str().into(),
        Json::Array(all) => Value::Array(all.iter().filter_map(toml_of).collect()),
        Json::Object(all) => {
            let mut table = InlineTable::new();
            for (key, value) in all {
                if let Some(value) = toml_of(value) {
                    table.insert(key, value);
                }
            }
            Value::InlineTable(table)
        }
    })
}

/// Changes only the settings that are different. Does nothing if it is another part now, or none.
fn fill_show(place: &mut dyn TableLike, old: Option<&Show>, new: Option<&Show>) -> bool {
    let (Some(old), Some(new)) = (old, new) else {
        return false;
    };
    if old.part != new.part {
        return false;
    }
    // What stands before the bracket stays there, whichever setting is the last one.
    let end = last_of(place).and_then(|last| {
        let end = last.decor().suffix().cloned();
        last.decor_mut().set_suffix("");
        end
    });
    let gone = old.settings.keys();
    for key in gone.filter(|key| !new.settings.contains_key(*key)) {
        place.remove(key);
    }
    for (key, given) in &new.settings {
        if old.settings.get(key) == Some(given) {
            continue;
        }
        match place.get_mut(key).and_then(Item::as_value_mut) {
            Some(now) => replace(now, value_of(given)),
            None => {
                place.insert(key, Item::Value(value_of(given).decorated(" ", "")));
            }
        }
    }
    if let (Some(last), Some(end)) = (last_of(place), end) {
        last.decor_mut().set_suffix(end);
    }
    true
}

fn last_of(place: &mut dyn TableLike) -> Option<&mut Value> {
    let (_, last) = place.iter_mut().last()?;
    last.as_value_mut()
}

/// The part first, and then its settings in the order of the list.
fn show_of(show: &Show) -> InlineTable {
    let mut table = InlineTable::new();
    table.insert(PART, (&show.part[..]).into());
    let settings = parts::find(&show.part).map_or(&[][..], |part| part.settings);
    for setting in settings {
        if let Some(given) = show.settings.get(setting.name) {
            table.insert(setting.name, value_of(given));
        }
    }
    table
}

fn value_of(given: &Given) -> Value {
    match given {
        Given::Yes(yes) => (*yes).into(),
        // As somebody writes it: 20 and not 20.0.
        Given::Number(number) if number.fract() == 0.0 && number.abs() < 1e15 => {
            (*number as i64).into()
        }
        Given::Number(number) => (*number).into(),
        Given::Text(text) => text.trim().into(),
    }
}

/// Changes only the layers that are different, so that comments stay. Does nothing if all of
/// them have to be written again.
fn fill_layers(place: &mut Array, old: &[Layer], new: &[Layer]) -> bool {
    let ends = |text: Option<&toml_edit::RawString>| {
        text.and_then(toml_edit::RawString::as_str)
            .is_some_and(|text| text.contains('\n'))
    };
    let is_in_lines =
        ends(Some(place.trailing())) || place.iter().any(|layer| ends(layer.decor().prefix()));
    let is_whole = place.len() == old.len() && !new.is_empty();
    if !is_whole || (!is_in_lines && old.len() != new.len()) {
        return false;
    }
    let mut old = old.to_vec();
    while old.len() > new.len() {
        // The first one that is not there any more.
        let at = old
            .iter()
            .zip(new)
            .position(|(old, new)| !is_same(old, new));
        let at = at.unwrap_or(new.len());
        old.remove(at);
        remove(place, at);
    }
    for (at, layer) in new.iter().enumerate() {
        match old.get(at) {
            Some(old) if is_same(old, layer) => {}
            Some(_) => {
                if let Some(one) = place.get_mut(at) {
                    fill_layer(one, layer);
                }
            }
            None => push(place, layer),
        }
    }
    true
}

/// Wherever they are in the file.
fn is_same(one: &Layer, other: &Layer) -> bool {
    let what = |layer: &Layer| table_of(layer).to_string();
    what(one) == what(other)
}

fn fill_layer(place: &mut Value, layer: &Layer) {
    let new = table_of(layer);
    let is_way = place
        .as_inline_table()
        .is_some_and(|old| old.contains_key(layer.way.key()));
    let Some(old) = place.as_inline_table_mut().filter(|_| is_way) else {
        return replace(place, Value::InlineTable(new));
    };
    for key in ["name", "colour"] {
        if !new.contains_key(key) {
            old.remove(key);
        }
    }
    for (key, value) in new {
        match old.get_mut(&key) {
            Some(now) if now.to_string().trim() == value.to_string().trim() => {}
            Some(now) => replace(now, value),
            None => {
                // The space before the bracket belongs to the last one.
                if let Some((_, last)) = old.iter_mut().last() {
                    last.decor_mut().set_suffix("");
                }
                old.insert(key, value.decorated(" ", " "));
            }
        }
    }
}

/// What stands behind a layer in its line belongs to the next one for TOML, and for people to
/// the layer.
fn remove(place: &mut Array, at: usize) {
    let text = |raw: Option<&toml_edit::RawString>| {
        let text = raw.and_then(toml_edit::RawString::as_str);
        text.unwrap_or_default().to_owned()
    };
    let gone = place.remove(at);
    let before = text(gone.decor().prefix());
    let behind = match place.get(at) {
        Some(next) => text(next.decor().prefix()),
        None => text(Some(place.trailing())),
    };
    let line = before.split('\n').next().unwrap_or_default();
    let rest = behind.find('\n').map_or("", |at| &behind[at..]);
    let both = format!("{line}{rest}");
    match place.get_mut(at) {
        Some(next) => next.decor_mut().set_prefix(both),
        None => place.set_trailing(both),
    }
}

/// Behind all others and their comments, in a line of its own.
fn push(place: &mut Array, layer: &Layer) {
    let before = place.trailing().as_str().unwrap_or_default().to_owned();
    let mut one = Value::InlineTable(table_of(layer));
    one.decor_mut()
        .set_prefix(format!("{}\n  ", before.trim_end()));
    place.push_formatted(one);
    place.set_trailing_comma(true);
    place.set_trailing("\n");
}

/// Each in a line of its own, so that Git shows a change of one as one line.
fn layers(layers: &[Layer]) -> Value {
    let mut all = Array::new();
    for layer in layers {
        let mut layer = Value::InlineTable(table_of(layer));
        layer.decor_mut().set_prefix("\n  ");
        all.push_formatted(layer);
    }
    all.set_trailing_comma(true);
    all.set_trailing("\n");
    Value::Array(all)
}

fn table_of(layer: &Layer) -> InlineTable {
    let mut table = InlineTable::new();
    let columns = layer.columns.iter().map(|column| &column[..]);
    let columns = match layer.way {
        Way::Band => Value::Array(columns.collect()),
        _ => columns.collect::<String>().into(),
    };
    table.insert(layer.way.key(), columns);
    table.insert("from", (&layer.from[..]).into());
    for (key, text) in [("name", &layer.name), ("colour", &layer.colour)] {
        let text = text.as_deref().map(str::trim);
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            table.insert(key, text.into());
        }
    }
    table
}
