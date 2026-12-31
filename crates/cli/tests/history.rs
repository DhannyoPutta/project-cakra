//! What is kept of a project when it runs, for looking back later.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use cakrawala_engine::complexity::Grade;
use cakrawala_engine::ledger::{How, Ledger};
use rusqlite::Connection;
use serde_json::Value;

mod common;

#[cfg(unix)]
use common::FREE;
use common::{Demo, cakrawala};

const MANIFEST: &str = "[nodes.start]\ndata = \"start.csv\"\n\
                        [nodes.x]\ncode = \"nodes/x.sql\"\ninputs = [\"start\"]\n";

fn small() -> Demo {
    Demo::new(
        MANIFEST,
        &[
            ("start.csv", "a\n1\n"),
            ("nodes/x.sql", "SELECT a FROM start"),
        ],
    )
}

fn run(demo: &Demo) {
    let ended = cakrawala(demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
}

/// The version of the project of each run, in the order in which steps ran.
fn versions(demo: &Demo) -> Vec<Option<String>> {
    let db = Connection::open(demo.folder.path().join(".cakrawala/ledger.db")).expect("ledger");
    let mut runs = db
        .prepare("SELECT project FROM runs ORDER BY id")
        .expect("runs");
    let found = runs.query_map([], |row| row.get(0)).expect("runs");
    found.map(|version| version.expect("a version")).collect()
}

fn list(demo: &Demo, folder: &str) -> Vec<PathBuf> {
    let folder = demo.folder.path().join(".cakrawala/history").join(folder);
    let entries = fs::read_dir(folder).into_iter().flatten();
    entries.map(|entry| entry.expect("entry").path()).collect()
}

/// The texts of a version by the names of the files, and what was left out.
fn read(demo: &Demo, version: &str) -> (BTreeMap<String, String>, Value) {
    let history = demo.folder.path().join(".cakrawala/history");
    let file = history.join("projects").join(format!("{version}.json"));
    let bytes = fs::read(file).expect("the version");
    assert_eq!(blake3::hash(&bytes).to_string(), version);
    let kept: Value = serde_json::from_slice(&bytes).expect("JSON");
    assert_eq!(kept["format"], 1);
    let files = kept["files"].as_object().expect("files").iter();
    let texts = files.map(|(name, hash)| {
        let hash = hash.as_str().expect("a hash");
        let text = fs::read(history.join("files").join(hash)).expect("the text");
        assert_eq!(blake3::hash(&text).to_string(), hash);
        (name.clone(), String::from_utf8(text).expect("text"))
    });
    (texts.collect(), kept["left_out"].clone())
}

/// What is in the file of a wire does not matter here.
const COLOUR: &str = "from = \"start.output\"\ncolour = \"teal\"\n";

#[test]
fn each_run_remembers_the_project_and_the_same_is_kept_once() {
    let demo = small();
    run(&demo);
    // Nothing runs, so nothing is noted.
    run(&demo);
    demo.write("nodes/x.sql", "SELECT a + 1 AS a FROM start");
    demo.write("layout/x.toml", "after = \"start\"\nby = [4, 0]\n");
    demo.write("layout/README.md", "not a place");
    demo.write("views/week.toml", "title = \"This week\"\n");
    demo.write("views/README.md", "no view");
    demo.write("charts/sum.toml", "value = \"x\"\n");
    demo.write("layout/chart-sum.toml", "after = \"x\"\nby = [2, 0]\n");
    // Of a wire that is there, of one that is not, and of the one to the chart.
    demo.write("layout/wire-x-start-start-output.toml", COLOUR);
    demo.write("layout/wire-x-start-other-output.toml", COLOUR);
    demo.write("layout/wire-chart-sum--x-output.toml", COLOUR);
    demo.write("stories/x.md", "One more than `start`.\n");
    demo.write("stories/README.md", "no story");
    run(&demo);
    demo.write("nodes/x.sql", "SELECT broken FROM start");
    assert_ne!(cakrawala(&demo, &["run"], "", true).code, Some(0));

    let versions = versions(&demo);
    let version = |at: usize| read(&demo, versions[at].as_deref().expect("kept"));
    let (first, left_out) = version(0);
    assert_eq!(
        first.keys().collect::<Vec<_>>(),
        ["cakrawala.toml", "nodes/x.sql"]
    );
    assert!(first["cakrawala.toml"].contains(MANIFEST));
    assert_eq!(first["nodes/x.sql"], "SELECT a FROM start");
    assert_eq!(left_out, Value::Null);
    let (second, _) = version(1);
    assert_eq!(second["nodes/x.sql"], "SELECT a + 1 AS a FROM start");
    assert_eq!(second["layout/x.toml"], "after = \"start\"\nby = [4, 0]\n");
    assert_eq!(second["views/week.toml"], "title = \"This week\"\n");
    assert_eq!(second["stories/x.md"], "One more than `start`.\n");
    assert_eq!(second["charts/sum.toml"], "value = \"x\"\n");
    assert_eq!(
        second["layout/chart-sum.toml"],
        "after = \"x\"\nby = [2, 0]\n"
    );
    assert_eq!(second["layout/wire-x-start-start-output.toml"], COLOUR);
    assert_eq!(second["layout/wire-chart-sum--x-output.toml"], COLOUR);
    assert_eq!(second.len(), 9);
    // A run that failed counts too, and nothing else is there.
    let (third, _) = version(2);
    assert_eq!(third["nodes/x.sql"], "SELECT broken FROM start");
    assert_eq!(versions.len(), 3);
    assert_eq!(list(&demo, "projects").len(), 3);
    assert_eq!(list(&demo, "files").len(), 10);
}

/// Two steps after each other, and one that needs neither.
fn three() -> Demo {
    Demo::new(
        "[nodes.start]\ndata = \"start.csv\"\n\
         [nodes.x]\ncode = \"x.sql\"\ninputs = [\"start\"]\nsave = true\n\
         [nodes.y]\ncode = \"y.sql\"\ninputs = [\"x\"]\n\
         [nodes.z]\ncode = \"z.sql\"\ninputs = [\"start\"]\n",
        &[
            ("start.csv", "a\n1\n"),
            ("x.sql", "SELECT a FROM start"),
            ("y.sql", "SELECT a FROM x"),
            ("z.sql", "SELECT a * 5 AS a FROM start"),
        ],
    )
}

fn ledger(demo: &Demo) -> Ledger {
    Ledger::open(&demo.store).expect("a ledger")
}

/// How each step stood at the end of this run, and its key.
fn stood(demo: &Demo, past: i64) -> BTreeMap<String, (How, String)> {
    let steps = ledger(demo).past_steps(past).expect("steps").into_iter();
    steps
        .map(|step| (step.node, (step.how, step.key)))
        .collect()
}

fn hows(demo: &Demo, past: i64) -> Vec<(String, How)> {
    let steps = stood(demo, past).into_iter();
    steps.map(|(step, (how, _))| (step, how)).collect()
}

fn all(found: [How; 4]) -> Vec<(String, How)> {
    let steps = ["start", "x", "y", "z"].map(str::to_owned);
    steps.into_iter().zip(found).collect()
}

#[test]
fn a_run_knows_what_every_step_had_at_its_end() {
    let demo = three();
    // The other steps never ran.
    let ended = cakrawala(&demo, &["run", "--out", "y=y.csv"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    run(&demo);
    // Nothing runs, so it is no run.
    run(&demo);
    demo.write("x.sql", "SELECT a + 1 AS a FROM start");
    demo.write("z.sql", "SELECT a + 2 AS a FROM start");
    let ended = cakrawala(&demo, &["run", "--out", "y=y.csv"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    demo.write("x.sql", "SELECT broken FROM start");
    assert_ne!(cakrawala(&demo, &["run"], "", true).code, Some(0));

    let pasts = ledger(&demo).pasts(None, 10).expect("runs");
    assert_eq!(
        pasts.iter().map(|past| past.id).collect::<Vec<_>>(),
        [4, 3, 2, 1]
    );
    assert!(pasts.iter().all(|past| past.took.is_some() && !past.given));
    assert!(
        pasts
            .iter()
            .all(|past| past.grade == Some(Grade::Light) && past.before.is_none())
    );
    assert_eq!(
        hows(&demo, 1),
        all([How::Read, How::Done, How::Done, How::Never])
    );
    assert_eq!(
        hows(&demo, 2),
        all([How::Read, How::Same, How::Same, How::Done])
    );
    // Its query was changed, and this run was not about it.
    assert_eq!(
        hows(&demo, 3),
        all([How::Read, How::Done, How::Done, How::Earlier])
    );
    assert_eq!(stood(&demo, 3)["z"].1, stood(&demo, 2)["z"].1);
    assert_eq!(
        hows(&demo, 4),
        all([How::Read, How::Failed, How::Skipped, How::Done])
    );
    let steps = ledger(&demo).past_steps(4).expect("steps");
    let step = |name: &str| steps.iter().find(|step| step.node == name).expect("a step");
    assert_eq!(step("y").more, "x");
    let (_, _, why) = step("x").ran.as_ref().expect("it ran");
    assert!(why.contains("broken"), "{why}");
    let page = ledger(&demo).pasts(Some(3), 1).expect("runs");
    assert_eq!(page.iter().map(|past| past.id).collect::<Vec<_>>(), [2]);
}

/// Such as after a power failure.
#[test]
fn a_run_that_broke_off_still_knows_the_steps_that_ended() {
    let demo = three();
    run(&demo);
    let db = Connection::open(demo.folder.path().join(".cakrawala/ledger.db")).expect("ledger");
    db.execute_batch("DELETE FROM past_steps; UPDATE past SET seconds = NULL;")
        .expect("change");
    assert_eq!(ledger(&demo).pasts(None, 1).expect("runs")[0].took, None);
    assert_eq!(
        hows(&demo, 1),
        all([How::Read, How::Done, How::Done, How::Done])[1..]
    );
}

#[test]
fn a_run_can_get_a_star() {
    let demo = small();
    run(&demo);
    let mut ledger = ledger(&demo);
    let star = |ledger: &Ledger| ledger.past(1).expect("read").expect("a run").has_star;
    assert!(!star(&ledger));
    assert!(ledger.star(1, true).expect("write"));
    assert!(star(&ledger));
    assert!(ledger.star(1, false).expect("write"));
    assert!(!star(&ledger));
    assert!(!ledger.star(2, true).expect("write"));
}

#[cfg(unix)]
#[test]
fn data_and_what_is_hidden_or_outside_is_not_kept() {
    use std::os::unix::fs::symlink;
    let demo = Demo::new(
        &format!(
            "[nodes.start]\ndata = \"start.js\"\n[nodes.x]\n{FREE}run = [\"bash\", \"x.sh\"]\ngives = \"csv\"\n\
             uses = [\"lib\", \".env\", \"places.csv\", \"away.py\", \"secret.py\", \"start.js\"]\n"
        ),
        &[
            ("x.sh", "echo a; echo 1"),
            ("lib/a.py", "a = 1\n"),
            ("lib/deep/b.py", "b = 1\n"),
            ("lib/.token", "SECRET"),
            ("lib/model.bin", "SECRET"),
            (".env", "SECRET"),
            ("places.csv", "SECRET\n"),
            // This ends like code, but another node says that it is data.
            ("start.js", "SECRET"),
        ],
    );
    let outside = tempfile::tempdir().expect("folder");
    fs::write(outside.path().join("away.py"), "SECRET").expect("write");
    symlink(
        outside.path().join("away.py"),
        demo.folder.path().join("away.py"),
    )
    .expect("link");
    symlink(
        outside.path().join("away.py"),
        demo.folder.path().join("lib/linked.py"),
    )
    .expect("link");
    symlink("../places.csv", demo.folder.path().join("lib/renamed.py")).expect("link");
    symlink(".env", demo.folder.path().join("secret.py")).expect("link");
    run(&demo);
    let version = versions(&demo).remove(0).expect("kept");
    let (texts, left_out) = read(&demo, &version);
    assert_eq!(
        texts.keys().collect::<Vec<_>>(),
        ["cakrawala.toml", "lib/a.py", "lib/deep/b.py", "x.sh"]
    );
    assert_eq!(
        left_out,
        serde_json::json!([
            ".env",
            "away.py",
            "lib/.token",
            "lib/linked.py",
            "lib/model.bin",
            "lib/renamed.py",
            "places.csv",
            "secret.py",
            "start.js"
        ])
    );
    for file in list(&demo, "files") {
        let text = fs::read_to_string(file).expect("text");
        assert!(
            !text.contains("SECRET") || text.contains("[nodes.x]"),
            "{text}"
        );
    }
}

/// They explain a run and have no part in it.
#[cfg(unix)]
#[test]
fn a_story_or_a_view_that_nobody_can_read_keeps_no_run_out_of_the_history() {
    use std::os::unix::fs::PermissionsExt;
    let demo = small();
    demo.write("stories/x.md", "Mine.");
    demo.write("views/week.toml", "title = \"Week\"\n");
    for name in ["stories/x.md", "views/week.toml"] {
        let path = demo.folder.path().join(name);
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).expect("closed");
    }
    run(&demo);
    let version = versions(&demo).pop().flatten().expect("a version");
    let (texts, left_out) = read(&demo, &version);
    assert!(texts.contains_key("nodes/x.sql"));
    assert_eq!(
        left_out,
        serde_json::json!(["stories/x.md", "views/week.toml"])
    );
}

/// A project can come with this folder already in it.
#[test]
fn what_is_wrong_under_the_right_name_is_replaced() {
    let demo = small();
    run(&demo);
    let version = versions(&demo).remove(0).expect("kept");
    for file in list(&demo, "files") {
        let length = fs::metadata(&file).expect("there").len();
        fs::write(&file, "x".repeat(length.try_into().expect("small"))).expect("write");
    }
    fs::remove_file(demo.folder.path().join(".cakrawala/ledger.db")).expect("delete");
    fs::remove_dir_all(demo.folder.path().join(".cakrawala/keys")).expect("delete");
    run(&demo);
    assert_eq!(versions(&demo), [Some(version.clone())]);
    // It compares every hash.
    read(&demo, &version);
}

/// Losing the history is no reason not to run, but it is said.
#[cfg(unix)]
#[test]
fn nothing_is_written_through_a_link() {
    let demo = small();
    run(&demo);
    let outside = tempfile::tempdir().expect("folder");
    let history = demo.folder.path().join(".cakrawala/history");
    fs::remove_dir_all(&history).expect("delete");
    std::os::unix::fs::symlink(outside.path(), &history).expect("link");
    demo.write("nodes/x.sql", "SELECT 2 AS a FROM start");
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    assert!(ended.errors.contains("is a link"), "{}", ended.errors);
    // `why` knows everything all the same.
    assert!(!ended.errors.contains("ledger"), "{}", ended.errors);
    assert_eq!(fs::read_dir(outside.path()).expect("folder").count(), 0);
    assert_eq!(versions(&demo)[1], None);
}

#[cfg(unix)]
#[test]
fn the_history_goes_only_after_a_yes_of_its_own() {
    let demo = small();
    run(&demo);
    demo.write("nodes/x.sql", "SELECT a + 1 AS a FROM start");
    run(&demo);
    let yes = |words: &[&str], question: &str| {
        let (code, screen) = common::in_a_terminal(&demo, words, &[(question, "y\n")]);
        assert_eq!(code, Some(0), "{screen}");
    };
    yes(&["clear"], "Delete the first list? [y/N] ");
    assert_eq!(list(&demo, "projects").len(), 2);
    let shown = cakrawala(&demo, &["clear", "--history"], "y\n", true);
    assert_eq!(shown.code, Some(1));
    assert!(shown.errors.contains("clear --history"), "{}", shown.errors);
    assert_eq!(list(&demo, "projects").len(), 2);
    let versions = "2 versions of the project";
    assert!(shown.output.contains(versions), "{}", shown.output);
    yes(&["clear", "--history"], "Delete them? [y/N] ");
    assert_eq!(
        list(&demo, "projects").len() + list(&demo, "files").len(),
        0
    );
    // The next run is noted again.
    demo.write("nodes/x.sql", "SELECT a + 2 AS a FROM start");
    run(&demo);
    assert_eq!(list(&demo, "projects").len(), 1);
}

/// A version without its texts would look as if the run could be shown.
#[cfg(unix)]
#[test]
fn a_version_never_loses_its_texts() {
    use std::os::unix::fs::PermissionsExt;
    let demo = small();
    run(&demo);
    let projects = demo.folder.path().join(".cakrawala/history/projects");
    let allow = |mode| {
        let mode = fs::Permissions::from_mode(mode);
        fs::set_permissions(&projects, mode).expect("allow");
    };
    allow(0o500);
    let answers = [("Delete them? [y/N] ", "y\n")];
    let (code, screen) = common::in_a_terminal(&demo, &["clear", "--history"], &answers);
    allow(0o700);
    assert_eq!(code, Some(1), "{screen}");
    assert_eq!(list(&demo, "files").len(), 2);

    // Texts that no version names are left by a run that broke off.
    fs::remove_file(list(&demo, "projects").remove(0)).expect("delete");
    let shown = cakrawala(&demo, &["clear", "--history"], "", true).output;
    assert!(shown.contains("\n  2 unfinished texts  "), "{shown}");
}

/// The user has not seen that one, so it stays, with all that it needs.
#[cfg(unix)]
#[test]
fn a_run_during_the_question_keeps_all_of_its_version() {
    let demo = small();
    run(&demo);
    let mut again = |_| {
        demo.write("nodes/x.sql", "SELECT a + 1 AS a FROM start");
        run(&demo);
    };
    let mut clear = common::command(&demo, &["clear", "--history"], true);
    let answers = [("Delete them? [y/N] ", "y\n")];
    let (code, screen, _) = common::answering_with(&mut clear, &answers, &mut again);
    assert_eq!(code, Some(0), "{screen}");
    let versions = versions(&demo);
    assert_eq!(list(&demo, "projects").len(), 1);
    read(&demo, versions[1].as_deref().expect("kept"));
}
