//! What is different between two tables, row by row.
//!
//! `cakrawala compare` finds out itself which rows belong together. Here somebody says it, so
//! nothing is guessed. What counts as different is the same.

use std::cmp::Reverse;

use super::figure::{Body, Figure, Said, Val};
use super::reading::{Reading, counted};
use super::sheet::{Head, RowKind, Sheet, SheetCell, SheetRow, Shows, Weight, value_of, value_sql};
use super::{Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::duck::table::{Column, Table, is_number};
use crate::proposal::compare::differs;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "table_diff",
    title: "Table diff",
    group: Group::Table,
    about: "Which rows changed, are gone or are new between two tables, with the values before \
            and after. Take it for yesterday and today, or for two ways to work out the same.",
    settings: &[
        Setting::needed("before", Takes::Table, "the result to compare with"),
        Setting::needed(
            "after",
            Takes::Table,
            "the result that is newer, or the other way",
        ),
        Setting::needed(
            "by",
            Takes::Column,
            "the column that says which rows belong together, such as a number of an order. Both \
             results have it",
        ),
    ],
    example: r#"show = { part = "table_diff", before = "yesterday", after = "today", by = "id" }"#,
    looks: &[look::TABLE],
    clash: NO_CLASH,
    count,
};

/// So many rows are shown, and so many of them may be the same in both.
const MOST: usize = 20;
const MOST_SAME: usize = 5;
/// Columns with something different, each before and after, and others beside them.
const MOST_DIFFERENT: usize = 3;
const MOST_OTHERS: usize = 2;
/// Names of our own in the tables, which no column has by chance.
const KEY: &str = "\"cakrawala key\"";
const PLACE: &str = "\"cakrawala place\"";

/// A column that both tables have.
struct Both<'a> {
    before: &'a Column,
    after: &'a Column,
    /// In how many rows it is different.
    different: u64,
    /// Where its values are in a row that was read.
    at: usize,
}

impl Both<'_> {
    fn is_number(&self) -> bool {
        is_number(&self.before.kind) && is_number(&self.after.kind)
    }

    fn differs(&self) -> String {
        differs(&self.before.name, &self.before.kind, &self.after.kind)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Is {
    Changed,
    Gone,
    New,
    Same,
}

/// A value in both rows, as a number or as words.
struct Raw {
    both: [(Option<f64>, Option<String>); 2],
    is_different: bool,
}

struct Row {
    is: Is,
    key: String,
    values: Vec<Raw>,
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let (before, after) = (&reading.tables["before"], &reading.tables["after"]);
    let by = reading.show.text("by").unwrap_or_default();
    let keys = [before.column(by)?, after.column(by)?];
    let joined = joined([before, after], keys);
    let mut left_out = without_key(reading, [before, after], keys)?;

    let after_of = |column: &Column| after.columns.iter().find(|one| one.name == column.name);
    let both = before.columns.iter().filter(|one| one.name != keys[0].name);
    let both = both.filter_map(|before| {
        Some(Both {
            before,
            after: after_of(before)?,
            different: 0,
            at: 0,
        })
    });
    let mut both: Vec<Both<'_>> = both.collect();
    let different: Vec<String> = both.iter().map(Both::differs).collect();
    let any = match different.is_empty() {
        true => "false".to_owned(),
        false => format!("({})", different.join(" OR ")),
    };
    let is_in_both = format!("b.{PLACE} IS NOT NULL AND n.{PLACE} IS NOT NULL");
    let each = different
        .iter()
        .map(|one| format!(", count(*) FILTER ({is_in_both} AND {one})"));
    let sql = format!(
        "{joined} SELECT count(*), count(*) FILTER ({is_in_both} AND {any}),
             count(*) FILTER (n.{PLACE} IS NULL), count(*) FILTER (b.{PLACE} IS NULL){}
         FROM before b FULL JOIN after n ON {SAME}",
        each.collect::<String>()
    );
    let counts: Vec<u64> = reading.one(&sql, |row| {
        (0..different.len() + 4).map(|i| row.get(i)).collect()
    })?;
    let [all, changed, gone, new] = [counts[0], counts[1], counts[2], counts[3]];
    if all == 0 {
        return Ok(Figure::nothing(format!(
            "There is nothing to compare, because no row has a `{}` of its own.",
            visible(&keys[0].name)
        )));
    }
    for (column, &different) in both.iter_mut().zip(&counts[4..]) {
        column.different = different;
    }
    let only = only_in_one([before, after], [&keys[0].name, &keys[1].name]);
    left_out.extend(only);
    let shown = columns_to_show(both, &mut left_out);

    // First what differs: some of each kind, so that none hides another.
    let same = all - changed - gone - new;
    let kinds = [
        (Is::Changed, changed, format!("{is_in_both} AND {any}")),
        (Is::Gone, gone, format!("n.{PLACE} IS NULL")),
        (Is::New, new, format!("b.{PLACE} IS NULL")),
    ];
    let room = room_for([changed, gone, new]);
    let mut rows = Vec::new();
    for ((is, _, filter), room) in kinds.into_iter().zip(room) {
        rows.extend(read(reading, &joined, &shown, is, &filter, room)?);
    }
    let differing = rows.len() as u64;
    let room = MOST_SAME.min(MOST - rows.len());
    let filter = format!("{is_in_both} AND NOT {any}");
    rows.extend(read(reading, &joined, &shown, Is::Same, &filter, room)?);
    let more = changed + gone + new - differing;
    if more > 0 {
        let more = counted(more, "more row", "more rows");
        left_out.push(format!("{more} with a difference not shown"));
    }
    let more = same - (rows.len() as u64 - differing);
    if more > 0 {
        let more = counted(more, "more row", "more rows");
        left_out.push(format!("{more} without a difference not shown"));
    }

    let mut now = vec![Said::share("Different", changed + gone + new, all, "all")];
    for (name, count) in [("Changed", changed), ("Gone", gone), ("New", new)] {
        if count > 0 {
            now.push(Said::rows(name, count));
        }
    }
    let called = [&before.called, &after.called];
    Ok(Figure {
        about: format!(
            "{} and {}, matched by {}",
            called[0], called[1], keys[0].name
        ),
        left_out,
        now,
        body: Body::Table(Sheet {
            heads: heads(&keys[0].name, &shown, called),
            rows: rows.iter().map(|row| sheet_row(row, &shown)).collect(),
        }),
    })
}

/// Whether two rows belong together.
const SAME: &str = "b.\"cakrawala key\" = n.\"cakrawala key\"";

/// Both tables with the key of each row and its place, without the rows whose key is not the only
/// one.
fn joined(tables: [&Table; 2], keys: [&Column; 2]) -> String {
    let [before, after] = [0, 1].map(|i| {
        format!(
            "SELECT {} AS {KEY}, row_number() OVER () AS {PLACE}, * FROM {}",
            keys[i].words(),
            tables[i].from
        )
    });
    let alone = |table: &str| {
        format!("SELECT * FROM {table} WHERE {KEY} IS NOT NULL AND {KEY} NOT IN (FROM twice)")
    };
    format!(
        "WITH all_before AS ({before}), all_after AS ({after}), twice AS (
             SELECT {KEY} FROM all_before WHERE {KEY} IS NOT NULL GROUP BY 1 HAVING count(*) > 1
             UNION
             SELECT {KEY} FROM all_after WHERE {KEY} IS NOT NULL GROUP BY 1 HAVING count(*) > 1
         ), before AS ({}), after AS ({})",
        alone("all_before"),
        alone("all_after"),
    )
}

/// What to say about the rows of which nobody can tell which one they belong to.
fn without_key(
    reading: &Reading<'_>,
    tables: [&Table; 2],
    keys: [&Column; 2],
) -> Result<Vec<String>, Failure> {
    let sql = format!(
        "{} SELECT (SELECT count(*) FROM all_before), (SELECT count(*) FROM all_after),
             count(*) FILTER ({KEY} IS NULL), count(*) FILTER ({KEY} IN (FROM twice))
         FROM (SELECT {KEY} FROM all_before UNION ALL SELECT {KEY} FROM all_after)",
        joined(tables, keys)
    );
    let (before, after, empty, twice): (u64, u64, u64, u64) = reading.one(&sql, |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    })?;
    reading.refuse_large(before)?;
    reading.refuse_large(after)?;
    let key = &keys[0].name;
    let mut left_out = Vec::new();
    if twice > 0 {
        let rows = counted(twice, "row", "rows");
        left_out.push(format!(
            "{rows} left out, because the same {key} is there more than once"
        ));
    }
    if empty > 0 {
        let rows = counted(empty, "row", "rows");
        left_out.push(format!("{rows} without {key} left out"));
    }
    Ok(left_out)
}

/// Columns that cannot be compared.
fn only_in_one([before, after]: [&Table; 2], keys: [&String; 2]) -> Vec<String> {
    let only = |one: &Table, other: &Table| {
        let mut own = one.columns.iter().map(|column| &column.name);
        let is_alone = |name: &&String| {
            !keys.contains(name) && other.columns.iter().all(|column| column.name != **name)
        };
        let first = own.find(is_alone)?;
        let more = own.filter(is_alone).count() as u64;
        Some(match more {
            0 => format!("{first} is only in {}", one.called),
            _ => format!(
                "{first} and {} are only in {}",
                counted(more, "more column", "more columns"),
                one.called
            ),
        })
    };
    [only(before, after), only(after, before)]
        .into_iter()
        .flatten()
        .collect()
}

/// Those with the most differences, and a few others that say what a row is.
fn columns_to_show<'a>(both: Vec<Both<'a>>, left_out: &mut Vec<String>) -> Vec<Both<'a>> {
    let mut order: Vec<usize> = (0..both.len()).collect();
    order.sort_by_key(|&at| Reverse(both[at].different));
    let differ = both.iter().filter(|one| one.different > 0).count();
    let kept = differ.min(MOST_DIFFERENT);
    // Without any difference there is more room.
    let others = MOST_OTHERS + 2 * usize::from(kept == 0);
    let shown = |at: usize| {
        let place = order.iter().position(|&one| one == at).unwrap_or_default();
        place < kept || (place >= differ && place < differ + others)
    };
    let hidden = |is_different: bool| {
        let hidden = both.iter().enumerate();
        let hidden = hidden.filter(|(at, one)| !shown(*at) && (one.different > 0) == is_different);
        hidden.count() as u64
    };
    for (is_different, words) in [(true, "with differences"), (false, "without a difference")] {
        let count = hidden(is_different);
        if count > 0 {
            let more = counted(count, "more column", "more columns");
            left_out.push(format!("{more} {words} not shown"));
        }
    }
    let is_shown: Vec<bool> = (0..both.len()).map(shown).collect();
    let shown = both.into_iter().zip(is_shown);
    let shown = shown.filter_map(|(one, is_shown)| is_shown.then_some(one));
    shown
        .enumerate()
        .map(|(at, one)| Both { at, ..one })
        .collect()
}

/// How many rows of each kind are shown.
fn room_for(there: [u64; 3]) -> [usize; 3] {
    let mut room = [0; 3];
    let mut left = MOST;
    while left > 0 {
        let before = left;
        for (room, there) in room.iter_mut().zip(there) {
            if left > 0 && (*room as u64) < there {
                *room += 1;
                left -= 1;
            }
        }
        if left == before {
            break;
        }
    }
    room
}

fn read(
    reading: &Reading<'_>,
    joined: &str,
    shown: &[Both<'_>],
    is: Is,
    filter: &str,
    most: usize,
) -> Result<Vec<Row>, Failure> {
    if most == 0 {
        return Ok(Vec::new());
    }
    // Both tables can have the same names, so each value is worked out before they are joined.
    let side = |table: &str, column: for<'a> fn(&'a Both<'_>) -> &'a Column| {
        let values = shown.iter().enumerate().map(|(i, one)| {
            let [number, words] = value_sql(column(one));
            format!(", {number} AS \"cakrawala number {i}\", {words} AS \"cakrawala words {i}\"")
        });
        format!("(SELECT *{} FROM {table})", values.collect::<String>())
    };
    let values = (0..shown.len()).map(|i| {
        let side =
            |of: &str| format!(", {of}.\"cakrawala number {i}\", {of}.\"cakrawala words {i}\"");
        side("b") + &side("n") + &format!(", coalesce({}, false)", shown[i].differs())
    });
    let sql = format!(
        "{joined} SELECT coalesce(b.{KEY}, n.{KEY}){} FROM {} b FULL JOIN {} n ON {SAME}
         WHERE {filter} ORDER BY coalesce(b.{PLACE}, n.{PLACE}) LIMIT {most}",
        values.collect::<String>(),
        side("before", |one| one.before),
        side("after", |one| one.after),
    );
    reading.all(&sql, |row| {
        let values = (0..shown.len()).map(|i| {
            let at = 1 + 5 * i;
            Ok(Raw {
                both: [
                    (row.get(at)?, row.get(at + 1)?),
                    (row.get(at + 2)?, row.get(at + 3)?),
                ],
                is_different: row.get(at + 4)?,
            })
        });
        Ok(Row {
            is,
            key: row.get(0)?,
            values: values.collect::<duckdb::Result<_>>()?,
        })
    })
}

fn heads(key: &str, shown: &[Both<'_>], called: [&String; 2]) -> Vec<Head> {
    let mut heads = vec![Head::words(key)];
    for one in shown {
        let head = |name: String| match one.is_number() {
            true => Head::number(name),
            false => Head::words(name),
        };
        let name = &one.after.name;
        match one.different {
            0 => heads.push(head(name.clone())),
            _ => heads.extend(called.map(|called| head(format!("{name}, {called}")))),
        }
    }
    // What the colour says, in a word.
    heads.push(Head::words(""));
    heads
}

fn sheet_row(row: &Row, shown: &[Both<'_>]) -> SheetRow {
    let mut cells = Vec::new();
    for one in shown {
        let raw = &row.values[one.at];
        let [before, after] = both_values(one, raw);
        if one.different == 0 {
            let value = if row.is == Is::Gone { before } else { after };
            cells.push(SheetCell::or_empty(value));
            continue;
        }
        let is_changed = row.is == Is::Changed && raw.is_different;
        let said = match is_changed {
            true => said(before.as_ref(), after.as_ref()),
            false => Vec::new(),
        };
        cells.push(match row.is {
            Is::New => Shows::None.into(),
            _ => SheetCell::or_empty(before),
        });
        cells.push(match (row.is, after) {
            (Is::Gone, _) => Shows::None.into(),
            (_, Some(after)) if is_changed => {
                SheetCell::weighted(after, Weight::Strong).saying(said)
            }
            (_, after) => SheetCell::or_empty(after).saying(said),
        });
    }
    let (kind, word) = match row.is {
        Is::Changed => (RowKind::Changed, "changed"),
        Is::Gone => (RowKind::Gone, "gone"),
        Is::New => (RowKind::New, "new"),
        Is::Same => (RowKind::Plain, "same"),
    };
    let weight = match row.is {
        Is::Same => Weight::Soft,
        _ => Weight::Plain,
    };
    cells.push(SheetCell::weighted(Val::Words(word.to_owned()), weight));
    SheetRow {
        kind,
        ..SheetRow::new(&row.key, cells)
    }
}

fn both_values(one: &Both<'_>, raw: &Raw) -> [Option<Val>; 2] {
    let [before, after] = &raw.both;
    let value = |column: &Column, (number, words): &(Option<f64>, Option<String>)| {
        value_of(column, *number, words.clone())
    };
    let both = [value(one.before, before), value(one.after, after)];
    // Two that are different must not look the same, because the page rounds.
    match (&both, &before.1, &after.1) {
        ([Some(one), Some(other)], Some(first), Some(second))
            if raw.is_different && first != second && look_alike(one, other) =>
        {
            [first, second].map(|words| Some(Val::Words(words.clone())))
        }
        _ => both,
    }
}

/// Whether the page writes both in the same way: a number with two digits behind the point, or
/// three digits below 1, and a moment in whole seconds.
fn look_alike(one: &Val, other: &Val) -> bool {
    let written = |number: f64| match number.abs() < 1.0 {
        true => format!("{number:.2e}"),
        false => format!("{number:.2}"),
    };
    match (one, other) {
        (Val::Number(one), Val::Number(other)) => written(*one) == written(*other),
        (Val::When { time: one, .. }, Val::When { time: other, .. }) => {
            (one / 1000.0).floor() == (other / 1000.0).floor()
        }
        _ => one == other,
    }
}

/// What the pointer says about a value that changed.
fn said(before: Option<&Val>, after: Option<&Val>) -> Vec<Said> {
    let value = |name: &str, value: Option<&Val>| Said {
        name: name.to_owned(),
        value: value.cloned().unwrap_or(Val::Words("empty".to_owned())),
    };
    let mut said = vec![value("Before", before), value("After", after)];
    if let (Some(Val::Number(before)), Some(Val::Number(after))) = (before, after) {
        let name = if after < before { "Less" } else { "More" };
        let change = (after - before).abs();
        // Two very large ones can be farther apart than a number can say.
        said.extend(change.is_finite().then(|| Said::number(name, change)));
    }
    said
}

#[cfg(test)]
mod tests {
    use super::room_for;
    use crate::parts::sheet::tests::{heads, names, number, sheet, words};
    use crate::parts::testing::why_nothing;
    use crate::parts::{Figure, RowKind, Said, Shows, Val};

    fn compared(before: &str, after: &str) -> Result<Figure, String> {
        let both = [("before", before), ("after", after)];
        crate::parts::testing::compared(&both, "table_diff, by = \"id\"")
    }

    fn last_words(figure: &Figure) -> Vec<&str> {
        let rows = sheet(figure).rows.iter();
        rows.map(|row| words(row.cells.last().expect("a word")))
            .collect()
    }

    const BEFORE: &str = "FROM (VALUES (101, 'Harbour', 412), (102, 'Old town', 336),
                          (103, 'Kiosk', 58)) AS t(id, shop, cups)";
    const AFTER: &str = "FROM (VALUES (101, 'Harbour', 412), (102, 'Old town', 351),
                         (104, 'Market', 187)) AS t(id, shop, cups)";

    #[test]
    fn what_differs_comes_first_and_has_a_word() {
        let got = compared(BEFORE, AFTER).expect("a table");
        let table = sheet(&got);
        assert_eq!(
            heads(table),
            ["id", "shop", "cups, before", "cups, after", ""]
        );
        assert_eq!(names(table), ["102", "103", "104", "101"]);
        assert_eq!(last_words(&got), ["changed", "gone", "new", "same"]);
        let kinds: Vec<RowKind> = table.rows.iter().map(|row| row.kind).collect();
        assert_eq!(
            kinds,
            [
                RowKind::Changed,
                RowKind::Gone,
                RowKind::New,
                RowKind::Plain
            ]
        );
        let cups = |at: usize| [1, 2].map(|i| number(&table.rows[at].cells[i]));
        assert_eq!(cups(0), [Some(336.0), Some(351.0)]);
        assert_eq!(cups(1), [Some(58.0), None]);
        assert_eq!(cups(2), [None, Some(187.0)]);
        assert_eq!(words(&table.rows[1].cells[0]), "Kiosk");
        assert_eq!(
            table.rows[0].cells[2].said,
            [
                Said::number("Before", 336.0),
                Said::number("After", 351.0),
                Said::number("More", 15.0)
            ]
        );
        assert_eq!(got.about, "before and after, matched by id");
        assert_eq!(
            got.now,
            [
                Said::share("Different", 3, 4, "all"),
                Said::rows("Changed", 1),
                Said::rows("Gone", 1),
                Said::rows("New", 1)
            ]
        );
        assert!(got.left_out.is_empty());
    }

    /// Nobody can say which of two rows with the same key is meant.
    #[test]
    fn a_key_that_is_there_twice_is_said() {
        let before =
            format!("{BEFORE} UNION ALL SELECT 102, 'Old town', 1 UNION ALL SELECT NULL, 'x', 1");
        let got = compared(&before, AFTER).expect("a table");
        assert_eq!(names(sheet(&got)), ["103", "104", "101"]);
        assert_eq!(
            got.left_out,
            [
                "3 rows left out, because the same id is there more than once",
                "1 row without id left out"
            ]
        );
        assert_eq!(got.now[0], Said::share("Different", 2, 3, "all"));
        let twice = "SELECT 1 AS id FROM range(2)";
        let none = compared(twice, twice).expect("nothing");
        assert_eq!(
            why_nothing(&none),
            "There is nothing to compare, because no row has a `id` of its own."
        );
    }

    /// The same as in `cakrawala compare`.
    #[test]
    fn the_last_digits_do_not_count() {
        let got = compared(
            "SELECT 1 AS id, 0.3::DOUBLE AS n",
            "SELECT 1.0::DOUBLE AS id, 0.1::DOUBLE + 0.2::DOUBLE AS n",
        );
        let got = got.expect("a table");
        assert_eq!(last_words(&got), ["same"]);
        assert_eq!(got.now, [Said::share("Different", 0, 1, "all")]);
        // Here they do, and one has to see it.
        let got = compared(
            "SELECT 1 AS id, 4.001 AS n, NULL AS w",
            "SELECT 1 AS id, 4.002 AS n, 'x' AS w",
        );
        let got = got.expect("a table");
        let cells = &sheet(&got).rows[0].cells;
        assert_eq!([&cells[0], &cells[1]].map(words), ["4.001", "4.002"]);
        assert_eq!(cells[2].shows, Shows::Empty);
        assert_eq!(cells[3].said[0], Said::words("Before", "empty"));
        assert!(
            matches!(&cells[3].shows, Shows::Value { value: Val::Words(word), .. } if word == "x")
        );
    }

    /// Also where something else in the row changed, and another row has a real difference there.
    #[test]
    fn a_value_that_only_has_other_last_digits_is_not_marked() {
        let got = compared(
            "FROM (VALUES (1, 0.3::DOUBLE, 1), (2, 5, 1)) AS t(id, n, m)",
            "FROM (VALUES (1, 0.1::DOUBLE + 0.2::DOUBLE, 2), (2, 6, 1)) AS t(id, n, m)",
        );
        let got = got.expect("a table");
        let rows = &sheet(&got).rows;
        assert_eq!([0, 1].map(|at| rows[0].cells[at].said.len()), [0, 0]);
        assert!(number(&rows[0].cells[0]).is_some());
        assert_eq!(rows[0].cells[3].said.len(), 3);
        assert_eq!(rows[1].cells[1].said.len(), 3);
    }

    #[test]
    fn much_of_one_kind_does_not_hide_the_others() {
        assert_eq!(room_for([1000, 1, 2]), [17, 1, 2]);
        assert_eq!(room_for([0, 0, 3]), [0, 0, 3]);
        assert_eq!(room_for([9, 9, 9]), [7, 7, 6]);
        let before = "SELECT i AS id, i AS n FROM range(100) AS r(i)";
        let after = "SELECT i AS id, i + (i % 2) AS n FROM range(1, 101) AS r(i)";
        let got = compared(before, after).expect("a table");
        assert_eq!(sheet(&got).rows.len(), 20);
        assert_eq!(
            got.left_out,
            [
                "32 more rows with a difference not shown",
                "49 more rows without a difference not shown"
            ]
        );
    }

    #[test]
    fn columns_without_room_or_a_partner_are_said() {
        let before =
            "SELECT 1 AS id, 1 AS a, 1 AS b, 1 AS c, 1 AS d, 1 AS e, 1 AS f, 1 AS g, 1 AS old";
        let after = "SELECT 1 AS id, 2 AS a, 2 AS b, 2 AS c, 2 AS d, 1 AS e, 1 AS f, 1 AS g, 1 AS x, 1 AS y";
        let got = compared(before, after).expect("a table");
        assert_eq!(sheet(&got).heads.len(), 1 + 6 + 2 + 1);
        assert_eq!(
            got.left_out,
            [
                "old is only in before",
                "x and 1 more column are only in after",
                "1 more column with differences not shown",
                "1 more column without a difference not shown"
            ]
        );
        let why = compared("SELECT 1 AS a", after).expect_err("no key");
        assert!(why.contains("`before` has no column `id`"), "{why}");
        let none = compared("SELECT 1 AS id WHERE false", "SELECT 1 AS id WHERE false");
        assert!(why_nothing(&none.expect("nothing")).starts_with("There is nothing"));
    }

    #[test]
    fn a_long_number_is_the_same_with_and_without_a_point() {
        for (before, after) in [
            ("1234567890123456.0::DOUBLE", "1234567890123456"),
            (
                "1234567890123456789.00::DECIMAL(38, 2)",
                "1234567890123456789",
            ),
        ] {
            let [before, after] = [before, after].map(|id| format!("SELECT {id} AS id, 1 AS n"));
            let got = compared(&before, &after).expect("a table");
            assert_eq!(last_words(&got), ["same"], "{before}");
        }
    }

    #[test]
    fn a_change_too_large_for_a_number_is_not_said() {
        let row = |n: &str| format!("SELECT 1 AS id, {n}::DOUBLE AS n");
        let got = compared(&row("-1.7e308"), &row("1.7e308")).expect("a table");
        assert!(!format!("{got:?}").contains("inf"), "{got:?}");
    }
}
