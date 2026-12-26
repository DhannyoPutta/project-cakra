//! How long the values can become that the functions from the list in `sample.rs` make. A
//! short query can double a text again and again, and the memory would be full before
//! anybody allowed that query.

use serde_json::Value;

use super::guess::text;

/// Bytes of a value: on average, and for the longest one.
#[derive(Debug, Clone, Copy)]
pub(super) struct Size {
    pub mean: f64,
    pub most: f64,
}

impl Size {
    /// A number, a date, a code such as `md5`, or a yes or no, also if it is written as a text.
    pub const SMALL: Self = Self {
        mean: 8.0,
        most: 64.0,
    };
    pub const NOTHING: Self = Self {
        mean: 0.0,
        most: 0.0,
    };

    pub fn of(bytes: usize) -> Self {
        let bytes = bytes as f64;
        Self {
            mean: bytes,
            most: bytes,
        }
    }

    /// One after the other.
    pub fn and(self, other: Self) -> Self {
        Self {
            mean: self.mean + other.mean,
            most: self.most + other.most,
        }
    }

    /// One of them, and nobody knows which.
    pub fn or(self, other: Self) -> Self {
        Self {
            mean: self.mean.max(other.mean),
            most: self.most.max(other.most),
        }
    }

    fn times(self, times: f64) -> Self {
        Self {
            mean: self.mean * times,
            most: self.most * times,
        }
    }
}

/// All of them one after the other, with what a list or JSON writes around each.
pub(super) fn together(all: impl IntoIterator<Item = Size>) -> Size {
    let each = all.into_iter().map(|one| one.and(Size::of(16)));
    each.fold(Size::NOTHING, Size::and)
}

/// The largest of them, which can be a number too.
pub(super) fn either(all: impl IntoIterator<Item = Size>) -> Size {
    all.into_iter().fold(Size::SMALL, Size::or)
}

/// What a function gives. `trees` are its arguments, and `given` how long they are. `None` if
/// nobody can tell. A new function on the list in `sample.rs` also needs a line here, if it
/// can give more bytes than the longest of its arguments.
pub(super) fn made(name: &str, trees: &[&Value], given: &[Size]) -> Option<Size> {
    let all = || together(given.iter().copied());
    let first = given.first().copied().unwrap_or(Size::NOTHING);
    let written = |place: usize| trees.get(place).and_then(|one| text(one));
    let size = match name {
        "length" | "len" | "strlen" | "char_length" | "character_length" | "bit_length"
        | "octet_length" | "array_length" | "json_valid" | "hash" | "md5" | "sha1" | "sha256"
        | "contains" | "prefix" | "suffix" | "starts_with" | "ends_with" | "instr" | "strpos"
        | "position" | "ascii" | "unicode" | "ord" | "list_contains" | "regexp_matches"
        | "regexp_full_match" | "~~" | "!~~" | "~~*" | "!~~*" | "^@" => Size::SMALL,
        "||" | "concat" => all(),
        // The first one comes between all others.
        "concat_ws" => all().and(first.times(given.len() as f64)),
        // As a text, each quote in them gets a sign before it.
        "row" | "struct_pack" | "list_value" => all().times(2.0),
        // One byte can become `\u0001`.
        "to_json" | "json_array" => all().times(6.0),
        "hex" | "to_hex" => first.times(2.0),
        // `%C3` for a byte.
        "url_encode" => first.times(3.0),
        // `\xC3` for a byte, as soon as it is a text again.
        "encode" => first.times(4.0),
        // The longest letter has four bytes.
        "translate" => first.times(4.0),
        // Each letter can become a text of its own, and DuckDB needs 16 bytes for one.
        "string_split" | "str_split" | "split" | "string_to_array" => {
            first.times(17.0).and(Size::of(32))
        }
        // `%c` becomes a whole date. Which one is the format depends on the types.
        "strftime" => all().times(16.0),
        "replace" => {
            let (old, new) = (written(1)?.len() as f64, written(2)?.len() as f64);
            first.times((new / old.max(1.0)).max(1.0))
        }
        // At each letter it can put the new text, and what was found for each `\0` in it. The
        // letters that were found are not more than there are.
        "regexp_replace" => {
            let new = written(2)?;
            let copies = new.matches('\\').count();
            let times = (1 + copies + new.len()) as f64;
            first.times(times).and(Size::of(new.len()))
        }
        // With a list of names, each pair of brackets gives a text.
        "regexp_extract" if trees.get(2).is_some_and(|one| one["class"] != "CONSTANT") => {
            first.times(written(1)?.len() as f64)
        }
        // A list of places or a `*` can give the same part many times.
        "json_extract"
        | "json_extract_string"
        | "json_value"
        | "json_type"
        | "json_array_length"
        | "->"
        | "->>"
            if trees.len() > 1 =>
        {
            let is_one = written(1).is_some_and(|path| !path.contains('*'));
            is_one.then_some(first)?
        }
        _ => either(given.iter().copied()),
    };
    Some(size.or(Size::SMALL))
}
