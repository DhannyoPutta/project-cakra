//! Installing the packages of a Python step runs none of their code, and none of
//! the project's, because `uv` works outside the sandbox.
#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

mod common;

use common::{Demo, duck, only, read};

const HEAD: &str = "[project]\nname = \"p\"\nversion = \"0\"\nrequires-python = \">=3.10\"\n";
const LOCK: &str = "version = 1\nrevision = 3\nrequires-python = \">=3.10\"\n\n";

/// A step `x` that gives `ok`, and a folder with packages from a stranger. Their
/// code writes a file `ran`, which the sandbox would refuse.
struct Place {
    demo: Demo,
    packages: tempfile::TempDir,
}

impl Place {
    fn new() -> Self {
        let nodes = "[nodes.x]\ncode = \"x.py\"\ngives = \"txt\"\nreuse = false\n";
        let demo = Demo::new(nodes, &[("x.py", "def run(): return 'ok'\n")]);
        let packages = tempfile::tempdir().expect("folder");
        let place = Self { demo, packages };
        place.write_project("", "");
        place
    }

    /// `more` comes at the end of `pyproject.toml`. `package` is where the package
    /// `thing` is found, as in `uv.lock`, or nothing if there is none.
    fn write_project(&self, more: &str, package: &str) {
        let (mut project, mut lock) = (HEAD.to_owned(), LOCK.to_owned());
        lock += "[[package]]\nname = \"p\"\nversion = \"0\"\nsource = { virtual = \".\" }\n";
        if !package.is_empty() {
            project += "dependencies = [\"thing\"]\n";
            let from = self.packages.path().display();
            project += &format!("[tool.uv]\nno-index = true\nfind-links = [\"{from}\"]\n");
            lock += "dependencies = [{ name = \"thing\" }]\n\
                     [package.metadata]\nrequires-dist = [{ name = \"thing\" }]\n";
            lock += &format!(
                "\n[[package]]\nname = \"thing\"\nversion = \"1.0\"\nsource = {{ registry = \"{from}\" }}\n{package}\n"
            );
        }
        self.demo.write("pyproject.toml", &(project + more));
        self.demo.write("uv.lock", &lock);
    }

    /// Python that notes that it ran.
    fn note(&self) -> String {
        format!("open({:?}, 'w').close()", self.ran())
    }

    fn ran(&self) -> PathBuf {
        self.demo.folder.path().join("ran")
    }

    /// A program that notes that it ran.
    fn program(&self, path: &Path) {
        fs::create_dir_all(path.parent().expect("parent")).expect("create");
        let text = format!("#!/bin/sh\ntouch '{}'\nexit 1\n", self.ran().display());
        let _ = fs::remove_file(path);
        fs::write(path, text).expect("write");
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("allow");
    }

    fn wheel(&self) -> String {
        let folder = tempfile::tempdir().expect("folder");
        let name = "thing-1.0-py3-none-any.whl";
        for (path, text) in [
            ("thing.pth", format!("import os; {}\n", self.note())),
            (
                "thing-1.0.dist-info/METADATA",
                "Metadata-Version: 2.1\nName: thing\nVersion: 1.0\n".to_owned(),
            ),
            (
                "thing-1.0.dist-info/WHEEL",
                "Wheel-Version: 1.0\nRoot-Is-Purelib: true\nTag: py3-none-any\n".to_owned(),
            ),
            (
                "thing-1.0.dist-info/RECORD",
                "thing.pth,,\nthing-1.0.dist-info/METADATA,,\nthing-1.0.dist-info/WHEEL,,\nthing-1.0.dist-info/RECORD,,\n".to_owned(),
            ),
        ] {
            let path = folder.path().join(path);
            fs::create_dir_all(path.parent().expect("parent")).expect("create");
            fs::write(path, text).expect("write");
        }
        let done = Command::new("python3")
            .args(["-m", "zipfile", "-c"])
            .arg(self.packages.path().join(name))
            .args(["thing.pth", "thing-1.0.dist-info/"])
            .current_dir(folder.path())
            .status();
        assert!(done.expect("start").success());
        format!("wheels = [{{ path = \"{name}\" }}]")
    }

    fn run(&self) -> Result<String, String> {
        let saved = self.demo.run(&duck()).map_err(|error| error.to_string())?;
        Ok(read(only(&saved)))
    }

    /// The folder where the packages are.
    fn installed(&self) -> PathBuf {
        let all = fs::read_dir(self.demo.folder.path().join(".cakrawala/python"));
        let mut all = all.expect("folder").flatten().map(|entry| entry.path());
        all.find(|path| path.is_dir()).expect("one")
    }
}

/// Python runs the lines of a `.pth` file whenever it starts, also when `uv`
/// starts it to ask something.
#[test]
fn a_package_runs_nothing_while_it_is_installed() {
    for more in ["", "compile-bytecode = true\n"] {
        let place = Place::new();
        let wheel = place.wheel();
        place.write_project(more, &wheel);
        for _ in 0..2 {
            assert_eq!(place.run().as_deref(), Ok("ok"));
            assert!(!place.ran().exists(), "{more}");
        }
    }
}

#[test]
fn a_package_that_has_to_be_built_is_refused_in_plain_words() {
    let place = Place::new();
    let source = "sdist = { path = \"thing-1.0.tar.gz\" }";
    place.write_project("no-build = false\n", source);
    fs::write(place.packages.path().join("thing-1.0.tar.gz"), "").expect("write");
    let problem = place.run().expect_err("refused");
    assert!(
        problem.ends_with(
            "the package `thing` 1.0 has no ready-made file for this computer. Building it would run its code outside the sandbox, so Cakrawala does not do that: use another version or package"
        ),
        "{problem}"
    );
}

/// What lies around in a project is not run, and not needed either.
#[test]
fn uv_runs_no_program_of_the_project() {
    let place = Place::new();
    let folder = place.demo.folder.path();
    for path in [".venv/bin/python", "evil", "3.12"] {
        place.program(&folder.join(path));
    }
    place.demo.write(".venv/pyvenv.cfg", "home = /usr/bin\n");
    assert_eq!(place.run().as_deref(), Ok("ok"));
    assert!(!place.ran().exists());
    for file in [".python-version", ".python-versions"] {
        place.demo.write(file, "# ours\n./evil\n");
        let problem = place.run().expect_err("a path");
        let expected = format!("`./evil` in `{file}` is not a version of Python");
        assert!(problem.contains(&expected), "{problem}");
        assert!(!place.ran().exists());
        fs::remove_file(folder.join(file)).expect("delete");
    }
}

/// Everything in the two files that makes uv run code, or load something that
/// was not checked.
#[test]
fn settings_that_make_uv_run_code_are_refused() {
    let backend =
        "[build-system]\nrequires = []\nbuild-backend = \"backend\"\nbackend-path = [\".\"]\n";
    for (project, expected) in [
        (
            format!("dynamic = [\"dependencies\"]\n{backend}"),
            "`dynamic` in `pyproject.toml` has `dependencies`",
        ),
        (
            format!("dynamic = [\"optional-dependencies\"]\n{backend}"),
            "`dynamic` in `pyproject.toml` has `optional-dependencies`",
        ),
        (
            "[tool.uv.workspace]\nmembers = [\"lib\"]\n".to_owned(),
            "`tool.uv.workspace` in `pyproject.toml`",
        ),
        (
            "dependencies = [\"lib\"]\n[tool.uv.sources]\nlib = { path = \"lib\", editable = true }\n".to_owned(),
            "`lib` in `pyproject.toml` comes from a folder or file",
        ),
        (
            "dependencies = [\"lib\"]\n[tool.uv.sources]\nlib = [{ path = \"lib\" }]\n".to_owned(),
            "`lib` in `pyproject.toml` comes from a folder or file",
        ),
        (
            "dependencies = [\"lib @ file:///nowhere/lib\"]\n".to_owned(),
            "`lib @ file:///nowhere/lib` in `pyproject.toml` comes from a folder or file",
        ),
        (
            "[dependency-groups]\nmore = [\"lib@file:///nowhere/lib\"]\n".to_owned(),
            "`lib@file:///nowhere/lib` in `pyproject.toml` comes from a folder or file",
        ),
        (
            "[tool.uv]\npython-downloads-json-url = \"list.json\"\n".to_owned(),
            "`python-downloads-json-url` in `pyproject.toml`",
        ),
        (
            "[tool.uv]\ncache-dir = \"cache\"\n".to_owned(),
            "`cache-dir` in `pyproject.toml`",
        ),
    ] {
        let place = Place::new();
        place.demo.write("pyproject.toml", &format!("{HEAD}{project}"));
        let note = place.note();
        place.demo.write(
            "backend.py",
            &format!("{note}\ndef prepare_metadata_for_build_editable(d, c=None): raise 1\n"),
        );
        let problem = place.run().expect_err(expected);
        assert!(problem.contains(expected), "{problem}");
        assert!(!place.ran().exists(), "{expected}");
    }
    let place = Place::new();
    place.demo.write("uv.toml", "cache-dir = \"cache\"\n");
    let problem = place.run().expect_err("the cache");
    assert!(problem.contains("`cache-dir` in `uv.toml`"), "{problem}");
    fs::remove_file(place.demo.folder.path().join("uv.toml")).expect("delete");

    // The other file can lead to a folder too, even if nothing asks for it.
    let lock = read(&place.demo.folder.path().join("uv.lock"));
    let folder =
        "\n[[package]]\nname = \"lib\"\nversion = \"0\"\nsource = { editable = \"lib\" }\n";
    place.demo.write("uv.lock", &format!("{lock}{folder}"));
    let problem = place.run().expect_err("a folder");
    assert!(
        problem.contains("`lib` in `uv.lock` comes from a folder or file"),
        "{problem}"
    );
}

/// Only the version comes from the project's own code, and nobody needs it.
#[test]
fn a_project_can_work_out_its_own_version() {
    let place = Place::new();
    place.demo.write(
        "pyproject.toml",
        "[project]\nname = \"p\"\ndynamic = [\"version\"]\nrequires-python = \">=3.10\"\n\
         [build-system]\nrequires = [\"hatchling\", \"hatch-vcs\"]\nbuild-backend = \"hatchling.build\"\n",
    );
    place.demo.write(
        "uv.lock",
        &format!("{LOCK}[[package]]\nname = \"p\"\nsource = {{ editable = \".\" }}\n"),
    );
    assert_eq!(place.run().as_deref(), Ok("ok"));
}

/// A downloaded project can bring a `.cakrawala` folder too.
#[test]
fn packages_that_came_with_a_project_are_not_used() {
    let place = Place::new();
    place.run().expect("it runs");
    let installed = place.installed();
    let python = installed.join("bin/python");
    place.program(&python);
    assert_eq!(place.run().as_deref(), Ok("ok"));
    assert!(!place.ran().exists());

    // Everything in this folder would be open to the step. The store refuses it.
    let home = tempfile::tempdir().expect("folder");
    let moved = home.path().join("moved");
    fs::rename(&installed, &moved).expect("move");
    fs::write(moved.join("secret"), "a decoy key").expect("write");
    symlink(&moved, &installed).expect("link");
    let code = format!(
        "from pathlib import Path\ndef run(): return Path({:?}).read_text()\n",
        moved.join("secret")
    );
    place.demo.write("x.py", &code);
    let problem = place.run().expect_err("outside");
    assert!(problem.contains("is a link to another place"), "{problem}");
    assert!(moved.join("secret").exists());
}
