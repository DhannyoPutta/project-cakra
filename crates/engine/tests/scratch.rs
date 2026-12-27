//! What trying a few lines may not change: what the user agreed to, and what other steps are.

use std::fs;
use std::path::Path;

use cakrawala_engine::approval::Approvals;
use cakrawala_engine::project;
use cakrawala_engine::scratch::{self, Language};

const PYPROJECT: &str = "[project]\nname = \"p\"\nversion = \"0\"\nrequires-python = \">=3.10\"\n";
const LOCK: &str = "version = 1\n";

struct Demo {
    folder: tempfile::TempDir,
    home: tempfile::TempDir,
}

impl Demo {
    fn new(nodes: &str, files: &[(&str, &str)]) -> Self {
        let demo = Self {
            folder: tempfile::tempdir().expect("folder"),
            home: tempfile::tempdir().expect("folder"),
        };
        demo.write("a.csv", "n\n1\n");
        demo.write("pyproject.toml", PYPROJECT);
        demo.write("uv.lock", LOCK);
        for (name, text) in files {
            demo.write(name, text);
        }
        demo.fill(nodes);
        demo
    }

    fn fill(&self, nodes: &str) {
        let start = "[project]\nname = \"demo\"\nformat = 1\n[nodes.a]\ndata = \"a.csv\"\n";
        self.write("cakrawala.toml", &format!("{start}{nodes}"));
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.path().join(name), text).expect("write");
    }

    fn path(&self) -> &Path {
        self.folder.path()
    }

    fn approvals(&self) -> Approvals {
        Approvals::new(self.home.path())
    }

    /// Says yes to these lines, as somebody does who tries them.
    fn allow(&self, text: &str, has_sandbox: bool) {
        let tried = scratch::load(self.path(), Language::Python, text).expect("fine");
        let approvals = self.approvals();
        let question = approvals.question(&tried.project, has_sandbox);
        let question = question.expect("read").expect("a question");
        approvals.allow(&question).expect("remembered");
        let is_approved = approvals.is_approved(&tried.project, has_sandbox);
        assert!(is_approved.expect("read"), "the next one asks no more");
    }

    fn is_approved(&self, has_sandbox: bool) -> bool {
        let project = project::load(self.path()).expect("a valid project");
        let approvals = self.approvals();
        approvals.is_approved(&project, has_sandbox).expect("read")
    }
}

/// Otherwise a project could wait for that yes, and then come with a step of the same name.
#[test]
fn a_yes_to_a_try_is_none_to_the_project() {
    let step = "[nodes.scratchpad]\ncode = \"scratchpad.py\"\n";
    for has_sandbox in [true, false] {
        let demo = Demo::new("", &[]);
        demo.allow("a", has_sandbox);
        demo.write("scratchpad.py", "def run():\n    return 1\n");
        demo.fill(&format!("{step}gives = \"value\"\n"));
        assert!(!demo.is_approved(has_sandbox), "sandbox: {has_sandbox}");
        // It is asked about like any other.
        let project = project::load(demo.path()).expect("a valid project");
        let asked = demo.approvals().check(&project, has_sandbox).expect("read");
        assert!(asked.is_err(), "sandbox: {has_sandbox}");
    }
}

/// The rest of the project was allowed before, and would only hide what is new.
#[test]
fn a_try_asks_only_about_its_own_lines() {
    let nodes = "[nodes.b]\ncode = \"b.py\"\ninputs = [\"a\"]\ngives = \"value\"\n";
    let demo = Demo::new(nodes, &[("b.py", "def run(a):\n    return 1\n")]);
    let approvals = demo.approvals();
    let project = project::load(demo.path()).expect("a valid project");
    let asked = |project: &project::Project| {
        let question = approvals.question(project, false).expect("read");
        let question = question.expect("a question");
        let steps = question.wants.iter().map(|want| want.node.clone());
        (steps.collect::<Vec<_>>(), question)
    };
    let (steps, question) = asked(&project);
    assert_eq!(steps, ["b"]);
    let tried = scratch::load(demo.path(), Language::Python, "b + 1").expect("fine");
    assert_eq!(asked(&tried.project).0, ["b", "scratchpad"]);
    approvals.allow(&question).expect("remembered");
    assert_eq!(asked(&tried.project).0, ["scratchpad"]);
}

/// A file of the project can have the name that the lines would get.
#[test]
fn the_lines_take_the_place_of_no_other_code() {
    let nodes = "[nodes.b]\ncode = \"scratchpad.sql\"\ninputs = [\"a\"]\n";
    let demo = Demo::new(nodes, &[("scratchpad.sql", "SELECT n FROM a")]);
    let tried = scratch::load(demo.path(), Language::Sql, "SELECT n + 1 AS more FROM b");
    let tried = tried.expect("fine");
    assert_eq!(tried.step, "scratchpad_2");
}

/// It is read before anybody said yes to the project.
#[cfg(unix)]
#[test]
fn the_list_of_packages_is_not_read_through_a_link() {
    let demo = Demo::new("", &[]);
    let list = demo.path().join("pyproject.toml");
    fs::remove_file(&list).expect("gone");
    // It never ends.
    std::os::unix::fs::symlink("/dev/zero", &list).expect("link");
    let tried = scratch::load(demo.path(), Language::Python, "import polars\na");
    let mistake = tried.expect_err("a link");
    assert!(
        mistake.message.contains("outside the project"),
        "{mistake:?}"
    );
}
