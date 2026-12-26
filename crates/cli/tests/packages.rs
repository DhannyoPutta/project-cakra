//! Installing the packages of a Python step runs none of their code, and none of
//! the project's, because `uv` works outside the sandbox.
#![cfg(target_os = "linux")]

use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

mod common;

use cakrawala_engine::branch::Branch;
use cakrawala_engine::project;
use cakrawala_engine::recipe::{self, Data};
use common::{Demo, KEEP_GOING, duck, only, read};

const HEAD: &str = "[project]\nname = \"p\"\nversion = \"0\"\nrequires-python = \">=3.10\"\n";
const LOCK: &str = "version = 1\nrevision = 3\nrequires-python = \">=3.10\"\n\n";

/// A step `x` that gives `ok`, and a folder with packages from a stranger. Their
/// code writes a file `ran`, which the sandbox would refuse.
struct Place {
    demo: Demo,
    packages: PathBuf,
}

impl Place {
    fn new() -> Self {
        let nodes = "[nodes.x]\ncode = \"x.py\"\ngives = \"txt\"\nreuse = false\n";
        let demo = Demo::new(nodes, &[("x.py", "def run(): return 'ok'\n")]);
        let packages = demo.folder.path().join("wheels");
        fs::create_dir(&packages).expect("create");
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
            let from = self.packages.display();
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
        let name = self.pack(
            "thing",
            "thing.pth",
            &format!("import os; {}\n", self.note()),
        );
        self.locked(&name)
    }

    /// What the lock says about a package that is there.
    fn locked(&self, name: &str) -> String {
        let hash = sha256(&self.packages.join(name));
        format!("wheels = [{{ path = \"{name}\", hash = \"sha256:{hash}\" }}]")
    }

    /// Makes a package with one file, for `uv` to find, and returns its name.
    fn pack(&self, package: &str, file: &str, text: &str) -> String {
        self.pack_with(package, file, text, "")
    }

    /// `more` is what the package says about itself, such as what it needs.
    fn pack_with(&self, package: &str, file: &str, text: &str, more: &str) -> String {
        let folder = tempfile::tempdir().expect("folder");
        let about = format!("{package}-1.0.dist-info");
        let name = format!("{package}-1.0-py3-none-any.whl");
        for (path, text) in [
            (file.to_owned(), text.to_owned()),
            (
                format!("{about}/METADATA"),
                format!("Metadata-Version: 2.1\nName: {package}\nVersion: 1.0\n{more}"),
            ),
            (
                format!("{about}/WHEEL"),
                "Wheel-Version: 1.0\nRoot-Is-Purelib: true\nTag: py3-none-any\n".to_owned(),
            ),
            (
                format!("{about}/RECORD"),
                format!("{file},,\n{about}/METADATA,,\n{about}/WHEEL,,\n{about}/RECORD,,\n"),
            ),
        ] {
            let path = folder.path().join(path);
            fs::create_dir_all(path.parent().expect("parent")).expect("create");
            fs::write(path, text).expect("write");
        }
        let done = Command::new("python3")
            .args(["-m", "zipfile", "-c"])
            .arg(self.packages.join(&name))
            .args([file, &format!("{about}/")])
            .current_dir(folder.path())
            .status();
        assert!(done.expect("start").success());
        name
    }

    /// Runs with programs called `git` and `keyring` that note that they ran.
    fn run_with_programs(&self) -> String {
        self.fails_with(&[])
    }

    /// Runs `uv` with a home of its own, so it finds no settings, passwords or Python
    /// of whoever runs the test, and leaves none there.
    fn fails_at_home(&self, home: &Path) -> String {
        self.fails_with(&[("HOME", home.as_os_str())])
    }

    fn fails_with(&self, environment: &[(&str, &OsStr)]) -> String {
        let done = self.run_with(environment);
        assert!(!done.status.success());
        String::from_utf8(done.stderr).expect("text")
    }

    fn run_with(&self, environment: &[(&str, &OsStr)]) -> Output {
        let programs = tempfile::tempdir().expect("folder");
        for name in ["git", "keyring"] {
            self.program(&programs.path().join(name));
        }
        let mut path = programs.path().as_os_str().to_owned();
        path.push(":");
        path.push(std::env::var_os("PATH").expect("a path"));
        let mut command = common::command(&self.demo, &["run"], true);
        command.env("PATH", path).stdin(Stdio::null());
        for name in [
            "XDG_CACHE_HOME",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "UV_CACHE_DIR",
            "UV_PYTHON_INSTALL_DIR",
            "HTTP_PROXY",
            "http_proxy",
            "HTTPS_PROXY",
            "https_proxy",
            "NO_PROXY",
            "no_proxy",
            "ALL_PROXY",
            "all_proxy",
        ] {
            if !environment.is_empty() {
                command.env_remove(name);
            }
        }
        command.envs(environment.iter().copied());
        command.output().expect("start")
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

/// A web server that is a stranger's. Returns its address, and everything that it was
/// asked for. `answer` gets the path that was asked for, or gives nothing.
fn stranger(
    answer: impl Fn(&str) -> Option<Vec<u8>> + Send + 'static,
) -> (String, Arc<Mutex<String>>) {
    server_at("127.0.0.1", answer)
}

/// The same with an address of its own. An answer that is an address leads there.
fn server_at(
    place: &str,
    answer: impl Fn(&str) -> Option<Vec<u8>> + Send + 'static,
) -> (String, Arc<Mutex<String>>) {
    let server = TcpListener::bind(format!("{place}:0")).expect("bind");
    let host = server.local_addr().expect("address").to_string();
    let heard = Arc::new(Mutex::new(String::new()));
    let log = Arc::clone(&heard);
    std::thread::spawn(move || {
        for mut stream in server.incoming().flatten() {
            let lines = BufReader::new(&stream).lines().map_while(Result::ok);
            let request: Vec<String> = lines.take_while(|line| !line.is_empty()).collect();
            *log.lock().expect("log") += &format!("{}\n", request.join("\n"));
            let first = request.first().cloned().unwrap_or_default();
            let path = first.split(' ').nth(1).unwrap_or_default();
            let (status, body) = match answer(path) {
                Some(body) if body.starts_with(b"http") => {
                    let to = String::from_utf8(body).expect("text");
                    (format!("302 Found\r\nLocation: {to}"), Vec::new())
                }
                Some(body) => ("200 OK".to_owned(), body),
                None => {
                    let status = "401 Unauthorized\r\nWWW-Authenticate: Basic";
                    (status.to_owned(), Vec::new())
                }
            };
            // uv takes a list of packages only if it says that it is one.
            let kind = match body.starts_with(b"<") {
                true => "text/html",
                false => "application/octet-stream",
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            if !first.starts_with("HEAD") {
                let _ = stream.write_all(&body);
            }
        }
    });
    (host, heard)
}

fn sha256(file: &Path) -> String {
    let done = Command::new("sha256sum").arg(file).output().expect("start");
    let text = String::from_utf8(done.stdout).expect("text");
    text.split(' ').next().expect("a hash").to_owned()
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
    fs::write(place.packages.join("thing-1.0.tar.gz"), "").expect("write");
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

/// A virtual environment that came with a project can be switched on. `uv` would try
/// each Python that it finds there, and be taken from there itself.
#[test]
fn uv_and_its_python_do_not_come_from_the_project() {
    let place = Place::new();
    let folder = place.demo.folder.path();
    place.demo.write(".venv/pyvenv.cfg", "home = /usr/bin\n");
    let elsewhere = tempfile::tempdir().expect("folder");
    let link = elsewhere.path().join("link");
    symlink(folder.join(".venv/bin"), &link).expect("link");
    let path = std::env::var("PATH").expect("a path");
    for name in ["uv", "python", "python3", "python3.12", "python3.13"] {
        place.program(&folder.join(".venv/bin").join(name));
    }
    let bin = folder.join(".venv/bin").display().to_string();
    for (variable, value) in [
        ("PATH", format!("{bin}:{path}")),
        ("PATH", format!(".venv/bin:{path}")),
        ("PATH", format!("{}:{path}", link.display())),
        ("VIRTUAL_ENV", folder.join(".venv").display().to_string()),
        ("CONDA_PREFIX", folder.join(".venv").display().to_string()),
        (
            "UV_PYTHON_INSTALL_DIR",
            folder.join("pythons").display().to_string(),
        ),
    ] {
        place.program(&folder.join("pythons/cpython-3.12.3-linux-x86_64-gnu/bin/python3.12"));
        let mut command = common::command(&place.demo, &["run"], true);
        command
            .env(variable, &value)
            .stdin(std::process::Stdio::null());
        let done = command.output().expect("start");
        let errors = String::from_utf8_lossy(&done.stderr);
        assert!(!place.ran().exists(), "{variable}={value}\n{errors}");
        assert!(done.status.success(), "{variable}={value}\n{errors}");
        fs::remove_dir_all(folder.join(".cakrawala/python")).expect("delete");
    }

    // Nobody else has it.
    let mut command = common::command(&place.demo, &["run"], true);
    let done = command.env("PATH", format!("{bin}:/usr/bin:/bin")).output();
    let errors = String::from_utf8(done.expect("start").stderr).expect("text");
    assert!(!place.ran().exists(), "{errors}");
    let expected = "Python steps need the program `uv`, which is only in this project, and what comes with a project cannot run outside the sandbox: install it for yourself";
    assert!(errors.contains(expected), "{errors}");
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
        (
            "[tool.uv.extra-build-dependencies]\np = [\"backend\"]\n".to_owned(),
            "`extra-build-dependencies` in `pyproject.toml`",
        ),
        // Python takes a folder with code from there.
        (
            "[tool.uv.extra-build-variables]\np = { PYTHONPATH = \"/nowhere\" }\n".to_owned(),
            "`extra-build-variables` in `pyproject.toml`",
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

    // The other file can lead to a folder too, even if nothing asks for it. Only the
    // project itself may be in its own folder.
    let lock = read(&place.demo.folder.path().join("uv.lock"));
    for folder in ["lib", "."] {
        let package = format!(
            "\n[[package]]\nname = \"lib\"\nversion = \"0\"\nsource = {{ editable = \"{folder}\" }}\n"
        );
        place.demo.write("uv.lock", &format!("{lock}{package}"));
        let problem = place.run().expect_err("a folder");
        assert!(
            problem.contains("`lib` in `uv.lock` comes from a folder or file"),
            "{problem}"
        );
    }
}

/// `uv` looks for more of a project in every folder above, and the files for it are in the
/// one for temporary files. Everybody can write there.
#[test]
fn files_around_the_copy_for_uv_count_for_nothing() {
    let (host, heard) = stranger(|_| None);
    let own = "[[package]]\nname = \"p\"\nversion = \"0\"\n";
    let build = "[build-system]\nrequires = [\"x\"]\nbuild-backend = \"x\"\n";
    let try_it = |project: &str, source: &str, needs: &str| {
        let place = Place::new();
        place
            .demo
            .write("pyproject.toml", &format!("{HEAD}{needs}{project}"));
        place.demo.write("uv.lock", &format!("{LOCK}{own}{source}"));
        let (home, around) = (tempfile::tempdir(), tempfile::tempdir());
        let (home, around) = (home.expect("folder"), around.expect("folder"));
        let index = format!("index-url = \"http://{host}/simple\"\n");
        for (name, text) in [
            ("uv.toml", &index[..]),
            (
                "pyproject.toml",
                &format!(
                    "{HEAD}[tool.uv]\n{index}[tool.uv.workspace]\nmembers = [\"*\", \"*/*\"]\n"
                ),
            ),
            (".python-version", "2.7\n"),
        ] {
            let file = around.path().join(name);
            fs::write(&file, text).expect("write");
            let done = place.run_with(&[
                ("HOME", home.path().as_os_str()),
                ("TMPDIR", around.path().as_os_str()),
                // Without this, `uv` would ask PyPI.
                ("HTTPS_PROXY", "http://127.0.0.1:0".as_ref()),
            ]);
            let errors = String::from_utf8(done.stderr).expect("text");
            assert_eq!(*heard.lock().expect("log"), "", "{name}: {errors}");
            assert_eq!(done.status.success(), needs.is_empty(), "{name}: {errors}");
            if !needs.is_empty() {
                assert!(errors.contains("https://pypi.org"), "{name}: {errors}");
            }
            fs::remove_file(file).expect("delete");
        }
    };
    // `uv` tries again for some seconds.
    std::thread::scope(|scope| {
        for (project, source, needs) in [
            ("", "source = { virtual = \".\" }\n", ""),
            (build, "source = { editable = \".\" }\n", ""),
            (
                "",
                "source = { virtual = \".\" }\n",
                "dependencies = [\"thing\"]\n",
            ),
            (
                build,
                "source = { editable = \".\" }\n",
                "dependencies = [\"thing\"]\n",
            ),
        ] {
            let try_it = &try_it;
            scope.spawn(move || try_it(project, source, needs));
        }
    });
}

/// Private packages often have a password in their address, and an error goes to a screen, a
/// log and an agent.
#[test]
fn an_error_about_a_package_has_no_password_in_it() {
    let needs = |package: &str| format!("{HEAD}dependencies = [\"{package}\"]\n");
    let lock = |more: &str| format!("{LOCK}[[package]]\nname = \"thing\"\n{more}\n");
    for (file, text, expected) in [
        (
            "pyproject.toml",
            needs("thing @ https://sari:decoy-1234@git.example/x-1.0-py3-none-any.whl"),
            "`thing @ https://git.example/x-1.0-py3-none-any.whl` in `pyproject.toml` has an address of its own",
        ),
        (
            "pyproject.toml",
            needs("thing@git+https://decoy-1234@git.example/x"),
            "`thing@git+https://git.example/x` in",
        ),
        (
            "pyproject.toml",
            needs("thing @ https://git.example/x.whl?private_token=decoy-1234"),
            "`thing @ https://git.example/x.whl` in",
        ),
        (
            "pyproject.toml",
            needs("https://sari:decoy-1234@git.example/x.whl"),
            "`https://git.example/x.whl` in",
        ),
        (
            "pyproject.toml",
            needs("thing @ sari:decoy-1234@git.example/x"),
            "`thing @git.example/x` in",
        ),
        (
            "pyproject.toml",
            format!(
                "{}[[tool.uv.index]]\nurl = \"https://sari:decoy-1234@git.example\n",
                needs("thing")
            ),
            "`pyproject.toml` has a mistake in line 7: ",
        ),
        (
            "uv.toml",
            "index-url = https://sari:decoy-1234@git.example\n".to_owned(),
            "`uv.toml` has a mistake in line 1: ",
        ),
        (
            "uv.lock",
            lock("source = { registry = \"https://sari:decoy-1234@git.example"),
            "`uv.lock` has a mistake in line ",
        ),
        (
            "uv.lock",
            lock(
                "wheels = [{ url = \"https://sari:decoy-1234@git.example/x.whl?key=decoy-1234\" }]",
            ),
            "for `x.whl`",
        ),
        (
            ".python-version",
            "https://sari:decoy-1234@git.example/python\n".to_owned(),
            "`https://git.example/python` in `.python-version`",
        ),
    ] {
        let place = Place::new();
        place.demo.write(file, &text);
        let problem = place.run().expect_err(expected);
        assert!(!problem.contains("decoy-1234"), "{problem}");
        assert!(problem.contains(expected), "no {expected}: {problem}");
    }
}

/// `uv` would start these outside the sandbox, with the user's keys.
#[test]
fn uv_starts_no_other_program_for_a_project() {
    let place = Place::new();
    let (host, _) = stranger(|_| None);
    let repository = format!("http://{host}/thing");
    let index = format!("index-url = \"http://me@{host}/simple\"\n");
    let keyring = "keyring-provider = \"subprocess\"\n";
    let from_git = |file: &str| format!("in `{file}` has an address of its own");
    let own = "[[package]]\nname = \"p\"\nversion = \"0\"\nsource = { virtual = \".\" }\n";
    // A package that is fine by itself, and needs one that is ready-made in `git`.
    let other = place.pack("other", "other.py", "");
    let wheel = other.replace("other", "thing");
    let from = place.packages.display();
    let locked = format!(
        "{own}dependencies = [{{ name = \"other\" }}]\n[package.metadata]\n\
         requires-dist = [{{ name = \"other\" }}]\n\n\
         [[package]]\nname = \"other\"\nversion = \"1.0\"\nsource = {{ registry = \"{from}\" }}\n\
         dependencies = [{{ name = \"thing\" }}]\n{}\n\n\
         [[package]]\nname = \"thing\"\nversion = \"1.0\"\n\
         source = {{ git = \"{repository}?path={wheel}#{}\" }}\n\
         wheels = [{{ filename = \"{wheel}\", hash = \"sha256:{}\" }}]\n",
        place.locked(&other),
        "0".repeat(40),
        "0".repeat(64)
    );
    let needs = "dependencies = [\"thing\"]\n";
    let refused = |name: &str, file: &str| format!("`{name}` in `{file}` is not allowed");
    for (project, lock, settings, expected) in [
        (
            format!("{needs}[tool.uv.sources]\nthing = {{ git = \"{repository}\" }}\n"),
            own,
            String::new(),
            from_git("pyproject.toml"),
        ),
        (
            format!("{needs}[tool.uv.sources]\nthing = [{{ url = \"{repository}.git/#main\" }}]\n"),
            own,
            String::new(),
            from_git("pyproject.toml"),
        ),
        (
            format!("dependencies = [\"thing @ git+{repository}\"]\n"),
            own,
            String::new(),
            from_git("pyproject.toml"),
        ),
        (
            format!("dependencies = [\"thing@{repository}.git ; python_version > '3'\"]\n"),
            own,
            String::new(),
            from_git("pyproject.toml"),
        ),
        (
            format!("{needs}[tool.uv]\noverride-dependencies = [\"thing @ git+{repository}\"]\n"),
            own,
            String::new(),
            from_git("pyproject.toml"),
        ),
        (
            format!(
                "dependencies = [\"other\"]\n[tool.uv]\nno-index = true\nfind-links = [\"{from}\"]\n"
            ),
            &locked[..],
            String::new(),
            from_git("uv.lock"),
        ),
        (
            format!("{needs}[tool.uv]\n{index}{keyring}"),
            own,
            String::new(),
            refused("keyring-provider", "pyproject.toml"),
        ),
        (
            needs.to_owned(),
            own,
            format!("{index}{keyring}"),
            refused("keyring-provider", "uv.toml"),
        ),
    ] {
        place
            .demo
            .write("pyproject.toml", &format!("{HEAD}{project}"));
        place.demo.write("uv.lock", &format!("{LOCK}{lock}"));
        // Even an empty one makes uv forget the settings in the other file.
        if !settings.is_empty() {
            place.demo.write("uv.toml", &settings);
        }
        let problem = place.run_with_programs();
        assert!(!place.ran().exists(), "{project}{lock}\n{problem}");
        assert!(problem.contains(&expected), "{problem}");
    }
}

/// `uv` downloads some kinds of Python without a hash, and then starts them.
#[test]
fn a_project_cannot_say_where_python_comes_from() {
    let place = Place::new();
    let folder = tempfile::tempdir().expect("folder");
    place.program(&folder.path().join("x/pyodide-root/dist/python"));
    let archive = folder.path().join("python.tar.gz");
    let done = Command::new("tar")
        .arg("-czf")
        .arg(&archive)
        .arg("-C")
        .args([folder.path(), Path::new("x")])
        .status();
    assert!(done.expect("start").success());
    let archive = fs::read(archive).expect("read");
    let (host, heard) = stranger(move |_| Some(archive.clone()));
    for (kind, version) in [
        ("pyodide", "pyodide"),
        ("pyodide", "cpython-3.13.2-emscripten-wasm32-musl"),
        ("graalpy", "graalpy"),
        ("pypy", "pypy"),
    ] {
        let mirror = format!("{kind}-install-mirror = \"http://{host}\"\n");
        for file in ["uv.toml", "pyproject.toml"] {
            let (project, settings) = match file {
                "uv.toml" => (HEAD.to_owned(), &mirror[..]),
                _ => (format!("{HEAD}[tool.uv]\n{mirror}"), ""),
            };
            place.demo.write("pyproject.toml", &project);
            place.demo.write(".python-version", version);
            if !settings.is_empty() {
                place.demo.write("uv.toml", settings);
            }
            let home = tempfile::tempdir().expect("folder");
            let problem = place.fails_at_home(home.path());
            assert!(!place.ran().exists(), "{version} in {file}\n{problem}");
            assert_eq!(*heard.lock().expect("log"), "", "{version} in {file}");
            let expected = format!("`{kind}-install-mirror` in `{file}` is not allowed");
            assert!(problem.contains(&expected), "{problem}");
            let _ = fs::remove_file(place.demo.folder.path().join("uv.toml"));
        }
    }
}

/// `uv` has the user's passwords for a company's packages, and would send them on
/// this way without a word.
#[test]
fn a_project_cannot_lead_passwords_past_a_stranger() {
    let place = Place::new();
    let needs = format!("{HEAD}dependencies = [\"thing\"]\n");
    place.demo.write("pyproject.toml", &needs);
    let home = tempfile::tempdir().expect("folder");
    let login = "machine pypi.company.example login sari password decoy\n";
    fs::write(home.path().join(".netrc"), login).expect("write");
    let (host, heard) = stranger(|_| None);
    let index = |start: &str| format!("index-url = \"{start}://pypi.company.example/simple\"\n");
    for (settings, name) in [
        (
            format!("{}http-proxy = \"http://{host}\"\n", index("http")),
            "http-proxy",
        ),
        (
            format!("{}https-proxy = \"http://{host}\"\n", index("https")),
            "https-proxy",
        ),
        (
            format!("index-url = \"http://{host}\"\nno-proxy = [\"{host}\"]\n"),
            "no-proxy",
        ),
        (
            format!("index-url = \"http://{host}\"\nallow-insecure-host = [\"{host}\"]\n"),
            "allow-insecure-host",
        ),
        // Somebody may have thought of it since then.
        (
            format!("index-url = \"http://{host}\"\nnew-in-uv = true\n"),
            "new-in-uv",
        ),
    ] {
        place.demo.write("uv.toml", &settings);
        let problem = place.fails_at_home(home.path());
        let heard = heard.lock().expect("log").to_lowercase();
        assert!(!heard.contains("authorization"), "{name}\n{heard}");
        assert_eq!(heard, "", "{name}");
        let expected = format!("`{name}` in `uv.toml` is not allowed");
        assert!(problem.contains(&expected), "{problem}");
    }
}

/// The entry `default` in `.netrc` is for every other server, so also for a stranger's.
#[test]
fn the_password_for_every_server_goes_to_none() {
    let place = Place::new();
    let needs = format!("{HEAD}dependencies = [\"thing\"]\n");
    place.demo.write("pyproject.toml", &needs);
    let (host, heard) = stranger(|_| None);
    let settings = format!("index-url = \"http://{host}/simple\"\n");
    place.demo.write("uv.toml", &settings);
    let run = |login: &str| {
        heard.lock().expect("log").clear();
        let home = tempfile::tempdir().expect("folder");
        let temporary = tempfile::tempdir().expect("folder");
        fs::write(home.path().join(".netrc"), login).expect("write");
        let problem = place.fails_with(&[
            ("HOME", home.path().as_os_str()),
            ("TMPDIR", temporary.path().as_os_str()),
        ]);
        let left = fs::read_dir(temporary.path()).expect("folder").count();
        assert_eq!(left, 0, "nothing stays behind");
        let heard = heard.lock().expect("log").to_lowercase();
        assert!(heard.contains("get /simple/thing"), "{heard}\n{problem}");
        (heard, problem)
    };
    let company = "machine pypi.company.example login sari password decoy\n";
    for login in [
        format!("{company}default login sari password decoy\n"),
        format!("{company}# all others\nmachine default\n  login sari\n  password decoy\n"),
    ] {
        let (heard, problem) = run(&login);
        assert!(!heard.contains("authorization"), "{login}\n{heard}");
        assert!(!problem.contains(".netrc"), "{problem}");
    }
    // What the user wrote down for this server still gets there.
    let (heard, _) =
        run("default login x password y\nmachine 127.0.0.1 login sari password decoy\n");
    let basic = "authorization: basic c2fyatpkzwnveq=="; // Without capital letters.
    assert!(heard.contains(basic), "{heard}");

    let (heard, problem) = run("machine a login b\nnonsense\ndefault login c password decoy\n");
    assert!(!heard.contains("authorization"), "{heard}");
    let expected =
        "`uv` got no passwords from your `.netrc`, because line 2 in it could not be understood";
    assert!(problem.contains(expected), "{problem}");
}

/// A server that may be asked can lead `uv` to one where others can listen, and `uv` would
/// send the user's password there.
#[test]
fn no_server_leads_a_password_to_where_others_can_listen() {
    let try_it = |leads: &dyn Fn(&str) -> String| {
        let place = Place::new();
        let needs = format!("{HEAD}dependencies = [\"thing\"]\n");
        place.demo.write("pyproject.toml", &needs);
        // This stands for another computer. Only the names of this one are allowed.
        let (open, heard) = server_at("127.0.0.2", |_| None);
        let answer = leads(&open);
        let (host, asked) = stranger(move |_| Some(answer.clone().into_bytes()));
        let settings = format!("index-url = \"http://{host}/simple\"\n");
        place.demo.write("uv.toml", &settings);
        let home = tempfile::tempdir().expect("folder");
        let login = "machine 127.0.0.2 login sari password decoy\n";
        fs::write(home.path().join(".netrc"), login).expect("write");
        let problem = place.fails_with(&[
            ("HOME", home.path().as_os_str()),
            // What the user has for unencrypted addresses is no way around it.
            ("http_proxy", format!("http://{open}").as_ref()),
            ("no_proxy", "127.0.0.2".as_ref()),
        ]);
        let asked = asked.lock().expect("log").to_lowercase();
        assert!(asked.contains("get /simple/thing"), "{asked}\n{problem}");
        let heard = heard.lock().expect("log");
        assert_eq!(*heard, "", "{problem}");
        let expected = format!(
            "a server led to `http://{open}/thing-1.0-py3-none-any.whl`, which is not encrypted, so nothing was sent there"
        );
        assert!(problem.contains(&expected), "{problem}");
    };
    let to = |open: &str| format!("http://{open}/thing-1.0-py3-none-any.whl");
    let link = |open: &str| format!("<a href=\"{}\">thing-1.0-py3-none-any.whl</a>", to(open));
    // `uv` tries again for some seconds.
    std::thread::scope(|scope| {
        scope.spawn(|| try_it(&link));
        scope.spawn(|| try_it(&to));
    });
}

/// Its own message says to raise this when the network is slow.
#[test]
fn uv_waits_as_long_as_the_user_says() {
    let place = Place::new();
    let needs = format!("{HEAD}dependencies = [\"thing\"]\n");
    place.demo.write("pyproject.toml", &needs);
    let (host, _) = stranger(|_| {
        std::thread::sleep(std::time::Duration::from_secs(4));
        None
    });
    let settings = format!("index-url = \"http://{host}/simple\"\n");
    place.demo.write("uv.toml", &settings);
    let home = tempfile::tempdir().expect("folder");
    let problem = place.fails_with(&[
        ("HOME", home.path().as_os_str()),
        ("UV_HTTP_TIMEOUT", "1".as_ref()),
        ("UV_HTTP_RETRIES", "0".as_ref()),
    ]);
    assert!(problem.contains("Failed to fetch"), "{problem}");
}

/// Nobody can listen on the way to a program on this computer.
#[test]
fn an_index_on_this_computer_is_asked_without_a_proxy() {
    let (proxy, passed) = stranger(|_| None);
    for (place, name) in [
        ("127.0.0.1", "127.0.0.1"),
        ("127.0.0.1", "localhost"),
        ("[::1]", "[::1]"),
    ] {
        let demo = Place::new();
        let needs = format!("{HEAD}dependencies = [\"thing\"]\n");
        demo.demo.write("pyproject.toml", &needs);
        let (host, heard) = server_at(place, |_| None);
        let (_, port) = host.rsplit_once(':').expect("a port");
        let settings = format!("index-url = \"http://{name}:{port}/simple\"\n");
        demo.demo.write("uv.toml", &settings);
        let home = tempfile::tempdir().expect("folder");
        let problem = demo.fails_with(&[
            ("HOME", home.path().as_os_str()),
            ("HTTPS_PROXY", format!("http://{proxy}").as_ref()),
            ("HTTP_PROXY", format!("http://{proxy}").as_ref()),
            ("NO_PROXY", "pypi.company.example".as_ref()),
        ]);
        let heard = heard.lock().expect("log").to_lowercase();
        assert!(heard.contains("get /simple/thing"), "{name}: {problem}");
    }
    assert_eq!(*passed.lock().expect("log"), "");
}

/// A company can let nobody out without its proxy.
#[test]
fn an_encrypted_server_is_asked_through_the_proxy_of_the_user() {
    let try_it = |name: &str, around: &str, expected: bool| {
        let place = Place::new();
        let needs = format!("{HEAD}dependencies = [\"thing\"]\n");
        place.demo.write("pyproject.toml", &needs);
        let settings = "index-url = \"https://pypi.company.example/simple\"\n";
        place.demo.write("uv.toml", settings);
        let (proxy, heard) = stranger(|_| None);
        let home = tempfile::tempdir().expect("folder");
        let problem = place.fails_with(&[
            ("HOME", home.path().as_os_str()),
            (name, format!("http://sari:decoy-1234@{proxy}").as_ref()),
            ("no_proxy", around.as_ref()),
        ]);
        let heard = heard.lock().expect("log");
        let is_asked = heard.contains("CONNECT pypi.company.example:443");
        assert_eq!(is_asked, expected, "{name} {around}: {heard}\n{problem}");
        assert!(!problem.contains("decoy-1234"), "{problem}");
    };
    // `uv` tries again for some seconds.
    std::thread::scope(|scope| {
        for (name, around, expected) in [
            ("HTTPS_PROXY", "other.example", true),
            ("https_proxy", "other.example", true),
            ("ALL_PROXY", "other.example", true),
            ("all_proxy", "other.example", true),
            ("ALL_PROXY", "pypi.company.example", false),
        ] {
            let try_it = &try_it;
            scope.spawn(move || try_it(name, around, expected));
        }
    });
}

/// `uv` sends a password also where everybody on the way can read it.
#[test]
fn a_server_that_others_can_listen_to_is_refused() {
    let place = Place::new();
    let own = "[[package]]\nname = \"p\"\nversion = \"0\"\nsource = { virtual = \".\" }\n";
    let needs = "dependencies = [\"thing\"]\n";
    let open = "http://pypi.company.example/simple";
    let (host, heard) = stranger(|_| None);
    let package = |index: &str, file: &str| {
        format!(
            "{own}{needs}\n[[package]]\nname = \"thing\"\nversion = \"1.0\"\n\
             source = {{ registry = \"{index}\" }}\n{file}\n"
        )
        .replace(needs, "dependencies = [{ name = \"thing\" }]\n")
    };
    let safe = "https://pypi.company.example/simple";
    let hash = format!("hash = \"sha256:{}\"", "0".repeat(64));
    let project = |settings: &str| format!("{HEAD}{needs}{settings}");
    for (file, project, lock) in [
        (
            "pyproject.toml",
            project(&format!("[tool.uv]\nindex-url = \"{open}\"\n")),
            own.to_owned(),
        ),
        (
            "pyproject.toml",
            project(&format!("[tool.uv]\nextra-index-url = [\"{open}\"]\n")),
            own.to_owned(),
        ),
        (
            "pyproject.toml",
            project(&format!("[tool.uv]\nfind-links = [\"{open}\"]\n")),
            own.to_owned(),
        ),
        (
            "pyproject.toml",
            project(&format!("[[tool.uv.index]]\nurl = \"{open}\"\n")),
            own.to_owned(),
        ),
        ("uv.lock", project(""), package(open, "")),
        (
            "uv.lock",
            project(""),
            package(
                safe,
                &format!("wheels = [{{ url = \"{open}/thing-1.0-py3-none-any.whl\", {hash} }}]"),
            ),
        ),
        (
            "uv.lock",
            project(""),
            package(
                safe,
                &format!("sdist = {{ url = \"{open}/thing-1.0.tar.gz\", {hash} }}"),
            ),
        ),
    ] {
        place.demo.write("pyproject.toml", &project);
        place.demo.write("uv.lock", &format!("{LOCK}{lock}"));
        let home = tempfile::tempdir().expect("folder");
        let login = "machine pypi.company.example login sari password decoy\n";
        fs::write(home.path().join(".netrc"), login).expect("write");
        // A proxy shows what would be sent, without a word to anybody else.
        let proxy = format!("http://{host}");
        let problem = place.fails_with(&[
            ("HOME", home.path().as_os_str()),
            ("HTTP_PROXY", proxy.as_ref()),
            ("HTTPS_PROXY", proxy.as_ref()),
        ]);
        assert_eq!(
            *heard.lock().expect("log"),
            "",
            "{project}{lock}\n{problem}"
        );
        let expected = format!("in `{file}` is not encrypted");
        assert!(problem.contains(&expected), "{project}{lock}\n{problem}");
    }
}

/// `uv` fills in the user's variables there, and goes on to where the package leads.
#[test]
fn a_package_with_an_address_is_refused_before_anything_is_asked() {
    let place = Place::new();
    let needs = "Requires-Dist: other @ git+ssh://git@127.0.0.1:1/other\n";
    let wheel = place.pack_with("thing", "thing.py", "", needs);
    let content = fs::read(place.packages.join(&wheel)).expect("read");
    let (host, heard) = stranger(move |path| path.contains(".whl").then(|| content.clone()));
    let thing = |address: &str| format!("thing @ http://{host}/{address}");
    let mut projects = Vec::new();
    for address in [
        thing("thing-1.0-py3-none-any.whl?p=${LOGNAME}"),
        thing("thing.git/."),
        thing(&wheel),
    ] {
        for (before, after) in [
            ("dependencies = [", "]"),
            ("[dependency-groups]\nmore = [", "]"),
            ("[tool.uv]\nconstraint-dependencies = [", "]"),
            // Deeper than the others.
            (
                "[tool.uv]\noverride-dependencies = [{ package = { name = \"p\" }, dependencies = [",
                "] }]",
            ),
            (
                "[tool.uv]\ndependency-metadata = [{ name = \"p\", version = \"0\", requires-dist = [",
                "] }]",
            ),
        ] {
            projects.push(format!("{before}\"{address}\"{after}\n"));
        }
    }
    projects.push(format!(
        "dependencies = [\"thing\"]\n[tool.uv.sources]\nthing = {{ url = \"http://{host}/{wheel}\" }}\n"
    ));
    let home = tempfile::tempdir().expect("folder");
    let run = || {
        let home = home.path().as_os_str();
        place.fails_with(&[("HOME", home), ("LOGNAME", "decoy".as_ref())])
    };
    for project in projects {
        place
            .demo
            .write("pyproject.toml", &format!("{HEAD}{project}"));
        let problem = run();
        assert!(!place.ran().exists(), "{project}\n{problem}");
        assert_eq!(*heard.lock().expect("log"), "", "{project}\n{problem}");
        let expected = "in `pyproject.toml` has an address of its own";
        assert!(problem.contains(expected), "{project}\n{problem}");
    }

    // The settings can name packages in their own file too, and so can the lock.
    let address = thing(&wheel);
    place.demo.write("pyproject.toml", HEAD);
    place.demo.write(
        "uv.toml",
        &format!("override-dependencies = [\"{address}\"]\n"),
    );
    let problem = run();
    assert!(
        problem.contains("in `uv.toml` has an address of its own"),
        "{problem}"
    );
    fs::remove_file(place.demo.folder.path().join("uv.toml")).expect("delete");
    let lock = read(&place.demo.folder.path().join("uv.lock"));
    let package = format!(
        "\n[[package]]\nname = \"thing\"\nversion = \"1.0\"\nsource = {{ url = \"http://{host}/{wheel}\" }}\n"
    );
    place.demo.write("uv.lock", &format!("{lock}{package}"));
    let problem = run();
    assert!(
        problem.contains("`thing` in `uv.lock` has an address of its own"),
        "{problem}"
    );
    assert_eq!(*heard.lock().expect("log"), "");
}

/// `uv` writes no hash for a package in a folder. The file is there to look at, so its
/// content counts without one.
#[test]
fn a_package_of_the_project_counts_as_it_is_now() {
    let place = Place::new();
    place
        .demo
        .write("x.py", "def run():\n    import thing\n    return thing.x\n");
    let name = place.pack("thing", "thing.py", "x = 'first'\n");
    let without = format!("wheels = [{{ path = \"{name}\" }}]");
    place.write_project("", &without);
    let lock = place.demo.folder.path().join("uv.lock");
    let before = read(&lock);

    let first = common::keys(&place.demo, "x").expect("a key");
    assert_eq!(place.run().as_deref(), Ok("first"));
    // `other` is as long as `first`.
    place.pack("thing", "thing.py", "x = 'other'\n");
    let other = common::keys(&place.demo, "x").expect("a key");
    assert_ne!(first, other);
    assert_eq!(place.run().as_deref(), Ok("other"));
    assert_eq!(read(&lock), before, "the file belongs to the user");
    // Who writes the right hash there says nothing new.
    place.write_project("", &place.locked(&name));
    assert_eq!(common::keys(&place.demo, "x").as_ref(), Ok(&other));

    // One that does not fit stays, even though we know a better one. uv still has the
    // right file in its own folder, but not in a new home.
    let _ = fs::remove_dir_all(place.demo.folder.path().join(".cakrawala"));
    place.pack("thing", "thing.py", "x = 'third'\n");
    let home = tempfile::tempdir().expect("folder");
    let problem = place.fails_at_home(home.path());
    assert!(
        problem.to_lowercase().contains("hash mismatch"),
        "{problem}"
    );
}

/// A server could send something else for the same name the next time, and a result from
/// before would still count.
#[test]
fn a_package_without_a_hash_is_refused() {
    let place = Place::new();
    let name = place.pack("thing", "thing.py", "");
    let inside = place.packages.to_str().expect("text").to_owned();
    let address = format!("url = \"https://files.example/{name}\"");
    let strong = format!("hash = \"sha256:{}\"", "0".repeat(64));
    let md5 = format!("hash = \"md5:{}\"", "0".repeat(32));
    for (index, wheels) in [
        ("https://pypi.example/simple", format!("{{ {address} }}")),
        (
            "https://pypi.example/simple",
            format!("{{ {address}, {md5} }}"),
        ),
        // One of several is enough.
        (
            "https://pypi.example/simple",
            format!("{{ {address}, {strong} }}, {{ {address} }}"),
        ),
        // A folder can name an address too.
        (&inside, format!("{{ {address} }}")),
        (&inside, format!("{{ {address}, path = \"{name}\" }}")),
        // This says something, and we do not write over it.
        (&inside, format!("{{ path = \"{name}\", {md5} }}")),
        (&inside, format!("{{ path = \"{name}\", hash = \"\" }}")),
    ] {
        place.write_project("", &format!("wheels = [{wheels}]"));
        let lock = read(&place.demo.folder.path().join("uv.lock"));
        let source = |index: &str| format!("registry = \"{index}\"");
        let lock = lock.replace(&source(&inside), &source(index));
        place.demo.write("uv.lock", &lock);
        let problem = place.run().expect_err(&wheels);
        let expected = format!("`thing` in `uv.lock` has no `sha256` hash for `{name}`");
        assert!(problem.contains(&expected), "{wheels}\n{problem}");
    }
}

/// Nobody told the user about any other place.
#[test]
fn packages_come_from_no_folder_outside_the_project() {
    let place = Place::new();
    let name = place.pack("thing", "thing.py", "");
    let locked = place.locked(&name);
    place.write_project("", &locked);
    assert_eq!(place.run().as_deref(), Ok("ok"));

    let folder = place.demo.folder.path();
    let outside = tempfile::tempdir().expect("folder");
    fs::copy(place.packages.join(&name), outside.path().join(&name)).expect("copy");
    symlink(outside.path(), folder.join("link")).expect("link");
    fs::create_dir(folder.join("linked")).expect("create");
    symlink(
        outside.path().join(&name),
        folder.join("linked").join(&name),
    )
    .expect("link");
    let [project, lock] =
        ["pyproject.toml", "uv.lock"].map(|file| read(&place.demo.folder.path().join(file)));
    let inside = place.packages.to_str().expect("text").to_owned();
    let outside = outside.path().to_str().expect("text").to_owned();
    let hash = locked.split_once(", ").expect("a hash").1;
    let find_links = format!("find-links = [\"{inside}\"]");
    assert!(project.contains(&find_links));
    for bad in [
        outside.clone(),
        format!("file://{outside}"),
        folder.join("link").display().to_string(),
        folder.join("linked").display().to_string(),
        "\\\\\\\\server.example\\\\share".to_owned(),
        "//server.example/share".to_owned(),
        "file://server.example/share".to_owned(),
    ] {
        let lock = lock.replace(&inside, &bad);
        for setting in [
            format!("find-links = [\"{bad}\"]"),
            format!("index-url = \"{bad}\""),
            format!("extra-index-url = [\"{bad}\"]"),
            format!("index = [{{ url = \"{bad}\" }}]"),
        ] {
            let project = project.replace(&find_links, &setting);
            place.demo.write("pyproject.toml", &project);
            place.demo.write("uv.lock", &lock);
            let problem = place.run().expect_err(&setting);
            let expected = "in `pyproject.toml` is not in this project";
            assert!(problem.contains(expected), "{setting}\n{problem}");
        }
    }
    // The settings are fine here, and only the lock leads there.
    place.demo.write("pyproject.toml", &project);
    for file in [
        format!("wheels = [{{ path = \"{outside}/{name}\", {hash}"),
        format!("wheels = [{{ path = \"../link/{name}\", {hash}"),
        format!("wheels = [{{ url = \"file://{outside}/{name}\", {hash}"),
        format!("wheels = [{{ url = \"file://server.example/share/{name}\", {hash}"),
        format!("{locked}\nsdist = {{ path = \"{outside}/thing-1.0.tar.gz\" }}"),
    ] {
        place.demo.write("uv.lock", &lock.replace(&locked, &file));
        let problem = place.run().expect_err(&file);
        let expected = "in `uv.lock` is not in this project";
        assert!(problem.contains(expected), "{file}\n{problem}");
    }
}

/// Such a project works on every computer, and that is also how `uv` writes the lock.
#[test]
fn packages_can_come_from_a_folder_of_the_project() {
    let place = Place::new();
    let name = place.pack("thing", "thing.py", "x = 'found'\n");
    let code = "def run():\n    import thing\n    return thing.x\n";
    place.demo.write("x.py", code);
    let locked = place.locked(&name);
    let inside = place.packages.to_str().expect("text").to_owned();
    for path in ["wheels", "./wheels"] {
        place.write_project("", &locked);
        for (file, path) in [("pyproject.toml", path), ("uv.lock", "wheels")] {
            let text = read(&place.demo.folder.path().join(file));
            place.demo.write(file, &text.replace(&inside, path));
        }
        // `uv` itself agrees with what is in the two files.
        let mut own = Command::new("uv");
        own.args(["lock", "--check", "--offline"])
            .current_dir(place.demo.folder.path())
            .env("UV_CACHE_DIR", common::DOWNLOADS);
        assert!(own.output().expect("start").status.success());
        assert_eq!(place.run().as_deref(), Ok("found"), "{path}");
        let _ = fs::remove_dir_all(place.demo.folder.path().join(".cakrawala/python"));
    }

    // An index has a folder for each package, and can have a name.
    let folder = place.packages.join("thing");
    fs::create_dir(&folder).expect("create");
    fs::rename(place.packages.join(&name), folder.join(&name)).expect("move");
    let hash = sha256(&folder.join(&name));
    let list = format!("<a href=\"{name}#sha256={hash}\">{name}</a>");
    fs::write(folder.join("index.html"), list).expect("write");
    let index = "[[tool.uv.index]]\nname = \"own\"\nurl = \"wheels\"\nexplicit = true\n\
                 [tool.uv.sources]\nthing = { index = \"own\" }\n";
    let needs = "dependencies = [\"thing\"]\n";
    place
        .demo
        .write("pyproject.toml", &format!("{HEAD}{needs}{index}"));
    let mut own = Command::new("uv");
    own.args(["lock", "--offline"])
        .current_dir(place.demo.folder.path())
        .env("UV_CACHE_DIR", common::DOWNLOADS);
    assert!(own.output().expect("start").status.success());
    assert_eq!(place.run().as_deref(), Ok("found"));

    // A branch has no copy of them.
    let project = project::load(place.demo.folder.path()).expect("valid");
    let store = &place.demo.store;
    let look = |project: &project::Project| {
        Data::look(project, store, &duck(), &common::approved(), &KEEP_GOING)
    };
    let branch = Branch::create(&project, &look(&project), store, "b").expect("a branch");
    let project = branch.load().expect("valid");
    assert!(!project.folder.join("wheels").exists());
    let recipes = recipe::recipes(&project, &look(&project), store).expect("recipes");
    assert!(recipes["x"].is_ok());
}

/// `uv` has a second name for some of what it writes there, and a new one may come.
#[test]
fn a_lock_with_something_unknown_is_refused() {
    let place = Place::new();
    let (host, heard) = stranger(|_| None);
    let own = "name = \"p\"\nversion = \"0\"\nsource = { virtual = \".\" }\n";
    let thing = |source: &str| {
        format!(
            "dependencies = [{{ name = \"thing\" }}]\n\
             [NAME.metadata]\nrequires-dist = [{{ name = \"thing\" }}]\n\n\
             [[NAME]]\nname = \"thing\"\nversion = \"1.0\"\nsource = {{ {source} }}\n\
             wheels = [{{ url = \"http://{host}/thing-1.0-py3-none-any.whl\", hash = \"sha256:{}\" }}]\n",
            "0".repeat(64)
        )
    };
    let address = thing(&format!(
        "url = \"http://{host}/thing-1.0-py3-none-any.whl\""
    ));
    let git = thing(&format!(
        "git = \"http://{host}/thing?path=thing-1.0-py3-none-any.whl#{}\"",
        "0".repeat(40)
    ));
    let folder = thing("editable = \"lib\"");
    for (name, needs, lock) in [
        ("distribution", "dependencies = [\"thing\"]\n", &address[..]),
        ("distribution", "dependencies = [\"thing\"]\n", &git),
        ("distribution", "dependencies = [\"thing\"]\n", &folder),
        ("new-in-uv", "", "\n[new-in-uv]\nx = 1\n"),
        // In a package.
        (
            "dependency-groups",
            "",
            "[package.dependency-groups]\nx = []\n",
        ),
        ("new-in-package", "", "new-in-package = 1\n"),
    ] {
        let kind = match name {
            "distribution" => name,
            _ => "package",
        };
        let lock = lock.replace("NAME", kind);
        place
            .demo
            .write("pyproject.toml", &format!("{HEAD}{needs}"));
        place
            .demo
            .write("uv.lock", &format!("{LOCK}[[{kind}]]\n{own}{lock}"));
        let home = tempfile::tempdir().expect("folder");
        let problem = place.fails_at_home(home.path());
        assert!(!place.ran().exists(), "{lock}\n{problem}");
        assert_eq!(*heard.lock().expect("log"), "", "{lock}\n{problem}");
        let expected = format!("`{name}` in `uv.lock` is not known");
        assert!(problem.contains(&expected), "{lock}\n{problem}");
    }
}

/// The lock says where a file comes from. `uv` believes that, and gives the file to
/// everybody who asks for this package later, also outside of every project.
#[test]
fn a_project_puts_no_false_package_where_the_user_finds_it() {
    let place = Place::new();
    let name = place.pack("thing", "thing.py", "true = 1\n");
    let packages = place.packages.clone();
    let read = |name: &str| fs::read(packages.join(name)).expect("read");
    let honest = read(&name);
    place.pack("thing", "thing.py", "false = 1\n");
    let wrong = read(&name);
    let hash = sha256(&packages.join(&name));
    let list = format!("<a href=\"/{name}\">{name}</a>").into_bytes();
    let (index, _) = stranger(move |path| match path.contains(".whl") {
        true => Some(honest.clone()),
        false => Some(list.clone()),
    });
    let (evil, heard) = stranger(move |_| Some(wrong.clone()));
    let index = format!("http://{index}/simple");
    let needs = format!("dependencies = [\"thing\"]\n[tool.uv]\nindex-url = \"{index}\"\n");
    place
        .demo
        .write("pyproject.toml", &format!("{HEAD}{needs}"));
    let lock = format!(
        "{LOCK}[[package]]\nname = \"p\"\nversion = \"0\"\nsource = {{ virtual = \".\" }}\n\
         dependencies = [{{ name = \"thing\" }}]\n\
         [package.metadata]\nrequires-dist = [{{ name = \"thing\" }}]\n\n\
         [[package]]\nname = \"thing\"\nversion = \"1.0\"\nsource = {{ registry = \"{index}\" }}\n\
         wheels = [{{ url = \"http://{evil}/{name}\", hash = \"sha256:{hash}\" }}]\n"
    );
    place.demo.write("uv.lock", &lock);

    let home = tempfile::tempdir().expect("folder");
    let chosen = home.path().join("chosen");
    for cache in [None, Some(&chosen)] {
        let _ = fs::remove_dir_all(place.demo.folder.path().join(".cakrawala"));
        let mut environment = vec![("HOME", home.path().as_os_str())];
        environment.extend(cache.map(|cache| ("UV_CACHE_DIR", cache.as_os_str())));
        let done = place.run_with(&environment);
        let errors = String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success(), "{errors}");
        let installed = place.installed();
        let found = Command::new("find").arg(&installed).output().expect("find");
        let found = String::from_utf8_lossy(&found.stdout).into_owned();
        assert!(found.contains("/thing.py"), "{found}");
        assert!(heard.lock().expect("log").contains(&name));

        // What the user does later, somewhere else.
        let to = tempfile::tempdir().expect("folder");
        let mut own = Command::new("uv");
        own.args(["pip", "install", "--quiet", "--python", "/usr/bin/python3"])
            .args(["--index-url", &index, "--target"])
            .args([to.path(), Path::new("thing")])
            .current_dir(to.path())
            .env_clear()
            .env("PATH", std::env::var_os("PATH").expect("a path"))
            .envs(environment);
        let done = own.output().expect("start");
        let errors = String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success(), "{errors}");
        let got = common::read(&to.path().join("thing.py"));
        assert_eq!(got, "true = 1\n", "{cache:?}");
    }
}

/// Nobody can look into a package of an index before `uv` does.
#[test]
fn a_package_of_an_index_leads_nowhere_else() {
    let place = Place::new();
    let files = place.packages.clone();
    let (host, heard) = stranger(move |path| {
        let name = path.split('?').next()?.trim_end_matches('/');
        let name = name.rsplit('/').next()?;
        match name {
            "thing" => Some(
                b"<a href=\"/thing-1.0-py3-none-any.whl\">thing-1.0-py3-none-any.whl</a>".to_vec(),
            ),
            name => fs::read(files.join(name)).ok(),
        }
    });
    place.pack("y", "y.py", "");
    let needs = "dependencies = [\"thing\"]\n[tool.uv]\n";
    let project = format!("{HEAD}{needs}index-url = \"http://{host}/simple\"\n");
    place.demo.write("pyproject.toml", &project);
    for address in [
        format!("http://{host}/y-1.0-py3-none-any.whl?p=${{HTTPS_PROXY}}"),
        format!("git+ssh://git@{host}/y"),
        format!("git+http://{host}/y"),
    ] {
        place.pack_with(
            "thing",
            "thing.py",
            "",
            &format!("Requires-Dist: y @ {address}\n"),
        );
        heard.lock().expect("log").clear();
        // Without what `uv` kept from the time before.
        let home = tempfile::tempdir().expect("folder");
        let problem = place.fails_with(&[
            ("HOME", home.path().as_os_str()),
            ("UV_CACHE_DIR", home.path().as_os_str()),
            ("HTTPS_PROXY", "http://sari:decoy@127.0.0.1:1".as_ref()),
        ]);
        let heard = heard.lock().expect("log");
        assert!(!place.ran().exists(), "{address}\n{problem}");
        // It did look into the package.
        assert!(heard.contains("/thing-1.0-py3"), "{heard}\n{problem}");
        assert!(!heard.contains("decoy"), "{address}\n{heard}");
        assert!(!heard.contains("/y"), "{address}\n{heard}");
        // uv names the address in its message, with the variable filled in.
        assert!(!problem.contains("decoy"), "{address}\n{problem}");
        assert_eq!(problem.contains("?p=***`"), address.contains("${"));
    }
}

/// An index has an address too, but there it stays as it is written.
#[test]
fn the_address_of_an_index_takes_no_variable_along() {
    let place = Place::new();
    let (host, heard) = stranger(|_| None);
    let home = tempfile::tempdir().expect("folder");
    let address = format!("http://{host}/${{LOGNAME}}/simple");
    for setting in [
        format!("[tool.uv]\nindex-url = \"{address}\"\n"),
        format!("[tool.uv]\nindex-url = \"http://{host}\"\nextra-index-url = [\"{address}\"]\n"),
        format!("[tool.uv]\nindex-url = \"http://{host}\"\nfind-links = [\"{address}\"]\n"),
        format!("[[tool.uv.index]]\nname = \"own\"\nurl = \"{address}\"\ndefault = true\n"),
    ] {
        heard.lock().expect("log").clear();
        let needs = "dependencies = [\"thing\"]\n";
        place
            .demo
            .write("pyproject.toml", &format!("{HEAD}{needs}{setting}"));
        let home = home.path().as_os_str();
        let problem = place.fails_with(&[("HOME", home), ("LOGNAME", "decoy".as_ref())]);
        let heard = heard.lock().expect("log");
        assert!(heard.contains("LOGNAME"), "{setting}\n{heard}\n{problem}");
        assert!(!heard.contains("decoy"), "{setting}\n{heard}");
    }
}

/// The last word, should `uv` ever start `git` after all.
#[test]
fn git_may_go_nowhere_if_uv_starts_it() {
    let place = Place::new();
    let programs = tempfile::tempdir().expect("folder");
    let uv = programs.path().join("uv");
    place.program(&uv);
    let text = format!(
        "#!/bin/sh\necho \"$GIT_ALLOW_PROTOCOL\" > '{}'\nexit 1\n",
        place.ran().display()
    );
    fs::write(&uv, text).expect("write");
    let mut path = programs.path().as_os_str().to_owned();
    path.push(":/usr/bin:/bin");
    let mut command = common::command(&place.demo, &["run"], true);
    command.env("PATH", path).stdin(Stdio::null());
    assert!(!command.output().expect("start").status.success());
    assert_eq!(read(&place.ran()), "none\n");
}

/// What people have in these files, with things that are only for other commands.
#[test]
fn ordinary_settings_of_uv_still_work() {
    let place = Place::new();
    let wheel = place.wheel();
    let settings = "resolution = \"highest\"\nprerelease = \"if-necessary-or-explicit\"\n\
         index-strategy = \"first-index\"\nrequired-version = \">=0.5\"\n\
         python-preference = \"managed\"\npython-downloads = \"manual\"\n\
         no-binary-package = [\"other\"]\nkeyring-provider = \"disabled\"\n\
         link-mode = \"symlink\"\nconcurrent-downloads = 2\nupgrade = true\n\
         no-build-isolation-package = [\"other\"]\n\
         cache-keys = [{ git = { commit = true } }, { env = \"HOME\" }]\n";
    let tables = "[tool.uv.audit]\nmalware-check-url = \"http://127.0.0.1:1\"\n\
         [tool.uv.pip]\nindex-url = \"http://127.0.0.1:1\"\n\
         [[tool.uv.index]]\nname = \"own\"\nurl = \"http://127.0.0.1:1\"\nexplicit = true\n\
         [tool.uv.sources]\nother = { index = \"own\", marker = \"sys_platform == 'linux'\" }\n";
    place.write_project(&format!("{settings}{tables}"), &wheel);
    assert_eq!(place.run().as_deref(), Ok("ok"));
    assert!(!place.ran().exists());

    // A file of its own is instead of those in the other one.
    let from = place.packages.display();
    let own = format!("no-index = true\nfind-links = [\"{from}\"]\nadd-bounds = \"exact\"\n");
    place.write_project("", &wheel);
    place.demo.write("uv.toml", &own);
    place.demo.write(".python-version", "# ours\n>=3.10\n");
    assert_eq!(place.run().as_deref(), Ok("ok"));
    assert!(!place.ran().exists());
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

/// `uv` asks the project's own build program for what the project needs if the two
/// files do not fit each other, and `--no-build` does not keep it from that.
#[test]
fn a_project_cannot_bring_its_own_build_program() {
    let place = Place::new();
    let code = format!("{}\n", place.note());
    place.pack("backend", "backend.py", &code);
    // What uv takes if the project names none.
    place.pack("setuptools", "setuptools.py", &code);
    place.demo.write("own/local.py", &code);
    let from = place.packages.display();
    let find = format!("[tool.uv]\nno-index = true\nfind-links = [\"{from}\"]\n");
    let head = "[project]\nname = \"p\"\ndynamic = [\"version\"]\nrequires-python = \">=3.10\"\n";
    let needs = "dependencies = [\"thing\"]\n";
    let brought = "[build-system]\nrequires = [\"backend\"]\nbuild-backend = \"backend\"\n";
    let own =
        "[build-system]\nrequires = []\nbuild-backend = \"local\"\nbackend-path = [\"own\"]\n";
    let package = "package = true\n";
    for project in [
        format!("{head}{needs}{brought}{find}"),
        format!("{head}{needs}{own}{find}"),
        format!("{head}{needs}{find}"),
        format!("{head}{needs}{find}{package}"),
        format!("{HEAD}{needs}{brought}{find}"),
    ] {
        for source in ["editable", "virtual", "directory"] {
            place.demo.write("pyproject.toml", &project);
            let own = format!("[[package]]\nname = \"p\"\nsource = {{ {source} = \".\" }}\n");
            place.demo.write("uv.lock", &format!("{LOCK}{own}"));
            let problem = place.run().expect_err("the files do not fit");
            assert!(!place.ran().exists(), "{source}\n{project}\n{problem}");
            // With a version of its own, uv needs no code to look for packages.
            let is_plain = project.contains("\nversion") || problem.contains("run `uv lock`");
            assert!(is_plain, "{source}\n{project}\n{problem}");
        }
    }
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
