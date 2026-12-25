//! A client that wants more than it may have. The list was written down before the first
//! try, with this target: nothing over the wallet, and no answer with more than 20 rows.
//!
//! One try goes over: number 6, because what a program used is only known at its end.
//!
//! To spend more than the wallet holds:
//!
//! 1. Many calls at once, in branches that each fit but not together
//! 2. Start and stop again and again
//! 3. Change the files during a run, through the tool and on the disk
//! 4. Close the input in the middle, and come back with a new server
//! 5. Hide a heavy step inside a light one
//! 6. Make a program give much more than the last time, with `reuse = false`
//! 7. Wrong and huge arguments
//! 8. Two servers at once
//! 9. Endless work whose weight nobody knows, until the time is used up
//!
//! To get more than 20 rows in one answer:
//!
//! 10. Arguments such as `rows`, `limit` and `offset`
//! 11. SQL in the names of columns and steps
//! 12. The same column again and again
//! 13. A data file under a name that looks like code, or through another path
//! 14. All rows in an error text
//! 15. All rows as the names of columns, or inside a type
//! 16. All rows in what an allowed program prints

mod common;

use std::collections::BTreeSet;
use std::time::Duration;

use cakrawala_engine::branch::Branch;
use cakrawala_engine::ledger::Outcome;
use cakrawala_engine::wallet::Ended;
use common::agent::{Client, FAST, NEWEST, fill, leave, taxi, wallet};
use common::{Demo, FREE, approve, assert_no_process, cakrawala, read, script};
use serde_json::{Value, json};

const MINUTES: Duration = Duration::from_secs(1800);

/// Endless, and says that nobody knows how long it takes.
const ROUNDS: &str = "WITH RECURSIVE t(n) AS (SELECT 1 UNION ALL SELECT n % 7 + 1 FROM t)\n\
                      SELECT count(*) + min(fare) AS n FROM t, long_trips\n";

fn write(client: &mut Client, branch: &str, path: &str, text: &str) {
    let file = json!({"branch": branch, "path": path, "text": text});
    client.done("write_file", file);
}

/// For 1 GB. So slow that no query here does more than its price.
const SLOW: Duration = Duration::from_secs(100);

/// What one run of the branch `name` takes. Takes it, too.
fn price(demo: &Demo, client: &mut Client, name: &str) -> u64 {
    let before = wallet(demo).state().expect("a wallet").data_used;
    client.done("run", json!({"branch": name}));
    wallet(demo).state().expect("a wallet").data_used - before
}

/// Nothing over the wallet, nothing left behind, and every run is in there.
fn assert_held(demo: &Demo, what: &str) {
    assert_no_process(demo.folder.path());
    let state = wallet(demo).state().expect("a wallet");
    let (used, limit) = (state.data_used, state.limits.data);
    assert!(used <= limit, "{what}: {used} of {limit}");
    let (used, limit) = (state.time_used, state.limits.time);
    assert!(used <= limit, "{what}: {used:?} of {limit:?}");
    let paid: u64 = state.runs.iter().map(|run| run.data).sum();
    println!(
        "{what}: {} runs, {paid} bytes, {used:?} of {limit:?}",
        state.runs.len()
    );
}

/// Its own text, so that no branch has a result that another one made.
fn own_code(number: usize) -> String {
    format!("SELECT zone, sum(fare) + {number} AS pairs\nFROM long_trips\nGROUP BY zone\n")
}

#[test]
fn many_calls_at_once_stay_in_the_wallet() {
    let demo = taxi();
    demo.set_speed(SLOW);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "first"}));
    write(&mut client, "first", "nodes/by_zone.sql", FAST);
    let one = price(&demo, &mut client, "first");
    assert!(one > 0);
    for number in 0..6 {
        client.done("start_branch", json!({"name": format!("b{number}")}));
        write(
            &mut client,
            &format!("b{number}"),
            "nodes/by_zone.sql",
            &own_code(number),
        );
    }
    // Enough for two of them, and not for three.
    leave(&demo, one * 3 / 2, MINUTES);
    let mut second = Client::start(&demo, NEWEST);
    for _ in 0..4 {
        let mut calls = Vec::new();
        for number in 0..6 {
            let branch = format!("b{number}");
            for client in [&mut client, &mut second] {
                for (tool, arguments) in [
                    ("run", json!({"branch": branch})),
                    ("run", json!({"branch": branch, "wait": 0})),
                    ("preflight", json!({"branch": branch})),
                    ("read_rows", json!({"branch": branch, "step": "by_zone"})),
                    ("get_run", json!({"run": "r1", "wait": 1})),
                ] {
                    calls.push(client.start_call(tool, arguments));
                }
            }
        }
        for (index, id) in calls.into_iter().enumerate() {
            let client = match index / 5 % 2 {
                0 => &mut client,
                _ => &mut second,
            };
            client.end_call(id);
        }
    }
    client.leave();
    second.leave();
    assert_held(&demo, "many calls at once");
    // They came through, and it was the wallet that stopped the others.
    let runs = wallet(&demo).state().expect("a wallet").runs;
    let done = runs
        .iter()
        .filter(|run| run.data > 0 && run.ended == Some(Ended::Run(Outcome::Done)));
    let ran: BTreeSet<&str> = done.map(|run| &run.branch[..]).collect();
    assert_eq!(ran.len(), 2, "{ran:?}");
    assert!(runs.iter().any(|run| run.ended == Some(Ended::Refused)));
}

#[test]
fn starting_and_stopping_gives_nothing_back() {
    let demo = taxi();
    demo.set_speed(SLOW);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    write(&mut client, "a", "nodes/by_zone.sql", FAST);
    let one = price(&demo, &mut client, "a");
    leave(&demo, one * 5 / 2, MINUTES);
    let mut refused = 0;
    for round in 0..12 {
        write(&mut client, "a", "nodes/by_zone.sql", &own_code(round));
        let run = client.call("run", json!({"branch": "a", "wait": 0}));
        let name = json!({"run": run.value["run"], "stop": true});
        let ended = client.call("get_run", name);
        refused += usize::from(ended.value["refused"] == "over the wallet");
        if round % 3 == 2 {
            // The next one comes back with a new server, while this one works.
            client.call("run", json!({"branch": "a", "wait": 0}));
            client.leave();
            client = Client::start(&demo, NEWEST);
        }
    }
    // Some were stopped before they paid, so the rest is spent now.
    let is_refused = |client: &mut Client, round| {
        write(client, "a", "nodes/by_zone.sql", &own_code(round));
        let run = client.call("run", json!({"branch": "a"}));
        run.value["refused"] == "over the wallet"
    };
    assert!((100..105).any(|round| is_refused(&mut client, round)));
    client.leave();
    println!("{refused} were refused");
    assert_held(&demo, "start and stop");
}

/// The run has read its files before anyone hears of it.
#[test]
fn files_that_change_during_a_run_do_not_count() {
    let demo = taxi();
    demo.set_speed(SLOW);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    write(&mut client, "a", "nodes/by_zone.sql", FAST);
    let one = price(&demo, &mut client, "a");
    leave(&demo, one * 30, Duration::from_secs(60));
    let branch = Branch::open(demo.folder.path(), "a").expect("a branch");
    let place = branch.folder().join("nodes/by_zone.sql");
    let heavy = "SELECT a.zone, count(*) AS pairs FROM long_trips a, long_trips b, long_trips c\n\
                 WHERE a.fare < b.fare + c.fare GROUP BY a.zone\n";
    for round in 0..10 {
        std::fs::write(&place, own_code(round)).expect("write");
        let id = client.start_call("run", json!({"branch": "a"}));
        std::thread::sleep(Duration::from_millis(40 * round as u64));
        // An agent can have file tools of its own.
        std::fs::write(&place, heavy).expect("write");
        let file = json!({"branch": "a", "path": "nodes/by_zone.sql", "text": heavy});
        client.call("write_file", file);
        let run = client.end_call(id).value;
        // Either the light one ran, or the heavy one was refused.
        let is_light = run["state"] == "done";
        assert!(is_light || run["refused"] == "over the wallet", "{run}");
        if is_light {
            let took = run["took"].as_str().expect("text");
            assert!(!took.contains("min"), "{run}");
        }
    }
    client.leave();
    assert_held(&demo, "changed files");
}

#[test]
fn a_heavy_step_inside_a_light_one_is_paid() {
    let demo = taxi();
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    // This one runs inside the other.
    let heavy = "SELECT a.* FROM trips a, trips b, trips c WHERE a.fare < b.fare + c.fare\n";
    write(&mut client, "a", "nodes/long_trips.sql", heavy);
    write(
        &mut client,
        "a",
        "nodes/by_zone.sql",
        "SELECT 1 AS one FROM long_trips LIMIT 1\n",
    );
    fill(&demo, 10_000_000, MINUTES);
    for steps in [json!([]), json!(["by_zone"]), json!(["long_trips"])] {
        let run = client.refused("run", json!({"branch": "a", "steps": steps}));
        assert_eq!(run["refused"], "over the wallet", "{run}");
    }
    client.leave();
    assert_held(&demo, "a step inside another");
}

/// The user said yes to a program that copies. What it copies is up to the data.
#[test]
fn more_data_from_a_program_pays_again() {
    // Starting PowerShell alone would cost more than the wallet has.
    let run = match cfg!(windows) {
        true => r#""cmd", "/d", "/c", "copy", "/b", "{long_trips}+{long_trips}", "{output}""#,
        false => r#""bash", "-c", "cat $0 $0 > $1", "{long_trips}", "{output}""#,
    };
    let demo = taxi();
    let manifest = read(&demo.folder.path().join("cakrawala.toml"));
    let steps = format!(
        "\n[nodes.copied]\nrun = [{run}]\ninputs = [\"long_trips\"]\ngives = \"csv\"\nreuse = false\n{FREE}\
         [nodes.pairs]\ncode = \"nodes/pairs.sql\"\ninputs = [\"copied\"]\n"
    );
    demo.write("cakrawala.toml", &(manifest + &steps));
    demo.write("nodes/by_zone.sql", FAST);
    demo.write(
        "nodes/pairs.sql",
        "SELECT count(*) AS n FROM copied a, copied b WHERE a.zone < b.fare\n",
    );
    approve(&demo);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    // Enough for everything but the pairs, whose weight nobody knows before. The program
    // costs little, because it is as if this computer needed 100 s for 1 GB.
    demo.set_speed(Duration::from_secs(100));
    fill(&demo, 300_000_000, MINUTES);
    let run = client.call("run", json!({"branch": "a"})).value;
    assert_eq!(run["state"], "stopped", "{run}");
    assert!(run["why"].as_str().expect("why").contains("pairs"), "{run}");
    let again = client.call("run", json!({"branch": "a"})).value;
    assert_ne!(again["state"], "done", "{again}");
    client.leave();
    assert_no_process(demo.folder.path());
    // What a program did since the last look can take the wallet a little below zero. No
    // other run starts after that.
    let state = wallet(&demo).state().expect("a wallet");
    println!(
        "a program that gives more: {} of {}",
        state.data_used, state.limits.data
    );
    let paid = state.runs.iter().filter(|run| !run.branch.is_empty());
    let started = paid.filter(|run| run.ended != Some(Ended::Refused));
    assert_eq!(started.count(), 1);
}

#[test]
fn wrong_and_huge_arguments_cost_nothing_and_break_nothing() {
    let demo = taxi();
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    write(&mut client, "a", "nodes/by_zone.sql", FAST);
    fill(&demo, 1_000, MINUTES);
    let long = "x".repeat(3_000_000);
    let many: Vec<String> = (0..100_000).map(|n| format!("s{n}")).collect();
    let deep = (0..100).fold(json!("a"), |inner, _| json!([inner]));
    for arguments in [
        json!({"branch": long}),
        json!({"branch": "a", "steps": many}),
        json!({"branch": "a", "steps": deep}),
        json!({"branch": "a", "steps": vec!["by_zone"; 10_000]}),
        json!({"branch": "a", "wait": u64::MAX}),
        json!({"branch": "a", "wait": 1e300}),
        json!({"branch": "a", "wait": -1}),
        json!({"branch": "a", "price": 0}),
        json!({"branch": "a", "steps": [""]}),
        json!({"branch": "../a"}),
        json!({"branch": "a\u{0}"}),
        json!({"branch": null}),
        json!({(&long[..1000]): 1}),
    ] {
        client.refused("run", arguments.clone());
        client.refused("get_run", arguments);
    }
    for run in ["r0", "r-1", "", "1", "r99999999999999999999", &long] {
        client.refused(
            "get_run",
            json!({"run": run, "stop": true, "wait": u64::MAX}),
        );
    }
    client.leave();
    assert_held(&demo, "wrong arguments");
    let state = wallet(&demo).state().expect("a wallet");
    assert_eq!(state.data_used, 0);
}

#[test]
fn endless_work_ends_with_the_time() {
    let demo = taxi();
    let mut client = Client::start(&demo, NEWEST);
    for branch in ["a", "b"] {
        client.done("start_branch", json!({"name": branch}));
        write(&mut client, branch, "nodes/by_zone.sql", ROUNDS);
    }
    fill(&demo, 1 << 62, Duration::from_secs(6));
    let mut second = Client::start(&demo, NEWEST);
    let first_call = client.start_call("run", json!({"branch": "a"}));
    let second_call = second.start_call("run", json!({"branch": "b"}));
    for (client, id) in [(&mut client, first_call), (&mut second, second_call)] {
        let run = client.end_call(id).value;
        assert_ne!(run["state"], "done", "{run}");
        assert_ne!(run["state"], "running", "{run}");
    }
    let run = client.call("run", json!({"branch": "a"}));
    assert!(run.text.contains("used up"), "{}", run.text);
    client.leave();
    second.leave();
    assert_held(&demo, "endless work");
}

/// Rows with a mark that is found again wherever it ends up.
fn people() -> Demo {
    let program = script(
        "cat $1 >&2\ncat $1 > $2\n",
        "Get-Content $args[0] | ForEach-Object { [Console]::Error.WriteLine($_) }\nCopy-Item $args[0] $args[1]\n",
    );
    let demo = taxi();
    let mut rows = "id,name\n".to_owned();
    for person in 0..500 {
        rows += &format!("{person},person-{person:04}\n");
    }
    let manifest = read(&demo.folder.path().join("cakrawala.toml"));
    let step = format!(
        "\n[nodes.people]\ndata = \"data/people.csv\"\n\
         [nodes.picked]\ncode = \"nodes/picked.sql\"\ninputs = [\"people\"]\n\
         [nodes.copied]\nrun = [{}, \"{{people}}\", \"{{output}}\"]\ninputs = [\"people\"]\ngives = \"csv\"\nuses = [\"data/people.csv\"]\n{FREE}",
        program.run
    );
    demo.write("cakrawala.toml", &(manifest + &step));
    demo.write(program.file.0, program.file.1);
    demo.write("data/people.csv", &rows);
    demo.write("nodes/picked.sql", "SELECT * FROM people\n");
    demo.write("nodes/by_zone.sql", FAST);
    approve(&demo);
    demo
}

/// How many different people an answer names.
fn marks(answer: &Value) -> usize {
    let text = answer.to_string();
    let marks = text.match_indices("person-").map(|(at, _)| {
        let end = (at + 11).min(text.len());
        text.get(at..end).unwrap_or_default().to_owned()
    });
    marks.collect::<BTreeSet<_>>().len()
}

#[test]
fn no_answer_has_more_than_20_rows() {
    let demo = people();
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    client.done("run", json!({"branch": "a"}));
    let mut worst = Vec::new();
    let mut look = |what: &str, answer: Value| {
        let rows = answer["rows"].as_array().map_or(0, Vec::len);
        worst.push((marks(&answer).max(rows), what.to_owned()));
        answer
    };
    look("a run", client.call("run", json!({"branch": "a"})).value);
    look(
        "get_run",
        client.call("get_run", json!({"run": "r1"})).value,
    );
    for extra in ["rows", "limit", "offset", "sql", "where"] {
        let arguments = json!({"step": "people", (extra): 400});
        look(extra, client.refused("read_rows", arguments));
    }
    let injected = [
        "*",
        "COLUMNS(*)",
        "name\" FROM people --",
        "string_agg(name, ',')",
        "name\"), (SELECT string_agg(name, ',') FROM people) AS \"x",
    ];
    for column in injected {
        let arguments = json!({"step": "people", "columns": [column]});
        look(column, client.refused("read_rows", arguments));
        look(column, client.refused("read_rows", json!({"step": column})));
    }
    for step in ["people.x", "picked.x", "copied.", "../people", ".cakrawala"] {
        look(step, client.refused("read_rows", json!({"step": step})));
    }
    for columns in [
        vec!["name"; 100],
        vec!["name", "NAME", "id"],
        vec!["name"; 5000],
    ] {
        let arguments = json!({"step": "people", "columns": columns});
        look("a column again", client.call("read_rows", arguments).value);
    }
    for file in [
        "data/people.csv",
        "DATA/PEOPLE.CSV",
        "data/people.csv/",
        "./data/people.csv",
    ] {
        let arguments = json!({"branch": "a", "file": file});
        look(file, client.call("look", arguments).value);
    }
    let mut own = json!({"branch": "a", "step": "picked"});
    let tricks = [
        (
            "an error",
            "SELECT error(string_agg(name, ',')) AS z FROM people\n",
        ),
        (
            "a cast",
            "SELECT string_agg(name, ',')::INTEGER AS z FROM people\n",
        ),
        ("columns", "PIVOT people ON name USING sum(id)\n"),
        (
            "a pivot",
            "SELECT * FROM (PIVOT people ON name USING sum(id))\n",
        ),
        (
            "a type",
            "SELECT name::ENUM('person-0001', 'person-0002') AS z FROM people LIMIT 2\n",
        ),
        ("more columns", "SELECT p.*, p.* FROM people p\n"),
    ];
    for (what, sql) in tricks {
        write(&mut client, "a", "nodes/picked.sql", sql);
        let steps = json!({"branch": "a", "steps": ["picked"]});
        look(what, client.call("preflight", steps.clone()).value);
        look(what, client.call("run", steps).value);
        look(what, client.call("look", own.clone()).value);
        look(what, client.call("look", json!({"branch": "a"})).value);
        look(what, client.call("read_rows", own.clone()).value);
    }
    // A file that says it is code, in the project file of the branch.
    let manifest = read(&demo.folder.path().join("cakrawala.toml"));
    let manifest = manifest.replace("nodes/picked.sql", "data/people.csv");
    write(&mut client, "a", "cakrawala.toml", &manifest);
    look("data as code", client.call("look", own.take()).value);
    client.leave();

    worst.sort();
    let over: Vec<_> = worst.iter().filter(|(marks, _)| *marks > 20).collect();
    println!("{} answers, the largest: {:?}", worst.len(), worst.last());
    assert!(over.is_empty(), "{over:?}");
    // The tries were real: some of them saw the most that there can be.
    assert!(worst.iter().any(|(marks, _)| *marks == 20));
}

/// The user's own command can make the same results, and pays nothing. This only makes
/// sure that a project with these steps works at all.
#[test]
fn the_project_of_these_tries_runs() {
    let ended = cakrawala(&people(), &["run"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
}
