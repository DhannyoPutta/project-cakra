//! How two results of a step differ, for the page. All texts can be shown as they are.

use cakrawala_engine::proposal::compare::{Compared, Counts, Lines, Nearly, Table};
use serde_json::{Value, json};

use crate::proposal::{listed, only_spaces};
use crate::show::count;

/// `is` says what else there is: `table` has `columns` and `rows`, `lines` has `lines`, and
/// `values` has the two. `words` says all of it in one sentence.
pub fn shape(compared: &Compared) -> Value {
    let one = |is: &str, words: &str| json!({ "is": is, "words": words, "notes": [] });
    match compared {
        Compared::Same(_) => one("same", "The same"),
        Compared::Nearly(found) => one("nearly", &nearly(found)),
        Compared::Values(before, now) => values(before, now),
        Compared::Table(table) => self::table(table),
        Compared::Lines(lines) => self::lines(lines),
        Compared::Files { counts, unseen } => {
            let unseen = unseen
                .iter()
                .map(|unseen| format!("{} is different too", named(&unseen.name)));
            json!({
                "is": "files",
                "words": in_words(*counts, "file"),
                "notes": unseen.collect::<Vec<_>>(),
            })
        }
        Compared::Other => one("other", "Not the same"),
        Compared::OtherKind => one("other", "Another kind of result"),
    }
}

pub fn values(before: &str, now: &str) -> Value {
    json!({ "is": "values", "words": "", "notes": [], "before": before, "now": now })
}

fn nearly(found: &Nearly) -> String {
    let all = [
        (
            found.order,
            "The same rows in another order",
            "in another order",
        ),
        (
            found.last_digits,
            "The same except for the last digits of some numbers",
            "with other last digits in some numbers",
        ),
        (
            found.written,
            "The same, only written in another way",
            "written in another way",
        ),
    ];
    let all: Vec<_> = all.iter().filter(|(is_so, ..)| *is_so).collect();
    match all[..] {
        [] => "The same".to_owned(),
        [(_, alone, _)] => (*alone).to_owned(),
        _ => {
            let parts: Vec<&str> = all.iter().map(|(.., part)| *part).collect();
            format!("The same, but {}", listed(&parts))
        }
    }
}

/// A name in a sentence for the page, which sees by the `these` that it is one. One in the
/// name would end it, so the page gets another character and puts it back.
fn named(name: &str) -> String {
    format!("`{}`", name.replace('`', "\u{e000}"))
}

/// Such as `8 of 9 rows are different, 2 are new`.
fn in_words(counts: Counts, thing: &str) -> String {
    let mut parts = Vec::new();
    let verb = |number: u64| if number == 1 { "is" } else { "are" };
    let all = count(
        usize::try_from(counts.before.max(counts.now)).unwrap_or(usize::MAX),
        thing,
    );
    for (number, word) in [
        (counts.changed, "different"),
        (counts.added(), "new"),
        (counts.gone(), "gone"),
    ] {
        if number > 0 {
            let of = match parts.is_empty() {
                true => format!(" of {all}"),
                false => String::new(),
            };
            parts.push(format!("{number}{of} {} {word}", verb(number)));
        }
    }
    match parts.is_empty() {
        true => format!("{all}, all the same"),
        false => parts.join(", "),
    }
}

fn table(table: &Table) -> Value {
    let mut notes = Vec::new();
    let all_named = |names: &[String]| {
        let names: Vec<String> = names.iter().map(|name| named(name)).collect();
        names.join(", ")
    };
    if !table.columns_gone.is_empty() {
        notes.push(format!(
            "Columns that are gone: {}",
            all_named(&table.columns_gone)
        ));
    }
    if !table.columns_new.is_empty() {
        notes.push(format!("New columns: {}", all_named(&table.columns_new)));
    }
    for (name, before, now) in &table.types {
        notes.push(format!("{} was {before} and is {now}", named(name)));
    }
    if table.may_be_close > 0 {
        let rows = usize::try_from(table.may_be_close).unwrap_or(usize::MAX);
        let rows = count(rows, "row");
        notes.push(format!("Up to {rows} may differ only in the last digits"));
    }
    for (is_so, note) in [
        (table.is_moved, "The columns are in another order"),
        (table.is_reordered, "The rows are in another order"),
        (
            table.is_order_unknown,
            "The order of the rows was not compared",
        ),
        (table.is_written, "The file is written in another way too"),
        (
            table.last_digits,
            "Some of the other rows differ in their last digits only",
        ),
    ] {
        if is_so {
            notes.push(note.to_owned());
        }
    }
    if !table.others.is_empty() {
        let others = table.others.iter();
        let others = others.map(|(name, rows)| {
            let rows = count(usize::try_from(*rows).unwrap_or(usize::MAX), "row");
            format!("{} in {rows}", named(name))
        });
        let mut others = others.collect::<Vec<_>>().join(", ");
        if table.more_others > 0 {
            others += &format!(" and {} more", table.more_others);
        }
        notes.push(format!("Also different: {others}"));
    }
    let rows = table
        .examples
        .iter()
        .map(|example| json!({ "key": example.key, "before": example.before, "now": example.now }));
    let differ = table.rows.changed + table.rows.added() + table.rows.gone();
    json!({
        "is": "table",
        "words": in_words(table.rows, "row"),
        // How many rows both have.
        "all": [table.rows.before, table.rows.now],
        "notes": notes,
        "key": table.key,
        "columns": table.columns,
        "are_numbers": table.are_numbers,
        "rows": rows.collect::<Vec<_>>(),
        "more": differ.saturating_sub(table.examples.len() as u64),
    })
}

fn lines(lines: &Lines) -> Value {
    let some = lines.some.iter();
    let some = some
        .map(|(is_new, text)| json!({ "is": if *is_new { "new" } else { "gone" }, "text": text }));
    let differ = lines.counts.gone() + lines.counts.added();
    json!({
        "is": "lines",
        "words": in_words(lines.counts, "line"),
        "notes": only_spaces(lines).into_iter().collect::<Vec<_>>(),
        "lines": some.collect::<Vec<_>>(),
        "more": differ.saturating_sub(lines.some.len() as u64),
    })
}
