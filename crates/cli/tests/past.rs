//! Looking at earlier runs, comparing them and bringing one back.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use cakrawala_engine::history::{self, Version};
use cakrawala_engine::ledger::{How, Ledger, Past, PastStep};
use cakrawala_engine::limits::Limits;
use cakrawala_engine::past::back::{Back, Present};
use cakrawala_engine::past::{self, Difference, Listed, Missing};
use cakrawala_engine::project::{self, Project};
use cakrawala_engine::proposal::compare::{Compared, Comparing};
use cakrawala_engine::store::Saved;

mod common;

use common::{Demo, KEEP_GOING, cakrawala, duck, only, rows};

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
        .map(|run| run.before.map(|(_, changes)| changes))
        .collect()
}

struct Old {
    past: Past,
    steps: Vec<PastStep>,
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
        Self {
            steps: ledger.past_steps(id).expect("steps"),
            opened: opened.expect("a project"),
            past,
            version,
        }
    }

    fn project(&self) -> &Project {
        self.opened.project.as_ref().expect("valid")
    }

    fn results(&self, demo: &Demo) -> BTreeMap<String, Saved> {
        let steps = self.steps.iter();
        let found = steps.filter_map(|step| {
            let saved = past::saved(&demo.store, step, Some(self.project())).expect("read")?;
            Some((step.node.clone(), saved))
        });
        found.collect()
    }

    fn back(&self, demo: &Demo, now: Present<'_>) -> Back {
        Back::new(&self.past, &self.version, self.project(), now, &demo.store).expect("a plan")
    }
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
    assert_eq!(rows(only(&results["x"]), "a"), ["1", "2"]);
    assert_eq!(rows(only(&results["total"]), "total"), ["3"]);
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
    let compare = |had: &BTreeMap<String, Saved>, has: &BTreeMap<String, Saved>| {
        let (one, other) = ((one.project(), had), (other.project(), has));
        past::compare(one, other, &comparing).expect("compared")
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
}

#[test]
fn bringing_a_run_back_writes_its_files_and_keeps_the_present_ones() {
    let demo = demo();
    demo.write("layout/x.toml", "after = \"start\"\nby = [4, 0]\n");
    run(&demo);
    demo.write("nodes/x.sql", "SELECT a * 10 AS a FROM start");
    demo.write("views/week.toml", "title = \"This week\"\n");
    fs::remove_file(demo.folder.path().join("layout/x.toml")).expect("delete");
    run(&demo);
    // This one never ran.
    demo.write("nodes/x.sql", "SELECT a * 20 AS a FROM start");

    let old = Old::new(&demo, 1);
    let project = load(&demo);
    let now = present(&demo, Some(&project));
    let back = old.back(&demo, now);
    assert_eq!(back.files(), (vec!["nodes/x.sql"], vec!["layout/x.toml"]));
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
    assert_eq!(read(&demo, "views/week.toml"), "title = \"This week\"\n");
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
    assert_eq!(back.files().0, ["nodes/x.sql"]);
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
    let done = back.write(demo.home.path(), now, &demo.store, &mut ledger(&demo));
    done.expect_err("it leads out of the project");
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
