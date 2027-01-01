use super::super::testing::{ask, seen};
use super::*;

const ORDERS: &[u8] = br#"[
  {"id": "A-1", "guest": {"name": "Sari", "email": null}, "items": [{"drink": "latte", "price": 4.5}, {"drink": "tea", "price": 3}], "paid": true},
  {"id": "A-2", "items": [], "paid": "yes"},
  {"id": "A-3", "guest": {"name": "J\u00f6rg \"J\""}, "items": [{"drink": "latte", "price": -1e2}], "paid": false}
]"#;

fn children(file: &[u8], at: Option<u64>, from: u64, most: u64) -> Value {
    let got = json!({ "is": "children", "at": at, "from": from, "most": most });
    ask("a.json", file, got).expect("children")
}

fn brief(got: &Value) -> Vec<(u64, Option<&str>, &str, &str, u64)> {
    let all = got["children"].as_array().expect("children").iter();
    all.map(|one| {
        (
            one["number"].as_u64().expect("a number"),
            one["key"].as_str(),
            one["kind"].as_str().expect("a kind"),
            one["words"].as_str().expect("words"),
            one["count"].as_u64().expect("a count"),
        )
    })
    .collect()
}

fn field<'a>(sum: &'a Value, way: &Value) -> &'a Value {
    let all = sum["fields"].as_array().expect("fields");
    let found = all.iter().find(|one| one["way"] == *way);
    found.unwrap_or_else(|| panic!("no {way} in {all:#?}"))
}

#[test]
fn a_file_is_json_if_it_begins_like_it() {
    for (name, text) in [
        ("a", &br#"{"a": 1}"#[..]),
        ("a", b"\xef\xbb\xbf [1, 2"),
        ("a", b"{\"a\": 1}\n{\"a\": 2}\n"),
        ("a", br#"{"a": "a long text without"#),
    ] {
        assert_eq!(
            seen(name, text)["kind"],
            "tree",
            "{}",
            String::from_utf8_lossy(text)
        );
    }
    for text in [
        "[2026-01-01 04:00] INFO start\n",
        "[warn] x",
        "{a}",
        "12",
        "\"a\"",
    ] {
        assert_eq!(seen("a.log", text.as_bytes())["kind"], "lines", "{text}");
    }
    // One with a mistake at its start can still be read as JSON if somebody wants that.
    let wrong = seen("a.json", b"[1, 2,, 3]");
    assert_eq!(wrong["kind"], "lines");
    assert_eq!(wrong["can"][0]["kind"], "tree");
}

#[test]
fn branches_open_one_after_the_other() {
    let top = children(ORDERS, None, 0, 10);
    assert_eq!(brief(&top), [(0, None, "list", "", 3)]);
    let list = top["children"][0]["at"].as_u64();
    let orders = children(ORDERS, list, 0, 10);
    assert_eq!(
        brief(&orders),
        [
            (0, None, "object", "", 4),
            (1, None, "object", "", 3),
            (2, None, "object", "", 4),
        ]
    );
    // What is in them shows also while they are closed.
    let first = orders["children"][0]["first"].as_array().expect("some");
    let first = first.iter().map(|one| {
        let words = one["words"].as_str().expect("words");
        let key = one["key"].as_str().expect("a key");
        format!("{key} {} {words} {}", one["kind"], one["count"])
    });
    assert_eq!(
        first.collect::<Vec<_>>(),
        [
            r#"id "text" A-1 0"#,
            r#"guest "object"  2"#,
            r#"items "list"  2"#,
            r#"paid "yes_no" true 0"#
        ]
    );
    assert_eq!(orders["broken"], Value::Null);
    let later = children(ORDERS, list, 1, 1);
    assert_eq!(brief(&later), brief(&orders)[1..2]);
    let third = children(ORDERS, orders["children"][2]["at"].as_u64(), 0, 10);
    assert_eq!(brief(&third)[0], (0, Some("id"), "text", "A-3", 0));
    assert_eq!(brief(&third)[3], (3, Some("paid"), "yes_no", "false", 0));
    let guest = children(ORDERS, third["children"][1]["at"].as_u64(), 0, 10);
    assert_eq!(
        brief(&guest),
        [(0, Some("name"), "text", "J\u{f6}rg \"J\"", 0)]
    );
    ask(
        "a",
        ORDERS,
        json!({ "is": "children", "at": 9999, "most": 3 }),
    )
    .expect_err("nothing");
}

#[test]
fn all_fields_are_counted_and_how_many_have_them() {
    let sum = ask("a", ORDERS, json!({ "is": "sum" })).expect("a sum");
    assert_eq!(
        (&sum["is_lines"], &sum["count"]),
        (&json!(false), &json!(1))
    );
    let ways: Vec<String> = sum["fields"]
        .as_array()
        .expect("fields")
        .iter()
        .map(|one| one["way"].to_string())
        .collect();
    assert_eq!(
        ways[..5],
        [
            "[]",
            "[null]",
            r#"[null,"id"]"#,
            r#"[null,"guest"]"#,
            r#"[null,"guest","name"]"#
        ]
    );
    let guest = field(&sum, &json!([null, "guest"]));
    assert_eq!((&guest["times"], &guest["of"]), (&json!(2), &json!(3)));
    let email = field(&sum, &json!([null, "guest", "email"]));
    assert_eq!(
        (&email["times"], &email["of"], &email["kinds"]["null"]),
        (&json!(1), &json!(2), &json!(1))
    );
    let paid = field(&sum, &json!([null, "paid"]));
    assert_eq!(
        (&paid["kinds"]["yes_no"], &paid["kinds"]["text"]),
        (&json!(2), &json!(1))
    );
    let drink = field(&sum, &json!([null, "items", null, "drink"]));
    assert_eq!(
        drink["values"],
        json!([{ "text": "latte", "count": 2 }, { "text": "tea", "count": 1 }])
    );
    let price = field(&sum, &json!([null, "items", null, "price"]));
    assert_eq!(
        (&price["low"], &price["high"], &price["mean"]),
        (&json!(-100.0), &json!(4.5), &json!(-92.5 / 3.0))
    );
}

#[test]
fn a_line_that_is_broken_does_not_take_the_others_with_it() {
    let lines =
        b"{\"a\": 1}\n{\"a\": 2, \"b\": [1,\n{\"a\": 3}\n\noops\n{\"a\": 4} {\"a\": 5}\n{\"a\": 6}";
    let sum = ask("a", lines, json!({ "is": "sum" })).expect("a sum");
    assert_eq!(
        (&sum["is_lines"], &sum["count"], &sum["broken_lines"]),
        (&json!(true), &json!(7), &json!(2))
    );
    assert_eq!(sum["first_broken"]["number"], 1);
    let got = children(lines, None, 0, 10);
    let kinds: Vec<&str> = brief(&got).iter().map(|one| one.2).collect();
    assert_eq!(
        kinds,
        [
            "object", "broken", "object", "broken", "object", "object", "object"
        ]
    );
    let at = got["children"][1]["at"].as_u64().expect("a place") as usize;
    let end = got["children"][1]["end"].as_u64().expect("a place") as usize;
    assert_eq!(&lines[at..end], b"{\"a\": 2, \"b\": [1,");
    let next = json!({ "is": "find", "kind": "broken", "from": at });
    assert_eq!(ask("a", lines, next).expect("a place")["way"], json!([3]));
}

#[test]
fn a_file_that_ends_too_early_shows_what_there_is() {
    let cut = &ORDERS[..ORDERS.len() - 40];
    let sum = ask("a", cut, json!({ "is": "sum" })).expect("a sum");
    assert_eq!(sum["broken"]["why"], "it ends too early");
    let top = children(cut, None, 0, 10);
    let orders = children(cut, top["children"][0]["at"].as_u64(), 0, 10);
    assert_eq!(brief(&orders).len(), 3);
    assert_eq!(orders["broken"]["why"], "it ends too early");
}

/// So large that it needs marks: 20,000 things in a list in an object, and an object with as many.
fn large() -> String {
    let list: Vec<String> = (0..20_000)
        .map(|i| format!(r#"{{"i": {i}, "name": "thing {i}"}}"#))
        .collect();
    let object: Vec<String> = (0..20_000).map(|i| format!(r#""k{i}": {i}"#)).collect();
    format!(
        r#"{{"before": 1, "all": [{}], "by": {{{}}}, "after": 2}}"#,
        list.join(", "),
        object.join(", ")
    )
}

#[test]
fn the_middle_of_a_long_list_is_there_at_once() {
    let file = large();
    let top = children(file.as_bytes(), None, 0, 1);
    let inside = children(file.as_bytes(), top["children"][0]["at"].as_u64(), 0, 10);
    let counts: Vec<u64> = brief(&inside).iter().map(|one| one.4).collect();
    assert_eq!(counts, [0, 20_000, 20_000, 0]);
    assert_eq!(brief(&inside)[3].1, Some("after"));
    let all = inside["children"][1]["at"].as_u64();
    let middle = children(file.as_bytes(), all, 15_000, 3);
    assert_eq!(brief(&middle)[2].0, 15_002);
    let one = children(file.as_bytes(), middle["children"][2]["at"].as_u64(), 0, 10);
    assert_eq!(brief(&one)[1].3, "thing 15002");
    let by = inside["children"][2]["at"].as_u64();
    let keyed = children(file.as_bytes(), by, 19_998, 10);
    assert_eq!(
        brief(&keyed),
        [
            (19_998, Some("k19998"), "number", "19998", 0),
            (19_999, Some("k19999"), "number", "19999", 0)
        ]
    );
    let sum = ask("a", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
    assert_eq!(sum["has_more_fields"], true);
}

#[test]
fn what_somebody_looks_for_is_found_with_the_way_to_it() {
    let find = |more: Value| {
        let mut wanted = json!({ "is": "find" });
        let own = wanted.as_object_mut().expect("an object");
        own.extend(more.as_object().expect("an object").clone());
        let got = ask("a", ORDERS, wanted).expect("an answer");
        (got["at"].as_u64(), got["way"].clone())
    };
    let (first, way) = find(json!({ "words": "LATTE" }));
    assert_eq!(way, json!([0, 0, 2, 0, 0]));
    let (second, way) = find(json!({ "words": "latte", "from": first }));
    assert_eq!(way, json!([0, 2, 2, 0, 0]));
    assert_eq!(
        find(json!({ "words": "latte", "from": second, "back": true })).0,
        first
    );
    assert_eq!(find(json!({ "words": "latte", "from": second })).0, None);
    assert_eq!(find(json!({ "words": "j\u{f6}rg" })).1, json!([0, 2, 1, 0]));
    assert_eq!(find(json!({ "words": "email" })).1, json!([0, 0, 1, 1]));
    assert_eq!(find(json!({})).0, None);

    let sum = ask("a", ORDERS, json!({ "is": "sum" })).expect("a sum");
    let paid = &field(&sum, &json!([null, "paid"]))["field"];
    let text = json!({ "field": paid, "kind": "text" });
    assert_eq!(find(text).1, json!([0, 1, 2]));
    let guest = &field(&sum, &json!([null, "guest"]))["field"];
    let missing = json!({ "field": guest, "is_missing": true });
    assert_eq!(find(missing).1, json!([0, 1]));
    assert_eq!(find(json!({ "field": 99999 })).0, None);
}

#[test]
fn all_of_a_value_can_be_read() {
    let long = "x".repeat(10_000);
    let file = format!(r#"{{"a": "{long}", "b": [1, {{"c": "\n"}}]}}"#);
    let value = |at: usize| {
        let got = ask("a", file.as_bytes(), json!({ "is": "value", "at": at }));
        let got = got.expect("a value");
        (
            got["text"].as_str().expect("text").to_owned(),
            got["is_cut"].as_bool().expect("a sign"),
        )
    };
    assert_eq!(value(6), (long.clone(), false));
    let list = file.find("[1").expect("it");
    assert_eq!(value(list), (r#"[1, {"c": "\n"}]"#.to_owned(), false));
    let inside = children(file.as_bytes(), Some(0), 0, 1);
    assert_eq!(inside["children"][0]["is_cut"], true);
    let huge = format!("[\"{}\"]", "y".repeat(100_000));
    let got = ask("a", huge.as_bytes(), json!({ "is": "value", "at": 1 })).expect("a value");
    assert_eq!(got["is_cut"], true);
}

#[test]
fn whatever_is_in_a_file_nothing_falls_over() {
    let mut state = 7_u32;
    let mut chance = || {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        state >> 16
    };
    for round in 0..300 {
        let mut file = ORDERS.to_vec();
        for _ in 0..=round % 5 {
            let at = chance() as usize % file.len();
            file[at] = b"{}[]\",:\\\n\0x9"[chance() as usize % 12];
        }
        file.truncate(1 + chance() as usize % file.len());
        file[0] = b'[';
        for ask_for in [
            json!({ "is": "sum" }),
            json!({ "is": "children", "at": null, "most": 9 }),
            json!({ "is": "children", "at": 0, "from": chance() % 5, "most": 9 }),
            json!({ "is": "value", "at": chance() % 400 }),
            json!({ "is": "find", "words": "a", "from": chance() % 400, "back": true }),
        ] {
            let folder = crate::things::tests::folder(&[("a", &file)]);
            let place = crate::things::Place::Folder(folder.path().to_owned());
            let thing = Thing::open(&place, Some("a"), "all").expect("a file");
            let stop = std::sync::atomic::AtomicBool::new(false);
            _ = super::super::read(&thing, Some("tree"), ask_for, false, &stop);
        }
    }
    let deep = format!("[{}{}", "1,".repeat(5000), "[".repeat(100_000));
    let sum = ask("a", deep.as_bytes(), json!({ "is": "sum" })).expect("a sum");
    assert_eq!(
        sum["broken"]["why"],
        "there are too many branches in each other"
    );
}

/// Names with 4,000 bytes, each inside of the one before, would repeat all of them in each way.
#[test]
fn a_small_file_has_no_huge_answer() {
    let deep = 200;
    let names: String = (0..deep)
        .map(|i| format!(r#"{{"{i}{}":"#, "n".repeat(3900)))
        .collect();
    let file = format!("{names}1{}", "}".repeat(deep));
    let sum = ask("a", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
    assert!(sum.to_string().len() < 3_000_000);
    assert_eq!(sum["has_more_fields"], true);
    let first = sum["fields"][1]["way"][0].as_str().expect("a name");
    assert!(first.starts_with("0nnn") && first.ends_with('…'), "{first}");
}

#[test]
fn logs_that_begin_with_a_bracket_are_text() {
    for text in [
        "[    0.000000] Linux version 6\n[    0.1] more\n",
        "[1234] INFO start\n",
        "[1] A. Author, 1999\n",
        "{} placeholders are filled in\n",
    ] {
        assert_eq!(seen("a", text.as_bytes())["kind"], "lines", "{text}");
    }
    for text in ["[1]\n[2]\n", "{}\n\n  {}\n", "[1]\nhello\n"] {
        assert_eq!(seen("a", text.as_bytes())["kind"], "tree", "{text}");
    }
}

/// As `jq` writes them, or with one bracket too many.
#[test]
fn what_follows_a_value_of_many_lines_does_not_take_it_away() {
    let many = b"{\n \"a\": 1\n}\n{\n \"a\": 2,\n \"b\": [\n 3]\n}\n";
    let sum = ask("a", many, json!({ "is": "sum" })).expect("a sum");
    assert_eq!(
        (&sum["is_lines"], &sum["count"], &sum["broken"]),
        (&json!(false), &json!(2), &Value::Null)
    );
    let got = children(many, None, 1, 5);
    assert_eq!(brief(&got), [(1, None, "object", "", 2)]);
    let words = json!({ "is": "find", "words": "3" });
    assert_eq!(
        ask("a", many, words).expect("a place")["way"],
        json!([1, 1, 0])
    );
    let extra = b"{\n \"a\": 1\n}\n}\n";
    let sum = ask("a", extra, json!({ "is": "sum" })).expect("a sum");
    assert_eq!(
        (&sum["count"], &sum["broken"]["at"]),
        (&json!(1), &json!(12))
    );
    assert_eq!(brief(&children(extra, None, 0, 5)).len(), 1);
}

#[test]
fn a_cut_text_ends_with_a_whole_letter() {
    let escaped = r"\u3042".repeat(1000);
    let hearts = r"\ud83d\ude00".repeat(500);
    let plain = "\u{3042}".repeat(30_000);
    for text in [&escaped, &hearts, &plain] {
        let file = format!("[\"{text}\"]");
        let letter = if *text == hearts { '😀' } else { 'あ' };
        let sum = ask("a", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        let shown = &sum["fields"][1]["values"][0]["text"];
        let child = &children(file.as_bytes(), Some(0), 0, 1)["children"][0]["words"];
        let value = ask("a", file.as_bytes(), json!({ "is": "value", "at": 1 }));
        for got in [shown, child, &value.expect("a value")["text"]] {
            let got = got.as_str().expect("text");
            assert!(
                !got.is_empty() && got.chars().all(|one| one == letter),
                "{got}"
            );
        }
    }
}

/// Whatever comes after a branch that never closed is in it, and not beside it.
#[test]
fn a_long_branch_that_breaks_has_nothing_after_it() {
    let file = format!("[[{}1,, 3], 5]", "1,".repeat(50_000));
    let got = children(file.as_bytes(), Some(0), 0, 9);
    assert_eq!(brief(&got).len(), 1);
    assert_eq!(got["broken"]["why"], "a value is missing");
}

#[test]
fn a_list_has_no_fields_that_it_could_miss() {
    let file = br#"[{"guest": {"name": 1}}, {"guest": []}, {"guest": {}}]"#;
    let sum = ask("a", file, json!({ "is": "sum" })).expect("a sum");
    let name = &field(&sum, &json!([null, "guest", "name"]))["field"];
    let wanted = json!({ "is": "find", "field": name, "is_missing": true });
    assert_eq!(
        ask("a", file, wanted).expect("a place")["way"],
        json!([0, 2, 0])
    );
}
