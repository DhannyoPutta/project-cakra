//! Looking at earlier runs, comparing them and bringing one back.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use cakrawala_engine::clear::InUse;
use cakrawala_engine::history::{self, Version};
use cakrawala_engine::ledger::{How, Ledger, Past, PastStep};
use cakrawala_engine::limits::Limits;
use cakrawala_engine::past::back::{Back, Present};
use cakrawala_engine::past::room::{self, Room};
use cakrawala_engine::past::{self, Before, Difference, Gave, Listed, Missing, Results};
use cakrawala_engine::project::{self, Project};
use cakrawala_engine::proposal::compare::{Compared, Comparing};

use cakrawala_engine::store::SavedResult;

mod common;

use common::{Demo, KEEP_GOING, cakrawala, duck, rows};

const MANIFEST: &str = "[nodes.start]\ndata = \"start.csv\"\n\
                        [nodes.x]\ncode = \"nodes/x.sql\"\ninputs = [\"start\"]\nsave = true\n\
                        [nodes.total]\ncode = \"nodes/total.sql\"\ninputs = [\"x\"]\n";
const TOTAL: &str = "SELECT sum(a) AS total FROM x";

fn demo() -> Demo {
    Demo::new(
        MANIFEST,
        &[
            ("start.csv", "a\n1\n2\n"),
            ("nodes/x.sql", "SELECT a FROM start"),
            ("nodes/total.sql", TOTAL),
        ],
    )
}

fn run(demo: &Demo) {
    let ended = cakrawala(demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
}

fn ledger(demo: &Demo) -> Ledger {
    Ledger::open(&demo.store).expect("a ledger")
}

fn list(demo: &Demo) -> Vec<Listed> {
    let (listed, has_more) = past::list(&demo.store, &ledger(demo), None, 50).expect("a list");
    assert!(!has_more);
    listed
}

/// What changed before each run, the newest first.
fn changes(demo: &Demo) -> Vec<Option<Vec<Difference>>> {
    let listed = list(demo).into_iter();
    listed
        .map(|run| match run.before {
            Before::Run(_, changes) => Some(changes),
            Before::Nothing | Before::Cleared => None,
        })
        .collect()
}

struct Old {
    past: Past,
    steps: Vec<PastStep>,
    keys: BTreeMap<String, String>,
    version: Version,
    opened: history::Opened,
}

impl Old {
    fn new(demo: &Demo, id: i64) -> Self {
        let ledger = ledger(demo);
        let past = ledger.past(id).expect("read").expect("a run");
        let version = Version::read(&demo.store, &past.project).expect("read");
        let version = version.expect("a version");
        let opened = version.open(&demo.store, demo.folder.path());
        let steps = ledger.past_steps(id).expect("steps");
        Self {
            keys: past::keys(&steps),
            steps,
            opened: opened.expect("a project"),
            past,
            version,
        }
    }

    fn project(&self) -> &Project {
        self.opened.project.as_ref().expect("valid")
    }

    fn results(&self, demo: &Demo) -> Results {
        let steps = self.steps.iter();
        let found = steps.filter_map(|step| {
            let saved = past::saved(&demo.store, step, Some(self.project())).expect("read")?;
            Some((step.node.clone(), saved.results))
        });
        found.collect()
    }

    fn gave<'a>(&'a self, results: &'a Results) -> Gave<'a> {
        Gave {
            project: self.project(),
            results,
            keys: &self.keys,
        }
    }

    fn back(&self, demo: &Demo, now: Present<'_>) -> Back {
        Back::new(&self.past, &self.version, self.project(), now, &demo.store).expect("a plan")
    }
}

fn alone(results: &BTreeMap<String, SavedResult>) -> &SavedResult {
    assert_eq!(results.len(), 1);
    &results["output"]
}

fn load(demo: &Demo) -> Project {
    project::load(demo.folder.path()).expect("valid")
}

fn present<'a>(demo: &'a Demo, project: Option<&'a Project>) -> Present<'a> {
    Present {
        folder: demo.folder.path(),
        project,
        data: None,
    }
}

fn read(demo: &Demo, name: &str) -> String {
    fs::read_to_string(demo.folder.path().join(name)).expect("read")
}

#[test]
fn the_list_says_what_changed_from_run_to_run() {
    let demo = demo();
    run(&demo);
    demo.write("nodes/x.sql", "SELECT a + 1 AS a FROM start");
    demo.write("layout/x.toml", "after = \"start\"\nby = [4, 0]\n");
    run(&demo);
    demo.write("start.csv", "a\n1\n2\n3\n");
    run(&demo);
    demo.write(
        "cakrawala.toml",
        &format!(
            "[project]\nname = \"demo\"\nformat = 1\n{}\n[nodes.more]\ncode = \"nodes/more.sql\"\n\
             inputs = [\"x\"]\n",
            MANIFEST.replace("save = true\n", "")
        ),
    );
    demo.write("nodes/more.sql", "SELECT max(a) AS a FROM x");
    run(&demo);
    let x = || "nodes/x.sql".to_owned();
    let part = Difference::Part {
        step: "x".to_owned(),
        name: "save".to_owned(),
    };
    assert_eq!(
        changes(&demo),
        [
            Some(vec![
                Difference::NewStep("more".to_owned()),
                part,
                Difference::NewFile("nodes/more.sql".to_owned()),
            ]),
            Some(vec![Difference::Data("start".to_owned())]),
            Some(vec![Difference::File(x())]),
            None,
        ]
    );
}

#[test]
fn a_setting_says_what_it_was_and_what_it_is() {
    let project = |settings: &str| {
        format!("[project]\nname = \"p\"\n[nodes.a]\nrun = [\"a\"]\nsettings = {settings}\n")
    };
    let files = BTreeMap::new();
    let changes = |before: &str, now: &str| {
        let (before, now) = (project(before), project(now));
        past::differences((&files, &before), (&files, &now))
    };
    let setting = |name: &str, before: Option<&str>, now: Option<&str>| Difference::Setting {
        step: "a".to_owned(),
        name: name.to_owned(),
        before: before.map(str::to_owned),
        now: now.map(str::to_owned),
    };
    assert_eq!(changes("{ days = 7 }", "{days=7}"), []);
    assert_eq!(
        changes("{ days = 7, old = true }", "{ days = 9, by = \"week\" }"),
        [
            setting("by", None, Some("week")),
            setting("days", Some("7"), Some("9")),
            setting("old", Some("true"), None),
        ]
    );
    let list = |list: &str| format!("{{ list = {list} }}");
    assert_eq!(
        changes(&list("[1, \"b\"]"), &list("{ from = 1.50, to = [] }")),
        [setting(
            "list",
            Some("[1, \"b\"]"),
            Some("{ from = 1.50, to = [] }")
        )]
    );
}

#[test]
fn an_old_run_is_there_as_it_was() {
    let demo = demo();
    run(&demo);
    demo.write("nodes/x.sql", "SELECT a * 10 AS a FROM start");
    run(&demo);
    demo.write("cakrawala.toml", "[project");

    let old = Old::new(&demo, 1);
    let project = old.project();
    assert_eq!(project.code["x"].text, "SELECT a FROM start");
    assert_eq!(project.data_folder, demo.folder.path());
    assert!(!project.folder.starts_with(demo.folder.path()));
    let results = old.results(&demo);
    assert_eq!(rows(&alone(&results["x"]).path, "a"), ["1", "2"]);
    assert_eq!(rows(&alone(&results["total"]).path, "total"), ["3"]);
    let same = |demo: &Demo, may: &dyn Fn(&str) -> bool| {
        past::same_data(project, &old.steps, &demo.store, &duck(), may, &KEEP_GOING)
    };
    assert_eq!(same(&demo, &|_| true), BTreeSet::from(["start".to_owned()]));
    assert_eq!(same(&demo, &|_| false), BTreeSet::new());
    demo.write("start.csv", "a\n5\n");
    assert_eq!(same(&demo, &|_| true), BTreeSet::new());
    fs::remove_file(demo.folder.path().join("start.csv")).expect("delete");
    assert_eq!(same(&demo, &|_| true), BTreeSet::new());
    // The data is gone, and the rest can still be looked at.
    assert_eq!(Old::new(&demo, 1).project().nodes.len(), 3);
}

#[test]
fn two_runs_are_compared() {
    let demo = demo();
    run(&demo);
    demo.write("nodes/x.sql", "SELECT a + 1 AS a FROM start WHERE a > 1");
    demo.write("nodes/total.sql", "SELECT 3 AS total FROM x");
    run(&demo);
    let (one, other) = (Old::new(&demo, 1), Old::new(&demo, 2));
    let (had, has) = (one.results(&demo), other.results(&demo));
    let (engine, limits) = (duck(), Limits::default());
    let comparing = Comparing::new(&demo.store, &engine, limits, &KEEP_GOING);
    let compare = |had: &Results, has: &Results| {
        let (before, now) = (one.gave(had), other.gave(has));
        past::compare(before, now, &comparing).expect("compared")
    };
    let found = compare(&had, &has);
    // The other step gave the same total in another type, or the same.
    let x = found.iter().find(|other| other.step == "x").expect("x");
    assert_eq!(x.output, None);
    let Ok(Compared::Table(table)) = &x.found else {
        panic!("{x:?}");
    };
    assert_eq!((table.rows.before, table.rows.now), (2, 1));
    let (mut had, mut has) = (had, has);
    had.remove("x");
    has.remove("total");
    let found = compare(&had, &has);
    let why = |step: &str| {
        let other = found.iter().find(|other| other.step == step);
        other.and_then(|other| other.found.clone().err())
    };
    assert_eq!(why("x"), Some(Missing::Before));
    assert_eq!(why("total"), Some(Missing::Now));

    // Both are gone. That is not the same as no difference.
    had.remove("total");
    let found = compare(&had, &has);
    let gone = found
        .iter()
        .map(|other| (&other.step[..], other.found.clone().err()));
    let mut gone: Vec<_> = gone.collect();
    gone.sort_by_key(|(step, _)| *step);
    assert_eq!(
        gone,
        [("total", Some(Missing::Both)), ("x", Some(Missing::Before))]
    );
}

const WIRE: &str = "layout/wire-x-start-start-output.toml";

#[test]
fn bringing_a_run_back_writes_its_files_and_keeps_the_present_ones() {
    let demo = demo();
    demo.write("layout/x.toml", "after = \"start\"\nby = [4, 0]\n");
    demo.write(WIRE, "colour = \"teal\"\n");
    demo.write("stories/x.md", "As it is.");
    run(&demo);
    demo.write("nodes/x.sql", "SELECT a * 10 AS a FROM start");
    demo.write("stories/x.md", "Ten times.");
    demo.write("views/week.toml", "title = \"This week\"\n");
    fs::remove_file(demo.folder.path().join("layout/x.toml")).expect("delete");
    demo.write(WIRE, "colour = \"pink\"\n");
    run(&demo);
    // This one never ran.
    demo.write("nodes/x.sql", "SELECT a * 20 AS a FROM start");

    let old = Old::new(&demo, 1);
    let project = load(&demo);
    let now = present(&demo, Some(&project));
    let back = old.back(&demo, now);
    let changed = vec![WIRE, "nodes/x.sql", "stories/x.md"];
    assert_eq!(back.files(), (changed, vec!["layout/x.toml"]));
    assert_eq!(back.stays, BTreeSet::from(["views/week.toml".to_owned()]));
    assert_eq!(back.missing, BTreeSet::new());
    let id = back.id();
    assert_eq!(old.back(&demo, now).id(), id);
    let mut own = ledger(&demo);
    let before = back.write(demo.home.path(), now, &demo.store, &mut own);
    let before = before.expect("written");
    assert_eq!(read(&demo, "nodes/x.sql"), "SELECT a FROM start");
    assert_eq!(
        read(&demo, "layout/x.toml"),
        "after = \"start\"\nby = [4, 0]\n"
    );
    assert_eq!(read(&demo, WIRE), "colour = \"teal\"\n");
    assert_eq!(read(&demo, "views/week.toml"), "title = \"This week\"\n");
    assert_eq!(read(&demo, "stories/x.md"), "As it is.");
    let text = fs::read_to_string(before.join("nodes/x.sql")).expect("the version before");
    assert_eq!(text, "SELECT a * 20 AS a FROM start");
    assert!(before.ends_with("Run-1"), "{}", before.display());

    // What was there is a version in the list, and it can come back too.
    let listed = list(&demo);
    assert_eq!(listed.len(), 3);
    assert_eq!(listed[0].past.before, Some(1));
    let x = listed[0].steps.iter().find(|step| step.node == "x");
    assert_eq!(x.expect("x").how, How::Earlier);
    let project = load(&demo);
    let now = present(&demo, Some(&project));
    assert_ne!(old.back(&demo, now).id(), id);
    assert!(old.back(&demo, now).is_empty());
    let mine = Old::new(&demo, 3);
    let back = mine.back(&demo, now);
    assert_eq!(back.files().0, [WIRE, "nodes/x.sql", "stories/x.md"]);
    back.write(demo.home.path(), now, &demo.store, &mut own)
        .expect("written");
    assert_eq!(read(&demo, "nodes/x.sql"), "SELECT a * 20 AS a FROM start");
    // Nothing runs again if its result is still there.
    drop(own);
    let project = load(&demo);
    let now = present(&demo, Some(&project));
    let back = old.back(&demo, now);
    back.write(demo.home.path(), now, &demo.store, &mut ledger(&demo))
        .expect("written");
    let ended = cakrawala(&demo, &["run"], "", true);
    assert!(
        ended.errors.contains("2 steps unchanged"),
        "{}",
        ended.errors
    );
}

#[test]
fn a_project_with_mistakes_can_go_back_too() {
    let demo = demo();
    run(&demo);
    demo.write("cakrawala.toml", "[project");
    let old = Old::new(&demo, 1);
    let now = present(&demo, None);
    let back = old.back(&demo, now);
    assert_eq!(back.files().0, ["cakrawala.toml"]);
    back.write(demo.home.path(), now, &demo.store, &mut ledger(&demo))
        .expect("written");
    assert_eq!(load(&demo).nodes.len(), 3);
    let kept = Old::version(&demo, 2);
    let text = kept.text(&demo.store, "cakrawala.toml").expect("text");
    assert_eq!(text, b"[project");
}

impl Old {
    fn version(demo: &Demo, id: i64) -> Version {
        let past = ledger(demo).past(id).expect("read").expect("a run");
        let version = Version::read(&demo.store, &past.project).expect("read");
        version.expect("a version")
    }
}

#[test]
fn what_changed_since_the_question_is_not_overwritten() {
    let demo = demo();
    run(&demo);
    demo.write("nodes/x.sql", "SELECT 1 AS a");
    let old = Old::new(&demo, 1);
    let project = load(&demo);
    let now = present(&demo, Some(&project));
    let back = old.back(&demo, now);
    demo.write("nodes/x.sql", "SELECT 2 AS a");
    let done = back.write(demo.home.path(), now, &demo.store, &mut ledger(&demo));
    let why = done.expect_err("it is another file now");
    assert!(why.contains("changed in the meantime"), "{why}");
    assert_eq!(read(&demo, "nodes/x.sql"), "SELECT 2 AS a");
}

/// Writes a version that no run made, and puts it in the place of the first run.
fn forge(demo: &Demo, files: &[(&str, &str)], left_out: &[&str]) {
    let history = demo.folder.path().join(".cakrawala/history");
    let mut names = BTreeMap::new();
    for (name, text) in files {
        let hash = blake3::hash(text.as_bytes()).to_string();
        fs::write(history.join("files").join(&hash), text).expect("write");
        names.insert(*name, hash);
    }
    let list = serde_json::json!({ "format": 1, "files": names, "left_out": left_out });
    let list = serde_json::to_vec(&list).expect("JSON");
    let hash = blake3::hash(&list).to_string();
    fs::write(history.join("projects").join(format!("{hash}.json")), list).expect("write");
    let db = demo.folder.path().join(".cakrawala/ledger.db");
    let db = rusqlite::Connection::open(db).expect("ledger");
    db.execute("UPDATE past SET project = ? WHERE id = 1", [hash])
        .expect("change");
}

fn found(demo: &Demo) -> Option<Version> {
    let past = ledger(demo).past(1).expect("read").expect("a run");
    Version::read(&demo.store, &past.project).expect("read")
}

/// A project can come with a history of somebody else.
#[test]
fn a_history_cannot_write_anywhere_it_likes() {
    let demo = demo();
    run(&demo);
    let manifest = read(&demo, "cakrawala.toml");
    let good = [
        ("cakrawala.toml", &manifest[..]),
        ("nodes/x.sql", "SELECT 7 AS a"),
        ("nodes/total.sql", TOTAL),
    ];
    let with = |more: &[(&'static str, &'static str)]| {
        let mut all: Vec<(&str, &str)> = good.to_vec();
        all.extend(more);
        forge(&demo, &all, &[]);
    };
    for name in [
        "../out.sql",
        "/tmp/out.sql",
        "nodes/../../out.sql",
        "nodes//x.sql",
        "a\\b.sql",
        "C:x.sql",
        ".cakrawala/ledger.db",
        ".CAKRAWALA/ledger.db",
        "nul.sql",
        "",
    ] {
        with(&[(name, "bad")]);
        assert_eq!(found(&demo), None, "{name}");
    }

    // Names that are fine, for files that the project does not have or that are hidden.
    with(&[
        (".git/hooks/pre-commit", "bad"),
        ("nodes/.hidden.sql", "bad"),
        ("Makefile", "bad"),
        ("layout/x.toml", "after = \"start\"\nby = [4, 0]\n"),
    ]);
    let old = Old::new(&demo, 1);
    let project = load(&demo);
    let now = present(&demo, Some(&project));
    let back = old.back(&demo, now);
    assert_eq!(back.files(), (vec!["nodes/x.sql"], vec!["layout/x.toml"]));
    let missing = [".git/hooks/pre-commit", "Makefile", "nodes/.hidden.sql"];
    assert_eq!(back.missing, missing.map(str::to_owned).into());
    back.write(demo.home.path(), now, &demo.store, &mut ledger(&demo))
        .expect("written");
    for name in missing {
        assert!(!demo.folder.path().join(name).exists(), "{name}");
    }

    // A text that is not what its name says.
    let history = demo.folder.path().join(".cakrawala/history/files");
    let hash = blake3::hash(b"SELECT 7 AS a").to_string();
    fs::write(history.join(&hash), "DROP").expect("write");
    let version = found(&demo).expect("the list is fine");
    assert!(version.open(&demo.store, demo.folder.path()).is_err());
}

#[cfg(unix)]
#[test]
fn nothing_is_written_through_a_link() {
    use std::os::unix::fs::symlink;
    let demo = demo();
    let elsewhere = tempfile::tempdir().expect("folder");
    run(&demo);
    demo.write("nodes/x.sql", "SELECT 7 AS a");
    let old = Old::new(&demo, 1);
    let project = load(&demo);
    let nodes = demo.folder.path().join("nodes");
    let moved = elsewhere.path().join("nodes");
    copy(&nodes, &moved);
    fs::remove_dir_all(&nodes).expect("delete");
    symlink(&moved, &nodes).expect("link");
    let now = present(&demo, Some(&project));
    let back = old.back(&demo, now);
    assert_eq!(back.files(), (vec![], vec![]));
    let missing = ["nodes/total.sql", "nodes/x.sql"].map(str::to_owned);
    assert_eq!(back.missing, BTreeSet::from(missing));
    back.write(demo.home.path(), now, &demo.store, &mut ledger(&demo))
        .expect("there is nothing to write");
    let text = fs::read_to_string(moved.join("x.sql")).expect("read");
    assert_eq!(text, "SELECT 7 AS a");
}

#[cfg(unix)]
fn copy(from: &Path, to: &Path) {
    fs::create_dir(to).expect("create");
    for entry in fs::read_dir(from).expect("read") {
        let entry = entry.expect("entry");
        fs::copy(entry.path(), to.join(entry.file_name())).expect("copy");
    }
}

/// A step whose result takes about 2 MB, and another one for each number.
fn large(number: u32) -> String {
    format!("SELECT i, hash(i + {number}) AS a FROM range(250000) AS r(i)")
}

fn results(demo: &Demo) -> usize {
    let folder = demo.folder.path().join(".cakrawala/results");
    fs::read_dir(folder).expect("results").count()
}

/// The steps whose result is still there.
fn there(demo: &Demo, run: i64) -> Vec<String> {
    let steps = ledger(demo).past_steps(run).expect("steps").into_iter();
    let is_there = |step: &PastStep| {
        past::saved(&demo.store, step, None)
            .expect("read")
            .is_some()
    };
    steps.filter(is_there).map(|step| step.node).collect()
}

#[test]
fn old_results_go_when_they_take_too_much_and_the_quick_ones_first() {
    let demo = Demo::new(
        "[nodes.a]\ncode = \"a.sql\"\nsave = true\n[nodes.b]\ncode = \"b.sql\"\nsave = true\n",
        &[("a.sql", &large(1)), ("b.sql", &large(1000))],
    );
    run(&demo);
    demo.write("a.sql", &large(2));
    demo.write("b.sql", &large(2000));
    run(&demo);
    demo.write("a.sql", &large(3));
    demo.write("b.sql", &large(3000));
    run(&demo);
    assert_eq!(results(&demo), 6);
    let db = demo.folder.path().join(".cakrawala/ledger.db");
    let db = rusqlite::Connection::open(db).expect("ledger");
    db.execute_batch(
        "UPDATE runs SET seconds = 100 WHERE node = 'a'; UPDATE runs SET seconds = 1 WHERE node = 'b';",
    )
    .expect("change");
    let room = Room::look(&demo.store, &ledger(&demo)).expect("room");
    let each = room.bytes / 4;
    assert!(each > 1_000_000, "{room:?}");
    assert_eq!(room.stars, 0);

    // Enough for three of the four.
    let set = |bytes: u64| {
        let limit = format!("--limit={bytes}B");
        let ended = cakrawala(&demo, &["history", &limit], "", true);
        assert_eq!(ended.code, Some(0), "{}", ended.errors);
        ended.output
    };
    let output = set(each * 7 / 2);
    assert!(output.contains("The next run deletes"), "{output}");
    assert_eq!(results(&demo), 6);
    demo.write("start", "");
    let ended = cakrawala(&demo, &["run"], "", true);
    let said = "Results of earlier runs took more than ";
    assert!(ended.errors.contains(said), "{}", ended.errors);
    assert_eq!(results(&demo), 5);
    // The other one of the two that are as quick.
    let b = [1, 2].map(|run| there(&demo, run).contains(&"b".to_owned()));
    assert_eq!(b.iter().filter(|there| **there).count(), 1);

    // A star keeps all of a run, and what the project uses now never goes.
    assert!(ledger(&demo).star(1, true).expect("a star"));
    let kept = there(&demo, 1);
    set(1);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert!(
        ended.errors.contains("2 steps unchanged"),
        "{}",
        ended.errors
    );
    assert_eq!(there(&demo, 1), kept);
    assert_eq!(there(&demo, 2), Vec::<String>::new());
    assert_eq!(there(&demo, 3), ["a", "b"]);
    let room = Room::look(&demo.store, &ledger(&demo)).expect("room");
    assert_eq!(room.bytes, room.stars);
    // The runs are still in the list, and nothing is said twice.
    assert_eq!(list(&demo).len(), 3);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert!(!ended.errors.contains(said), "{}", ended.errors);
}

/// A project can come with a file in `keys/` that names anything as its result.
#[test]
fn only_results_go_to_make_room() {
    let demo = demo();
    run(&demo);
    let outside = tempfile::tempdir().expect("folder");
    let file = outside.path().join("mine");
    fs::create_dir(&file).expect("create");
    fs::write(file.join("text"), "mine").expect("write");
    demo.write("mine/text", "mine");
    let state = demo.folder.path().join(".cakrawala");
    let keys = state.join("keys");
    // One that is real, with other places in the file that names its results.
    let real = fs::read_dir(&keys).expect("keys").next();
    let real = fs::read(real.expect("one").expect("entry").path()).expect("read");
    let real: serde_json::Value = serde_json::from_slice(&real).expect("JSON");
    let of = |hash: &str| {
        let mut result = real["results"]
            .as_object()
            .and_then(|results| results.values().next())
            .expect("a result")
            .clone();
        result["hash"] = hash.into();
        result["kind"] = "folder".into();
        result
    };
    let absolute = file.to_str().expect("text");
    let mut forged = real.clone();
    forged["results"] = serde_json::json!({ "one": of("../../mine"), "two": of(absolute) });
    let key = blake3::hash(b"x").to_string();
    let forged = serde_json::to_vec(&forged).expect("JSON");
    fs::write(keys.join(format!("{key}.json")), forged).expect("write");
    // Something that nobody uses any more, so that there is a reason to delete.
    demo.write("nodes/x.sql", "SELECT a + 1 AS a FROM start");
    demo.write(".cakrawala/history-limit", "1B");
    run(&demo);
    assert!(file.join("text").exists());
    assert!(demo.folder.path().join("mine/text").exists());
    // What is no result keeps no other one from going.
    assert_eq!(there(&demo, 1), Vec::<String>::new());
    assert_eq!(there(&demo, 2), ["total", "x"]);
}

/// The board reads results after each run too.
#[test]
fn making_room_waits_for_whoever_only_looks() {
    let demo = demo();
    run(&demo);
    demo.write("nodes/x.sql", "SELECT a + 1 AS a FROM start");
    run(&demo);
    demo.write(".cakrawala/history-limit", "1B");
    let ledger = ledger(&demo);
    let make = || room::make(&demo.store, &ledger, &InUse::default()).expect("made");

    // Steps that run can take hours, so nobody waits for them.
    let looks = demo.store.in_use().expect("a lock").expect("free");
    let runs = demo.store.runs().expect("a lock");
    assert!(make().is_none());
    drop(runs);
    let ends = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(looks);
    });
    assert!(make().is_some());
    ends.join().expect("ended");
    assert_eq!(there(&demo, 1), Vec::<String>::new());
}

/// Before the yes, nothing that a project brought with it is deleted either.
#[test]
fn a_run_that_was_not_allowed_makes_no_room() {
    let step = common::script("echo 5", "echo 5");
    let node = format!("[nodes.a]\nrun = [{}]\ngives = \"value\"\n", step.run);
    let demo = Demo::new(&node, &[step.file]);
    run(&demo);
    let old = demo.folder.path().join(".cakrawala/results/old.txt");
    fs::write(&old, "old").expect("write");
    demo.write(".cakrawala/history-limit", "1B");
    let home = tempfile::tempdir().expect("folder");
    let mut command = common::command(&demo, &["run"], false);
    command.env("CAKRAWALA_HOME", home.path());
    let ended = command.output().expect("run");
    assert!(!ended.status.success());
    assert!(old.exists());
    run(&demo);
    assert!(!old.exists());
}

#[test]
fn there_can_be_no_limit() {
    let demo = demo();
    assert_eq!(room::limit(&demo.store), Some(5_000_000_000));
    for (limit, expected) in [("20GB", Some(20_000_000_000)), ("none", None)] {
        room::set_limit(&demo.store, limit).expect("a limit");
        assert_eq!(room::limit(&demo.store), expected);
    }
    for wrong in ["", "3", "many", "-1GB"] {
        assert!(room::set_limit(&demo.store, wrong).is_err(), "{wrong}");
    }
    assert_eq!(room::limit(&demo.store), None);
    // Somebody else could have written anything there.
    demo.write(".cakrawala/history-limit", "\u{0}what");
    assert_eq!(room::limit(&demo.store), Some(5_000_000_000));
}

#[cfg(unix)]
#[test]
fn clearing_keeps_what_has_a_star() {
    let demo = demo();
    run(&demo);
    for more in 1..=2 {
        demo.write("nodes/x.sql", &format!("SELECT a + {more} AS a FROM start"));
        run(&demo);
    }
    assert!(ledger(&demo).star(1, true).expect("a star"));
    let shown = cakrawala(&demo, &["clear", "--history"], "", true).output;
    for words in [
        "2 old results",
        "1 earlier run then keeps its code, but not all of its results",
        "2 versions of the project",
        "2 results",
        "of runs with a star",
    ] {
        assert!(shown.contains(words), "{words}: {shown}");
    }
    let answers = [("Delete the first two lists? [y/N] ", "y\n")];
    let (code, screen) = common::in_a_terminal(&demo, &["clear", "--history"], &answers);
    assert_eq!(code, Some(0), "{screen}");
    assert_eq!(there(&demo, 1), ["total", "x"]);
    assert_eq!(there(&demo, 2), Vec::<String>::new());
    let listed = list(&demo);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].past.id, 1);
    // All of its texts are still there.
    let old = Old::new(&demo, 1);
    assert_eq!(old.project().code["x"].text, "SELECT a FROM start");
}

#[test]
fn the_command_lists_and_compares() {
    let demo = demo();
    let nothing = cakrawala(&demo, &["history"], "", true);
    assert_eq!(nothing.output, "This project has not run yet\n");
    run(&demo);
    demo.write("nodes/x.sql", "SELECT a * 10 AS a FROM start");
    run(&demo);
    let shown = cakrawala(&demo, &["history"], "", true).output;
    for words in [
        "Today\n  2  ",
        "nodes/x.sql changed",
        "light, as it is now\n",
        "total: 3 → 30",
        "First run",
        "total: 3\n",
        "Results of earlier runs take ",
        " of 5 GB\n",
    ] {
        assert!(shown.contains(words), "{words}: {shown}");
    }
    let shown = cakrawala(&demo, &["history", "1"], "", true).output;
    for words in [
        "Run 1  today",
        "x      done",
        "run 1 → now",
        "  - SELECT a FROM start\n  + SELECT a * 10 AS a FROM start\n",
        "total  3 → 30",
        "To bring it back: cakrawala history 1 --back",
    ] {
        assert!(shown.contains(words), "{words}: {shown}");
    }
    // The older one comes first, whichever was named first.
    for words in [
        ["history", "1", "--with", "2"],
        ["history", "2", "--with", "1"],
    ] {
        let shown = cakrawala(&demo, &words, "", true).output;
        assert!(shown.contains("run 1 → run 2"), "{shown}");
        assert!(!shown.contains("To bring it back"), "{shown}");
    }

    for (words, why) in [
        (&["history", "9"][..], "there is no run 9"),
        (&["history", "9", "--star"], "there is no run 9"),
        (&["history", "nine"], "is not the number of a run"),
        (&["history", "--limit", "3"], "must be a number and a unit"),
    ] {
        let ended = cakrawala(&demo, words, "", true);
        assert_eq!(ended.code, Some(1), "{words:?}");
        assert!(ended.errors.contains(why), "{}", ended.errors);
    }
    let ended = cakrawala(&demo, &["history", "1", "--star"], "", true);
    assert!(
        ended.output.contains("Run 1 has a star"),
        "{}",
        ended.output
    );
    let shown = cakrawala(&demo, &["history"], "", true).output;
    assert!(shown.contains("★"), "{shown}");
    // Nobody is there to say yes.
    let shown = cakrawala(&demo, &["history", "1", "--back"], "y\n", true).output;
    assert!(shown.contains("Nothing was changed"), "{shown}");
    assert_eq!(read(&demo, "nodes/x.sql"), "SELECT a * 10 AS a FROM start");
}

#[cfg(unix)]
#[test]
fn a_run_comes_back_after_a_yes() {
    let demo = demo();
    demo.write(WIRE, "colour = \"teal\"\n");
    run(&demo);
    demo.write("nodes/x.sql", "SELECT a * 10 AS a FROM start");
    demo.write(WIRE, "colour = \"pink\"\n");
    run(&demo);
    let back = |answer| {
        let answers = [("Bring it back? [y/N] ", answer)];
        common::in_a_terminal(&demo, &["history", "1", "--back"], &answers)
    };
    let (code, screen) = back("n\n");
    assert_eq!(code, Some(0), "{screen}");
    assert_eq!(read(&demo, "nodes/x.sql"), "SELECT a * 10 AS a FROM start");
    let colours = "1 wire on the board gets back the colour that it had";
    assert!(screen.contains(colours), "{screen}");
    assert!(!screen.contains("1 card"), "{screen}");
    let (code, screen) = back("y\n");
    assert_eq!(code, Some(0), "{screen}");
    assert!(
        screen.contains("2 saved results fit again, so nothing has to run"),
        "{screen}"
    );
    assert_eq!(read(&demo, "nodes/x.sql"), "SELECT a FROM start");
    // The run of before is the same version, so it is not kept twice.
    assert_eq!(list(&demo).len(), 2);
    let ended = cakrawala(&demo, &["history", "1", "--back"], "", true).output;
    assert!(ended.contains("nothing to bring back"), "{ended}");
}

/// Its results are of data, and nobody said yes to showing them.
#[test]
fn a_project_from_somebody_else_shows_no_results_in_its_history() {
    let step = common::script("echo 5", "echo 5");
    let node = format!("[nodes.a]\nrun = [{}]\ngives = \"value\"\n", step.run);
    let demo = Demo::new(&node, &[step.file]);
    run(&demo);
    let home = tempfile::tempdir().expect("folder");
    let shown = |home: Option<&Path>| {
        let mut command = common::command(&demo, &["history"], true);
        if let Some(home) = home {
            command.env("CAKRAWALA_HOME", home);
        }
        String::from_utf8(command.output().expect("run").stdout).expect("text")
    };
    let own = shown(None);
    assert!(own.contains("a: 5"), "{own}");
    let foreign = shown(Some(home.path()));
    assert!(foreign.contains("First run"), "{foreign}");
    assert!(!foreign.contains("a: 5"), "{foreign}");
}

/// A value or the answer of a choice can come from somebody else, with signs that change what
/// a terminal shows.
#[test]
fn nothing_in_the_history_can_change_the_terminal() {
    let demo = demo();
    demo.write(
        "nodes/total.sql",
        "SELECT 'a' || chr(27) || '[2Jb' AS total",
    );
    run(&demo);
    let db = demo.folder.path().join(".cakrawala/ledger.db");
    let db = rusqlite::Connection::open(db).expect("ledger");
    let changed = db
        .execute(
            "UPDATE past_steps SET how = 'left out', more = ? WHERE node = 'x'",
            ["\u{1b}[2Jpick yes"],
        )
        .expect("change");
    assert_eq!(changed, 1);
    for arguments in [&["history"][..], &["history", "1"]] {
        let ended = cakrawala(&demo, arguments, "", true);
        assert_eq!(ended.code, Some(0), "{}", ended.errors);
        assert!(!ended.output.contains('\u{1b}'), "{:?}", ended.output);
    }
    let list = cakrawala(&demo, &["history"], "", true).output;
    assert!(list.contains("\\u{1b}[2Jb"), "{list}");
}

/// With mistakes, nobody knows what the project may read. A version that somebody made up can
/// name a file that is a link.
#[cfg(unix)]
#[test]
fn a_project_with_mistakes_shows_nothing_from_outside() {
    use std::os::unix::fs::symlink;
    let demo = demo();
    run(&demo);
    let outside = tempfile::tempdir().expect("folder");
    let secret = outside.path().join("key.sql");
    fs::write(&secret, "SECRET").expect("write");
    let x = demo.folder.path().join("nodes/x.sql");
    fs::remove_file(&x).expect("delete");
    symlink(&secret, &x).expect("link");
    let manifest = read(&demo, "cakrawala.toml");
    demo.write("cakrawala.toml", &format!("{manifest}\nwhat"));
    let ended = cakrawala(&demo, &["history", "1"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    assert!(!ended.output.contains("SECRET"), "{}", ended.output);

    // And nothing of it gets into the history.
    let old = Old::new(&demo, 1);
    let back = old.back(&demo, present(&demo, None));
    assert_eq!(back.missing, BTreeSet::from(["nodes/x.sql".to_owned()]));
    back.write(
        demo.home.path(),
        present(&demo, None),
        &demo.store,
        &mut ledger(&demo),
    )
    .expect("written");
    let kept = demo.folder.path().join(".cakrawala/history/files");
    for entry in fs::read_dir(kept).expect("read") {
        let text = fs::read(entry.expect("entry").path()).expect("read");
        assert_ne!(text, b"SECRET");
    }
}

/// The results of both runs are of data, and nobody said yes to showing them.
#[test]
fn a_project_with_mistakes_compares_no_results_before_the_yes() {
    let step = common::script("echo 5", "echo 5");
    let node = format!("[nodes.a]\nrun = [{}]\ngives = \"value\"\n", step.run);
    let demo = Demo::new(&node, &[step.file]);
    run(&demo);
    let other = common::script("echo 6", "echo 6");
    demo.write(other.file.0, other.file.1);
    run(&demo);
    let manifest = read(&demo, "cakrawala.toml");
    demo.write("cakrawala.toml", &format!("{manifest}\nwhat"));
    let shown = |home: Option<&Path>| {
        let mut command = common::command(&demo, &["history", "1", "--with", "2"], false);
        if let Some(home) = home {
            command.env("CAKRAWALA_HOME", home);
        }
        String::from_utf8(command.output().expect("run").stdout).expect("text")
    };
    let own = shown(None);
    assert!(own.contains("5 → 6"), "{own}");
    let home = tempfile::tempdir().expect("folder");
    let foreign = shown(Some(home.path()));
    assert!(!foreign.contains("5 → 6"), "{foreign}");
}

/// What the ledger knows of the steps of a run that broke off is only in its other list.
#[test]
fn a_star_keeps_a_run_that_broke_off() {
    let demo = demo();
    run(&demo);
    let db = demo.folder.path().join(".cakrawala/ledger.db");
    let db = rusqlite::Connection::open(db).expect("ledger");
    db.execute_batch("DELETE FROM past_steps; UPDATE past SET seconds = NULL, star = 1")
        .expect("change");
    demo.write("nodes/x.sql", "SELECT a + 1 AS a FROM start");
    demo.write(".cakrawala/history-limit", "1B");
    run(&demo);
    assert_eq!(results(&demo), 4);
    let room = Room::look(&demo.store, &ledger(&demo)).expect("room");
    assert!(room.stars > 0, "{room:?}");
}

/// After going back, the result of an earlier run fits again. A run of another step does not
/// need it, and it still is not an old one.
#[test]
fn what_an_earlier_run_gave_stays_while_a_step_can_use_it() {
    let demo = demo();
    run(&demo);
    demo.write("nodes/x.sql", "SELECT a + 1 AS a FROM start");
    run(&demo);
    demo.write("nodes/x.sql", "SELECT a FROM start");
    demo.write(".cakrawala/history-limit", "1B");
    let ended = cakrawala(&demo, &["run", "--out", "x=x.csv"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    assert_eq!(there(&demo, 1), ["total", "x"]);
}

#[test]
fn a_file_comes_back_however_the_project_writes_its_name() {
    let demo = Demo::new(
        "[nodes.x]\ncode = \"./nodes/x.sql\"\n",
        &[("nodes/x.sql", "SELECT 1 AS a")],
    );
    run(&demo);
    demo.write("nodes/x.sql", "SELECT 2 AS a");
    let project = load(&demo);
    let old = Old::new(&demo, 1);
    let back = old.back(&demo, present(&demo, Some(&project)));
    assert_eq!(back.files().0, ["nodes/x.sql"]);
    assert_eq!(back.missing, BTreeSet::new());
}

/// The question can be open for a long time.
#[cfg(unix)]
#[test]
fn what_changed_during_the_question_does_not_come_back_by_halves() {
    let demo = demo();
    run(&demo);
    demo.write("nodes/x.sql", "SELECT 7 AS a");
    let mut change = |_| demo.write("nodes/total.sql", "SELECT 8 AS total FROM x");
    let mut command = common::command(&demo, &["history", "1", "--back"], true);
    let answers = [("Bring it back? [y/N] ", "y\n")];
    let (code, screen, _) = common::answering_with(&mut command, &answers, &mut change);
    assert_eq!(code, Some(1), "{screen}");
    let why = "nothing was changed, because the project has changed since";
    assert!(screen.contains(why), "{screen}");
    assert_eq!(read(&demo, "nodes/x.sql"), "SELECT 7 AS a");
    assert_eq!(read(&demo, "nodes/total.sql"), "SELECT 8 AS total FROM x");
    assert_eq!(list(&demo).len(), 1);
}

#[cfg(unix)]
#[test]
fn a_program_comes_back_with_its_right_to_start() {
    use std::os::unix::fs::PermissionsExt;
    let demo = Demo::new(
        "[nodes.a]\nrun = [\"./tool.sh\"]\ngives = \"value\"\n",
        &[("tool.sh", "#!/bin/sh\necho 5\n")],
    );
    let tool = demo.folder.path().join("tool.sh");
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).expect("change");
    run(&demo);
    fs::remove_file(&tool).expect("delete");
    let old = Old::new(&demo, 1);
    let now = present(&demo, None);
    old.back(&demo, now)
        .write(demo.home.path(), now, &demo.store, &mut ledger(&demo))
        .expect("written");
    let mode = fs::metadata(&tool).expect("there").permissions().mode();
    assert_eq!(mode & 0o100, 0o100, "{mode:o}");
}

/// The board reads results all the time, but never for long.
#[test]
fn bringing_back_waits_for_whoever_only_looks() {
    let demo = demo();
    run(&demo);
    demo.write("nodes/x.sql", "SELECT 7 AS a");
    let old = Old::new(&demo, 1);
    let project = load(&demo);
    let now = present(&demo, Some(&project));
    let looks = demo.store.in_use().expect("a lock").expect("free");
    let ends = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(looks);
    });
    old.back(&demo, now)
        .write(demo.home.path(), now, &demo.store, &mut ledger(&demo))
        .expect("written");
    ends.join().expect("ended");

    // Steps that run can take hours, so nobody waits for them.
    demo.write("nodes/x.sql", "SELECT 7 AS a");
    let _uses = demo.store.in_use().expect("a lock");
    let _runs = demo.store.runs().expect("a lock");
    let back = old.back(&demo, now);
    let done = back.write(demo.home.path(), now, &demo.store, &mut ledger(&demo));
    let why = done.expect_err("it runs");
    assert!(why.contains("is running now"), "{why}");
}

#[cfg(unix)]
#[test]
fn nothing_is_in_the_list_if_nothing_came_back() {
    use std::os::unix::fs::PermissionsExt;
    let demo = demo();
    run(&demo);
    demo.write("nodes/x.sql", "SELECT 7 AS a");
    let old = Old::new(&demo, 1);
    let project = load(&demo);
    let now = present(&demo, Some(&project));
    let back = old.back(&demo, now);
    let nodes = demo.folder.path().join("nodes");
    let may = |mode| fs::set_permissions(&nodes, fs::Permissions::from_mode(mode));
    may(0o555).expect("change");
    let done = back.write(demo.home.path(), now, &demo.store, &mut ledger(&demo));
    may(0o755).expect("change");
    done.expect_err("nobody may write there");
    assert_eq!(read(&demo, "nodes/x.sql"), "SELECT 7 AS a");
    assert_eq!(list(&demo).len(), 1);
}

#[cfg(unix)]
#[test]
fn a_cleared_history_does_not_say_that_nothing_ran() {
    let demo = demo();
    run(&demo);
    let answers = [("Delete them? [y/N] ", "y\n")];
    let (code, screen) = common::in_a_terminal(&demo, &["clear", "--history"], &answers);
    assert_eq!(code, Some(0), "{screen}");
    let shown = cakrawala(&demo, &["history"], "", true).output;
    let words = "The history was cleared, and nothing has run since";
    assert!(shown.contains(words), "{shown}");
    demo.write("nodes/x.sql", "SELECT a + 1 AS a FROM start");
    run(&demo);
    let shown = cakrawala(&demo, &["history"], "", true).output;
    let words = "The run before this one is not in the history any more";
    assert!(shown.contains(words), "{shown}");
    assert!(!shown.contains("First run"), "{shown}");
    assert_eq!(past::count(&demo.store, &ledger(&demo)).expect("count"), 1);
}

#[test]
fn a_run_that_goes_on_did_not_break_off() {
    let demo = demo();
    run(&demo);
    let db = demo.folder.path().join(".cakrawala/ledger.db");
    let db = rusqlite::Connection::open(db).expect("ledger");
    db.execute_batch("UPDATE past SET seconds = NULL")
        .expect("change");
    let shown = |arguments: &[&str]| cakrawala(&demo, arguments, "", true).output;
    let runs = demo.store.runs().expect("a lock");
    let list = shown(&["history"]);
    assert!(list.contains("running"), "{list}");
    assert!(!list.contains("broke off"), "{list}");
    let one = shown(&["history", "1"]);
    assert!(one.contains("It is still running"), "{one}");
    drop(runs);
    let list = shown(&["history"]);
    assert!(list.contains("broke off"), "{list}");
}
