//! When may a saved result be reused? Checks keys and the store together.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use cakrawala_engine::approval::Approved;
use cakrawala_engine::command::Type;
use cakrawala_engine::project;
use cakrawala_engine::recipe::{self, Data, Recipe, Unknown};
use cakrawala_engine::run::{Engine, Failure, Job};
use cakrawala_engine::store::Store;

const HEADER: &str = "[project]\nname = \"demo\"\nformat = 1\n";
const CHAIN: &str = "[nodes.trips]\ndata = \"t.csv\"\n\
    [nodes.clean]\ncode = \"clean.sql\"\ninputs = [\"trips\"]\n\
    [nodes.total]\ncode = \"total.sql\"\ninputs = [\"clean\"]\n\
    [nodes.other]\ncode = \"other.sql\"\ninputs = [\"trips\"]\n";
const CHAIN_FILES: &[(&str, &str)] = &[
    ("t.csv", "a\n1\n2\n"),
    ("clean.sql", "SELECT a\nFROM trips\n"),
    ("total.sql", "SELECT sum(a) FROM clean"),
    ("other.sql", "SELECT max(a) FROM trips"),
];

/// Stands in for the network. The address says what the server would answer.
struct FakeEngine;

impl Engine for FakeEngine {
    fn run(&self, _: &Job, _: &AtomicBool) -> Result<(), Failure> {
        unreachable!("these tests only work out keys")
    }

    fn remote_version(&self, address: &str, _: &AtomicBool) -> Result<Option<String>, Failure> {
        match address.rsplit_once("?says=").map(|(_, answer)| answer) {
            Some("nothing") => Ok(None),
            Some(version) => Ok(Some(version.to_owned())),
            None => Err(Failure::new("no such server")),
        }
    }
}

struct Demo {
    folder: tempfile::TempDir,
}

impl Demo {
    fn new(nodes: &str, files: &[(&str, &str)]) -> Self {
        let demo = Self {
            folder: tempfile::tempdir().expect("temporary folder"),
        };
        demo.write("cakrawala.toml", &format!("{HEADER}{nodes}"));
        for (path, content) in files {
            demo.write(path, content);
        }
        demo
    }

    fn write(&self, path: &str, content: &str) {
        std::fs::write(self.folder.path().join(path), content).expect("write file");
    }

    fn store(&self) -> Store {
        Store::new(self.folder.path())
    }

    fn recipes(&self) -> BTreeMap<String, Result<Recipe, Unknown>> {
        recipes(self.folder.path())
    }

    /// The key of each node, or the reason it has none.
    fn keys(&self) -> BTreeMap<String, String> {
        let text = |recipe: Result<Recipe, Unknown>| match recipe {
            Ok(recipe) => recipe.key().to_string(),
            Err(unknown) => format!("{}: {}", unknown.node, unknown.reason),
        };
        self.recipes()
            .into_iter()
            .map(|(name, recipe)| (name, text(recipe)))
            .collect()
    }

    fn save(&self, node: &str, content: &str) {
        let recipe = self.recipes()[node].clone().expect("a recipe");
        let store = self.store();
        let draft = store.draft().expect("draft");
        std::fs::write(draft.result("output", &Type::Table), content).expect("write draft");
        let gives = BTreeMap::from([("output".to_owned(), Type::Table)]);
        store.save(&recipe, draft, &gives).expect("save");
    }
}

fn recipes(folder: &Path) -> BTreeMap<String, Result<Recipe, Unknown>> {
    let project = project::load(folder).expect("a valid project");
    let data = Data::look(
        &project,
        &Store::new(folder),
        &FakeEngine,
        &Approved::without_asking(&std::env::temp_dir()),
        &AtomicBool::new(false),
    );
    recipe::recipes(&project, &data, &Store::new(folder)).expect("readable store")
}

fn changed(before: &BTreeMap<String, String>, after: &BTreeMap<String, String>) -> Vec<String> {
    before
        .iter()
        .filter(|(name, key)| after[*name] != **key)
        .map(|(name, _)| name.clone())
        .collect()
}

/// CI runs this on Linux, Windows and macOS, so it proves they agree. The value
/// changes when DuckDB or the recipe format changes, and then all old results
/// are recomputed.
#[test]
fn every_system_gives_the_example_the_same_key() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/taxi");
    let recipe = recipes(&folder)["by_zone"].clone().expect("a recipe");
    assert_eq!(
        recipe.key().to_string(),
        "a2d377312b2b5ba8e365366feac3ff15904043d697c9a691df48438a8b8350f3"
    );
}

#[test]
fn editing_a_node_changes_it_and_what_follows() {
    let demo = Demo::new(CHAIN, CHAIN_FILES);
    let before = demo.keys();
    assert_eq!(changed(&before, &demo.keys()), Vec::<String>::new());
    demo.write("clean.sql", "SELECT a + 1 AS a FROM trips");
    assert_eq!(changed(&before, &demo.keys()), ["clean", "total"]);
}

#[test]
fn editing_data_changes_everything_built_on_it() {
    let demo = Demo::new(CHAIN, CHAIN_FILES);
    let before = demo.keys();
    demo.write("t.csv", "a\n1\n3\n");
    let after = demo.keys();
    assert_eq!(
        changed(&before, &after),
        ["clean", "other", "total", "trips"]
    );
}

#[test]
fn windows_line_endings_in_code_change_nothing() {
    let demo = Demo::new(CHAIN, CHAIN_FILES);
    let before = demo.keys();
    demo.write("clean.sql", "SELECT a\r\nFROM trips\r\n");
    assert_eq!(changed(&before, &demo.keys()), Vec::<String>::new());
}

#[test]
fn swapping_two_inputs_changes_the_key() {
    let nodes = |low, high| {
        format!(
            "[nodes.low]\ndata = \"{low}\"\n[nodes.high]\ndata = \"{high}\"\n\
             [nodes.pairs]\ncode = \"pairs.sql\"\ninputs = [\"low\", \"high\"]\n"
        )
    };
    let demo = Demo::new(
        &nodes("one.csv", "two.csv"),
        &[
            ("one.csv", "a\n1\n"),
            ("two.csv", "a\n2\n"),
            ("pairs.sql", "SELECT * FROM low JOIN high ON low.a < high.a"),
        ],
    );
    let before = demo.keys();
    demo.write(
        "cakrawala.toml",
        &format!("{HEADER}{}", nodes("two.csv", "one.csv")),
    );
    assert_eq!(changed(&before, &demo.keys()), ["high", "low", "pairs"]);
}

#[test]
fn renaming_a_file_changes_nothing() {
    let demo = Demo::new(CHAIN, CHAIN_FILES);
    let before = demo.keys();
    demo.write("moved.csv", "a\n1\n2\n");
    demo.write(
        "cakrawala.toml",
        &format!("{HEADER}{}", CHAIN.replace("t.csv", "moved.csv")),
    );
    assert_eq!(changed(&before, &demo.keys()), Vec::<String>::new());
}

const DRAW: &str = "[nodes.drawn]\ncode = \"drawn.sql\"\n\
    [nodes.after]\ncode = \"after.sql\"\ninputs = [\"drawn\"]\n";
const DRAW_FILES: &[(&str, &str)] = &[
    ("drawn.sql", "SELECT random() AS r"),
    ("after.sql", "SELECT r * 2 FROM drawn"),
];

#[test]
fn nodes_after_a_random_one_follow_its_saved_result() {
    let demo = Demo::new(DRAW, DRAW_FILES);
    let unsaved = demo.keys();
    assert_eq!(
        unsaved["after"],
        "drawn: it can differ between runs and has no saved result yet"
    );

    demo.save("drawn", "0.25");
    let first = demo.keys();
    assert_eq!(first["drawn"], unsaved["drawn"]);
    assert_ne!(first["after"], unsaved["after"]);
    assert_eq!(changed(&first, &demo.keys()), Vec::<String>::new());

    demo.save("drawn", "0.75");
    assert_eq!(changed(&first, &demo.keys()), ["after"]);
}

#[test]
fn what_cannot_be_pinned_down_has_a_reason_and_no_key() {
    let demo = Demo::new(
        "[nodes.far]\ndata = \"https://example.invalid/a.parquet\"\n\
         [nodes.model]\nrun = [\"cakrawala-no-such-program\"]\ngives = \"csv\"\n\
         [nodes.join]\ncode = \"join.sql\"\ninputs = [\"far\", \"model\"]\n",
        &[("join.sql", "SELECT * FROM far, model")],
    );
    let keys = demo.keys();
    assert_eq!(keys["far"], "far: no such server");
    assert_eq!(
        keys["model"],
        "model: the program `cakrawala-no-such-program` is not installed on this computer"
    );
    assert_eq!(keys["join"], keys["far"]);
}

#[test]
fn a_remote_file_without_a_version_is_never_reused() {
    let keys = |answer: &str| {
        let nodes = format!(
            "[nodes.far]\ndata = \"https://example.invalid/a.csv?says={answer}\"\n\
             [nodes.clean]\ncode = \"clean.sql\"\ninputs = [\"far\"]\n"
        );
        let demo = Demo::new(&nodes, &[("clean.sql", "FROM far")]);
        (demo.keys(), demo.keys())
    };
    let (first, second) = keys("v1");
    assert_eq!(changed(&first, &second), Vec::<String>::new());
    assert_eq!(changed(&first, &keys("v2").0), ["clean", "far"]);

    let (first, second) = keys("nothing");
    assert_eq!(changed(&first, &second), ["clean", "far"]);
}

#[test]
fn a_saved_result_is_found_by_its_recipe() {
    let demo = Demo::new(CHAIN, CHAIN_FILES);
    let recipe = demo.recipes()["clean"].clone().expect("a recipe");
    assert!(demo.store().get(&recipe.key()).expect("get").is_none());

    demo.save("clean", "rows");
    let saved = demo
        .store()
        .get(&recipe.key())
        .expect("get")
        .expect("saved");
    assert_eq!(
        std::fs::read_to_string(&saved.results["output"].path).expect("read"),
        "rows"
    );
    assert_eq!(saved.recipe, recipe);

    demo.write("clean.sql", "SELECT 2 AS a FROM trips");
    let edited = demo.recipes()["clean"].clone().expect("a recipe");
    assert!(demo.store().get(&edited.key()).expect("get").is_none());
}

/// Another DuckDB may see other types in the same files.
#[test]
fn a_new_duckdb_joins_the_tables_of_a_step_again() {
    let step = |gives: &str| {
        let nodes = format!(
            "[nodes.t]\ndata = \"t\"\n\
             [nodes.x]\nrun = [\"cargo\", \"{{t}}\"]\ninputs = [\"t\"]\nfor_each = \"t\"\ngives = \"{gives}\"\n"
        );
        let demo = Demo::new(&nodes, &[]);
        std::fs::create_dir(demo.folder.path().join("t")).expect("folder");
        demo.write("t/a.csv", "n\n1\n");
        let mut project = project::load(demo.folder.path()).expect("a valid project");
        let mut key = |version: &str| {
            version.clone_into(&mut project.duckdb_version);
            let data = Data::look(
                &project,
                &demo.store(),
                &FakeEngine,
                &Approved::without_asking(&std::env::temp_dir()),
                &AtomicBool::new(false),
            );
            let recipes = recipe::recipes(&project, &data, &demo.store()).expect("store");
            recipes["x"].clone().expect("a recipe").key()
        };
        key("one") == key("two")
    };
    assert!(!step("csv") && !step("value"), "DuckDB joins these");
    assert!(step("txt"), "and has nothing to do with these");
}
