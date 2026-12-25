//! How much more work something is than going through its data once.
//!
//! All numbers are bytes that would take as long to go through. They come from
//! measuring DuckDB 2.0.1 with one thread (`spikes/05-sorting`), where going
//! through a byte took 0.57 billionths of a second. Those for what comes before the
//! first row, for texts and for windows come from small queries with one and six
//! processors, which made little difference. They are rough on purpose, and the same
//! on every computer.

use serde_json::Value;

use super::guess::{Field, Guess, SOME_NOISE, arguments, column};
use super::look::{Column, Stat, Table};
use super::plan::AT_ONCE;
use crate::complexity::Kind;

/// Putting one row in order.
const SORT: f64 = 150.0;
/// Moving a row to its new place, for each of its bytes.
const MOVE: f64 = 4.0;
/// Writing a result to disk and making it smaller, for each byte.
const SAVE: f64 = 8.0;
/// Comes on top of that for a text, because DuckDB tries several ways to make them smaller:
/// so much for each one, for each of its bytes, and for a byte that looks random.
const SHRINK_TEXT: f64 = 300.0;
const SHRINK_LETTER: f64 = 17.0;
const SHRINK_NOISE: f64 = 60.0;
/// If only one of them is longer, DuckDB writes all of its part of the rows as they are.
pub(super) const LONGEST: f64 = 6_700.0;
/// How many rows such a part of a result has.
const IN_PART: f64 = 122_880.0;
/// For each text if the different ones fit into one block of our results, which has 16 kB
/// with other things in it. Then each is written once.
const SHRINK_KNOWN: f64 = 200.0;
const ONE_BLOCK: f64 = 10_000.0;

/// Opening a file that says what is in it, and for each of its columns.
const OPEN: f64 = 16e6;
const OPEN_COLUMN: f64 = 0.1e6;
/// Opening a text file. DuckDB finds out what is in it from its first rows, three times.
/// The numbers below are for all three.
const OPEN_TEXT: f64 = 45e6;
const FIRST_ROWS: f64 = 20_480.0;
/// Looking for the type of one value, and for each byte of them.
const TRY: f64 = 650.0;
const TRY_BYTE: f64 = 10.0;
/// It looks harder at the first rows that it takes at once, and still harder if there are
/// no more. Then it also tries many ways to write a date.
const TRY_FIRST: f64 = 1_200.0;
const TRY_ALL: f64 = 3_500.0;
/// That took from 8,000 to 110,000, so this is in between.
const TRY_DATE: f64 = 30_000.0;
/// The same for dates with a time.
const TRY_TIME: f64 = 45_000.0;
/// Making the tables and threads for a join, a window or for sorting.
pub(super) const BEGIN: f64 = 8e6;
/// Taking a text file apart, for each byte.
pub(super) const TEXT_FILE: f64 = 5.0;
/// The first few rows are kept without sorting, if there are up to this many.
const FEW: f64 = 10_000.0;
/// So many pairs of letters are few.
const LETTER_PAIRS: f64 = 10_000.0;
/// What a list function takes for a byte of numbers, compared with texts.
const OF_NUMBERS: f64 = 0.25;
/// Making a long list, for each byte.
const MAKE: f64 = 0.5;
/// Taking a value into the list of a window, for each row that has it in its frame.
pub(super) const AROUND: f64 = 40.0;
/// One value of a window.
pub(super) const WINDOW: f64 = 230.0;
/// The mean text, if nothing is known about it.
const SOME_TEXT: f64 = 16.0;

pub(super) fn width(fields: &[Field]) -> f64 {
    let widths = fields.iter().map(|field| field.stat.bytes.unwrap_or(8.0));
    widths.sum()
}

/// Everything before the first row of a table, if it is in a file or will be in one.
pub(super) fn open(table: &Table) -> f64 {
    let columns = table.columns.len() as f64;
    let Some(bytes) = table.whole else {
        return match table.is_file {
            true => OPEN + OPEN_COLUMN * columns,
            false => 0.0,
        };
    };
    let rows = table.rows.min(FIRST_ROWS);
    let bytes = TRY_BYTE * bytes * rows / table.rows.max(1.0);
    let values = if table.rows <= AT_ONCE {
        let each = table.columns.iter().map(|column| match &column.kind[..] {
            "DATE" => TRY_DATE,
            kind if kind.starts_with("TIME") => TRY_TIME,
            _ => TRY_ALL,
        });
        rows * each.sum::<f64>()
    } else {
        columns * (TRY * rows + TRY_FIRST * AT_ONCE)
    };
    OPEN_TEXT + bytes + values
}

/// Whether a column has only a few different texts. Then each is written once, and a number
/// for each row.
fn is_known(column: &Column, rows: f64) -> bool {
    let different = column.stat.distinct.unwrap_or(rows);
    different * column.width() <= ONE_BLOCK && different < rows / 2.0
}

/// Writing one row of a result, if it has so many rows.
pub(super) fn save(columns: &[Column], rows: f64) -> f64 {
    let widths = columns.iter().map(|column| match column.texts() > 0.0 {
        true if is_known(column, rows) => column.width().min(8.0),
        _ => column.width(),
    });
    SAVE * widths.sum::<f64>()
}

/// Making the texts in one row of a result smaller, if it has so many rows.
pub(super) fn shrink(columns: &[Column], rows: f64) -> f64 {
    let texts = columns.iter().filter(|column| column.texts() > 0.0);
    let each = texts.map(|column| {
        let width = column.width();
        let texts = column.texts();
        if width / texts > LONGEST {
            return 0.0;
        }
        let stat = &column.stat;
        let filled = 1.0 - stat.empty.unwrap_or(0.0);
        let long_in_part = stat.huge.unwrap_or(0.0) * rows.min(IN_PART);
        filled
            * (1.0 - long_in_part.min(1.0))
            * match is_known(column, rows) {
                true => SHRINK_KNOWN * texts,
                false => {
                    let noise = stat.noise.unwrap_or(SOME_NOISE);
                    SHRINK_TEXT * texts + width * (SHRINK_LETTER + SHRINK_NOISE * noise)
                }
            }
    });
    each.sum()
}

/// For each row that is sorted.
pub(super) fn sort(fields: &[Field]) -> f64 {
    SORT + MOVE * width(fields)
}

/// For each row, when only the first ones are wanted.
pub(super) fn first(limit: f64, fields: &[Field]) -> (Kind, f64) {
    match limit <= FEW {
        true => (Kind::Compute, 5.0),
        false => (Kind::Sort, sort(fields)),
    }
}

/// For each row that is looked up among so many different ones. As long as they
/// fit into the fast memory of the processor, that takes nearly nothing.
pub(super) fn group(groups: f64) -> f64 {
    (90.0 * (groups.max(1.0).log10() - 4.7) + 5.0).clamp(5.0, 250.0)
}

/// The same for the rows of a join, which are only looked up.
pub(super) fn join(rows: f64) -> f64 {
    (40.0 * (rows.max(1.0).log10() - 5.0) + 10.0).clamp(5.0, 120.0)
}

/// What a function takes for each row, and for each byte of its first text.
fn function(name: &str) -> (f64, f64) {
    match name {
        "+" | "-" | "*" | "/" | "//" | "%" | "=" | "abs" | "coalesce" | "struct_pack" | "row"
        | "struct_extract" => (0.0, 0.0),
        "~~" | "!~~" | "contains" | "prefix" | "suffix" | "starts_with" | "ends_with" | "^@"
        | "strlen" | "length" | "len" | "hash" => (5.0, 0.6),
        "||" | "concat" | "concat_ws" | "substr" | "substring" | "left" | "right" | "trim"
        | "ltrim" | "rtrim" => (40.0, 0.7),
        "~~*" | "!~~*" | "lower" | "upper" | "lcase" | "ucase" | "replace" => (20.0, 4.0),
        "regexp_matches" | "regexp_full_match" | "regexp_extract" | "~" | "~*" => (40.0, 5.0),
        "md5" | "sha1" | "sha256" | "string_split" | "str_split" | "split" | "string_to_array"
        | "split_part" => (40.0, 6.0),
        "regexp_extract_all" | "reverse" | "strip_accents" => (40.0, 13.0),
        "regexp_replace"
        | "translate"
        | "regexp_split_to_array"
        | "string_split_regex"
        | "regexp_split_to_table" => (40.0, 40.0),
        "jaccard" | "jaro_similarity" | "jaro_winkler_similarity" => (40.0, 12.0),
        "->"
        | "->>"
        | "json_extract"
        | "json_extract_string"
        | "json_value"
        | "from_json"
        | "json_transform"
        | "json_array_length"
        | "json_keys"
        | "json_type"
        | "json_valid" => (20.0, 3.0),
        "format" | "printf" => (1_000.0, 1.0),
        "strftime" | "strptime" | "try_strptime" => (100.0, 0.0),
        name if name.starts_with("list_") || name.starts_with("array_") => (40.0, 15.0),
        _ => (40.0, 0.0),
    }
}

/// What all functions in an expression take for one row at most, if no text is longer than
/// this. Quicker to find out than `Guess::cost`.
pub(super) fn most(tree: &Value, width: f64) -> f64 {
    let inside: f64 = match tree {
        Value::Array(items) => items.iter().map(|one| most(one, width)).sum(),
        Value::Object(object) => object.values().map(|one| most(one, width)).sum(),
        _ => 0.0,
    };
    let own = match tree["class"].as_str() {
        Some("FUNCTION") => {
            let name = tree["function_name"].as_str().unwrap_or_default();
            let (each, for_byte) = function(&name.to_lowercase());
            each + for_byte * width + 5.0
        }
        Some("CAST") => 45.0,
        _ => 0.0,
    };
    own + inside
}

/// What an aggregate takes for each row, more than a sum.
fn aggregate(name: &str) -> f64 {
    match name {
        "median" | "mode" | "mad" => 75.0,
        "list" | "array_agg" | "string_agg" | "group_concat" | "listagg" | "histogram" => 110.0,
        name if name.starts_with("quantile") => 75.0,
        _ => 0.0,
    }
}

impl Guess<'_> {
    /// What an item of a plan takes for each row. Nothing if it is there already.
    pub fn cost(&self, item: &str) -> f64 {
        self.tree(item).map_or(0.0, |tree| self.cost_of(&tree))
    }

    /// What an aggregate takes for each row. Sums and the like are part of going
    /// through the data, but not what is inside of them.
    pub fn cost_of_aggregate(&self, item: &str) -> f64 {
        let name = item.split('(').next().unwrap_or_default().to_lowercase();
        let own = match &name[..] {
            // They carry the best row so far along.
            "arg_min" | "arg_max" | "min_by" | "max_by" => self.tree(item).map_or(0.0, |tree| {
                let given = arguments(&tree).into_iter();
                let bytes = given.map(|one| self.stat(one, 0).bytes.unwrap_or(8.0));
                MOVE * bytes.sum::<f64>()
            }),
            _ => aggregate(&name),
        };
        let distinct = match item.contains("DISTINCT ") {
            // It keeps all different values.
            true => group(self.rows),
            false => 0.0,
        };
        let inside = self.tree(item).map_or(0.0, |tree| self.inside(&tree));
        own + distinct + inside
    }

    fn inside(&self, tree: &Value) -> f64 {
        match tree {
            Value::Array(items) => items.iter().map(|one| self.cost_of(one)).sum(),
            Value::Object(object) => object.values().map(|one| self.cost_of(one)).sum(),
            _ => 0.0,
        }
    }

    fn cost_of(&self, tree: &Value) -> f64 {
        let own = match tree["class"].as_str() {
            Some("FUNCTION") => self.cost_of_function(tree),
            Some("CAST") => {
                let to = tree["type_expr"]["type_name"].as_str().unwrap_or_default();
                let is_to_text = to.eq_ignore_ascii_case("VARCHAR");
                match (self.is_text(&tree["child"]), is_to_text) {
                    _ if tree["child"]["class"] == "CONSTANT" => 0.0,
                    (true, false) => 45.0,
                    (false, true) => 100.0,
                    _ => 0.0,
                }
            }
            _ => 0.0,
        };
        own + self.inside(tree)
    }

    fn cost_of_function(&self, tree: &Value) -> f64 {
        let name = tree["function_name"].as_str().unwrap_or_default();
        let name = name.to_lowercase();
        let arguments = arguments(tree);
        let bytes = |place: usize| {
            let one = arguments.get(place);
            let known = one.and_then(|one| self.stat(one, 0).bytes);
            known.unwrap_or(SOME_TEXT)
        };
        // They compare each letter with each letter.
        match &name[..] {
            "levenshtein" | "editdist3" => {
                let pairs = bytes(0) * bytes(1);
                // The first ones take longer than the many of a long text.
                let first = pairs.min(LETTER_PAIRS);
                return 40.0 + 5.0 * first + 1.5 * (pairs - first);
            }
            "damerau_levenshtein" => return 40.0 + 18.0 * bytes(0) * bytes(1),
            "list_resize" | "array_resize" => {
                let made = self.stat(tree, 0).bytes.unwrap_or(0.0);
                return 40.0 + MAKE * made;
            }
            _ => {}
        }
        let (each, mut for_byte) = function(&name);
        // Lists of numbers are quicker than lists of texts.
        if name.starts_with("list_") && self.stat_of_first(tree).noise.is_none() {
            for_byte *= OF_NUMBERS;
        }
        let all = match for_byte > 0.0 {
            true => for_byte * bytes(0),
            false => 0.0,
        };
        each + all
    }

    fn stat_of_first(&self, tree: &Value) -> Stat {
        let first = arguments(tree).into_iter().next();
        first.map_or(Stat::default(), |one| self.stat(one, 0))
    }

    /// Whether this is a text for sure.
    fn is_text(&self, tree: &Value) -> bool {
        match column(self.fields, tree) {
            Some(place) => self.fields[place].is_text,
            None => false,
        }
    }
}
