//! Tables on the board in another order, and only some of their rows.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

mod common;

use common::Demo;
use common::board::Board;

fn shops() -> Demo {
    let mut rows = "id,shop,visitors\n".to_owned();
    for i in 0..500 {
        let shop = ["Harbour", "station", "Airport", ""][i % 4];
        rows += &format!("{},{shop},{}\n", 10001 + i, (i * 7919) % 500 * 1000);
    }
    Demo::new(
        "[nodes.visits]\ndata = \"visits.csv\"\n\
         [nodes.copy]\ncode = \"copy.sql\"\ninputs = [\"visits\"]\nsave = true\n\
         [nodes.large]\ncode = \"large.sql\"\nsave = true\n",
        &[
            ("visits.csv", &rows),
            ("copy.sql", "SELECT * FROM visits"),
            (
                "large.sql",
                "SELECT 1 AS a, 2 AS b, range AS c FROM range(40000000)",
            ),
        ],
    )
}

fn numbers(page: &Value, column: usize) -> Vec<i64> {
    let rows = page["rows"].as_array().unwrap_or_else(|| panic!("{page}"));
    let number = |row: &Value| {
        row[column]
            .as_str()
            .expect("text")
            .parse()
            .expect("a number")
    };
    rows.iter().map(number).collect()
}

#[test]
fn a_table_is_sorted_and_filtered_as_a_whole() {
    let demo = shops();
    let board = Board::start(&demo, true);
    board.run(&json!({ "step": "copy" }));
    // The file itself, and what a step gave.
    for step in ["visits", "copy"] {
        let path = format!("/api/at/1/steps/{step}/rows");
        let ask = |from: usize, sift: Value| {
            let reply = board.post(&path, &json!({ "from": from, "most": 60, "sift": sift }));
            assert_eq!(reply.status, 200, "{}", reply.text());
            reply.json()
        };
        let sort = json!({ "column": "visitors", "down": true });
        let sift = json!({
            "sort": sort,
            "filters": [{ "column": "shop", "among": ["Harbour", null] }, { "column": "visitors", "from": "100000" }],
        });
        let first = ask(0, sift.clone());
        assert_eq!(first["all_rows"], 500);
        let fits = first["fits"].as_u64().expect("a number") as usize;
        let mut found = numbers(&first, 2);
        while found.len() < fits {
            let next = ask(found.len(), sift.clone());
            assert_eq!(next["fits"], Value::Null);
            found.extend(numbers(&next, 2));
        }
        let mut expected: Vec<i64> = (0..500)
            .filter(|i| matches!(i % 4, 0 | 3))
            .map(|i| (i * 7919) % 500 * 1000)
            .filter(|visitors| *visitors >= 100_000)
            .collect();
        expected.sort_unstable_by(|a, b| b.cmp(a));
        assert_eq!(found, expected, "{step}");

        let found = ask(0, json!({ "search": "10,003" }));
        assert_eq!(
            (numbers(&found, 0), &found["fits"]),
            (vec![10003], &json!(1))
        );

        let path = format!("/api/at/1/steps/{step}/values");
        let values = |column: &str| board.post(&path, &json!({ "column": column })).json();
        assert_eq!(
            values("shop")["values"],
            json!([
                ["Airport", 125],
                ["Harbour", 125],
                ["station", 125],
                [null, 125]
            ])
        );
        assert_eq!(values("id")["values"], Value::Null);
        let path = format!("/api/at/1/steps/{step}/spread");
        let spread = board.post(&path, &json!({})).json();
        let column = |name: &str| {
            let mut all = spread["columns"].as_array().expect("columns").iter();
            all.find(|one| one["name"] == name).expect(name).clone()
        };
        assert_eq!(column("id")["is"], "number", "{spread}");
        assert_eq!(column("shop")["is"], "value");
    }
    let odd = json!({ "sift": { "sort": { "column": "nobody", "down": false } } });
    let reply = board.post("/api/at/1/steps/visits/rows", &odd);
    assert_eq!(reply.status, 409);
    assert_eq!(reply.json()["message"], "there is no column 'nobody'");
    // A question with something in it that nobody knows is not answered as if it were not there.
    let odd = json!({ "sift": { "filter": [] } });
    assert_eq!(board.post("/api/at/1/steps/visits/rows", &odd).status, 422);
}

#[test]
fn a_large_table_says_how_heavy_it_is_before_it_is_read() {
    let demo = shops();
    let board = Board::start(&demo, true);
    board.run(&json!({ "step": "large" }));
    let sift = json!({ "sort": { "column": "c", "down": true } });
    let rows = "/api/at/1/steps/large/rows";
    let reply = board.post(rows, &json!({ "sift": sift })).json();
    assert_eq!(reply["rows"], Value::Null);
    assert_eq!(reply["asks"]["grade"], "medium", "{reply}");
    assert!(reply["asks"]["work"].is_string(), "{reply}");
    let values = "/api/at/1/steps/large/values";
    let asks = board.post(values, &json!({ "column": "a" })).json();
    assert_eq!(asks, json!({ "asks": reply["asks"] }));

    let known = json!({ "sift": sift, "knows": true, "most": 2 });
    assert_eq!(
        numbers(&board.post(rows, &known).json(), 2),
        [39_999_999, 39_999_998]
    );
}

/// Data can only be seen once somebody may see it, however one asks.
#[test]
fn nothing_is_sorted_that_may_not_be_shown() {
    let demo = shops();
    let board = Board::start(&demo, true);
    for part in ["rows", "values"] {
        let path = format!("/api/at/1/steps/copy/{part}");
        let body = json!({ "sift": {}, "column": "shop" });
        assert_eq!(board.post(&path, &body).status, 404, "{part}");
        let path = path.replace("copy", "nobody");
        assert_eq!(board.post(&path, &body).status, 404, "{part}");
    }
}

/// Somebody who goes away waits for nothing, and it does not go on in the background.
#[test]
fn a_read_ends_when_nobody_waits_for_it() {
    let demo = shops();
    let board = Board::start(&demo, true);
    board.run(&json!({ "step": "large" }));
    let sift = json!({ "search": "39,999,999" });
    let body = json!({ "sift": sift, "knows": true });
    let path = "/api/at/1/steps/large/rows";
    let since = Instant::now();
    assert_eq!(board.post(path, &body).json()["fits"], 1);
    let whole = since.elapsed();
    for _ in 0..12 {
        board.post_and_leave(path, &body, Duration::from_millis(30));
    }
    // Only four are read at once, so all that went on would be in the way of this one.
    let since = Instant::now();
    assert_eq!(board.post(path, &body).json()["fits"], 1);
    let after = since.elapsed();
    assert!(
        after < 2 * whole + Duration::from_secs(1),
        "{whole:?}, {after:?}"
    );
}

/// A table with everything that a file of text can stumble over.
fn odd_values() -> Demo {
    Demo::new(
        "[nodes.odd]\ncode = \"odd.sql\"\nsave = true\n\
         [nodes.one]\ncode = \"one.sql\"\nsave = true\n",
        &[
            (
                "odd.sql",
                "FROM (VALUES
                     (1, '=1+1', DATE '2026-03-01', 0.1::DOUBLE),
                     (2, 'a, \"b\"', NULL, 1e300::DOUBLE),
                     (3, E'two\\nlines', NULL, NULL),
                     (4, '', NULL, -0.5::DOUBLE),
                     (5, NULL, NULL, NULL),
                     (6, E'a\\ttab', NULL, NULL),
                     (7, '\"quoted', NULL, NULL),
                     (8, ' space', NULL, NULL),
                     (9, repeat('long', 100), NULL, NULL)
                 ) AS t(id, \"the, name\", day, share)",
            ),
            (
                "one.sql",
                "SELECT * FROM (VALUES ('a'), (NULL), ('b')) AS t(word)",
            ),
        ],
    )
}

fn saved(board: &Board, step: &str, body: &Value) -> String {
    let reply = board.post(&format!("/api/at/1/steps/{step}/csv"), body);
    assert_eq!(reply.status, 200, "{}", reply.text());
    assert_eq!(
        reply.header("content-type"),
        Some("text/csv; charset=utf-8")
    );
    reply.text()
}

fn copied(board: &Board, step: &str, body: &Value) -> Value {
    let reply = board.post(&format!("/api/at/1/steps/{step}/copy"), body);
    assert_eq!(reply.status, 200, "{}", reply.text());
    reply.json()
}

/// Nothing is cut, rounded or made safe: what is in the table is in the file.
#[test]
fn a_table_is_saved_and_copied_as_it_is() {
    let demo = odd_values();
    let board = Board::start(&demo, true);
    board.run(&json!({ "step": "odd" }));
    board.run(&json!({ "step": "one" }));
    let long = "long".repeat(100);
    let expected = format!(
        "id,\"the, name\",day,share\n\
         1,=1+1,2026-03-01,0.1\n\
         2,\"a, \"\"b\"\"\",,1e+300\n\
         3,\"two\nlines\",,\n\
         4,\"\",,-0.5\n\
         5,,,\n\
         6,a\ttab,,\n\
         7,\"\"\"quoted\",,\n\
         8,\" space\",,\n\
         9,{long},,\n"
    );
    assert_eq!(saved(&board, "odd", &json!({ "sift": {} })), expected);
    // An empty line would be no row for whoever reads it.
    let only = saved(&board, "one", &json!({ "sift": {} }));
    assert_eq!(only, "word\na\n\"\"\nb\n");

    let reply = copied(&board, "odd", &json!({ "sift": {} }));
    let expected = format!(
        "id\tthe, name\tday\tshare\n\
         1\t=1+1\t2026-03-01\t0.1\n\
         2\ta, \"b\"\t\t1e+300\n\
         3\t\"two\nlines\"\t\t\n\
         4\t\t\t-0.5\n\
         5\t\t\t\n\
         6\t\"a\ttab\"\t\t\n\
         7\t\"\"\"quoted\"\t\t\n\
         8\t space\t\t\n\
         9\t{long}\t\t\n"
    );
    assert_eq!(
        reply,
        json!({ "text": expected, "rows": 9, "has_more": false })
    );
}

#[test]
fn all_rows_are_saved_as_they_are_sorted_and_filtered() {
    let demo = shops();
    let board = Board::start(&demo, true);
    board.run(&json!({ "step": "copy" }));
    let mut all: Vec<(i64, i64)> = (0..500)
        .filter(|i| i % 4 == 0)
        .map(|i| (10001 + i, (i * 7919) % 500 * 1000))
        .collect();
    all.sort_unstable_by_key(|(_, visitors)| -visitors);
    let sift = json!({
        "sort": { "column": "visitors", "down": true },
        "filters": [{ "column": "shop", "among": ["Harbour"] }],
    });
    for (ask, step, sign) in [
        ("csv", "visits", ','),
        ("csv", "copy", ','),
        ("copy", "copy", '\t'),
    ] {
        let mut expected = format!("id{sign}shop{sign}visitors\n");
        for (id, visitors) in &all {
            expected += &format!("{id}{sign}Harbour{sign}{visitors}\n");
        }
        let body = json!({ "sift": sift });
        let text = match ask {
            "csv" => saved(&board, step, &body),
            _ => copied(&board, step, &body)["text"]
                .as_str()
                .expect("text")
                .to_owned(),
        };
        assert_eq!(text, expected, "{ask} {step}");
    }
}

/// More than one page of it, and more than fits in one piece.
#[test]
fn a_large_table_is_saved_whole_and_copied_from_the_start() {
    let demo = shops();
    let board = Board::start(&demo, true);
    board.run(&json!({ "step": "large" }));
    let csv = "/api/at/1/steps/large/csv";
    let asks = board.post(csv, &json!({ "sift": {} })).json();
    assert!(asks["asks"]["grade"].is_string(), "{asks}");

    let sift = json!({ "filters": [{ "column": "c", "to": "299999" }] });
    let text = saved(&board, "large", &json!({ "sift": sift, "knows": true }));
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("a,b,c"));
    let mut count = 0;
    for line in lines {
        assert_eq!(line, format!("1,2,{count}"));
        count += 1;
    }
    assert_eq!(count, 300_000);

    // The start is there at once, so nobody has to say yes first.
    let start = copied(&board, "large", &json!({ "sift": {} }));
    let text = start["text"].as_str().expect("text");
    let rows = start["rows"].as_u64().expect("a number") as usize;
    assert_eq!(start["has_more"], true);
    assert_eq!(text.lines().count(), rows + 1);
    assert_eq!(
        text.lines().last(),
        Some(&format!("1\t2\t{}", rows - 1)[..])
    );
    let sorted = json!({ "sift": { "sort": { "column": "c", "down": true } } });
    let asks = board.post("/api/at/1/steps/large/copy", &sorted).json();
    assert!(asks["asks"]["grade"].is_string(), "{asks}");
}

#[test]
fn a_table_that_cannot_be_read_is_refused_and_no_empty_file() {
    let demo = shops();
    let board = Board::start(&demo, true);
    for ask in ["csv", "copy"] {
        let of =
            |step: &str, body: &Value| board.post(&format!("/api/at/1/steps/{step}/{ask}"), body);
        let plain = json!({ "sift": {} });
        assert_eq!(of("copy", &plain).status, 404, "{ask}: no result yet");
        assert_eq!(of("nobody", &plain).status, 404, "{ask}");
        let odd = json!({ "sift": { "sort": { "column": "nobody", "down": false } } });
        let reply = of("visits", &odd);
        assert_eq!(reply.status, 409, "{ask}");
        assert_eq!(reply.json()["message"], "there is no column 'nobody'");
        assert_eq!(of("visits", &json!({ "sift": { "x": 1 } })).status, 422);
    }
}

/// Somebody who stops saving leaves nothing behind that reads on, and saving is not in the way
/// of those who look.
#[test]
fn saving_ends_when_nobody_waits_for_it() {
    let demo = shops();
    let board = Board::start(&demo, true);
    board.run(&json!({ "step": "large" }));
    let sift = json!({ "sort": { "column": "c", "down": true } });
    let body = json!({ "sift": sift, "knows": true });
    for _ in 0..8 {
        board.post_and_leave(
            "/api/at/1/steps/large/csv",
            &body,
            Duration::from_millis(100),
        );
    }
    let since = Instant::now();
    let few = json!({ "sift": { "filters": [{ "column": "c", "to": "1" }] }, "knows": true });
    assert_eq!(saved(&board, "large", &few), "a,b,c\n1,2,0\n1,2,1\n");
    assert!(since.elapsed() < Duration::from_secs(10), "{since:?}");
    // What did not fit in memory is gone too.
    let drafts = demo.folder.path().join(".cakrawala/drafts");
    let since = Instant::now();
    while std::fs::read_dir(&drafts).is_ok_and(|left| left.count() > 0) {
        assert!(
            since.elapsed() < Duration::from_secs(10),
            "it is still there"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// All these rows are more than DuckDB gets as memory for it, but only the first are needed.
#[test]
fn the_start_of_a_table_with_long_rows_is_copied() {
    let demo = Demo::new(
        "[nodes.long]\ncode = \"long.sql\"\nsave = true\n",
        &[(
            "long.sql",
            "SELECT range AS a, repeat('x', 30000) AS b FROM range(75000)",
        )],
    );
    let board = Board::start(&demo, true);
    board.run(&json!({ "step": "long" }));
    let start = copied(&board, "long", &json!({ "sift": {} }));
    assert_eq!(
        (&start["rows"], &start["has_more"]),
        (&json!(279), &json!(true))
    );
}

/// The space for sorting is only for tables that do not fit in memory.
#[cfg(unix)]
#[test]
fn a_table_is_sorted_where_nothing_can_be_written() {
    use std::os::unix::fs::PermissionsExt;
    let demo = shops();
    let board = Board::start(&demo, true);
    board.run(&json!({ "step": "copy" }));
    let drafts = demo.folder.path().join(".cakrawala/drafts");
    let allow = |mode| std::fs::set_permissions(&drafts, PermissionsExt::from_mode(mode));
    allow(0o500).expect("only to read");
    let sift = json!({ "sort": { "column": "id", "down": true }, "filters": [{ "column": "id", "from": "10499" }] });
    let text = saved(&board, "visits", &json!({ "sift": sift }));
    allow(0o700).expect("as before");
    let all: Vec<_> = text.lines().skip(1).map(|line| &line[..5]).collect();
    assert_eq!(all, ["10500", "10499"]);
}

#[test]
fn a_question_with_unknown_words_is_refused() {
    let demo = shops();
    let board = Board::start(&demo, true);
    for ask in ["copy", "csv"] {
        let path = format!("/api/at/1/steps/visits/{ask}");
        let reply = board.post(&path, &json!({ "sift": {}, "know": true }));
        assert_eq!(reply.status, 422, "{ask}");
    }
}

/// Two large ones can take minutes, and nobody should wonder why the third does not begin.
#[test]
fn a_third_table_at_once_is_refused_and_not_kept_waiting() {
    let demo = shops();
    let board = Board::start(&demo, true);
    board.run(&json!({ "step": "large" }));
    let path = "/api/at/1/steps/large/csv";
    let body = json!({ "sift": {}, "knows": true });
    let slow = [(); 2].map(|()| board.post_and_hold(path, &body));
    let since = Instant::now();
    let reply = board.post(path, &body);
    assert_eq!(reply.status, 409, "{}", reply.text());
    assert_eq!(reply.json()["error"], "busy");
    assert!(since.elapsed() < Duration::from_secs(10), "{since:?}");
    drop(slow);
    let few = json!({ "sift": { "filters": [{ "column": "c", "to": "0" }] }, "knows": true });
    let until = Instant::now() + Duration::from_secs(20);
    while board.post(path, &few).status == 409 {
        assert!(Instant::now() < until, "nobody gave the place back");
    }
}

/// The core ends what it does first. Otherwise as much as the whole table would stay on the disk.
#[cfg(unix)]
#[test]
fn a_table_that_is_sorted_leaves_nothing_when_the_board_ends() {
    use nix::sys::signal::{Signal, kill};
    let demo = shops();
    let mut board = Board::start(&demo, true);
    board.run(&json!({ "step": "large" }));
    let drafts = demo.folder.path().join(".cakrawala/drafts");
    let left = || std::fs::read_dir(&drafts).map_or(0, Iterator::count);
    assert_eq!(left(), 0);
    let sift = json!({ "sort": { "column": "c", "down": true } });
    let body = json!({ "sift": sift, "knows": true });
    std::thread::scope(|scope| {
        let board = &board;
        scope.spawn(|| {
            board.post_and_leave("/api/at/1/steps/large/csv", &body, Duration::from_secs(2));
        });
        let since = Instant::now();
        while left() == 0 {
            assert!(since.elapsed() < Duration::from_secs(20), "it never began");
            std::thread::sleep(Duration::from_millis(2));
        }
        let core = nix::unistd::Pid::from_raw(board.child.id().cast_signed());
        kill(core, Signal::SIGINT).expect("end");
    });
    board.child.wait().expect("an end");
    assert_eq!(left(), 0, "it is still there");
}

/// The engine is through with it, so it is in nobody's way. How much the system itself holds for
/// somebody who does not read differs, and these sizes are for Linux.
#[cfg(target_os = "linux")]
#[test]
fn who_takes_nothing_of_a_ready_table_holds_no_place() {
    let demo = shops();
    let board = Board::start(&demo, true);
    board.run(&json!({ "step": "large" }));
    let path = "/api/at/1/steps/large/csv";
    let few = json!({ "sift": { "filters": [{ "column": "c", "to": "0" }] }, "knows": true });
    for to in [440_000, 470_000] {
        let sift = json!({ "filters": [{ "column": "c", "to": to.to_string() }] });
        let body = json!({ "sift": sift, "knows": true });
        let _held = [(); 2].map(|()| board.post_and_hold(path, &body));
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(board.post(path, &few).status, 200, "{to}");
    }
}
