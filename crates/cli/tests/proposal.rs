//! From an agent that proposes something to the user who takes it, or a part of it.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::agent::{Client, NEWEST, mentions, taxi};
use common::{Demo, cakrawala, command, read};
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

fn before(demo: &Demo) -> PathBuf {
    demo.folder.path().join(".cakrawala/before/faster")
}

/// Everything in a folder, as names and texts.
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
    assert_eq!(ended.code, Some(1));
    ended.errors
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
        "  by_zone  7 rows, of which 1 differs and 1 only with this, and 1 only now\n",
        "- SELECT zone, count(*) AS trips\n",
        "The agent says: \"It is faster.\"\n",
        "Nothing was changed. To take it, run this in a terminal\n",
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
    row(&["zone 6", "only now"]);
    row(&["zone 9", "only with this"]);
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
    mentions(&answer["results"], "it did not run in the branch");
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
    let errors = String::from_utf8_lossy(&ended.stderr);
    assert!(errors.contains("only you can take a proposal"), "{errors}");
    assert_eq!(in_project(&demo, "nodes/by_zone.sql"), BY_ZONE);
}

#[test]
fn an_unknown_proposal_says_where_all_of_them_are() {
    let demo = demo();
    let list = cakrawala(&demo, &["proposal"], "", false);
    assert_eq!(list.output, "demo: no agent has proposed anything\n");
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

#[cfg(unix)]
mod in_a_terminal {
    use super::*;
    use common::answering;

    fn take(demo: &Demo, answers: &[(&str, &str)]) -> String {
        let mut command = command(demo, &["proposal", "faster"], false);
        let (code, screen, asked) = answering(&mut command, answers);
        assert_eq!(asked, answers.len(), "{screen}");
        assert_eq!(code, Some(0), "{screen}");
        screen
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
        assert_eq!(list.output, "demo: no agent has proposed anything\n");
        assert_eq!(cakrawala(&demo, &["run"], "", false).code, Some(0));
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
            ("Which steps?", "label\n"),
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
            ("Which steps?", "dearest\n"),
            ("? [y/N]", "y\n"),
        ];
        let screen = take(&demo, &answers);
        for expected in [
            "by_zone cannot be taken: you changed nodes/by_zone.sql after faster began",
            "Ask the agent to start again from your version. Nothing was changed.",
        ] {
            assert!(screen.contains(expected), "{expected}: {screen}");
        }
        assert_eq!(in_project(&demo, "nodes/by_zone.sql"), mine);
        assert!(in_project(&demo, "nodes/dearest.sql").contains("dearest"));
    }

    #[test]
    fn a_file_that_changed_while_the_question_was_open_stays() {
        use std::time::Duration;
        let demo = demo();
        let mut client = agent(&demo, &[("nodes/by_zone.sql", OTHER)]);
        propose(&mut client);
        let file = demo.folder.path().join("nodes/by_zone.sql");
        let mine = "SELECT zone FROM long_trips\n";
        let changing = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            fs::write(file, mine).expect("write");
        });
        // The shell answers late, so that the file changes between question and answer.
        let program = command(&demo, &["proposal", "faster"], false);
        let mut shell = std::process::Command::new("bash");
        shell
            .arg("-c")
            .arg("(sleep 4; echo y) | script -qec \"$0 proposal faster\" /dev/null >&2");
        shell
            .arg(program.get_program())
            .current_dir(demo.folder.path());
        for (name, value) in program.get_envs() {
            match value {
                Some(value) => shell.env(name, value),
                None => shell.env_remove(name),
            };
        }
        let (_, screen, _) = answering(&mut shell, &[]);
        changing.join().expect("changed");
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
}
