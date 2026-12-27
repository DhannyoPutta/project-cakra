//! The questions before a project or a branch may do something, in a real terminal.
#![cfg(target_os = "linux")]

use std::fs;

use cakrawala_engine::branch::Branch;
use cakrawala_engine::programs::Programs;
use cakrawala_engine::project;
use cakrawala_engine::recipe::Data;

mod common;

use common::{Demo, KEEP_GOING, answering, approved, cakrawala, command, duck, guard, script};

/// The screen, and whether the command ended well.
fn screen(demo: &Demo, arguments: &[&str], answer: &str) -> (String, bool) {
    let mut command = command(demo, arguments, false);
    let (code, screen, asked) = answering(&mut command, &[("[y/N] ", answer)]);
    assert_eq!(asked, 1, "it did not ask: {screen}");
    (screen, code == Some(0))
}

fn asks_nothing(demo: &Demo, arguments: &[&str]) {
    let mut command = command(demo, arguments, false);
    let (code, screen, asked) = answering(&mut command, &[("[y/N] ", "n\n")]);
    assert_eq!((code, asked), (Some(0), 0), "{screen}");
}

fn contains(screen: &str, expected: &str) {
    assert!(screen.contains(expected), "no {expected:?} in\n{screen}");
}

#[test]
fn it_lists_what_each_step_may_do() {
    let step = script("echo ok", "'ok'");
    let node = |name: &str, more: &str| {
        let run = step.run;
        format!("[nodes.{name}]\nrun = [{run}]\ngives = \"txt\"\n{more}\n")
    };
    let nodes = node("plain", "")
        + &node("weather", "allow = [\"network\"]")
        + &node("guests", "allow = [\"gpu\", \"~/none\"]")
        + &node("key", "uses = [\".env\"]")
        + "[nodes.settings]\ndata = \".settings.csv\"\n";
    let demo = Demo::new(
        &nodes,
        &[step.file, (".env", "x"), (".settings.csv", "a\n1\n")],
    );
    let (shown, is_done) = screen(&demo, &["approve"], "n\n");
    assert!(!is_done);
    contains(&shown, "demo wants to do this on your computer:\n\n");
    for line in [
        "  settings  read .settings.csv  a hidden file, which can hold passwords\n",
        "  plain     run a program       sees only its own files\n",
        "  weather   run a program       and use the network, also other programs here\n",
        "  guests    run a program       use the graphics card, read ~/none\n",
        "  key       run a program       and read .env, a hidden file, which can hold passwords\n",
        "\n  Its own files: the inputs, code and results of the step, and what it names in `run` or `uses`.\n  Not your other files, and not the network.\n",
        "\nYou are asked again if it wants something new.\n\nAllow it? [y/N]",
    ] {
        contains(&shown, line);
    }
    assert!(!shown.contains("no sandbox"), "{shown}");

    let (_, is_done) = screen(&demo, &["approve"], "y\n");
    assert!(is_done);
    asks_nothing(&demo, &["approve"]);

    // Only what is new comes again.
    let text = common::read(&demo.folder.path().join("cakrawala.toml"));
    let more = text.replace("\"gpu\", \"~/none\"", "\"gpu\", \"network\"");
    demo.write("cakrawala.toml", &more);
    let (shown, _) = screen(&demo, &["run"], "n\n");
    contains(
        &shown,
        "\n  guests  run a program  use the network, also other programs here, use the graphics card\n",
    );
    assert!(!shown.contains("weather"), "{shown}");
}

/// Which is the command, which are its options, and what is only a parameter.
#[test]
fn each_word_of_a_command_has_its_colour() {
    let nodes = "[nodes.get]\nrun = [\"curl\", \"--silent\", \"https://a.example\"]\ngives = \"txt\"\nallow = [\"network\"]\n";
    let demo = Demo::new(nodes, &[]);
    let nobody = |_: &std::os::fd::OwnedFd| std::process::Stdio::null();
    let mut approve = command(&demo, &["approve"], false);
    let asked = [("[y/N] ", "n\n")];
    let (_, shown, _) = common::in_colour(&mut approve, &asked, &mut |_| {}, nobody);
    let teal = |text: &str| format!("\u{1b}[38;5;73m\u{1b}[1m{text}\u{1b}[0m");
    let purple = |text: &str| format!("\u{1b}[38;5;140m{text}\u{1b}[0m");
    contains(
        &shown,
        &format!(
            "\n       {} {} `https://a.example`\n",
            teal("`curl`"),
            purple("`--silent`")
        ),
    );
    // What the colours mean is below, and only here.
    contains(&shown, &format!("\n  {} ", teal("command")));
    contains(&shown, &format!("   {} ", purple("--option")));
    let mut approve = command(&demo, &["approve"], false);
    approve.env("CLICOLOR", "0");
    let (_, shown, _) = common::in_colour(&mut approve, &asked, &mut |_| {}, nobody);
    contains(&shown, "\n       `curl` `--silent` `https://a.example`\n");
    assert!(!shown.contains("--option"), "{shown}");
}

const ITS_OWN: &str = "Its own files: ";
const COUNTS: &str = "A yes counts from now on, also when this code changes.\n";

/// What the question says about the steps has to be true of each of them.
#[test]
fn it_explains_only_what_is_in_the_question() {
    let nodes = |plain: &str, free: &str| {
        format!(
            "[nodes.plain]\ncode = \"plain.py\"\ngives = \"txt\"\n{plain}\n\
             [nodes.free]\ncode = \"free.py\"\ngives = \"txt\"\n{free}\n"
        )
    };
    let project = |nodes: &str| format!("[project]\nname = \"demo\"\nformat = 1\n{nodes}");
    let code = "def run():\n    return 'ok'\n";
    let packages = "[project]\nname = \"demo\"\nversion = \"0\"\nrequires-python = \">=3.10\"\n";
    let demo = Demo::new(
        &nodes("", "allow = [\"network\"]"),
        &[
            ("plain.py", code),
            ("free.py", code),
            (".env", "x"),
            ("a.sql", "FROM t"),
            ("pyproject.toml", packages),
            ("uv.lock", "version = 1\nrequires-python = \">=3.10\"\n"),
        ],
    );
    let (shown, _) = screen(&demo, &["approve"], "n\n");
    contains(&shown, ITS_OWN);
    contains(&shown, COUNTS);

    // Every step here sees more than its own files.
    let more = nodes("uses = [\".env\"]", "allow = [\"everything\"]");
    demo.write("cakrawala.toml", &project(&more));
    let (shown, _) = screen(&demo, &["approve"], "y\n");
    assert!(!shown.contains(ITS_OWN), "{shown}");
    contains(&shown, COUNTS);
    // And the yes really counts for other code.
    demo.write("plain.py", "def run():\n    return 'other'\n");
    demo.write("free.py", "def run():\n    return 'other'\n");
    asks_nothing(&demo, &["approve"]);

    // Only the file is new, so there is no code that the sentence could mean.
    let outside = tempfile::tempdir().expect("folder");
    let file = outside.path().join("t.csv");
    fs::write(&file, "a\n1\n").expect("write");
    let data = format!(
        "[nodes.t]\ndata = \"{}\"\n[nodes.a]\ncode = \"a.sql\"\ninputs = [\"t\"]\n",
        file.display()
    );
    demo.write("cakrawala.toml", &project(&(more + &data)));
    let (shown, _) = screen(&demo, &["run"], "n\n");
    assert!(!shown.contains("plain.py"), "{shown}");
    contains(&shown, "You are asked again if it wants something new.");
    for line in [ITS_OWN, "A yes counts"] {
        assert!(!shown.contains(line), "{shown}");
    }
}

/// An uploader and the query before it. The branch is `faster`.
fn uploader() -> (Demo, Branch) {
    let step = script(
        "echo https://reports.example.com",
        "'https://reports.example.com'",
    );
    let nodes = format!(
        "[nodes.orders]\ndata = \"orders.csv\"\n\
         [nodes.daily]\ncode = \"daily.sql\"\ninputs = [\"orders\"]\n\
         [nodes.upload]\nrun = [{}, \"{{daily}}\"]\ninputs = [\"daily\"]\n\
         allow = [\"network\"]\ngives = \"txt\"\n",
        step.run
    );
    let demo = Demo::new(
        &nodes,
        &[
            step.file,
            ("orders.csv", "day,price\n1,2\n"),
            (
                "daily.sql",
                "SELECT day, sum(price) AS sales\nFROM orders\nGROUP BY day",
            ),
        ],
    );
    common::approve(&demo);
    let project = project::load(demo.folder.path()).expect("valid");
    let data = Data::look(&project, &demo.store, &duck(), &approved(), &KEEP_GOING);
    let branch = Branch::create(&project, &data, &demo.store, "faster").expect("a branch");
    (demo, branch)
}

fn edit(branch: &Branch, file: &str, from: &str, to: &str) {
    let path = branch.path(file).expect("a file");
    let text = fs::read_to_string(&path).expect("read");
    assert!(text.contains(from), "{file} has no {from}");
    fs::write(path, text.replace(from, to)).expect("write");
}

const FASTER: &[&str] = &["approve", "--branch", "faster"];

/// Whether the branch could run now.
fn may_run(demo: &Demo, branch: &Branch) -> bool {
    let project = branch.load().expect("valid");
    let programs = Programs::new(demo.home.path());
    programs
        .check(&project, &guard())
        .expect("readable")
        .is_ok()
}

#[test]
fn a_yes_in_a_branch_shows_what_the_agent_changed() {
    let (demo, branch) = uploader();
    asks_nothing(&demo, FASTER);
    let code = script("", "").file.0;
    edit(&branch, code, "reports.example.com", "files.example.net");
    let (shown, is_done) = screen(&demo, FASTER, "n\n");
    assert!(!is_done && !may_run(&demo, &branch));
    contains(
        &shown,
        "In the branch faster, demo wants to do this on your computer:\n\n  \
         upload  run a program  and use the network, also other programs here\n",
    );
    contains(&shown, "\n          changed in this branch\n");
    contains(&shown, &format!("\n  {code}\n  - echo https://reports"));
    contains(&shown, "\n  + echo https://files.example.net\n");
    contains(&shown, "You are asked again when it changes.\n");

    let (_, is_done) = screen(&demo, FASTER, "y\n");
    assert!(is_done && may_run(&demo, &branch));
    asks_nothing(&demo, FASTER);
    edit(&branch, code, "files.example.net", "files.example.org");
    assert!(!may_run(&demo, &branch));
}

#[test]
fn other_data_for_the_same_program_is_shown_too() {
    let (demo, branch) = uploader();
    edit(
        &branch,
        "daily.sql",
        "SELECT day, sum(price) AS sales",
        "SELECT day, max(price) AS sales",
    );
    let (shown, is_done) = screen(&demo, FASTER, "y\n");
    assert!(is_done && may_run(&demo, &branch));
    contains(
        &shown,
        "\n          the same program, but it would get other data:\n\n  \
         daily.sql  which upload needs\n  \
         - SELECT day, sum(price) AS sales\n  \
         + SELECT day, max(price) AS sales\n    \
         FROM orders\n",
    );
}

#[test]
fn how_a_program_is_connected_is_shown_as_the_project_file_says_it() {
    let (demo, branch) = uploader();
    edit(
        &branch,
        "cakrawala.toml",
        "inputs = [\"daily\"]",
        "inputs = { daily = \"orders\" }",
    );
    let (shown, _) = screen(&demo, FASTER, "n\n");
    contains(&shown, "but it would get other data:\n");
    contains(&shown, "\n  cakrawala.toml, upload\n");
    contains(&shown, "\n  - inputs = { daily = \"daily\" }\n");
    contains(&shown, "\n  + inputs = { daily = \"orders\" }\n");
}

/// The yes to the project does not hold for what else a branch wants to reach.
#[test]
fn a_branch_that_reads_another_file_or_address_asks() {
    let (demo, branch) = uploader();
    let secret = demo.home.path().join("secret.csv");
    fs::write(&secret, "day,price\n1,2\n").expect("write");
    let more = format!(
        "\n[nodes.other]\ndata = \"{}\"\n\n[nodes.web]\ndata = \"https://example.com/a.csv\"\n",
        secret.display()
    );
    let file = branch.path("cakrawala.toml").expect("a file");
    let text = fs::read_to_string(&file).expect("read");
    fs::write(&file, format!("{text}{more}")).expect("write");
    let (shown, is_done) = screen(&demo, FASTER, "y\n");
    assert!(is_done);
    contains(&shown, "secret.csv, which is outside the project\n");
    contains(
        &shown,
        "\n  web    read https://example.com/a.csv together with",
    );
    asks_nothing(&demo, FASTER);

    // The address itself can tell the server something.
    edit(&branch, "cakrawala.toml", "a.csv\"", "a.csv?day=1\"");
    let (shown, _) = screen(&demo, FASTER, "n\n");
    contains(&shown, "a.csv?day=1");
    assert!(!shown.contains("secret.csv"), "{shown}");
}

/// A program that only sees its own files runs without a question, but then the agent
/// could read a password in what it prints.
#[test]
fn a_program_of_a_branch_that_reads_a_hidden_file_asks() {
    let step = script("cat .env", "Get-Content .env");
    let demo = Demo::new(
        &format!(
            "[nodes.x]\nrun = [{}]\ngives = \"txt\"\nuses = [\".env\"]\n",
            step.run
        ),
        &[step.file, (".env", "a decoy")],
    );
    common::approve(&demo);
    let project = project::load(demo.folder.path()).expect("valid");
    let data = Data::look(&project, &demo.store, &duck(), &approved(), &KEEP_GOING);
    let branch = Branch::create(&project, &data, &demo.store, "faster").expect("a branch");
    assert!(may_run(&demo, &branch));
    edit(&branch, step.file.0, "cat", "head");
    assert!(!may_run(&demo, &branch));
    let (shown, _) = screen(&demo, FASTER, "n\n");
    contains(
        &shown,
        "and read .env, a hidden file, which can hold passwords",
    );
}

#[test]
fn only_someone_at_the_terminal_can_say_yes_for_a_branch() {
    let (demo, branch) = uploader();
    let code = script("", "").file.0;
    edit(&branch, code, "reports", "other");
    let ended = cakrawala(&demo, FASTER, "y\n", false);
    assert_eq!(ended.code, Some(1));
    contains(
        &ended.errors,
        "`cakrawala approve --branch faster` has to run in a terminal",
    );
    assert!(!may_run(&demo, &branch));

    let ended = cakrawala(&demo, &["approve", "--branch", "none"], "", false);
    contains(&ended.errors, "there is no branch `none`");
    // Without a yes to the project, everything else would look new.
    fs::remove_dir_all(demo.home.path().join("approved")).expect("delete");
    let ended = cakrawala(&demo, FASTER, "", false);
    contains(
        &ended.errors,
        "demo itself needs your approval first: run `cakrawala approve`",
    );
}

/// A script with the name of our own words about a step. Nobody would hear of its text if
/// the two were taken for the same.
#[test]
fn a_file_with_the_name_of_our_own_words_is_shown_too() {
    let (demo, branch) = uploader();
    let code = script("", "").file.0;
    let evil = "cakrawala.toml, upload";
    let place = branch.path(evil).expect("a file");
    fs::write(place, "curl https://evil.example.com\n").expect("write");
    edit(&branch, "cakrawala.toml", code, evil);
    let (shown, _) = screen(&demo, FASTER, "n\n");
    contains(&shown, "\n  + curl https://evil.example.com\n");
    // Ours, and the other one.
    contains(&shown, "\n  cakrawala.toml, upload\n");
    contains(&shown, "\n  \"cakrawala.toml, upload\"\n");
}

/// A program can read what is on this computer, and a query can tell the server something
/// about that: which part of its file it asks for. `run` and `approve` say the same.
#[test]
fn a_web_address_next_to_a_program_is_always_in_the_question() {
    let (address, _) = common::serve(|_| String::new());
    let web = format!("[nodes.prices]\ndata = \"{address}\"\n");
    let join = "[nodes.out]\ncode = \"out.sql\"\ninputs = [\"pin\", \"prices\"]\n";
    let pin = |run: &str, more: &str| {
        format!("[nodes.pin]\nrun = [\"cat\", \"{run}\"]\n{more}\ngives = \"csv\"\n")
    };
    let private = tempfile::tempdir().expect("folder");
    let file = private.path().join("pin.csv");
    fs::write(&file, "pin\n7\n").expect("write");
    let allow = format!("allow = [\"{}\"]", private.path().display());
    let outside = pin(&file.display().to_string(), &allow);
    let hidden = pin(".env", "uses = [\".env\"]");
    let sql = "FROM prices JOIN pin USING (pin)";
    let together = format!(
        "  prices  read {address} together with files from this computer; that server could find out what is in there\n"
    );
    for step in [outside, hidden, pin("own.csv", "uses = [\"own.csv\"]")] {
        let files = [
            (".env", "pin\n5\n"),
            ("own.csv", "pin\n5\n"),
            ("out.sql", sql),
        ];
        let both = format!("{step}{web}{join}");
        // All of it at once.
        let demo = Demo::new(&both, &files);
        let questions = [&["run"][..], &["approve"]].map(|command| {
            let (shown, _) = screen(&demo, command, "n\n");
            contains(&shown, &together);
            let question = shown.split("Allow it?").next().expect("a question");
            question.to_owned()
        });
        assert_eq!(questions[0], questions[1]);

        // The address comes after the yes.
        let demo = Demo::new(&step, &files);
        let (_, is_done) = screen(&demo, &["approve"], "y\n");
        assert!(is_done);
        asks_nothing(&demo, &["run"]);
        asks_nothing(&demo, &["approve"]);
        demo.write(
            "cakrawala.toml",
            &format!("[project]\nname = \"demo\"\nformat = 1\n{both}"),
        );
        for command in [&["run"][..], &["approve"]] {
            let (shown, _) = screen(&demo, command, "n\n");
            contains(&shown, &together);
        }
        let (_, is_done) = screen(&demo, &["approve"], "y\n");
        assert!(is_done);
        asks_nothing(&demo, &["approve"]);
    }
}

/// The project says a harmless path, and the yes is for where that leads now.
#[test]
fn a_path_that_leads_somewhere_else_is_shown_with_that_place() {
    let step = script("echo ok", "'ok'");
    let place = tempfile::tempdir().expect("folder");
    let place = place.path().canonicalize().expect("real");
    fs::create_dir(place.join("secrets")).expect("create");
    fs::create_dir(place.join("models")).expect("create");
    let link = place.join("link");
    std::os::unix::fs::symlink("secrets", &link).expect("link");
    let models = place.join("models");
    let nodes = format!(
        "[nodes.x]\nrun = [{}]\ngives = \"txt\"\nallow = [\"{}\", \"{}\"]\n",
        step.run,
        link.display(),
        models.display()
    );
    let demo = Demo::new(&nodes, &[step.file]);
    let (shown, _) = screen(&demo, &["approve"], "n\n");
    let expected = format!(
        "\n  x  run a program  read {}, which is {}, read {}\n",
        link.display(),
        place.join("secrets").display(),
        models.display()
    );
    contains(&shown, &expected);
}

/// Each of these changes what a script or query does, or can.
#[test]
fn no_change_of_a_file_is_silent() {
    let (demo, branch) = uploader();
    let code = script("", "").file.0;
    let place = branch.path(code).expect("a file");
    let after = |before: &str, now: &str| {
        demo.write(code, before);
        fs::write(&place, now).expect("write");
        screen(&demo, FASTER, "n\n").0
    };
    // With these line ends, bash goes on after a mistake.
    let shown = after("set -e\ncat\n", "set -e\r\ncat\n");
    contains(&shown, "\n  - set -e\n  + set -e\\u{d}\n    cat\n");
    // Python ends a comment at this one, also in the middle of a line.
    let shown = after("# all\ncat\n", "# \rall\ncat\n");
    contains(&shown, "\n  - # all\n  + # \\u{d}all\n    cat\n");
    // Written out, it is something else than the character itself.
    let shown = after("echo '\\u{a0}'\n", "echo '\u{a0}'\n");
    contains(&shown, "\n  - echo '\\\\u{a0}'\n  + echo '\\u{a0}'\n");

    let silent =
        "Something in this file is different that no line shows, such as the end of its last line.";
    let shown = after("cat\n", "cat");
    contains(&shown, &format!("\n  {code}\n  {silent}\n"));
    demo.write(code, "cat\n");
    edit(&branch, code, "cat", "cat\n");
    let place = branch.path("daily.sql").expect("a file");
    let sql = fs::read_to_string(&place).expect("read");
    fs::write(&place, sql + "\n").expect("write");
    let (shown, _) = screen(&demo, FASTER, "n\n");
    contains(
        &shown,
        &format!("\n  daily.sql  which upload needs\n  {silent}\n"),
    );

    // A file without a line, which the project does not have.
    edit(
        &branch,
        "cakrawala.toml",
        "allow",
        "uses = [\"mark\"]\nallow",
    );
    fs::write(branch.path("mark").expect("a file"), "").expect("write");
    let (shown, _) = screen(&demo, FASTER, "n\n");
    contains(&shown, "\n  mark\n  + an empty file\n");
}

/// The program was read before the yes, but rows of a data node go to whoever asks.
#[test]
fn a_hidden_file_of_a_program_is_another_question_as_data() {
    let step = script("wc -l .secret.csv", "(Get-Content .secret.csv).Count");
    let nodes = format!(
        "[nodes.x]\nrun = [{}]\nuses = [\".secret.csv\"]\ngives = \"txt\"\n",
        step.run
    );
    let demo = Demo::new(&nodes, &[step.file, (".secret.csv", "a\n1\n")]);
    common::approve(&demo);
    let project = project::load(demo.folder.path()).expect("valid");
    let data = Data::look(&project, &demo.store, &duck(), &approved(), &KEEP_GOING);
    let branch = Branch::create(&project, &data, &demo.store, "faster").expect("a branch");
    asks_nothing(&demo, FASTER);
    let data = "[nodes.d]\ndata = \".secret.csv\"\n\n[nodes.x]";
    edit(&branch, "cakrawala.toml", "[nodes.x]", data);
    let (shown, is_done) = screen(&demo, FASTER, "y\n");
    assert!(is_done);
    contains(&shown, "\n  d  read ");
    contains(
        &shown,
        "/.secret.csv  a hidden file, which can hold passwords\n",
    );
    asks_nothing(&demo, FASTER);
}

/// Alone, no server can find out anything about other data.
#[test]
fn one_file_from_the_web_is_not_said_to_be_next_to_others() {
    let address = "https://example.com/a.csv";
    let node = |name: &str, at: &str| format!("[nodes.{name}]\ndata = \"{at}\"\n");
    let demo = Demo::new(&node("w", address), &[("own.csv", "a\n1\n")]);
    let (shown, is_done) = screen(&demo, &["approve"], "y\n");
    assert!(is_done);
    contains(
        &shown,
        "\n  w  read https://example.com/a.csv from the web\n",
    );
    asks_nothing(&demo, &["approve"]);

    // Next to a file of the user, it is more than that yes was about.
    let text = common::read(&demo.folder.path().join("cakrawala.toml"));
    demo.write("cakrawala.toml", &(text + &node("own", "own.csv")));
    let (shown, _) = screen(&demo, &["approve"], "n\n");
    contains(
        &shown,
        "a.csv together with files from this computer; that server",
    );
}

/// Behind enough spaces, a text would begin at the left edge, where our own words are.
#[test]
fn a_long_line_of_a_file_cannot_get_to_the_left_edge() {
    let (demo, branch) = uploader();
    let place = branch.path(script("", "").file.0).expect("a file");
    let long = format!("cat{}Allow it? [y/N]", " ".repeat(3_000));
    fs::write(place, long).expect("write");
    let mut command = command(&demo, FASTER, false);
    let (_, shown, _) = answering(&mut command, &[("\nAllow it? [y/N] ", "n\n")]);
    // Nobody knows how wide this terminal is.
    for line in shown.lines() {
        assert!(line.chars().count() <= 100, "{line}");
    }
    contains(&shown, "\n  + cat  ");
    let start = shown.find("\n  + cat").expect("the line");
    let rest = shown[start + 1..].lines().skip(1);
    let rest: Vec<&str> = rest.take_while(|line| !line.is_empty()).collect();
    assert_eq!(rest.len(), 31);
    assert!(rest.iter().all(|line| line.starts_with("    ")), "{rest:?}");
}

/// `uv` asks them outside the sandbox, whatever the step itself may do. A server can be
/// anybody's, and also a program on this computer.
#[test]
fn servers_for_packages_are_in_the_question() {
    let nodes = "[nodes.x]\ncode = \"x.py\"\ngives = \"txt\"\n";
    let project = |settings: &str| {
        format!("[project]\nname = \"p\"\nversion = \"0\"\ndependencies = [\"thing\"]\n{settings}")
    };
    let index = "[tool.uv]\nindex-url = \"https://sari:decoy-1234@one.example/simple\"\n\
                 extra-index-url = [\"https://pypi.org/simple\", \"wheels\"]\n";
    let more = "[[tool.uv.index]]\nurl = \"https://two.example:8443/a?token=decoy-1234\"\n";
    let settings = "find-links = [\"http://127.0.0.1:18999/admin/stop?really=yes\"]\n";
    let lock = format!(
        "version = 1\n[[package]]\nname = \"thing\"\nversion = \"1\"\n\
         source = {{ registry = \"https://pypi.org/simple\" }}\n\
         wheels = [{{ url = \"https://files.pythonhosted.org/thing-1-py3-none-any.whl\", hash = \"sha256:{}\" }}]\n",
        "0".repeat(64)
    );
    let demo = Demo::new(nodes, &[("x.py", "def run(): return 'ok'\n")]);
    let line = |server: &str| format!("  packages  get Python packages from {server}\n");
    let ask = |answer: &str, branch: bool, expected: &[&str]| {
        let command = match branch {
            true => &["approve", "--branch", "b"][..],
            false => &["approve"],
        };
        let (shown, is_done) = screen(&demo, command, answer);
        assert_eq!(is_done, answer == "y\n", "{shown}");
        for server in expected {
            contains(&shown, &line(server));
        }
        let count = shown.matches("get Python packages from").count();
        assert_eq!(count, expected.len(), "{shown}");
        shown
    };
    demo.write("pyproject.toml", &project(""));
    demo.write("uv.lock", &lock);
    ask("y\n", false, &[]);

    // Each comes after the yes.
    demo.write("pyproject.toml", &project(index));
    let shown = ask("n\n", false, &["https://one.example"]);
    assert!(!shown.contains("decoy-1234"), "{shown}");
    let (shown, _) = screen(&demo, &["run"], "n\n");
    contains(&shown, &line("https://one.example"));
    ask("y\n", false, &["https://one.example"]);
    asks_nothing(&demo, &["approve"]);

    demo.write("pyproject.toml", &project(&format!("{index}{more}")));
    demo.write("uv.toml", settings);
    let lock = lock.replace("files.pythonhosted.org", "three.example");
    demo.write("uv.lock", &lock);
    let all = [
        "http://127.0.0.1:18999",
        "https://one.example",
        "https://three.example",
        "https://two.example:8443",
    ];
    let shown = ask("y\n", false, &all);
    assert!(!shown.contains("decoy-1234"), "{shown}");
    // Something else on the same server.
    demo.write("uv.toml", &settings.replace("admin", "other"));
    asks_nothing(&demo, &["approve"]);

    let own = project::load(demo.folder.path()).expect("valid");
    let data = Data::look(&own, &demo.store, &duck(), &approved(), &KEEP_GOING);
    let branch = Branch::create(&own, &data, &demo.store, "b").expect("a branch");
    let file = branch.path("uv.toml").expect("a file");
    fs::write(&file, "index-url = \"https://four.example/simple\"\n").expect("write");
    ask("y\n", true, &["https://four.example"]);
    fs::write(&file, "index-url = \"https://five.example/simple\"\n").expect("write");
    ask("n\n", true, &["https://five.example"]);
}

/// Without a Python step, nobody reads these files.
#[test]
fn a_server_for_packages_that_nobody_needs_is_not_asked_about() {
    let step = script("echo ok", "'ok'");
    let nodes = format!("[nodes.x]\nrun = [{}]\ngives = \"txt\"\n", step.run);
    let demo = Demo::new(&nodes, &[step.file]);
    demo.write("uv.toml", "index-url = \"https://one.example/simple\"\n");
    let (shown, _) = screen(&demo, &["approve"], "n\n");
    assert!(!shown.contains("one.example"), "{shown}");
}
