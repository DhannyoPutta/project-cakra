//! The same for SQL: finds the results that a query reads, and gives each a name that an input
//! of a step can have.

use std::collections::BTreeMap;

use super::{Mistake, Results, Wires, all_results, no_result, only_result};
use crate::problem::line_at;
use crate::sql::{Parser, Place};

pub(super) fn read(text: &str, results: &Results) -> Result<(String, Wires), Mistake> {
    let broken =
        |error: duckdb::Error| Mistake::new(None, format!("Could not start DuckDB: {error}"));
    let parser = Parser::new().map_err(broken)?;
    let reads = parser.reads(text).map_err(|error| {
        let line = error.offset.map(|offset| line_at(text, offset));
        Mistake::new(line, error.message)
    })?;
    let reserved = parser.reserved_words().unwrap_or_default();
    let mut wires = Wires::default();
    // By where they are.
    let mut changes: BTreeMap<usize, (usize, String)> = BTreeMap::new();
    for Place { name, offset } in &reads.tables {
        let line = offset.map(|offset| line_at(text, offset));
        let wrong = |message: String| Mistake::new(line, message);
        let (step, result) = match name.split_once('.') {
            None => (&name[..], None),
            Some((step, result)) => (step, Some(result)),
        };
        let gives = results.get(step);
        let gives =
            gives.ok_or_else(|| wrong(no_result(name, results.keys().map(String::as_str))))?;
        let Some(result) = result else {
            let result = only_result(step, gives).map_err(wrong)?;
            wires.add_only(step, result);
            continue;
        };
        if !gives.contains_key(result) {
            let all = all_results(step, gives);
            return Err(wrong(no_result(name, all.iter().map(String::as_str))));
        }
        let new = wires.add(step, result, results, text);
        let place = offset.and_then(|start| Some((start, start + qualified(&text[start..])?)));
        let Some((start, end)) = place else {
            return Err(wrong(format!("Write this as `{name}`.")));
        };
        // Its columns are still called by the short name.
        let new = match reads.renamed.contains(&start) {
            true => new,
            false if reserved.contains(result) => format!("{new} AS \"{result}\""),
            false => format!("{new} AS {result}"),
        };
        changes.insert(start, (end, new));
    }
    let mut code = text.to_owned();
    for (start, (end, new)) in changes.into_iter().rev() {
        code.replace_range(start..end, &new);
    }
    Ok((code, wires))
}

/// How long `step.result` is at the start of this text, with or without quotes.
fn qualified(text: &str) -> Option<usize> {
    let after_step = name(text)?;
    let after_dot = after_step.strip_prefix('.')?;
    Some(text.len() - name(after_dot)?.len())
}

/// What comes after the name at the start.
fn name(text: &str) -> Option<&str> {
    if let Some(quoted) = text.strip_prefix('"') {
        return quoted.split_once('"').map(|(_, rest)| rest);
    }
    let end = text.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
    let end = end.unwrap_or(text.len());
    (end > 0).then_some(&text[end..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Type;

    fn results() -> Results {
        let table = |names: &[&str]| -> BTreeMap<String, Type> {
            names
                .iter()
                .map(|name| ((*name).to_owned(), Type::Table))
                .collect()
        };
        BTreeMap::from([
            ("daily".to_owned(), table(&["output"])),
            ("shop".to_owned(), table(&["order", "total"])),
            ("forecast".to_owned(), table(&["cups", "notes"])),
        ])
    }

    #[test]
    fn one_of_several_results_is_read_by_its_full_name() {
        for (text, wanted) in [
            ("SELECT * FROM daily", "SELECT * FROM daily"),
            (
                "SELECT cups.day FROM forecast.cups",
                "SELECT cups.day FROM forecast_cups AS cups",
            ),
            (
                "FROM \"forecast\".Cups c JOIN daily USING (day)",
                "FROM forecast_cups c JOIN daily USING (day)",
            ),
            (
                "FROM forecast.cups AS a, forecast.notes, forecast.cups b",
                "FROM forecast_cups AS a, forecast_notes AS notes, forecast_cups b",
            ),
            (
                "WITH forecast_cups AS (FROM daily) FROM forecast_cups, forecast.cups",
                "WITH forecast_cups AS (FROM daily) FROM forecast_cups, forecast_cups_ AS cups",
            ),
            ("SELECT 1", "SELECT 1"),
            ("FROM shop.\"order\"", "FROM shop_order AS \"order\""),
        ] {
            let (code, _) = read(text, &results()).expect(text);
            assert_eq!(code, wanted);
        }
    }

    #[test]
    fn what_is_not_there_says_so_with_its_line() {
        for (text, line, message) in [
            (
                "SELECT *\nFROM dayly",
                Some(2),
                "There is no result `dayly`. Did you mean `daily`?",
            ),
            (
                "FROM forecast.cup",
                Some(1),
                "There is no result `forecast.cup`. Did you mean `forecast.cups`?",
            ),
            (
                "FROM forecast",
                Some(1),
                "`forecast` gives several results. Write `forecast.cups` or `forecast.notes`.",
            ),
            (
                "FROM 'data/sales.csv'",
                Some(1),
                "There is no result `data/sales.csv`.",
            ),
        ] {
            let mistake = read(text, &results()).expect_err(text);
            assert_eq!(
                (mistake.line, &mistake.message[..]),
                (line, message),
                "{text}"
            );
        }
        assert!(
            read("SELEC 1", &results())
                .expect_err("not SQL")
                .message
                .contains("syntax error")
        );
        assert!(read("CREATE TABLE a AS SELECT 1", &results()).is_err());
    }
}
