//! The gate of step 1: editing one node runs only what depends on it again.
//! What has to hold was written down first, in `docs/PLAN.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

mod common;

use cakrawala_engine::command::Type;
use cakrawala_engine::project;
use cakrawala_engine::recipe::{self, Data};

use common::{
    Demo, FREE, KEEP_GOING, approve, approved, cakrawala, duck, guard, in_parts, lines, read, rows,
    script,
};

/// The files of a project, by path.
type Files = BTreeMap<String, String>;

/// Where commands and Python steps write down that they ran.
const RAN: &str = "ran";

fn files(all: &[(&str, &str)]) -> Files {
    let owned = |(path, text): &(&str, &str)| ((*path).to_owned(), (*text).to_owned());
    all.iter().map(owned).collect()
}

fn make(files: &Files) -> Demo {
    let demo = Demo::new("", &[]);
    change(&demo, &Files::new(), files);
    approve(&demo);
    demo
}

/// Writes only what is different, as an editor would.
fn change(demo: &Demo, from: &Files, to: &Files) {
    for path in from.keys().filter(|path| !to.contains_key(*path)) {
        fs::remove_file(demo.folder.path().join(path)).expect("delete");
    }
    for (path, text) in to {
        if from.get(path) != Some(text) {
            demo.write(path, text);
        }
    }
}

/// Runs the project and returns the state of each step. Those that wrote down
/// that they ran are returned too, once for each time.
fn run(demo: &Demo) -> (BTreeMap<String, String>, Vec<String>) {
    let place = demo.folder.path().join(RAN);
    let _ = fs::remove_dir_all(&place);
    fs::create_dir(&place).expect("create");
    let ended = cakrawala(demo, &["run"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let name = |entry: std::io::Result<fs::DirEntry>| {
        let name = entry.expect("entry").file_name();
        let name = name.to_str().expect("text").split('-').next();
        name.expect("a name").to_owned()
    };
    let mut ran: Vec<String> = fs::read_dir(&place).expect("folder").map(name).collect();
    ran.sort();
    (lines(&ended.errors), ran)
}

fn done(states: &BTreeMap<String, String>) -> BTreeSet<&str> {
    let done = states.iter().filter(|(_, state)| state.starts_with("done"));
    done.map(|(name, _)| &name[..]).collect()
}

/// What each step gave, as text.
fn results(demo: &Demo, states: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let project = project::load(demo.folder.path()).expect("a valid project");
    let data = Data::look(&project, &demo.store, &duck(), &approved(), &KEEP_GOING);
    let recipes = recipe::recipes(&project, &data, &demo.store).expect("recipes");
    let mut found = BTreeMap::new();
    for (name, state) in states {
        if !state.starts_with("done") && !state.starts_with("unchanged") {
            found.insert(name.clone(), state.clone());
            continue;
        }
        let recipe = recipes[name].as_ref().expect("a recipe");
        let saved = demo.store.get(&recipe.key()).expect("read").expect(name);
        for (output, result) in saved.results {
            let text = match result.kind {
                Type::Table => rows(&result.path, "*COLUMNS(*)").join("\n"),
                Type::Folder => folder(&result.path),
                _ => read(&result.path),
            };
            found.insert(format!("{name}.{output}"), text);
        }
    }
    found
}

fn folder(path: &Path) -> String {
    let entries = fs::read_dir(path).expect("folder");
    let mut paths: Vec<_> = entries.map(|entry| entry.expect("entry").path()).collect();
    paths.sort();
    let text = |path: &std::path::PathBuf| format!("{:?}: {}", path.file_name(), read(path));
    paths.iter().map(text).collect()
}

/// One edit of a project that is up to date, and everything that has to hold
/// after it. `steps` have to run. `ran` is what they have to write down, if they
/// can.
fn check(demo: &Demo, before: &Files, edit: &Edit<'_>, able: &[&str]) {
    let Edit { what, after, ran } = edit;
    let steps: BTreeSet<&str> = ran.iter().copied().collect();
    let mut written: Vec<&str> = ran.to_vec();
    written.retain(|step| able.contains(step));
    written.sort_unstable();

    change(demo, before, after);
    if !guard().has_sandbox().expect("known") {
        // There, a new program is a new question. With a sandbox, the first yes is enough.
        approve(demo);
    }
    let (states, wrote) = run(demo);
    assert_eq!(done(&states), steps, "{what}: {states:?}");
    assert_eq!(wrote, written, "{what}");
    let fresh = make(after);
    let (fresh_states, _) = run(&fresh);
    assert_eq!(
        results(demo, &states),
        results(&fresh, &fresh_states),
        "{what}"
    );

    let nothing = (BTreeSet::new(), Vec::new());
    let (states, wrote) = run(demo);
    assert_eq!((done(&states), wrote), nothing, "{what}, a second time");
    change(demo, after, before);
    let (states, wrote) = run(demo);
    assert_eq!((done(&states), wrote), nothing, "{what}, after undoing it");
}

struct Edit<'a> {
    what: String,
    after: Files,
    /// The steps that have to run. One with `for_each` is here once per file.
    ran: Vec<&'a str>,
}

/// Commands and Python steps, which can write down that they ran.
const ABLE: [&str; 7] = ["word", "note", "each", "many", "few", "last", "alone"];

fn every_kind() -> Files {
    let step = script(
        "echo > \"ran/$1-$$\"\nif [ -f \"$2\" ]; then cat \"$2\"; else echo \"$1 $2\"; cat; fi\n",
        "New-Item \"ran/$($args[0])-$PID\" | Out-Null\n\
         if ($args[1] -and (Test-Path $args[1])) { Get-Content $args[1] }\n\
         else { \"$($args[0]) $($args[1])\"; $input }\n",
    );
    let run = step.run;
    let manifest = format!(
        r#"[project]
name = "gate"
format = 1

[nodes.t]
data = "t.csv"
[nodes.sales]
data = "sales/"

# Runs inside the steps that read it.
[nodes.clean]
code = "clean.sql"
inputs = ["t"]

[nodes.total]
code = "total.sql"
inputs = ["clean"]
[nodes.word]
{FREE}run = [{run}, "word", "{{letter}}"]
inputs = ["total"]
settings = {{ letter = "a" }}
gives = "txt"
[nodes.note]
{FREE}code = "note.py"
inputs = ["word"]
gives = "txt"

[nodes.kept]
code = "kept.sql"
inputs = ["clean"]
save = true
[nodes.peak]
code = "peak.sql"
inputs = ["kept"]

[nodes.each]
{FREE}run = [{run}, "each", "{{sales}}"]
inputs = ["sales"]
for_each = "sales"
uses = ["extra.txt"]
gives = "csv"
[nodes.shops]
code = "shops.sql"
inputs = ["each"]

[nodes.big]
code = "big.sql"
inputs = ["clean"]
gives = "choice"
[nodes.many]
{FREE}run = [{run}, "many", "one"]
gives = "txt"
after = ["big.yes"]
[nodes.few]
{FREE}run = [{run}, "few", "two"]
gives = "txt"
after = ["big.no"]
[nodes.last]
{FREE}run = [{run}, "last", "three"]
inputs = {{ text = ["many", "few"] }}
gives = "txt"

[nodes.alone]
{FREE}run = [{run}, "alone", "four"]
gives = "txt"
"#
    );
    files(&[
        ("cakrawala.toml", &manifest),
        step.file,
        ("t.csv", "a\n1\n2\n"),
        ("sales/x.csv", "a\n10\n"),
        ("sales/y.csv", "a\n20\n"),
        ("extra.txt", "one\n"),
        ("clean.sql", "SELECT a + 1 AS a FROM t"),
        ("total.sql", "SELECT sum(a) AS a FROM clean"),
        ("kept.sql", "SELECT a * 10 AS a FROM clean"),
        ("peak.sql", "SELECT max(a) AS a FROM kept"),
        ("shops.sql", "SELECT sum(a) AS a FROM each"),
        ("big.sql", "SELECT max(a) > 2 AS yes FROM clean"),
        (
            "note.py",
            "from pathlib import Path\n\ndef run(word):\n    Path('ran/note').touch()\n    return 'note 1: ' + word.read_text()\n",
        ),
        (
            "pyproject.toml",
            "[project]\nname = \"gate\"\nversion = \"0\"\nrequires-python = \">=3.10\"\n",
        ),
        (
            "uv.lock",
            "version = 1\nrequires-python = \">=3.10\"\n\n[[package]]\nname = \"gate\"\nversion = \"0\"\nsource = { virtual = \".\" }\n",
        ),
    ])
}

/// The path, the text to replace, what comes instead, and what has to run.
type Change = (
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
);

/// Written by hand. No two of them may lead to the same value, because a step
/// then has its result already.
const CHANGES: &[Change] = &[
    // Data.
    (
        "t.csv",
        "2",
        "3",
        &["total", "word", "note", "kept", "peak", "big"],
    ),
    ("sales/x.csv", "10", "11", &["each", "shops"]),
    ("sales/new.csv", "", "a\n30\n", &["each", "shops"]),
    // SQL: inside others, in a chain, saved, and at the end.
    (
        "clean.sql",
        "+ 1",
        "+ 2",
        &["total", "word", "note", "kept", "peak", "big"],
    ),
    (
        "total.sql",
        "sum(a)",
        "sum(a) + 100",
        &["total", "word", "note"],
    ),
    ("kept.sql", "10", "11", &["kept", "peak"]),
    ("peak.sql", "max", "min", &["peak"]),
    ("shops.sql", "sum", "max", &["shops"]),
    // Commands and Python.
    (
        "cakrawala.toml",
        "letter = \"a\"",
        "letter = \"b\"",
        &["word", "note"],
    ),
    ("note.py", "note 1", "note 2", &["note"]),
    ("cakrawala.toml", "\"four\"", "\"five\"", &["alone"]),
    // It gives the same as before, so nothing after it runs.
    ("extra.txt", "one", "two", &["each", "each"]),
    // Choices: the same answer, the other answer, and each of the branches.
    ("big.sql", "> 2", "> 1", &["big"]),
    ("big.sql", "> 2", "> 9", &["big", "few", "last"]),
    ("cakrawala.toml", "\"one\"", "\"six\"", &["many", "last"]),
    ("cakrawala.toml", "\"two\"", "\"six\"", &[]),
    // Not a change of any node.
    ("cakrawala.toml", "# Runs inside", "# It runs inside", &[]),
];

fn check_changes(part: usize, parts: usize) {
    let before = every_kind();
    let demo = make(&before);
    let (states, _) = run(&demo);
    assert_eq!(states["few"], "skipped big said yes", "{states:?}");
    assert_eq!(states.len(), 12, "{states:?}");
    assert_eq!(done(&states).len(), 11, "{states:?}");
    for (path, from, to, ran) in CHANGES.iter().skip(part).step_by(parts) {
        let mut after = before.clone();
        let text = after.entry((*path).to_owned()).or_default();
        assert!(text.contains(from), "{path} has no {from}");
        *text = text.replacen(from, to, 1);
        let edit = Edit {
            what: format!("{path}: {from} becomes {to}"),
            after,
            ran: ran.to_vec(),
        };
        check(&demo, &before, &edit, &ABLE);
    }
}

in_parts! { check_changes: an_edit_runs_only_what_depends_on_it => one two three four five six }

/// Numbers that look random and are the same each time.
struct Dice(u64);

impl Dice {
    fn below(&mut self, most: usize) -> usize {
        // From Knuth's MMIX. The high bits are the better ones.
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).expect("fits") % most
    }
}

const NODES: usize = 12;

/// Every node reads one or two before it. Returns those too.
fn random_project(dice: &mut Dice) -> (Files, Vec<BTreeSet<usize>>) {
    let mut manifest =
        "[project]\nname = \"random\"\nformat = 1\n[nodes.start]\ndata = \"start.csv\"\n"
            .to_owned();
    let mut all = files(&[("start.csv", "v\n7\n")]);
    let mut reads = Vec::new();
    for node in 0..NODES {
        let count = dice.below(2) + 1;
        let from: BTreeSet<usize> = match node {
            0 => BTreeSet::new(),
            _ => (0..count).map(|_| dice.below(node)).collect(),
        };
        let mut names: Vec<String> = from.iter().map(|other| format!("n{other}")).collect();
        if names.is_empty() {
            names.push("start".to_owned());
        }
        let sum: Vec<String> = names
            .iter()
            .enumerate()
            .map(|(index, name)| format!("{name}.v * {}", index + 3))
            .collect();
        let sql = format!(
            "SELECT ({} + {node}) % 1000003 AS v FROM {}",
            sum.join(" + "),
            names.join(", ")
        );
        all.insert(format!("n{node}.sql"), sql);
        manifest += &format!("[nodes.n{node}]\ncode = \"n{node}.sql\"\ninputs = {names:?}\n");
        if dice.below(4) == 0 {
            manifest += "save = true\n";
        }
        reads.push(from);
    }
    all.insert("cakrawala.toml".to_owned(), manifest);
    (all, reads)
}

/// Edits each node in turn. Of several parts, each has nodes of its own.
fn check_random(seed: u64, part: usize, parts: usize) {
    let (before, reads) = random_project(&mut Dice(seed));
    let demo = make(&before);
    let (states, _) = run(&demo);
    assert_eq!(done(&states).len(), states.len(), "{states:?}");
    for edited in (part..NODES).step_by(parts) {
        // A node comes after everything it reads.
        let mut touched = BTreeSet::from([edited]);
        for (node, from) in reads.iter().enumerate() {
            if !from.is_disjoint(&touched) {
                touched.insert(node);
            }
        }
        let mut after = before.clone();
        let sql = after.get_mut(&format!("n{edited}.sql")).expect("SQL");
        // Not the same number for each: a step that is made exactly like an
        // earlier one gets its result and does not run.
        let number = 500 + edited;
        *sql = sql.replace(&format!(" + {edited})"), &format!(" + {number})"));
        // Without those that run inside others.
        let names = states.keys().map(|name| &name[..]);
        let ran = names.filter(|name| {
            let node = name.trim_start_matches('n').parse().expect("number");
            touched.contains(&node)
        });
        let edit = Edit {
            what: format!("project {seed}, n{edited}"),
            ran: ran.collect(),
            after,
        };
        assert_ne!(edit.after, before);
        check(&demo, &before, &edit, &[]);
    }
}

fn check_random_1(part: usize, parts: usize) {
    check_random(1, part, parts);
}

fn check_random_2(part: usize, parts: usize) {
    check_random(2, part, parts);
}

in_parts! { check_random_1: an_edit_in_a_random_project_runs_only_what_depends_on_it => one two three four }
in_parts! { check_random_2: an_edit_in_another_random_project_runs_only_what_depends_on_it => one two three four }

/// `cargo test --test gate many -- --ignored` tries more of them.
#[test]
#[ignore = "takes a minute"]
fn many_random_projects() {
    let next = std::sync::atomic::AtomicU64::new(3);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if seed > 22 {
                        break;
                    }
                    check_random(seed, 0, 1);
                }
            });
        }
    });
}
