//! Another program looks at our files while we work, as a virus scanner does. On Windows, a
//! folder with an open file in it cannot be moved, however kind the other program is.

mod common;

use std::collections::{BTreeSet, VecDeque};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cakrawala_engine::branch::Branch;
use cakrawala_engine::project;
use cakrawala_engine::proposal::Proposal;
use cakrawala_engine::recipe::Data;
use common::agent::{Client, NEWEST, taxi};
use common::{Demo, FREE, KEEP_GOING, approved, cakrawala, command, duck, only, read, script};
use serde_json::json;

/// How long it has each file open.
const LOOK: Duration = Duration::from_millis(250);

/// Opens every new file in these folders once, as soon as it is there.
struct Scanner {
    stop: Arc<AtomicBool>,
    works: Option<JoinHandle<()>>,
}

impl Scanner {
    fn start(demo: &Demo) -> Self {
        let folders = [demo.folder.path(), demo.home.path()].map(ToOwned::to_owned);
        let stop = Arc::new(AtomicBool::new(false));
        let ends = Arc::clone(&stop);
        let mut seen = BTreeSet::new();
        // What was there before is of no interest.
        look(&folders, &mut seen, &mut VecDeque::new());
        let works = std::thread::spawn(move || {
            let mut open = VecDeque::new();
            while !ends.load(Ordering::Relaxed) {
                look(&folders, &mut seen, &mut open);
                while open
                    .front()
                    .is_some_and(|(since, _): &(Instant, File)| since.elapsed() > LOOK)
                {
                    open.pop_front();
                }
                std::thread::yield_now();
            }
        });
        Self {
            stop,
            works: Some(works),
        }
    }
}

impl Drop for Scanner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.works.take().expect("one").join().expect("no panic");
    }
}

fn look(folders: &[PathBuf], seen: &mut BTreeSet<PathBuf>, open: &mut VecDeque<(Instant, File)>) {
    let mut waiting = folders.to_vec();
    while let Some(folder) = waiting.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => waiting.push(path),
                Ok(kind) if kind.is_file() && !seen.contains(&path) => {
                    // Otherwise again later, because who writes it can have it alone.
                    if let Ok(file) = File::open(&path) {
                        open.push_back((Instant::now(), file));
                        seen.insert(path);
                    }
                }
                _ => {}
            }
        }
    }
}

#[test]
fn a_step_can_give_a_folder() {
    let step = script(
        "for i in 1 2 3; do echo round $i > \"$1/$i.txt\"; done\n",
        "$to = $args[0]\n1..3 | ForEach-Object { Set-Content (Join-Path $to \"$_.txt\") \"round $_\" }\n",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.x]\n{FREE}run = [{}, \"{{output}}\"]\ngives = \"folder\"\nreuse = false\n",
            step.run
        ),
        &[step.file],
    );
    let _scanner = Scanner::start(&demo);
    for round in 0..3 {
        // Something else each time, or it is there already.
        let text = read(&demo.folder.path().join(step.file.0));
        demo.write(
            step.file.0,
            &text.replace("round", &format!("round {round}")),
        );
        let ended = cakrawala(&demo, &["run"], "", true);
        assert_eq!(ended.code, Some(0), "{}", ended.errors);
        let found = demo.run(&duck()).expect("a result");
        assert_eq!(fs::read_dir(only(&found)).expect("folder").count(), 3);
    }
}

#[test]
fn a_branch_can_be_made_and_deleted() {
    let demo = taxi();
    let own = project::load(demo.folder.path()).expect("valid");
    let data = Data::look(&own, &demo.store, &duck(), &approved(), &KEEP_GOING);
    let _scanner = Scanner::start(&demo);
    for round in 0..3 {
        let name = format!("b{round}");
        let branch = Branch::create(&own, &data, &demo.store, &name).expect("a branch");
        fs::write(branch.path("nodes/new.sql").expect("a file"), "x").expect("write");
        // Until the other program has seen it.
        std::thread::sleep(LOOK / 4);
        Branch::delete(demo.folder.path(), &name).expect("deleted");
    }
}

#[test]
fn a_proposal_can_be_made_again_and_refused() {
    let demo = taxi();
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    let _scanner = Scanner::start(&demo);
    for round in 0..3 {
        let text = format!("SELECT {round} AS n FROM long_trips\n");
        let file = json!({"branch": "a", "path": "nodes/by_zone.sql", "text": text});
        client.done("write_file", file);
        client.done("propose", json!({"branch": "a", "why": "better"}));
    }
    // As `--refuse` does it, which needs a terminal.
    let own = project::load(demo.folder.path()).expect("valid");
    let proposal = Proposal::open(demo.home.path(), &own.folder, "a").expect("readable");
    let proposal = proposal.expect("a proposal");
    assert!(proposal.refuse(&own, None).expect("refused"));
    client.leave();
}

/// It is open the whole time here, and who reads it then goes on with the old one.
#[test]
fn a_file_of_the_user_is_replaced_while_somebody_reads_it() {
    let step = script("echo new\n", "'new'\n");
    let demo = Demo::new(
        &format!("[nodes.x]\nrun = [{}]\ngives = \"txt\"\n", step.run),
        &[step.file, ("out.txt", "old")],
    );
    let _open = File::open(demo.folder.path().join("out.txt")).expect("open");
    let ended = cakrawala(&demo, &["run", "--out", "x=out.txt"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    assert_eq!(read(&demo.folder.path().join("out.txt")).trim(), "new");
}

/// Every file with this name, however deep.
fn named(folder: &Path, name: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        match path.is_dir() {
            true => found.extend(named(&path, name)),
            false if entry.file_name() == name => found.push(path),
            false => {}
        }
    }
    found
}

/// The agent can look at it at that moment.
#[test]
fn a_proposal_goes_on_after_a_part_of_it_while_somebody_reads_it() {
    let demo = taxi();
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    for (step, from) in [("by_zone", "long_trips"), ("long_trips", "trips")] {
        let text = format!("SELECT zone, fare FROM {from}\n");
        let file = json!({"branch": "a", "path": format!("nodes/{step}.sql"), "text": text});
        client.done("write_file", file);
    }
    client.done("propose", json!({"branch": "a", "why": "better"}));
    client.leave();

    let own = project::load(demo.folder.path()).expect("valid");
    let open = || {
        let found = Proposal::open(demo.home.path(), &own.folder, "a");
        found.expect("readable").expect("one")
    };
    let proposal = open();
    let part = ["by_zone".to_owned()];
    let against = proposal.against(&own).expect("possible");
    let (merged, _) = against.with(&part).expect("possible");
    merged.take(&own, "a").expect("taken");
    let about = named(demo.home.path(), "proposal.json");
    let _open = File::open(&about[0]).expect("open");
    assert_eq!(proposal.settle(&own, &merged, false).ok(), Some(false));

    let own = project::load(demo.folder.path()).expect("valid");
    let proposal = open();
    let since = proposal.against(&own).expect("possible").since();
    assert!(since.by_user.is_empty(), "{:?}", since.by_user);
}

#[test]
fn a_log_without_the_password_is_kept_while_somebody_reads_it() {
    let step = script(
        "echo \"asked $HTTPS_PROXY\" >&2\nwhile [ ! -e go ]; do sleep 0.05; done\necho ok\n",
        "[Console]::Error.WriteLine(\"asked $env:HTTPS_PROXY\")\n\
         while (-not (Test-Path go)) { Start-Sleep -Milliseconds 50 }\n'ok'\n",
    );
    let demo = Demo::new(
        &format!("[nodes.x]\n{FREE}run = [{}]\ngives = \"txt\"\n", step.run),
        &[step.file],
    );
    let ours = demo.folder.path().join(".cakrawala");
    let mut run = command(&demo, &["run"], true);
    run.env("HTTPS_PROXY", "http://sari:decoy-1234@proxy.example:3128");
    let run = run.spawn().expect("start");
    let deadline = Instant::now() + Duration::from_secs(60);
    let _open = loop {
        if let Some(log) = named(&ours.join("drafts"), "log").first() {
            break File::open(log).expect("open");
        }
        assert!(Instant::now() < deadline, "it does not run");
        std::thread::sleep(Duration::from_millis(20));
    };
    demo.write("go", "");
    let ended = run.wait_with_output().expect("wait");
    assert!(ended.status.success(), "{ended:?}");
    assert_eq!(read(&ours.join("logs/x.log")).trim(), "asked ***");
}
