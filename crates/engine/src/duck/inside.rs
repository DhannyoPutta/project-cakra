//! Finds what a query can do inside a single row. The plan of DuckDB shows how many
//! rows there are, and not how much a function does for one of them: a list that is made
//! there can be as long as it likes. Such a query is not counted here. It only says that
//! there can be more.

use std::collections::HashMap;

use serde_json::Value;

use super::guess::{arguments, text};
use super::texts;

/// A list or text of up to so many values made for a row is nothing special.
const LONG: f64 = 1_000.0;

/// Repeating something that was repeated already makes it longer each time. Up to so
/// much of that in the whole query is nothing special.
const REPEATED: f64 = 10_000.0;

/// They run a small piece of code for each value of a list. `[f(x) FOR x IN list]` is one
/// of them too.
const FOR_EACH_VALUE: &[&str] = &[
    "apply",
    "filter",
    "reduce",
    "list_apply",
    "list_filter",
    "list_reduce",
    "list_transform",
    "array_apply",
    "array_filter",
    "array_reduce",
    "array_transform",
];

/// Aggregates that keep every value.
const COLLECT: &[&str] = &[
    "list",
    "array_agg",
    "string_agg",
    "group_concat",
    "listagg",
    "histogram",
];

/// Writing a text into itself, again in the query around it, makes it longer each time. This
/// many times as long is still a row put together out of its columns.
const GROWN: f64 = 200.0;

/// Whether a function in a query can do any amount of work for one row. `query` is what
/// DuckDB's parser makes of it.
pub(super) fn is_open(query: &Value) -> bool {
    let mut repeated = 1.0;
    looks_open(query, &mut repeated)
        || repeated > REPEATED
        || grown(query, &mut HashMap::new()) > GROWN
}

fn looks_open(tree: &Value, repeated: &mut f64) -> bool {
    match tree {
        Value::Array(items) => items.iter().any(|item| looks_open(item, repeated)),
        Value::Object(object) => {
            // The rows that it makes in a `FROM` are in the plan.
            let is_table = tree["type"] == "TABLE_FUNCTION";
            if is_table {
                let given = arguments(&tree["function"]).into_iter();
                return { given }.any(|given| looks_open(given, repeated));
            }
            is_open_here(tree, repeated) || object.values().any(|value| looks_open(value, repeated))
        }
        _ => false,
    }
}

fn is_open_here(tree: &Value, repeated: &mut f64) -> bool {
    if tree["class"] != "FUNCTION" {
        return false;
    }
    let Some(name) = tree["function_name"].as_str().map(str::to_lowercase) else {
        return false;
    };
    let given = arguments(tree);
    let number = |place: usize| given.get(place).and_then(|tree| number(tree));
    let length = match &name[..] {
        name if FOR_EACH_VALUE.contains(&name) => {
            return given.iter().any(|one| one["class"] == "LAMBDA");
        }
        "repeat" => {
            let times = number(1);
            *repeated *= times.unwrap_or(1.0).max(1.0);
            times
        }
        "lpad" | "rpad" | "list_resize" | "array_resize" => number(1),
        "bar" if given.len() > 3 => number(3),
        // Two letters such as `%c` become a whole date.
        "strftime" => {
            let formats = given.iter().filter_map(|one| text(one));
            formats
                .map(|format| 16.0 * format.len() as f64)
                .reduce(f64::max)
        }
        // `$..*` gives each part again with all that is in it. A column can hold it too.
        "json_extract"
        | "json_extract_string"
        | "json_extract_path"
        | "json_extract_path_text"
        | "json_value"
        | "->"
        | "->>" => {
            let Some(path) = given.get(1) else {
                return false;
            };
            let is_wide = |path: &str| path.contains("..") && path.contains('*');
            return path["class"] == "COLUMN_REF" || text(path).is_some_and(is_wide);
        }
        "format" | "printf" => {
            let format = given
                .first()
                .and_then(|one| one["literal"]["text"].as_str());
            format.map(|format| texts::filled(format).unwrap_or(0.0))
        }
        "range" | "generate_series" => {
            let (from, to) = match given.len() {
                1 => (Some(0.0), number(0)),
                _ => (number(0), number(1)),
            };
            let step = if given.len() > 2 {
                number(2)
            } else {
                Some(1.0)
            };
            let length = from.zip(to).zip(step);
            length.map(|((from, to), step)| ((to - from) / step).max(0.0))
        }
        _ => return false,
    };
    // Without a number, it depends on the data.
    length.is_none_or(|length| length.is_nan() || length > LONG)
}

/// How many times as long the longest text of a query can be as those that it gets, by
/// writing texts one after the other. `with` has the same for each `WITH`.
fn grown(tree: &Value, with: &mut HashMap<String, f64>) -> f64 {
    let parts: Vec<&Value> = match tree {
        Value::Array(items) => items.iter().collect(),
        // Each `WITH` is gone through below, and once only.
        Value::Object(object) => {
            let parts = object.iter().filter(|(name, _)| *name != "cte_map");
            parts.map(|(_, part)| part).collect()
        }
        _ => return 1.0,
    };
    for one in tree["cte_map"]["map"].as_array().into_iter().flatten() {
        let times = grown(&one["value"], with);
        let name = one["key"].as_str().unwrap_or_default();
        with.insert(name.to_lowercase(), times);
    }
    if !tree["select_list"].is_array() {
        let name = tree["table_name"].as_str().unwrap_or_default();
        let own = with.get(&name.to_lowercase()).copied().unwrap_or(1.0);
        let own = own.max(written(&tree["condition"], with));
        let all = parts.iter().map(|part| grown(part, with));
        return all.fold(own, f64::max);
    }
    let from = grown(&tree["from_table"], with);
    // A filter can make long texts too.
    let object = tree.as_object().into_iter().flatten();
    let items = object.filter(|(name, _)| !["cte_map", "from_table"].contains(&&name[..]));
    let items = items.map(|(_, item)| written(item, with));
    from * items.fold(1.0, f64::max)
}

/// The same for one expression: how many texts are in what it gives.
fn written(tree: &Value, with: &mut HashMap<String, f64>) -> f64 {
    match tree {
        Value::Array(items) => items
            .iter()
            .map(|one| written(one, with))
            .fold(0.0, f64::max),
        Value::Object(object) => {
            let own = match tree["class"].as_str() {
                Some("COLUMN_REF") => return 1.0,
                Some("SUBQUERY") => return grown(tree, with),
                Some("FUNCTION") => arguments(tree),
                _ => {
                    return object
                        .values()
                        .map(|one| written(one, with))
                        .fold(0.0, f64::max);
                }
            };
            let all: Vec<f64> = own.iter().map(|one| written(one, with)).collect();
            let largest = all.iter().copied().fold(0.0, f64::max);
            let length = |place: usize| {
                let text = own
                    .get(place)
                    .and_then(|one| one["literal"]["text"].as_str());
                text.map_or(1.0, |text| text.len() as f64)
            };
            match tree["function_name"].as_str().unwrap_or_default() {
                "||" | "concat" | "concat_ws" | "list_concat" | "list_value" | "format"
                | "printf" | "row" | "struct_pack" | "array_to_string" => all.iter().sum(),
                "replace" | "regexp_replace" => largest * (length(2) / length(1).max(1.0)).max(1.0),
                "hex" | "to_hex" => largest * 2.0,
                "url_encode" => largest * 3.0,
                "bin" | "to_binary" => largest * 8.0,
                _ => largest,
            }
        }
        _ => 0.0,
    }
}

/// What an expression without any data comes to.
fn number(tree: &Value) -> Option<f64> {
    match tree["class"].as_str()? {
        "CONSTANT" => tree["literal"]["text"].as_str()?.parse().ok(),
        "CAST" => number(&tree["child"]),
        "FUNCTION" => {
            let given = arguments(tree).into_iter().map(number);
            let given: Vec<f64> = given.collect::<Option<_>>()?;
            match (tree["function_name"].as_str()?, &given[..]) {
                ("-", [one]) => Some(-one),
                ("+", [one, other]) => Some(one + other),
                ("-", [one, other]) => Some(one - other),
                ("*", [one, other]) => Some(one * other),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether an item of a plan is an aggregate that keeps every value.
pub(super) fn collects(item: &str) -> bool {
    let name = item.split('(').next().unwrap_or_default().to_lowercase();
    COLLECT.contains(&&name[..])
}

/// Whether what an expression gives can be as long as a list that an aggregate collected.
/// The plan writes such an aggregate out again wherever its result is used.
pub(super) fn passes_on(tree: &Value, is_long: &dyn Fn(&Value) -> bool) -> bool {
    let any = |mut parts: Vec<&Value>| {
        parts.retain(|part| passes_on(part, is_long));
        !parts.is_empty()
    };
    match tree["class"].as_str() {
        Some("CASE") => {
            let checks = tree["case_checks"].as_array().into_iter().flatten();
            let mut parts: Vec<_> = checks.map(|check| &check["then_expr"]).collect();
            parts.push(&tree["else_expr"]);
            any(parts)
        }
        Some("CAST") => passes_on(&tree["child"], is_long),
        Some("FUNCTION") => {
            let name = tree["function_name"].as_str().unwrap_or_default();
            let is_as_long = name.contains("sort")
                || name.contains("reverse")
                || name.contains("concat")
                || ["||", "map_from_entries", "coalesce"].contains(&name);
            collects(name) || is_as_long && any(arguments(tree))
        }
        _ => is_long(tree),
    }
}

/// Whether each row gets a list of its own from many others around it. With a number of
/// rows before or after it, as in a mean of 7 days, it stays short.
pub(super) fn collects_around(item: &str) -> bool {
    let frame = item.rsplit(" OVER ").next().unwrap_or_default();
    let is_short = (frame.contains(" PRECEDING") || frame.contains(" FOLLOWING"))
        && !frame.contains("UNBOUNDED")
        && !frame.contains("RANGE ");
    collects(item) && !is_short
}

/// How many rows are in the frame of a window, if it has numbers on both ends.
pub(super) fn frame(item: &str) -> f64 {
    let frame = item.rsplit(" ROWS BETWEEN ").next().unwrap_or_default();
    let is_counted = item.contains(" ROWS BETWEEN ") && !frame.contains("UNBOUNDED");
    let numbers = frame.split(|letter: char| !letter.is_ascii_digit());
    let sum: f64 = numbers
        .filter_map(|digits| digits.parse::<f64>().ok())
        .sum();
    if is_counted { sum + 1.0 } else { f64::INFINITY }
}
