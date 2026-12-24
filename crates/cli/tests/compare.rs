//! Two results of one step, side by side. Every difference is put there on purpose, so
//! one that is not found or not real is a mistake of ours.

use std::sync::atomic::AtomicBool;

use cakrawala_engine::command::OUTPUT;
use cakrawala_engine::limits::Limits;
use cakrawala_engine::proposal::compare::{Compared, Comparing, Counts, Example, Table};

mod common;

use common::{Demo, duck};

fn compare(before: &str, now: &str) -> Compared {
    let demo = Demo::new("[nodes.x]\ncode = \"x.sql\"\n", &[("x.sql", before)]);
    let engine = duck();
    let give = |sql: &str| {
        demo.write("x.sql", sql);
        let mut saved = demo.run(&engine).expect("it runs");
        saved.results.remove(OUTPUT).expect("a result")
    };
    let (before, now) = (give(before), give(now));
    let comparing = Comparing {
        store: &demo.store,
        engine: &engine,
        limits: Limits::default(),
        stop: &AtomicBool::new(false),
    };
    comparing.compare(&before, &now).expect("compared")
}

fn table(before: &str, now: &str) -> Table {
    match compare(before, now) {
        Compared::Table(table) => table,
        other => panic!("{other:?}"),
    }
}

/// `key: before -> now` for each example.
fn shown(table: &Table) -> Vec<String> {
    let join = |values: &Vec<Option<String>>| {
        let values = values.iter().map(|it| it.as_deref().unwrap_or("nothing"));
        values.collect::<Vec<_>>().join(" ")
    };
    let side = |values: &Option<Vec<_>>| values.as_ref().map_or("-".to_owned(), join);
    let shown = |it: &Example| {
        format!(
            "{}: {} -> {}",
            join(&it.key),
            side(&it.before),
            side(&it.now)
        )
    };
    table.examples.iter().map(shown).collect()
}

fn counts(before: u64, now: u64, same: u64, changed: u64) -> Counts {
    Counts {
        before,
        now,
        same,
        changed,
    }
}

const ZONES: &str =
    "SELECT 'zone ' || i AS zone, i * 10 AS trips, i / 7 AS fare FROM range(1, 266) t(i)";

#[test]
fn each_changed_row_is_found_and_no_other() {
    let table = table(
        ZONES,
        "SELECT zone, CASE WHEN trips IN (30, 40, 70) THEN trips + 1 ELSE trips END AS trips, fare
         FROM (SELECT 'zone ' || i AS zone, i * 10 AS trips, i / 7 AS fare FROM range(1, 266) t(i))
         ORDER BY trips DESC",
    );
    assert_eq!(table.rows, counts(265, 265, 262, 3));
    assert_eq!(
        (&table.key[..], &table.columns[..]),
        (&["zone".to_owned()][..], &["trips".to_owned()][..])
    );
    assert_eq!(
        shown(&table),
        ["zone 3: 30 -> 31", "zone 4: 40 -> 41", "zone 7: 70 -> 71"]
    );
}

#[test]
fn another_order_and_the_last_digits_are_no_difference() {
    let other = "SELECT 'zone ' || i AS zone, i * 10 AS trips, i / 7 * (1 + 3e-13) AS fare
                 FROM range(1, 266) t(i) ORDER BY hash(i)";
    assert_eq!(compare(ZONES, other), Compared::Same(Some(265)));
    // Without anything that names a row.
    let many = "SELECT i / 7 AS fare FROM range(1, 266) t(i) UNION ALL SELECT i / 7 FROM range(1, 266) t(i)";
    let other = many.replace("i / 7", "i / 7 * (1 + 3e-13)") + " ORDER BY 1 DESC";
    assert_eq!(compare(many, &other), Compared::Same(Some(530)));
    // But this is one.
    let other = "SELECT 'zone ' || i AS zone, i * 10 AS trips, i / 7 * (1 + 1e-7) AS fare
                 FROM range(1, 266) t(i)";
    assert_eq!(table(ZONES, other).rows, counts(265, 265, 0, 265));
}

#[test]
fn rows_that_only_one_has_are_shown_as_such() {
    let table = table(
        "SELECT * FROM (VALUES ('a', 1), ('b', 2), ('c', 3)) t(name, n)",
        "SELECT * FROM (VALUES ('b', 2), ('c', 4), ('d', 5), ('e', NULL)) t(name, n)",
    );
    assert_eq!(table.rows, counts(3, 4, 1, 1));
    assert_eq!((table.rows.gone(), table.rows.added()), (1, 2));
    assert_eq!(
        shown(&table),
        ["c: 3 -> 4", "a: 1 -> -", "d: - -> 5", "e: - -> nothing"]
    );
}

#[test]
fn a_pair_of_columns_can_name_a_row() {
    let sales = "SELECT 'shop ' || s AS shop, DATE '2026-01-01' + d::INT AS day, s * d AS sold
                 FROM range(4) a(s), range(30) b(d)";
    let table = table(
        sales,
        &format!(
            "SELECT shop, day, CASE WHEN day = DATE '2026-01-03' AND shop = 'shop 2' THEN 9 ELSE sold END AS sold FROM ({sales})"
        ),
    );
    assert_eq!(table.key, ["shop", "day"]);
    assert_eq!(table.rows, counts(120, 120, 119, 1));
    assert_eq!(shown(&table), ["shop 2 2026-01-03: 4 -> 9"]);
}

#[test]
fn without_a_name_rows_are_only_there_or_not() {
    let table = table(
        "SELECT unnest(['a', 'a', 'b', 'b', 'b', NULL]) AS name",
        "SELECT unnest(['a', 'b', 'b', 'b', 'c', NULL]) AS name",
    );
    assert_eq!(table.rows, counts(6, 6, 5, 0));
    assert_eq!(shown(&table), [": a -> -", ": - -> c"]);
}

#[test]
fn columns_can_come_go_and_change() {
    let table = table(
        "SELECT i AS id, 'x' AS note, i AS n FROM range(3) t(i)",
        "SELECT i AS id, 1.5 AS price, i::VARCHAR AS n FROM range(3) t(i)",
    );
    assert_eq!(table.columns_gone, ["note"]);
    assert_eq!(table.columns_new, ["price"]);
    assert_eq!(
        table.types,
        [("n".to_owned(), "BIGINT".to_owned(), "VARCHAR".to_owned())]
    );
    // What both have is the same.
    assert_eq!(table.rows, counts(3, 3, 3, 0));
}

#[test]
fn odd_values_are_compared_as_they_are() {
    let odd = "SELECT * FROM (VALUES (1, 'nan'::DOUBLE, [1, 2], 'a\"b'), (2, 'inf'::DOUBLE, NULL, NULL), (3, -0.0::DOUBLE, [], '')) t(id, x, l, \"we\"\"ird\")";
    assert_eq!(
        compare(odd, &format!("SELECT * FROM ({odd}) ORDER BY id DESC")),
        Compared::Same(Some(3))
    );
    let other = odd.replace("(2, 'inf'::DOUBLE, NULL", "(2, 5e300::DOUBLE, [7]");
    let table = table(odd, &other);
    assert_eq!(table.rows, counts(3, 3, 2, 1));
    assert_eq!(shown(&table), ["2: inf nothing -> 5e+300 [7]"]);
}

#[test]
fn empty_tables_are_fine() {
    let none = "SELECT 1 AS id, 'a' AS name WHERE false";
    assert_eq!(
        compare(none, &format!("{none} AND 1 = 2")),
        Compared::Same(Some(0))
    );
    let table = table(none, "SELECT 1 AS id, 'a' AS name");
    assert_eq!(table.rows, counts(0, 1, 0, 0));
    assert_eq!(shown(&table), [": - -> 1 a"]);
}

/// They go to a terminal, and an agent can choose them.
#[test]
fn nothing_shown_can_move_the_cursor() {
    let table = table(
        "SELECT 1 AS id, 'a' AS \"na\u{1b}[31mme\"",
        "SELECT 1 AS id, 'b\u{1b}[2J' || repeat('x', 500) AS \"na\u{1b}[31mme\"",
    );
    let all = [table.columns.join(" "), shown(&table).join(" ")].join(" ");
    assert!(!all.contains('\u{1b}'), "{all:?}");
    assert!(shown(&table)[0].chars().count() < 100, "{all}");
}
