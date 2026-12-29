//! Changing the project file from the board. What a person wrote around it stays.

use std::fs;
use std::path::Path;

use cakrawala_engine::command::Setting;
use cakrawala_engine::edit::{self, Change, as_typed, change};
use cakrawala_engine::project::{self, Kind};
use serde_json::{Value, json};
use tempfile::TempDir;

const MANIFEST: &str = "# The café\n[project]\nname = \"cafe\"\nformat = 1\n
# What was sold
[nodes.sales]
data = \"sales.csv\" # from the till

[nodes.daily]
code = \"nodes/daily.sql\"
inputs = [\n  \"sales\", # all of it\n]

# Looks ahead
[nodes.forecast]
code = \"nodes/forecast.py\"
inputs = [\"daily\"]
settings = { days = 7, city = \"Solo\" }
gives = { cups = \"parquet\", busiest = \"value\" }

[nodes.shopping]
code = \"nodes/shopping.sql\"
inputs = { forecast = \"forecast.cups\" }

[nodes.draw]
run = [\"bash\", \"nodes/draw.sh\", \"{cups}\", \"--days={days}\", \"{picture}\"]
inputs = [\"forecast.cups\"]
settings = { days = 7 }
gives = { picture = \"png\" }

[nodes.many]
code = \"nodes/many.sql\"
inputs = [\"daily\"]
gives = \"choice\"

[nodes.note]
run = [\"echo\", \"many\"]
gives = \"txt\"
after = [\"many.yes\"]
";

fn cafe_with(manifest: &str) -> TempDir {
    let cafe = tempfile::tempdir().expect("folder");
    fs::create_dir(cafe.path().join("nodes")).expect("create");
    for (file, text) in [
        ("cakrawala.toml", manifest),
        ("sales.csv", "cups\n1\n"),
        ("pyproject.toml", "[project]\nname = \"p\"\n"),
        ("uv.lock", "version = 1\n"),
        ("nodes/daily.sql", "SELECT cups FROM sales\n"),
        ("nodes/forecast.py", "def run(daily, days, city): ...\n"),
        ("nodes/shopping.sql", "SELECT cups FROM forecast\n"),
        ("nodes/draw.sh", "echo\n"),
        ("nodes/many.sql", "SELECT count(*) > 1 FROM daily\n"),
    ] {
        fs::write(cafe.path().join(file), text).expect("write");
    }
    cafe
}

fn cafe() -> TempDir {
    cafe_with(MANIFEST)
}

fn try_to(cafe: &TempDir, what: Value) -> Result<(), String> {
    change(
        cafe.path(),
        &serde_json::from_value::<Change>(what).expect("a change"),
    )
    .map(drop)
}

fn text(cafe: &TempDir, file: &str) -> String {
    fs::read_to_string(cafe.path().join(file)).expect("text")
}

/// What is different in the project file: the lines that are gone, and the new ones.
fn done(cafe: &TempDir, what: Value) -> (Vec<String>, Vec<String>) {
    let before = text(cafe, "cakrawala.toml");
    try_to(cafe, what.clone()).unwrap_or_else(|why| panic!("{what}: {why}"));
    project::load(cafe.path()).unwrap_or_else(|problems| panic!("{what}: {problems:?}"));
    let after = text(cafe, "cakrawala.toml");
    let only = |one: &str, other: &str| {
        let mut left: Vec<&str> = other.lines().collect();
        let mut only = Vec::new();
        for line in one.lines() {
            match left.iter().position(|other| *other == line) {
                Some(place) => drop(left.remove(place)),
                None => only.push(line.to_owned()),
            }
        }
        only
    };
    (only(&before, &after), only(&after, &before))
}

/// Refused, and nothing is different.
fn refused(cafe: &TempDir, what: Value) -> String {
    let before = text(cafe, "cakrawala.toml");
    let count = || {
        fs::read_dir(cafe.path().join("nodes"))
            .expect("folder")
            .count()
    };
    let files = count();
    let why = try_to(cafe, what.clone()).expect_err(&what.to_string());
    assert_eq!(text(cafe, "cakrawala.toml"), before, "{what}");
    assert_eq!(count(), files, "{what}");
    why
}

#[test]
fn a_new_step_reads_what_the_wire_brings() {
    let cafe = cafe();
    let add = |name: &str, kind: &str, from: Value| json!({ "do": "add_step", "name": name, "kind": kind, "from": from });
    let (gone, new) = done(&cafe, add("weekly", "sql", json!({ "step": "daily" })));
    assert!(gone.is_empty(), "{gone:?}");
    let lines = [
        "",
        "[nodes.weekly]",
        "code = \"nodes/weekly.sql\"",
        "inputs = [\"daily\"]",
    ];
    assert_eq!(new, lines);
    assert_eq!(text(&cafe, "nodes/weekly.sql"), "SELECT * FROM daily\n");

    // Of several results it needs the one.
    let from = json!({ "step": "forecast", "result": "busiest" });
    let (_, new) = done(&cafe, add("said", "python", from));
    assert_eq!(
        new[2..],
        [
            "code = \"nodes/said.py\"",
            "inputs = [\"forecast.busiest\"]",
            "gives = \"value\""
        ]
    );
    assert_eq!(
        text(&cafe, "nodes/said.py"),
        "# To try other values without changing the code, give `run` a parameter for each, such as\n\
         # `days: int = 7`. You can then change them on the card of this step.\n\
         def run(busiest):\n    return busiest\n"
    );
    // If there is only one, its name is not needed.
    let from = json!({ "step": "daily", "result": "output" });
    let (_, new) = done(&cafe, add("later", "python", from));
    assert_eq!(
        new[2..],
        ["code = \"nodes/later.py\"", "inputs = [\"daily\"]"]
    );

    let (_, new) = done(&cafe, add("sent", "program", json!({ "step": "daily" })));
    assert!(
        new.iter()
            .any(|line| line.starts_with("run = [") && line.ends_with("\"{daily}\"]")),
        "{new:?}"
    );
    let (_, new) = done(
        &cafe,
        add(
            "only_then",
            "sql",
            json!({ "step": "many", "result": "yes" }),
        ),
    );
    assert!(
        new.contains(&"after = [\"many.yes\"]".to_owned()),
        "{new:?}"
    );
    for kind in ["sql", "python", "program"] {
        done(&cafe, add(&format!("alone_{kind}"), kind, Value::Null));
    }
}

#[test]
fn a_new_step_overwrites_nothing() {
    let cafe = cafe();
    let add = |name: &str| json!({ "do": "add_step", "name": name, "kind": "sql", "from": { "step": "daily" } });
    for name in ["daily", "Weekly", "../x", "all", "con", ""] {
        refused(&cafe, add(name));
    }
    let from_nobody =
        json!({ "do": "add_step", "name": "x", "kind": "sql", "from": { "step": "nobody" } });
    refused(&cafe, from_nobody);
    // Somebody deleted that step, or wrote the code first.
    fs::write(
        cafe.path().join("nodes/weekly.sql"),
        "SELECT 7 * cups FROM daily\n",
    )
    .expect("write");
    done(&cafe, add("weekly"));
    assert_eq!(
        text(&cafe, "nodes/weekly.sql"),
        "SELECT 7 * cups FROM daily\n"
    );
}

#[cfg(unix)]
#[test]
fn a_new_step_writes_nothing_outside() {
    let cafe = cafe();
    let outside = tempfile::tempdir().expect("folder");
    let add = json!({ "do": "add_step", "name": "weekly", "kind": "sql", "from": null });
    std::os::unix::fs::symlink(
        outside.path().join("new"),
        cafe.path().join("nodes/weekly.sql"),
    )
    .expect("link");
    try_to(&cafe, add.clone()).expect_err("a link");
    fs::remove_dir_all(cafe.path().join("nodes")).expect("delete");
    std::os::unix::fs::symlink(outside.path(), cafe.path().join("nodes")).expect("link");
    try_to(&cafe, add).expect_err("a link");
    assert_eq!(fs::read_dir(outside.path()).expect("folder").count(), 0);
}

#[test]
fn an_empty_project_gets_its_first_steps() {
    let cafe = cafe_with("[project]\nname = \"new\"\nformat = 1\n");
    fs::remove_dir_all(cafe.path().join("nodes")).expect("delete");
    done(
        &cafe,
        json!({ "do": "add_data", "name": "sales", "data": "sales.csv" }),
    );
    done(
        &cafe,
        json!({ "do": "add_step", "name": "daily", "kind": "sql", "from": { "step": "sales" } }),
    );
    assert_eq!(
        text(&cafe, "cakrawala.toml"),
        "[project]\nname = \"new\"\nformat = 1\n\n[nodes.sales]\ndata = \"sales.csv\"\n\n\
         [nodes.daily]\ncode = \"nodes/daily.sql\"\ninputs = [\"sales\"]\n"
    );
    refused(
        &cafe,
        json!({ "do": "add_data", "name": "other", "data": "nothing.csv" }),
    );
}

#[test]
fn wires_are_pulled_and_taken_away() {
    let cafe = cafe();
    let connect = |step: &str, from: &str, result: Value, input: Value| json!({ "do": "connect", "step": step, "from": { "step": from, "result": result }, "input": input });
    let cut = |step: &str, input: Value, from: &str, result: Value| json!({ "do": "disconnect", "step": step, "input": input, "from": { "step": from, "result": result } });
    done(
        &cafe,
        json!({ "do": "add_data", "name": "prices", "data": "sales.csv" }),
    );
    // The comments stay, and the new one is written like the others.
    let (gone, new) = done(&cafe, connect("daily", "prices", Value::Null, Value::Null));
    assert_eq!((gone, new), (vec![], vec!["  \"prices\",".to_owned()]));
    let (gone, new) = done(&cafe, cut("daily", json!("prices"), "prices", Value::Null));
    assert_eq!((gone, new), (vec!["  \"prices\",".to_owned()], vec![]));

    let list = |text: &str| {
        let start = text.find("inputs = [").expect("there");
        text[start..start + text[start..].find(']').expect("an end") + 1].to_owned()
    };
    // Each comment stays with what it is about.
    let written = MANIFEST.replace(
        "  \"sales\", # all of it\n",
        "  \"sales\", # all of it\n  # new\n  \"prices\" # each\n",
    );
    let two = cafe_with(
        &(written + "\n[nodes.prices]\ndata = \"sales.csv\"\n[nodes.more]\ndata = \"sales.csv\"\n"),
    );
    done(&two, connect("daily", "more", Value::Null, Value::Null));
    let all = "inputs = [\n  \"sales\", # all of it\n  # new\n  \"prices\", # each\n  \"more\",\n]";
    assert_eq!(list(&text(&two, "cakrawala.toml")), all);
    done(&two, cut("daily", json!("prices"), "prices", Value::Null));
    let without = "inputs = [\n  \"sales\", # all of it\n  \"more\",\n]";
    assert_eq!(list(&text(&two, "cakrawala.toml")), without);

    // One that has names gets another name.
    let (gone, new) = done(
        &cafe,
        connect("shopping", "daily", Value::Null, Value::Null),
    );
    assert_eq!(gone, ["inputs = { forecast = \"forecast.cups\" }"]);
    assert_eq!(
        new,
        ["inputs = { forecast = \"forecast.cups\", daily = \"daily\" }"]
    );
    done(&cafe, cut("shopping", json!("daily"), "daily", Value::Null));
    assert!(text(&cafe, "cakrawala.toml").contains("inputs = { forecast = \"forecast.cups\" }\n"));

    // The name is in use, so the list becomes one with names.
    let (_, new) = done(
        &cafe,
        connect("many", "daily", json!("output"), Value::Null),
    );
    assert_eq!(new, ["inputs = { daily = \"daily\", daily_2 = \"daily\" }"]);
    // To another place of the same input: it comes from there now.
    let (_, new) = done(
        &cafe,
        connect("many", "prices", Value::Null, json!("daily")),
    );
    assert_eq!(
        new,
        ["inputs = { daily = \"prices\", daily_2 = \"daily\" }"]
    );
    done(&cafe, cut("many", json!("daily_2"), "daily", Value::Null));

    // A script gets it as one more word.
    let (_, new) = done(&cafe, connect("draw", "daily", Value::Null, Value::Null));
    assert_eq!(
        new,
        [
            "run = [\"bash\", \"nodes/draw.sh\", \"{cups}\", \"--days={days}\", \"{picture}\", \"{daily}\"]",
            "inputs = [\"forecast.cups\", \"daily\"]"
        ]
    );
    let (_, new) = done(&cafe, cut("draw", json!("daily"), "daily", Value::Null));
    assert_eq!(new.len(), 2);

    // An answer decides whether a step runs, and brings no data.
    let (gone, new) = done(&cafe, cut("note", Value::Null, "many", json!("yes")));
    assert_eq!(
        (gone, new),
        (vec!["after = [\"many.yes\"]".to_owned()], vec![])
    );
    let (gone, new) = done(&cafe, connect("note", "many", json!("no"), Value::Null));
    assert_eq!(
        (gone, new),
        (vec![], vec!["after = [\"many.no\"]".to_owned()])
    );

    // The last one takes the empty list along.
    fs::write(cafe.path().join("nodes/shopping.sql"), "SELECT 1\n").expect("write");
    let (gone, new) = done(
        &cafe,
        cut("shopping", json!("forecast"), "forecast", json!("cups")),
    );
    assert_eq!((gone.len(), new.len()), (1, 0));
}

#[test]
fn a_wire_that_would_break_something_is_refused() {
    let cafe = cafe();
    let circle = json!({ "do": "connect", "step": "daily", "from": { "step": "forecast", "result": "cups" } });
    assert!(refused(&cafe, circle).contains("circle"));
    let to_data = json!({ "do": "connect", "step": "sales", "from": { "step": "daily" } });
    refused(&cafe, to_data);
    let cut = json!({ "do": "disconnect", "step": "daily", "input": "sales", "from": { "step": "sales" } });
    let why = refused(&cafe, cut.clone());
    assert_eq!(
        why,
        "nodes/daily.sql still reads `sales`. Take it out of the code first."
    );
    // It is another one by now.
    let gone = json!({ "do": "disconnect", "step": "daily", "input": "sales", "from": { "step": "other" } });
    refused(&cafe, gone);

    // A project with mistakes can be changed too, as long as there are not more of them.
    fs::write(cafe.path().join("nodes/many.sql"), "SELEC").expect("write");
    refused(&cafe, cut);
    let more = json!({ "do": "connect", "step": "shopping", "from": { "step": "daily" } });
    try_to(&cafe, more).expect("allowed");
}

#[test]
fn a_step_gets_another_name_everywhere() {
    let cafe = cafe();
    let rename = |step: &str, name: &str| json!({ "do": "rename", "step": step, "name": name });
    let (gone, new) = done(&cafe, rename("daily", "per_day"));
    assert_eq!(
        gone,
        [
            "[nodes.daily]",
            "inputs = [\"daily\"]",
            "inputs = [\"daily\"]"
        ]
    );
    // The code keeps its names.
    let input = "inputs = { daily = \"per_day\" }";
    assert_eq!(new, ["[nodes.per_day]", input, input]);
    let (_, new) = done(&cafe, rename("forecast", "ahead"));
    let expected = [
        "[nodes.ahead]",
        "inputs = { forecast = \"ahead.cups\" }",
        "inputs = [\"ahead.cups\"]",
    ];
    assert_eq!(new, expected);
    let (_, new) = done(&cafe, rename("many", "lots"));
    assert_eq!(new, ["[nodes.lots]", "after = [\"lots.yes\"]"]);
    for name in ["sales", "All", "all", "a b", ""] {
        refused(&cafe, rename("lots", name));
    }
    refused(&cafe, rename("nobody", "x"));
    // Everything is still in its place.
    let now = text(&cafe, "cakrawala.toml");
    let back = [
        ("per_day", "daily"),
        ("ahead", "forecast"),
        ("lots", "many"),
    ];
    for (now, before) in back {
        done(&cafe, rename(now, before));
    }
    assert_ne!(now, MANIFEST);
    let names = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|line| line.starts_with(['#', '[']))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(names(&text(&cafe, "cakrawala.toml")), names(MANIFEST));
}

#[test]
fn a_step_is_deleted_only_if_nobody_needs_it() {
    let cafe = cafe();
    let delete = |step: &str| json!({ "do": "delete", "step": step });
    let why = refused(&cafe, delete("forecast"));
    assert_eq!(
        why,
        "`shopping` and `draw` still use `forecast`. Remove those wires first."
    );
    refused(&cafe, delete("nobody"));
    let (gone, new) = done(&cafe, delete("shopping"));
    assert_eq!(gone.len(), 4);
    assert_eq!(new, [""; 0]);
    // The code stays.
    assert!(cafe.path().join("nodes/shopping.sql").exists());
}

#[test]
fn what_a_step_gets_and_gives_is_changed_in_its_form() {
    let cafe = cafe();
    let set = |step: &str, setting: Value, name: &str, value: &str| json!({ "do": "set", "step": step, "setting": setting, "name": name, "value": value });
    let (_, new) = done(&cafe, set("forecast", json!("days"), "days", "14"));
    assert_eq!(new, ["settings = { days = 14, city = \"Solo\" }"]);
    let (_, new) = done(&cafe, set("forecast", json!("city"), "city", "New York"));
    assert_eq!(new, ["settings = { days = 14, city = \"New York\" }"]);
    let (_, new) = done(&cafe, set("forecast", Value::Null, "share", "0.50"));
    assert_eq!(
        new,
        ["settings = { days = 14, city = \"New York\", share = 0.50 }"]
    );
    let (_, new) = done(&cafe, set("forecast", json!("share"), "part", "\"7\""));
    assert_eq!(
        new,
        ["settings = { days = 14, city = \"New York\", part = \"7\" }"]
    );
    // The program is told by its new name.
    let (_, new) = done(&cafe, set("draw", json!("days"), "span", "7"));
    assert_eq!(
        new[0],
        "run = [\"bash\", \"nodes/draw.sh\", \"{cups}\", \"--days={span}\", \"{picture}\"]"
    );
    refused(&cafe, set("forecast", json!("part"), "days", "1"));
    refused(&cafe, set("forecast", Value::Null, "A b", "1"));
    refused(&cafe, set("daily", Value::Null, "x", "1"));
    let unset =
        |step: &str, setting: &str| json!({ "do": "unset", "step": step, "setting": setting });
    done(&cafe, unset("forecast", "part"));
    done(&cafe, unset("forecast", "city"));
    let (gone, new) = done(&cafe, unset("forecast", "days"));
    assert_eq!((gone.len(), new.len()), (1, 0));

    let give = |step: &str, result: Value, name: &str, kind: &str| json!({ "do": "give", "step": step, "result": result, "name": name, "kind": kind });
    let (_, new) = done(&cafe, give("forecast", Value::Null, "picture", "png"));
    assert_eq!(
        new,
        ["gives = { cups = \"parquet\", busiest = \"value\", picture = \"png\" }"]
    );
    // Whoever reads it finds it again.
    let (_, new) = done(&cafe, give("forecast", json!("cups"), "sold", "csv"));
    let expected = [
        "gives = { sold = \"csv\", busiest = \"value\", picture = \"png\" }",
        "inputs = { forecast = \"forecast.sold\" }",
        "inputs = { cups = \"forecast.sold\" }",
    ];
    assert_eq!(new, expected);
    refused(&cafe, give("forecast", json!("sold"), "sold", "../x"));
    refused(&cafe, give("forecast", json!("sold"), "busiest", "csv"));
    refused(
        &cafe,
        json!({ "do": "give_not", "step": "forecast", "result": "sold" }),
    );
    done(
        &cafe,
        json!({ "do": "give_not", "step": "forecast", "result": "picture" }),
    );
    let (_, new) = done(&cafe, give("shopping", json!("output"), "output", "choice"));
    assert_eq!(new, ["gives = \"choice\""]);
}

#[test]
fn rights_are_asked_for_and_given_back() {
    let cafe = cafe();
    let may = |what: &str, is_on: bool| json!({ "do": "may", "step": "forecast", "what": what, "is_on": is_on });
    let (_, new) = done(&cafe, may("network", true));
    assert_eq!(new, ["allow = [\"network\"]"]);
    let (_, new) = done(&cafe, may("gpu", true));
    assert_eq!(new, ["allow = [\"network\", \"gpu\"]"]);
    let (_, new) = done(&cafe, may("network", false));
    assert_eq!(new, ["allow = [\"gpu\"]"]);
    let (gone, new) = done(&cafe, may("gpu", false));
    assert_eq!((gone.len(), new.len()), (1, 0));
    // These have to be written by hand.
    for what in ["everything", "/etc", "~/.ssh"] {
        serde_json::from_value::<Change>(may(what, true)).expect_err(what);
    }
}

#[test]
fn an_input_gets_another_name_or_source() {
    let cafe = cafe();
    let set = |step: &str, input: &str, name: &str, from: Value| json!({ "do": "input", "step": step, "input": input, "name": name, "from": from });
    let (_, new) = done(
        &cafe,
        set(
            "draw",
            "cups",
            "sold",
            json!({ "step": "forecast", "result": "cups" }),
        ),
    );
    assert_eq!(
        new,
        [
            "run = [\"bash\", \"nodes/draw.sh\", \"{sold}\", \"--days={days}\", \"{picture}\"]",
            "inputs = { sold = \"forecast.cups\" }"
        ]
    );
    let (_, new) = done(
        &cafe,
        set("draw", "sold", "sold", json!({ "step": "daily" })),
    );
    assert_eq!(new, ["inputs = { sold = \"daily\" }"]);
    let why = refused(
        &cafe,
        set(
            "shopping",
            "forecast",
            "ahead",
            json!({ "step": "forecast", "result": "cups" }),
        ),
    );
    assert_eq!(
        why,
        "nodes/shopping.sql still reads `forecast`. Write `ahead` in the code first."
    );
    refused(
        &cafe,
        set("draw", "sold", "days", json!({ "step": "daily" })),
    );
}

#[test]
fn other_ways_to_write_a_project_stay() {
    let written = "[project]\r\nname = \"x\"\r\nformat = 1\r\n\r\n[nodes]\r\nsales = { data = \"sales.csv\" }\r\n\r\n\
        [nodes.daily]\r\ncode = \"nodes/daily.sql\"\r\n\r\n[nodes.daily.inputs]\r\nsales = \"sales\" # here\r\n";
    let cafe = cafe_with(written);
    done(
        &cafe,
        json!({ "do": "add_step", "name": "weekly", "kind": "sql", "from": { "step": "daily" } }),
    );
    done(
        &cafe,
        json!({ "do": "connect", "step": "weekly", "from": { "step": "sales" } }),
    );
    done(
        &cafe,
        json!({ "do": "connect", "step": "daily", "from": { "step": "sales" } }),
    );
    done(
        &cafe,
        json!({ "do": "rename", "step": "sales", "name": "sold" }),
    );
    let now = text(&cafe, "cakrawala.toml");
    assert_eq!(now.matches('\n').count(), now.matches("\r\n").count());
    for line in [
        "sold = { data = \"sales.csv\" }",
        "sales = \"sold\" # here",
        "sales_2 = \"sold\"",
    ] {
        assert!(now.contains(line), "{now}");
    }

    let inline =
        "project = { name = \"x\", format = 1 }\nnodes = { sales = { data = \"sales.csv\" } }\n";
    let cafe = cafe_with(inline);
    done(
        &cafe,
        json!({ "do": "add_step", "name": "daily", "kind": "sql", "from": { "step": "sales" } }),
    );
    // What nobody can read is not touched.
    let broken = "[project\n";
    let cafe = cafe_with(broken);
    refused(
        &cafe,
        json!({ "do": "add_data", "name": "sales", "data": "sales.csv" }),
    );
}

/// A step that got another name keeps its file, and nobody else may write into it.
#[test]
fn a_new_step_never_shares_the_code_of_another_one() {
    let cafe = cafe();
    done(
        &cafe,
        json!({ "do": "rename", "step": "daily", "name": "daily_old" }),
    );
    let new = json!({ "do": "add_step", "name": "daily", "kind": "sql", "from": { "step": "daily_old" } });
    let (_, lines) = done(&cafe, new);
    assert_eq!(lines[2], "code = \"nodes/daily_2.sql\"");
    assert_eq!(text(&cafe, "nodes/daily.sql"), "SELECT cups FROM sales\n");
    let code = text(&cafe, "nodes/daily_2.sql");
    assert_eq!(code, "SELECT * FROM daily_old\n");
    // The words of a program name its file too.
    let new = json!({ "do": "add_step", "name": "draw_it", "kind": "program", "from": null });
    done(&cafe, new);
    done(
        &cafe,
        json!({ "do": "rename", "step": "draw_it", "name": "other" }),
    );
    let new = json!({ "do": "add_step", "name": "draw_it", "kind": "program", "from": null });
    let (_, lines) = done(&cafe, new);
    assert!(lines[2].contains("nodes/draw_it_2."), "{lines:?}");
}

#[test]
fn a_step_can_give_more_than_before() {
    let cafe = cafe();
    // A program that was made on the board. What it prints stays its first result.
    let new = json!({ "do": "add_step", "name": "made", "kind": "program", "from": null });
    done(&cafe, new);
    let give = |step: &str, name: &str, kind: &str| json!({ "do": "give", "step": step, "result": null, "name": name, "kind": kind });
    let (_, lines) = done(&cafe, give("made", "plot", "png"));
    assert!(lines[0].ends_with("\"{plot}\"]"), "{lines:?}");
    assert_eq!(lines[1], "gives = { output = \"txt\", plot = \"png\" }");

    // Whoever read the only result goes on reading that one, by the same name.
    let from = json!({ "step": "daily" });
    let new = json!({ "do": "add_step", "name": "guess", "kind": "python", "from": from });
    done(&cafe, new);
    let new =
        json!({ "do": "add_step", "name": "reads", "kind": "sql", "from": { "step": "guess" } });
    done(&cafe, new);
    let (_, lines) = done(&cafe, give("guess", "plot", "png"));
    assert!(
        lines.contains(&"inputs = { guess = \"guess.output\" }".to_owned()),
        "{lines:?}"
    );
    assert_eq!(text(&cafe, "nodes/reads.sql"), "SELECT * FROM guess\n");
}

#[test]
fn a_setting_can_get_another_name_alone() {
    let setting = "settings = { days = 7, sep = \"\\t\", rate = 1e-5 }";
    let manifest = MANIFEST.replace("settings = { days = 7, city = \"Solo\" }", setting);
    let cafe = cafe_with(&manifest);
    for (old, new, line) in [
        ("sep", "between", "between = \"\\t\""),
        ("rate", "part", "part = 1e-5"),
    ] {
        let change =
            json!({ "do": "set", "step": "forecast", "setting": old, "name": new, "value": null });
        let (_, lines) = done(&cafe, change);
        assert!(lines[0].contains(line), "{lines:?}");
    }
    // One without a value is no setting.
    let change =
        json!({ "do": "set", "step": "forecast", "setting": null, "name": "more", "value": null });
    refused(&cafe, change);
}

/// What is shown of a setting comes back as the same setting.
#[test]
fn a_setting_is_the_same_after_it_was_typed_again() {
    for text in [
        "Solo",
        "7",
        "true",
        "1e-5",
        "\t",
        "a\nb",
        "\"",
        "a \\ b",
        "",
        " a ",
        "\u{202e}x",
        "a\u{a0}b",
        "'",
        "{}",
        "2026-11-01",
    ] {
        let setting = Setting {
            text: text.to_owned(),
            kind: "text",
        };
        let typed = as_typed(&setting);
        assert!(!typed.contains(['\t', '\n', '\u{202e}']), "{typed}");
        let cafe = cafe();
        let change = json!({ "do": "set", "step": "forecast", "setting": "city", "name": "city", "value": typed });
        try_to(&cafe, change).unwrap_or_else(|why| panic!("{text:?}: {why}"));
        let project = project::load(cafe.path()).expect("a project");
        let node = project.nodes.iter().find(|node| node.name == "forecast");
        let Kind::Command(command) = &node.expect("there").kind else {
            panic!("it is a program");
        };
        assert_eq!(command.settings["city"], setting, "{typed}");
    }
}

#[test]
fn a_project_with_mistakes_can_be_repaired_and_not_broken_more() {
    // Two wires lead nowhere, and one step reads what it does not get.
    let more = "\n[nodes.lost]\ncode = \"nodes/one.sql\"\ninputs = [\"nobody\"]\n\
        [nodes.lost_too]\ncode = \"nodes/one.sql\"\ninputs = [\"nobody_else\"]\n\
        [nodes.open]\ncode = \"nodes/open.sql\"\n";
    let cafe = cafe_with(&(MANIFEST.to_owned() + more));
    fs::write(cafe.path().join("nodes/one.sql"), "SELECT 1\n").expect("write");
    fs::write(cafe.path().join("nodes/open.sql"), "SELECT * FROM daily\n").expect("write");
    let repair = json!({ "do": "connect", "step": "open", "from": { "step": "daily" } });
    try_to(&cafe, repair).expect("one mistake less");

    // A mistake in some SQL does not hide that this would break a wire.
    let cafe = cafe_with(MANIFEST);
    fs::write(cafe.path().join("nodes/daily.sql"), "SELECT FROM (\n").expect("write");
    let why = refused(
        &cafe,
        json!({ "do": "give_not", "step": "forecast", "result": "cups" }),
    );
    assert!(why.contains("cups"), "{why}");
}

#[test]
fn a_reason_names_the_file_that_it_is_about() {
    let cafe = cafe_with("[project]\nname = \"x\"\nformat = 1\n");
    fs::remove_file(cafe.path().join("pyproject.toml")).expect("removed");
    let new = json!({ "do": "add_step", "name": "a", "kind": "python", "from": null });
    let why = refused(&cafe, new);
    assert!(why.starts_with("pyproject.toml: is missing"), "{why}");
}

/// Nothing in the project names a file there, so it loads. A new step is the first to look.
#[cfg(windows)]
#[test]
fn new_code_is_not_put_on_another_computer() {
    let cafe = tempfile::tempdir().expect("folder");
    let manifest = "[project]\nname = \"x\"\nformat = 1\n";
    fs::write(cafe.path().join("cakrawala.toml"), manifest).expect("write");
    let far = r"\\cakrawala.invalid\share";
    if let Err(error) = std::os::windows::fs::symlink_dir(far, cafe.path().join("nodes")) {
        eprintln!("not tested, because links cannot be made here: {error}");
        return;
    }
    let clock = std::time::Instant::now();
    let new = json!({ "do": "add_step", "name": "a", "kind": "sql", "from": null });
    let why = try_to(&cafe, new).expect_err("refused");
    assert!(why.contains("is a link to another computer"), "{why}");
    assert!(clock.elapsed().as_secs() < 2);
    assert_eq!(text(&cafe, "cakrawala.toml"), manifest);
}

/// The example is written by hand, and the board writes the same lines. What it cannot
/// write yet is the group of packages.
#[test]
fn the_cafe_can_be_made_on_the_board() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/cafe");
    let cafe = cafe_with("[project]\nname = \"cafe\"\nformat = 1\n");
    fs::remove_dir_all(cafe.path().join("nodes")).expect("delete");
    fs::create_dir_all(cafe.path().join("data")).expect("create");
    for file in ["data/sales.csv", "pyproject.toml", "uv.lock"] {
        fs::copy(example.join(file), cafe.path().join(file)).expect("copy");
    }
    let wire = |step: &str, result: Value| json!({ "step": step, "result": result });
    let add = |name: &str, kind: &str, from: Value| json!({ "do": "add_step", "name": name, "kind": kind, "from": from });
    let give = |step: &str, result: Value, name: &str, kind: &str| json!({ "do": "give", "step": step, "result": result, "name": name, "kind": kind });
    let cups = || wire("forecast", json!("cups"));
    for change in [
        json!({ "do": "add_data", "name": "sales", "data": "data/sales.csv" }),
        add("daily", "sql", wire("sales", Value::Null)),
        add("forecast", "python", wire("daily", Value::Null)),
        json!({ "do": "set", "step": "forecast", "setting": null, "name": "days", "value": "7" }),
        give("forecast", json!("output"), "cups", "parquet"),
        give("forecast", Value::Null, "busiest", "value"),
        add("chart", "python", wire("daily", Value::Null)),
        json!({ "do": "connect", "step": "chart", "from": cups() }),
        json!({ "do": "input", "step": "chart", "input": "cups", "name": "forecast", "from": cups() }),
        json!({ "do": "connect", "step": "chart", "from": wire("forecast", json!("busiest")) }),
        give("chart", json!("output"), "picture", "png"),
        add("shopping", "sql", cups()),
    ] {
        try_to(&cafe, change.clone()).unwrap_or_else(|why| panic!("{change}: {why}"));
    }
    let rename = json!({ "do": "input", "step": "shopping", "input": "cups", "name": "forecast", "from": cups() });
    assert_eq!(
        refused(&cafe, rename.clone()),
        "nodes/shopping.sql still reads `cups`. Write `forecast` in the code first."
    );
    for step in ["daily", "forecast", "chart", "shopping"] {
        let code = edit::read_code(&example, step).expect("code").text;
        let before = edit::read_code(cafe.path(), step).expect("code").version;
        edit::write_code(cafe.path(), step, &code, &before, None).expect("written");
    }
    try_to(&cafe, rename).expect("the code has the new name");
    let by_hand = fs::read_to_string(example.join("cakrawala.toml")).expect("text");
    let plain: Vec<&str> = by_hand
        .lines()
        .filter(|line| !line.starts_with('#') && !line.starts_with("packages"))
        .collect();
    assert_eq!(
        text(&cafe, "cakrawala.toml").trim(),
        plain.join("\n").trim()
    );
    project::load(cafe.path()).expect("loads");
}
