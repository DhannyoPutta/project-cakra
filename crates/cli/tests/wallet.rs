//! Wallets, as several programs use them at the same time.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use cakrawala_engine::approval::Approvals;
use cakrawala_engine::ledger::Outcome;
use cakrawala_engine::project;
use cakrawala_engine::wallet::{Ended, Limits, Refused, RunId, Standing, State, Wallet, Work};

mod common;

use common::Demo;

const GB: u64 = 1_000_000_000;
const MINUTE: Duration = Duration::from_secs(60);

/// Of the file, see `VERSION` in the engine.
const NEWEST: i64 = 3;

const WORK: Work<'_> = Work {
    branch: "faster",
    steps: "by_zone",
    on_sample: false,
};

fn limits(data: u64, time: Duration) -> Limits {
    Limits {
        data,
        time,
        ends: SystemTime::now() + Duration::from_secs(3600),
    }
}

fn demo() -> Demo {
    // With a program, so that there is something to approve.
    Demo::new("[nodes.x]\nrun = [\"echo\"]\ngives = \"txt\"\n", &[])
}

fn wallet(demo: &Demo) -> Wallet {
    Wallet::new(demo.home.path(), demo.folder.path()).expect("a project")
}

fn filled(demo: &Demo, data: u64, time: Duration) -> Wallet {
    let wallet = wallet(demo);
    wallet.fill(&limits(data, time)).expect("filled");
    wallet
}

fn state(wallet: &Wallet) -> State {
    wallet.state().expect("a wallet")
}

/// The file of the only wallet.
fn file(demo: &Demo) -> std::path::PathBuf {
    let files = fs::read_dir(demo.home.path().join("wallets")).expect("folder");
    let mut files = files.map(|file| file.expect("file").path());
    files
        .find(|file| file.extension().is_some_and(|end| end == "db"))
        .expect("a wallet")
}

/// Not a test of its own. The others start it as another program, which takes 3
/// from the data and 10 ms from the time, again and again. With `UNTIL`, it goes
/// on after a refusal, until there is a file in that place.
#[test]
#[ignore = "the other tests start it"]
fn taker() {
    let Some(places) = std::env::var_os("TAKER") else {
        return;
    };
    let places: Vec<_> = std::env::split_paths(&places).collect();
    let wallet = Wallet::new(&places[0], &places[1]).expect("a project");
    let stays = std::env::var_os("STAYS").is_some();
    let until = std::env::var_os("UNTIL");
    let waits = || until.as_ref().is_some_and(|it| !Path::new(it).exists());
    let start = Instant::now();
    loop {
        match wallet.take(&WORK, 3) {
            Ok(run) => {
                let time = wallet.take_time(&run, Duration::from_millis(10));
                println!("\ntook 3 {}", time.unwrap_or_default().as_micros());
            }
            // Not for ever, because the test can have failed.
            Err(_) if start.elapsed() < MINUTE && waits() => {
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(Refused::NoData { .. } | Refused::NoTime) => return,
            Err(refused) => panic!("{refused:?}"),
        }
        if stays {
            std::thread::sleep(MINUTE);
        }
    }
}

fn start_taker(demo: &Demo, stays: bool) -> Child {
    let mut command = taker_of(demo);
    if stays {
        command.env("STAYS", "yes");
    }
    command.spawn().expect("start")
}

fn taker_of(demo: &Demo) -> Command {
    let mut command = Command::new(std::env::current_exe().expect("this program"));
    let places = [demo.home.path(), demo.folder.path()];
    command
        .args(["taker", "--exact", "--ignored", "--nocapture"])
        .env("TAKER", std::env::join_paths(places).expect("paths"))
        .stdout(Stdio::piped());
    command
}

/// What a taker says it got.
fn took(line: &str) -> Option<(u64, u64)> {
    let (data, time) = line.strip_prefix("took ")?.split_once(' ')?;
    Some((data.parse().expect("data"), time.parse().expect("time")))
}

/// Waits for the takers, and adds up what they got.
fn all_of(takers: Vec<Child>) -> (u64, u64) {
    let (mut got, mut got_time) = (0, 0);
    for taker in takers {
        let ended = taker.wait_with_output().expect("wait");
        assert!(ended.status.success());
        let output = String::from_utf8_lossy(&ended.stdout);
        for (data, time) in output.lines().filter_map(took) {
            got += data;
            got_time += time;
        }
    }
    (got, got_time)
}

#[test]
fn many_programs_never_get_more_than_it_holds() {
    // Once the data ends first, and once the time.
    for (data, time) in [(200, MINUTE), (1_000_000, Duration::from_millis(605))] {
        let demo = demo();
        let wallet = filled(&demo, data, time);
        let takers: Vec<Child> = (0..20).map(|_| start_taker(&demo, false)).collect();
        let (got, got_time) = all_of(takers);
        let now = state(&wallet);
        assert_eq!(now.data_used, got);
        assert_eq!(now.time_used, Duration::from_micros(got_time));
        match data {
            // Another 3 do not fit.
            200 => assert_eq!(got, 198),
            _ => assert_eq!(got_time, 605_000),
        }
    }
}

/// The user fills it in several windows at once, which replaces the file, while
/// agents ask for more all the time.
#[test]
fn a_damaged_wallet_is_replaced_only_once() {
    for _ in 0..2 {
        let demo = demo();
        let wallet = filled(&demo, 0, MINUTE);
        let until = demo.home.path().join("until");
        let start = |_| taker_of(&demo).env("UNTIL", &until).spawn();
        let takers = (0..8).map(|n| start(n).expect("start")).collect();
        let lock = fs::File::options()
            .write(true)
            .open(file(&demo).with_extension("lock"))
            .expect("open");
        // Not in the middle of what a taker does, which could repair it.
        lock.lock().expect("lock");
        fs::write(file(&demo), "no wallet at all").expect("write");
        drop(lock);

        std::thread::scope(|scope| {
            for _ in 0..6 {
                scope.spawn(|| wallet.fill(&limits(200, MINUTE)).expect("filled"));
            }
        });
        let start = Instant::now();
        while state(&wallet).data_used < 198 && start.elapsed() < MINUTE / 6 {
            std::thread::sleep(Duration::from_millis(5));
        }
        fs::write(&until, "").expect("write");
        let (got, _) = all_of(takers);
        assert_eq!((got, state(&wallet).data_used), (198, 198));
    }
}

#[test]
fn a_killed_program_gives_nothing_back() {
    let demo = demo();
    let wallet = filled(&demo, 10, MINUTE);
    let mut taker = start_taker(&demo, true);
    let lines = BufReader::new(taker.stdout.take().expect("output")).lines();
    let mut lines = lines.map_while(Result::ok);
    assert!(lines.any(|line| took(&line).is_some()));
    taker.kill().expect("kill");
    taker.wait().expect("wait");
    let now = state(&wallet);
    assert_eq!(now.data_used, 3);
    assert_eq!(now.time_used, Duration::from_millis(10));
    assert_eq!(now.runs[0].ended, None);
}

/// A step goes on while it waits, and only so much is set aside for that.
#[test]
fn asking_all_the_time_keeps_nobody_else_waiting() {
    let demo = demo();
    let wallet = filled(&demo, 1_000_000, MINUTE);
    let (turns, has_ended) = (AtomicUsize::new(0), AtomicBool::new(false));
    let most = thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                while !has_ended.load(Ordering::Relaxed) {
                    wallet.take(&WORK, 1).expect("enough");
                    turns.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
        let wait = || {
            thread::sleep(Duration::from_millis(20));
            let before = turns.load(Ordering::Relaxed);
            wallet.take(&WORK, 1).expect("enough");
            turns.load(Ordering::Relaxed) - before
        };
        // Everyone looks again and again if it is their turn, so chance decides who is next: half
        // the waits end within 2 turns, a rare one takes 15. On a busy computer we can also wait
        // for a processor, so the best round counts. If the one who just had it could take it
        // again at once, each round had a wait of more than 200.
        let rounds = [(); 3].map(|()| (0..20).map(|_| wait()).max());
        has_ended.store(true, Ordering::Relaxed);
        rounds.into_iter().min().flatten()
    });
    assert!(most <= Some(40), "{most:?} turns of the others");
}

#[test]
fn it_is_all_or_nothing() {
    let demo = demo();
    let wallet = filled(&demo, 20 * GB, MINUTE);
    wallet.take(&WORK, 17 * GB).expect("enough");
    let refused = wallet.take(&WORK, 4 * GB).expect_err("too much");
    let (needs, left) = (4 * GB, 3 * GB);
    assert_eq!(refused, Refused::NoData { needs, left });
    wallet.take(&WORK, 3 * GB).expect("exactly enough");
    let now = state(&wallet);
    assert_eq!(now.data_used, 20 * GB);
    let ended: Vec<_> = now.runs.iter().map(|run| run.ended).collect();
    assert_eq!(ended, [None, Some(Ended::Refused), None]);
    assert_eq!(now.runs[1].data, 4 * GB);
    assert_eq!(now.runs[1].branch, "faster");
}

#[test]
fn a_run_can_take_more_data_while_it_goes_on() {
    let demo = demo();
    let wallet = filled(&demo, 10, MINUTE);
    let run = wallet.take(&WORK, 1).expect("enough");
    let other = wallet.take(&WORK, 1).expect("enough");
    // Two runs that ask again and again, at the same time.
    let taken: u64 = std::thread::scope(|scope| {
        let ask = |run| {
            let wallet = &wallet;
            scope.spawn(move || {
                let asked = (0..10).filter(|_| wallet.take_more(run, 3).is_ok());
                asked.count() as u64
            })
        };
        let asked = [ask(&run), ask(&other)];
        asked.map(|one| one.join().expect("no panic")).iter().sum()
    });
    assert_eq!(taken, 2);
    assert_eq!(state(&wallet).data_used, 8);
    let too_much = Refused::NoData { needs: 3, left: 2 };
    assert_eq!(wallet.take_more(&run, 3), Err(too_much));
    assert_eq!(wallet.take_more(&run, 2), Ok(()));

    // It is a part of what the run took, so the end does not take it again.
    let took = state(&wallet).runs[1].data;
    let all = Some(took);
    wallet.finish(&run, Outcome::Done, "", all).expect("known");
    assert_eq!(state(&wallet).data_used, 10);
    assert_eq!(wallet.take_more(&run, 0), Err(Refused::UnknownRun));
    wallet.close().expect("closed");
    assert_eq!(wallet.take_more(&other, 0), Err(Refused::Closed));
    wallet.fill(&limits(10, MINUTE)).expect("a new one");
    assert_eq!(wallet.take_more(&other, 1), Err(Refused::Closed));
}

#[test]
fn time_is_taken_while_a_run_goes_on() {
    let demo = demo();
    let wallet = filled(&demo, GB, Duration::from_millis(2500));
    let run = wallet.take(&WORK, 0).expect("open");
    let second = Duration::from_secs(1);
    assert_eq!(wallet.take_time(&run, second), Ok(second));
    assert_eq!(wallet.take_time(&run, second), Ok(second));
    assert_eq!(
        wallet.take_time(&run, second),
        Ok(Duration::from_millis(500))
    );
    assert_eq!(wallet.take_time(&run, second), Err(Refused::NoTime));
    // Then nothing starts either, also if it goes through no data.
    assert_eq!(wallet.take(&WORK, 0), Err(Refused::NoTime));
    let now = state(&wallet);
    assert_eq!(now.runs.last().expect("a run").time, now.limits.time);
}

/// Otherwise many short runs would be free.
#[test]
fn the_smallest_time_is_not_free() {
    let demo = demo();
    let wallet = filled(&demo, GB, Duration::from_micros(2));
    let run = wallet.take(&WORK, 0).expect("open");
    for _ in 0..2 {
        wallet
            .take_time(&run, Duration::from_nanos(1))
            .expect("left");
    }
    let last = wallet.take_time(&run, Duration::from_nanos(1));
    assert_eq!(last, Err(Refused::NoTime));
}

#[test]
fn nothing_comes_back_when_a_run_ends() {
    let demo = demo();
    let wallet = filled(&demo, 100, MINUTE);
    let end = |run: &RunId, outcome, data| wallet.finish(run, outcome, "", data);
    let less = wallet.take(&WORK, 10).expect("enough");
    end(&less, Outcome::Failed, Some(1)).expect("known");
    assert_eq!(state(&wallet).data_used, 10);
    // It went through more than expected.
    let more = wallet.take(&WORK, 10).expect("enough");
    end(&more, Outcome::Done, Some(25)).expect("known");
    assert_eq!(state(&wallet).data_used, 35);
    // Only once.
    let again = end(&more, Outcome::Done, Some(90));
    assert_eq!(again, Err(Refused::UnknownRun));
    assert_eq!(wallet.take_time(&more, MINUTE), Err(Refused::UnknownRun));
    let much = wallet.take(&WORK, 0).expect("open");
    end(&much, Outcome::Done, Some(u64::MAX)).expect("known");
    let refused = wallet.take(&WORK, 1);
    assert_eq!(refused, Err(Refused::NoData { needs: 1, left: 0 }));
    let ended: Vec<_> = state(&wallet).runs.iter().map(|run| run.ended).collect();
    let done = Some(Ended::Run(Outcome::Done));
    let failed = Some(Ended::Run(Outcome::Failed));
    assert_eq!(ended, [Some(Ended::Refused), done, done, failed]);
}

#[test]
fn numbers_cannot_overflow() {
    let demo = demo();
    let wallet = wallet(&demo);
    let most = i64::MAX as u64;
    let too_much = [
        limits(most + 1, MINUTE),
        limits(u64::MAX, MINUTE),
        limits(GB, Duration::MAX),
        Limits {
            ends: SystemTime::now(),
            ..limits(GB, MINUTE)
        },
        Limits {
            ends: SystemTime::UNIX_EPOCH,
            ..limits(GB, MINUTE)
        },
    ];
    for limits in too_much {
        let refused = wallet.fill(&limits);
        assert!(matches!(refused, Err(Refused::BadLimits(_))), "{limits:?}");
    }
    assert_eq!(wallet.state().err(), Some(Refused::Missing));

    wallet.fill(&limits(most, MINUTE)).expect("filled");
    wallet.take(&WORK, most - 1).expect("enough");
    for data in [2, most, most + 1, u64::MAX] {
        let refused = wallet.take(&WORK, data).expect_err("too much");
        assert_eq!(
            refused,
            Refused::NoData {
                needs: data,
                left: 1
            }
        );
    }
    let run = wallet.take(&WORK, 1).expect("enough");
    assert_eq!(wallet.take_time(&run, Duration::MAX), Ok(MINUTE));
}

#[test]
fn changing_it_keeps_what_is_used() {
    let demo = demo();
    let wallet = filled(&demo, 20, MINUTE);
    let run = wallet.take(&WORK, 15).expect("enough");
    wallet.take_time(&run, MINUTE / 2).expect("enough");
    wallet.fill(&limits(40, 2 * MINUTE)).expect("changed");
    let now = state(&wallet);
    assert_eq!((now.data_used, now.limits.data), (15, 40));
    assert_eq!(now.time_used, MINUTE / 2);
    // Less than what is used already.
    wallet.fill(&limits(10, MINUTE)).expect("changed");
    let refused = wallet.take(&WORK, 1);
    assert_eq!(refused, Err(Refused::NoData { needs: 1, left: 0 }));
}

#[test]
fn a_closed_wallet_refuses_until_a_new_one_is_opened() {
    let demo = demo();
    let wallet = filled(&demo, 20, MINUTE);
    let run = wallet.take(&WORK, 15).expect("enough");
    wallet.close().expect("closed");
    assert_eq!(state(&wallet).standing, Standing::Closed);
    assert_eq!(wallet.take(&WORK, 1), Err(Refused::Closed));
    let second = Duration::from_secs(1);
    assert_eq!(wallet.take_time(&run, second), Err(Refused::Closed));
    // How it went is still worth knowing.
    wallet
        .finish(&run, Outcome::Stopped, "stopped", None)
        .expect("known");
    assert_eq!(state(&wallet).runs[0].message, "stopped");

    let old = wallet.fill(&limits(20, MINUTE));
    old.expect("a new one");
    let now = state(&wallet);
    assert_eq!((now.data_used, now.runs.len()), (0, 0));
    assert_eq!(now.standing, Standing::Open);
}

#[test]
fn a_run_does_not_go_on_with_the_next_wallet() {
    let demo = demo();
    let wallet = filled(&demo, 10, MINUTE);
    let run = wallet.take(&WORK, 1).expect("enough");
    wallet.close().expect("closed");
    wallet.fill(&limits(10, MINUTE)).expect("a new one");
    let refused = wallet.take_time(&run, MINUTE);
    assert_eq!(refused, Err(Refused::Closed));
    // What it used is not the business of the new one either.
    let used = Some(5);
    wallet
        .finish(&run, Outcome::Stopped, "", used)
        .expect("known");
    let state = state(&wallet);
    assert_eq!((state.data_used, state.time_used), (0, Duration::ZERO));
}

#[test]
fn a_wallet_that_is_missing_or_damaged_refuses() {
    let demo = demo();
    let wallet = wallet(&demo);
    assert_eq!(wallet.take(&WORK, 0), Err(Refused::Missing));
    assert_eq!(wallet.close(), Err(Refused::Missing));
    assert!(!demo.home.path().join("wallets").exists());

    wallet.fill(&limits(20, MINUTE)).expect("filled");
    let file = file(&demo);
    let whole = fs::read(&file).expect("read");
    let with = |sql: &str| {
        fs::write(&file, &whole).expect("write");
        let db = rusqlite::Connection::open(&file).expect("open");
        db.execute_batch(sql).expect(sql);
    };
    let is_damaged = |what: &str| {
        assert_eq!(wallet.take(&WORK, 0), Err(Refused::Damaged), "{what}");
        assert_eq!(wallet.state().err(), Some(Refused::Damaged), "{what}");
    };
    for (what, bytes) in [
        ("empty", &b""[..]),
        ("half", &whole[..whole.len() / 2]),
        (
            "text",
            b"this is not a wallet, but it is long enough for one",
        ),
    ] {
        fs::write(&file, bytes).expect("write");
        is_damaged(what);
    }
    for sql in [
        "DELETE FROM wallets",
        "DROP TABLE runs",
        "PRAGMA user_version = 0",
        "PRAGMA ignore_check_constraints = 1; UPDATE wallets SET data_used = -5",
        "PRAGMA ignore_check_constraints = 1; UPDATE wallets SET time_used = -5",
        "CREATE TRIGGER t AFTER INSERT ON runs BEGIN UPDATE wallets SET data_used = 0; END",
    ] {
        with(sql);
        is_damaged(sql);
    }
    // The user can start again.
    wallet.fill(&limits(20, MINUTE)).expect("filled");
    wallet.take(&WORK, 20).expect("enough");

    let set_version = |version: i64| {
        let db = rusqlite::Connection::open(&file).expect("open");
        let set = db.pragma_update(None, "user_version", version);
        set.expect("set the version");
    };
    set_version(NEWEST + 1);
    assert_eq!(wallet.take(&WORK, 0), Err(Refused::Newer));
    assert_eq!(wallet.fill(&limits(20, MINUTE)), Err(Refused::Newer));
    // That one still belongs to this project.
    set_version(NEWEST);
    assert_eq!(state(&wallet).data_used, 20);

    fs::remove_file(&file).expect("delete");
    assert_eq!(wallet.take(&WORK, 0), Err(Refused::Missing));
}

#[test]
fn it_belongs_to_one_project() {
    let demo = demo();
    let wallet = filled(&demo, 20, MINUTE);
    let code = demo.folder.path().join(".cakrawala/id");
    let own = fs::read(&code).expect("a code");
    // Another project has come to the same place, with or without a code.
    fs::write(&code, "0123").expect("write");
    assert_eq!(wallet.take(&WORK, 1), Err(Refused::OtherProject));
    fs::remove_file(&code).expect("delete");
    assert_eq!(wallet.take(&WORK, 1), Err(Refused::OtherProject));
    fs::write(&code, own).expect("write");
    wallet.take(&WORK, 1).expect("as before");

    // A wallet for the new one starts empty, and the old one never comes back.
    fs::write(&code, "0123").expect("write");
    wallet.fill(&limits(20, MINUTE)).expect("filled");
    assert_eq!(state(&wallet).data_used, 0);
    assert_ne!(fs::read(&code).expect("a code"), b"0123");
}

/// Both use one code, so a yes to one must not break the other.
#[test]
fn a_wallet_and_an_approval_go_together() {
    let approve = |demo: &Demo| {
        let project = project::load(demo.folder.path()).expect("valid");
        common::say_yes(demo.home.path(), &project, true).expect("approve");
    };
    let is_approved = |demo: &Demo| {
        let project = project::load(demo.folder.path()).expect("valid");
        Approvals::new(demo.home.path()).is_approved(&project, true)
    };
    let demo = demo();
    let wallet = filled(&demo, 20, MINUTE);
    assert!(!is_approved(&demo).expect("readable"));
    approve(&demo);
    wallet.take(&WORK, 1).expect("still open");
    wallet.fill(&limits(30, MINUTE)).expect("changed");
    assert!(is_approved(&demo).expect("readable"));
    approve(&demo);
    wallet.take(&WORK, 1).expect("still open");
}

/// The newer wallet would be lost, because it knows only the old code.
#[test]
fn an_approval_keeps_the_code_of_a_newer_wallet() {
    let demo = demo();
    let id = demo.folder.path().join(".cakrawala/id");
    let project = project::load(demo.folder.path()).expect("valid");
    let approve = || common::say_yes(demo.home.path(), &project, true);
    filled(&demo, GB, MINUTE);
    let code = fs::read(&id).expect("a code");
    let set_version = |version: i64| {
        let db = rusqlite::Connection::open(file(&demo)).expect("open");
        let set = db.pragma_update(None, "user_version", version);
        set.expect("set");
    };

    set_version(NEWEST + 1);
    let Err(refused) = approve() else {
        panic!("it gave the project another code");
    };
    assert!(refused.to_string().contains("newer Cakrawala"), "{refused}");
    assert_eq!(fs::read(&id).expect("a code"), code);

    // An approval that knows the code is enough to go on.
    set_version(NEWEST);
    approve().expect("written");
    set_version(NEWEST + 1);
    approve().expect("written");
    assert_eq!(fs::read(&id).expect("a code"), code);
}

#[test]
fn long_texts_are_cut() {
    let demo = demo();
    let wallet = filled(&demo, 20, MINUTE);
    let long = "é".repeat(5000);
    let work = Work {
        branch: &long,
        steps: &long,
        on_sample: true,
    };
    let run = wallet.take(&work, 1).expect("enough");
    wallet
        .finish(&run, Outcome::Failed, &long, None)
        .expect("known");
    let now = state(&wallet);
    let run = &now.runs[0];
    assert!(run.on_sample);
    for text in [&run.branch, &run.steps, &run.message] {
        assert_eq!(text.chars().count(), 200);
    }
}

#[test]
fn the_project_has_to_be_there() {
    let demo = demo();
    assert!(Wallet::new(demo.home.path(), Path::new("not there")).is_err());
}
