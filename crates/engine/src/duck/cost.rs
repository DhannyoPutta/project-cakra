//! How much more work something is than going through its data once.
//!
//! All numbers are bytes that would take as long to go through. They come from
//! measuring DuckDB 2.0.1 with one thread (`spikes/05-sorting`), where going
//! through a byte took 0.57 billionths of a second. They are rough on purpose,
//! and the same on every computer.

use serde_json::Value;

use super::guess::{Field, Guess, arguments, column};
use crate::complexity::Kind;

/// Putting one row in order.
const SORT: f64 = 150.0;
/// Moving a row to its new place, for each of its bytes.
const MOVE: f64 = 4.0;
/// Writing a result to disk and making it smaller, for each byte.
pub(super) const SAVE: f64 = 8.0;
/// Taking a text file apart, for each byte.
pub(super) const TEXT_FILE: f64 = 5.0;
/// The first few rows are kept without sorting, if there are up to this many.
const FEW: f64 = 10_000.0;
/// One value of a window.
pub(super) const WINDOW: f64 = 60.0;
/// The mean text, if nothing is known about it.
const SOME_TEXT: f64 = 16.0;

pub(super) fn width(fields: &[Field]) -> f64 {
    let widths = fields.iter().map(|field| field.stat.bytes.unwrap_or(8.0));
    widths.sum()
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
                let bytes = given.map(|one| self.side(one).0.bytes.unwrap_or(8.0));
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
            let known = one.and_then(|one| self.side(one).0.bytes);
            known.unwrap_or(SOME_TEXT)
        };
        // They compare each letter with each letter.
        match &name[..] {
            "levenshtein" | "editdist3" => return 40.0 + 5.0 * bytes(0) * bytes(1),
            "damerau_levenshtein" => return 40.0 + 18.0 * bytes(0) * bytes(1),
            _ => {}
        }
        let (each, for_byte) = function(&name);
        let all = match for_byte > 0.0 {
            true => for_byte * bytes(0),
            false => 0.0,
        };
        each + all
    }

    /// Whether this is a text for sure.
    fn is_text(&self, tree: &Value) -> bool {
        match column(self.fields, tree) {
            Some(place) => self.fields[place].is_text,
            None => false,
        }
    }
}
