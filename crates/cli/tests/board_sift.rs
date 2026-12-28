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
