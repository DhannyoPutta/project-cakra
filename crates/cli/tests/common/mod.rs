//! Small projects that run in real processes.
// Each test file uses a part of this.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use cakrawala_engine::Problem;
use cakrawala_engine::duck::Duck;
use cakrawala_engine::project::{self, Kind};
use cakrawala_engine::recipe::{self, Data};
use cakrawala_engine::run::{self, Engine};
use cakrawala_engine::store::{Saved, Store};

pub const PROGRAM: &str = env!("CARGO_BIN_EXE_cakrawala");
pub static KEEP_GOING: AtomicBool = AtomicBool::new(false);

pub fn duck() -> Duck {
    Duck::new(PROGRAM.into())
}

/// The result as text, one line per row.
pub fn rows(result: &Path, columns: &str) -> Vec<String> {
    let duckdb = duckdb::Connection::open_in_memory().expect("open");
    let path = result.display().to_string().replace('\'', "''");
    duckdb
        .execute_batch(&format!("ATTACH '{path}' AS r (READ_ONLY)"))
        .expect("attach");
    duckdb
        .prepare(&format!(
            "SELECT concat_ws('|', {columns}) FROM r.result ORDER BY ALL"
        ))
        .expect("query")
        .query_map([], |row| row.get(0))
        .expect("query")
        .collect::<Result<_, _>>()
        .expect("rows")
}

/// The result of a step that gives one.
pub fn only(saved: &Saved) -> &Path {
    assert_eq!(saved.results.len(), 1);
    &saved.results["output"].path
}

pub struct Demo {
    pub folder: tempfile::TempDir,
    pub store: Store,
}

impl Demo {
    pub fn new(nodes: &str, files: &[(&str, &str)]) -> Self {
        let folder = tempfile::tempdir().expect("folder");
        let manifest = format!("[project]\nname = \"demo\"\nformat = 1\n{nodes}");
        std::fs::write(folder.path().join("cakrawala.toml"), manifest).expect("write");
        let store = Store::new(folder.path());
        let demo = Self { folder, store };
        for (path, content) in files {
            demo.write(path, content);
        }
        demo
    }

    pub fn write(&self, path: &str, content: &str) {
        let path = self.folder.path().join(path);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("create");
        std::fs::write(path, content).expect("write");
    }

    pub fn run(&self, engine: &dyn Engine) -> Result<Saved, Problem> {
        run_project(self.folder.path(), &self.store, engine)
    }
}

/// Runs every node in order and returns what each one gave.
pub fn run_all(
    folder: &Path,
    store: &Store,
    engine: &dyn Engine,
) -> Result<BTreeMap<String, Saved>, Problem> {
    let project = project::load(folder).expect("a valid project");
    let data = Data::look(&project, engine, &KEEP_GOING);
    let mut all = BTreeMap::new();
    for node in &project.nodes {
        if !matches!(node.kind, Kind::Data(_)) {
            let recipes = recipe::recipes(&project, &data, store).expect("recipes");
            let recipe = recipes[&node.name].clone().expect("a recipe");
            let saved = run::node(&project, node, &data, &recipe, store, engine, &KEEP_GOING)?;
            all.insert(node.name.clone(), saved);
        }
    }
    Ok(all)
}

/// Runs every node in order and returns what the last one gave.
pub fn run_project(folder: &Path, store: &Store, engine: &dyn Engine) -> Result<Saved, Problem> {
    let project = project::load(folder).expect("a valid project");
    let last = &project.nodes.last().expect("a node").name;
    let mut all = run_all(folder, store, engine)?;
    Ok(all.remove(last).expect("a node that runs"))
}
