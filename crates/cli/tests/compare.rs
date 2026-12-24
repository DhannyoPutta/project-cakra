//! Two results of one step, side by side. Every difference is put there on purpose, so
//! one that is not found or not real is a mistake of ours.

use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use cakrawala_engine::command::OUTPUT;
use cakrawala_engine::limits::{Limits, Over, SetBy};
#[cfg(unix)]
use cakrawala_engine::proposal::compare::Unseen;
use cakrawala_engine::proposal::compare::{Compared, Comparing, Counts, Example, Nearly, Table};
use cakrawala_engine::run::{Engine, Failure, Job, Why};

mod common;

use common::{Demo, duck};

fn compare(before: &str, now: &str) -> Compared {
    compare_steps("[nodes.x]\ncode = \"x.sql\"\n", "x.sql", before, now)
}

/// The results of a step with one file, with this in it before and now.
fn compare_steps(step: &str, file: &str, before: &str, now: &str) -> Compared {
    let demo = Demo::new(step, &[(file, before)]);
    let engine = duck();
    let give = |text: &str| {
        demo.write(file, text);
        let mut saved = demo.run(&engine).expect("it runs");
        saved.results.remove(OUTPUT).expect("a result")
    };
    let has_order = [before, now].iter().any(|text| text.contains("ORDER BY"));
    let (before, now) = (give(before), give(now));
    let stop = AtomicBool::new(false);
    Comparing::new(&demo.store, &engine, Limits::default(), &stop)
        .compare(&before, &now, has_order, 1)
        .expect("compared")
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

/// The same but for what the last digits say, and that is said too.
fn last_digits(rows: Option<u64>) -> Compared {
    Compared::Nearly(Nearly {
        rows,
        last_digits: true,
        ..Nearly::default()
    })
}

#[test]
fn another_order_and_the_last_digits_are_no_difference() {
    let other = ZONES.replace("range(1, 266)", "range(265, 0, -1)");
    assert_eq!(compare(ZONES, &other), Compared::Same(Some(265)));
    let other = "SELECT 'zone ' || i AS zone, i * 10 AS trips, i / 7 * (1 + 3e-13) AS fare
                 FROM range(265, 0, -1) t(i)";
    assert_eq!(compare(ZONES, other), last_digits(Some(265)));
    // Without anything that names a row.
    let many = "SELECT i / 7 AS fare FROM range(1, 266) t(i) UNION ALL SELECT i / 7 FROM range(1, 266) t(i)";
    let other = many.replace("i / 7", "i / 7 * (1 + 3e-13)");
    assert_eq!(compare(many, &other), last_digits(Some(530)));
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
        Compared::Nearly(Nearly {
            rows: Some(3),
            last_digits: false,
            order: true,
            written: false
        })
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

/// With a key and without one, a change is found also if the step says that case and
/// accents do not count, which stays with a column.
#[test]
fn a_collation_hides_no_difference() {
    let (before, now) = ("'José'", "'JOSE' COLLATE NOCASE.NOACCENT");
    for id in ["i", "1"] {
        let sql = |name: &str| format!("SELECT {id} AS id, {name} AS name FROM range(3) t(i)");
        let table = table(&sql(before), &sql(now));
        assert_eq!(table.rows.same, 0, "{table:?}");
    }
    // It could also make two rows look like one.
    let names = "SELECT * FROM (VALUES ('a' COLLATE NOCASE, 1), ('A', 2)) t(name, n)";
    let table = table(names, &names.replace("2)", "3)"));
    assert_eq!(table.key, ["name"]);
    assert_eq!(table.rows, counts(2, 2, 1, 1));
}

/// As a text, both are `1`.
#[test]
fn the_kind_of_a_value_in_a_union_counts() {
    let one = |kind: &str| {
        format!("union_value({kind} := 1)::UNION(paid INT, refunded INT, note VARCHAR)")
    };
    for id in ["i", "1"] {
        for around in [("", ""), ("[", "]"), ("{'a': ", "}")] {
            let sql = |kind: &str| {
                let value = format!("{}{}{}", around.0, one(kind), around.1);
                format!("SELECT {id} AS id, {value} AS v FROM range(3) t(i)")
            };
            let table = table(&sql("paid"), &sql("refunded"));
            assert_eq!(table.rows.same, 0, "{id} {around:?}");
            let shown = shown(&table).join(" ");
            assert!(
                shown.contains("paid") && shown.contains("refunded"),
                "{shown}"
            );
            assert_eq!(
                compare(&sql("paid"), &(sql("paid") + " ")),
                Compared::Same(Some(3))
            );
        }
    }
}

/// It can have a value of any kind, and as a text many of them look alike.
#[test]
fn the_kind_of_a_value_in_a_variant_counts() {
    let before = ["1", "DATE '2026-01-01'", "NULL"];
    let now = ["'1'", "'2026-01-01'", "'NULL'"];
    let sql = |values: [&str; 3], id: &str, around: (&str, &str)| {
        let rows = values.iter().enumerate().map(|(at, value)| {
            let id = if id == "at" { at } else { 1 };
            format!("({id}, {}({value})::VARIANT{})", around.0, around.1)
        });
        let rows = rows.collect::<Vec<_>>().join(", ");
        format!("SELECT * FROM (VALUES {rows}) t(id, v)")
    };
    for id in ["at", "1"] {
        for around in [("", ""), ("[", "]"), ("{'a': ", "}")] {
            let table = table(&sql(before, id, around), &sql(now, id, around));
            assert_eq!(table.rows.same, 0, "{id} {around:?}");
            for example in &table.examples {
                assert_ne!(example.before, example.now, "{:?}", shown(&table));
            }
        }
    }
    let alone = ("", "");
    let same = sql(before, "at", alone) + " ORDER BY id";
    let rows = Some(3);
    assert_eq!(
        compare(&sql(before, "at", alone), &same),
        Compared::Same(rows)
    );
    let table = table(&sql(before, "at", alone), &sql(now, "at", alone));
    assert_eq!(
        shown(&table),
        [
            "0: 1 (INT32) -> 1 (VARCHAR)",
            "1: 2026-01-01 (DATE) -> 2026-01-01 (VARCHAR)",
            "2: nothing -> NULL (VARCHAR)",
        ]
    );
}

#[test]
fn a_month_is_not_30_days() {
    let sql = |time: &str| format!("SELECT i AS id, INTERVAL '{time}' AS t FROM range(3) t(i)");
    let table = table(&sql("1 month"), &sql("30 days"));
    assert_eq!(table.rows, counts(3, 3, 0, 3));
}

/// Such as in a `top 10`, where the order is what counts.
#[test]
fn another_order_is_said_if_the_step_has_one() {
    let sql = |id: &str, order: &str| {
        format!("SELECT {id} AS id, i / 7 AS v FROM range(1, 200) t(i) ORDER BY i {order}")
    };
    for id in ["i", "1"] {
        assert_eq!(
            compare(&sql(id, ""), &sql(id, "ASC")),
            Compared::Same(Some(199))
        );
        let nearly = Nearly {
            rows: Some(199),
            order: true,
            ..Nearly::default()
        };
        assert_eq!(
            compare(&sql(id, ""), &sql(id, "DESC")),
            Compared::Nearly(nearly)
        );
        let close = sql(id, "DESC").replace("/ 7", "/ 7 * (1 + 4e-16)");
        let nearly = Nearly {
            last_digits: true,
            ..nearly
        };
        assert_eq!(compare(&sql(id, ""), &close), Compared::Nearly(nearly));
        let close = close.replace("DESC", "");
        assert_eq!(compare(&sql(id, ""), &close), last_digits(Some(199)));
    }
}

/// Next to a real difference or another column, only the rows that both have can say it.
#[test]
fn another_order_is_said_next_to_other_differences() {
    let sql = |id: &str, v: &str, order: &str| {
        format!("SELECT {id} AS id, {v} AS v FROM range(1, 200) t(i) ORDER BY i {order}")
    };
    let is_reordered = |before: &str, now: &str| {
        let found = table(before, now);
        assert!(!found.is_order_unknown, "{found:?}");
        found.is_reordered
    };
    for id in ["i", "1"] {
        // Each value is there twice, so that nothing names a row.
        let before = sql(id, "i // 2", "");
        let one = "CASE WHEN i = 77 THEN 5000 ELSE i // 2 END";
        for (more, order, expected) in [
            (one, "DESC", true),
            (one, "ASC", false),
            ("i // 2 AS w, i // 2", "DESC", true),
            ("i // 2 AS w, i // 2", "ASC", false),
        ] {
            let found = is_reordered(&before, &sql(id, more, order));
            assert_eq!(found, expected, "{id} {more} {order}");
        }
        // The first and the last ones are gone, and the others are as before.
        let less = sql(id, "i // 2", "").replace("range(1, 200)", "range(3, 190)");
        assert!(!is_reordered(&before, &less), "{id}");
    }
    // Nobody can say which of the two is gone, but with the first one it is as before.
    let list = |names: &str| {
        format!("SELECT unnest({names}) AS name, unnest(range(9)) // 9 AS n ORDER BY n")
    };
    let two = list("['a', 'b', 'a']");
    assert!(!is_reordered(&two, &list("['b', 'a']")));
    let two = list("['a', 'b', 'b', 'a', 'c']");
    assert!(is_reordered(&two, &list("['c', 'b', 'a', 'b']")));
}

/// Then no row is exactly the same, and the partners say it.
#[test]
fn another_order_is_said_next_to_the_last_digits_and_another_difference() {
    let sql = |more: &str, order: &str| {
        format!("SELECT 1 AS id, i / 7{more} AS v FROM range(1, 200) t(i) ORDER BY i {order}")
    };
    let close = " * (1 + 1e-14) + (i = 5)::INT";
    let found = |order: &str| {
        let found = table(&sql("", ""), &sql(close, order));
        assert_eq!((found.rows.same, found.last_digits), (198, true));
        (found.is_reordered, found.is_order_unknown)
    };
    assert_eq!(found("DESC"), (true, false));
    assert_eq!(found(""), (false, false));
    // With so many differences, nobody tries all of it.
    let many = |more: &str, order: &str| sql(more, order).replace("200", "9000");
    let found = table(&many("", ""), &many(" * (1 + 1e-14) + i % 2", "DESC"));
    assert_eq!(
        (found.is_reordered, found.is_order_unknown),
        (false, true),
        "{:?}",
        found.rows
    );
}

/// How far two numbers may be apart, with a key and without one. Whole numbers can be the
/// number of a customer, also in a DOUBLE: Python makes one of them as soon as one is
/// missing.
#[test]
fn only_the_last_digits_of_a_fraction_may_differ() {
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Is {
        Same,
        Close,
        Other,
    }
    use Is::{Close, Other, Same};
    let cases = [
        ("1.000000004::DOUBLE", "0.9999999996::DOUBLE", Other),
        ("1234567.375::DOUBLE", "1234567.3749999998::DOUBLE", Close),
        ("1234567.375::DOUBLE", "1234567.37501::DOUBLE", Other),
        ("0.0::DOUBLE", "-0.0::DOUBLE", Same),
        ("'nan'::DOUBLE", "'nan'::DOUBLE", Same),
        ("5::DOUBLE", "'inf'::DOUBLE", Other),
        ("-5::DOUBLE", "5::DOUBLE", Other),
        ("0::DOUBLE", "1e-300::DOUBLE", Other),
        ("3::DOUBLE", "3.0000000000000004::DOUBLE", Close),
        ("1234567890::DOUBLE", "1234567891::DOUBLE", Other),
        ("1234567890124::DOUBLE", "1234567890125::DOUBLE", Other),
        ("1e15::DOUBLE", "1e15::DOUBLE + 1", Other),
        // A FLOAT has fewer digits.
        ("(1 / 7)::FLOAT", "(1 / 7 * 1.0000001)::FLOAT", Close),
        ("(1 / 7)::FLOAT", "(1 / 7 * 1.00001)::FLOAT", Other),
        ("1234567::FLOAT", "1234568::FLOAT", Other),
    ];
    for kind in ["DOUBLE", "FLOAT"] {
        for expected in [Same, Close, Other] {
            let cases = cases.iter().filter(|case| case.2 == expected);
            let cases: Vec<_> = cases.filter(|case| case.0.contains(kind)).collect();
            // Each of them twice has no name.
            for copies in [1, 2] {
                let sql = |of: fn(&(&'static str, &'static str, Is)) -> &'static str| {
                    let rows = cases.iter().enumerate();
                    let rows =
                        rows.map(|(at, case)| format!("('case {at}', ({})::{kind})", of(case)));
                    let rows = rows.collect::<Vec<_>>().join(", ");
                    format!("SELECT name, v FROM (VALUES {rows}) t(name, v), range({copies})")
                };
                if cases.is_empty() {
                    continue;
                }
                let compared = compare(&sql(|case| case.0), &sql(|case| case.1));
                let rows = (cases.len() * copies) as u64;
                match expected {
                    Same => assert_eq!(compared, Compared::Same(Some(rows))),
                    Close => assert_eq!(compared, last_digits(Some(rows)), "{cases:?}"),
                    Other => match compared {
                        Compared::Table(table) => {
                            assert_eq!(table.rows.same, 0, "{cases:?} {table:?}");
                        }
                        other => panic!("{cases:?} {other:?}"),
                    },
                }
            }
        }
    }
}

/// A DOUBLE has no place for the last digits of a long number, so another customer comes out.
#[test]
fn a_whole_number_that_became_a_double_is_compared_exactly() {
    for id in ["i", "1"] {
        let sql = |kind: &str| {
            format!(
                "SELECT {id} AS id, (9007199254740993 + 2 * i)::{kind} AS customer FROM range(3) t(i)"
            )
        };
        assert_eq!(table(&sql("BIGINT"), &sql("DOUBLE")).rows.same, 0, "{id}");
        assert_eq!(table(&sql("DOUBLE"), &sql("BIGINT")).rows.same, 0, "{id}");
        let small = |kind: &str| sql(kind).replace("9007199254740993", "5");
        assert_eq!(table(&small("BIGINT"), &small("DOUBLE")).rows.same, 3);
    }
}

#[test]
fn close_numbers_next_to_real_differences_are_said() {
    for id in ["i", "1"] {
        let sql =
            |more: &str| format!("SELECT {id} AS id, i / 7 {more} AS v FROM range(1, 20) t(i)");
        let found = table(&sql(""), &sql("* (1 + 4e-16) + (i = 5)::INT"));
        assert_eq!(found.rows.same, 18);
        assert!(found.last_digits);
        assert!(!table(&sql(""), &sql("+ (i = 5)::INT")).last_digits);
    }
}

#[test]
fn close_money_without_a_key_is_compared_too() {
    // Money, 1,000 times, with other last digits and one real difference.
    let money = |more: &str| {
        format!(
            "SELECT 'a' AS shop, round(i * 1.005, 3)::DOUBLE {more} AS paid
             FROM range(1, 1000) t(i) UNION ALL SELECT 'a', 5.025"
        )
    };
    let other = money("* (1 + 4e-16) + (i = 77)::INT");
    let table = table(&money(""), &other);
    assert_eq!(table.rows, counts(1000, 1000, 999, 0));
    // As it is in the result, not rounded.
    assert_eq!(
        shown(&table),
        [": 77.385 a -> -", ": - -> 78.38500000000003 a"]
    );
}

/// Many scores of a model are so close to each other that each has several that could be its
/// partner. All have one, because each was only moved a little.
#[test]
fn close_numbers_leave_nobody_alone_who_could_have_a_partner() {
    let scores = |kind: &str, noise: &str| {
        let score = "0.99 + 0.01 * (hash(i) % 1000003) / 1000003.0";
        format!("SELECT 'model' AS name, (({score}){noise})::{kind} AS score FROM range(6000) t(i)")
    };
    // Many groups of values that are less than one step apart.
    let groups = |kind: &str, width: f64, noise: &str| {
        let noise = noise.replace("STEP", &format!("{:e}", width * 1.2));
        format!(
            "SELECT 'x' AS name, ((1.37 + g) * (1 + k * {:e}{noise}))::{kind} AS score
             FROM range(300) a(g), range(5) b(k)",
            width * 0.4
        )
    };
    let noise = " + ((hash(g, k) % 1001) / 1000.0 - 0.5) * STEP";
    let step = " * (1 + ((hash(i, 'n') % 3)::INT - 1) * 1.2e-7)";
    for (before, now, rows) in [
        (scores("FLOAT", ""), scores("FLOAT", step), 6000),
        (
            groups("FLOAT", 1e-6, ""),
            groups("FLOAT", 1e-6, noise),
            1500,
        ),
        (
            groups("DOUBLE", 1e-12, ""),
            groups("DOUBLE", 1e-12, noise),
            1500,
        ),
    ] {
        assert_eq!(compare(&before, &now), last_digits(Some(rows)), "{now}");
        // One that is really different does not take the partner of another one.
        let score = "score + (row_number() OVER () = 700)::INT AS score";
        let other = table(&before, &format!("SELECT name, {score} FROM ({now})"));
        assert_eq!(other.rows, counts(rows, rows, rows - 1, 0), "{now}");
        assert!(other.last_digits);
    }
}

/// Then each row can only have a partner that is close in every column.
#[test]
fn close_numbers_in_several_columns_change_partners() {
    let sql = |noise: &str| {
        let value = |at: u32| {
            let noise = noise.replace("AT", &at.to_string());
            format!("({at}.37 + hash(g, {at}) % 100) * (1 + k * 4e-13{noise}) AS v{at}")
        };
        let values = [value(1), value(2), value(3)].join(", ");
        format!("SELECT 'x' AS name, {values} FROM range(300) a(g), range(5) b(k)")
    };
    let noise = " + ((hash(g, k, AT) % 1001) / 1000.0 - 0.5) * 1.2e-12";
    assert_eq!(compare(&sql(""), &sql(noise)), last_digits(Some(1500)));
    // The large ones are whole, and those have to be the same. So 3.5 million has to give its
    // partner to one that can have no other.
    let list = |values: &str| format!("SELECT 1 AS id, unnest([{values}])::FLOAT AS v");
    let before = list("3500000, 3500003.5, 7, 7");
    let now = list("3500000, 3499997.5, 7, 7");
    assert_eq!(compare(&before, &now), last_digits(Some(4)));
}

/// Then each of thousands of rows could be the partner of thousands of others, and nobody can
/// try all of that.
#[test]
fn rows_that_may_have_a_partner_are_not_called_different() {
    // `one` row is really another one.
    let sql = |noise: &str, one: &str| {
        let value = |at: u32| {
            let noise = noise.replace("AT", &at.to_string());
            format!("(1.5 + (hash(i, {at}) % 1000003 / 1000003.0{noise}) * 8e-12) AS v{at}")
        };
        format!(
            "SELECT v1{one} AS v1, v2 FROM (SELECT i, {}, {} FROM range(16000) t(i))",
            value(1),
            value(2)
        )
    };
    let noise = " + ((hash(i, AT, 'n') % 1001) / 1000.0 - 0.5) * 0.3";
    let found = table(&sql("", ""), &sql(noise, " + (i = 77)::INT"));
    let alone = found.rows.gone();
    assert!(
        alone > 1,
        "this has to be too much for the exact way: {found:?}"
    );
    // The row that is really different has no partner, so it does not count.
    assert_eq!(found.rows.added(), alone);
    assert_eq!(found.may_be_close, alone - 1);
    // Each of the other rows is in both. The one at each end is close to some of them, but not
    // to the other one, so it only has a partner if many of these change theirs.
    let and = |end: &str| format!("{} UNION ALL SELECT 1.5 {end}, 1.5", sql("", ""));
    let found = table(&and("- 1e-12"), &and("+ 9e-12"));
    assert_eq!((found.rows.gone(), found.may_be_close), (1, 1));
    // Then nobody else could have one.
    let few = |text: String| text.replace("range(16000)", "range(300)");
    let found = table(&few(sql("", "")), &few(sql(noise, " + (i = 77)::INT")));
    assert_eq!((found.rows.same, found.may_be_close), (299, 0));
}

#[test]
fn a_column_can_have_any_name() {
    let texts = &[("'abc'", "'abd'")][..];
    for (name, values) in [
        (
            "number",
            &[("'abc'", "'abd'"), ("50", "51"), ("1", "2")][..],
        ),
        ("b", texts),
        ("c0", texts),
        ("copy", texts),
        ("a\"b", texts),
    ] {
        for (before, now) in values {
            let quoted = name.replace('"', "\"\"");
            let sql = |value: &str| {
                format!("SELECT 'x' AS same, {value} AS \"{quoted}\" FROM range(200)")
            };
            let table = table(&sql(before), &sql(now));
            assert_eq!(table.rows, counts(200, 200, 0, 0), "{name}");
            assert_eq!(table.examples.len(), 5, "{name} {table:?}");
        }
    }
}

#[test]
fn another_order_of_the_columns_is_said() {
    let before = "SELECT i AS id, i * 2 AS a, i * 3 AS b FROM range(9) t(i)";
    let moved = table(
        before,
        "SELECT i AS id, i * 3 AS b, i * 2 AS a FROM range(9) t(i)",
    );
    assert!(moved.is_moved);
    assert_eq!(moved.rows, counts(9, 9, 9, 0));
    // One that is gone or new moves no other.
    let other = table(
        before,
        "SELECT i AS more, i AS id, i * 3 AS b FROM range(9) t(i)",
    );
    assert!(!other.is_moved);
}

/// Every row is there twice, so nothing names one.
const TWICE: &str = "(SELECT i FROM range(1, 200) t(i), range(2) u(j))";

/// They say why a row is only in one of them, so they come first.
#[test]
fn without_a_key_the_columns_that_differ_are_shown() {
    let sql = |status: &str| {
        format!("SELECT i AS a, i AS b, i AS c, i AS d, i AS e, {status} AS status FROM {TWICE}")
    };
    let table = table(
        &sql("'paid'"),
        &sql("CASE WHEN i = 3 THEN 'stolen' ELSE 'paid' END"),
    );
    assert_eq!(table.columns, ["status", "a", "b", "c"]);
    assert_eq!(
        shown(&table),
        [
            ": paid 3 3 3 -> -",
            ": paid 3 3 3 -> -",
            ": - -> stolen 3 3 3",
            ": - -> stolen 3 3 3"
        ]
    );
}

/// No row may stand there as only in yours and as only in the proposal.
#[test]
fn without_a_key_no_row_looks_like_one_of_the_other_table() {
    let columns = |of: &dyn Fn(usize) -> String| {
        let columns = (0..9).map(|at| format!("{} AS c{at}", of(at)));
        columns.collect::<Vec<_>>().join(", ")
    };
    let before = format!("SELECT {} FROM {TWICE}", columns(&|_| "'x'".to_owned()));
    // In each row, another column is different.
    let other = columns(&|at| format!("CASE WHEN i = {at} THEN 'y' ELSE 'x' END"));
    let table = table(&before, &format!("SELECT {other} FROM {TWICE}"));
    assert_eq!(table.rows, counts(398, 398, 382, 0));
    let of = |side: fn(&Example) -> &Option<Vec<Option<String>>>| {
        table
            .examples
            .iter()
            .filter_map(|it| side(it).as_ref())
            .collect::<Vec<_>>()
    };
    let (gone, added) = (of(|it| &it.before), of(|it| &it.now));
    assert!(!gone.is_empty() && !added.is_empty(), "{table:?}");
    assert!(added.iter().all(|row| !gone.contains(row)), "{table:?}");
}

#[test]
fn without_a_key_long_texts_are_told_apart() {
    for length in [100, 5000] {
        let sql = |end: &str| {
            format!("SELECT 'k' AS k, repeat('x', {length}) || {end} AS t FROM {TWICE}")
        };
        let table = table(&sql("'a'"), &sql("CASE WHEN i = 3 THEN 'b' ELSE 'a' END"));
        let shown = shown(&table);
        let cells: Vec<&str> = shown
            .iter()
            .map(|it| it.trim_start_matches(": - -> "))
            .collect();
        assert_eq!(cells.len(), 4, "{shown:?}");
        assert_ne!(cells[0].trim_end_matches(" -> -"), cells[2], "{shown:?}");
    }
}

/// With a name for each row too, however late the difference comes.
#[test]
fn values_that_differ_late_are_told_apart() {
    let table = table(
        "SELECT 1 AS id, repeat('x', 5000) || 'a' AS t",
        "SELECT 1 AS id, repeat('x', 5000) || 'b' AS t",
    );
    let example = &table.examples[0];
    assert_ne!(example.before, example.now);
}

/// Numbers as they are in the data, and not as they are compared.
#[test]
fn without_a_key_numbers_look_as_they_are() {
    let float =
        |more: &str| format!("SELECT 'x' AS k, (i / 10 {more})::FLOAT AS price FROM {TWICE}");
    let found = table(&float(""), &float("+ (i = 3)::INT"));
    assert_eq!(found.columns, ["price", "k"]);
    let twice = |row: &'static str| [row, row];
    let expected = [twice(": 0.3 x -> -"), twice(": - -> 1.3 x")].concat();
    assert_eq!(shown(&found), expected);

    let found = table(
        &format!("SELECT 'x' AS k, i AS n FROM {TWICE}"),
        &format!("SELECT 'x' AS k, (i + (i = 3)::INT)::DOUBLE AS n FROM {TWICE}"),
    );
    let expected = [twice(": 3 x -> -"), twice(": - -> 4.0 x")].concat();
    assert_eq!(shown(&found), expected);
}

/// The same answer as with a name for each row. Many numbers lie so that their neighbours
/// are on the other side of whatever border.
#[test]
fn close_numbers_in_many_columns_find_each_other_without_a_key() {
    for (kind, more) in [("FLOAT", "1.0000001"), ("DOUBLE", "1.0000000000005")] {
        for (id, from) in [
            ("i", "range(1, 3000) t(i)"),
            ("0", "(SELECT i FROM range(1, 3000) t(i), range(2) u(j))"),
        ] {
            let sql = |more: &str, other: &str| {
                let columns = [1.37, 2.91, 7.77, 0.33, 0.01, 1.0].iter().enumerate();
                let columns = columns.map(|(at, by)| {
                    format!("((i * {by})::{kind} * {more}::{kind} {other})::{kind} AS c{at}")
                });
                let columns = columns.collect::<Vec<_>>().join(", ");
                format!("SELECT {id} AS id, {columns} FROM {from}")
            };
            let rows = if id == "i" { 2999 } else { 5998 };
            let before = sql("1.0", "");
            assert_eq!(
                compare(&before, &sql(more, "")),
                last_digits(Some(rows)),
                "{kind} {id}"
            );
            // And the ones that are not close stay.
            let found = table(&before, &sql(more, "* (1 + (i = 77)::INT / 100)"));
            assert_eq!(found.rows.same, rows * 2998 / 2999, "{kind} {id}");
        }
    }
}

/// An agent could otherwise change three columns a little, and a fourth where it matters.
#[test]
fn columns_that_are_not_shown_are_named() {
    let sql = |more: &str, status: &str| {
        let columns = ["a", "b", "c"].map(|name| format!("i + ({more})::INT AS {name}"));
        format!(
            "SELECT i AS id, {}, {status} AS status FROM range(1, 200) t(i)",
            columns.join(", ")
        )
    };
    let before = sql("false", "'paid'");
    let stolen = sql("i > 50", "CASE WHEN i < 6 THEN 'stolen' ELSE 'paid' END");
    let found = table(&before, &stolen);
    assert_eq!(found.columns, ["a", "b", "c"]);
    assert_eq!(found.others, [("status".to_owned(), 5)]);
    assert_eq!(found.more_others, 0);
    // The rows show a difference.
    assert_eq!(found.examples[0].key, [Some("51".to_owned())]);
    assert!(
        found.examples.iter().all(|it| it.before != it.now),
        "{found:?}"
    );

    let many = |more: &str| {
        let columns = (0..10).map(|at| format!("i {more} AS c{at}"));
        format!(
            "SELECT i AS id, {} FROM range(1, 200) t(i)",
            columns.collect::<Vec<_>>().join(", ")
        )
    };
    let found = table(&many(""), &many("+ (i = 5)::INT"));
    assert_eq!(found.others.len() as u64 + found.more_others, 7);
    assert!(found.more_others > 0);
}

/// Otherwise nobody sees what is different.
#[test]
fn two_values_that_look_the_same_are_told_apart() {
    let sql = |text: &str| format!("SELECT i AS id, {text} AS a FROM range(1) t(i)");
    for (before, now, expected) in [
        ("'a'", "'a '", "0: a -> \"a \""),
        ("'nothing'", "NULL::VARCHAR", "0: \"nothing\" -> nothing"),
        ("''", "NULL::VARCHAR", "0: \"\" -> nothing"),
        (
            "repeat('x', 100) || 'a, the end'",
            "repeat('x', 100) || 'b, the end'",
            "0: …xxxxxxxxxxxxxxxxxxxxa, the end -> …xxxxxxxxxxxxxxxxxxxxb, the end",
        ),
    ] {
        assert_eq!(shown(&table(&sql(before), &sql(now))), [expected]);
    }
    let table = table(
        "SELECT 'c1' AS id, '90210' AS zip, 90210 AS n",
        "SELECT 'c1' AS id, '90211' AS zip, 90211 AS n",
    );
    assert_eq!(table.columns, ["zip", "n"]);
    assert_eq!(table.are_numbers, [false, false, true]);
}

/// A step that writes this with Bash, once before and once now.
#[cfg(unix)]
fn compare_files(gives: &str, before: &str, now: &str) -> Compared {
    let step =
        format!("[nodes.x]\ngives = \"{gives}\"\nrun = [\"bash\", \"x.sh\", \"{{output}}\"]\n");
    compare_steps(&step, "x.sh", before, now)
}

#[cfg(unix)]
#[test]
fn a_csv_file_can_be_the_same_table_and_another_text() {
    let write = |text: &str| format!("printf '{text}' > \"$1\"\n");
    let csv = |before: &str, now: &str| compare_files("csv", &write(before), &write(now));
    let before = "day,paid\\n2026-01-02,5\\n2026-01-03,6\\n";
    for now in [
        "BROKEN REPORT\\n\\nday,paid\\n2026-01-02,5\\n2026-01-03,6\\n",
        "day,paid\\n2026/01/02,5\\n2026/01/03,6\\n",
        "day,paid\\r\\n2026-01-02,5\\r\\n2026-01-03,6\\r\\n",
        "day,paid\\n2026-01-03,6\\n2026-01-02,5\\n",
    ] {
        let written = Nearly {
            rows: Some(2),
            written: true,
            ..Nearly::default()
        };
        assert_eq!(csv(before, now), Compared::Nearly(written), "{now}");
    }
    // Next to a difference in a row, that is said too, but only if it is so.
    let slashes = before
        .replace("-01-", "/01/")
        .replace("day,", "REPORT\\n\\nday,");
    let quoted = "day,paid\\n2026-01-02,\"5\\n\"\\n2026-01-03,6\\n";
    for (before, now, written) in [
        (before, before.replace(",6", ",7"), false),
        (
            before,
            before.replace(",6", ",7") + "2026-01-04,8\\n",
            false,
        ),
        (before, slashes.replace(",6", ",7"), true),
        (
            before,
            before.replace(",6", ",7").replace("\\n", "\\r\\n"),
            true,
        ),
        (quoted, quoted.replace("5\\n", "7\\n"), false),
        // This quote is a part of the text and begins nothing.
        (
            "a,b\\n1,5\" pipe\\n2,x\\n3,x\\n4,x\\n",
            "a,b\\n1,5 pipe\\n2,x\\n3,x\\n4,x\\n".to_owned(),
            false,
        ),
        // The last digits are no other way to write the file.
        (
            "a,b\\nx,0.3\\ny,1\\n",
            "a,b\\nx,0.30000000000000004\\ny,2\\n".to_owned(),
            false,
        ),
    ] {
        let Compared::Table(table) = csv(before, &now) else {
            panic!("a table");
        };
        assert_eq!(table.rows.changed + table.rows.gone(), 1, "{now}");
        assert_eq!(table.is_written, written, "{now}");
    }
    let close = csv("a,b\\nx,0.3\\n", "a,b\\nx,0.30000000000000004\\n");
    assert_eq!(close, last_digits(Some(1)));
}

/// They are looked at in our own process, where nothing else limits the memory. The server of
/// an agent is one of these.
#[cfg(target_os = "linux")]
#[test]
fn large_csv_files_need_little_memory() {
    let most_used = || {
        let status = std::fs::read_to_string("/proc/self/status").expect("the status");
        let mut lines = status
            .lines()
            .filter_map(|line| line.strip_prefix("VmHWM:"));
        let used = lines.next().expect("the memory").trim();
        used.trim_end_matches(" kB")
            .parse::<u64>()
            .expect("a number")
            / 1024
    };
    // What the rest of us needs.
    compare_files("csv", "echo id > \"$1\"", "echo id,name > \"$1\"");
    let start = most_used();
    // No row is in both, and then every row is after a quote that is never closed.
    for more in ["", "echo '0,5\" pipe'; "] {
        let csv = |from: u32, to: u32| {
            format!("(echo id,name; {more}seq -f '%.0f,abc' {from} {to}) > \"$1\"\n")
        };
        let (before, now) = (csv(1, 1_500_000), csv(1_500_001, 3_000_000));
        let Compared::Table(table) = compare_files("csv", &before, &now) else {
            panic!("a table");
        };
        assert!(!table.is_written);
        let used = most_used() - start;
        assert!(used < 40, "{more}{used} MB");
    }
}

#[cfg(unix)]
#[test]
fn a_hidden_file_in_a_folder_is_no_secret() {
    let folder = |more: &str| {
        format!("mkdir -p \"$1/in\"; echo a > \"$1/a.txt\"; echo b > \"$1/in/b.txt\"\n{more}\n")
    };
    let compare = |now: &str| compare_files("folder", &folder(""), &folder(now));
    let same = counts(2, 2, 2, 0);
    let unseen = |name: &str, is_folder, is_hidden| {
        let name = name.to_owned();
        Some(Unseen {
            name,
            is_folder,
            is_hidden,
        })
    };
    let hidden = |name: &str| unseen(name, false, true);
    for (now, counts, hidden) in [
        ("echo all > \"$1/.htaccess\"", same, hidden(".htaccess")),
        ("echo all > \"$1/in/.x\"", same, hidden("in/.x")),
        ("mkdir \"$1/keep\"", same, unseen("keep", true, false)),
        (
            "mkdir -p \"$1/in/.keep\"",
            same,
            unseen("in/.keep", true, true),
        ),
        ("echo c > \"$1/a.txt\"", counts(2, 2, 1, 1), None),
        // The file in it says enough, and a hidden one says more than its folder.
        (
            "mkdir \"$1/n\"; echo c > \"$1/n/c\"",
            counts(2, 3, 2, 0),
            None,
        ),
        ("mkdir \"$1/n\"; echo c > \"$1/n/.c\"", same, hidden("n/.c")),
        ("mv \"$1/a.txt\" \"$1/c.txt\"", counts(2, 2, 1, 0), None),
    ] {
        let unseen = hidden;
        assert_eq!(compare(now), Compared::Files { counts, unseen }, "{now}");
    }
    assert_eq!(compare("true"), Compared::Same(None));
}

#[cfg(unix)]
#[test]
fn two_values_are_shown() {
    let values = |before: &str, now: &str| {
        let write = |value: &str| format!("printf '%s\\n' '{value}' > \"$1\"\n");
        compare_files("value", &write(before), &write(now))
    };
    let both = |before: &str, now: &str| Compared::Values(before.to_owned(), now.to_owned());
    assert_eq!(values("0.3", "0.30000000000000004"), last_digits(None));
    for (before, now) in [
        ("1.10", "1.1"),
        ("98765432100.50", "98765432100.75"),
        ("1234567890123456.0", "1234567890123457.0"),
        ("12345678901234567.0", "12345678901234568.0"),
    ] {
        assert_eq!(values(before, now), both(before, now));
    }
    assert_eq!(values("0.3", "0.31"), both("0.3", "0.31"));
    assert_eq!(values("Paid", "PAID"), both("Paid", "PAID"));
    assert_eq!(values("a", "a\u{1b}[2J "), both("a", "\"a\\u{1b}[2J \""));
    // Leading zeros can be a code.
    assert_eq!(values("007", "7"), both("007", "7"));
}

/// They go to a terminal, and an agent can choose them.
#[test]
fn nothing_shown_can_move_the_cursor() {
    // Nothing in common, so no row is compared.
    let evil = format!("na\u{1b}[31mme{}", "x".repeat(100));
    let other = table(
        &format!("SELECT 1 AS \"{evil}\""),
        "SELECT 1 AS \"\u{1b}[2J\"",
    );
    let names = [&other.columns_gone[..], &other.columns_new].concat();
    assert_eq!(names.len(), 2);
    for name in names {
        assert!(!name.contains('\u{1b}'), "{name:?}");
        assert!(name.chars().count() <= 61, "{name}");
    }

    let table = table(
        "SELECT 1 AS id, 'a' AS \"na\u{1b}[31mme\"",
        "SELECT 1 AS id, 'b\u{1b}[2J' || repeat('x', 500) AS \"na\u{1b}[31mme\"",
    );
    let all = [table.columns.join(" "), shown(&table).join(" ")].join(" ");
    assert!(!all.contains('\u{1b}'), "{all:?}");
    assert!(shown(&table)[0].chars().count() < 100, "{all}");
}

/// Never has enough memory for a job that shares it, and knows what each job got.
struct Tight {
    duck: cakrawala_engine::duck::Duck,
    /// How many share the memory, and the limit for it.
    jobs: Mutex<Vec<(usize, u64)>>,
}

impl Engine for Tight {
    fn run(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure> {
        let limit = job.limits.memory.expect("a limit");
        self.jobs
            .lock()
            .expect("jobs")
            .push((job.sharing, limit.most));
        if job.sharing > 1 {
            let mut failure = Failure::new("too little memory");
            failure.why = Why::Over(Over::Memory(limit));
            return Err(failure);
        }
        self.duck.run(job, stop)
    }

    fn remote_version(&self, _: &str, _: &AtomicBool) -> Result<Option<String>, Failure> {
        unreachable!("this project has only local files")
    }
}

/// What each job got if several compare at the same time.
fn shares(before: &str, now: &str) -> Vec<(usize, u64)> {
    let demo = Demo::new("[nodes.x]\ncode = \"x.sql\"\n", &[("x.sql", before)]);
    let give = |text: &str| {
        demo.write("x.sql", text);
        let mut saved = demo.run(&duck()).expect("it runs");
        saved.results.remove(OUTPUT).expect("a result")
    };
    let (before, now) = (give(before), give(now));
    let engine = Tight {
        duck: duck(),
        jobs: Mutex::default(),
    };
    let limits = Limits::new(SetBy::Project, None, Some(4_000_000_000), None);
    let stop = AtomicBool::new(false);
    let comparing = Comparing::new(&demo.store, &engine, limits, &stop);
    let found = comparing.compare(&before, &now, false, 4);
    assert!(matches!(found, Ok(Compared::Table(_))), "{found:?}");
    engine.jobs.into_inner().expect("jobs")
}

#[test]
fn small_results_share_the_memory_and_can_still_get_all_of_it() {
    let jobs = shares("SELECT 1 AS a", "SELECT 2 AS a");
    assert_eq!(jobs[0], (4, 1_000_000_000));
    assert!(jobs.len() > 1);
    let all = (1, 4_000_000_000);
    assert!(jobs[1..].iter().all(|job| *job == all), "{jobs:?}");
}

#[test]
fn large_results_get_all_of_the_memory_at_once() {
    let rows = |more: u32| format!("SELECT i AS id, hash(i + {more}) AS x FROM range(600000) t(i)");
    let jobs = shares(&rows(0), &rows(1));
    let all = (1, 4_000_000_000);
    assert!(jobs.iter().all(|job| *job == all), "{jobs:?}");
}

/// Knows how many jobs run next to one of something large.
struct Watched {
    duck: cakrawala_engine::duck::Duck,
    /// How many jobs share the memory, for each that runs.
    running: Mutex<Vec<usize>>,
    seen: Mutex<Vec<Vec<usize>>>,
}

impl Engine for Watched {
    fn run(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure> {
        let now = {
            let mut running = self.running.lock().expect("running");
            running.push(job.sharing);
            running.clone()
        };
        self.seen.lock().expect("seen").push(now);
        let done = self.duck.run(job, stop);
        let mut running = self.running.lock().expect("running");
        let place = running.iter().position(|sharing| *sharing == job.sharing);
        running.swap_remove(place.expect("this one"));
        done
    }

    fn remote_version(&self, _: &str, _: &AtomicBool) -> Result<Option<String>, Failure> {
        unreachable!("this project has only local files")
    }
}

#[test]
fn nothing_else_is_compared_next_to_something_large() {
    let rows = |rows: u32, more: u32| {
        format!("SELECT i AS id, hash(i + {more}) AS x FROM range({rows}) t(i)")
    };
    let demo = Demo::new("[nodes.x]\ncode = \"x.sql\"\n", &[("x.sql", "SELECT 1")]);
    let give = |text: &str| {
        demo.write("x.sql", text);
        let mut saved = demo.run(&duck()).expect("it runs");
        saved.results.remove(OUTPUT).expect("a result")
    };
    let sizes = [600_000, 10, 20, 600_001, 30, 40];
    let pairs = sizes.map(|size| (give(&rows(size, 0)), give(&rows(size, 1))));
    let engine = Watched {
        duck: duck(),
        running: Mutex::default(),
        seen: Mutex::default(),
    };
    let stop = AtomicBool::new(false);
    let comparing = Comparing::new(&demo.store, &engine, Limits::default(), &stop);
    std::thread::scope(|scope| {
        for (before, now) in &pairs {
            scope.spawn(|| comparing.compare(before, now, false, 6).expect("compared"));
        }
    });
    let seen = engine.seen.into_inner().expect("seen");
    let is_alone = |jobs: &Vec<usize>| !jobs.contains(&1) || jobs.len() == 1;
    assert!(seen.iter().all(is_alone), "{seen:?}");
    assert!(seen.contains(&vec![1]) && seen.iter().any(|jobs| jobs.len() > 1));
}

#[test]
fn an_empty_table_with_a_fraction_can_be_compared() {
    let empty = |columns: &str| format!("SELECT {columns} FROM range(0) t(i)");
    let found = table(
        &empty("i::DOUBLE AS a, 1 AS b"),
        &empty("i::DOUBLE AS a, 1 AS c"),
    );
    assert_eq!(found.rows, counts(0, 0, 0, 0));
    assert_eq!(found.columns_new, ["c"]);
}
