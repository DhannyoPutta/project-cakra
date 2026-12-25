//! What a function makes of the texts that it gets: how long the new one is, and how
//! random it looks. Both decide how long saving takes.

use std::collections::HashSet;
use std::sync::OnceLock;

use duckdb::Connection;

use super::guess::SOME_NOISE;
use super::look::Stat;

/// The mean length of a word, with what is between two of them.
const WORD: f64 = 6.0;

/// How long a text is if nothing is known about it.
const SOME_BYTES: f64 = 16.0;

/// What a text takes in a list if it was there before, because then only a number is
/// written for it.
const KNOWN: f64 = 16.0;
/// Numbers that are the same or grow evenly are written this much shorter.
const SAME: f64 = 0.6;

pub(super) enum Written {
    /// Always as long, or so many times as long as before, and how random that looks.
    Code(fn(f64) -> f64, f64),
    /// A piece of it that can be short or everything.
    Piece,
    /// Its first or last letters. This argument says how many.
    Cut(usize),
    /// The whole text so many times.
    Repeated,
    /// Made as long as this argument says, or as this number if there is none.
    Filled(usize, f64),
    /// A list made as long as the second argument says, with the third one for what is new.
    Resized,
    /// All whole numbers from the first argument to the second.
    Counted,
    /// All of them, from this argument on, one after the other.
    Together,
    /// One of them, from this argument on.
    Either(usize),
    /// Many short ones.
    Words,
    /// Something that looks like it.
    Like,
}

pub(super) fn written(name: &str) -> Written {
    match name {
        "md5" => Written::Code(|_| 32.0, 1.0),
        "sha1" => Written::Code(|_| 40.0, 1.0),
        "sha256" => Written::Code(|_| 64.0, 1.0),
        "base64" | "to_base64" => Written::Code(|bytes| bytes * 4.0 / 3.0, 1.0),
        // They use only a few different letters.
        "hex" | "to_hex" => Written::Code(|bytes| bytes * 2.0, 0.5),
        "bin" | "to_binary" => Written::Code(|bytes| bytes * 8.0, 0.2),
        "->"
        | "->>"
        | "json_extract"
        | "json_extract_string"
        | "json_extract_path"
        | "json_extract_path_text"
        | "json_value"
        | "regexp_extract"
        | "regexp_replace"
        | "replace"
        | "split_part"
        | "array_extract"
        | "array_slice"
        | "list_extract"
        | "struct_extract"
        | "parse_filename"
        | "parse_dirname"
        | "parse_dirpath" => Written::Piece,
        "left" | "right" => Written::Cut(1),
        "substr" | "substring" => Written::Cut(2),
        "repeat" => Written::Repeated,
        "lpad" | "rpad" => Written::Filled(1, SOME_BYTES),
        "bar" => Written::Filled(3, 80.0),
        "list_resize" | "array_resize" => Written::Resized,
        "range" | "generate_series" => Written::Counted,
        "concat" | "concat_ws" | "||" | "format" | "printf" | "struct_pack" | "row"
        | "list_value" | "map" | "json_object" | "json_array" | "to_json" | "struct_insert"
        | "list_concat" | "list_append" | "list_prepend" => Written::Together,
        "ifnull" | "greatest" | "least" | "coalesce" => Written::Either(0),
        "if" => Written::Either(1),
        "string_split"
        | "str_split"
        | "split"
        | "string_to_array"
        | "string_split_regex"
        | "regexp_split_to_array"
        | "regexp_split_to_table"
        | "regexp_extract_all" => Written::Words,
        _ => Written::Like,
    }
}

/// How long something is, how random it looks, and how many texts are in it. How random is
/// known only for texts.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Look {
    pub bytes: Option<f64>,
    pub noise: Option<f64>,
    pub texts: Option<f64>,
    /// See `Stat::huge`.
    pub huge: Option<f64>,
}

impl Look {
    pub fn of(stat: &Stat) -> Self {
        Self {
            bytes: stat.bytes,
            noise: stat.noise,
            texts: stat.texts,
            huge: stat.huge,
        }
    }

    pub fn on(self, stat: Stat) -> Stat {
        Stat {
            bytes: self.bytes,
            noise: self.noise,
            texts: self.texts,
            huge: self.huge,
            ..stat
        }
    }

    /// So many of them in a list, or one after the other.
    pub fn together(self, count: f64) -> Self {
        Self {
            bytes: Some(self.bytes.unwrap_or(8.0) * count),
            noise: self.noise,
            texts: self.noise.map(|_| self.texts.unwrap_or(1.0) * count),
            huge: None,
        }
    }

    /// A list of so many that are the same or have been there before.
    pub fn again(self, count: f64) -> Self {
        match self.noise {
            Some(_) => Self {
                bytes: Some(KNOWN * count),
                noise: Some(0.0),
                texts: Some(count),
                huge: None,
            },
            None => Self {
                bytes: Some(SAME * self.bytes.unwrap_or(8.0) * count),
                ..Self::default()
            },
        }
    }

    /// With so many bytes more that do not look random at all.
    pub fn and_blank(self, more: f64) -> Self {
        let bytes = self.bytes.unwrap_or(0.0);
        let part = bytes / (bytes + more).max(1.0);
        Self {
            bytes: Some(bytes + more),
            noise: self.noise.map(|noise| noise * part),
            ..self
        }
    }

    pub fn words(self) -> Self {
        Self {
            texts: self.bytes.map(|bytes| bytes / WORD + 1.0),
            huge: None,
            ..self
        }
    }
}

/// Several one after the other, or next to each other in a list or a struct.
pub(super) fn together(all: &[Look]) -> Look {
    let (mut bytes, mut random, mut texts) = (0.0, 0.0, 0.0);
    for one in all {
        let own = one.bytes.unwrap_or(8.0);
        bytes += own;
        random += own * one.noise.unwrap_or(SOME_NOISE);
        texts += match one.noise {
            Some(_) => one.texts.unwrap_or(1.0),
            None => 0.0,
        };
    }
    Look {
        bytes: Some(bytes),
        noise: Some(random / f64::max(bytes, 1.0)),
        texts: Some(texts),
        huge: all.iter().filter_map(|one| one.huge).reduce(f64::max),
    }
}

/// How many letters `{:>500}` and `%500s` make at least. `None` if nothing in it says so.
pub(super) fn filled(format: &str) -> Option<f64> {
    let numbers = format.split(|letter: char| !letter.is_ascii_digit());
    let all = numbers.filter_map(|digits| digits.parse::<f64>().ok());
    let sum: f64 = all.sum();
    (sum > 0.0 && format.contains(['%', '{'])).then_some(sum)
}

/// Nobody knows how often which one comes out, so the longest text counts.
pub(super) fn either(all: impl Iterator<Item = Look>) -> Look {
    let texts = all.filter(|one| one.noise.is_some());
    let longest = texts.max_by(|one, other| {
        let bytes = |look: &Look| look.bytes.unwrap_or(8.0);
        bytes(one).total_cmp(&bytes(other))
    });
    longest.unwrap_or_default()
}

/// Whether a function always gives a number, a date or the like, whatever it gets.
pub(super) fn gives_number(duckdb: &Connection, name: &str) -> bool {
    static NAMES: OnceLock<HashSet<String>> = OnceLock::new();
    let find = || {
        let mut found = duckdb.prepare(
            "SELECT function_name FROM duckdb_functions()
             WHERE function_type IN ('scalar', 'aggregate') GROUP BY ALL
             HAVING bool_and(regexp_full_match(coalesce(return_type, ''),
                 '(U?(TINY|SMALL|BIG|HUGE)?INT(EGER)?|FLOAT|DOUBLE|DECIMAL|BOOLEAN|DATE|TIME.*|INTERVAL)(\\[\\])*'))",
        )?;
        let names = found.query_map([], |row| row.get(0))?;
        names.collect::<duckdb::Result<HashSet<String>>>()
    };
    NAMES
        .get_or_init(|| find().unwrap_or_default())
        .contains(name)
}

/// How many texts the name of a type speaks of, such as two in
/// `STRUCT(a VARCHAR, b VARCHAR)`. Names of fields can count too, which does no harm.
pub(super) fn texts_in(kind: &str) -> f64 {
    let count = |word: &str| kind.matches(word).count();
    (count("VARCHAR") + count("BLOB") + count("JSON")) as f64
}

pub(super) fn holds_text(kind: &str) -> bool {
    texts_in(&kind.to_uppercase()) > 0.0
}
