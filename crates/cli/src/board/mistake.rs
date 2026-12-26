//! A mistake in SQL in a few words, so that it fits on a card. DuckDB finds it before
//! anything runs. The panel shows all that DuckDB said.

/// Nothing if the message is about something else than the SQL, such as a file that cannot be
/// read.
pub fn short(message: &str) -> Option<String> {
    let kinds = ["Binder error: ", "Catalog error: ", "Parser error: "];
    // In front of it can be the file and the line.
    let line = message.lines().next()?;
    let said = kinds
        .iter()
        .find_map(|kind| line.split_once(kind).map(|(_, said)| said))?;
    let named = |start: &str, end: &str| {
        let (_, rest) = said.split_once(start)?;
        let (name, _) = rest.split_once(end)?;
        (!name.is_empty()).then_some(name)
    };
    let column = named("Referenced column \"", "\" not found")
        .or_else(|| named("does not have a column named \"", "\""))
        .or_else(|| named("Column \"", "\" does not exist"));
    let short = if let Some(name) = column {
        format!("no column called {name}")
    } else if let Some(name) = named("Table with name ", " does not exist") {
        format!("no table called {name}")
    } else if let Some(name) = named("Function with name ", " does not exist") {
        format!("no function called {name}")
    } else if let Some(name) = named("column \"", "\" must appear in the GROUP BY") {
        format!("{name} is not in GROUP BY")
    } else if let Some(name) = named(
        "No function matches the given name and argument types '",
        "(",
    ) {
        format!("{name} cannot take this kind of data")
    } else if let Some(near) = named("syntax error at or near \"", "\"") {
        format!("mistake near {near}")
    } else {
        said.trim_end_matches(['!', '.']).to_owned()
    };
    Some(short)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mistake_in_sql_fits_on_a_card() {
        for (message, expected) in [
            (
                "a.sql:3: Binder error: Referenced column \"pric\" not found in FROM clause!\nCandidate bindings: \"price\"",
                Some("no column called pric"),
            ),
            (
                "a.sql:1: Binder error: Table \"x\" does not have a column named \"pric\"\n",
                Some("no column called pric"),
            ),
            (
                "Binder error: Column \"dy\" does not exist on left side of join!",
                Some("no column called dy"),
            ),
            (
                "a.sql:1: Catalog error: Scalar Function with name foo does not exist!\nDid you mean \"floor\"?",
                Some("no function called foo"),
            ),
            (
                "Catalog error: Table with name dd does not exist!",
                Some("no table called dd"),
            ),
            (
                "Binder error: No function matches the given name and argument types 'sum(VARCHAR)'. You might need casts.",
                Some("sum cannot take this kind of data"),
            ),
            (
                "Binder error: column \"price\" must appear in the GROUP BY clause or must be part of an aggregate function.",
                Some("price is not in GROUP BY"),
            ),
            (
                "Binder error: Something that nobody knows!",
                Some("Something that nobody knows"),
            ),
            ("IO error: No files found that match \"d.csv\"", None),
            ("DuckDB gave no answer", None),
            ("", None),
        ] {
            assert_eq!(short(message).as_deref(), expected, "{message}");
        }
    }
}
