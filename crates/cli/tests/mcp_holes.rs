//! What a review of the server for agents and its first real agent found: files of the
//! user that got out, work that the wallet did not stop, and answers that were not true.

mod common;

#[cfg(unix)]
use std::fs::File;
use std::path::Path;
use std::time::{Duration, Instant};

use cakrawala_engine::approval::Approvals;
use cakrawala_engine::branch::Branch;
use cakrawala_engine::project;
use cakrawala_engine::wallet::Work;
use common::agent::{Client, FAST, NEWEST, fill, mentions, step as step_of, taxi, text, wallet};
use common::{Demo, FREE, approve, assert_no_process, cakrawala, read, script};
use serde_json::{Value, json};

fn write(client: &mut Client, path: &str, text: &str) {
    let file = json!({"branch": "a", "path": path, "text": text});
    client.done("write_file", file);
}

/// Adds nodes to the project of the user.
fn add(demo: &Demo, nodes: &str) {
    let manifest = read(&demo.folder.path().join("cakrawala.toml"));
    demo.write("cakrawala.toml", &(manifest + nodes));
}

/// About how many bytes, such as `23.2 MB`.
fn bytes(shown: &Value) -> f64 {
    let (number, unit) = text(shown).split_once(' ').expect("a unit");
    let unit = ["B", "kB", "MB", "GB", "TB"]
        .iter()
        .position(|known| *known == unit);
    let number: f64 = number.parse().expect("a number");
    number * 1000_f64.powi(unit.expect("a unit") as i32)
}

#[test]
fn the_price_of_a_run_is_what_the_wallet_took() {
    let demo = taxi();
    // Nobody knows before what it needs.
    let busy = script(
        "i=0\nwhile [ $i -lt 300000 ]; do i=$((i+1)); done\ncat \"$1\" > \"$2\"\n",
        "for ($i = 0; $i -lt 3000000; $i++) {}\nGet-Content $args[0] | Set-Content $args[1]\n",
    );
    add(
        &demo,
        &format!(
            "\n[nodes.copied]\nrun = [{}, \"{{by_zone}}\", \"{{output}}\"]\n\
             inputs = [\"by_zone\"]\ngives = \"csv\"\n{FREE}",
            busy.run
        ),
    );
    demo.write(busy.file.0, busy.file.1);
    demo.write("nodes/by_zone.sql", FAST);
    approve(&demo);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    let run = client.done("run", json!({"branch": "a", "steps": ["copied"]}));
    let runs = wallet(&demo).state().expect("a wallet").runs;
    let paid = runs.iter().find(|run| !run.branch.is_empty());
    let taken = paid.expect("a run").data as f64;
    let shown = bytes(&run["price"]);
    assert!((shown / taken - 1.0).abs() < 0.05, "{taken}: {run}");
    client.leave();
}

/// The lines about runs of what `cakrawala wallet` shows.
fn shown_runs(demo: &Demo) -> Vec<String> {
    let ended = cakrawala(demo, &["wallet"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let lines = ended.output.lines().map(str::to_owned);
    lines.filter(|line| line.contains("  a  ")).collect()
}

#[test]
fn the_wallet_counts_the_steps_of_a_run_and_keeps_whole_names() {
    let demo = taxi();
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    let names: Vec<String> = (0..41).map(|n| format!("a_long_name_{n}")).collect();
    let nodes = names
        .iter()
        .map(|name| format!("[nodes.{name}]\ncode = \"nodes/one.sql\"\n"));
    write(&mut client, "nodes/one.sql", "SELECT 1 AS one\n");
    let nodes = format!(
        "[project]\nformat = 1\nname = \"demo\"\n{}",
        nodes.collect::<String>()
    );
    write(&mut client, "cakrawala.toml", &nodes);
    client.done("run", json!({"branch": "a"}));
    assert!(shown_runs(&demo)[0].contains("  a_long_name_0 and 40 more  done"));
    let state = wallet(&demo).state().expect("a wallet");
    let listed = &state.runs[0].steps;
    let (listed, more) = listed.rsplit_once(" and ").expect("more");
    let listed: Vec<&str> = listed.split(", ").collect();
    let is_whole = |shown: &&str| names.iter().any(|name| name == shown);
    assert!(listed.iter().all(is_whole), "{listed:?}");
    assert_eq!(more, format!("{} more", 41 - listed.len()));

    // The second time, there is nothing left to do.
    client.done("run", json!({"branch": "a"}));
    let last = shown_runs(&demo).pop().expect("a line");
    assert!(last.contains("  a  nothing to run "), "{last}");
    client.leave();
}

#[test]
fn addresses_in_rows_stay_the_same_without_a_password() {
    let same = [
        "https://example.com:8080/@joe/post",
        "https://example.com/find?q=cats&at=@joe#top",
        "https://example.com:8080?by=a:b@c",
        "http://[::1]/@joe",
        "https://web.example/https://example.com:80/@joe",
        "ssh://git@example.com/a.git",
        "at 12:30 joe@example.com wrote",
    ];
    let hidden = [
        (
            "https://u:hunter2@a.example/b?c=1",
            "https://…@a.example/b?c=1",
        ),
        ("https://u:hunter/2@a.example", "https://…@a.example"),
        ("https://u:hunter?2@a.example", "https://…@a.example"),
        ("https://u:hunt@er2@a.example", "https://…@a.example"),
        (
            "https://web.example/https://u:hunter2@a.example and ftp://v:hunter2@b.example",
            "https://web.example/https://…@a.example and ftp://…@b.example",
        ),
    ];
    let demo = taxi();
    let written = same.into_iter().chain(hidden.map(|(written, _)| written));
    let rows = written.map(|address| format!("{address}\n"));
    demo.write(
        "data/links.csv",
        &format!("link\n{}", rows.collect::<String>()),
    );
    add(&demo, "\n[nodes.links]\ndata = \"data/links.csv\"\n");
    approve(&demo);
    let mut client = Client::start(&demo, NEWEST);
    let shown = client.done("read_rows", json!({"step": "links"}));
    let expected = same.into_iter().chain(hidden.map(|(_, shown)| shown));
    let expected: Vec<Value> = expected.map(|address| json!([address])).collect();
    assert_eq!(shown["rows"], json!(expected));
    client.leave();
}

/// A program can count up to any value that it read, and end with one.
#[test]
fn without_rows_a_program_says_no_number_that_it_chose() {
    let program = script(
        "for i in 1 2 3 4 5 6 7 8; do echo \"4821$i/999999\"; sleep 0.4; done\nexit 57\n",
        "1..8 | ForEach-Object { \"4821$_/999999\"; Start-Sleep -Milliseconds 400 }\nexit 57\n",
    );
    let demo = taxi();
    add(
        &demo,
        &format!(
            "\n[nodes.told]\nrun = [{}, \"{{output}}\"]\ngives = \"csv\"\n{FREE}",
            program.run
        ),
    );
    demo.write(program.file.0, program.file.1);
    approve(&demo);
    for (rows, is_seen) in [(&["mcp"][..], true), (&["mcp", "--no-rows"], false)] {
        let mut client = Client::start_with(&demo, NEWEST, rows);
        client.call("start_branch", json!({"name": "a"}));
        let steps = json!({"branch": "a", "steps": ["told"], "wait": 0});
        let mut run = client.done("run", steps);
        let name = run["run"].clone();
        let mut seen = String::new();
        while ["running", "looking at the data"].contains(&text(&run["state"])) {
            run = client.call("get_run", json!({"run": name})).value;
            seen += &run.to_string();
        }
        assert!(seen.contains("it failed"), "{seen}");
        assert_eq!(seen.contains("999,999"), is_seen, "{seen}");
        assert_eq!(seen.contains("57)"), is_seen, "{seen}");
        client.leave();
    }
}

/// Adds nodes to the project file of the branch `a`, next to those of the project.
fn add_in_branch(client: &mut Client, demo: &Demo, nodes: &str) {
    let manifest = read(&demo.folder.path().join("cakrawala.toml"));
    write(client, "cakrawala.toml", &(manifest + nodes));
}

fn data(name: &str, place: &Path) -> String {
    // Windows writes it with `\`, which no project may.
    let place = json!(place.to_str().expect("text").replace('\\', "/"));
    format!("\n[nodes.{name}]\ndata = {place}\n")
}

/// A yes to a folder outside the project is about its data, and not about the passwords
/// that lie next to it.
#[test]
fn a_hidden_file_in_an_approved_folder_outside_stays_hidden() {
    // The folder itself has a hidden name, and that does not count.
    let outside = tempfile::Builder::new()
        .prefix(".x")
        .tempdir()
        .expect("folder");
    let shared = outside.path().join("shared");
    std::fs::create_dir_all(shared.join("deep")).expect("folders");
    std::fs::write(shared.join("a.csv"), "id\n1\n").expect("write");
    std::fs::write(shared.join(".gitkeep"), "").expect("write");
    let demo = taxi();
    add(&demo, &data("shared", &shared));
    approve(&demo);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    add_in_branch(&mut client, &demo, &data("one", &shared.join("a.csv")));
    let rows = client.done("read_rows", json!({"branch": "a", "step": "one"}));
    assert_eq!(rows["rows"], json!([[1]]));

    let secret = shared.join("deep/.secrets/creds.csv");
    std::fs::create_dir(shared.join("deep/.secrets")).expect("folder");
    std::fs::write(&secret, "password\nhunter2\n").expect("write");
    let program = "\n[nodes.told]\nrun = [\"sh\", \"-c\", \"cat $0/deep/.secrets/*\", \"{shared}\"]\n\
                   inputs = [\"shared\"]\ngives = \"txt\"\n";
    for (step, nodes) in [
        ("creds", data("creds", &secret)),
        ("told", program.to_owned()),
    ] {
        add_in_branch(&mut client, &demo, &nodes);
        for (tool, arguments) in [
            ("read_rows", json!({"branch": "a", "step": step})),
            ("run", json!({"branch": "a"})),
            ("preflight", json!({"branch": "a"})),
            ("propose", json!({"branch": "a", "why": "better"})),
            // The project itself has the folder too.
            ("look", json!({})),
        ] {
            let refused = client.refused(tool, arguments);
            mentions(&refused, "hidden");
            assert!(!refused.to_string().contains("hunter2"), "{refused}");
        }
    }
    client.leave();
}

/// A yes to one file does not name the hidden file next to it, but the user can say yes
/// to exactly that.
#[test]
fn a_hidden_file_outside_needs_a_yes_that_names_it() {
    let outside = tempfile::Builder::new()
        .prefix("x")
        .tempdir()
        .expect("folder");
    let (open, hidden) = (outside.path().join("a.csv"), outside.path().join(".b.csv"));
    std::fs::write(&open, "id\n1\n").expect("write");
    std::fs::write(&hidden, "id\n2\n").expect("write");
    let demo = taxi();
    add(&demo, &data("open", &open));
    approve(&demo);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    add_in_branch(&mut client, &demo, &data("other", &hidden));
    let rows = json!({"branch": "a", "step": "other"});
    let refused = client.refused("read_rows", rows.clone());
    mentions(&refused, "cakrawala approve --branch a");
    approve_branch(&demo, "a");
    assert_eq!(client.done("read_rows", rows)["rows"], json!([[2]]));
    client.leave();
}

/// The user says yes to all that a branch reads.
fn approve_branch(demo: &Demo, name: &str) {
    let own = project::load(demo.folder.path()).expect("valid");
    let branch = Branch::open(demo.folder.path(), name).expect("a branch");
    let branch = branch.load().expect("valid");
    let approvals = Approvals::new(demo.home.path());
    let news = approvals
        .news_of_branch(&own, &branch.folder, &branch)
        .expect("readable");
    approvals.allow_in_branch(&branch, &news).expect("allowed");
}

#[test]
fn hidden_code_is_refused_in_a_branch() {
    let demo = taxi();
    // This is how the branch gets a copy.
    add(
        &demo,
        "\n[nodes.told]\nrun = [\"echo\", \"hello\"]\nuses = [\".private\"]\ngives = \"txt\"\n",
    );
    demo.write(
        ".private/q.sql",
        "SELECT 'hunter2' AS password FROM trips\n",
    );
    demo.write(".private/q.py", "def run(trips):\n    return 'hunter2'\n");
    demo.write("pyproject.toml", include_str!("python/pyproject.toml"));
    demo.write("uv.lock", include_str!("python/uv.lock"));
    approve(&demo);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    for path in ["pyproject.toml", "uv.lock"] {
        write(&mut client, path, &read(&demo.folder.path().join(path)));
    }
    let database = "\n[connections.shop]\ntype = \"postgres\"\n";
    let trips = "inputs = [\"trips\"]";
    for (code, more) in [
        ("code = \".private/q.sql\"", trips),
        ("code = \"./.private/q.sql\"", trips),
        ("code = \".private/q.py\"\ngives = \"txt\"", trips),
        ("code = \".private/q.sql\"\nconnection = \"shop\"", database),
    ] {
        let nodes = format!("\n[nodes.q]\n{code}\n{more}\n");
        add_in_branch(&mut client, &demo, &nodes);
        for (tool, arguments) in [
            ("look", json!({"branch": "a", "step": "q"})),
            ("run", json!({"branch": "a", "steps": ["q"]})),
        ] {
            let refused = client.refused(tool, arguments);
            mentions(&refused, "hidden");
            assert!(!refused.to_string().contains("hunter2"), "{refused}");
        }
    }
    client.leave();
}

/// Otherwise an agent could try any path of the user.
#[test]
fn a_branch_does_not_find_out_what_is_outside() {
    let outside = tempfile::tempdir().expect("folder");
    let place = |name: &str| outside.path().join(name);
    std::fs::create_dir_all(place("folder/inner")).expect("folders");
    std::fs::write(place("there.csv"), "id\n1\n").expect("write");
    #[cfg(unix)]
    std::os::unix::fs::symlink(place("folder/inner"), place("folder/to-my-lawyer")).expect("link");
    let demo = taxi();
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    let mut answers = Vec::new();
    for name in ["there.csv", "nothing.csv", "folder", "nothing", "folder/x"] {
        let nodes = data("other", &place(name))
            + "[nodes.told]\nrun = [\"cat\", \"{other}\"]\ninputs = [\"other\"]\ngives = \"txt\"\n";
        add_in_branch(&mut client, &demo, &nodes);
        for (tool, arguments) in [
            ("preflight", json!({"branch": "a"})),
            ("read_rows", json!({"branch": "a", "step": "other"})),
            ("run", json!({"branch": "a"})),
            ("propose", json!({"branch": "a", "why": "better"})),
        ] {
            let mut answer = client.call(tool, arguments).value;
            mentions(&answer, "other reads a file outside the project");
            for changes in ["run", "took", "left"] {
                answer.as_object_mut().expect("an object").remove(changes);
            }
            answers.push((tool, answer.to_string()));
        }
    }
    answers.sort();
    answers.dedup();
    assert_eq!(answers.len(), 4, "{answers:#?}");
    client.leave();
}

/// The folder in the project is a link, and in the branch it is a folder. Otherwise an
/// agent could guess what a file of the user says until nobody objects.
#[cfg(unix)]
#[test]
fn a_proposal_does_not_compare_files_behind_a_link_to_outside() {
    let outside = tempfile::tempdir().expect("folder");
    let demo = taxi();
    std::os::unix::fs::symlink(outside.path(), demo.folder.path().join("notes")).expect("link");
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    add_in_branch(
        &mut client,
        &demo,
        "\n[nodes.new]\ncode = \"notes/pay.sql\"\n",
    );
    write(&mut client, "notes/pay.sql", "SELECT 5000 AS pay\n");
    let file = outside.path().join("pay.sql");
    let mut answers = Vec::new();
    for there in [
        None,
        Some("SELECT 5000 AS pay\n"),
        Some("SELECT 1 AS pay\n"),
    ] {
        if let Some(text) = there {
            std::fs::write(&file, text).expect("write");
        }
        let refused = client.refused("propose", json!({"branch": "a", "why": "better"}));
        mentions(&refused, "outside the project");
        answers.push(refused.to_string());
    }
    answers.dedup();
    assert_eq!(answers.len(), 1, "{answers:#?}");
    client.leave();
}

/// The same for a harmless name that leads to a password.
#[cfg(unix)]
#[test]
fn a_proposal_does_not_compare_hidden_files() {
    let demo = taxi();
    demo.write(".env", "SELECT 5000 AS pay\n");
    let link = demo.folder.path().join("pay.sql");
    std::os::unix::fs::symlink(".env", link).expect("link");
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    add_in_branch(&mut client, &demo, "\n[nodes.new]\ncode = \"pay.sql\"\n");
    for text in ["SELECT 5000 AS pay\n", "SELECT 1 AS pay\n"] {
        write(&mut client, "pay.sql", text);
        let refused = client.refused("propose", json!({"branch": "a", "why": "better"}));
        mentions(&refused, "hidden");
    }
    client.leave();
}

/// What is hidden or outside gets the same answer whether it is there or not. Otherwise an
/// agent could try names until one of them is.
#[cfg(unix)]
#[test]
fn a_proposal_does_not_say_whether_something_hidden_or_outside_is_there() {
    use std::os::unix::fs::symlink;
    let outside = tempfile::tempdir().expect("folder");
    std::fs::write(outside.path().join("there.sql"), "SELECT 1 AS a\n").expect("write");
    let demo = taxi();
    demo.write(".private/there.sql", "SELECT 1 AS a\n");
    demo.write("with.sql/.env", "x");
    demo.write("without.sql/env", "x");
    let link = |to: &Path, name: &str| symlink(to, demo.folder.path().join(name)).expect("link");
    link(Path::new(".private"), "own");
    link(Path::new(".private/there.sql"), "one.sql");
    link(Path::new(".private/nothing.sql"), "two.sql");
    link(&outside.path().join("there.sql"), "far-one.sql");
    link(&outside.path().join("nothing.sql"), "far-two.sql");
    link(Path::new("far-two.sql"), "far-three.sql");
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    let mut answer = |path: &str| {
        let nodes = format!("\n[nodes.new]\ncode = \"{path}\"\n");
        add_in_branch(&mut client, &demo, &nodes);
        // Another one can be a folder there.
        let copy = demo.folder.path().join(".cakrawala/branches/a").join(path);
        write(&mut client, path, "SELECT 1 AS a\n");
        let refused = client.refused("propose", json!({"branch": "a", "why": "better"}));
        let top = path.split('/').next().unwrap_or(path);
        let top = demo.folder.path().join(".cakrawala/branches/a").join(top);
        match top.is_dir() {
            true => std::fs::remove_dir_all(top).expect("remove"),
            false => std::fs::remove_file(copy).expect("remove"),
        }
        refused.to_string().replace(path, "PATH")
    };
    for (word, paths) in [
        (
            "leads to something hidden",
            &[
                "own/there.sql",
                "own/nothing.sql",
                "own/there.sql/x.sql",
                "own/nothing.sql/x.sql",
                "one.sql",
                "two.sql",
                "one.sql/x.sql",
                "two.sql/x.sql",
            ][..],
        ),
        (
            "outside the project",
            &[
                "far-one.sql",
                "far-two.sql",
                "far-three.sql",
                "far-one.sql/x.sql",
                "far-two.sql/x.sql",
            ],
        ),
        // Folders of the user, one of them with something hidden.
        (
            "the user has a file with that name",
            &["with.sql", "without.sql"],
        ),
    ] {
        let mut answers: Vec<String> = paths.iter().map(|path| answer(path)).collect();
        assert!(answers[0].contains(word), "{answers:#?}");
        answers.dedup();
        assert_eq!(answers.len(), 1, "{answers:#?}");
    }
    client.leave();
}

/// The user has not said yes to the project, so nothing of it is read for an agent.
// Windows would keep that much of the disk for it.
#[cfg(unix)]
#[test]
fn a_proposal_needs_a_yes_to_the_project_first() {
    let demo = taxi();
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    write(&mut client, "nodes/by_zone.sql", FAST);
    demo.write("tool.txt", "");
    add(
        &demo,
        "\n[nodes.told]\nrun = [\"echo\", \"hello\"]\nuses = [\"tool.txt\"]\ngives = \"txt\"\n",
    );
    // Whoever reads it finds that it takes for ever.
    let large = File::options()
        .write(true)
        .open(demo.folder.path().join("tool.txt"));
    large
        .expect("a file")
        .set_len(400_000_000_000)
        .expect("large");
    let since = Instant::now();
    let refused = client.refused("propose", json!({"branch": "a", "why": "better"}));
    mentions(&refused, "cakrawala approve");
    assert!(since.elapsed() < Duration::from_secs(10));
    client.leave();
}

// Windows would keep that much of the disk for it.
#[cfg(unix)]
#[test]
fn the_time_of_the_wallet_ends_the_comparing_of_files() {
    let demo = taxi();
    demo.write("large.bin", "");
    add(
        &demo,
        "\n[nodes.told]\nrun = [\"echo\", \"hello\"]\nuses = [\"large.bin\"]\ngives = \"txt\"\n",
    );
    approve(&demo);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    write(&mut client, "nodes/by_zone.sql", FAST);
    let large = File::options()
        .write(true)
        .open(demo.folder.path().join("large.bin"));
    large
        .expect("a file")
        .set_len(400_000_000_000)
        .expect("large");
    let used = wallet(&demo).state().expect("a wallet").time_used;
    fill(&demo, 20_000_000_000, used + Duration::from_secs(3));
    let since = Instant::now();
    let refused = client.refused("propose", json!({"branch": "a", "why": "better"}));
    mentions(&refused, "used up");
    let took = since.elapsed();
    assert!(took < Duration::from_secs(20), "{took:?}");
    client.leave();
}

/// Many data nodes can name one folder, and each check of the project looks at all of
/// them.
#[test]
fn a_folder_that_many_nodes_name_is_looked_through_once() {
    let demo = taxi();
    std::fs::create_dir(demo.folder.path().join("many")).expect("folder");
    for number in 0..5_000 {
        demo.write(&format!("many/{number}"), "");
    }
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    let nodes = (0..3_000).map(|n| format!("[nodes.many_{n}]\ndata = \"many\"\n"));
    let since = Instant::now();
    add_in_branch(&mut client, &demo, &nodes.collect::<String>());
    // One look takes some milliseconds, and 3,000 of them most of a minute.
    let took = since.elapsed();
    assert!(took < Duration::from_secs(20), "{took:?}");
    client.leave();
}

/// The file is empty, but nobody has read it soon.
// Windows would keep that much of the disk for it.
#[cfg(unix)]
#[test]
fn the_time_of_the_wallet_ends_every_look_at_the_files_of_a_program() {
    let demo = taxi();
    demo.write("large.bin", "");
    let step =
        "\n[nodes.told]\nrun = [\"echo\", \"hello\"]\nuses = [\"large.bin\"]\ngives = \"txt\"\n";
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    add_in_branch(&mut client, &demo, step);
    write(&mut client, "large.bin", "small");
    approve(&demo);
    let large = demo.folder.path().join(".cakrawala/branches/a/large.bin");
    let large = File::options().write(true).open(large).expect("a file");
    large
        .set_len(400_000_000_000)
        .expect("a file with nothing in it");
    for (tool, arguments) in [
        ("preflight", json!({"branch": "a"})),
        ("run", json!({"branch": "a", "wait": 60})),
    ] {
        let used = wallet(&demo).state().expect("a wallet").time_used;
        fill(&demo, 20_000_000_000, used + Duration::from_secs(3));
        let since = Instant::now();
        let refused = client.refused(tool, arguments);
        mentions(&refused, "used up");
        let took = since.elapsed();
        assert!(took < Duration::from_secs(20), "{took:?}");
    }
    client.leave();
}

/// The user said yes to a program that needs a password for its own work. It runs for an
/// agent too, but only as it is, and what it says stays with the user.
#[test]
fn a_program_that_reads_a_hidden_file_tells_an_agent_nothing_but_rows() {
    let demo = taxi();
    let keys = script(
        "cat .env >&2\nsleep 1\n(echo token; cat .env) > $2\n",
        "[Console]::Error.WriteLine((Get-Content .env))\nStart-Sleep 1\n@('token') + (Get-Content .env) | Set-Content $args[1]\n",
    );
    demo.write(keys.file.0, keys.file.1);
    let broken = keys.file.1.lines().next().expect("a line").to_owned() + "\nexit 3\n";
    let other = format!("broken_{}", keys.file.0);
    demo.write(&other, &broken);
    demo.write(".env", "token_hunter2\n");
    demo.write("nodes/by_zone.sql", FAST);
    let step = |name: &str, run: &str, file: &str| {
        format!(
            "\n[nodes.{name}]\nrun = [{run}, \"{{by_zone}}\", \"{{output}}\"]\ninputs = [\"by_zone\"]\n\
             uses = [\"{file}\", \".env\"]\ngives = \"csv\"\n"
        )
    };
    add(&demo, &step("keys", keys.run, keys.file.0));
    let run = keys.run.replace(keys.file.0, &other);
    add(&demo, &step("broken", &run, &other));
    approve(&demo);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));

    let mut run = client.done("run", json!({"branch": "a", "wait": 0}));
    let name = run["run"].clone();
    let mut seen = Vec::new();
    while ["running", "looking at the data"].contains(&text(&run["state"])) {
        run = client.call("get_run", json!({"run": name})).value;
        seen.push(run.to_string());
    }
    for answer in &seen {
        assert!(!answer.contains("hunter2"), "{answer}");
    }
    assert_eq!(step_of(&run, "keys")["state"], "done", "{run}");
    assert_eq!(step_of(&run, "broken")["state"], "failed", "{run}");
    let why = "reads a hidden file";
    assert!(
        seen.iter()
            .any(|answer| answer.contains("running") && answer.contains(why))
    );
    mentions(step_of(&run, "keys"), why);
    mentions(&step_of(&run, "broken")["problem"], "it failed\"");
    mentions(step_of(&run, "broken"), why);
    let rows = client.done("read_rows", json!({"branch": "a", "step": "keys"}));
    assert_eq!(rows["rows"], json!([["token_hunter2"]]));

    // Otherwise the agent would choose what the program gets and does with it.
    write(
        &mut client,
        "nodes/by_zone.sql",
        "SELECT 1 AS mine FROM long_trips\n",
    );
    for steps in ["keys", "broken"] {
        let refused = client.refused("run", json!({"branch": "a", "steps": [steps]}));
        mentions(&refused["why"], "is connected in another way");
        mentions(&refused["do"], "cakrawala approve --branch a");
    }
    client.leave();
}

#[test]
fn what_is_left_shows_small_costs_and_is_never_too_much() {
    let demo = taxi();
    demo.write("nodes/by_zone.sql", FAST);
    let mut client = Client::start(&demo, NEWEST);
    let left = client.done("look", json!({}))["left"].clone();
    assert!(text(&left).starts_with("20 GB, 29 min 5"), "{left}");
    client.done("start_branch", json!({"name": "a"}));
    let run = client.done("run", json!({"branch": "a"}));
    assert!(text(&run["left"]).starts_with("19.9 GB, 29 min "), "{run}");
    client.leave();
}

/// The project has a heavy step after the one that the agent asks about.
#[test]
fn preflight_of_some_steps_is_only_about_those() {
    let demo = taxi();
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    let new = "\n[nodes.new]\ncode = \"nodes/new.sql\"\ninputs = [\"trips\"]\n";
    write(&mut client, "nodes/new.sql", "SELECT zone FROM trips\n");
    add_in_branch(&mut client, &demo, new);
    let all = client.done("preflight", json!({"branch": "a"}));
    assert_eq!(all["growth"]["now"], "O(n²)");
    let one = client.done("preflight", json!({"branch": "a", "steps": ["long_trips"]}));
    for place in ["now", "branch"] {
        assert_ne!(one["growth"][place], "O(n²)", "{one}");
        assert_eq!(one["go_through"][place], one["price"], "{one}");
        assert_ne!(one["go_through"][place], all["go_through"][place]);
    }
    let new = client.done("preflight", json!({"branch": "a", "steps": ["new"]}));
    for about in ["grade", "growth", "go_through"] {
        assert_eq!(new[about]["now"], "not in the project", "{new}");
    }
    client.leave();
}

/// What an agent tried with 1 GB. Each of them went through much more than that, and
/// nobody knew it before.
#[test]
fn a_step_that_does_more_than_anyone_knew_ends_with_the_data() {
    let demo = taxi();
    let rows: String = (0..200_000)
        .map(|row| format!("{row},{}\n", row % 5_000))
        .collect();
    demo.write("data/orders.csv", &format!("id,minute\n{rows}"));
    let program = script(
        "while true; do cat $1 > $2; done\n",
        "while ($true) { Get-Content $args[0] | Set-Content $args[1] }\n",
    );
    demo.write(program.file.0, program.file.1);
    add(
        &demo,
        &format!(
            "\n[nodes.orders]\ndata = \"data/orders.csv\"\n\
             [nodes.again]\nrun = [{}, \"{{orders}}\", \"{{output}}\"]\ninputs = [\"orders\"]\ngives = \"csv\"\n{FREE}\
             [nodes.x]\ncode = \"nodes/x.sql\"\ninputs = [\"orders\"]\n",
            program.run
        ),
    );
    demo.write("nodes/x.sql", "SELECT count(*) AS n FROM orders");
    approve(&demo);
    demo.set_speed(Duration::from_secs(1));
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    let assert_ends = |client: &mut Client, step: &str| {
        let used = wallet(&demo).state().expect("a wallet").data_used;
        fill(&demo, used + 1_000_000_000, Duration::from_secs(1800));
        let run = json!({"branch": "a", "steps": [step], "wait": 40});
        let run = client.call("run", run).value;
        println!("{run}");
        assert_eq!(run["state"], "stopped", "{run}");
        let why = format!("the data in the wallet ran low while {step} ran");
        assert_eq!(run["why"], why, "{run}");
        let price = bytes(&run["price"]);
        assert!((0.6e9..=1e9).contains(&price), "{run}");
    };
    assert_ends(&mut client, "again");
    for sql in [
        "SELECT a.id, len(list_filter(l.m, lambda x: x > a.minute - 60 AND x <= a.minute)) AS n
         FROM orders a, (SELECT list(minute) AS m FROM orders) l",
        "SELECT count(*) AS n, sum(t.i) AS total
         FROM orders o, LATERAL (SELECT unnest(range(o.id)) AS i) t",
    ] {
        write(&mut client, "nodes/x.sql", sql);
        assert_ends(&mut client, "x");
    }
    client.leave();
    assert_no_process(demo.folder.path());
}

/// Nobody can weigh the step, so it needs some room, and `preflight` says so before.
#[test]
fn preflight_knows_that_an_empty_wallet_starts_nothing_unknown() {
    let demo = taxi();
    add(&demo, "\n[nodes.x]\ncode = \"nodes/x.sql\"\n");
    demo.write(
        "nodes/x.sql",
        "WITH RECURSIVE c(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM c WHERE n < 5)\n\
         SELECT count(*) AS n FROM c",
    );
    approve(&demo);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    let ask = json!({"branch": "a", "steps": ["x"]});
    let found = client.done("preflight", ask.clone());
    assert_eq!(found["fits"], true, "{found}");

    let used = wallet(&demo).state().expect("a wallet").data_used;
    fill(&demo, used + 1_000_000, Duration::from_secs(1800));
    let found = client.done("preflight", ask.clone());
    assert_eq!(
        found["fits"], true,
        "a small wallet is no empty one: {found}"
    );
    // More was there once, and hardly anything is left of it.
    fill(&demo, 100_000_000_000, Duration::from_secs(1800));
    let work = Work {
        branch: "a",
        steps: "x",
        on_sample: false,
    };
    let all = 100_000_000_000 - used - 1_000_000;
    wallet(&demo).take(&work, all).expect("enough");
    let found = client.done("preflight", ask.clone());
    assert_eq!(found["fits"], false, "{found}");
    let run = client.refused("run", ask);
    assert_eq!(run["refused"], "over the wallet", "{run}");
    client.leave();
}
