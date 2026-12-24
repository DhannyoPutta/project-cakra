//! What a tool answers: short JSON whose parts keep their order. Every text from data,
//! files or errors becomes harmless here, and what is too long is cut and says so.

use cakrawala_engine::approval::visible;
use serde::ser::{Serialize, SerializeMap, Serializer};

/// The longest answer, in characters. Agents pay for each one, and some of their
/// programs cut long answers themselves, without saying where.
pub const LONGEST: usize = 8000;

/// The longest text that comes from data, files or errors.
const LONGEST_TEXT: usize = 200;

/// A part with no more names than this is not a list in disguise, so it stays whole.
const FEW: usize = 2;

/// `serde_json` has a type like this, but it sorts the names.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Text(String),
    /// A file of the project, exactly as it is. The only text that can be long.
    Code(String),
    Number(usize),
    Bool(bool),
    /// A value from the data that is a number, or nothing.
    Value(serde_json::Value),
    List(Vec<Json>),
    Map(Map),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Map(Vec<(String, Json)>);

#[derive(Debug)]
pub struct Answer {
    /// The agent can do something about it, and the answer says what.
    pub is_error: bool,
    pub parts: Map,
}

/// Text that somebody else wrote. It stays on one line, and nobody can hide anything
/// in it.
pub fn text(text: &str) -> Json {
    short(&without_secrets(text), LONGEST_TEXT)
}

/// A value from a table. The agent works with it, so whatever is left out has a mark.
pub fn cell(text: &str, longest: usize) -> Json {
    short(&without_passwords(text), longest)
}

fn short(text: &str, longest: usize) -> Json {
    let one_line = text.replace(['\n', '\r', '\t'], " ");
    let shown = visible(one_line.trim());
    Json::Text(match shown.char_indices().nth(longest - 1) {
        Some((end, last)) if end + last.len_utf8() < shown.len() => format!("{}…", &shown[..end]),
        _ => shown,
    })
}

/// Our own words. A command in there needs its whole path, so nothing is cut.
pub fn said(text: impl AsRef<str>) -> Json {
    Json::Text(visible(text.as_ref()))
}

/// Addresses can have a password in front, or a key behind the question mark.
fn without_secrets(text: &str) -> String {
    // There can be one address inside another one.
    let text = without_passwords(text);
    let mut rest = &text[..];
    let mut shown = String::new();
    while let Some(start) = rest.find("://") {
        let (before, after) = rest.split_at(start + 3);
        shown += before;
        let ends = |c: char| c.is_whitespace() || "\"'`<>)".contains(c);
        let (address, others) = after.split_at(after.find(ends).unwrap_or(after.len()));
        let host = address.split('/').next().unwrap_or_default();
        let user = match host.contains('@') {
            true => host.rfind('@'),
            // A password with a slash in it.
            false if host.contains(':') => address.rfind('@'),
            false => None,
        };
        let address = user.map_or(address, |end| &address[end + 1..]);
        match address.split_once('?') {
            Some((address, _)) => shown += &format!("{address}?…"),
            None => shown += address,
        }
        rest = others;
    }
    shown + rest
}

/// The same text with `…` for each name and password in front of an address. Everything
/// else stays, also what only looks like that, such as `https://a.b:80/@joe`.
fn without_passwords(text: &str) -> String {
    // The engine reads one character more than is shown, and not the rest.
    let is_cut = text.chars().count() > LONGEST_TEXT;
    let mut rest = text;
    let mut shown = String::new();
    while let Some(start) = rest.find("://") {
        let (before, after) = rest.split_at(start + 3);
        shown += before;
        let ends = |c: char| c.is_whitespace() || "\"'`<>)".contains(c);
        let address = after.split(ends).next().unwrap_or_default();
        let host = address.split(['/', '?', '#']).next().unwrap_or_default();
        let is_port = |port: &str| port.bytes().all(|byte| byte.is_ascii_digit());
        let port = host.rsplit_once(':').filter(|_| !host.starts_with('['));
        let end = match (host.rfind('@'), port) {
            (Some(end), _) => host[..end].contains(':').then_some(end),
            // A password with one of these signs in it.
            (None, Some((_, port))) if !is_port(port) => address.rfind('@'),
            _ => None,
        };
        let is_last = is_cut && address.len() == after.len();
        rest = match end {
            // Its `@` can be in the rest.
            None if is_last && port.is_some_and(|(_, port)| !is_port(port) || host == address) => {
                shown.push('…');
                ""
            }
            Some(end) => {
                shown.push('…');
                &after[end..]
            }
            // There can be another address inside.
            None => after,
        };
    }
    shown + rest
}

impl Map {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with(mut self, name: &str, value: impl Into<Json>) -> Self {
        self.0.push((name.to_owned(), value.into()));
        self
    }

    /// Only if there is something to say.
    #[must_use]
    pub fn with_some(self, name: &str, value: Option<impl Into<Json>>) -> Self {
        match value {
            Some(value) => self.with(name, value),
            None => self,
        }
    }

    #[must_use]
    pub fn with_list(self, name: &str, items: Vec<Json>) -> Self {
        match items.is_empty() {
            true => self,
            false => self.with(name, Json::List(items)),
        }
    }

    /// Everything of the other one comes after what is here already.
    #[must_use]
    pub fn and(mut self, other: Self) -> Self {
        self.0.extend(other.0);
        self
    }

    /// As JSON, and cut until it fits.
    pub fn into_text(mut self) -> String {
        loop {
            let text = json(&self);
            let excess = text.chars().count().saturating_sub(LONGEST);
            let largest = self.largest();
            if excess == 0 || largest == 0 {
                return text;
            }
            self.shorten(largest, excess);
        }
    }

    /// The size of the largest list or code that can still get shorter.
    fn largest(&self) -> usize {
        let sizes = self.0.iter().map(|(_, value)| match value {
            Json::Code(code) if !code.is_empty() => length(value),
            Json::List(items) if items.len() > 1 => length(value),
            Json::List(items) => items.iter().map(inside).max().unwrap_or(0),
            // Only when everything in there is as short as it gets.
            Json::Map(map) if map.0.len() > FEW && map.largest() == 0 => length(value),
            value => inside(value),
        });
        sizes.max().unwrap_or(0)
    }

    /// Cuts the first one of that size, and says how much is gone.
    fn shorten(&mut self, size: usize, excess: usize) -> bool {
        let lists = self
            .0
            .iter()
            .filter(|(_, value)| matches!(value, Json::List(_)));
        let has_one_list = lists.count() == 1;
        for index in 0..self.0.len() {
            let (name, value) = &mut self.0[index];
            let is_it = length(value) == size;
            let (gone, note) = match value {
                Json::Code(code) if is_it && !code.is_empty() => {
                    let count = code.chars().count();
                    // The note needs room too.
                    let keep = count
                        .saturating_sub(excess + 40)
                        .max(count / 2)
                        .min(count - 1);
                    let end = code.char_indices().nth(keep).map_or(0, |(end, _)| end);
                    code.truncate(end);
                    (count - keep, format!("{name}_left_out"))
                }
                Json::List(items) if is_it && items.len() > 1 => {
                    let before = items.len();
                    let mut freed = 0;
                    while items.len() > 1 && freed < excess + 40 {
                        freed += items.pop().map_or(0, |item| length(&item) + 1);
                    }
                    let note = match has_one_list {
                        true => "more".to_owned(),
                        false => format!("more_{name}"),
                    };
                    (before - items.len(), note)
                }
                Json::List(items) => {
                    let mut maps = items.iter_mut().filter_map(Json::as_map);
                    if maps.any(|map| map.shorten(size, excess)) {
                        return true;
                    }
                    continue;
                }
                Json::Map(map) if is_it && map.0.len() > FEW && map.largest() == 0 => {
                    let before = map.0.len();
                    let mut freed = 0;
                    while map.0.len() > FEW && freed < excess + 40 {
                        freed += map
                            .0
                            .pop()
                            .map_or(0, |(name, value)| name.chars().count() + length(&value) + 4);
                    }
                    (before - map.0.len(), format!("more_{name}"))
                }
                Json::Map(map) => {
                    if map.shorten(size, excess) {
                        return true;
                    }
                    continue;
                }
                _ => continue,
            };
            match self.0.iter_mut().find(|(name, _)| *name == note) {
                Some((_, Json::Number(before))) => *before += gone,
                _ => self.0.insert(index + 1, (note, Json::Number(gone))),
            }
            return true;
        }
        false
    }
}

fn inside(value: &Json) -> usize {
    match value {
        Json::Map(map) => map.largest(),
        Json::List(items) => items.iter().map(inside).max().unwrap_or(0),
        _ => 0,
    }
}

fn length(value: &Json) -> usize {
    json(value).chars().count()
}

fn json(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("text, numbers and lists are always JSON")
}

impl Json {
    /// How many characters it takes in an answer.
    pub fn length(&self) -> usize {
        length(self)
    }

    fn as_map(&mut self) -> Option<&mut Map> {
        match self {
            Self::Map(map) => Some(map),
            _ => None,
        }
    }
}

impl From<Map> for Json {
    fn from(map: Map) -> Self {
        Self::Map(map)
    }
}

impl From<bool> for Json {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<u64> for Json {
    fn from(number: u64) -> Self {
        Self::Value(number.into())
    }
}

impl From<usize> for Json {
    fn from(value: usize) -> Self {
        Self::Number(value)
    }
}

impl From<Vec<Json>> for Json {
    fn from(items: Vec<Json>) -> Self {
        Self::List(items)
    }
}

impl Serialize for Json {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Text(text) | Self::Code(text) => to.serialize_str(text),
            Self::Number(number) => number.serialize(to),
            Self::Bool(value) => to.serialize_bool(*value),
            Self::Value(value) => value.serialize(to),
            Self::List(items) => items.serialize(to),
            Self::Map(map) => map.serialize(to),
        }
    }
}

impl Serialize for Map {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let mut map = to.serialize_map(Some(self.0.len()))?;
        for (name, value) in &self.0 {
            map.serialize_entry(name, value)?;
        }
        map.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_in_addresses_are_left_out() {
        for (written, expected) in [
            ("no address", "no address"),
            ("https://a.b/c.csv", "https://a.b/c.csv"),
            ("https://u:p@a.b/c.csv", "https://a.b/c.csv"),
            ("https://u:p/q@a.b/c.csv", "https://a.b/c.csv"),
            ("https://u:p?q@a.b/c.csv", "https://a.b/c.csv"),
            ("s3://a/b@c.csv", "s3://a/b@c.csv"),
            ("https://a.b/https://u:p@c.d", "https://a.b/https://…@c.d"),
            (
                "\"https://a.b/c?key=1\" and http://u:p@x.y failed",
                "\"https://a.b/c?…\" and http://x.y failed",
            ),
        ] {
            assert_eq!(without_secrets(written), expected);
        }
    }

    /// Of a long value, nobody reads the rest, and the `@` can be there.
    #[test]
    fn a_password_at_the_end_of_a_cut_value_is_left_out() {
        for start in ["https://u:hunt", "https://u:12", "https://u:hunt/er"] {
            let around = "x".repeat(LONGEST_TEXT + 1 - start.len());
            let Json::Text(shown) = cell(&format!("{around}{start}"), LONGEST_TEXT) else {
                panic!("no text");
            };
            assert!(!shown.contains("u:"), "{shown}");
        }
        let whole = "http://host:x";
        assert_eq!(cell(whole, LONGEST_TEXT), Json::Text(whole.to_owned()));
    }

    #[test]
    fn a_text_of_others_is_short_and_harmless() {
        assert_eq!(
            text("a\u{1b}[2J\nb"),
            Json::Text(r"a\u{1b}[2J b".to_owned())
        );
        assert_eq!(text(&"é".repeat(200)), Json::Text("é".repeat(200)));
        let cut = format!("{}…", "é".repeat(199));
        assert_eq!(text(&"é".repeat(201)), Json::Text(cut));
    }

    #[test]
    fn the_longest_list_is_cut_first_and_counts_what_is_gone() {
        let items = |count| vec![said("x".repeat(20)); count];
        let map = Map::new()
            .with("few", items(3))
            .with("in", Map::new().with("many", items(1000)));
        let text = map.into_text();
        let value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        assert_eq!(value["few"].as_array().map(Vec::len), Some(3));
        let left = value["in"]["many"].as_array().map_or(0, Vec::len);
        assert_eq!(value["in"]["more"], 1000 - left);
        assert!((7000..=LONGEST).contains(&text.chars().count()), "{left}");

        // Many inputs with a few columns each.
        let mut inputs = Map::new();
        for input in 0..500 {
            inputs = inputs.with(&format!("i{input}"), Map::new().with("columns", items(3)));
        }
        let text = Map::new().with("inputs", inputs).into_text();
        let value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        assert!(value["more_inputs"].is_number());
        assert!((6000..=LONGEST).contains(&text.chars().count()), "{text}");
    }
}
