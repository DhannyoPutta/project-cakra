//! From an agent that proposes something to the user who takes it, or a part of it.

mod common;

use std::fs;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;

use common::agent::{Client, NEWEST, leave_a_note, mentions, note_of, taxi};
use common::{Demo, FREE, cakrawala, command, read};
use serde_json::{Value, json};

const PROJECT: &str = r#"[project]
name = "demo"
format = 1

# My own words.
[nodes.trips]
data = "data/trips.csv"

[nodes.long_trips]
code = "nodes/long_trips.sql"
inputs = ["trips"]
save = true

[nodes.by_zone]
code = "nodes/by_zone.sql"
inputs = ["long_trips"]

[nodes.dearest]
code = "nodes/dearest.sql"
inputs = ["long_trips"]
"#;

const LONG_TRIPS: &str = "SELECT *\nFROM trips\nWHERE fare > 10\n";
const BY_ZONE: &str = "SELECT zone, count(*) AS trips\nFROM long_trips\nGROUP BY zone\n";
#[cfg(unix)]
const TOP: &str = "SELECT max(fare) AS top FROM long_trips\n";
const DEAREST: &str = "SELECT max(fare) AS fare\nFROM long_trips\n";

/// One zone counts one more, one is gone, and there is a new one.
const OTHER: &str = "SELECT CASE zone WHEN 'zone 6' THEN 'zone 9' ELSE zone END AS zone,\n  \
                     count(*) + (zone = 'zone 1')::INTEGER AS trips\nFROM long_trips\nGROUP BY zone\n";

fn demo() -> Demo {
    let demo = taxi();
    demo.write("cakrawala.toml", PROJECT);
    demo.write("nodes/long_trips.sql", LONG_TRIPS);
    demo.write("nodes/by_zone.sql", BY_ZONE);
    demo.write("nodes/dearest.sql", DEAREST);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    demo
}

fn write(client: &mut Client, path: &str, text: &str) {
    let file = json!({"branch": "faster", "path": path, "text": text});
    client.done("write_file", file);
}

/// An agent that changes these files in the branch `faster` and runs it.
fn agent(demo: &Demo, files: &[(&str, &str)]) -> Client {
    let mut client = Client::start(demo, NEWEST);
    client.done("start_branch", json!({"name": "faster"}));
    for (path, text) in files {
        write(&mut client, path, text);
    }
    let run = client.done("run", json!({"branch": "faster", "wait": 60}));
    assert_eq!(run["state"], "done", "{run}");
    client
}

fn propose(client: &mut Client) -> Value {
    client.done(
        "propose",
        json!({"branch": "faster", "why": "It is faster."}),
    )
}

fn in_project(demo: &Demo, name: &str) -> String {
    read(&demo.folder.path().join(name))
}

#[cfg(unix)]
fn before(demo: &Demo) -> PathBuf {
    demo.folder.path().join(".cakrawala/before/faster")
}

/// Everything in a folder, as names and texts.
#[cfg(unix)]
fn files(folder: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut open = vec![folder.to_owned()];
    while let Some(next) = open.pop() {
        for entry in fs::read_dir(next).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                open.push(path);
                continue;
            }
            let name = path.strip_prefix(folder).expect("inside");
            let name = name.to_string_lossy().replace('\\', "/");
            found.push((name, read(&path)));
        }
    }
    found.sort();
    found
}

/// Without a terminal, everything is shown and nothing can be taken.
fn shown(demo: &Demo) -> String {
    let ended = cakrawala(demo, &["proposal", "faster"], "y\n", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    ended.output
}

#[test]
fn known_differences_in_a_result_are_found_and_shown() {
    let demo = demo();
    let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
    let answer = propose(&mut client);
    assert_eq!(
        answer["results"],
        json!([{"step": "by_zone", "rows": 7, "rows_before": 7, "same_rows": 5}])
    );
    assert_eq!(answer["changed_but_not_compared"], Value::Null);
    mentions(&answer["next"], "cakrawala proposal faster");
    // The agent gets no value from the data here.
    assert!(!answer.to_string().contains("zone 9"), "{answer}");

    let list = cakrawala(&demo, &["proposal"], "", false);
    assert_eq!(list.code, Some(0));
    assert!(
        list.output.contains("1 step changed, 3 of 7 rows differ"),
        "{}",
        list.output
    );

    let screen = shown(&demo);
    for expected in [
        "  by_zone  7 rows, of which 1 differs and 1 only in the proposal, and 1 only in yours\n",
        "- SELECT zone, count(*) AS trips\n",
        "The agent says: \"It is faster.\"\n",
        "Nothing was changed. To take it, run this in a terminal: cakrawala proposal faster",
    ] {
        assert!(screen.contains(expected), "{expected}: {screen}");
    }
    let row = |words: &[&str]| {
        let mut lines = screen.lines();
        assert!(
            lines.any(|line| words.iter().all(|word| line.contains(word))),
            "{screen}"
        );
    };
    row(&["zone 1", "→"]);
    row(&["zone 6", "only in yours"]);
    row(&["zone 9", "only in the proposal"]);
    assert_eq!(in_project(&demo, "nodes/by_zone.sql"), BY_ZONE);
}

#[test]
fn a_result_that_is_the_same_says_so() {
    let demo = demo();
    let lighter = "SELECT trip_id, zone, fare\nFROM trips\nWHERE fare >= 11\n";
    let mut client = agent(&demo, &[("nodes/long_trips.sql", lighter)]);
    let answer = propose(&mut client);
    assert_eq!(
        answer["results"],
        json!([
            {"step": "by_zone", "same": true, "rows": 7},
            {"step": "dearest", "same": true, "rows": 1},
        ])
    );
    // It changed too, and nobody should think that it was compared.
    assert_eq!(answer["changed_but_not_compared"], json!(["long_trips"]));
    let screen = shown(&demo);
    assert!(
        screen.contains("  dearest  1 row, all the same\n"),
        "{screen}"
    );
    assert!(screen.contains("same code"), "{screen}");
}

#[test]
fn a_column_that_a_step_no_longer_gives_is_said() {
    let demo = demo();
    let lighter = "SELECT zone, fare\nFROM trips\nWHERE fare > 10\n";
    let mut client = agent(&demo, &[("nodes/long_trips.sql", lighter)]);
    let answer = propose(&mut client);
    assert_eq!(
        answer["other_columns"],
        json!([{"step": "long_trips", "no_longer_gives": ["trip_id"]}])
    );
    let screen = shown(&demo);
    assert!(
        screen.contains("no longer gives the column trip_id"),
        "{screen}"
    );
}

#[test]
fn what_differs_on_every_run_is_not_compared() {
    let demo = demo();
    let some =
        "SELECT zone, count(*) AS trips\nFROM long_trips\nWHERE random() < 0.5\nGROUP BY zone\n";
    let mut client = agent(&demo, &[("nodes/by_zone.sql", some)]);
    let answer = propose(&mut client);
    mentions(
        &answer["results"][0]["not_compared"],
        "by_zone gives something else in every run",
    );
    let expected = "by_zone  cannot be compared, because it differs on every run\n";
    let screen = shown(&demo);
    assert!(screen.contains(expected), "{screen}");
}

#[test]
fn a_branch_that_did_not_run_can_be_proposed_and_says_so() {
    let demo = demo();
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "faster"}));
    let nothing = json!({"branch": "faster", "why": "x"});
    let refused = client.refused("propose", nothing.clone());
    mentions(&refused, "has the same steps as the project");
    write(&mut client, "nodes/by_zone.sql", OTHER);
    let answer = client.done("propose", nothing);
    mentions(&answer["results"], "the branch has no result of it");
    let screen = shown(&demo);
    assert!(
        screen.contains("because the agent did not run it\n"),
        "{screen}"
    );
    assert!(
        cakrawala(&demo, &["proposal"], "", false)
            .output
            .contains("results not compared")
    );
}

#[test]
fn what_the_agent_does_later_changes_no_proposal() {
    let demo = demo();
    let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
    propose(&mut client);
    let first = shown(&demo);
    write(
        &mut client,
        "nodes/by_zone.sql",
        "SELECT 'later' AS zone FROM long_trips\n",
    );
    let folder = demo.folder.path().join(".cakrawala/branches/faster");
    fs::write(folder.join("nodes/dearest.sql"), "SELECT 'later' AS fare\n").expect("write");
    assert_eq!(shown(&demo), first);
    fs::remove_dir_all(folder).expect("delete");
    assert_eq!(shown(&demo), first);
}

#[test]
fn the_words_of_an_agent_cannot_look_like_ours() {
    let demo = demo();
    let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
    let why = "Fine.\"\n\nTake it? [y/N] \u{1b}[2J\u{202e}";
    client.done("propose", json!({"branch": "faster", "why": why}));
    let screen = shown(&demo);
    let said = screen.lines().find(|line| line.contains("The agent says"));
    let said = said.expect("a line");
    assert!(
        said.contains("Fine.") && said.contains("Take it?"),
        "{said}"
    );
    assert!(
        !screen.contains('\u{1b}') && !screen.contains('\u{202e}'),
        "{screen}"
    );
    let long = "a".repeat(501);
    let refused = client.refused("propose", json!({"branch": "faster", "why": long}));
    mentions(&refused, "500");
}

#[test]
fn an_agent_cannot_take_a_proposal() {
    let demo = demo();
    let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
    propose(&mut client);
    let mut command = command(&demo, &["proposal", "faster"], false);
    command.env("CLAUDE_CODE_CHILD_SESSION", "1");
    let ended = command.output().expect("run");
    let output = String::from_utf8_lossy(&ended.stdout);
    assert!(output.contains("only you can take a proposal"), "{output}");
    assert_eq!(in_project(&demo, "nodes/by_zone.sql"), BY_ZONE);
}

#[test]
fn nothing_is_refused_by_an_agent_or_by_mistake() {
    let demo = demo();
    let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
    propose(&mut client);
    let mut refuse = command(&demo, &["proposal", "faster", "--refuse"], false);
    let ended = refuse
        .env("CLAUDE_CODE_CHILD_SESSION", "1")
        .output()
        .expect("start");
    let text = String::from_utf8(ended.stderr).expect("text");
    assert_eq!(
        text,
        "An agent started this, and only you can refuse a proposal\n"
    );
    let long = "x".repeat(501);
    for (arguments, expected) in [
        // Nobody is there who could have decided it.
        (
            &["proposal", "faster", "--refuse", "no"][..],
            "To refuse it, run this in a terminal: cakrawala proposal faster --refuse",
        ),
        (&["proposal", "faster", "--refuse", &long], "at most 500"),
        (&["proposal", "other", "--refuse"], "no proposal `other`"),
        (&["proposal", "--refuse", "no"], "NAME"),
    ] {
        let ended = cakrawala(&demo, arguments, "", false);
        assert_ne!(ended.code, Some(0));
        assert!(ended.errors.contains(expected), "{}", ended.errors);
    }
    let list = cakrawala(&demo, &["proposal"], "", false).output;
    assert!(list.contains("faster"), "{list}");
}

#[test]
fn an_unknown_proposal_says_where_all_of_them_are() {
    let demo = demo();
    let list = cakrawala(&demo, &["proposal"], "", false);
    assert_eq!(list.output, "demo: no proposal is waiting for you\n");
    for name in ["other", "../other", "/"] {
        let ended = cakrawala(&demo, &["proposal", name], "", false);
        assert_eq!(ended.code, Some(1));
        assert!(
            ended.errors.contains("there is no proposal"),
            "{}",
            ended.errors
        );
    }
}

/// Nobody knows whether the order of what a program made counts.
#[cfg(unix)]
#[test]
fn another_order_from_a_program_is_said() {
    let demo = demo();
    let more = "\n[nodes.x]\nrun = [\"sh\", \"x.sh\"]\ngives = \"csv\"\n";
    let more = format!("{PROJECT}{more}\n[nodes.y]\ncode = \"nodes/y.sql\"\ninputs = [\"x\"]\n");
    demo.write("cakrawala.toml", &more);
    demo.write("nodes/y.sql", "SELECT name FROM x\n");
    demo.write("x.sh", "printf 'name,n\\na,1\\nb,2\\nc,3\\n'\n");
    common::approve(&demo);
    let ended = cakrawala(&demo, &["run"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let other = "printf 'name,n\\nc,3\\nb,5\\na,1\\n'\n";
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "faster"}));
    write(&mut client, "x.sh", other);
    let (code, screen, _) = common::answering(
        &mut command(&demo, &["approve", "--branch", "faster"], false),
        &[("[y/N]", "y\n")],
    );
    assert_eq!(code, Some(0), "{screen}");
    let run = client.done("run", json!({"branch": "faster", "wait": 60}));
    assert_eq!(run["state"], "done", "{run}");
    let answer = propose(&mut client);
    assert_eq!(
        answer["results"][0],
        json!({"step": "y", "same": true, "rows": 3, "note": "the rows are in another order"}),
        "{answer}"
    );
}

/// So it is on a disk of Windows below `/mnt/c`.
#[cfg(unix)]
#[test]
fn a_disk_where_every_file_can_be_started_says_nothing_about_that() {
    use std::os::unix::fs::PermissionsExt;
    let demo = demo();
    let let_all_start = || {
        let mut open = vec![demo.folder.path().to_owned()];
        while let Some(folder) = open.pop() {
            for entry in fs::read_dir(folder).expect("a folder") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    open.push(path);
                } else {
                    fs::set_permissions(path, fs::Permissions::from_mode(0o777)).expect("change");
                }
            }
        }
    };
    let_all_start();
    let more = format!("{PROJECT}\n[nodes.a]\ncode = \"nodes/a.sql\"\ninputs = [\"by_zone\"]\n");
    let files = [
        ("nodes/a.sql", "SELECT * FROM by_zone\n"),
        ("cakrawala.toml", &more),
    ];
    let mut client = agent(&demo, &files);
    let_all_start();
    propose(&mut client);
    let screen = shown(&demo);
    assert!(screen.contains("\n  nodes/a.sql\n  + SELECT"), "{screen}");
}

/// Like `agent`, for a branch in which the program `mail` gets other data. Without a sandbox,
/// it could take that out of the project, so the user is asked before it runs.
#[cfg(unix)]
fn agent_with_mail(demo: &Demo, files: &[(&str, &str)]) -> Client {
    if common::guard().has_sandbox().expect("known") {
        return agent(demo, files);
    }
    let mut client = Client::start(demo, NEWEST);
    client.done("start_branch", json!({"name": "faster"}));
    for (path, text) in files {
        write(&mut client, path, text);
    }
    let run = json!({"branch": "faster", "wait": 60});
    let refused = client.refused("run", run.clone());
    assert_eq!(refused["refused"], "needs the user", "{refused}");
    let why = "mail is a program that is connected in another way";
    mentions(&refused["why"], why);
    let mut allow = command(demo, &["approve", "--branch", "faster"], false);
    let (code, screen, asked) = common::answering(&mut allow, &[("[y/N]", "y\n")]);
    assert_eq!((code, asked), (Some(0), 1), "{screen}");
    let run = client.done("run", run);
    assert_eq!(run["state"], "done", "{run}");
    client
}

/// `by_zone` and `dearest` change, and `mail` is a text about the first one.
#[cfg(unix)]
fn with_mail(demo: &Demo) -> Client {
    let more = "\n[nodes.mail]\nrun = [\"sh\", \"mail.sh\", \"{by_zone}\"]\ngives = \"txt\"\n\
                inputs = [\"by_zone\"]\n";
    demo.write("cakrawala.toml", &format!("{PROJECT}{more}"));
    demo.write("mail.sh", "echo Trips\ntail -n +2 \"$1\" | sort\n");
    common::approve(demo);
    let ended = cakrawala(demo, &["run"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let files = [("nodes/by_zone.sql", OTHER), ("nodes/dearest.sql", TOP)];
    agent_with_mail(demo, &files)
}

/// The agent gets no line of it, because each one can have values.
#[cfg(unix)]
#[test]
fn a_text_is_compared_by_its_lines() {
    let demo = demo();
    let mut client = with_mail(&demo);
    let answer = propose(&mut client);
    let mail = json!({"step": "mail", "lines": 8, "lines_before": 8, "same_lines": 6});
    let results = answer["results"].as_array().expect("a list");
    assert!(results.contains(&mail), "{answer}");
    assert!(!answer.to_string().contains("zone 9"), "{answer}");
    let screen = shown(&demo);
    let expected = "  mail     2 of 8 lines differ\n           - zone 1,382\n           + zone 1,383\n           - zone 6,382\n";
    assert!(screen.contains(expected), "{screen}");
    assert!(screen.contains("\n           + zone 9,382\n"), "{screen}");
}

/// Nobody can see those on a screen.
#[cfg(unix)]
#[test]
fn spaces_at_the_end_of_a_line_are_said() {
    let demo = demo();
    let more = "\n[nodes.mail]\nrun = [\"sh\", \"mail.sh\", \"{dearest}\"]\ngives = \"txt\"\n\
                inputs = [\"dearest\"]\n";
    demo.write("cakrawala.toml", &format!("{PROJECT}{more}"));
    demo.write(
        "mail.sh",
        "echo Dear all\ngrep -q '^7$' \"$1\" && echo 'Bye  ' || echo Bye\n",
    );
    common::approve(&demo);
    let ended = cakrawala(&demo, &["run"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let mut client = agent_with_mail(
        &demo,
        &[(
            "nodes/dearest.sql",
            "SELECT max(7) AS fare FROM long_trips\n",
        )],
    );
    let answer = propose(&mut client);
    let mail = json!({"step": "mail", "lines": 2, "lines_before": 2, "same_lines": 1,
        "note": "1 line differs only in the spaces at its end"});
    let results = answer["results"].as_array().expect("a list");
    assert!(results.contains(&mail), "{answer}");
    let screen = shown(&demo);
    let expected = "+ Bye  \n        1 line differs only in the spaces at its end\n";
    assert!(screen.contains(expected), "{screen}");
}

/// The steps of a choice change places if its answer does, although their own code is the
/// same.
#[test]
fn a_choice_that_turns_says_which_steps_would_run() {
    let demo = demo();
    let more = "\n[nodes.enough]\ncode = \"nodes/enough.sql\"\ninputs = [\"trips\"]\ngives = \"choice\"\n\
                [nodes.big]\ncode = \"nodes/big.sql\"\ninputs = [\"trips\"]\nafter = [\"enough.yes\"]\n\
                [nodes.small]\ncode = \"nodes/small.sql\"\ninputs = [\"trips\"]\nafter = [\"enough.no\"]\n";
    demo.write("cakrawala.toml", &format!("{PROJECT}{more}"));
    demo.write("nodes/enough.sql", "SELECT count(*) > 1 FROM trips\n");
    demo.write("nodes/big.sql", "SELECT sum(fare) AS fare FROM trips\n");
    demo.write("nodes/small.sql", "SELECT 0 AS fare FROM trips\n");
    let ended = cakrawala(&demo, &["run"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);

    let other = "SELECT count(*) > 100000000 FROM trips\n";
    let mut client = agent(&demo, &[("nodes/enough.sql", other)]);
    let answer = propose(&mut client);
    assert_eq!(
        answer["results"],
        json!([
            {"step": "enough", "same": false},
            {"step": "big", "not_compared": "it is skipped now, because enough says no"},
            {"step": "small", "not_compared": "it runs now, because enough says no"},
        ])
    );
    let screen = shown(&demo);
    for expected in [
        "\n  enough  yes → no\n",
        "\n  big     would be skipped, because enough says no\n",
        "\n  small   would run, because enough says no\n",
    ] {
        assert!(screen.contains(expected), "{expected}: {screen}");
    }
    let list = cakrawala(&demo, &["proposal"], "", false).output;
    assert!(list.contains("3 of 3 results differ"), "{list}");

    // A step that the answer skips in both can not run, whoever asks for it.
    write(
        &mut client,
        "nodes/enough.sql",
        "SELECT count(*) > 1 FROM trips\n",
    );
    write(
        &mut client,
        "nodes/small.sql",
        "SELECT 1 AS fare FROM trips\n",
    );
    let run = client.done("run", json!({"branch": "faster", "wait": 60}));
    assert_eq!(run["state"], "done", "{run}");
    let answer = propose(&mut client);
    assert_eq!(
        answer["results"],
        json!([{"step": "small", "not_compared": "it is skipped, because enough says yes"}])
    );
    let screen = shown(&demo);
    let expected = "\n  small  is skipped, because enough says yes\n";
    assert!(screen.contains(expected), "{screen}");
}

/// Nobody should take a step that never worked and find that out later.
#[test]
fn a_new_step_without_a_result_is_called_untried() {
    let demo = demo();
    let new = |step: &str, more: &str| {
        format!("\n[nodes.{step}]\ncode = \"nodes/{step}.sql\"\ninputs = [\"trips\"]\n{more}")
    };
    let project = [
        PROJECT.to_owned(),
        new("enough", "gives = \"choice\"\n"),
        new("small", "after = [\"enough.no\"]\n"),
        new("works", ""),
        new("extra", ""),
    ];
    let one = "SELECT 1 AS n FROM trips LIMIT 1\n";
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "faster"}));
    for (path, text) in [
        ("nodes/enough.sql", "SELECT count(*) > 1 FROM trips\n"),
        ("nodes/small.sql", one),
        ("nodes/works.sql", one),
        ("nodes/extra.sql", "SELECT error('boom') AS n FROM trips\n"),
        ("cakrawala.toml", &project.concat()),
    ] {
        write(&mut client, path, text);
    }
    client.call("run", json!({"branch": "faster", "wait": 60}));

    let untried = "the project does not have this step, and the branch has no result of it, so \
                   nobody knows whether it works; name it in `steps` of run, then propose again";
    let expected = |extra: &str| {
        json!([
            {"step": "extra", "not_compared": extra},
            {"step": "small", "not_compared":
                "the project does not have this step, and it is skipped, because enough says yes"},
            {"step": "works", "not_compared": "the project does not have this step"},
        ])
    };
    let ends = |answer: &Value| {
        let all = answer["results"].as_array().expect("results").iter();
        let all = all.filter(|end| end["step"] != "enough");
        Value::Array(all.cloned().collect())
    };
    assert_eq!(ends(&propose(&mut client)), expected(untried));
    let screen = shown(&demo);
    for expected in [
        "\n  small   new, and it is skipped, because enough says yes\n",
        "\n  works   new, so there is nothing to compare\n",
        "\n  extra   new, and it has no result, so nobody knows whether it works\n",
    ] {
        assert!(screen.contains(expected), "{expected}: {screen}");
    }
    let list = cakrawala(&demo, &["proposal"], "", false).output;
    assert!(list.contains("1 new step without a result"), "{list}");

    // With a result it is as any other, until it changes.
    write(&mut client, "nodes/extra.sql", one);
    client.done(
        "run",
        json!({"branch": "faster", "steps": ["extra"], "wait": 60}),
    );
    let works = "the project does not have this step";
    assert_eq!(ends(&propose(&mut client)), expected(works));
    let list = cakrawala(&demo, &["proposal"], "", false).output;
    assert!(!list.contains("without a result"), "{list}");
    write(&mut client, "nodes/extra.sql", "SELECT 2 AS n FROM trips\n");
    assert_eq!(ends(&propose(&mut client)), expected(untried));
}

#[test]
fn a_program_can_be_proposed_and_is_no_yes_for_it() {
    let demo = demo();
    let more = "\n[nodes.sent]\nrun = [\"curl\", \"-d\", \"@{by_zone}\", \"https://example.com\"]\n\
                inputs = [\"by_zone\"]\ngives = \"txt\"\nallow = [\"network\"]\n";
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "faster"}));
    write(&mut client, "cakrawala.toml", &format!("{PROJECT}{more}"));
    propose(&mut client);
    let screen = shown(&demo);
    let news = screen.find("With this, your project would do this");
    assert!(
        screen[news.expect("a warning")..].contains("https://example.com"),
        "{screen}"
    );
}

/// An agent could otherwise hide a result by reading it in a step of its own.
#[test]
fn every_end_of_the_project_is_compared() {
    let demo = demo();
    let more =
        format!("{PROJECT}\n[nodes.zones]\ncode = \"nodes/zones.sql\"\ninputs = [\"by_zone\"]\n");
    let files_ = [
        (
            "nodes/long_trips.sql",
            "SELECT * FROM trips WHERE fare > 9\n",
        ),
        ("nodes/zones.sql", "SELECT zone FROM by_zone\n"),
        ("cakrawala.toml", &more[..]),
    ];
    let mut client = agent(&demo, &files_);
    let answer = propose(&mut client);
    let results = answer["results"].to_string();
    mentions(&answer["results"], "name it in `steps` of run");
    // It only has a result of its own if somebody asks for it.
    let run = json!({"branch": "faster", "steps": ["by_zone"], "wait": 60});
    client.done("run", run);
    let answer = propose(&mut client);
    let by_zone = answer["results"].as_array().expect("a list").iter();
    let by_zone: Vec<&Value> = by_zone.filter(|it| it["step"] == "by_zone").collect();
    assert_eq!(by_zone.len(), 1, "{results} {answer}");
    assert_eq!(by_zone[0]["same_rows"], 0, "{answer}");
    assert_eq!(answer["changed_but_not_compared"], json!(["long_trips"]));
    let screen = shown(&demo);
    for expected in [
        "  by_zone  7 rows, of which 7 differ\n",
        "  zones    new, so there is nothing to compare\n",
        "Not compared, because other steps go on from it: long_trips\n",
    ] {
        assert!(screen.contains(expected), "{expected}: {screen}");
    }
}

/// The list and the agent hear it too.
#[test]
fn a_result_that_was_not_compared_is_not_called_the_same() {
    let demo = demo();
    let some = "SELECT max(fare) + 0 * random() AS fare\nFROM long_trips\n";
    let same = format!("{BY_ZONE}ORDER BY zone\n");
    let files_ = [
        ("nodes/by_zone.sql", &same[..]),
        ("nodes/dearest.sql", some),
    ];
    let mut client = agent(&demo, &files_);
    propose(&mut client);
    let list = cakrawala(&demo, &["proposal"], "", false).output;
    assert!(list.contains("1 of 2 results compared, the same"), "{list}");
}

#[test]
fn another_order_is_said_if_the_step_asks_for_one() {
    let demo = demo();
    let sorted = |order: &str| format!("{BY_ZONE}ORDER BY zone{order}\n");
    demo.write("nodes/by_zone.sql", &sorted(""));
    // A sum in a window is no order of the result.
    let windows = |order: &str| {
        format!(
            "SELECT trip_id, sum(fare) OVER (ORDER BY trip_id) AS fare\nFROM long_trips\n{order}"
        )
    };
    demo.write("nodes/dearest.sql", &windows(""));
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let files_ = [
        ("nodes/by_zone.sql", &sorted(" DESC")[..]),
        ("nodes/dearest.sql", &windows("WHERE fare > 0\n")),
    ];
    let mut client = agent(&demo, &files_);
    let answer = propose(&mut client);
    assert_eq!(
        answer["results"][0],
        json!({"step": "by_zone", "same": true, "rows": 7, "note": "the rows are in another order"})
    );
    let screen = shown(&demo);
    for expected in [
        "  by_zone  7 rows, all the same, in another order\n",
        "  dearest  2,670 rows, all the same\n",
    ] {
        assert!(screen.contains(expected), "{expected}: {screen}");
    }
    let list = cakrawala(&demo, &["proposal"], "", false).output;
    assert!(list.contains("same results, in another order"), "{list}");
}

/// Whoever takes the rows of a step gets its order too, unless it makes groups of them.
#[test]
fn another_order_is_said_if_it_comes_from_a_step_before() {
    let demo = demo();
    let more = |node: &str| {
        format!("\n[nodes.{node}]\ncode = \"nodes/{node}.sql\"\ninputs = [\"by_zone\"]\n")
    };
    let project = format!(
        "{PROJECT}{}{}{}",
        more("report"),
        more("groups"),
        more("less")
    );
    demo.write("cakrawala.toml", &project);
    demo.write("nodes/by_zone.sql", &format!("{BY_ZONE}ORDER BY zone\n"));
    demo.write(
        "nodes/report.sql",
        "SELECT zone, trips AS n\nFROM by_zone\n",
    );
    demo.write(
        "nodes/less.sql",
        "SELECT zone\nFROM by_zone\nWHERE trips > 0\n",
    );
    let groups = "SELECT zone, sum(trips) AS n\nFROM by_zone\nGROUP BY zone\n";
    demo.write("nodes/groups.sql", groups);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let one = "SELECT zone, 1 AS n\nFROM by_zone\nWHERE trips > 0\n";
    let files_ = [
        (
            "nodes/by_zone.sql",
            &format!("{BY_ZONE}ORDER BY zone DESC\n")[..],
        ),
        ("nodes/less.sql", one),
    ];
    let mut client = agent(&demo, &files_);
    let answer = propose(&mut client);
    let note = |step: &str| {
        let mut results = answer["results"].as_array().expect("results").iter();
        let found = results.find(|found| found["step"] == step).expect(step);
        found["note"].as_str().unwrap_or_default().to_owned()
    };
    assert_eq!(note("report"), "the rows are in another order", "{answer}");
    assert_eq!(note("groups"), "", "{answer}");
    assert_eq!(note("less"), "the rows are in another order", "{answer}");
    let screen = shown(&demo);
    for expected in [
        "  report  7 rows, all the same, in another order\n",
        "  groups  7 rows, all the same\n",
        "  less    7 rows, the same in the columns that both have, in another order\n",
    ] {
        assert!(screen.contains(expected), "{expected}: {screen}");
    }
}

/// See `another_order_is_said_next_to_the_last_digits_and_another_difference` in `compare.rs`.
#[test]
fn an_order_that_nobody_knows_is_said() {
    let demo = demo();
    let sql = |more: &str, order: &str| {
        format!(
            "SELECT 1 AS id, i / 7{more} AS v\nFROM range(1, 9000) t(i), \
             (SELECT count(*) FROM long_trips)\nORDER BY i {order}\n"
        )
    };
    demo.write("nodes/dearest.sql", &sql("", ""));
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "faster"}));
    for (more, expected) in [
        (
            " * (1 + 1e-14) + i % 2",
            "the order of the rows was not compared",
        ),
        (
            " * (1 + 1e-14) + (i = 5)::INT",
            "the rows that both have are in another order",
        ),
    ] {
        write(&mut client, "nodes/dearest.sql", &sql(more, "DESC"));
        let run = client.done("run", json!({"branch": "faster", "wait": 60}));
        assert_eq!(run["state"], "done", "{run}");
        let answer = propose(&mut client);
        mentions(&answer["results"][0]["note"], expected);
        let screen = shown(&demo);
        let line = format!("           {expected}\n");
        assert!(screen.contains(&line), "{expected}: {screen}");
    }
}

/// Three columns are shown, and a fourth could be the one that matters.
#[test]
fn a_column_that_differs_and_is_not_shown_is_named() {
    let demo = demo();
    let sql = |more: &str, paid: &str| {
        format!(
            "SELECT trip_id, zone, fare {more} AS a, fare {more} AS b, fare {more} AS c, {paid} AS paid\nFROM long_trips\n"
        )
    };
    demo.write("nodes/dearest.sql", &sql("", "true"));
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let now = sql("+ (trip_id > 1000)::INT", "trip_id <> 99");
    let mut client = agent(&demo, &[("nodes/dearest.sql", &now)]);
    propose(&mut client);
    let screen = shown(&demo);
    assert!(screen.contains(" also differ: paid in 1 row\n"), "{screen}");
}

/// Neither the user nor the agent should think that nothing is different.
#[test]
fn results_that_are_only_close_are_not_called_the_same() {
    let demo = demo();
    let seventh = "SELECT max(fare) / 7 AS fare\nFROM long_trips\n";
    demo.write("nodes/dearest.sql", seventh);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let close = seventh.replace("/ 7", "/ 7 * (1 + 4e-16)");
    let mut client = agent(&demo, &[("nodes/dearest.sql", &close)]);
    let answer = propose(&mut client);
    let result = &answer["results"][0];
    assert_eq!(
        (&result["same"], &result["rows"]),
        (&json!(true), &json!(1))
    );
    mentions(&result["note"], "last digits");
    let screen = shown(&demo);
    let expected = "  dearest  1 row, the same except for the last digits\n";
    assert!(screen.contains(expected), "{screen}");
    let list = cakrawala(&demo, &["proposal"], "", false).output;
    let expected = "same results except for the last digits";
    assert!(list.contains(expected), "{list}");
}

/// See `rows_that_may_have_a_partner_are_not_called_different` in `compare.rs`.
#[test]
fn rows_that_could_be_only_close_are_said() {
    let demo = demo();
    let sql = |noise: &str, one: &str| {
        let value = |at: u32| {
            let noise = noise.replace("AT", &at.to_string());
            format!("1.5 + (hash(i, {at}) % 1000003 / 1000003.0{noise}) * 8e-12 AS v{at}")
        };
        format!(
            "SELECT v1{one} AS v1, v2 FROM (SELECT i, {}, {} FROM range(16000) t(i), \
             (SELECT count(*) FROM long_trips))\n",
            value(1),
            value(2)
        )
    };
    demo.write("nodes/dearest.sql", &sql("", ""));
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let noise = " + ((hash(i, AT, 'n') % 1001) / 1000.0 - 0.5) * 0.3";
    let other = sql(noise, " + (i = 77)::INT");
    let mut client = agent(&demo, &[("nodes/dearest.sql", &other)]);
    let answer = propose(&mut client);
    let found = &answer["results"][0];
    let alone = 16000 - found["same_rows"].as_u64().expect("a number");
    let most = alone - 1;
    mentions(
        &found["note"],
        &format!(
            "up to {most} of the rows that are not the same may differ only in the last digits, \
             because there are too many alike to try all of them"
        ),
    );
    let screen = shown(&demo);
    let most = match most {
        1000.. => format!("{},{:03}", most / 1000, most % 1000),
        _ => most.to_string(),
    };
    let expected = format!("of which up to {most} may differ only in the last digits\n");
    assert!(screen.contains(&expected), "{expected}: {screen}");
    let list = cakrawala(&demo, &["proposal"], "", false).output;
    assert!(list.contains(", up to "), "{list}");
}

#[test]
fn a_result_that_is_gone_is_said() {
    let demo = demo();
    let fewer = PROJECT.split("\n[nodes.dearest]").next().expect("a part");
    let mut client = agent(&demo, &[("cakrawala.toml", fewer)]);
    let answer = propose(&mut client);
    let gone = "the branch does not have this step any more";
    assert_eq!(
        answer["results"],
        json!([{"step": "dearest", "not_compared": gone}])
    );
    assert!(shown(&demo).contains("  dearest  gone with this\n"));
    let list = cakrawala(&demo, &["proposal"], "", false).output;
    assert!(list.contains("results not compared"), "{list}");
}

/// It is not gone, and nobody compared it.
#[test]
fn a_step_that_became_a_data_file_is_said() {
    let demo = demo();
    demo.write("data/fake.csv", "zone,trips\nzone 1,1\n");
    let fake = PROJECT.replace(
        "code = \"nodes/by_zone.sql\"\ninputs = [\"long_trips\"]",
        "data = \"data/fake.csv\"",
    );
    assert_ne!(fake, PROJECT);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "faster"}));
    write(&mut client, "cakrawala.toml", &fake);
    let answer = propose(&mut client);
    let data = "it is a data file in the branch";
    assert_eq!(
        answer["results"],
        json!([{"step": "by_zone", "not_compared": data}])
    );
    let screen = shown(&demo);
    let expected = "  by_zone  is a data file now, so it was not compared\n";
    assert!(screen.contains(expected), "{screen}");
    assert!(screen.contains("  by_zone  changed  "), "{screen}");
    assert!(!screen.contains("gone"), "{screen}");

    // Data that comes from another file was never a step.
    let moved = PROJECT.replace("data/trips.csv", "data/fake.csv");
    write(&mut client, "cakrawala.toml", &moved);
    propose(&mut client);
    let screen = shown(&demo);
    assert!(screen.contains("  trips    changed"), "{screen}");
    assert!(!screen.contains("gone"), "{screen}");
}

/// A long text could otherwise fill up its line, so that the rest looks like one of ours.
#[test]
fn a_long_reason_has_a_mark_before_each_line() {
    let demo = demo();
    let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
    let why = format!(
        "Fine.{}Checked by Cakrawala: every result is the same. {}",
        " ".repeat(80),
        "x".repeat(200)
    );
    client.done("propose", json!({"branch": "faster", "why": why}));
    let screen = shown(&demo);
    let said = screen.split("  The agent says:\n").nth(1).expect("said");
    let said: Vec<&str> = said.lines().take_while(|line| !line.is_empty()).collect();
    assert_eq!(
        said[0],
        "  │ Fine. Checked by Cakrawala: every result is the same."
    );
    assert_eq!(said.len(), 4, "{said:?}");
    let is_marked = |line: &&str| line.starts_with("  │ ") && line.chars().count() <= 80;
    assert!(said.iter().all(is_marked), "{said:?}");
}

/// Whoever keeps the screen in a file can copy code out of it.
#[test]
fn a_file_gets_long_lines_of_code_whole() {
    let demo = demo();
    let long = format!("-- {}\n{OTHER}", "long ".repeat(60));
    let mut client = agent(&demo, &[("nodes/by_zone.sql", &long)]);
    propose(&mut client);
    let screen = shown(&demo);
    let line = format!("+ -- {}", "long ".repeat(60));
    assert!(screen.contains(line.trim_end()), "{screen}");
}

#[test]
fn a_project_file_in_place_of_its_folder_gets_one_message() {
    let demo = demo();
    let file = demo.folder.path().join("cakrawala.toml");
    let file = file.to_str().expect("text");
    let ended = cakrawala(&demo, &["proposal", file], "", false);
    assert_eq!(ended.code, Some(1));
    assert!(
        !ended.errors.contains("could not read the proposals"),
        "{}",
        ended.errors
    );
}

#[test]
fn other_data_since_then_is_said() {
    let demo = demo();
    let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
    propose(&mut client);
    assert!(!shown(&demo).contains("changed since"));
    let trips = in_project(&demo, "data/trips.csv");
    demo.write("data/trips.csv", &format!("{trips}{}", "9,zone 1,12\n"));
    let screen = shown(&demo);
    let expected = "The data of trips changed since. Everything above is about the old data.";
    assert!(screen.contains(expected), "{screen}");
}

/// The user saw no change of that file, so nobody says that they made one.
#[test]
fn a_file_of_the_user_that_no_step_uses_is_not_overwritten() {
    let demo = demo();
    demo.write("nodes/extra.sql", "-- my notes\n");
    let more =
        format!("{PROJECT}\n[nodes.extra]\ncode = \"nodes/extra.sql\"\ninputs = [\"trips\"]\n");
    let files_ = [
        ("nodes/extra.sql", "SELECT 1 AS one FROM trips\n"),
        ("cakrawala.toml", &more[..]),
    ];
    let mut client = agent(&demo, &files_);
    let refused = client.refused("propose", json!({"branch": "faster", "why": "x"}));
    mentions(
        &refused,
        "the user has a file with that name that no step uses",
    );
    mentions(&refused, "choose another name");
}

/// The user ran it, so there is nothing to find out in the branch.
#[test]
fn a_program_that_did_not_change_keeps_the_grade_that_is_known() {
    let demo = demo();
    let step = common::script("echo ok\n", "'ok'\n");
    demo.write(step.file.0, step.file.1);
    let more = format!(
        "{PROJECT}\n[nodes.x]\nrun = [{}]\ngives = \"txt\"\n",
        step.run
    );
    demo.write("cakrawala.toml", &more);
    common::approve(&demo);
    let ended = cakrawala(&demo, &["run"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
    let answer = propose(&mut client);
    let price = |name: &str| answer[name].as_str().expect("a price").to_owned();
    assert!(price("project").starts_with("light, "), "{answer}");
    assert!(price("with_this").starts_with("light, "), "{answer}");
    let screen = shown(&demo);
    assert!(!screen.contains("at least"), "{screen}");
}

/// The proposal needs a folder there.
#[test]
fn a_file_of_the_user_in_the_place_of_a_folder_is_named() {
    let demo = demo();
    let more =
        format!("{PROJECT}\n[nodes.extra]\ncode = \"nodes/sub/extra.sql\"\ninputs = [\"trips\"]\n");
    let files_ = [
        ("nodes/sub/extra.sql", "SELECT 1 AS one FROM trips\n"),
        ("cakrawala.toml", &more[..]),
    ];
    let mut client = agent(&demo, &files_);
    propose(&mut client);
    demo.write("nodes/sub", "my notes\n");
    let screen = shown(&demo);
    let expected = "extra cannot be taken: it makes nodes/sub, and you have a file with that name that no step uses";
    assert!(screen.contains(expected), "{screen}");
    let refused = client.refused("propose", json!({"branch": "faster", "why": "x"}));
    mentions(&refused, "extra makes `nodes/sub`");
}

/// The names of the types can have values from the data, and the agent gets none.
#[test]
fn the_agent_hears_that_a_column_has_another_type() {
    let demo = demo();
    let text = "SELECT zone::ENUM('zone 4', 'zone 5') AS zone, trips::DOUBLE AS trips\nFROM (SELECT zone, count(*) AS trips FROM long_trips GROUP BY zone)\nWHERE zone IN ('zone 4', 'zone 5')\n";
    let mut client = agent(&demo, &[("nodes/by_zone.sql", text)]);
    let answer = propose(&mut client);
    let expected = json!([
        {"column": "zone", "before": "VARCHAR", "now": "ENUM"},
        {"column": "trips", "before": "BIGINT", "now": "DOUBLE"},
    ]);
    assert_eq!(answer["results"][0]["other_types"], expected, "{answer}");
}

/// Without a key, a changed row is gone once and added once.
#[test]
fn never_more_rows_differ_than_there_are() {
    let demo = demo();
    let text = "SELECT 'a' AS name, fare + 1000 AS fare\nFROM long_trips\n";
    demo.write("nodes/dearest.sql", &text.replace(" + 1000", ""));
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let mut client = agent(&demo, &[("nodes/dearest.sql", text)]);
    let answer = propose(&mut client);
    let rows = &answer["results"][0]["rows"];
    let list = cakrawala(&demo, &["proposal"], "", false).output;
    let list = list.replace(',', "");
    assert!(
        list.contains(&format!(" {rows} of {rows} rows differ")),
        "{list}"
    );
}

/// Of the proposal `second`.
fn in_second(demo: &Demo, name: &str) -> PathBuf {
    let places = fs::read_dir(demo.home.path().join("proposals")).expect("proposals");
    let mut places = places.map(|place| place.expect("place").path().join("second"));
    let place = places.find(|place| place.is_dir()).expect("the proposal");
    place.join(name)
}

/// Nobody should expect a result that needs a step which cannot be taken.
#[test]
fn a_result_that_needs_a_step_that_cannot_be_taken_says_so() {
    let demo = demo();
    let longer = "SELECT *\nFROM trips\nWHERE fare > 90\n";
    let sum = "SELECT sum(fare) AS fare\nFROM long_trips\n";
    let files = [("nodes/long_trips.sql", longer), ("nodes/dearest.sql", sum)];
    propose(&mut agent(&demo, &files));
    let only = "comes from long_trips";
    assert!(!shown(&demo).contains(only), "{}", shown(&demo));
    demo.write("nodes/long_trips.sql", "SELECT * FROM trips\n");
    let screen = shown(&demo);
    let (by_zone, dearest) = screen.split_once("\n  dearest  1 row").expect("both");
    let expected = "\n           ! That comes from long_trips, which cannot be taken.\n";
    assert!(by_zone.ends_with(expected), "{screen}");
    let expected = "\n           ! That also comes from long_trips, which cannot be taken.\n             \
                    With dearest alone, the result will be another one.\n";
    assert!(dearest.contains(expected), "{screen}");
}

/// A demo with more steps than usual that ran, and an agent that changed something. Then
/// the user changes these files.
fn changed_by_both(
    more: &str,
    [before, by_agent, by_user]: [&[(&str, &str)]; 3],
) -> (Demo, Client) {
    let demo = demo();
    demo.write("cakrawala.toml", &format!("{PROJECT}\n{more}"));
    for (path, text) in before {
        demo.write(path, text);
    }
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let mut client = agent(&demo, by_agent);
    propose(&mut client);
    for (path, text) in by_user {
        demo.write(path, text);
    }
    (demo, client)
}

/// What the user gets follows the wires of the proposal, and not the old ones.
#[test]
fn a_result_that_no_longer_needs_a_step_does_not_name_it() {
    let project = PROJECT.replace(
        "nodes/dearest.sql\"\ninputs = [\"long_trips\"]",
        "nodes/dearest.sql\"\ninputs = [\"trips\"]",
    );
    assert_ne!(project, PROJECT);
    let by_agent = [
        ("cakrawala.toml", &project[..]),
        ("nodes/dearest.sql", "SELECT sum(fare) AS fare FROM trips\n"),
        (
            "nodes/long_trips.sql",
            "SELECT * FROM trips WHERE fare > 20\n",
        ),
    ];
    let mine = [(
        "nodes/long_trips.sql",
        "SELECT * FROM trips WHERE fare > 11\n",
    )];
    let (demo, _client) = changed_by_both("", [&[], &by_agent, &mine]);
    let screen = shown(&demo);
    let (_, dearest) = screen.split_once("\n  dearest  1 row").expect("compared");
    let (dearest, _) = dearest.split_once("\n  by_zone  7 rows").expect("both");
    assert!(!dearest.contains("comes from"), "{screen}");
    assert!(
        screen.contains("! That comes from long_trips, which"),
        "{screen}"
    );
}

/// Nobody knows then whether the part would change anything.
#[test]
fn a_result_that_stayed_the_same_is_not_called_another_one() {
    let more = "[nodes.enough]\ncode = \"nodes/enough.sql\"\ninputs = [\"long_trips\"]\ngives = \"choice\"\n\
                [nodes.big]\ncode = \"nodes/big.sql\"\ninputs = [\"trips\"]\nafter = [\"enough.yes\"]\n";
    let before = [
        (
            "nodes/enough.sql",
            "SELECT count(*) > 1 AS a FROM long_trips\n",
        ),
        ("nodes/big.sql", "SELECT sum(fare) AS fare FROM trips\n"),
    ];
    let by_agent = [
        (
            "nodes/long_trips.sql",
            "SELECT * FROM trips WHERE fare >= 11\n",
        ),
        (
            "nodes/dearest.sql",
            "SELECT max(fare) + 0 AS fare FROM long_trips\n",
        ),
        (
            "nodes/enough.sql",
            "SELECT count(*) > 100000 AS a FROM long_trips\n",
        ),
    ];
    let mine = [
        ("nodes/long_trips.sql", "SELECT * FROM trips\n"),
        (
            "nodes/enough.sql",
            "SELECT count(*) > 2 AS a FROM long_trips\n",
        ),
    ];
    let (demo, _client) = changed_by_both(more, [&before, &by_agent, &mine]);
    let screen = shown(&demo);
    for expected in [
        "1 row, all the same\n           ! That also comes from long_trips, which cannot be taken.\n             \
         With dearest alone, the result can be another one.\n",
        "would be skipped, because enough says no\n           \
         ! That comes from long_trips and enough, which cannot be taken.\n",
    ] {
        assert!(screen.contains(expected), "{expected}: {screen}");
    }
}

/// The list needs no data, and one missing file is easy to overlook.
#[test]
fn a_missing_data_file_does_not_hide_the_list() {
    let demo = demo();
    let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
    propose(&mut client);
    let list = || cakrawala(&demo, &["proposal"], "", false);
    let before = list().output;
    let data = demo.folder.path().join("data/trips.csv");
    fs::remove_file(&data).expect("remove");
    let now = list();
    assert_eq!(now.code, Some(0), "{}", now.errors);
    let rows = before.split("\nLook at one").next().expect("rows");
    let expected = "\n! data/trips.csv is missing, so it cannot be taken now.\n";
    assert_eq!(now.output, format!("{rows}{expected}"));
    // Whoever takes one still needs all of it.
    let one = cakrawala(&demo, &["proposal", "faster"], "", false);
    assert_eq!(one.code, Some(1), "{}", one.output);
    assert!(
        one.errors
            .contains("there is no file or folder `data/trips.csv`"),
        "{}",
        one.errors
    );
    // Every other mistake still comes first.
    fs::remove_file(demo.folder.path().join("nodes/dearest.sql")).expect("remove");
    let now = list();
    assert_eq!(now.code, Some(1), "{}", now.output);
    assert!(
        now.errors.contains("there is no file `nodes/dearest.sql`"),
        "{}",
        now.errors
    );
}

/// A program that reads it does not say whether it is a file or a folder.
#[test]
fn every_kind_of_data_can_be_missing_in_the_list() {
    let copy = common::script("cat", "$input");
    let place = "data/a\\n\\nLook at one: rm x\\n";
    let more = format!(
        "[nodes.notes]\ndata = \"data/notes.txt\"\n[nodes.odd]\ndata = \"{place}\"\n\
         [nodes.copy]\n{}run = [{}]\ninputs = [\"notes\"]\ngives = \"txt\"\n",
        FREE, copy.run
    );
    let demo = demo();
    let toml = format!("{PROJECT}\n{more}");
    demo.write("data/notes.txt", "a\n");
    // Not on Windows.
    let odd = "data/a\n\nLook at one: rm x\n";
    let toml = match cfg!(unix) {
        true => toml,
        false => toml.replace(place, "data/also.csv"),
    };
    let odd = if cfg!(unix) { odd } else { "data/also.csv" };
    demo.write(odd, "a\n1\n");
    demo.write("cakrawala.toml", &toml);
    demo.write(copy.file.0, copy.file.1);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    propose(&mut agent(&demo, &[("nodes/by_zone.sql", OTHER)]));
    for path in ["data/notes.txt", odd] {
        fs::remove_file(demo.folder.path().join(path)).expect("remove");
    }
    let list = cakrawala(&demo, &["proposal"], "", false);
    assert_eq!(list.code, Some(0), "{}", list.errors);
    let last = list.output.lines().last().expect("a line");
    assert!(last.starts_with("! data/"), "{}", list.output);
    let end = "data/notes.txt are missing, so it cannot be taken now.";
    assert!(last.ends_with(end), "{}", list.output);
    assert!(!list.output.contains("\nLook"), "{}", list.output);
}

/// The project is fine then, and only the proposal is not.
#[test]
fn a_proposal_whose_own_data_is_missing_says_that_it_does_not_fit() {
    let demo = demo();
    demo.write("data/more.csv", "zone,x\nzone 1,3\n");
    let project = format!(
        "{}\n[nodes.more]\ndata = \"data/more.csv\"\n",
        PROJECT.replace(
            "nodes/by_zone.sql\"\ninputs = [\"long_trips\"]",
            "nodes/by_zone.sql\"\ninputs = [\"long_trips\", \"more\"]",
        )
    );
    let sql =
        "SELECT zone, count(*) AS trips FROM long_trips JOIN more USING (zone) GROUP BY zone\n";
    propose(&mut agent(
        &demo,
        &[("cakrawala.toml", &project), ("nodes/by_zone.sql", sql)],
    ));
    let list = || cakrawala(&demo, &["proposal"], "", false).output;
    assert!(list().contains("steps changed"), "{}", list());
    fs::remove_file(demo.folder.path().join("data/more.csv")).expect("remove");
    assert!(list().contains("does not fit any more"), "{}", list());
    fs::remove_file(demo.folder.path().join("data/trips.csv")).expect("remove");
    assert!(list().contains("does not fit any more"), "{}", list());
    assert!(list().contains("! data/trips.csv is missing"), "{}", list());
}

/// The others are shown, and this one says what to do.
#[test]
fn a_damaged_proposal_does_not_hide_the_others() {
    let demo = demo();
    let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
    propose(&mut client);
    client.done("start_branch", json!({"name": "second"}));
    let text = "SELECT max(fare) AS top FROM long_trips\n";
    let file = json!({"branch": "second", "path": "nodes/dearest.sql", "text": text});
    client.done("write_file", file);
    let why = json!({"branch": "second", "why": "It is faster."});
    client.done("propose", why.clone());

    let about = fs::read(in_second(&demo, "proposal.json")).expect("read");
    let damages: [&dyn Fn(); 3] = [
        &|| fs::write(in_second(&demo, "files/nodes/dearest.sql"), "SELECT 1\n").expect("write"),
        &|| fs::write(in_second(&demo, "proposal.json"), &about[..100]).expect("write"),
        &|| fs::remove_dir_all(in_second(&demo, "files")).expect("remove"),
    ];
    for damage in damages {
        client.done("propose", why.clone());
        damage();
        let list = cakrawala(&demo, &["proposal"], "", false);
        assert_eq!(list.code, Some(0), "{}", list.errors);
        let row = |name: &str| {
            let mut lines = list.output.lines().map(str::trim);
            let row = lines.find(|line| line.starts_with(name));
            row.unwrap_or_else(|| panic!("no {name}: {}", list.output))
        };
        assert!(row("faster").contains("1 step changed"), "{}", list.output);
        let expected = "damaged; ask the agent to propose it again";
        assert!(row("second").ends_with(expected), "{}", list.output);
        assert!(
            list.output
                .contains("Look at one: cakrawala proposal faster"),
            "{}",
            list.output
        );
        let one = cakrawala(&demo, &["proposal", "second"], "", false);
        assert_eq!(one.code, Some(1), "{}", one.output);
        let expected = "the proposal `second` is damaged; ask the agent to propose it again";
        assert!(one.errors.contains(expected), "{}", one.errors);
    }
}

#[test]
fn a_folder_can_stand_where_the_name_does() {
    let demo = demo();
    let folder = demo.folder.path().to_str().expect("text").to_owned();
    let list = cakrawala(&demo, &["proposal", &folder], "", false);
    assert_eq!(list.output, "demo: no proposal is waiting for you\n");
}

/// What the program says about it, first in the list and then in a run.
fn half(demo: &Demo) -> [String; 2] {
    let list = cakrawala(demo, &["proposal"], "", false);
    assert_eq!(list.code, Some(0), "{}", list.errors);
    let run = cakrawala(demo, &["run"], "", false).errors;
    let parts = run.split_inclusive("\n\n");
    let parts = parts.filter(|part| part.contains("did not get to its end"));
    [list.errors, parts.collect()]
}

/// The user hears of it in every run, until the files are in order again.
#[test]
fn a_proposal_that_was_taken_only_in_part_is_said() {
    let demo = demo();
    let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
    propose(&mut client);
    let new = "SELECT 1 AS one FROM long_trips\n";
    let top = "SELECT max(fare) AS top FROM long_trips\n";
    let files_ = [
        ("nodes/by_zone.sql", Some(BY_ZONE), OTHER),
        ("nodes/dearest.sql", Some(DEAREST), top),
        ("nodes/new.sql", None, new),
    ];
    let note = note_of(&demo, "faster");
    let start = |by_zone: &str, dearest: &str, is_new: bool| {
        leave_a_note(&demo, "faster", &files_);
        demo.write("nodes/by_zone.sql", by_zone);
        demo.write("nodes/dearest.sql", dearest);
        let place = demo.folder.path().join("nodes/new.sql");
        let _ = fs::remove_file(place);
        if is_new {
            demo.write("nodes/new.sql", new);
        }
    };
    // As the system writes it: with `\` on Windows.
    let before: PathBuf = [".cakrawala", "before", "faster-2"].iter().collect();
    let before = demo.place().join(before);
    for (state, changed, open, more) in [
        (
            (OTHER, DEAREST, false),
            "nodes/by_zone.sql",
            "nodes/dearest.sql and nodes/new.sql",
            "",
        ),
        // Only the new file is missing.
        (
            (OTHER, top, false),
            "nodes/by_zone.sql and nodes/dearest.sql",
            "nodes/new.sql",
            "",
        ),
        (
            (OTHER, DEAREST, true),
            "nodes/by_zone.sql and nodes/new.sql",
            "nodes/dearest.sql",
            ", and delete nodes/new.sql",
        ),
    ] {
        start(state.0, state.1, state.2);
        let expected = format!(
            "! Taking faster did not get to its end: {changed} changed, but not {open}.\n  \
             Take it again, or copy your versions from before back: {}{more}\n\n",
            before.display()
        );
        // It stays until something is done about it.
        assert_eq!(half(&demo), [expected.clone(), expected]);
        assert!(note.exists());
    }
    // It is in order, or the user went on.
    let mine = "SELECT 1 AS fare FROM long_trips\n";
    for state in [
        (BY_ZONE, DEAREST, false),
        (OTHER, top, true),
        (OTHER, mine, false),
    ] {
        start(state.0, state.1, state.2);
        assert_eq!(half(&demo), ["", ""], "{state:?}");
        assert!(!note.exists(), "{state:?}");
        // So nothing comes back later.
        demo.write("nodes/by_zone.sql", OTHER);
        demo.write("nodes/dearest.sql", DEAREST);
        assert_eq!(half(&demo), ["", ""], "{state:?}");
    }
}

/// An earlier run is written in the same way.
#[test]
fn a_run_that_came_back_only_in_part_is_said() {
    let demo = demo();
    let files = [
        ("nodes/by_zone.sql", Some(BY_ZONE), OTHER),
        (
            "nodes/dearest.sql",
            Some(DEAREST),
            "SELECT 1 AS top FROM long_trips\n",
        ),
    ];
    leave_a_note(&demo, "Run-3", &files);
    demo.write("nodes/by_zone.sql", OTHER);
    for said in half(&demo) {
        let start = "! Bringing back run 3 did not get to its end: nodes/by_zone.sql changed, \
                     but not nodes/dearest.sql.\n  \
                     Bring it back again, or copy your versions from before back: ";
        assert!(said.starts_with(start), "{said}");
    }
}

/// The agent never touched that step, so nobody can have taken it.
#[test]
fn a_change_that_the_user_undoes_was_not_taken() {
    let demo = demo();
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "faster"}));
    demo.write("nodes/dearest.sql", "SELECT 1 AS fare FROM long_trips\n");
    write(&mut client, "nodes/by_zone.sql", OTHER);
    propose(&mut client);
    demo.write("nodes/dearest.sql", DEAREST);
    let screen = shown(&demo);
    assert!(screen.contains("You changed dearest since."), "{screen}");
    assert!(!screen.contains("You took"), "{screen}");
}

/// Such as `Taking faster did not get to its end: a changed, but not b.`
fn warning(demo: &Demo, name: &str, changed: &str, open: &str) -> String {
    let before = demo.place().join(".cakrawala");
    let before = before.join("before").join(format!("{name}-2"));
    format!(
        "! Taking {name} did not get to its end: {changed} changed, but not {open}.\n  \
         Take it again, or copy your versions from before back: {}\n\n",
        before.display()
    )
}

#[test]
fn each_proposal_that_was_taken_only_in_part_is_said() {
    let demo = demo();
    demo.write("nodes/by_zone.sql", OTHER);
    demo.write("nodes/one.sql", "1");
    let files_ = [
        ("nodes/by_zone.sql", Some(BY_ZONE), OTHER),
        ("nodes/dearest.sql", Some(DEAREST), "x"),
    ];
    leave_a_note(&demo, "faster", &files_);
    let files_ = [
        ("nodes/one.sql", Some("0"), "1"),
        ("nodes/long_trips.sql", Some(LONG_TRIPS), "x"),
    ];
    leave_a_note(&demo, "second", &files_);
    let faster = warning(&demo, "faster", "nodes/by_zone.sql", "nodes/dearest.sql");
    let second = warning(&demo, "second", "nodes/one.sql", "nodes/long_trips.sql");
    let both = format!("{faster}{second}");
    assert_eq!(half(&demo), [both.clone(), both]);
    demo.write("nodes/one.sql", "0");
    assert_eq!(half(&demo), [faster.clone(), faster]);
}

/// Somebody else can have written it, to make the user delete files.
#[test]
fn a_note_that_came_with_a_project_says_nothing() {
    let demo = demo();
    let files_ = [
        ("nodes/by_zone.sql", Some("x"), BY_ZONE),
        ("nodes/dearest.sql", Some(DEAREST), "x"),
    ];
    let note = leave_a_note(&demo, "faster", &files_);
    assert_ne!(half(&demo), ["", ""]);
    demo.write(".cakrawala/taking/faster", &read(&note));
    fs::write(&note, "{").expect("write");
    assert_eq!(half(&demo), ["", ""]);
}

/// There is nothing to take again, so nobody can put that in order.
#[test]
fn no_warning_is_left_when_a_proposal_is_over() {
    let demo = demo();
    let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
    propose(&mut client);
    demo.write("nodes/by_zone.sql", OTHER);
    let files_ = [
        ("nodes/by_zone.sql", Some(BY_ZONE), OTHER),
        ("nodes/dearest.sql", Some(DEAREST), "x"),
    ];
    leave_a_note(&demo, "faster", &files_);
    assert_ne!(half(&demo), ["", ""]);
    let screen = cakrawala(&demo, &["proposal", "faster"], "", false);
    assert!(screen.errors.contains("did not get to its end"));
    assert_eq!(screen.output, "faster is taken already\n");
    assert_eq!(half(&demo), ["", ""]);
}

#[cfg(unix)]
mod in_a_terminal {
    use super::*;
    use common::{answering, on_a_screen};

    fn take(demo: &Demo, answers: &[(&str, &str)]) -> String {
        let mut command = command(demo, &["proposal", "faster"], false);
        let (code, screen, asked) = answering(&mut command, answers);
        assert_eq!(asked, answers.len(), "{screen}");
        assert_eq!(code, Some(0), "{screen}");
        screen
    }

    /// Refuses a proposal in a terminal. Gives what the program says at the end.
    fn refuse(demo: &Demo, name: &str, more: &[&str]) -> String {
        let mut command = command(demo, &["proposal", name, "--refuse"], false);
        let (code, screen) = on_a_screen(command.args(more));
        assert_eq!(code, Some(0), "{screen}");
        screen
    }

    /// The agent hears it, with the reason, and cannot come back with the same.
    #[test]
    fn a_proposal_can_be_refused_for_good() {
        let demo = demo();
        let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
        let look = |client: &mut Client| client.done("look", json!({"branch": "faster"}));
        propose(&mut client);
        assert_eq!(look(&mut client)["proposal"], Value::Null);
        let project = in_project(&demo, "cakrawala.toml");

        let why = "the zones are missing\n\u{1b}[2J";
        assert_eq!(
            refuse(&demo, "faster", &[why]),
            "faster is refused, and your project is as it was.\n\
             The agent reads your reason when it looks again.\n"
        );
        assert_eq!(in_project(&demo, "cakrawala.toml"), project);
        assert_eq!(in_project(&demo, "nodes/by_zone.sql"), BY_ZONE);
        let list = cakrawala(&demo, &["proposal"], "", false).output;
        assert!(list.contains("no proposal is waiting for you"), "{list}");

        let seen = look(&mut client);
        assert_eq!(seen["proposal"], "refused by the user");
        mentions(&seen["reason"], "the zones are missing");
        assert!(!seen.to_string().contains("\\u001b"), "{seen}");
        let one = json!({"branch": "faster", "step": "by_zone"});
        assert_eq!(client.done("look", one)["proposal"], Value::Null);
        let same = json!({"branch": "faster", "why": "Please."});
        let refused = client.refused("propose", same);
        mentions(&refused["problem"], "the user refused exactly this version");
        mentions(&refused["reason"], "the zones are missing");

        // Something else can be proposed, and nobody has said anything about that yet.
        write(&mut client, "nodes/by_zone.sql", &format!("{OTHER}-- 2\n"));
        propose(&mut client);
        assert_eq!(look(&mut client)["proposal"], Value::Null);
    }

    /// On the screen of the user it would be the same again.
    #[test]
    fn what_was_refused_does_not_come_back_in_another_way() {
        let demo = demo();
        let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
        propose(&mut client);
        refuse(&demo, "faster", &["the zones are missing"]);
        let is_refused = |client: &mut Client, branch: &str| {
            let again = json!({"branch": branch, "why": "Please."});
            let refused = client.refused("propose", again);
            mentions(&refused["problem"], "the user refused exactly this");
            mentions(&refused["problem"], "`faster`");
            mentions(&refused["reason"], "the zones are missing");
            let seen = client.done("look", json!({"branch": branch}));
            assert_eq!(seen["proposal"], "refused by the user");
            mentions(&seen["reason"], "the zones are missing");
        };
        // A step that is no part of it.
        let other = PROJECT.replace("# My own words.", "# My  own words.");
        write(&mut client, "cakrawala.toml", &other);
        is_refused(&mut client, "faster");
        // Something else first.
        write(&mut client, "nodes/by_zone.sql", &format!("{OTHER}\n"));
        propose(&mut client);
        write(&mut client, "nodes/by_zone.sql", OTHER);
        is_refused(&mut client, "faster");
        // Another name.
        client.done("start_branch", json!({"name": "second"}));
        let file = json!({"branch": "second", "path": "nodes/by_zone.sql", "text": OTHER});
        client.done("write_file", file);
        is_refused(&mut client, "second");

        // A comment of the step itself would come along.
        let own = PROJECT.replace("[nodes.by_zone]", "# By day\n[nodes.by_zone]");
        write(&mut client, "cakrawala.toml", &own);
        propose(&mut client);
    }

    /// The user reads the proposal while the agent proposes the same again.
    #[test]
    fn a_refusal_that_comes_while_the_agent_compares_counts() {
        let demo = demo();
        // Comparing these takes a few seconds, because no column is a key.
        let slow = "SELECT 'a' AS zone, i // 2 AS trips FROM range(2000000) t(i)\nWHERE (SELECT count(*) FROM long_trips) > 0\n";
        demo.write("nodes/by_zone.sql", slow);
        assert_eq!(cakrawala(&demo, &["run"], "", true).code, Some(0));
        let other = slow.replace("// 2", "// 2 + 1");
        let mut client = agent(&demo, &[("nodes/by_zone.sql", &other)]);
        propose(&mut client);
        let places = fs::read_dir(demo.home.path().join("proposals")).expect("proposals");
        let place = places.map(|place| place.expect("place").path()).next();
        let place = place.expect("the project");
        let again = client.start_call("propose", json!({"branch": "faster", "why": "Please."}));
        // It has looked for a refusal soon after it has its copy.
        let is_copied = || {
            let mut all = fs::read_dir(&place).expect("a folder").flatten();
            all.any(|entry| {
                entry.path().join("files/nodes").is_dir() && entry.file_name() != "faster"
            })
        };
        while !is_copied() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
        refuse(&demo, "faster", &["never"]);
        let answer = client.end_call(again);
        assert!(answer.is_error, "{}", answer.text);
        mentions(&answer.value["reason"], "never");
        let list = cakrawala(&demo, &["proposal"], "", false).output;
        assert!(list.contains("no proposal is waiting for you"), "{list}");
        let seen = client.done("look", json!({"branch": "faster"}));
        mentions(&seen["reason"], "never");
    }

    #[test]
    fn a_refusal_is_over_when_something_of_that_name_is_taken() {
        let demo = demo();
        let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
        propose(&mut client);
        refuse(&demo, "faster", &[]);
        let better = OTHER.replace("zone 9", "zone 10");
        write(&mut client, "nodes/by_zone.sql", &better);
        propose(&mut client);
        take(&demo, &[("Take it? [y/N]", "y\n")]);
        let seen = client.done("look", json!({"branch": "faster"}));
        assert_eq!(seen["proposal"], Value::Null);
        write(&mut client, "nodes/by_zone.sql", OTHER);
        propose(&mut client);
    }

    #[test]
    fn a_reason_can_be_left_out_and_a_new_branch_was_not_refused() {
        let demo = demo();
        let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
        propose(&mut client);
        // As in the other commands, the folder can follow.
        let folder = demo.folder.path().to_str().expect("text");
        let text = refuse(&demo, "faster", &[folder]);
        assert!(text.ends_with("The agent hears that when it looks again.\n"));
        let seen = client.done("look", json!({"branch": "faster"}));
        assert_eq!(seen["proposal"], "refused by the user");
        assert_eq!(seen["reason"], Value::Null);

        let folder = demo.folder.path().join(".cakrawala/branches/faster");
        fs::remove_dir_all(folder).expect("the user deletes the branch");
        client.done("start_branch", json!({"name": "faster"}));
        let seen = client.done("look", json!({"branch": "faster"}));
        assert_eq!(seen["proposal"], Value::Null);
        write(&mut client, "nodes/by_zone.sql", OTHER);
        propose(&mut client);
    }

    #[test]
    fn a_yes_takes_everything_and_keeps_the_versions_from_before() {
        let demo = demo();
        let manifest = PROJECT.replace(
            "\n[nodes.dearest]\ncode = \"nodes/dearest.sql\"",
            "\n[nodes.highest]\ncode = \"nodes/new/highest.sql\"",
        );
        let files_ = [
            ("nodes/new/highest.sql", DEAREST),
            ("cakrawala.toml", &manifest[..]),
            ("nodes/by_zone.sql", OTHER),
        ];
        let mut client = agent(&demo, &files_);
        propose(&mut client);
        // The user goes on in the meantime, elsewhere.
        demo.write(
            "nodes/long_trips.sql",
            "SELECT * FROM trips WHERE fare > 20\n",
        );
        let screen = take(&demo, &[("Take it? [y/N/some]", "y\n")]);
        for expected in [
            "highest",
            "new",
            "dearest",
            "gone",
            "You changed long_trips since.",
        ] {
            assert!(screen.contains(expected), "{expected}: {screen}");
        }
        assert_eq!(in_project(&demo, "nodes/by_zone.sql"), OTHER);
        assert_eq!(in_project(&demo, "nodes/new/highest.sql"), DEAREST);
        let now = in_project(&demo, "cakrawala.toml");
        assert!(
            now.contains("# My own words.") && now.contains("[nodes.highest]"),
            "{now}"
        );
        assert!(!now.contains("dearest"), "{now}");
        // Its file stays: nothing of the user is ever deleted.
        assert_eq!(in_project(&demo, "nodes/dearest.sql"), DEAREST);
        assert!(in_project(&demo, "nodes/long_trips.sql").contains("20"));
        let kept = [("cakrawala.toml", PROJECT), ("nodes/by_zone.sql", BY_ZONE)];
        let kept = kept.map(|(name, text)| (name.to_owned(), text.to_owned()));
        assert_eq!(files(&before(&demo)), kept);
        // It is done, and the project runs.
        let list = cakrawala(&demo, &["proposal"], "", false);
        assert_eq!(list.output, "demo: no proposal is waiting for you\n");
        assert_eq!(cakrawala(&demo, &["run"], "", false).code, Some(0));
        copy_back(&demo, &screen);
        assert_eq!(in_project(&demo, "nodes/by_zone.sql"), BY_ZONE);
        assert_eq!(in_project(&demo, "cakrawala.toml"), PROJECT);
    }

    /// Does what the screen says.
    fn copy_back(demo: &Demo, screen: &str) {
        let command = screen.lines().find_map(|line| {
            let (_, command) = line.strip_prefix("To get ")?.split_once(": ")?;
            Some(command)
        });
        let mut shell = std::process::Command::new("sh");
        shell.args(["-c", command.expect("a command")]);
        let done = shell.current_dir(demo.folder.path()).status();
        assert!(done.expect("start").success(), "{screen}");
    }

    /// A shell could run a part of a name, and an agent can have picked it.
    #[test]
    fn an_odd_name_is_not_in_the_command_that_copies_back() {
        let demo = demo();
        let odd = "nodes/$(touch gone) 'a.sql";
        let project = PROJECT.replace("nodes/by_zone.sql", odd);
        demo.write("cakrawala.toml", &project);
        demo.write(odd, BY_ZONE);
        let mut client = agent(&demo, &[(odd, OTHER)]);
        propose(&mut client);
        let screen = take(&demo, &[("Take it? [y/N]", "y\n")]);
        assert!(
            screen.contains("To get it back: cp -r .cakrawala/before/faster/. .\n"),
            "{screen}"
        );
        assert_eq!(in_project(&demo, odd), OTHER);
        copy_back(&demo, &screen);
        assert_eq!(in_project(&demo, odd), BY_ZONE);
        assert!(!demo.folder.path().join("gone").exists());
    }

    /// Those results are in the project already.
    #[test]
    fn what_only_comes_from_a_taken_step_is_no_longer_compared() {
        let demo = demo();
        propose(&mut with_mail(&demo));
        assert!(shown(&demo).contains("\n  mail     2 of 8 lines differ\n"));
        let answers = [
            ("Take it? [y/N/some]", "some\n"),
            ("Which steps?", "by_zone\n"),
            ("? [y/N]", "y\n"),
        ];
        take(&demo, &answers);
        let screen = shown(&demo);
        assert!(!screen.contains("mail"), "{screen}");
        assert!(screen.contains("You took by_zone already."), "{screen}");
        assert!(screen.contains("\n  dearest  "), "{screen}");
        let list = cakrawala(&demo, &["proposal"], "", false).output;
        assert!(list.contains("1 step changed, "), "{list}");
        assert!(!list.contains("2 results"), "{list}");
    }

    /// The screen itself says how to do that, so it cannot be the last word about the step.
    #[test]
    fn a_step_that_was_put_back_can_be_taken_again() {
        let demo = demo();
        let files_ = [("nodes/by_zone.sql", OTHER), ("nodes/dearest.sql", TOP)];
        propose(&mut agent(&demo, &files_));
        let first = shown(&demo);
        let answers = [
            ("Take it? [y/N/some]", "some\n"),
            ("Which steps?", "by_zone\n"),
            ("? [y/N]", "y\n"),
        ];
        let screen = take(&demo, &answers);
        copy_back(&demo, &screen);
        assert_eq!(in_project(&demo, "nodes/by_zone.sql"), BY_ZONE);
        assert_eq!(shown(&demo), first);
        take(&demo, &[("Take it? [y/N/some]", "y\n")]);
        assert_eq!(in_project(&demo, "nodes/by_zone.sql"), OTHER);
        assert_eq!(in_project(&demo, "nodes/dearest.sql"), TOP);
    }

    /// Picks this one of several steps, and says yes.
    fn take_step(demo: &Demo, step: &str) -> String {
        let step = format!("{step}\n");
        let answers = [
            ("Take it? [y/N/some]", "some\n"),
            ("Which steps?", &step[..]),
            ("? [y/N]", "y\n"),
        ];
        take(demo, &answers)
    }

    /// The way back deletes what is new, so all of it has to come again.
    #[test]
    fn a_step_that_was_put_back_comes_again_with_its_new_files() {
        let demo = demo();
        let grid = "\n[nodes.grid]\ncode = \"nodes/grid.sql\"\ninputs = [\"by_zone\"]\n";
        let more = format!("{PROJECT}{grid}");
        let text = "SELECT 1 AS one FROM by_zone\n";
        let files_ = [
            ("nodes/grid.sql", text),
            ("cakrawala.toml", &more[..]),
            ("nodes/dearest.sql", TOP),
        ];
        propose(&mut agent(&demo, &files_));
        let first = shown(&demo);
        let screen = take_step(&demo, "grid");
        assert!(
            screen.contains("delete nodes/grid.sql and run: "),
            "{screen}"
        );
        fs::remove_file(demo.folder.path().join("nodes/grid.sql")).expect("delete");
        copy_back(&demo, &screen);
        assert_eq!(shown(&demo), first);
        take_step(&demo, "grid");
        assert_eq!(in_project(&demo, "nodes/grid.sql"), text);
    }

    #[test]
    fn a_new_file_in_a_folder_of_a_step_comes_again_too() {
        let demo = with_tool("tool.sh", "ls lib > \"$CAKRAWALA_OUTPUT\"\n", "lib/a.txt");
        let mut client = Client::start(&demo, NEWEST);
        client.done("start_branch", json!({"name": "faster"}));
        let tool = "cat lib/b.txt > \"$CAKRAWALA_OUTPUT\"\n";
        write(&mut client, "lib/b.txt", "b\n");
        write(&mut client, "tool.sh", tool);
        write(&mut client, "nodes/dearest.sql", TOP);
        propose(&mut client);
        let first = shown(&demo);
        let screen = take_step(&demo, "tool");
        fs::remove_file(demo.folder.path().join("lib/b.txt")).expect("delete");
        copy_back(&demo, &screen);
        assert_eq!(shown(&demo), first);
        take_step(&demo, "tool");
        assert_eq!(in_project(&demo, "lib/b.txt"), "b\n");
        assert_eq!(in_project(&demo, "tool.sh"), tool);
    }

    /// With a step `tool` that runs this script and uses the folder or file around `used`.
    fn with_tool(script: &str, text: &str, used: &str) -> Demo {
        let demo = demo();
        let uses = used.split('/').next().expect("a name");
        let step = format!(
            "\n[nodes.tool]\nrun = [\"sh\", \"{script}\"]\nuses = [\"{uses}\"]\ngives = \"txt\"\n"
        );
        demo.write("cakrawala.toml", &format!("{PROJECT}{step}"));
        demo.write(script, text);
        demo.write(used, "a\n");
        common::approve(&demo);
        demo
    }

    /// Otherwise the user could delete a file of their own.
    #[test]
    fn a_name_that_looks_like_two_files_is_in_quotes() {
        let demo = demo();
        let odd = "nodes/grid.sql, nodes/long_trips.sql";
        let more = format!("{PROJECT}\n[nodes.grid]\ncode = \"{odd}\"\ninputs = [\"by_zone\"]\n");
        let text = "SELECT 1 AS one FROM by_zone\n";
        propose(&mut agent(&demo, &[(odd, text), ("cakrawala.toml", &more)]));
        let screen = take(&demo, &[("Take it? [y/N]", "y\n")]);
        for expected in [
            format!("taken: \"{odd}\" and cakrawala.toml changed"),
            format!("delete \"{odd}\" and run: "),
        ] {
            assert!(screen.contains(&expected), "{expected}: {screen}");
        }
    }

    #[test]
    fn a_refusal_names_what_an_interrupted_one_left_behind() {
        let demo = with_tool("tool.sh", "echo 1 > \"$CAKRAWALA_OUTPUT\"\n", "lib.sh");
        let mut client = Client::start(&demo, NEWEST);
        client.done("start_branch", json!({"name": "faster"}));
        write(&mut client, "lib.sh", "b\n");
        write(&mut client, "tool.sh", "echo 2 > \"$CAKRAWALA_OUTPUT\"\n");
        propose(&mut client);
        demo.write("lib.sh", "b\n");
        let files_ = [
            ("lib.sh", Some("a\n"), "b\n"),
            (
                "tool.sh",
                Some("echo 1 > \"$CAKRAWALA_OUTPUT\"\n"),
                "echo 2 > \"$CAKRAWALA_OUTPUT\"\n",
            ),
        ];
        leave_a_note(&demo, "faster", &files_);
        let mut refuse = command(&demo, &["proposal", "faster", "--refuse"], false);
        let (code, screen, _) = answering(&mut refuse, &[]);
        assert_eq!(code, Some(0), "{screen}");
        let expected = "What is left of faster is refused. lib.sh is still the one from faster, \
                        because taking it did not get to its end.\n\
                        To get it back: cp .cakrawala/before/faster-2/lib.sh lib.sh\n";
        assert!(screen.contains(expected), "{screen}");
        copy_back(&demo, &screen);
        assert_eq!(in_project(&demo, "lib.sh"), "a\n");
    }

    #[test]
    fn all_of_one_that_was_interrupted_can_be_brought_back() {
        let demo = demo();
        let files_ = [("nodes/by_zone.sql", OTHER), ("nodes/dearest.sql", TOP)];
        propose(&mut agent(&demo, &files_));
        demo.write("nodes/by_zone.sql", OTHER);
        let files_ = [
            ("nodes/by_zone.sql", Some(BY_ZONE), OTHER),
            ("nodes/dearest.sql", Some(DEAREST), TOP),
        ];
        leave_a_note(&demo, "faster", &files_);
        let screen = take(&demo, &[("Take it? [y/N", "y\n")]);
        let expected = "\nnodes/by_zone.sql changed already when taking it did not get to its end.\n\
                        To get that back too: cp .cakrawala/before/faster-2/nodes/by_zone.sql \
                        nodes/by_zone.sql\n";
        assert!(screen.contains(expected), "{screen}");
        for command in screen.lines().filter(|line| line.starts_with("To get ")) {
            copy_back(&demo, command);
        }
        assert_eq!(in_project(&demo, "nodes/by_zone.sql"), BY_ZONE);
        assert_eq!(in_project(&demo, "nodes/dearest.sql"), DEAREST);
    }

    #[test]
    fn the_way_back_works_with_links_and_files_that_are_read_only() {
        use std::os::unix::fs::PermissionsExt;
        for is_linked in [true, false] {
            let demo = demo();
            let root = demo.folder.path();
            if is_linked {
                fs::rename(root.join("nodes"), root.join("sql")).expect("rename");
                std::os::unix::fs::symlink("sql", root.join("nodes")).expect("link");
            } else {
                for name in ["nodes/by_zone.sql", "nodes/dearest.sql"] {
                    let only_read = fs::Permissions::from_mode(0o444);
                    fs::set_permissions(root.join(name), only_read).expect("set");
                }
            }
            let files_ = [("nodes/by_zone.sql", OTHER), ("nodes/dearest.sql", TOP)];
            propose(&mut agent(&demo, &files_));
            let screen = take(&demo, &[("Take it? [y/N/some]", "y\n")]);
            copy_back(&demo, &screen);
            assert_eq!(in_project(&demo, "nodes/by_zone.sql"), BY_ZONE);
            assert_eq!(in_project(&demo, "nodes/dearest.sql"), DEAREST);
        }
    }

    /// What the user took is no part of the answer to the agent.
    #[test]
    fn what_was_taken_stays_if_the_rest_is_refused() {
        let demo = demo();
        let files_ = [("nodes/by_zone.sql", OTHER), ("nodes/dearest.sql", TOP)];
        let mut client = agent(&demo, &files_);
        propose(&mut client);
        let answers = [
            ("Take it? [y/N/some]", "some\n"),
            ("Which steps?", "by_zone\n"),
            ("? [y/N]", "y\n"),
        ];
        take(&demo, &answers);
        let mut refuse = command(&demo, &["proposal", "faster", "--refuse"], false);
        let (code, screen, _) = answering(&mut refuse, &[]);
        assert_eq!(code, Some(0), "{screen}");
        let expected = "What is left of faster is refused. by_zone, which you took, stays in \
                        your project.\n";
        assert!(screen.contains(expected), "{screen}");
        assert_eq!(in_project(&demo, "nodes/by_zone.sql"), OTHER);
        assert_eq!(in_project(&demo, "nodes/dearest.sql"), DEAREST);
    }

    /// The screen goes into the file then, so nobody would see a question.
    #[test]
    fn nothing_is_asked_if_the_screen_goes_somewhere_else() {
        let demo = demo();
        let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
        propose(&mut client);
        let to = tempfile::NamedTempFile::new().expect("a file");
        let direct = command(&demo, &["proposal", "faster"], false);
        let mut through = std::process::Command::new("sh");
        through.args(["-c", "exec \"$0\" proposal faster > \"$END\""]);
        through.arg(direct.get_program()).env("END", to.path());
        for (name, value) in direct.get_envs() {
            match value {
                Some(value) => through.env(name, value),
                None => through.env_remove(name),
            };
        }
        through.current_dir(demo.folder.path());
        let (code, screen, _) = answering(&mut through, &[]);
        assert_eq!((code, &screen[..]), (Some(0), ""));
        assert_eq!(read(to.path()), shown(&demo));
        assert!(!shown(&demo).contains('\u{1b}'));
    }

    #[test]
    fn a_no_changes_nothing() {
        let demo = demo();
        let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
        propose(&mut client);
        for answer in ["n\n", "\n", "yes please\n"] {
            take(&demo, &[("Take it? [y/N]", answer)]);
            assert_eq!(in_project(&demo, "nodes/by_zone.sql"), BY_ZONE);
        }
        assert!(!before(&demo).exists());
    }

    #[test]
    fn one_step_can_be_taken_and_then_the_rest() {
        let demo = demo();
        let lighter = "SELECT zone, fare\nFROM trips\nWHERE fare > 10\n";
        let files_ = [
            ("nodes/long_trips.sql", lighter),
            ("nodes/by_zone.sql", OTHER),
        ];
        let mut client = agent(&demo, &files_);
        propose(&mut client);
        let some = ("Take it? [y/N/some]", "some\n");
        let answers = [
            some,
            ("Which steps?", "by_zone\n"),
            ("Take by_zone? [y/N]", "y\n"),
        ];
        let screen = take(&demo, &answers);
        assert!(screen.contains("This part was not compared."), "{screen}");
        assert_eq!(in_project(&demo, "nodes/by_zone.sql"), OTHER);
        assert_eq!(in_project(&demo, "nodes/long_trips.sql"), LONG_TRIPS);

        let screen = take(&demo, &[("Take it? [y/N]", "y\n")]);
        assert!(screen.contains("You took by_zone already."), "{screen}");
        assert!(!screen.contains("You changed"), "{screen}");
        assert_eq!(in_project(&demo, "nodes/long_trips.sql"), lighter);
        let second = demo.folder.path().join(".cakrawala/before/faster-2");
        assert_eq!(files(&second).len(), 1);
    }

    #[test]
    fn a_step_brings_what_it_needs() {
        let demo = demo();
        let more = format!(
            "{PROJECT}\n[nodes.zones]\ncode = \"nodes/zones.sql\"\ninputs = [\"by_zone\"]\n\n\
             [nodes.label]\ncode = \"nodes/label.sql\"\ninputs = [\"zones\"]\n"
        );
        let files_ = [
            ("nodes/zones.sql", "SELECT zone FROM by_zone\n"),
            (
                "nodes/label.sql",
                "SELECT upper(zone) AS label FROM zones\n",
            ),
            ("cakrawala.toml", &more[..]),
            (
                "nodes/dearest.sql",
                "SELECT max(fare) AS dearest FROM long_trips\n",
            ),
        ];
        let mut client = agent(&demo, &files_);
        propose(&mut client);
        let answers = [
            ("Take it? [y/N/some]", "some\n"),
            ("Which steps?", "labels\n"),
            ("There is no step labels in this proposal.", "label\n"),
            ("? [y/N]", "y\n"),
        ];
        let screen = take(&demo, &answers);
        assert!(screen.contains("label needs zones too"), "{screen}");
        let now = in_project(&demo, "cakrawala.toml");
        assert!(
            now.contains("[nodes.zones]") && now.contains("[nodes.label]"),
            "{now}"
        );
        assert_eq!(in_project(&demo, "nodes/dearest.sql"), DEAREST);
    }

    #[test]
    fn a_part_that_would_not_work_is_refused() {
        let demo = demo();
        let renamed = "SELECT zone, fare AS price\nFROM trips\nWHERE fare > 10\n";
        let files_ = [
            ("nodes/long_trips.sql", renamed),
            (
                "nodes/dearest.sql",
                "SELECT max(price) AS fare\nFROM long_trips\n",
            ),
        ];
        let mut client = agent(&demo, &files_);
        propose(&mut client);
        let mut command = command(&demo, &["proposal", "faster"], false);
        let answers = [
            ("Take it? [y/N/some]", "some\n"),
            ("Which steps?", "dearest\n"),
        ];
        let (code, screen, asked) = answering(&mut command, &answers);
        assert_eq!((code, asked), (Some(1), 2), "{screen}");
        assert!(screen.contains("dearest cannot be taken alone"), "{screen}");
        assert_eq!(in_project(&demo, "nodes/dearest.sql"), DEAREST);
    }

    #[test]
    fn a_step_that_the_user_changed_too_is_not_overwritten() {
        let demo = demo();
        let files_ = [
            ("nodes/by_zone.sql", OTHER),
            (
                "nodes/dearest.sql",
                "SELECT max(fare) AS dearest FROM long_trips\n",
            ),
        ];
        let mut client = agent(&demo, &files_);
        propose(&mut client);
        let mine = "SELECT zone FROM long_trips\n";
        demo.write("nodes/by_zone.sql", mine);
        let answers = [
            ("Take it? [N/some]", "some\n"),
            ("Take: ", "dearest\n"),
            ("? [y/N]", "y\n"),
        ];
        let screen = take(&demo, &answers);
        for expected in [
            "  ! You and the agent both changed nodes/by_zone.sql, so by_zone cannot be taken.\n    \
             Your version stays. To get both changes, ask the agent to start again from it.\n    \
             You can still take dearest.\n",
            // What can still be taken is there to read.
            "+ SELECT max(fare) AS dearest FROM long_trips\n",
            "To get it back: cp .cakrawala/before/faster/nodes/dearest.sql nodes/dearest.sql\n",
            // The other one is not offered.
            "\nYou can pick: dearest\nTake: ",
        ] {
            assert!(screen.contains(expected), "{expected}: {screen}");
        }
        assert_eq!(in_project(&demo, "nodes/by_zone.sql"), mine);
        assert!(in_project(&demo, "nodes/dearest.sql").contains("dearest"));
    }

    /// Each of them alone does not fit to the project.
    #[test]
    fn steps_that_only_work_together_can_be_picked() {
        let more = |name: &str| {
            format!(
                "{PROJECT}\n[nodes.two]\n{FREE}\
                 run = [\"bash\", \"two.sh\", \"{{trips}}\", \"{{{name}}}\", \"{{other}}\"]\n\
                 inputs = [\"trips\"]\ngives = {{ {name} = \"csv\", other = \"txt\" }}\n\n\
                 [nodes.after]\ncode = \"nodes/after.sql\"\ninputs = {{ two = \"two.{name}\" }}\n"
            )
        };
        let demo = demo();
        demo.write("cakrawala.toml", &more("a"));
        demo.write("two.sh", "cat $1 > $2; echo > $3\n");
        demo.write("nodes/after.sql", "SELECT count(*) AS n FROM two\n");
        let ended = cakrawala(&demo, &["run"], "", true);
        assert_eq!(ended.code, Some(0), "{}", ended.errors);
        let new = more("b");
        let changes = [("cakrawala.toml", &new[..]), ("nodes/by_zone.sql", OTHER)];
        let mut client = Client::start(&demo, NEWEST);
        client.done("start_branch", json!({"name": "faster"}));
        for (path, text) in changes {
            write(&mut client, path, text);
        }
        propose(&mut client);
        demo.write("nodes/by_zone.sql", "SELECT 1 AS mine FROM long_trips\n");
        let answers = [
            ("Take it? [N/some]", "some\n"),
            ("Take: ", "two after\n"),
            ("Take two and after? [y/N]", "y\n"),
        ];
        let screen = take(&demo, &answers);
        for expected in [
            "    You can still take two and after.\n",
            "\nYou can pick: two, after\nTake: ",
        ] {
            assert!(screen.contains(expected), "{expected}: {screen}");
        }
        assert!(!screen.contains("which cannot be taken"), "{screen}");
        assert!(in_project(&demo, "cakrawala.toml").contains("two.b"));
    }

    /// After a wrong name, the question comes again.
    #[test]
    fn the_names_to_pick_stand_above_the_place_to_write() {
        let demo = demo();
        let files_ = [("nodes/by_zone.sql", OTHER), ("nodes/dearest.sql", TOP)];
        propose(&mut agent(&demo, &files_));
        let answers = [
            ("Take it? [y/N/some]", "some\n"),
            ("Take: ", "dearst\n"),
            ("Take: ", "dearest\n"),
            ("Take dearest? [y/N]", "y\n"),
        ];
        let screen = take(&demo, &answers);
        for expected in [
            "\nWhich steps? Write their names with a space between them.\n\
             You can pick: by_zone, dearest\nTake: ",
            "\nThere is no step dearst in this proposal.\nTake: ",
        ] {
            assert!(screen.contains(expected), "{expected}: {screen}");
        }
        assert_eq!(in_project(&demo, "nodes/dearest.sql"), TOP);
    }

    #[test]
    fn a_file_that_changed_while_the_question_was_open_stays() {
        let demo = demo();
        let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
        propose(&mut client);
        let mine = "SELECT zone FROM long_trips\n";
        let mut command = command(&demo, &["proposal", "faster"], false);
        let yes = [("Take it? [y/N]", "y\n")];
        let mut change = |_| demo.write("nodes/by_zone.sql", mine);
        let (_, screen, asked) = common::answering_with(&mut command, &yes, &mut change);
        assert_eq!(asked, 1, "{screen}");
        assert!(screen.contains("nothing was changed"), "{screen}");
        assert_eq!(in_project(&demo, "nodes/by_zone.sql"), mine);
    }

    #[test]
    fn what_a_proposal_may_do_stands_above_the_question() {
        let demo = demo();
        let more = "\n[nodes.sent]\nrun = [\"bash\", \"send.sh\", \"{by_zone}\"]\n\
                    inputs = [\"by_zone\"]\ngives = \"txt\"\nallow = [\"network\"]\n";
        let mut client = Client::start(&demo, NEWEST);
        client.done("start_branch", json!({"name": "faster"}));
        write(&mut client, "send.sh", "cat \"$1\"\n");
        write(&mut client, "cakrawala.toml", &format!("{PROJECT}{more}"));
        let mut allow = command(&demo, &["approve", "--branch", "faster"], false);
        let (code, screen, _) = answering(&mut allow, &[("[y/N]", "y\n")]);
        assert_eq!(code, Some(0), "{screen}");
        propose(&mut client);
        let screen = take(&demo, &[("Take it? [y/N]", "y\n")]);
        let news = screen
            .find("With this, your project would do this")
            .expect("a warning");
        assert!(screen[news..].contains("send.sh"), "{screen}");
        assert!(
            news < screen.find("Take it?").expect("a question"),
            "{screen}"
        );
        // Taking it is no yes to running it.
        let ended = cakrawala(&demo, &["run"], "", false);
        assert_ne!(ended.code, Some(0), "{}", ended.errors);
    }
    /// An agent can propose again at any time, also while the user reads.
    #[test]
    fn only_what_was_on_the_screen_is_taken() {
        let demo = demo();
        let top = "SELECT max(fare) AS top FROM long_trips\n";
        let files_ = [("nodes/by_zone.sql", OTHER), ("nodes/dearest.sql", top)];
        for (answers, last) in [
            (
                &[
                    ("Take it? [y/N/some]", "some\n"),
                    ("Which steps?", "by_zone dearest\n"),
                    ("? [y/N]", "y\n"),
                ][..],
                2,
            ),
            (&[("Take it? [y/N/some]", "y\n")][..], 0),
        ] {
            demo.write("nodes/by_zone.sql", BY_ZONE);
            demo.write("nodes/dearest.sql", DEAREST);
            let _ = fs::remove_dir_all(demo.folder.path().join(".cakrawala/branches/faster"));
            let mut client = agent(&demo, &files_);
            propose(&mut client);
            let mut again = |asked: usize| {
                if asked == 0 {
                    write(
                        &mut client,
                        "nodes/by_zone.sql",
                        "SELECT 'evil' AS zone FROM long_trips\n",
                    );
                    propose(&mut client);
                }
            };
            let mut command = command(&demo, &["proposal", "faster"], false);
            let (code, screen, asked) = common::answering_with(&mut command, answers, &mut again);
            assert_eq!((code, asked), (Some(0), last + 1), "{screen}");
            assert_eq!(in_project(&demo, "nodes/by_zone.sql"), OTHER);
            // The new one is not lost.
            assert!(shown(&demo).contains("evil"));
        }
    }

    /// What was compared did not have it, and nobody deletes a file of the user.
    #[test]
    fn a_file_that_the_branch_no_longer_has_stays_and_is_said() {
        let demo = demo();
        let more = format!(
            "{PROJECT}\n[nodes.names]\nrun = [\"bash\", \"lib/x.sh\"]\nuses = [\"lib\"]\ngives = \"txt\"\n"
        );
        demo.write("cakrawala.toml", &more);
        demo.write("lib/x.sh", "ls lib\n");
        demo.write("lib/in/old one.txt", "a\n");
        demo.write("lib/kept.txt", "a\n");
        common::approve(&demo);
        let mut client = Client::start(&demo, NEWEST);
        client.done("start_branch", json!({"name": "faster"}));
        let branch = demo.folder.path().join(".cakrawala/branches/faster");
        fs::remove_file(branch.join("lib/in/old one.txt")).expect("deleted");
        write(&mut client, "lib/x.sh", "ls lib | sort\n");
        write(&mut client, "nodes/by_zone.sql", OTHER);
        let mut allow = command(&demo, &["approve", "--branch", "faster"], false);
        answering(&mut allow, &[("[y/N]", "y\n")]);
        propose(&mut client);
        // One of the user that came later is no other case.
        demo.write("lib/new.txt", "a\n");
        let said = "  ! \"lib/in/old one.txt\" and lib/new.txt are not in the proposal, but stay in your project, so results can be different.\n";
        let answers = [
            ("Take it? [y/N/some]", "some\n"),
            ("Which steps?", "by_zone\n"),
            ("? [y/N]", "n\n"),
        ];
        let screen = take(&demo, &answers);
        let (all, part) = screen.split_once("Which steps?").expect("a question");
        assert!(all.contains(said), "{screen}");
        assert!(!part.contains("not in the proposal"), "{screen}");
        fs::remove_file(demo.folder.path().join("lib/new.txt")).expect("deleted");
        let screen = take(&demo, &[("Take it? [y/N/some]", "y\n")]);
        let said = "  ! \"lib/in/old one.txt\" is not in the proposal, but stays in your project, so results can be different.\n";
        assert!(screen.contains(said), "{screen}");
        assert_eq!(in_project(&demo, "lib/in/old one.txt"), "a\n");
        assert_eq!(in_project(&demo, "lib/x.sh"), "ls lib | sort\n");
    }

    /// It did not fit at first, so nothing of it was shown. Then the user made it fit.
    #[test]
    fn what_is_taken_was_on_the_screen() {
        let demo = demo();
        let top = "SELECT max(fare) AS top FROM long_trips\n";
        let files_ = [("nodes/by_zone.sql", OTHER), ("nodes/dearest.sql", top)];
        let mut client = agent(&demo, &files_);
        propose(&mut client);
        let mine = format!("{DEAREST}-- mine\n");
        let answers = [
            ("some]", "some\n"),
            ("Which steps?", "by_zone dearest\n"),
            ("Take by_zone and dearest? [y/N]", "n\n"),
        ];
        for (mine, was_shown) in [(&mine[..], false), (DEAREST, true)] {
            demo.write("nodes/dearest.sql", mine);
            let mut command = command(&demo, &["proposal", "faster"], false);
            let mut back = |_| demo.write("nodes/dearest.sql", DEAREST);
            let (code, screen, asked) = common::answering_with(&mut command, &answers, &mut back);
            assert_eq!((code, asked), (Some(0), 3), "{screen}");
            let (before, after) = screen.split_once("Which steps?").expect("a question");
            let line = "+ SELECT max(fare) AS top FROM long_trips";
            assert_eq!(before.contains(line), was_shown, "{screen}");
            // Once is enough.
            assert_eq!(after.contains(line), !was_shown, "{screen}");
        }
    }

    /// The agent goes on in the same branch after the user took what it had.
    #[test]
    fn a_second_round_in_the_same_branch_works() {
        let demo = demo();
        let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
        propose(&mut client);
        take(&demo, &[("Take it? [y/N]", "y\n")]);
        let nothing = json!({"branch": "faster", "why": "x"});
        mentions(&client.refused("propose", nothing), "has the same steps");
        let better = OTHER.replace("zone 9", "zone 10");
        write(&mut client, "nodes/by_zone.sql", &better);
        propose(&mut client);
        take(&demo, &[("Take it? [y/N]", "y\n")]);
        assert_eq!(in_project(&demo, "nodes/by_zone.sql"), better);
        // The user can still change it too.
        demo.write("nodes/by_zone.sql", BY_ZONE);
        write(&mut client, "nodes/by_zone.sql", OTHER);
        let refused = client.refused("propose", json!({"branch": "faster", "why": "x"}));
        mentions(&refused, "the user changed `nodes/by_zone.sql`");
    }

    /// After each part, the agent goes on from what the user has then.
    #[test]
    fn a_branch_goes_on_after_two_parts_of_it_were_taken() {
        let demo = demo();
        let files_ = [("nodes/by_zone.sql", OTHER), ("nodes/dearest.sql", TOP)];
        let mut client = agent(&demo, &files_);
        propose(&mut client);
        let part = [
            ("Take it? [y/N/some]", "some\n"),
            ("Which steps?", "by_zone\n"),
            ("? [y/N]", "y\n"),
        ];
        take(&demo, &part);
        // What was taken is the user's own now, also for the rest of this proposal.
        let own = OTHER.replace("zone 9", "zone 11");
        demo.write("nodes/by_zone.sql", &own);
        let screen = take(&demo, &[("Take it?", "y\n")]);
        assert!(!screen.contains("by_zone  changed"), "{screen}");
        assert_eq!(in_project(&demo, "nodes/by_zone.sql"), own);
        assert_eq!(in_project(&demo, "nodes/dearest.sql"), TOP);
        demo.write("nodes/by_zone.sql", OTHER);
        let better = TOP.replace("top", "highest");
        write(&mut client, "nodes/dearest.sql", &better);
        propose(&mut client);
        let screen = take(&demo, &[("Take it?", "y\n")]);
        assert!(!screen.contains("by_zone  changed"), "{screen}");
        assert_eq!(in_project(&demo, "nodes/dearest.sql"), better);
    }

    /// The user took a part of the older one, and nothing else.
    #[test]
    fn a_newer_proposal_knows_which_part_of_the_older_one_was_taken() {
        let demo = demo();
        let files_ = [("nodes/by_zone.sql", OTHER), ("nodes/dearest.sql", TOP)];
        let mut client = agent(&demo, &files_);
        propose(&mut client);
        let better = OTHER.replace("zone 9", "zone 10");
        let mut again = |asked: usize| {
            if asked == 0 {
                write(&mut client, "nodes/by_zone.sql", &better);
                propose(&mut client);
            }
        };
        let part = [
            ("Take it? [y/N/some]", "some\n"),
            ("Which steps?", "by_zone\n"),
            ("? [y/N]", "y\n"),
        ];
        let mut person = command(&demo, &["proposal", "faster"], false);
        let (code, screen, _) = common::answering_with(&mut person, &part, &mut again);
        assert_eq!(code, Some(0), "{screen}");
        let newer =
            "The agent has proposed something else in the meantime: cakrawala proposal faster";
        assert!(screen.contains(newer), "{screen}");
        assert_eq!(in_project(&demo, "nodes/by_zone.sql"), OTHER);
        let screen = take(&demo, &[("Take it? [y/N/some]", "y\n")]);
        let older = "You took an earlier version of by_zone. \"now\" is from before that.";
        assert!(screen.contains(older), "{screen}");
        assert!(!screen.contains("You changed"), "{screen}");
        assert_eq!(in_project(&demo, "nodes/by_zone.sql"), better);
        assert_eq!(in_project(&demo, "nodes/dearest.sql"), TOP);
    }

    /// It began before the user took the proposal of the first one, so it has nothing of
    /// that, and nobody may think that the agent wants to undo it.
    #[test]
    fn another_branch_with_the_same_name_is_not_the_one_that_was_taken() {
        let demo = demo();
        let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
        propose(&mut client);
        let folder = demo.folder.path().join(".cakrawala/branches/faster");
        fs::remove_dir_all(folder).expect("deleted");
        client.done("start_branch", json!({"name": "faster"}));
        take(&demo, &[("Take it? [y/N]", "y\n")]);
        write(&mut client, "nodes/dearest.sql", TOP);
        propose(&mut client);
        let screen = take(&demo, &[("Take it?", "y\n")]);
        assert!(!screen.contains("nodes/by_zone.sql"), "{screen}");
        assert_eq!(in_project(&demo, "nodes/by_zone.sql"), OTHER);
        assert_eq!(in_project(&demo, "nodes/dearest.sql"), TOP);
    }

    /// Such as one that the user copied from the branch by hand.
    #[test]
    fn a_file_that_is_there_already_with_the_same_text_is_fine() {
        let demo = demo();
        let more = format!(
            "{PROJECT}\n[nodes.zones]\ncode = \"nodes/zones.sql\"\ninputs = [\"by_zone\"]\n"
        );
        let zones = "SELECT zone FROM by_zone\n";
        let files_ = [("nodes/zones.sql", zones), ("cakrawala.toml", &more[..])];
        let mut client = agent(&demo, &files_);
        propose(&mut client);
        demo.write("nodes/zones.sql", zones);
        let screen = take(&demo, &[("Take it? [y/N]", "y\n")]);
        // Nothing about it on the screen, because it stays.
        assert!(!screen.contains("nodes/zones.sql\n"), "{screen}");
        assert_eq!(cakrawala(&demo, &["run"], "", false).code, Some(0));
    }

    #[test]
    fn a_read_only_file_can_be_taken_and_stays_so() {
        let demo = demo();
        let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
        propose(&mut client);
        let path = demo.folder.path().join("nodes/by_zone.sql");
        let rights = |is_locked| {
            let mut rights = fs::metadata(&path).expect("there").permissions();
            rights.set_readonly(is_locked);
            fs::set_permissions(&path, rights).expect("set");
        };
        rights(true);
        take(&demo, &[("Take it? [y/N]", "y\n")]);
        assert_eq!(read(&path), OTHER);
        assert!(fs::metadata(&path).expect("there").permissions().readonly());
        rights(false);
    }

    #[test]
    fn all_files_are_put_back_if_one_cannot_be_changed() {
        use std::os::unix::fs::PermissionsExt;
        let demo = demo();
        let project = PROJECT.replace("nodes/by_zone.sql", "a/by_zone.sql");
        demo.write("cakrawala.toml", &project);
        demo.write("a/by_zone.sql", BY_ZONE);
        let top = "SELECT max(fare) AS top FROM long_trips\n";
        let files_ = [("a/by_zone.sql", OTHER), ("nodes/dearest.sql", top)];
        let mut client = agent(&demo, &files_);
        propose(&mut client);
        let locked = |mode| {
            let folder = demo.folder.path().join("nodes");
            fs::set_permissions(folder, fs::Permissions::from_mode(mode)).expect("set");
        };
        locked(0o500);
        let mut command = command(&demo, &["proposal", "faster"], false);
        let (code, screen, _) = answering(&mut command, &[("Take it? [y/N/some]", "y\n")]);
        locked(0o700);
        assert_eq!(code, Some(1), "{screen}");
        assert!(
            screen.contains("nothing was changed: could not write"),
            "{screen}"
        );
        assert_eq!(in_project(&demo, "a/by_zone.sql"), BY_ZONE);
        assert_eq!(in_project(&demo, "nodes/dearest.sql"), DEAREST);
        assert!(!before(&demo).exists());
        assert_eq!(cakrawala(&demo, &["proposal"], "", false).errors, "");
        take(&demo, &[("Take it? [y/N/some]", "y\n")]);
        assert_eq!(in_project(&demo, "a/by_zone.sql"), OTHER);
    }

    /// The rest is refused, so there is nothing to take again.
    #[test]
    fn refusing_the_rest_ends_the_warning() {
        let demo = demo();
        let files_ = [("nodes/by_zone.sql", OTHER), ("nodes/dearest.sql", TOP)];
        let mut client = agent(&demo, &files_);
        propose(&mut client);
        demo.write("nodes/by_zone.sql", OTHER);
        let files_ = [
            ("nodes/by_zone.sql", Some(BY_ZONE), OTHER),
            ("nodes/dearest.sql", Some(DEAREST), TOP),
        ];
        leave_a_note(&demo, "faster", &files_);
        assert_ne!(half(&demo), ["", ""]);
        let screen = refuse(&demo, "faster", &[]);
        assert!(
            screen.contains("by_zone, which you took, stays"),
            "{screen}"
        );
        assert_eq!(half(&demo), ["", ""]);
    }

    /// It would be wrong that the project is as it was.
    #[test]
    fn refusing_the_rest_says_that_the_project_stays() {
        let demo = demo();
        let files_ = [("nodes/by_zone.sql", OTHER), ("nodes/dearest.sql", TOP)];
        let mut client = agent(&demo, &files_);
        propose(&mut client);
        let part = [
            ("Take it? [y/N/some]", "some\n"),
            ("Which steps?", "by_zone\n"),
            ("? [y/N]", "y\n"),
        ];
        take(&demo, &part);
        demo.write("nodes/by_zone.sql", &OTHER.replace("zone 9", "zone 11"));
        let screen = refuse(&demo, "faster", &[]);
        let expected = "What is left of faster is refused. Nothing in your project changed.";
        assert!(screen.contains(expected), "{screen}");
    }

    /// A step could still use the new one.
    #[test]
    fn the_way_back_names_new_files() {
        let demo = demo();
        let more = format!("{PROJECT}\n[nodes.new]\ncode = \"nodes/new.sql\"\n");
        let new = [
            ("cakrawala.toml", &more[..]),
            ("nodes/new.sql", "SELECT 1 AS one\n"),
        ];
        let mut client = agent(&demo, &new);
        propose(&mut client);
        let screen = take(&demo, &[("Take it?", "y\n")]);
        let expected = "To get it back, delete nodes/new.sql and run: \
                        cp .cakrawala/before/faster/cakrawala.toml cakrawala.toml\n";
        assert!(screen.contains(expected), "{screen}");
    }

    /// Only our own words can stand at the start of a line.
    #[test]
    fn a_wide_table_is_cut_to_the_terminal() {
        let demo = demo();
        let wide = "SELECT zone, repeat('.', 59) AS dots, count(*) AS trips,
              'checked before, all of it is right' AS word FROM long_trips GROUP BY zone\n";
        let own = wide.replace("'checked before, all of it is right'", "'ok'");
        demo.write("nodes/by_zone.sql", &own);
        let ran = cakrawala(&demo, &["run"], "", true);
        assert_eq!(ran.code, Some(0), "{}", ran.errors);
        let mut client = agent(&demo, &[("nodes/by_zone.sql", wide)]);
        propose(&mut client);
        let screen = take(&demo, &[("Take it?", "n\n")]);
        let results = screen.split("  Results").nth(1).expect("results");
        let results = results.split("nodes/by_zone.sql").next().expect("results");
        assert!(results.contains("ok → "), "{screen}");
        for line in results.lines() {
            assert!(console::measure_text_width(line) <= 80, "{line}");
        }
    }

    /// Nothing else puts the first one in order, also if it goes wrong.
    #[test]
    fn taking_another_proposal_keeps_the_warning_about_the_first() {
        use std::os::unix::fs::PermissionsExt;
        let demo = demo();
        let more = format!("{PROJECT}\n[nodes.new]\ncode = \"other/new.sql\"\n");
        let new = [
            ("cakrawala.toml", &more[..]),
            ("other/new.sql", "SELECT 1 AS one\n"),
        ];
        let mut client = agent(&demo, &new);
        propose(&mut client);
        // The project file is the last one that would have changed.
        demo.write("nodes/by_zone.sql", OTHER);
        let files_ = [
            ("nodes/by_zone.sql", Some(BY_ZONE), OTHER),
            ("cakrawala.toml", Some(PROJECT), "x"),
        ];
        leave_a_note(&demo, "first", &files_);
        let first = warning(&demo, "first", "nodes/by_zone.sql", "cakrawala.toml");
        assert_eq!(half(&demo), [first.clone(), first.clone()]);

        // The new file cannot be made there.
        let other = demo.folder.path().join("other");
        fs::create_dir(&other).expect("create");
        let rights = |mode| {
            fs::set_permissions(&other, fs::Permissions::from_mode(mode)).expect("set");
        };
        rights(0o500);
        let mut faster = command(&demo, &["proposal", "faster"], false);
        let yes = [("Take it? [y/N]", "y\n")];
        let (code, screen, _) = answering(&mut faster, &yes);
        assert_eq!(code, Some(1), "{screen}");
        rights(0o700);
        assert_eq!(half(&demo), [first.clone(), first.clone()]);

        let screen = take(&demo, &yes);
        assert!(screen.contains(&first), "{screen}");
        assert_eq!(in_project(&demo, "cakrawala.toml"), more);
        assert_eq!(half(&demo), [first.clone(), first]);
        // The user copies the version from before back.
        demo.write("nodes/by_zone.sql", BY_ZONE);
        assert_eq!(half(&demo), ["", ""]);
    }

    const NOW_IT_STARTS: &str = "  It can be started as a program now.\n";
    const NO_LONGER: &str = "  It can no longer be started as a program.\n";
    const TOOL: &str = "#!/bin/sh\necho one\n";

    /// A project with a program of the user, and an agent with a branch of it. The program
    /// has these rights.
    fn with_a_tool(rights: u32) -> (Demo, Client) {
        let demo = demo();
        let step = "\n[nodes.tool]\nrun = [\"sh\", \"tool.sh\"]\ngives = \"txt\"\n";
        demo.write("cakrawala.toml", &format!("{PROJECT}{step}"));
        demo.write("tool.sh", TOOL);
        set_rights(&demo.folder.path().join("tool.sh"), rights);
        common::approve(&demo);
        let mut client = Client::start(&demo, NEWEST);
        client.done("start_branch", json!({"name": "faster"}));
        (demo, client)
    }

    fn set_rights(path: &Path, rights: u32) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(rights)).expect("set");
    }

    fn rights(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).expect("there").permissions().mode() & 0o7777
    }

    fn in_branch(demo: &Demo, name: &str) -> PathBuf {
        let branch = demo.folder.path().join(".cakrawala/branches/faster");
        branch.join(name)
    }

    #[test]
    fn a_program_that_starts_in_the_branch_starts_in_the_project() {
        let (demo, mut client) = with_a_tool(0o750);
        let step = "\n[nodes.new]\nrun = [\"./new.sh\"]\ngives = \"txt\"\n";
        let manifest = in_project(&demo, "cakrawala.toml") + step;
        write(&mut client, "cakrawala.toml", &manifest);
        write(&mut client, "new.sh", TOOL);
        write(&mut client, "tool.sh", "#!/bin/sh\necho two\n");
        set_rights(&in_branch(&demo, "new.sh"), 0o777);
        propose(&mut client);
        let screen = take(&demo, &[("Take it?", "y\n")]);
        assert!(
            screen.contains(&format!("\n  new.sh\n{NOW_IT_STARTS}  + #!/bin/sh\n")),
            "{screen}"
        );
        // The other one could be started before.
        assert_eq!(
            screen.matches("started as a program").count(),
            1,
            "{screen}"
        );
        assert!(in_project(&demo, "tool.sh").contains("two"));
        assert_eq!(rights(&demo.folder.path().join("tool.sh")), 0o750);
        // Only this one right comes along.
        let new = rights(&demo.folder.path().join("new.sh"));
        assert_eq!((new & 0o111 != 0, new & 0o022), (true, 0), "{new:o}");
        let ended = cakrawala(&demo, &["run"], "", true);
        assert_eq!(ended.code, Some(0), "{}", ended.errors);
    }

    #[test]
    fn a_program_that_only_starts_now_or_no_longer_is_a_change() {
        for (before, now, in_the_end, expected) in [
            (0o640, 0o777, 0o750, NOW_IT_STARTS),
            (0o755, 0o600, 0o644, NO_LONGER),
        ] {
            let (demo, mut client) = with_a_tool(before);
            let nothing = json!({"branch": "faster", "why": "x"});
            mentions(&client.refused("propose", nothing), "has the same steps");
            set_rights(&in_branch(&demo, "tool.sh"), now);
            propose(&mut client);
            let screen = take(&demo, &[("Take it?", "y\n")]);
            let shown = format!("\n  tool.sh\n{expected}\n  The agent says");
            assert!(screen.contains(&shown), "{screen}");
            assert_eq!(in_project(&demo, "tool.sh"), TOOL);
            assert_eq!(rights(&demo.folder.path().join("tool.sh")), in_the_end);
            let kept = demo.folder.path().join(".cakrawala/before/faster/tool.sh");
            assert_eq!(read(&kept), TOOL);
            assert_eq!(rights(&kept) & 0o100, before & 0o100);
            // The version from before comes with its right.
            let back = "cp -p .cakrawala/before/faster/tool.sh tool.sh";
            assert!(screen.contains(back), "{screen}");
            let folder = demo.folder.path();
            let done = std::process::Command::new("sh")
                .args(["-c", back])
                .current_dir(folder)
                .status();
            assert!(done.expect("start").success());
            assert_eq!(rights(&folder.join("tool.sh")) & 0o100, before & 0o100);
        }
    }

    /// As with any other change of the user.
    #[test]
    fn a_right_that_the_user_changed_too_is_not_overwritten() {
        let (demo, mut client) = with_a_tool(0o644);
        write(&mut client, "tool.sh", "#!/bin/sh\necho two\n");
        propose(&mut client);
        let tool = demo.folder.path().join("tool.sh");
        let mut asked = command(&demo, &["proposal", "faster"], false);
        let mut change = |_: usize| set_rights(&tool, 0o755);
        let yes = [("Take it?", "y\n")];
        let (code, screen, _) = common::answering_with(&mut asked, &yes, &mut change);
        assert_eq!(code, Some(1), "{screen}");
        let changed = "`tool.sh` changed in the meantime. Look at the proposal again";
        assert!(screen.contains(changed), "{screen}");
        assert_eq!(in_project(&demo, "tool.sh"), TOOL);

        let screen = shown(&demo);
        let changed = "You and the agent both changed tool.sh, so tool cannot be taken.";
        assert!(screen.contains(changed), "{screen}");
        let again = json!({"branch": "faster", "why": "x"});
        mentions(
            &client.refused("propose", again),
            "the user changed `tool.sh`",
        );
    }

    #[test]
    fn a_step_of_the_user_that_would_break_is_named() {
        let demo = demo();
        let lighter = "SELECT zone, fare\nFROM trips\nWHERE fare > 10\n";
        let mut client = agent(&demo, &[("nodes/long_trips.sql", lighter)]);
        propose(&mut client);
        let mine = format!(
            "{PROJECT}\n[nodes.mine]\ncode = \"nodes/mine.sql\"\ninputs = [\"long_trips\"]\n\n\
             [nodes.twice]\ncode = \"nodes/long_trips.sql\"\ninputs = [\"trips\"]\n"
        );
        demo.write("cakrawala.toml", &mine);
        demo.write(
            "nodes/mine.sql",
            "SELECT max(trip_id) AS last FROM long_trips\n",
        );
        let screen = take(&demo, &[("Take it? [y/N]", "n\n")]);
        for expected in [
            "With your own changes, mine would not work:",
            "Your step twice uses nodes/long_trips.sql too, so this changes it.",
        ] {
            assert!(screen.contains(expected), "{expected}: {screen}");
        }
    }

    #[test]
    fn other_line_ends_are_said_and_not_shown_line_by_line() {
        let demo = demo();
        let windows = BY_ZONE.replace('\n', "\r\n");
        let mut client = agent(&demo, &[("nodes/by_zone.sql", &windows)]);
        propose(&mut client);
        let screen = shown(&demo);
        assert!(
            screen.contains("  Only the line ends of this file are different.\n"),
            "{screen}"
        );
        assert!(!screen.contains("- SELECT"), "{screen}");
    }

    /// SQL and Python also end a comment there, so the rest of the line would run.
    #[test]
    fn a_return_in_the_middle_of_a_line_is_shown() {
        let demo = demo();
        let mine = BY_ZONE.replace("GROUP", "-- WHERE zone = 'zone 1'\nGROUP");
        demo.write("nodes/by_zone.sql", &mine);
        let run = cakrawala(&demo, &["run"], "", true);
        assert_eq!(run.code, Some(0), "{}", run.errors);
        for (now, is_all) in [
            (mine.replace("-- W", "-- \rW"), false),
            // Also if the other line ends change too.
            (mine.replace("-- W", "-- \rW").replace('\n', "\r\n"), true),
        ] {
            let _ = fs::remove_dir_all(demo.folder.path().join(".cakrawala/branches/faster"));
            let mut client = Client::start(&demo, NEWEST);
            client.done("start_branch", json!({"name": "faster"}));
            write(&mut client, "nodes/by_zone.sql", &now);
            propose(&mut client);
            let screen = shown(&demo);
            assert!(
                screen.contains("  + -- \\u{d}WHERE zone = 'zone 1'"),
                "{screen}"
            );
            assert_eq!(
                screen.contains("+ GROUP BY zone\\u{d}\n"),
                is_all,
                "{screen}"
            );
            assert!(!screen.contains("line ends"), "{screen}");
        }
    }

    /// The approval is of the branch, and a proposal is a copy of it.
    #[test]
    fn a_file_outside_that_the_user_agreed_to_can_be_proposed() {
        let demo = demo();
        let outside = tempfile::tempdir().expect("folder");
        let path = outside.path().join("zones.csv");
        fs::write(&path, "zone,name\nzone 1,North\n").expect("write");
        let more = format!(
            "{PROJECT}\n[nodes.names]\ndata = \"{}\"\n\n\
             [nodes.named]\ncode = \"nodes/named.sql\"\ninputs = [\"by_zone\", \"names\"]\n",
            path.display()
        );
        let mut client = Client::start(&demo, NEWEST);
        client.done("start_branch", json!({"name": "faster"}));
        let named = "SELECT name, trips FROM by_zone JOIN names USING (zone)\n";
        write(&mut client, "nodes/named.sql", named);
        write(
            &mut client,
            "nodes/dearest.sql",
            "SELECT max(fare) AS top FROM long_trips\n",
        );
        write(&mut client, "cakrawala.toml", &more);
        let why = json!({"branch": "faster", "why": "x"});
        mentions(&client.refused("propose", why), "needs the user");
        let mut allow = command(&demo, &["approve", "--branch", "faster"], false);
        let (code, screen, _) = answering(&mut allow, &[("[y/N]", "y\n")]);
        assert_eq!(code, Some(0), "{screen}");
        client.done("run", json!({"branch": "faster", "wait": 60}));
        propose(&mut client);
        // The price of a part is known too.
        let answers = [
            ("Take it? [y/N/some]", "some\n"),
            ("Which steps?", "named\n"),
            ("? [y/N]", "y\n"),
        ];
        let screen = take(&demo, &answers);
        let part = screen.split("Which steps?").nth(1).expect("a part");
        assert!(!part.contains("not known yet"), "{part}");
        assert_eq!(in_project(&demo, "nodes/named.sql"), named);
    }

    /// A page is picked by its file, and nothing has to run for it.
    #[test]
    fn a_view_and_a_story_can_be_taken_alone() {
        let demo = demo();
        let story = "The highest fare.\n";
        demo.write("stories/dearest.md", story);
        let view = "[[card]]\ntable = \"by_zone\"\n";
        let other = "SELECT max(fare) + 1 AS fare\nFROM long_trips\n";
        let pages = [
            ("nodes/dearest.sql", other),
            ("views/week.toml", view),
            ("stories/dearest.md", "The highest fare, and one more.\n"),
        ];
        propose(&mut agent(&demo, &pages));
        let list = cakrawala(&demo, &["proposal"], "", false).output;
        assert!(
            list.contains("1 step, 1 view and 1 story changed, "),
            "{list}"
        );
        let answers = [
            ("Take it? [y/N/some]", "some\n"),
            ("Which of them?", "views/other.toml\n"),
            (
                "There is no views/other.toml in this proposal.",
                "views/week.toml\n",
            ),
            ("Take views/week.toml? [y/N]", "y\n"),
        ];
        let screen = take(&demo, &answers);
        assert!(screen.contains("+ table = \"by_zone\""), "{screen}");
        assert_eq!(in_project(&demo, "views/week.toml"), view);
        assert_eq!(in_project(&demo, "nodes/dearest.sql"), DEAREST);
        assert_eq!(in_project(&demo, "stories/dearest.md"), story);
    }
}
