//! Small projects that run in real processes.
// Each test file uses a part of this.
#![allow(dead_code)]

pub mod agent;
pub mod board;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;

use cakrawala_engine::Problem;
use cakrawala_engine::approval::{Approvals, Approved};
use cakrawala_engine::duck::Duck;
use cakrawala_engine::guard::Guard;
use cakrawala_engine::limits::Limits;
use cakrawala_engine::programs::{Checked, Programs};
use cakrawala_engine::project::{self, Kind, Project};
use cakrawala_engine::recipe::{self, Data};
use cakrawala_engine::run::{self, Context, Engine, Failure, Job, Used};
use cakrawala_engine::store::{Saved, Store};

pub const PROGRAM: &str = env!("CARGO_BIN_EXE_cakrawala");
/// In the settings of the user, so that an extreme step starts.
pub const NEVER_ASK: &str = "ask_from = \"never\"\n";
pub static KEEP_GOING: AtomicBool = AtomicBool::new(false);

/// Where all tests together keep the packages that they download, so nobody's own uv
/// sees them, and they come from the internet only once.
pub const DOWNLOADS: &str = concat!(env!("CARGO_TARGET_TMPDIR"), "/downloads");

/// These projects are our own.
pub fn approved() -> Approved {
    Approved::without_asking(Path::new(env!("CARGO_TARGET_TMPDIR")))
}

pub fn duck() -> Duck {
    Duck::new(PROGRAM.into())
}

/// For steps that write next to the files of the project on purpose: to note that
/// they ran, or to do damage. The sandbox refuses that. Goes before `run`.
pub const FREE: &str = "allow = [\"everything\"]\n";

/// What holds the programs of a run back, as in the real program.
pub fn guard() -> Guard {
    Guard::new(PROGRAM.into())
}

/// Checks the programs of a project or branch, and says yes to all of them.
pub fn checked<'a>(home: &Path, project: &'a Project, guard: &Guard) -> Checked<'a> {
    let programs = Programs::new(home);
    match programs.check(project, guard).expect("readable") {
        Ok(checked) => checked,
        Err(question) => {
            programs.allow(&question).expect("saved");
            let again = programs.check(project, guard).expect("readable");
            again.expect("a yes for all of it")
        }
    }
}

/// Splits a long test into several, which can then run at the same time. Each name
/// after the `=>` becomes a test that calls the function with its own number, from
/// 0, and with how many there are. The function does that part of the work. The
/// names are counted here, so nothing is left out when one is added or removed.
#[allow(unused_macros)]
macro_rules! in_parts {
    ($check:ident: $test:ident => $($part:ident)+) => {
        mod $test {
            const PARTS: &[&str] = &[$(stringify!($part)),+];

            $(#[test]
            fn $part() {
                let part = PARTS.iter().position(|part| *part == stringify!($part));
                super::$check(part.expect("a part"), PARTS.len());
            })+
        }
    };
}

#[allow(unused_imports)]
pub(crate) use in_parts;

/// Starting DuckDB takes longer than reading a small result, so all results that one test
/// looks at are read with the same one. It stays open until the program ends: on a Mac,
/// closing it while a thread ends can crash.
static READER: LazyLock<Mutex<duckdb::Connection>> =
    LazyLock::new(|| Mutex::new(duckdb::Connection::open_in_memory().expect("open")));

/// The result as text, one line per row.
pub fn rows(result: &Path, columns: &str) -> Vec<String> {
    let path = result.display().to_string().replace('\'', "''");
    let duckdb = READER.lock().unwrap_or_else(PoisonError::into_inner);
    duckdb
        .execute_batch(&format!("ATTACH '{path}' AS r (READ_ONLY)"))
        .expect("attach");
    let rows = duckdb
        .prepare(&format!(
            "SELECT concat_ws('|', {columns}) FROM r.result ORDER BY ALL"
        ))
        .expect("query")
        .query_map([], |row| row.get(0))
        .expect("query")
        .collect::<Result<_, _>>()
        .expect("rows");
    // Closes the file. The next result has the same name here, and Windows
    // does not delete an open file.
    duckdb.execute_batch("DETACH r").expect("detach");
    rows
}

/// The result of a step that gives one.
pub fn only(saved: &Saved) -> &Path {
    assert_eq!(saved.results.len(), 1);
    &saved.results["output"].path
}

pub struct Demo {
    pub folder: tempfile::TempDir,
    /// The user's own folder, with the approvals.
    pub home: tempfile::TempDir,
    pub store: Store,
}

impl Demo {
    pub fn new(nodes: &str, files: &[(&str, &str)]) -> Self {
        let folder = tempfile::tempdir().expect("folder");
        let manifest = format!("[project]\nname = \"demo\"\nformat = 1\n{nodes}");
        std::fs::write(folder.path().join("cakrawala.toml"), manifest).expect("write");
        let store = Store::new(folder.path());
        let demo = Self {
            folder,
            home: tempfile::tempdir().expect("folder"),
            store,
        };
        for (path, content) in files {
            demo.write(path, content);
        }
        demo
    }

    /// Its folder as the program says it. The program asks the system where it was started,
    /// and that has no links in it. On macOS, all temporary folders are behind one.
    pub fn place(&self) -> PathBuf {
        let folder = self.folder.path();
        match cfg!(unix) {
            true => folder.canonicalize().expect("a folder"),
            // It would be written in another way there.
            false => folder.to_owned(),
        }
    }

    pub fn write(&self, path: &str, content: &str) {
        let path = self.folder.path().join(path);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("create");
        std::fs::write(path, content).expect("write");
    }

    /// Writes the user's own settings.
    pub fn set(&self, settings: &str) {
        std::fs::write(self.home.path().join("settings.toml"), settings).expect("write");
    }

    /// Writes how long this computer needs for 1 GB, instead of measuring it.
    pub fn set_speed(&self, per_gb: Duration) {
        let file = self.home.path().join("speed");
        std::fs::write(file, format!("2 {}\n", per_gb.as_nanos())).expect("write");
    }

    pub fn run(&self, engine: &dyn Engine) -> Result<Saved, Problem> {
        run_project(self.folder.path(), &self.store, engine)
    }
}

/// What the program did.
pub struct Ended {
    pub code: Option<i32>,
    pub output: String,
    pub errors: String,
}

/// Runs the real program in the project, without a terminal. `approved` is
/// what the user answered to the question before.
pub fn cakrawala(demo: &Demo, arguments: &[&str], input: &str, approved: bool) -> Ended {
    let mut child = command(demo, arguments, approved)
        .stdin(Stdio::piped())
        .spawn()
        .expect("start");
    // It may not want any input, and then this fails.
    let _ = child
        .stdin
        .take()
        .expect("input")
        .write_all(input.as_bytes());
    let ended = child.wait_with_output().expect("wait");
    let text = |bytes| {
        String::from_utf8(bytes)
            .expect("text")
            .replace("\r\n", "\n")
    };
    Ended {
        code: ended.status.code(),
        output: text(ended.stdout),
        errors: text(ended.stderr),
    }
}

/// Says yes for the user. That counts for later changes of the project too.
pub fn approve(demo: &Demo) {
    let project = project::load(demo.folder.path()).expect("a valid project");
    let has_sandbox = guard().has_sandbox().expect("known");
    say_yes(demo.home.path(), &project, has_sandbox).expect("approve");
}

/// Says yes to everything that the project could ever ask as it is now.
pub fn say_yes(home: &Path, project: &Project, has_sandbox: bool) -> std::io::Result<()> {
    let approvals = Approvals::new(home);
    match approvals.question(project, has_sandbox)? {
        Some(question) => approvals.allow(&question).map(|_| ()),
        None => Ok(()),
    }
}

pub fn command(demo: &Demo, arguments: &[&str], approved: bool) -> Command {
    if approved {
        approve(demo);
    }
    let mut command = Command::new(PROGRAM);
    command
        .args(arguments)
        .current_dir(demo.folder.path())
        .env("CAKRAWALA_HOME", demo.home.path())
        .env("UV_CACHE_DIR", DOWNLOADS)
        // An agent can run these tests too.
        .env_remove("CLAUDE_CODE_CHILD_SESSION")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// Runs the real program in a terminal, and answers each question once the screen shows it.
/// As an answer, `\u{3}` is Ctrl-C. Gives the exit code and the screen without colours.
#[cfg(unix)]
pub fn in_a_terminal(
    demo: &Demo,
    arguments: &[&str],
    answers: &[(&str, &str)],
) -> (Option<i32>, String) {
    let ended = answering(&mut command(demo, arguments, true), answers);
    assert_eq!(ended.2, answers.len(), "it never asked: {}", ended.1);
    (ended.0, ended.1)
}

/// The same for any command. Also says how many of the questions came.
#[cfg(unix)]
pub fn answering(command: &mut Command, answers: &[(&str, &str)]) -> (Option<i32>, String, usize) {
    answering_with(command, answers, &mut |_| {})
}

/// The same, and something happens while each question is open. It gets the number of the
/// question.
#[cfg(unix)]
pub fn answering_with(
    command: &mut Command,
    answers: &[(&str, &str)],
    meanwhile: &mut dyn FnMut(usize),
) -> (Option<i32>, String, usize) {
    // These ask nothing if somebody else reads their screen.
    let needs_screen = |word| word == "proposal" || word == "history";
    let is_shown = command.get_args().any(needs_screen);
    let output = |screen: &std::os::fd::OwnedFd| match is_shown {
        true => screen.try_clone().expect("clone").into(),
        false => Stdio::null(),
    };
    answering_to(command, answers, meanwhile, output)
}

/// Runs something that asks nothing, also with what it says at the end.
#[cfg(unix)]
pub fn on_a_screen(command: &mut Command) -> (Option<i32>, String) {
    let output = |screen: &std::os::fd::OwnedFd| screen.try_clone().expect("clone").into();
    let (code, screen, _) = answering_to(command, &[], &mut |_| {}, output);
    (code, screen)
}

/// `output` says where the standard output goes.
#[cfg(unix)]
fn answering_to(
    command: &mut Command,
    answers: &[(&str, &str)],
    meanwhile: &mut dyn FnMut(usize),
    output: impl FnOnce(&std::os::fd::OwnedFd) -> Stdio,
) -> (Option<i32>, String, usize) {
    let (code, screen, asked) = in_colour(command, answers, meanwhile, output);
    let screen = console::strip_ansi_codes(&screen).into_owned();
    (code, screen, asked)
}

/// The same with the colours.
#[cfg(unix)]
pub fn in_colour(
    command: &mut Command,
    answers: &[(&str, &str)],
    meanwhile: &mut dyn FnMut(usize),
    output: impl FnOnce(&std::os::fd::OwnedFd) -> Stdio,
) -> (Option<i32>, String, usize) {
    use std::io::Read;

    use nix::fcntl::{FcntlArg, FdFlag, fcntl};
    use nix::sys::signal::{Signal, kill};
    use nix::unistd::Pid;

    let pair = nix::pty::openpty(None, None).expect("a terminal");
    // The program would keep its own terminal open otherwise, also after a test was ended.
    fcntl(&pair.master, FcntlArg::F_SETFD(FdFlag::FD_CLOEXEC)).expect("a terminal");
    let mut child = command
        .env("TERM", "xterm-256color")
        .env_remove("NO_COLOR")
        .stdin(pair.slave.try_clone().expect("clone"))
        .stdout(output(&pair.slave))
        .stderr(pair.slave)
        .spawn()
        .expect("start");
    // It keeps the other end of the terminal open otherwise, and then that never ends.
    command.stdin(Stdio::null());
    command.stdout(Stdio::null()).stderr(Stdio::null());
    let mut terminal = std::fs::File::from(pair.master);
    let mut screen = Vec::new();
    let mut asked = 0;
    let mut seen = 0;
    let mut piece = [0; 4096];
    // At the end there is nobody on the other side, which is an error on Linux.
    while let Ok(length @ 1..) = terminal.read(&mut piece) {
        screen.extend(&piece[..length]);
        let Some((question, answer)) = answers.get(asked) else {
            continue;
        };
        if !String::from_utf8_lossy(&screen[seen..]).contains(question) {
            continue;
        }
        seen = screen.len();
        meanwhile(asked);
        asked += 1;
        if *answer == "\u{3}" {
            let id = Pid::from_raw(child.id().try_into().expect("a process"));
            kill(id, Signal::SIGINT).expect("interrupt");
        } else {
            terminal.write_all(answer.as_bytes()).expect("answer");
        }
    }
    let code = child.wait().expect("wait").code();
    let screen = String::from_utf8_lossy(&screen).replace("\r\n", "\n");
    (code, screen, asked)
}

/// Without the times, which are different each time.
pub fn without_times(text: &str) -> String {
    let is_time = |word: &str| word.contains('.') && word.parse::<f64>().is_ok();
    let line = |line: &str| {
        let mut words: Vec<&str> = line.split(' ').collect();
        for index in (1..words.len()).rev() {
            if words[index].trim_end_matches(',') == "s" && is_time(words[index - 1]) {
                words.remove(index);
                words[index - 1] = "TIME";
            }
        }
        words.join(" ")
    };
    text.lines().map(line).collect::<Vec<_>>().join("\n")
}

/// The state of each step, without how long it took.
pub fn lines(text: &str) -> BTreeMap<String, String> {
    let lines = without_times(text);
    let steps = lines.lines().filter_map(|line| {
        let (name, rest) = line.strip_prefix("  ")?.split_once(' ')?;
        let words: Vec<&str> = rest.split_whitespace().collect();
        Some((name.to_owned(), words.join(" ")))
    });
    steps.collect()
}

/// Changes the data file just after the real engine has read it.
pub struct Meddler {
    pub duck: Duck,
    pub file: PathBuf,
}

impl Engine for Meddler {
    fn run(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure> {
        let done = self.duck.run(job, stop);
        std::fs::write(&self.file, "a\n2\n").expect("write");
        done
    }

    fn remote_version(&self, _: &str, _: &AtomicBool) -> Result<Option<String>, Failure> {
        unreachable!("this project has only local files")
    }
}

/// Runs every node in order and returns what each one gave. Steps that run
/// inside others give nothing.
pub fn run_all(
    folder: &Path,
    store: &Store,
    engine: &dyn Engine,
) -> Result<BTreeMap<String, Saved>, Problem> {
    let project = project::load(folder).expect("a valid project");
    let data = Data::look(&project, store, engine, &approved(), &KEEP_GOING);
    let mut all = BTreeMap::new();
    for node in &project.nodes {
        let is_merged = !data.runs_inside(&node.name).is_empty();
        if !matches!(node.kind, Kind::Data(_)) && !is_merged {
            let recipes = recipe::recipes(&project, &data, store).expect("recipes");
            let context = Context {
                project: &Checked::of_project(&project).expect("no branch"),
                data: &data,
                store,
                engine,
                stop: &KEEP_GOING,
                limits: Limits::default(),
                guard: &guard(),
            };
            let saved = run::node(&context, node, &recipes, 1, &Used::default());
            let saved = saved.map_err(|broken| broken.problem)?;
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

/// A script as a file, and the start of the `run` list that starts it.
pub struct Script {
    pub file: (&'static str, &'static str),
    pub run: &'static str,
}

pub fn script(bash: &'static str, powershell: &'static str) -> Script {
    if cfg!(windows) {
        Script {
            file: ("step.ps1", powershell),
            run: r#""pwsh", "-NoProfile", "-File", "step.ps1""#,
        }
    } else {
        Script {
            file: ("step.sh", bash),
            run: r#""bash", "step.sh""#,
        }
    }
}

/// Without the line ends of the system.
pub fn read(path: &Path) -> String {
    let text = std::fs::read_to_string(path).expect("read");
    text.replace("\r\n", "\n")
}

pub fn keys(demo: &Demo, node: &str) -> Result<String, String> {
    let project = project::load(demo.folder.path()).expect("a valid project");
    let data = Data::look(&project, &demo.store, &duck(), &approved(), &KEEP_GOING);
    let recipes = recipe::recipes(&project, &data, &demo.store).expect("recipes");
    match &recipes[node] {
        Ok(recipe) => Ok(recipe.key().to_string()),
        Err(unknown) => Err(unknown.reason.clone()),
    }
}

pub fn results(demo: &Demo) -> usize {
    let results = demo.folder.path().join(".cakrawala/results");
    std::fs::read_dir(results).expect("folder").count()
}

/// Runs one node that needs no other to run first.
pub fn try_node(demo: &Demo, name: &str, stop: &AtomicBool) -> Result<Saved, Problem> {
    try_node_with(demo, name, stop, &guard())
}

pub fn try_node_with(
    demo: &Demo,
    name: &str,
    stop: &AtomicBool,
    guard: &Guard,
) -> Result<Saved, Problem> {
    let project = project::load(demo.folder.path()).expect("a valid project");
    let data = Data::look(&project, &demo.store, &duck(), &approved(), &KEEP_GOING);
    let recipes = recipe::recipes(&project, &data, &demo.store).expect("recipes");
    let node = project.nodes.iter().find(|node| node.name == name);
    let node = node.expect("the node");
    let context = Context {
        project: &Checked::of_project(&project).expect("no branch"),
        data: &data,
        store: &demo.store,
        engine: &duck(),
        stop,
        limits: Limits::default(),
        guard,
    };
    run::node(&context, node, &recipes, 1, &Used::default()).map_err(|broken| broken.problem)
}

/// A small web server for one CSV file. Its content changes with each version.
pub fn serve(headers: fn(usize) -> String) -> (String, Arc<AtomicUsize>) {
    let (address, version, _) = serve_and_count(headers);
    (address, version)
}

/// Also counts how often the content was sent. Answers several requests at the
/// same time.
pub fn serve_and_count(
    headers: fn(usize) -> String,
) -> (String, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = format!("http://{}/t.csv", listener.local_addr().expect("address"));
    let version = Arc::new(AtomicUsize::new(1));
    let sent = Arc::new(AtomicUsize::new(0));
    let (current, count) = (Arc::clone(&version), Arc::clone(&sent));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let (current, count) = (Arc::clone(&current), Arc::clone(&count));
            std::thread::spawn(move || {
                let mut stream = stream.expect("stream");
                let number = current.load(Ordering::Relaxed);
                let request: Vec<String> = BufReader::new(stream.try_clone().expect("clone"))
                    .lines()
                    .map_while(Result::ok)
                    .take_while(|line| !line.is_empty())
                    .collect();
                let body = format!("a\n{number}\n");
                let head_only = request.first().is_some_and(|line| line.starts_with("HEAD"));
                if !head_only {
                    count.fetch_add(1, Ordering::Relaxed);
                }
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n{}\r\n{}",
                    body.len(),
                    headers(number),
                    if head_only { "" } else { &body }
                );
            });
        }
    });
    (address, version, sent)
}

/// A query that never ends.
pub const ENDLESS: &str =
    "SELECT count(*) AS n FROM range(10000000) a, range(10000000) b WHERE hash(a, b) = 1";

/// Starts another process that writes to a file again and again, and waits.
pub fn endless() -> Script {
    script(
        "(while true; do echo x >> beats; sleep 0.05; done) &\nwait\n",
        "Start-Process pwsh -NoNewWindow -ArgumentList '-NoProfile', '-Command', \
         \"while (`$true) { 'x' | Add-Content beats; Start-Sleep -Milliseconds 50 }\"\nStart-Sleep 600\n",
    )
}

/// All our processes work in the folder of the project.
#[cfg(target_os = "linux")]
pub fn assert_no_process(folder: &Path) {
    let find = || {
        let processes = std::fs::read_dir("/proc").expect("/proc").flatten();
        let mut inside = processes.filter(|process| {
            std::fs::read_link(process.path().join("cwd")).is_ok_and(|place| place == folder)
        });
        inside
            .next()
            .map(|process| std::fs::read_to_string(process.path().join("cmdline")))
    };
    // The one that waits for the end of Cakrawala needs a moment to see it.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while let Some(process) = find() {
        assert!(
            std::time::Instant::now() < deadline,
            "still running: {process:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(not(target_os = "linux"))]
pub fn assert_no_process(folder: &Path) {
    let size = || std::fs::metadata(folder.join("beats")).map_or(0, |beats| beats.len());
    std::thread::sleep(Duration::from_millis(500));
    let before = size();
    std::thread::sleep(Duration::from_millis(1000));
    assert_eq!(size(), before, "something is still running");
}
