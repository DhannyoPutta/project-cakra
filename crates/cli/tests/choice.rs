//! Yes/no choices: only the chosen branch runs.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

mod common;

use cakrawala_engine::clear::Leftovers;
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::project;
use cakrawala_engine::recipe::Data;

use common::{Demo, KEEP_GOING, approved, cakrawala, duck, script, without_times};

/// `ask` decides between `low` and `fine`, and `text` takes the one that ran.
/// Each of them prints its name and `add`, so what ran is easy to see.
fn demo(answer: &str) -> Demo {
    let step = script("echo $1; cat", "$args[0]; $input");
    let run = step.run;
    let nodes = format!(
        "[nodes.t]\ndata = \"t.csv\"\n\
         [nodes.ask]\ncode = \"ask.sql\"\ninputs = [\"t\"]\ngives = \"choice\"\n\
         [nodes.low]\nrun = [{run}, \"low\"]\ngives = \"txt\"\nafter = [\"ask.yes\"]\n\
         [nodes.fine]\nrun = [{run}, \"fine\"]\ngives = \"txt\"\nafter = [\"ask.no\"]\n\
         [nodes.text]\nrun = [{run}, \"text\"]\ninputs = {{ from = [\"low\", \"fine\"] }}\ngives = \"txt\"\n"
    );
    let demo = Demo::new(
        &nodes,
        &[step.file, ("ask.sql", "SELECT min(a) < 10 AS yes FROM t")],
    );
    demo.write("t.csv", answer);
    demo
}

const YES: &str = "a\n1\n";
const NO: &str = "a\n50\n";

/// The state of each step, without how long it took.
fn lines(text: &str) -> BTreeMap<String, String> {
    let lines = without_times(text);
    let steps = lines.lines().filter_map(|line| {
        let (name, rest) = line.strip_prefix("  ")?.split_once(' ')?;
        let words: Vec<&str> = rest.split_whitespace().collect();
        Some((name.to_owned(), words.join(" ")))
    });
    steps.collect()
}

#[track_caller]
fn expect(text: &str, expected: &[(&str, &str)]) {
    let expected = expected
        .iter()
        .map(|(name, state)| ((*name).to_owned(), (*state).to_owned()));
    assert_eq!(lines(text), expected.collect(), "{text}");
}

#[test]
fn only_the_chosen_branch_runs() {
    let demo = demo(YES);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    expect(
        &ended.errors,
        &[
            ("ask", "done TIME said yes"),
            ("low", "done TIME"),
            ("fine", "skipped ask said yes"),
            ("text", "done TIME"),
        ],
    );
    assert!(
        without_times(ended.errors.trim_end()).ends_with("\n\n3 steps done in TIME 1 skipped"),
        "{}",
        ended.errors
    );
    let text = cakrawala(&demo, &["run", "--out", "text"], "", true);
    assert_eq!(text.output, "text\nlow\n");
    expect(
        &text.errors,
        &[
            ("ask", "unchanged said yes"),
            ("low", "unchanged"),
            ("fine", "skipped ask said yes"),
            ("text", "unchanged"),
        ],
    );
}

#[test]
fn only_another_answer_changes_what_comes_after() {
    let demo = demo(NO);
    let first = cakrawala(&demo, &["run", "--out", "text"], "", true);
    assert_eq!(first.output, "text\nfine\n", "{}", first.errors);

    demo.write("t.csv", "a\n60\n");
    let same = cakrawala(&demo, &["run"], "", true);
    let unchanged = [
        ("ask", "done TIME said no"),
        ("low", "skipped ask said no"),
        ("fine", "unchanged"),
        ("text", "unchanged"),
    ];
    expect(&same.errors, &unchanged);

    demo.write("t.csv", YES);
    let other = cakrawala(&demo, &["run", "--out", "text"], "", true);
    assert_eq!(other.output, "text\nlow\n", "{}", other.errors);

    // The results of the first time are still there.
    demo.write("t.csv", "a\n70\n");
    expect(&cakrawala(&demo, &["run"], "", true).errors, &unchanged);
}

#[test]
fn an_answer_that_is_neither_is_not_a_no() {
    let demo = demo(NO);
    for (sql, message) in [
        (
            "SELECT NULL::BOOLEAN AS yes FROM t",
            "the answer is empty (NULL). A choice needs true or false",
        ),
        (
            "SELECT a > 1 AS yes FROM t WHERE false",
            "there is no answer, because no row came out. A choice needs one row",
        ),
        (
            "SELECT true AS yes FROM t UNION ALL SELECT true",
            "there is more than one answer. A choice needs one row",
        ),
        (
            "SELECT 'true' AS word FROM t",
            "a choice needs a column that is true or false, and `word` is VARCHAR",
        ),
        (
            "SELECT true AS a, false AS b FROM t",
            "a choice needs one column that is true or false, and this has 2",
        ),
    ] {
        demo.write("ask.sql", sql);
        let ended = cakrawala(&demo, &["run"], "", true);
        assert_eq!(ended.code, Some(1));
        let expected = format!("ask: ask.sql: {message}\n\n1 step failed, 3 skipped\n");
        assert!(ended.errors.ends_with(&expected), "{}", ended.errors);
        expect(
            ended.errors.split("\n\nask:").next().expect("the steps"),
            &[
                ("ask", "failed TIME"),
                ("low", "skipped needs ask"),
                ("fine", "skipped needs ask"),
                ("text", "skipped needs ask"),
            ],
        );
    }
}

/// `x` answers what it is told to.
fn told(answer: &str, more: &str) -> Demo {
    let step = script("printf \"$1\"", "[Console]::Write($args[0])");
    let nodes = format!(
        "[nodes.x]\nrun = [{}, \"{answer}\"]\ngives = \"choice\"\n{more}",
        step.run
    );
    Demo::new(&nodes, &[step.file])
}

#[test]
fn a_program_answers_with_a_word() {
    for (answer, output) in [("yes", "yes\n"), (" no\\n", "no\n")] {
        let ended = cakrawala(&told(answer, ""), &["run", "--out", "x"], "", true);
        assert_eq!(ended.output, output, "{}", ended.errors);
    }
    let long = format!("yes{}no", " ".repeat(5000));
    for (answer, gave) in [
        ("maybe\\nyes", "`maybe`"),
        ("", "nothing"),
        ("Yes", "`Yes`"),
        ("yes\\nno", "more than the word `yes`"),
        (&long, "more than the word `yes`"),
    ] {
        let ended = cakrawala(&told(answer, ""), &["run", "--out", "x"], "", true);
        assert_eq!((ended.code, &ended.output[..]), (Some(1), ""));
        let expected = format!("a choice has to answer `yes` or `no`, and this gave {gave}\n");
        assert!(ended.errors.contains(&expected), "{}", ended.errors);
    }
}

#[test]
fn a_skipped_result_cannot_be_handed_out() {
    let demo = demo(YES);
    demo.write("old.txt", "old");
    let arguments = ["run", "--out", "fine=old.txt", "--out", "low=new.txt"];
    let ended = cakrawala(&demo, &arguments, "", true);
    assert_eq!(ended.code, Some(1));
    let message = "\nfine has no result to write, because ask said yes\n";
    assert!(ended.errors.ends_with(message), "{}", ended.errors);
    let read = |name| fs::read_to_string(demo.folder.path().join(name)).expect("read");
    assert_eq!(read("old.txt"), "old");
    assert_eq!(read("new.txt").trim(), "low");
}

/// What follows a skipped step is skipped too, for the same reason, and also
/// if it runs inside another one. Whoever only waits for it runs.
#[test]
fn skipping_goes_on_until_the_branches_meet() {
    let step = script("echo $1; cat", "$args[0]; $input");
    let run = step.run;
    let nodes = format!(
        "[nodes.ask]\ncode = \"ask.sql\"\ngives = \"choice\"\n\
         [nodes.inner]\ncode = \"ask.sql\"\ngives = \"choice\"\nafter = [\"ask.yes\"]\n\
         [nodes.a]\nrun = [{run}, \"a\"]\ngives = \"csv\"\nafter = [\"inner.yes\"]\n\
         [nodes.b]\ncode = \"b.sql\"\ninputs = [\"a\"]\n\
         [nodes.c]\ncode = \"c.sql\"\ninputs = [\"b\"]\n\
         [nodes.d]\ncode = \"d.sql\"\nafter = [\"ask.no\"]\n\
         [nodes.meet]\ncode = \"meet.sql\"\ninputs = {{ found = [\"c\", \"d\"] }}\n\
         [nodes.last]\nrun = [{run}, \"last\"]\ngives = \"txt\"\nafter = [\"a\"]\n"
    );
    let demo = Demo::new(
        &nodes,
        &[
            step.file,
            ("ask.sql", "SELECT 1 > 2"),
            ("b.sql", "SELECT * FROM a"),
            ("c.sql", "SELECT 1 AS n FROM b"),
            ("d.sql", "SELECT 2 AS n"),
            ("meet.sql", "SELECT n * 10 AS n FROM found"),
        ],
    );
    let ended = cakrawala(&demo, &["run", "--out", "meet"], "", true);
    assert_eq!(ended.output, "n\n20\n", "{}", ended.errors);
    let ended = cakrawala(&demo, &["run"], "", true);
    expect(
        &ended.errors,
        &[
            ("ask", "unchanged said no"),
            ("inner", "skipped ask said no"),
            ("a", "skipped ask said no"),
            ("c", "skipped ask said no"),
            ("d", "unchanged"),
            ("meet", "unchanged"),
            ("last", "done TIME"),
        ],
    );
    let status = cakrawala(&demo, &["status"], "", true).output;
    assert!(
        status.contains("  c      skipped     ask said no\n"),
        "{status}"
    );
}

/// The project file does not show that, because the answers may never be the
/// same.
#[test]
fn two_sources_that_both_ran_are_an_error() {
    let demo = Demo::new(
        "[nodes.p]\ncode = \"yes.sql\"\ngives = \"choice\"\n\
         [nodes.q]\ncode = \"yes.sql\"\ngives = \"choice\"\n\
         [nodes.a]\ncode = \"n.sql\"\nafter = [\"p.yes\"]\n\
         [nodes.b]\ncode = \"n.sql\"\nafter = [\"q.yes\"]\n\
         [nodes.x]\ncode = \"x.sql\"\ninputs = { n = [\"a\", \"b\"] }\n",
        &[
            ("yes.sql", "SELECT true"),
            ("n.sql", "SELECT 1 AS n"),
            ("x.sql", "FROM n"),
        ],
    );
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(1));
    let message = "its input `n` gets two results, because both `a` and `b` run\n";
    assert!(
        ended.errors.contains(&format!("x: {message}")),
        "{}",
        ended.errors
    );
    let status = cakrawala(&demo, &["status"], "", true).output;
    assert!(
        status.contains(&format!("x  cannot run  {message}")),
        "{status}"
    );
}

/// The end must not depend on which of two steps is faster.
#[test]
fn a_failure_does_not_matter_to_a_branch_that_is_left_out() {
    let step = script(
        "if [ $1 = no ]; then sleep 1; echo no; else exit 3; fi",
        "if ($args[0] -eq 'no') { Start-Sleep 1; 'no' } else { exit 3 }",
    );
    let run = step.run;
    let nodes = format!(
        "[nodes.bad]\nrun = [{run}, \"bad\"]\ngives = \"csv\"\n\
         [nodes.slow]\nrun = [{run}, \"no\"]\ngives = \"choice\"\n\
         [nodes.a]\ncode = \"a.sql\"\ninputs = [\"bad\"]\nafter = [\"slow.yes\"]\n\
         [nodes.b]\ncode = \"b.sql\"\nafter = [\"slow.no\"]\n\
         [nodes.x]\ncode = \"x.sql\"\ninputs = {{ n = [\"a\", \"b\"] }}\n"
    );
    let demo = Demo::new(
        &nodes,
        &[
            step.file,
            ("a.sql", "FROM bad"),
            ("b.sql", "SELECT 1 AS n"),
            ("x.sql", "FROM n"),
        ],
    );
    let ended = cakrawala(&demo, &["run"], "", true);
    let steps = ended.errors.split("\n\nbad:").next().expect("the steps");
    expect(
        steps,
        &[
            ("bad", "failed TIME"),
            ("slow", "done TIME said no"),
            ("a", "skipped slow said no"),
            ("b", "done TIME"),
            ("x", "done TIME"),
        ],
    );
}

#[test]
fn status_follows_the_answers() {
    let demo = demo(YES);
    let ask = |arguments: &[&str]| {
        let ended = cakrawala(&demo, arguments, "", true);
        assert_eq!(ended.code, Some(0), "{}", ended.errors);
        // Without the moment and how long it took.
        let line = |line: &str| line.split("today").next().unwrap_or_default().to_owned();
        ended
            .output
            .lines()
            .map(line)
            .collect::<Vec<_>>()
            .join("\n")
    };
    expect(
        &ask(&["status"]),
        &[
            ("ask", "would run has not run yet"),
            ("low", "may run if ask says yes"),
            ("fine", "may run if ask says no"),
            ("text", "would run has not run yet"),
        ],
    );
    assert_eq!(
        ask(&["why", "low"]),
        "Only if ask says yes: low would run, because it has not finished a run yet"
    );
    ask(&["run"]);
    expect(
        &ask(&["status"]),
        &[
            ("ask", "up to date said yes,"),
            ("low", "up to date"),
            ("fine", "skipped ask said yes"),
            ("text", "up to date"),
        ],
    );
    assert_eq!(
        ask(&["why", "fine"]),
        "fine is skipped, because ask said yes, "
    );
    let why = cakrawala(&demo, &["why", "ask"], "", true).output;
    assert!(why.ends_with(". It said yes\n"), "{why}");

    demo.write("t.csv", NO);
    expect(
        &ask(&["status"]),
        &[
            ("ask", "would run input `t` changed"),
            // Its result is there, whether or not it is needed.
            ("low", "up to date"),
            ("fine", "may run if ask says no"),
            ("text", "may run if a result of fine or low changes"),
        ],
    );
}

#[test]
fn clear_keeps_the_branch_that_was_not_chosen_this_time() {
    let demo = demo(YES);
    cakrawala(&demo, &["run"], "", true);
    demo.write("t.csv", NO);
    cakrawala(&demo, &["run"], "", true);
    // Something that really is not needed any more.
    demo.write(".cakrawala/results/old.txt", "old");
    let project = project::load(demo.folder.path()).expect("valid");
    let ledger = Ledger::open(&demo.store).expect("ledger");
    let data = Data::look(&project, &demo.store, &duck(), &approved(), &KEEP_GOING);
    let found = Leftovers::find(&project, &data, &demo.store, &ledger).expect("readable");
    found.delete(&found).expect("deleted");
    demo.write("t.csv", YES);
    let again = cakrawala(&demo, &["run"], "", true);
    expect(
        &again.errors,
        &[
            // Its old data is gone.
            ("ask", "done TIME said yes"),
            ("low", "unchanged"),
            ("fine", "skipped ask said yes"),
            ("text", "unchanged"),
        ],
    );
    assert!(
        !demo
            .folder
            .path()
            .join(".cakrawala/results/old.txt")
            .exists()
    );
}

#[test]
fn check_shows_the_branches() {
    let demo = demo(YES);
    let printed = cakrawala(&demo, &["check"], "", true).output;
    for line in [
        "  ask   sql     ask.sql  <- t  -> yes or no\n",
        " low  only if ask says yes\n",
        " fine  only if ask says no\n",
        " text  <- low or fine\n",
    ] {
        assert!(printed.contains(line), "{line}{printed}");
    }
}

#[test]
fn the_restock_example_runs() {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/restock");
    let demo = Demo::new("", &[]);
    for file in [
        "cakrawala.toml",
        "pyproject.toml",
        "uv.lock",
        "data/stock.csv",
        "nodes/low_stock.sql",
        "nodes/order_list.py",
        "nodes/all_good.py",
        "nodes/message.py",
    ] {
        demo.write(file, &fs::read_to_string(from.join(file)).expect("read"));
    }
    let message = || {
        let ended = cakrawala(&demo, &["run", "--out", "message"], "", true);
        assert_eq!(ended.code, Some(0), "{}", ended.errors);
        ended.output
    };
    assert_eq!(message(), "Good morning!\n\nPlease order milk and sugar.\n");
    demo.write("data/stock.csv", "item,cups_left\nmilk,40\nsugar,80\n");
    assert_eq!(message(), "Good morning!\n\nNothing to order today.\n");
}

/// `meet` reads the SQL of the branch that ran.
fn sql(more: &str, files: &[(&str, &str)]) -> Demo {
    let demo = Demo::new(
        &format!(
            "[nodes.t]\ndata = \"t.csv\"\n\
             [nodes.ask]\ncode = \"ask.sql\"\ninputs = [\"t\"]\ngives = \"choice\"\n\
             [nodes.a]\ncode = \"a.sql\"\nafter = [\"ask.yes\"]\n\
             [nodes.b]\ncode = \"b.sql\"\nafter = [\"ask.no\"]\n\
             [nodes.meet]\ncode = \"meet.sql\"\ninputs = {{ found = [\"a\", \"b\"] }}\n{more}"
        ),
        &[
            ("t.csv", YES),
            ("ask.sql", "SELECT min(a) < 10 AS yes FROM t"),
            ("a.sql", "SELECT 1 AS n"),
            ("b.sql", "SELECT 2 AS n"),
            ("meet.sql", "SELECT n FROM found"),
        ],
    );
    for (path, content) in files {
        demo.write(path, content);
    }
    demo
}

#[test]
fn why_does_not_blame_a_file_that_stayed_the_same() {
    let demo = sql(
        "[nodes.last]\ncode = \"last.sql\"\ninputs = [\"meet\"]\n",
        &[("last.sql", "SELECT n FROM meet")],
    );
    cakrawala(&demo, &["run"], "", true);
    demo.write("t.csv", NO);
    cakrawala(&demo, &["run", "--out", "b"], "", true);
    let why = cakrawala(&demo, &["why", "last"], "", true).output;
    assert!(
        why.contains("  input `meet`     changed, because\n    input `found`  comes from b now\n"),
        "{why}"
    );
    assert!(!why.contains("b.sql"), "{why}");
}

/// Both of its sources need the first answer.
#[test]
fn status_knows_what_two_branches_have_in_common() {
    let demo = sql(
        "[nodes.first]\ncode = \"first.sql\"\ngives = \"choice\"\n",
        &[("first.sql", "SELECT true")],
    );
    let path = demo.folder.path().join("cakrawala.toml");
    let text = fs::read_to_string(path).expect("read");
    let changed = text.replace(
        "gives = \"choice\"\n[nodes.a]",
        "gives = \"choice\"\nafter = [\"first.yes\"]\n[nodes.a]",
    );
    assert_ne!(text, changed);
    demo.write("cakrawala.toml", &changed);
    let status = cakrawala(&demo, &["status"], "", true).output;
    expect(
        &status,
        &[
            ("first", "would run has not run yet"),
            ("ask", "may run if first says yes"),
            ("a", "may run if first says yes and ask says yes"),
            ("b", "may run if first says yes and ask says no"),
            ("meet", "may run if first says yes"),
        ],
    );
}

/// The program of `x` is not needed if the answer is no.
#[test]
fn a_branch_that_cannot_run_does_not_hide_the_other() {
    let demo = Demo::new(
        "[nodes.ask]\ncode = \"ask.sql\"\ngives = \"choice\"\n\
         [nodes.x]\nrun = [\"no-such-program\"]\ngives = \"csv\"\nafter = [\"ask.yes\"]\n\
         [nodes.y]\ncode = \"y.sql\"\nafter = [\"ask.no\"]\n\
         [nodes.meet]\ncode = \"meet.sql\"\ninputs = { found = [\"x\", \"y\"] }\n",
        &[
            ("ask.sql", "SELECT false"),
            ("y.sql", "SELECT 2 AS n"),
            ("meet.sql", "SELECT n FROM found"),
        ],
    );
    let status = cakrawala(&demo, &["status"], "", true).output;
    assert!(
        status.contains("meet  would run   has not run yet"),
        "{status}"
    );
    let ended = cakrawala(&demo, &["run", "--out", "meet"], "", true);
    assert_eq!(ended.output, "n\n2\n", "{}", ended.errors);
}

#[test]
fn a_mistake_can_come_from_a_step_inside_the_choice() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n\
         [nodes.clean]\ncode = \"clean.sql\"\ninputs = [\"t\"]\n\
         [nodes.ask]\ncode = \"ask.sql\"\ninputs = [\"clean\"]\ngives = \"choice\"\n",
        &[
            ("t.csv", "a\nword\n"),
            ("clean.sql", "SELECT a::INT AS n FROM t"),
            ("ask.sql", "SELECT max(n) > 5 AS yes FROM clean"),
        ],
    );
    let ended = cakrawala(&demo, &["run"], "", true);
    let message = "This can also come from `clean`: they run inside this step";
    assert!(ended.errors.contains(message), "{}", ended.errors);
}

/// A project can come with results that somebody changed.
#[test]
fn a_saved_result_of_another_kind_does_not_count() {
    for (name, kind) in [("ask", "choice"), ("a", "table")] {
        let demo = sql("", &[]);
        cakrawala(&demo, &["run"], "", true);
        let folder = demo.folder.path().join(".cakrawala");
        let is_changed = |path: &Path| {
            let text = fs::read_to_string(path).expect("read");
            let own = format!("\"kind\": \"{kind}\"");
            let code = if name == "a" { "\"sql\"" } else { "\"choice\"" };
            if !text.contains(&own) || !text.contains(code) {
                return false;
            }
            fs::write(path, text.replace(&own, "\"kind\": \"value\"")).expect("write");
            true
        };
        let keys = fs::read_dir(folder.join("keys")).expect("folder");
        let changed = keys.filter(|key| is_changed(&key.as_ref().expect("key").path()));
        assert!(changed.count() > 0);
        // A value is saved with an ending, and a table is not.
        for result in fs::read_dir(folder.join("results")).expect("folder") {
            let path = result.expect("result").path();
            if path.extension().is_none() {
                fs::copy(&path, path.with_extension("txt")).expect("copy");
            }
        }
        let ended = cakrawala(&demo, &["run", "--out", "a"], "", true);
        assert_eq!(ended.output, "n\n1\n", "{name}: {}", ended.errors);
    }
}

/// The program may have put another name of a user's file in that place.
#[cfg(unix)]
#[test]
fn an_answer_never_changes_a_file_of_the_user() {
    let step = script("ln mine.txt \"$1\"", "");
    let nodes = format!(
        "[nodes.x]\nrun = [{}, \"{{output}}\"]\ngives = \"choice\"\n",
        step.run
    );
    let demo = Demo::new(&nodes, &[step.file, ("mine.txt", "yes\n")]);
    let ended = cakrawala(&demo, &["run", "--out", "x"], "", true);
    assert_eq!(ended.output, "yes\n", "{}", ended.errors);
    let mine = fs::read_to_string(demo.folder.path().join("mine.txt")).expect("read");
    assert_eq!(mine, "yes\n");
}
