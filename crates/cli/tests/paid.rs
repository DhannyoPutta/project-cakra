//! Runs that are paid from a wallet.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

use cakrawala_engine::branch::Branch;
use cakrawala_engine::complexity::{Open, Work};
#[cfg(target_os = "linux")]
use cakrawala_engine::counter;
use cakrawala_engine::duck::Duck;
use cakrawala_engine::flow::{End, Event, Plan};
use cakrawala_engine::ledger::{Computer, Ledger, Outcome};
use cakrawala_engine::limits::{self, SetBy};
use cakrawala_engine::minder;
use cakrawala_engine::paid::{ByTime, Paid, Payer, Refusal};
use cakrawala_engine::preflight::{self, Unknown};
use cakrawala_engine::project::{self, Project};
use cakrawala_engine::recipe::Data;
use cakrawala_engine::run::{Context, Engine, Failure, Job, Step};
use cakrawala_engine::store::Store;
use cakrawala_engine::wallet::{Ended, Limits, Refused, State, Wallet, Work as Paying};

mod common;

use common::{
    Demo, ENDLESS, FREE, KEEP_GOING, PROGRAM, approved, assert_no_process, checked, duck, endless,
    guard, script, serve,
};

/// More than any run needs. An endless query weighs a lot.
const PLENTY: u64 = i64::MAX as u64;
const HOUR: Duration = Duration::from_secs(3600);

/// For 1 GB. So slow that no ordinary query does more than its price, however busy the computer
/// is.
const SLOW: Duration = Duration::from_secs(100);

/// What has to be left besides the price of queries then: 40 ms to end one that does more, and
/// 40 ms so that a little more ends none.
const ROOM: u64 = 2 * 400_000;

/// Generous, because the computer can be busy.
const SOON: Duration = Duration::from_secs(20);

fn filled(demo: &Demo, data: u64, time: Duration) -> Wallet {
    let wallet = Wallet::new(demo.home.path(), demo.folder.path()).expect("a project");
    fill(&wallet, data, time);
    wallet
}

fn fill(wallet: &Wallet, data: u64, time: Duration) {
    let ends = SystemTime::now() + 24 * HOUR;
    let limits = Limits { data, time, ends };
    wallet.fill(&limits).expect("filled");
}

fn state(wallet: &Wallet) -> State {
    wallet.state().expect("a wallet")
}

/// What is run, and how.
struct Asked<'a> {
    payer: Payer<'a>,
    home: PathBuf,
    project: Project,
    store: Store,
    targets: Vec<String>,
    limits: limits::Limits,
    engine: Box<dyn Engine + 'a>,
}

impl<'a> Asked<'a> {
    fn new(demo: &Demo, wallet: &'a Wallet) -> Self {
        Self::or_refused(demo, wallet).expect("open")
    }

    fn or_refused(demo: &Demo, wallet: &'a Wallet) -> Result<Self, Refusal> {
        let payer = Payer::new(wallet, "")?;
        let project = project::load(demo.folder.path()).expect("a valid project");
        Ok(Self {
            payer,
            home: demo.home.path().to_owned(),
            project,
            store: Store::new(demo.folder.path()),
            targets: Vec::new(),
            limits: limits::Limits::default(),
            engine: Box::new(duck()),
        })
    }

    fn in_branch(demo: &Demo, branch: &Branch, wallet: &'a Wallet) -> Self {
        Self {
            payer: Payer::new(wallet, "faster").expect("open"),
            home: demo.home.path().to_owned(),
            project: branch.load().expect("a valid branch"),
            store: branch.store(),
            targets: Vec::new(),
            limits: limits::Limits::default(),
            engine: Box::new(duck()),
        }
    }

    fn run(self) -> Result<Paid, Refusal> {
        self.run_with(&KEEP_GOING, |_| {})
    }

    fn run_with(self, stop: &AtomicBool, tell: impl FnMut(Event<'_>)) -> Result<Paid, Refusal> {
        // As in the real program. It ends what a killed one leaves behind.
        minder::use_program(PROGRAM.into());
        let (project, store) = (&self.project, &self.store);
        let _in_use = store.in_use().expect("lock").expect("free");
        let data = Data::look(project, store, &duck(), &approved(), &KEEP_GOING);
        let mut ledger = Ledger::open(store).expect("ledger");
        let context = Context {
            project: &checked(&self.home, project, &guard()),
            data: &data,
            store,
            engine: &*self.engine,
            stop,
            limits: self.limits,
            guard: &guard(),
        };
        let plan = Plan::new(project, &data, &self.targets);
        self.payer
            .run(&context, &approved(), &plan, &mut ledger, tell)
    }
}

fn pay(demo: &Demo, wallet: &Wallet) -> Result<Paid, Refusal> {
    Asked::or_refused(demo, wallet)?.run()
}

fn paid(demo: &Demo, wallet: &Wallet) -> Paid {
    pay(demo, wallet).expect("enough")
}

/// What preflight says about these steps, in bytes.
fn shown(demo: &Demo, steps: &[&str]) -> u64 {
    let project = project::load(demo.folder.path()).expect("a valid project");
    let yes = approved();
    let found = preflight::look(&project, Some(&yes), true, None, &duck(), &KEEP_GOING);
    let load = found.load_of(&|step| steps.contains(&step));
    assert_eq!(load.known.len(), steps.len(), "{:?}", found.steps);
    load.amount().weight().ceil() as u64
}

fn ends(paid: &Paid) -> BTreeMap<&str, &End> {
    let ends = paid.report.ends.iter();
    ends.map(|(step, end)| (&step[..], end)).collect()
}

/// The steps that ran. All of them have to end well.
fn done(paid: &Paid) -> Vec<&str> {
    let mut done = Vec::new();
    for (step, end) in ends(paid) {
        match end {
            End::Done(_) => done.push(step),
            End::Unchanged | End::Kept(_) | End::LeftOut(_) => {}
            end => panic!("{step}: {end:?}"),
        }
    }
    done
}

fn is_stopped(paid: &Paid, step: &str) -> bool {
    *ends(paid)[step] == End::Stopped
}

/// How many entries there are in a folder of ours, which may not be there.
fn count(demo: &Demo, folder: &str) -> usize {
    let folder = demo.folder.path().join(".cakrawala").join(folder);
    fs::read_dir(folder).map_or(0, Iterator::count)
}

fn table(rows: usize) -> String {
    let rows: String = (0..rows).map(|row| format!("{row}\n")).collect();
    format!("a\n{rows}")
}

/// `sorted` is heavier than `counted`.
fn two_steps() -> Demo {
    Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n\
         [nodes.counted]\ncode = \"counted.sql\"\ninputs = [\"t\"]\n\
         [nodes.sorted]\ncode = \"sorted.sql\"\ninputs = [\"t\"]\n",
        &[
            ("t.csv", &table(1000)),
            ("counted.sql", "SELECT count(*) AS n FROM t"),
            ("sorted.sql", "SELECT a FROM t ORDER BY a DESC"),
        ],
    )
}

#[test]
fn a_run_that_costs_too_much_is_refused_before_anything_starts() {
    let demo = two_steps();
    demo.set_speed(SLOW);
    let needs = shown(&demo, &["counted", "sorted"]);
    let wallet = nearly_empty(&demo, needs - 1);
    let mut events = 0;
    let refused = Asked::new(&demo, &wallet).run_with(&KEEP_GOING, |_| events += 1);
    let Err(Refusal::TooMuch {
        needs: asked,
        left,
        heaviest: Some(heaviest),
        dearest: Some(dearest),
    }) = refused
    else {
        panic!("{refused:?}");
    };
    assert_eq!((asked, left), (needs + ROOM, needs - 1));
    assert_eq!(heaviest.step, "sorted");
    assert_eq!(heaviest.weight, shown(&demo, &["sorted"]));
    assert_eq!(heaviest.growth.expect("known").to_string(), "O(n log n)");
    // Nothing in a query is free of the grade.
    assert_eq!(
        (dearest.step, dearest.price),
        (heaviest.step, heaviest.weight)
    );
    assert_eq!((events, count(&demo, "results")), (0, 0));
    let now = state(&wallet);
    assert_eq!((left_in(&now), now.time_used), (needs - 1, Duration::ZERO));
    assert_eq!(now.runs[0].ended, Some(Ended::Refused));

    // Exactly enough is enough.
    fill(&wallet, now.limits.data + 1 + ROOM, HOUR);
    let paid = paid(&demo, &wallet);
    assert_eq!(done(&paid), ["counted", "sorted"]);
    assert_eq!(paid.price.data, needs);
    let now = state(&wallet);
    assert_eq!(left_in(&now), ROOM);
    assert_eq!(now.runs[0].steps, "counted, sorted");
    assert_eq!(now.runs[0].ended, Some(Ended::Run(Outcome::Done)));
}

#[test]
fn only_what_is_not_up_to_date_costs_data() {
    let demo = two_steps();
    demo.set_speed(SLOW);
    let wallet = filled(&demo, PLENTY, HOUR);
    paid(&demo, &wallet);
    let before = state(&wallet).data_used;

    let nothing = paid(&demo, &wallet);
    assert_eq!((nothing.price.data, done(&nothing)), (0, vec![]));
    assert_eq!(state(&wallet).data_used, before);

    demo.write("counted.sql", "SELECT count(*) + 1 AS n FROM t");
    let one = paid(&demo, &wallet);
    assert_eq!(done(&one), ["counted"]);
    let price = shown(&demo, &["counted"]);
    assert_eq!(one.price.data, price);
    assert_eq!(state(&wallet).data_used, before + price);

    // A step that nobody asked for costs nothing either.
    demo.write("counted.sql", "SELECT count(*) + 2 AS n FROM t");
    demo.write("sorted.sql", "SELECT a FROM t ORDER BY a");
    let mut asked = Asked::new(&demo, &wallet);
    asked.targets = vec!["counted".to_owned()];
    let one = asked.run().expect("enough");
    assert_eq!(one.price.data, shown(&demo, &["counted"]));
}

#[test]
fn of_a_choice_that_is_open_the_heavier_answer_counts() {
    for (first, runs) in [("1", "heavy"), ("50", "light")] {
        let demo = Demo::new(
            "[nodes.t]\ndata = \"t.csv\"\n\
             [nodes.ask]\ncode = \"ask.sql\"\ninputs = [\"t\"]\ngives = \"choice\"\n\
             [nodes.heavy]\ncode = \"heavy.sql\"\ninputs = [\"t\"]\nafter = [\"ask.yes\"]\n\
             [nodes.light]\ncode = \"light.sql\"\ninputs = [\"t\"]\nafter = [\"ask.no\"]\n",
            &[
                ("t.csv", &format!("a\n{first}\n{}", "90\n".repeat(1000))),
                ("ask.sql", "SELECT min(a) < 10 AS yes FROM t"),
                ("heavy.sql", "SELECT a FROM t ORDER BY a"),
                ("light.sql", "SELECT count(*) AS n FROM t"),
            ],
        );
        demo.set_speed(SLOW);
        let price = shown(&demo, &["ask", "heavy"]);
        let wallet = nearly_empty(&demo, price + ROOM);
        let paid = paid(&demo, &wallet);
        assert_eq!(done(&paid), ["ask", runs]);
        // Also if it turns out to be the lighter one: nothing comes back.
        assert_eq!((paid.price.data, left_in(&state(&wallet))), (price, ROOM));
    }
}

#[test]
fn it_says_which_steps_only_the_time_holds() {
    let step = script("echo ok\n", "'ok'\n");
    let demo = Demo::new(
        &format!(
            "[nodes.program]\nrun = [{}]\ngives = \"txt\"\n\
             [nodes.rounds]\ncode = \"rounds.sql\"\n[nodes.plain]\ncode = \"plain.sql\"\n",
            step.run
        ),
        &[
            step.file,
            (
                "rounds.sql",
                "WITH RECURSIVE c(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM c WHERE n < 5) \
                 SELECT count(*) AS n FROM c",
            ),
            ("plain.sql", "SELECT 1 AS a"),
        ],
    );
    let wallet = filled(&demo, PLENTY, HOUR);
    let paid = paid(&demo, &wallet);
    let by_time: BTreeMap<_, _> = paid.price.by_time.iter().cloned().collect();
    let expected = [
        ("program".to_owned(), ByTime::Unknown(Unknown::Program)),
        ("rounds".to_owned(), ByTime::AtLeast(Open::Rounds)),
    ];
    assert_eq!(by_time, expected.into_iter().collect());
    assert_eq!(paid.price.data, shown(&demo, &["rounds", "plain"]));
}

/// `early` ends, and then an endless query and an endless program run at once.
fn endless_steps() -> Demo {
    let step = endless();
    Demo::new(
        &format!(
            "[nodes.early]\ncode = \"early.sql\"\n\
             [nodes.query]\ncode = \"query.sql\"\nafter = [\"early\"]\n\
             [nodes.program]\n{FREE}run = [{}]\ngives = \"txt\"\nafter = [\"early\"]\n\
             [nodes.next]\ncode = \"next.sql\"\ninputs = [\"query\"]\n",
            step.run
        ),
        &[
            step.file,
            ("early.sql", "SELECT 1 AS a"),
            ("query.sql", ENDLESS),
            ("next.sql", "FROM query"),
        ],
    )
}

/// Nothing of a step that did not finish is there any more.
fn assert_only_early(demo: &Demo) {
    assert_no_process(demo.folder.path());
    assert_eq!((count(demo, "results"), count(demo, "drafts")), (1, 0));
}

#[test]
fn everything_ends_when_the_time_is_used_up() {
    let demo = endless_steps();
    let wallet = filled(&demo, PLENTY, HOUR);
    let beats = demo.folder.path().join("beats");
    let mut last = None;
    let paid = Asked::new(&demo, &wallet).run_with(&KEEP_GOING, |_| {
        // Starting everything can take long, so only then is there an end to it.
        if last.is_none() && beats.exists() {
            let time = state(&wallet).time_used + Duration::from_secs(4);
            fill(&wallet, PLENTY, time);
            last = Some((time, Instant::now()));
        }
    });
    let paid = paid.expect("enough");
    let (time, since) = last.expect("it ran");
    // Two steps use it twice as fast. The wallet can be a moment behind when we look at it, so
    // this can be a little less than 2 seconds.
    let took = since.elapsed();
    let least = Duration::from_millis(1500);
    assert!((least..SOON).contains(&took), "{took:?}");
    assert_eq!(paid.ended_by, Some(Refused::NoTime));
    assert!(matches!(ends(&paid)["early"], End::Done(_)));
    for step in ["query", "program", "next"] {
        assert!(is_stopped(&paid, step), "{:?}", paid.report.ends);
    }
    assert_only_early(&demo);
    let now = state(&wallet);
    assert_eq!(now.time_used, time);
    assert_eq!(now.runs[0].ended, Some(Ended::Run(Outcome::Stopped)));
    assert_eq!(now.runs[0].message, "the time in the wallet was used up");

    let again = pay(&demo, &wallet).expect_err("no time");
    assert_eq!(again, Refusal::Wallet(Refused::NoTime));
}

#[test]
fn two_steps_at_once_use_twice_the_time() {
    let step = script("sleep 3\necho ok\n", "Start-Sleep 3\n'ok'\n");
    let demo = Demo::new(
        &format!(
            "[nodes.a]\nrun = [{0}]\ngives = \"txt\"\n[nodes.b]\nrun = [{0}, \"b\"]\ngives = \"txt\"\n",
            step.run
        ),
        &[step.file],
    );
    let wallet = filled(&demo, PLENTY, HOUR);
    let start = Instant::now();
    let (mut running, mut at_once) = (0, 0);
    let paid = Asked::new(&demo, &wallet).run_with(&KEEP_GOING, |event| {
        match event {
            Event::Started(_) => running += 1,
            Event::Ended(..) => running -= 1,
            Event::Moved(..) | Event::Tick => {}
        }
        at_once = at_once.max(running);
    });
    let paid = paid.expect("enough");
    let elapsed = start.elapsed();
    assert_eq!(at_once, 2);
    let took = |step| match ends(&paid)[step] {
        End::Done(took) => *took,
        end => panic!("{step}: {end:?}"),
    };
    let steps = took("a") + took("b");
    let used = state(&wallet).time_used;
    // Looking at everything before counts once, and up to a second for each step
    // is lost at the end.
    let most = steps + (elapsed - took("a").max(took("b"))) + Duration::from_secs(3);
    assert!(
        (steps..most).contains(&used),
        "{used:?} for {steps:?} in {elapsed:?}"
    );
}

#[test]
fn closing_the_wallet_ends_the_run() {
    for is_replaced in [false, true] {
        let demo = endless_steps();
        let wallet = filled(&demo, PLENTY, HOUR);
        let beats = demo.folder.path().join("beats");
        let mut closed = None;
        let paid = Asked::new(&demo, &wallet).run_with(&KEEP_GOING, |_| {
            if closed.is_none() && beats.exists() {
                wallet.close().expect("closed");
                if is_replaced {
                    fill(&wallet, PLENTY, HOUR);
                }
                closed = Some(Instant::now());
            }
        });
        assert!(closed.expect("it ran").elapsed() < SOON);
        let paid = paid.expect("enough");
        assert_eq!(paid.ended_by, Some(Refused::Closed));
        assert!(is_stopped(&paid, "query") && is_stopped(&paid, "program"));
        assert_only_early(&demo);
        let now = state(&wallet);
        match is_replaced {
            // It is not the business of the new one.
            true => assert_eq!((now.data_used, now.time_used), (0, Duration::ZERO)),
            false => assert_eq!(now.runs[0].message, "the wallet was closed"),
        }
    }
}

#[test]
fn the_user_and_the_limits_still_end_a_step() {
    let demo = endless_steps();
    let wallet = filled(&demo, PLENTY, HOUR);
    let stop = AtomicBool::new(false);
    let paid = Asked::new(&demo, &wallet).run_with(&stop, |event| {
        if matches!(event, Event::Started("query")) {
            stop.store(true, Ordering::Relaxed);
        }
    });
    let paid = paid.expect("enough");
    assert!(is_stopped(&paid, "query"));
    assert_eq!(paid.ended_by, None);
    let run = &state(&wallet).runs[0];
    assert_eq!(run.ended, Some(Ended::Run(Outcome::Stopped)));
    assert_eq!(run.message, "");

    let mut asked = Asked::new(&demo, &wallet);
    let second = Some(Duration::from_secs(1));
    asked.limits = limits::Limits::new(SetBy::User, second, None, None);
    let paid = asked.run().expect("enough");
    let End::Over(_, went) = ends(&paid)["query"] else {
        panic!("{:?}", paid.report.ends);
    };
    let message = &went.problem.message;
    assert!(message.contains("your limit of 1 s"), "{message}");
    assert_eq!(paid.ended_by, None);
    let run = &state(&wallet).runs[0];
    assert_eq!(run.ended, Some(Ended::Run(Outcome::Failed)));
    assert_eq!(run.message, "failed: program, query");
    assert_only_early(&demo);
}

/// The user stops the run while it is weighed.
struct Interrupted<'a> {
    duck: Duck,
    stop: &'a AtomicBool,
}

impl Engine for Interrupted<'_> {
    fn run(&self, _: &Job, _: &AtomicBool) -> Result<(), Failure> {
        unreachable!("nothing may start")
    }

    fn remote_version(&self, _: &str, _: &AtomicBool) -> Result<Option<String>, Failure> {
        unreachable!("this project has only local files")
    }

    fn weigh(&self, steps: &[Step], stop: &AtomicBool) -> Vec<Result<Work, Failure>> {
        self.stop.store(true, Ordering::Relaxed);
        self.duck.weigh(steps, stop)
    }
}

#[test]
fn a_run_that_the_user_stops_while_it_is_weighed_costs_nothing() {
    let demo = two_steps();
    let wallet = filled(&demo, PLENTY, HOUR);
    let stop = AtomicBool::new(false);
    let mut asked = Asked::new(&demo, &wallet);
    asked.engine = Box::new(Interrupted {
        duck: duck(),
        stop: &stop,
    });
    let mut events = 0;
    let refused = asked.run_with(&stop, |_| events += 1);
    assert_eq!(refused.expect_err("stopped"), Refusal::Stopped);
    assert_eq!((events, count(&demo, "results")), (0, 0));
    let now = state(&wallet);
    assert_eq!((now.data_used, now.time_used), (0, Duration::ZERO));
    assert!(now.runs.is_empty());
}

/// Counts how often it is asked what a run weighs.
struct Counted<'a> {
    duck: Duck,
    looks: &'a AtomicUsize,
}

impl Engine for Counted<'_> {
    fn run(&self, _: &Job, _: &AtomicBool) -> Result<(), Failure> {
        unreachable!("nothing may start")
    }

    fn remote_version(&self, _: &str, _: &AtomicBool) -> Result<Option<String>, Failure> {
        unreachable!("this project has only local files")
    }

    fn weigh(&self, steps: &[Step], stop: &AtomicBool) -> Vec<Result<Work, Failure>> {
        self.looks.fetch_add(1, Ordering::Relaxed);
        self.duck.weigh(steps, stop)
    }
}

/// Otherwise an agent could let it look at large data again and again, for nothing.
#[test]
fn a_wallet_that_gives_nothing_refuses_before_anyone_looks_at_the_data() {
    let demo = two_steps();
    let missing = Wallet::new(demo.home.path(), demo.folder.path()).expect("a project");
    let looks = AtomicUsize::new(0);
    let refused = |wallet: &Wallet| {
        let refused = Asked::or_refused(&demo, wallet).and_then(|mut asked| {
            asked.engine = Box::new(Counted {
                duck: duck(),
                looks: &looks,
            });
            asked.run()
        });
        let refused = refused.expect_err("nothing to give");
        assert_eq!(looks.load(Ordering::Relaxed), 0, "{refused:?}");
        refused
    };
    assert_eq!(refused(&missing), Refusal::Wallet(Refused::Missing));
    let wallet = filled(&demo, PLENTY, Duration::ZERO);
    assert_eq!(refused(&wallet), Refusal::Wallet(Refused::NoTime));
    wallet.close().expect("closed");
    assert_eq!(refused(&wallet), Refusal::Wallet(Refused::Closed));
}

#[test]
fn the_time_before_the_first_step_counts_once() {
    let demo = two_steps();
    let wallet = filled(&demo, PLENTY, HOUR);
    paid(&demo, &wallet);
    let before = state(&wallet).time_used;
    let start = Instant::now();
    let asked = Asked::new(&demo, &wallet);
    let wait = Duration::from_millis(700);
    std::thread::sleep(wait);
    assert!(done(&asked.run().expect("enough")).is_empty());
    let used = state(&wallet).time_used - before;
    let elapsed = start.elapsed();
    assert!((wait..elapsed).contains(&used), "{used:?} of {elapsed:?}");

    // If that was all there is, nothing starts.
    demo.write("counted.sql", "SELECT 5 AS n FROM t");
    fill(&wallet, PLENTY, state(&wallet).time_used + wait);
    let asked = Asked::new(&demo, &wallet);
    std::thread::sleep(wait);
    let mut started = 0;
    let paid = asked.run_with(&KEEP_GOING, |event| {
        started += usize::from(matches!(event, Event::Started(_)));
    });
    let paid = paid.expect("enough data");
    assert_eq!((started, paid.ended_by), (0, Some(Refused::NoTime)));
}

/// `sorted` also reads the small result of `first`, which is not there at first.
fn behind_a_program() -> Demo {
    let first = script("echo n\necho 1\n", "'n'\n'1'\n");
    let rows: String = (0..200_000)
        .map(|row| format!("{row},some text that takes room {row}\n"))
        .collect();
    Demo::new(
        &format!(
            "[nodes.t]\ndata = \"t.csv\"\n[nodes.first]\nrun = [{}]\ngives = \"csv\"\n\
             [nodes.sorted]\ncode = \"sorted.sql\"\ninputs = [\"t\", \"first\"]\n",
            first.run
        ),
        &[
            first.file,
            ("t.csv", &format!("a,b\n{rows}")),
            (
                "sorted.sql",
                "SELECT t.* FROM t WHERE (SELECT max(n) FROM first) = 1 ORDER BY b",
            ),
        ],
    )
}

/// Otherwise one small program in front would make any query free.
#[test]
fn a_query_that_waited_for_its_input_pays_before_it_starts() {
    let demo = behind_a_program();
    // Enough for `first`, however slowly it starts.
    needs_for_1_gb(&demo, Duration::from_secs(100));
    let wallet = filled(&demo, 20_000_000, HOUR);
    let paid = paid(&demo, &wallet);
    assert_eq!(paid.price.data, 0);
    assert!(matches!(ends(&paid)["first"], End::Done(_)));
    assert!(is_stopped(&paid, "sorted"), "{:?}", paid.report.ends);
    let Some(Refused::NoData { needs, left }) = paid.ended_by else {
        panic!("{:?}", paid.ended_by);
    };
    assert!((1..20_000_000).contains(&left), "{left}");
    assert_eq!(paid.ended_at.as_deref(), Some("sorted"));
    assert_eq!((count(&demo, "results"), count(&demo, "drafts")), (1, 0));
    let run = &state(&wallet).runs[0];
    assert_eq!(run.ended, Some(Ended::Run(Outcome::Stopped)));
    let message = "too little data was left in the wallet for `sorted`: it needs ";
    assert!(run.message.starts_with(message), "{}", run.message);

    // It is what a run would cost that finds the input there.
    fill(&wallet, state(&wallet).data_used + 1000, HOUR);
    let refused = pay(&demo, &wallet).expect_err("too much");
    let Refusal::TooMuch { needs: again, .. } = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(needs + ROOM, again);
}

/// The input is there when a run of `first` alone comes before, and then all of it
/// is known. Both ways cost nearly the same.
#[test]
fn what_is_weighed_late_costs_what_it_would_have_before() {
    let first = script("echo n\necho 1\n", "'n'\n'1'\n");
    let rest = "[nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\", \"first\"]\n";
    let chain = |last: &str| format!("{rest}{last}");
    for (what, gives, more, x, done_now) in [
        (
            // It runs inside both of the others, and is paid once.
            "merged",
            "gives = \"csv\"\n",
            chain(
                "[nodes.y]\ncode = \"y.sql\"\ninputs = [\"x\"]\n\
                 [nodes.z]\ncode = \"z.sql\"\ninputs = [\"x\"]\n",
            ),
            "SELECT t.* FROM t, first WHERE b <> 'n'",
            vec!["first", "y", "z"],
        ),
        (
            "choice",
            "gives = \"csv\"\n",
            chain(
                "gives = \"choice\"\n\
                 [nodes.y]\ncode = \"yes.sql\"\ninputs = [\"t\"]\nafter = [\"x.yes\"]\n\
                 [nodes.z]\ncode = \"no.sql\"\ninputs = [\"t\"]\nafter = [\"x.no\"]\n",
            ),
            "SELECT count(*) > 5 AS yes FROM t, first",
            vec!["first", "x", "y"],
        ),
        (
            "for_each",
            "gives = \"csv\"\ninputs = [\"many\"]\nfor_each = \"many\"\n",
            chain(""),
            "SELECT t.*, file FROM t, first ORDER BY b",
            vec!["first", "x"],
        ),
    ] {
        let new = || {
            Demo::new(
                &format!(
                    "[nodes.t]\ndata = \"t.csv\"\n[nodes.many]\ndata = \"many\"\n\
                     [nodes.first]\nrun = [{}]\n{gives}{more}",
                    first.run
                ),
                &[
                    first.file,
                    ("many/a", "a"),
                    ("many/b", "b"),
                    ("t.csv", &format!("b\n{}", "some text\n".repeat(1000))),
                    ("x.sql", x),
                    ("y.sql", "SELECT b FROM x ORDER BY b"),
                    ("z.sql", "SELECT count(*) AS n FROM x"),
                    ("yes.sql", "SELECT b FROM t ORDER BY b"),
                    ("no.sql", "SELECT 1 AS a FROM t"),
                ],
            )
        };
        let demo = new();
        let wallet = filled(&demo, PLENTY, HOUR);
        let at_once = paid(&demo, &wallet);
        assert_eq!(done(&at_once), done_now, "{what}");
        assert_eq!(at_once.later.by_time, [], "{what}");
        assert!(at_once.later.data > 0, "{what}");
        let used = state(&wallet).data_used;

        let demo = new();
        let wallet = filled(&demo, PLENTY, HOUR);
        let mut asked = Asked::new(&demo, &wallet);
        asked.targets = vec!["first".to_owned()];
        asked.run().expect("enough");
        let then = paid(&demo, &wallet);
        assert_eq!(then.later.data, 0, "{what}");
        let all = at_once.price.data + at_once.later.data;
        // Alone, a query pays for the worse of its size and its values. Together, some
        // are about size and others about values, which can be a little less.
        let most = then.price.data + then.price.data / 100;
        assert!(
            (then.price.data..=most).contains(&all),
            "{what}: {all}, {most}"
        );
        // The rest is the work of the program.
        assert!(used >= all, "{what}");
    }
}

/// Notes how many queries came together.
struct Together<'a> {
    duck: Duck,
    most: &'a AtomicUsize,
}

impl Engine for Together<'_> {
    fn run(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure> {
        self.duck.run(job, stop)
    }

    fn run_together(
        &self,
        jobs: &[Job],
        stop: &AtomicBool,
        done: &mut dyn FnMut(usize, Result<(), Failure>),
    ) {
        self.most.fetch_max(jobs.len(), Ordering::Relaxed);
        self.duck.run_together(jobs, stop, done);
    }

    fn remote_version(&self, address: &str, stop: &AtomicBool) -> Result<Option<String>, Failure> {
        self.duck.remote_version(address, stop)
    }

    fn weigh(&self, steps: &[Step], stop: &AtomicBool) -> Vec<Result<Work, Failure>> {
        self.duck.weigh(steps, stop)
    }
}

/// They share one DuckDB, because they read the same file on the web.
#[test]
fn queries_that_run_together_pay_too() {
    let (address, _) = serve(|_| "ETag: \"1\"\r\n".to_owned());
    let first = script(
        "echo n\nseq 1 300000\n",
        // Every line has to end in the same way, or DuckDB does not take it for a table.
        "[Console]::Write(\"n`n\" + [string]::Join(\"`n\", [Linq.Enumerable]::Range(1, 300000)) + \"`n\")\n",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.t]\ndata = \"{address}\"\n[nodes.first]\nrun = [{}]\ngives = \"csv\"\n\
             [nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\", \"first\"]\n\
             [nodes.y]\ncode = \"y.sql\"\ninputs = [\"t\", \"first\"]\n",
            first.run
        ),
        &[
            first.file,
            ("x.sql", "SELECT a, n FROM t, first ORDER BY n"),
            ("y.sql", "SELECT max(a) AS a, max(n) AS n FROM t, first"),
        ],
    );
    let most = AtomicUsize::new(0);
    let run = |wallet: &Wallet| {
        let mut asked = Asked::new(&demo, wallet);
        asked.engine = Box::new(Together {
            duck: duck(),
            most: &most,
        });
        asked.run().expect("enough")
    };
    // Enough for `first`: starting PowerShell alone takes a fifth of it. But `x` alone needs six
    // times as much.
    needs_for_1_gb(&demo, Duration::from_secs(100));
    let wallet = filled(&demo, 20_000_000, HOUR);
    let refused = run(&wallet);
    assert!(is_stopped(&refused, "x") && is_stopped(&refused, "y"));
    assert!(matches!(refused.ended_by, Some(Refused::NoData { .. })));
    assert_eq!((most.load(Ordering::Relaxed), refused.later.data), (0, 0));

    // As if `first` had never run.
    fs::remove_dir_all(demo.folder.path().join(".cakrawala")).expect("delete");
    fill(&wallet, PLENTY, HOUR);
    let paid = run(&wallet);
    assert_eq!(done(&paid), ["first", "x", "y"]);
    assert_eq!(most.load(Ordering::Relaxed), 2);
    assert!(paid.later.data > 0 && paid.later.by_time.is_empty());
}

/// What it made last time is there, but says nothing about this time.
#[test]
fn a_query_pays_for_what_a_program_makes_again() {
    let first = script("cat rows.txt\n", "Get-Content rows.txt\n");
    let demo = Demo::new(
        &format!(
            "[nodes.first]\n{FREE}run = [{}]\ngives = \"csv\"\nreuse = false\n\
             [nodes.sorted]\ncode = \"sorted.sql\"\ninputs = [\"first\"]\n",
            first.run
        ),
        &[
            first.file,
            ("rows.txt", &table(10)),
            ("sorted.sql", "SELECT a FROM first ORDER BY a"),
        ],
    );
    let wallet = filled(&demo, PLENTY, HOUR);
    let small = paid(&demo, &wallet);
    assert!(small.later.data > 0);
    // The query is changed, because it would be up to date otherwise.
    demo.write("sorted.sql", "SELECT a FROM first ORDER BY a DESC");
    let same = paid(&demo, &wallet);
    assert_eq!((same.price.data, same.later.data), (small.later.data, 0));

    demo.write("rows.txt", &table(100_000));
    demo.write("sorted.sql", "SELECT a + 1 AS a FROM first ORDER BY a");
    let large = paid(&demo, &wallet);
    assert_eq!(done(&large), ["first", "sorted"]);
    assert!(large.price.data < 2 * same.price.data, "{:?}", large.price);
    // Sorting 100,000 rows counts as 15 MB, and beginning is paid already.
    assert!(large.later.data > 15_000_000, "{:?}", large.later);
}

/// Cannot tell how heavy a query is that reads a result.
struct Blind(Duck);

impl Engine for Blind {
    fn run(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure> {
        self.0.run(job, stop)
    }

    fn remote_version(&self, _: &str, _: &AtomicBool) -> Result<Option<String>, Failure> {
        unreachable!("this project has only local files")
    }

    fn weigh(&self, steps: &[Step], _: &AtomicBool) -> Vec<Result<Work, Failure>> {
        let unknown = || Err(Failure::new("nobody can tell"));
        steps.iter().map(|_| unknown()).collect()
    }
}

#[test]
fn a_query_that_nobody_can_weigh_is_shown_as_such() {
    let demo = behind_a_program();
    let wallet = filled(&demo, PLENTY, HOUR);
    let mut asked = Asked::new(&demo, &wallet);
    asked.engine = Box::new(Blind(duck()));
    let paid = asked.run().expect("nothing is known");
    assert_eq!(done(&paid), ["first", "sorted"]);
    let why = |why| ("sorted".to_owned(), ByTime::Unknown(why));
    assert!(paid.price.by_time.contains(&why(Unknown::Input)));
    let broken = Unknown::Broken("nobody can tell".to_owned());
    assert_eq!(paid.later.by_time, [why(broken)]);
    assert_eq!(paid.later.data, 0);

    // A mistake in the SQL can show only now, and has its line as before a run.
    let demo = behind_a_program();
    demo.write("sorted.sql", "SELECT n,\n    missing\nFROM t, first");
    let paid = self::paid(&demo, &filled(&demo, PLENTY, HOUR));
    let [(_, ByTime::Unknown(Unknown::Broken(message)))] = &paid.later.by_time[..] else {
        panic!("{:?}", paid.later);
    };
    assert!(message.starts_with("sorted.sql:2: "), "{message}");
}

/// It works for a second, and nobody knew that before.
#[test]
fn what_was_measured_counts_if_it_was_more() {
    let step = script(
        "python3 -c 'import time\nwhile time.process_time() < 1: pass'\necho ok\n",
        "$me = Get-Process -Id $PID; $end = $me.TotalProcessorTime.TotalSeconds + 1; \
         do { foreach ($i in 1..100000) { }; $me.Refresh() } while ($me.TotalProcessorTime.TotalSeconds -lt $end)\n'ok'\n",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.x]\nrun = [{}]\ngives = \"txt\"\nreuse = false\n",
            step.run
        ),
        &[step.file],
    );
    let wallet = filled(&demo, PLENTY, HOUR);
    // The ledger does not know the computer, and it is measured all the same.
    let paid = pay(&demo, &wallet).expect("nothing is known");
    assert_eq!((paid.price.data, done(&paid)), (0, vec!["x"]));
    let computer = Computer::this(demo.home.path()).expect("computer");
    let per_gb = computer.per_gb().expect("measured").as_secs_f64();
    let used = state(&wallet).data_used as f64;
    assert!(used >= 1e9 / per_gb, "{used} with {per_gb} s for 1 GB");

    // From now on it can be known before.
    fill(&wallet, state(&wallet).data_used, HOUR);
    let mut asked = Asked::new(&demo, &wallet);
    asked.payer = asked.payer.with_lessons();
    let refused = asked.run();
    let Err(Refusal::TooMuch {
        left: 0,
        heaviest: Some(heaviest),
        ..
    }) = refused
    else {
        panic!("{refused:?}");
    };
    assert_eq!((&heaviest.step[..], heaviest.growth), ("x", None));
}

/// As if this computer had been measured, so that no test depends on how fast it is.
fn needs_for_1_gb(demo: &Demo, time: Duration) {
    let speed = format!("2 {}\n", time.as_nanos());
    fs::write(demo.home.path().join("speed"), speed).expect("write");
    let computer = Computer::this(demo.home.path()).expect("computer");
    assert_eq!(computer.per_gb().expect("known"), time);
}

/// A run in which `step` has to be ended because no data is left. Otherwise, a limit ends
/// it after a while.
fn assert_uses_up_the_data(demo: &Demo, wallet: &Wallet, step: &str) -> Paid {
    let mut asked = Asked::new(demo, wallet);
    let minute = Some(Duration::from_secs(60));
    asked.limits = limits::Limits::new(SetBy::User, minute, None, None);
    let paid = asked.run().expect("nothing is known");
    assert_eq!(
        paid.ended_by,
        Some(Refused::DataUsedUp),
        "{:?}",
        ends(&paid)
    );
    assert_eq!(paid.ended_at.as_deref(), Some(step));
    assert!(is_stopped(&paid, step), "{:?}", paid.report.ends);
    assert_no_process(demo.folder.path());
    assert_eq!((count(demo, "results"), count(demo, "drafts")), (0, 0));
    assert_eq!(state(wallet).data_used, paid.used);
    let now = assert_held(wallet);
    let message = format!("the data in the wallet ran low while `{step}` ran");
    assert_eq!(now.runs[0].message, message);
    paid
}

/// Most of it was used, and never more than there was.
fn assert_held(wallet: &Wallet) -> State {
    let now = state(wallet);
    let (used, all) = (now.data_used, now.limits.data);
    assert!((all / 10 * 4..=all).contains(&used), "{used} of {all}");
    now
}

/// Only its time would hold it otherwise, and a fast computer does much in that.
#[test]
fn a_program_ends_when_it_did_more_than_is_left() {
    let step = script("while true; do :; done\n", "while ($true) { }\n");
    let demo = Demo::new(
        &format!("[nodes.x]\n{FREE}run = [{}]\ngives = \"txt\"\n", step.run),
        &[step.file],
    );
    needs_for_1_gb(&demo, Duration::from_secs(1));
    let wallet = filled(&demo, 1_000_000_000, HOUR);
    let paid = assert_uses_up_the_data(&demo, &wallet, "x");
    assert_eq!(paid.price.data, 0);
}

#[test]
fn a_query_with_an_open_weight_ends_when_it_did_more_than_is_left() {
    let rounds = "WITH RECURSIVE c(n) AS (SELECT 1 UNION ALL SELECT n FROM c) \
                  SELECT count(*) AS n FROM c";
    let demo = Demo::new("[nodes.x]\ncode = \"x.sql\"\n", &[("x.sql", rounds)]);
    needs_for_1_gb(&demo, Duration::from_secs(1));
    let wallet = filled(&demo, 1_000_000_000, HOUR);
    let paid = assert_uses_up_the_data(&demo, &wallet, "x");
    assert_eq!(
        paid.price.by_time,
        [("x".to_owned(), ByTime::AtLeast(Open::Rounds))]
    );
}

/// It works on all processors, so it does the most that is possible between two looks.
#[test]
fn a_query_on_all_processors_ends_before_the_data_does() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n[nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\"]\n",
        &[
            ("t.csv", &table(400_000)),
            (
                "x.sql",
                "SELECT count(*) AS n, sum(x % 7) AS s \
                 FROM (SELECT unnest(range(a * 0 + 50000)) AS x FROM t)",
            ),
        ],
    );
    needs_for_1_gb(&demo, Duration::from_secs(1));
    let wallet = filled(&demo, 2_000_000_000, HOUR);
    assert_uses_up_the_data(&demo, &wallet, "x");
}

/// An agent can write a query of which only a small part is in its weight.
#[test]
fn a_query_that_does_far_more_than_it_weighs_pays_for_that() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n[nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\"]\n",
        &[("t.csv", &table(600_000)), ("x.sql", &arithmetic())],
    );
    needs_for_1_gb(&demo, Duration::from_secs(1));
    let wallet = filled(&demo, 2_000_000_000, HOUR);
    let paid = assert_uses_up_the_data(&demo, &wallet, "x");
    // Nobody knew it before.
    assert_eq!(paid.price.by_time, []);
    assert!(paid.price.data < 200_000_000, "{:?}", paid.price);
}

/// An agent writes its code itself, so it could make heavy work look light.
#[test]
fn a_wallet_does_not_believe_what_python_code_looks_like() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n\
         [nodes.x]\ncode = \"x.py\"\ninputs = [\"t\"]\ngives = { x = \"value\" }\n",
        &[
            ("t.csv", &table(10)),
            ("x.py", "def run(t): return {'x': 1}\n"),
            ("pyproject.toml", include_str!("python/pyproject.toml")),
            ("uv.lock", include_str!("python/uv.lock")),
        ],
    );
    let project = project::load(demo.folder.path()).expect("a valid project");
    let yes = approved();
    let found = preflight::look(&project, Some(&yes), true, None, &duck(), &KEEP_GOING);
    assert_eq!(found.steps, [("x", Err(Unknown::Python))]);
    let guessed = found.with_guesses().steps.remove(0).1.expect("a guess");
    assert!(guessed.is_guess() && guessed.amount().weight() < 1e8);

    let wallet = filled(&demo, PLENTY, HOUR);
    let paid = paid(&demo, &wallet);
    assert_eq!(done(&paid), ["x"]);
    let unknown = ("x".to_owned(), ByTime::Unknown(Unknown::Python));
    assert_eq!(
        (paid.price.data, &paid.price.by_time[..]),
        (0, &[unknown][..])
    );
    assert!(paid.used > 0);

    // With nothing left it does not start, the same as what nobody can read.
    fill(&wallet, state(&wallet).data_used, HOUR);
    let refused = |code: &str| {
        demo.write("x.py", code);
        let refused = pay(&demo, &wallet).expect_err("nothing is left");
        assert!(
            matches!(&refused, Refusal::NoRoom { step, is_known: false, .. } if step == "x"),
            "{refused:?}"
        );
    };
    refused("def run(t): return {'x': 2}\n");
    refused("def run(t): return {'x': eval('3')}\n");
}

/// Otherwise each such run gets a little more than there is.
#[test]
fn what_nobody_can_weigh_does_not_start_when_nothing_is_left() {
    let program = script("echo ok\n", "'ok'\n");
    let demo = Demo::new(
        &format!(
            "[nodes.t]\ndata = \"t.csv\"\n\
             [nodes.counted]\ncode = \"counted.sql\"\ninputs = [\"t\"]\n\
             [nodes.rounds]\ncode = \"rounds.sql\"\n\
             [nodes.wrong]\ncode = \"wrong.sql\"\ninputs = [\"t\"]\n\
             [nodes.program]\n{FREE}run = [{}]\ngives = \"txt\"\n",
            program.run
        ),
        &[
            program.file,
            ("t.csv", &table(1000)),
            ("counted.sql", "SELECT count(*) AS n FROM t"),
            (
                "rounds.sql",
                "WITH RECURSIVE c(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM c WHERE n < 5) \
                 SELECT count(*) AS n FROM c",
            ),
            ("wrong.sql", "SELECT sum(missing) AS n FROM t"),
        ],
    );
    let wallet = filled(&demo, PLENTY, HOUR);
    let run = |step: &str| {
        let mut asked = Asked::new(&demo, &wallet);
        asked.targets = vec![step.to_owned()];
        let mut started = 0;
        let paid = asked.run_with(&KEEP_GOING, |event| {
            started += usize::from(matches!(event, Event::Started(_)));
        });
        (paid, started)
    };
    run("counted").0.expect("enough");
    let used = state(&wallet).data_used;
    fill(&wallet, used, HOUR);
    for step in ["rounds", "wrong", "program"] {
        let (refused, started) = run(step);
        // Of `rounds` something is known.
        let Err(Refusal::NoRoom { needs, left: 0, .. } | Refusal::TooMuch { needs, left: 0, .. }) =
            refused
        else {
            panic!("{step}: {refused:?}");
        };
        assert!(needs > 0 && started == 0, "{step}");
        assert_eq!(state(&wallet).data_used, used, "{step}");
    }

    // With some left, they start.
    fill(&wallet, used + 10_000_000_000, HOUR);
    assert_eq!(done(&run("rounds").0.expect("enough")), ["rounds"]);
    assert_eq!(done(&run("program").0.expect("enough")), ["program"]);
}

/// It works on all processors, and starts more of itself.
#[cfg(unix)]
#[test]
fn a_program_on_all_processors_ends_before_the_data_does() {
    let busy = "for i in $(seq 24); do (while :; do :; done) & done; wait\n";
    let step = script(busy, "");
    let demo = Demo::new(
        &format!("[nodes.x]\n{FREE}run = [{}]\ngives = \"txt\"\n", step.run),
        &[step.file],
    );
    // As fast as the computer that this was built on.
    needs_for_1_gb(&demo, Duration::from_millis(500));
    for data in [1_000_000_000, 3_000_000_000] {
        let wallet = filled(&demo, data, HOUR);
        assert_uses_up_the_data(&demo, &wallet, "x");
        wallet.close().expect("open");
    }
}

/// Arithmetic is not in the weights, so the price is only a small part of this. Few and long
/// numbers, because many expressions take long to plan on a busy computer.
fn arithmetic() -> String {
    let sum = |n: usize| {
        let rest: String = (0..5)
            .map(|more| format!(" % 1000000000000000000{:03} * 1000003", n + more))
            .collect();
        format!(", sum(a::HUGEINT * 1000003{rest} % 7919) AS s{n}")
    };
    let sums: String = (0..10).map(sum).collect();
    format!("SELECT count(*) AS n{sums} FROM t")
}

/// Nobody knew that it needs far more.
#[test]
fn a_query_that_was_weighed_wrong_does_not_pass_the_limit() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n[nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\"]\n",
        &[("t.csv", &table(200_000)), ("x.sql", &arithmetic())],
    );
    needs_for_1_gb(&demo, Duration::from_secs(1));
    let price = shown(&demo, &["x"]);
    let wallet = filled(&demo, 5_000_000_000, HOUR);
    let work = Paying {
        branch: "",
        steps: "other",
        on_sample: false,
    };
    // Just enough to start.
    wallet
        .take(&work, 5_000_000_000 - price - 80_000_000)
        .expect("enough");
    let paid = self::paid(&demo, &wallet);
    assert_eq!(paid.price.data, price);
    assert_eq!(paid.ended_by, Some(Refused::DataUsedUp));
    assert!(is_stopped(&paid, "x"), "{:?}", paid.report.ends);
    assert_held(&wallet);
}

/// Another run takes all that is left while a step runs that nobody could weigh.
#[test]
fn what_a_run_has_set_aside_is_not_there_for_others() {
    let step = script("while true; do :; done\n", "while ($true) { }\n");
    let demo = Demo::new(
        &format!("[nodes.x]\n{FREE}run = [{}]\ngives = \"txt\"\n", step.run),
        &[step.file],
    );
    needs_for_1_gb(&demo, Duration::from_secs(1));
    let wallet = filled(&demo, 4_000_000_000, HOUR);
    let mut took = 0;
    let paid = Asked::new(&demo, &wallet).run_with(&KEEP_GOING, |event| {
        if took == 0 && matches!(event, Event::Started(_)) {
            let work = Paying {
                branch: "",
                steps: "other",
                on_sample: false,
            };
            let refused = wallet.take(&work, 4_000_000_000).expect_err("too much");
            let Refused::NoData { left, .. } = refused else {
                panic!("{refused:?}");
            };
            wallet.take(&work, left).expect("exactly what is left");
            took = left;
        }
    });
    assert_eq!(paid.expect("enough").ended_by, Some(Refused::DataUsedUp));
    assert!(took > 1_000_000_000, "{took}");
    let now = state(&wallet);
    assert!(now.data_used <= now.limits.data, "{now:?}");
}

/// What is set aside comes back, so that a small unknown step costs little.
#[test]
fn what_a_run_did_not_need_comes_back() {
    let step = script("echo ok\n", "'ok'\n");
    let demo = Demo::new(
        &format!("[nodes.x]\n{FREE}run = [{}]\ngives = \"txt\"\n", step.run),
        &[step.file],
    );
    needs_for_1_gb(&demo, Duration::from_secs(20));
    let wallet = filled(&demo, 100_000_000_000, HOUR);
    let mut set_aside = 0;
    let paid = Asked::new(&demo, &wallet).run_with(&KEEP_GOING, |event| {
        if matches!(event, Event::Started(_)) {
            set_aside = state(&wallet).data_used;
        }
    });
    let paid = paid.expect("enough");
    assert!(set_aside >= 10_000_000, "{set_aside}");
    let used = state(&wallet).data_used;
    assert_eq!(used, paid.used);
    assert!(paid.used > 0 && used != set_aside, "{used} of {set_aside}");
}

/// Each of them alone would hardly count.
#[test]
fn many_small_queries_that_were_weighed_wrong_pay_together() {
    let steps: String = (0..30)
        .map(|step| format!("[nodes.x{step}]\ncode = \"x{step}.sql\"\ninputs = [\"t\"]\n"))
        .collect();
    let table = table(4_000);
    let codes: Vec<(String, String)> = (0..30)
        .map(|step| {
            (
                format!("x{step}.sql"),
                format!("{} WHERE a <> {step}", arithmetic()),
            )
        })
        .collect();
    let mut files = vec![("t.csv", &table[..])];
    files.extend(codes.iter().map(|(name, code)| (&name[..], &code[..])));
    let demo = Demo::new(&format!("[nodes.t]\ndata = \"t.csv\"\n{steps}"), &files);
    // So that they do far more than they weigh.
    needs_for_1_gb(&demo, Duration::from_millis(10));
    let wallet = filled(&demo, PLENTY, HOUR);
    let paid = paid(&demo, &wallet);
    assert_eq!(done(&paid).len(), 30, "{:?}", paid.ended_by);
    let more = paid.used - paid.price.data;
    assert!(more > 500_000_000, "{more} more than {:?}", paid.price);
}

/// Each system has its own way to say how long a DuckDB worked while it runs. Afterwards it
/// says that once more, in another way, and both have to be about the same.
#[cfg(unix)]
#[test]
fn what_a_query_did_is_what_the_system_says_afterwards() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n[nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\"]\n",
        &[("t.csv", &table(300_000)), ("x.sql", &arithmetic())],
    );
    let per_gb = Duration::from_millis(100);
    needs_for_1_gb(&demo, per_gb);
    let wallet = filled(&demo, PLENTY, HOUR);
    let asked = Asked::new(&demo, &wallet);
    let mut before = Duration::ZERO;
    let paid = asked.run_with(&KEEP_GOING, |event| {
        // Weighing it is over then.
        if matches!(event, Event::Started(_)) {
            before = children();
        }
    });
    let paid = paid.expect("enough");
    assert_eq!(done(&paid), ["x"]);
    let system = (children() - before).as_secs_f64();
    let counted = paid.used as f64 / 1e9 * per_gb.as_secs_f64();
    // Starting DuckDB is no work of the step.
    let part = counted / system;
    assert!((0.7..1.1).contains(&part), "{counted} s of {system} s");
}

/// DuckDB takes much longer to begin with each of these than it needs for them. That is in the
/// price.
#[test]
fn many_small_queries_keep_their_price() {
    let steps: String = (0..30)
        .map(|step| format!("[nodes.x{step}]\ncode = \"x{step}.sql\"\ninputs = [\"t\"]\n"))
        .collect();
    let table = table(1000);
    let codes: Vec<(String, String)> = (0..30)
        .map(|step| {
            let code = format!("SELECT a % 7 AS k, count(*) + {step} AS n FROM t GROUP BY k");
            (format!("x{step}.sql"), code)
        })
        .collect();
    let mut files = vec![("t.csv", &table[..])];
    files.extend(codes.iter().map(|(name, code)| (&name[..], &code[..])));
    let demo = Demo::new(&format!("[nodes.t]\ndata = \"t.csv\"\n{steps}"), &files);
    // About twice as slow as a computer is, because this one can be busy.
    needs_for_1_gb(&demo, Duration::from_secs(2));
    let wallet = filled(&demo, PLENTY, HOUR);
    let paid = paid(&demo, &wallet);
    assert_eq!(done(&paid).len(), 30);
    assert_eq!(paid.used, paid.price.data);
}

/// Each is over before anyone could look at it much.
#[test]
fn many_short_programs_end_when_they_did_more_than_is_left() {
    let step = script("cat\n", "$input\n");
    let files: Vec<String> = (0..300).map(|file| format!("in/{file}.txt")).collect();
    let mut all = vec![step.file];
    all.extend(files.iter().map(|file| (&file[..], "x")));
    let demo = Demo::new(
        &format!(
            "[nodes.t]\ndata = \"in\"\n[nodes.x]\n{FREE}run = [{}]\ninputs = [\"t\"]\n\
             for_each = \"t\"\ngives = \"txt\"\n",
            step.run
        ),
        &all,
    );
    // So 1 GB is 10 ms, and one program needs some of that.
    needs_for_1_gb(&demo, Duration::from_millis(10));
    let wallet = filled(&demo, 2_000_000_000, HOUR);
    let paid = Asked::new(&demo, &wallet).run().expect("nothing is known");
    assert_eq!(paid.ended_by, Some(Refused::DataUsedUp));
    assert!(is_stopped(&paid, "x"), "{:?}", paid.report.ends);
}

/// What was set aside comes back, and nothing else.
#[test]
fn a_query_that_does_no_more_than_its_price_pays_only_that() {
    let rows = table(300_000);
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n\
         [nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\"]\n",
        &[
            ("t.csv", &rows),
            ("x.sql", "SELECT * FROM t ORDER BY hash(a)"),
        ],
    );
    demo.set_speed(SLOW);
    let wallet = nearly_empty(&demo, shown(&demo, &["x"]) + ROOM);
    let paid = paid(&demo, &wallet);
    assert_eq!(done(&paid), ["x"]);
    assert_eq!(paid.used, paid.price.data);
    assert_eq!(left_in(&state(&wallet)), ROOM);
}

/// With exactly this much left.
fn nearly_empty(demo: &Demo, left: u64) -> Wallet {
    let wallet = filled(demo, 10_000_000_000, HOUR);
    drain(&wallet, left);
    wallet
}

fn left_in(state: &State) -> u64 {
    state.limits.data - state.data_used
}

/// Leaves exactly this much in the wallet.
fn drain(wallet: &Wallet, left: u64) {
    let now = state(wallet);
    let work = Paying {
        branch: "",
        steps: "other",
        on_sample: false,
    };
    let rest = now.limits.data - now.data_used - left;
    wallet.take(&work, rest).expect("enough");
}

/// Weights are rough, so a query can do a little more than its price. With too little left for
/// that it does not start, because one that is ended halfway has paid for nothing.
#[test]
fn an_ordinary_query_ends_well_or_does_not_start() {
    let all = [
        "SELECT k, avg(id) AS a, max(s) AS m FROM t GROUP BY k",
        "SELECT regexp_extract(s, '[0-9]+') AS r, count(*) AS n FROM t GROUP BY 1",
        "SELECT k, string_agg(s, ',') AS l FROM t GROUP BY k",
        "SELECT * FROM t ORDER BY id DESC",
        "SELECT * FROM t",
    ];
    let mut stopped = Vec::new();
    for rows in [1_000_u64, 20_000] {
        let lines = (0..rows).map(|n| {
            let (some, key) = (n * 7919 % 100_003, n % 977);
            format!("{n},Some Text {some} with words,{key}\n")
        });
        let table = format!("id,s,k\n{}", lines.collect::<String>());
        for sql in all {
            let demo = Demo::new(
                "[nodes.t]\ndata = \"t.csv\"\n[nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\"]\n",
                &[("t.csv", &table), ("x.sql", sql)],
            );
            // Twice as slow as a computer is, because this one can be busy.
            needs_for_1_gb(&demo, Duration::from_secs(2));
            let price = shown(&demo, &["x"]);
            let wallet = nearly_empty(&demo, price);
            let refused = pay(&demo, &wallet);
            let Err(Refusal::NoRoom {
                needs,
                left,
                step,
                is_known: true,
            }) = refused
            else {
                panic!("{sql} with {rows} rows: {refused:?}");
            };
            assert_eq!((left, &step[..]), (price, "x"));
            // 40 ms to end it, and 40 ms so that a little more does not end it.
            assert_eq!(needs, price + 40_000_000);
            let now = state(&wallet);
            assert_eq!(left_in(&now), price);

            fill(&wallet, now.limits.data + needs - left, HOUR);
            let paid = paid(&demo, &wallet);
            match is_stopped(&paid, "x") {
                true => stopped.push(format!("{sql} with {rows} rows, price {price}: {paid:?}")),
                false => assert_eq!(done(&paid), ["x"], "{sql} with {rows} rows"),
            }
        }
    }
    // On a very busy computer, one can take much longer than its price says.
    assert!(stopped.len() < 2, "{stopped:#?}");
}

/// A program cannot read our tables, so we write each one out for it. That can be more
/// work than the program itself.
#[test]
fn writing_out_a_table_is_in_the_price_of_a_program() {
    let step = script("wc -l < $1\n", "(Get-Item $args[0]).Length\n");
    let demo = Demo::new(
        &format!(
            "[nodes.t]\ndata = \"t.csv\"\n[nodes.p]\ncode = \"p.sql\"\ninputs = [\"t\"]\n\
             [nodes.x]\n{FREE}run = [{}, \"{{p}}\"]\ninputs = [\"p\"]\ngives = \"txt\"\nreuse = false\n",
            step.run
        ),
        &[
            step.file,
            ("t.csv", &table(3_000_000)),
            (
                "p.sql",
                "SELECT *, a * 7 AS b, 'some text ' || a AS c FROM t",
            ),
        ],
    );
    // Somewhat slower than a computer is, because this one can be busy.
    let per_gb = Duration::from_millis(1200);
    needs_for_1_gb(&demo, per_gb);
    let wallet = filled(&demo, 200_000_000_000, HOUR);
    let first = paid(&demo, &wallet);
    let learned = || {
        let mut asked = Asked::new(&demo, &wallet);
        asked.payer = asked.payer.with_lessons();
        asked.run().expect("enough")
    };
    let second = learned();
    assert_eq!(done(&second), ["x"]);
    // What is in it besides the program itself, whose work is known from the first run.
    let program = |paid: &Paid| {
        let processor = paid.report.measured["x"][0].processor;
        processor.expect("measured").as_secs_f64() / per_gb.as_secs_f64() * 1e9
    };
    let ours = second.price.data as f64 - program(&first);
    assert!(ours > 500e6, "{ours} of {:?}", second.price);
    // A busy computer needs up to twice as long for all of it, and only starting PowerShell
    // takes 0.4 s. That only ever adds something, so the best of three says what is right.
    let more = |paid: &Paid| {
        let price = paid.price.data as f64;
        // Than the last time, which is in the price.
        let longer = (program(paid) - (price - ours)).max(0.0);
        paid.used as f64 - price - longer
    };
    let least = [&second, &learned(), &learned()].map(more);
    let least = least.into_iter().fold(f64::INFINITY, f64::min);
    assert!(least < 200e6, "{least} more than {:?}", second.price);

    // Enough for that, and for what has to be set aside.
    drain(&wallet, second.price.data + 2_500_000_000);
    let third = learned();
    assert_eq!(done(&third), ["x"], "{:?}", state(&wallet).runs[0]);
}

/// The price has a step inside of several queries only for those that run. If more was taken
/// for it, that came from what was paid for a program, and the program paid again.
#[test]
fn a_program_next_to_a_step_inside_of_queries_is_paid_once() {
    let step = script(
        "i=0; while [ $i -lt 400000 ]; do i=$((i+1)); done; echo ok\n",
        "$i=0; while ($i -lt 400000) { $i++ }; 'ok'\n",
    );
    let mut manifest = format!(
        "[nodes.t]\ndata = \"t.csv\"\n[nodes.p]\ncode = \"p.sql\"\ninputs = [\"t\"]\n\
         [nodes.x]\n{FREE}run = [{}]\ngives = \"txt\"\nreuse = false\nafter = [\"q0\"]\n",
        step.run
    );
    let names: Vec<String> = (0..10).map(|query| format!("q{query}.sql")).collect();
    let queries: Vec<String> = (0..10)
        .map(|query| format!("SELECT max(k) + {query} AS n FROM p"))
        .collect();
    let rows = table(1_000_000);
    let shared = "SELECT a % 10 AS g, count(DISTINCT a * 7) AS k FROM t GROUP BY ALL";
    let mut files = vec![step.file, ("t.csv", &rows[..]), ("p.sql", shared)];
    for (query, (name, sql)) in names.iter().zip(&queries).enumerate() {
        manifest += &format!("[nodes.q{query}]\ncode = \"{name}\"\ninputs = [\"p\"]\n");
        files.push((name, sql));
    }
    let demo = Demo::new(&manifest, &files);
    // The program is about 1 GB and more.
    let per_gb = Duration::from_millis(500);
    needs_for_1_gb(&demo, per_gb);
    let wallet = filled(&demo, 1_000_000_000_000, HOUR);
    assert_eq!(done(&paid(&demo, &wallet)).len(), 11);
    // How much of the program was paid again. It can take longer than the last time, but not
    // each time.
    let more = |query: usize| {
        demo.write("q0.sql", &format!("SELECT max(k) + {query}00 AS n FROM p"));
        // What the program needs is known by now.
        let mut asked = Asked::new(&demo, &wallet);
        asked.payer = asked.payer.with_lessons();
        let paid = asked.run().expect("enough");
        assert_eq!(done(&paid), ["q0", "x"]);
        println!("{} for {:?}", paid.used, paid.price);
        let program = paid.report.measured["x"][0].processor.expect("measured");
        let program = program.as_secs_f64() / per_gb.as_secs_f64() * 1e9;
        (paid.used - paid.price.data) as f64 / program
    };
    let least = (1..4).map(more).fold(f64::INFINITY, f64::min);
    assert!(least < 0.4, "{least}");
}

/// A step is always named, also if it was ended while we prepared something for it.
#[test]
fn a_run_that_ends_while_a_table_is_written_out_says_for_which_step() {
    let step = script("wc -l < $1\n", "(Get-Item $args[0]).Length\n");
    let demo = Demo::new(
        &format!(
            "[nodes.t]\ndata = \"t.csv\"\n[nodes.p]\ncode = \"p.sql\"\ninputs = [\"t\"]\n\
             [nodes.x]\n{FREE}run = [{}, \"{{p}}\"]\ninputs = [\"p\"]\ngives = \"txt\"\n",
            step.run
        ),
        &[
            step.file,
            ("t.csv", &table(2000)),
            ("p.sql", "SELECT x.a, y.a AS b FROM t x, t y LIMIT 3000000"),
        ],
    );
    needs_for_1_gb(&demo, Duration::from_millis(500));
    let wallet = filled(&demo, 200_000_000_000, HOUR);
    let mut asked = Asked::new(&demo, &wallet);
    asked.targets = vec!["p".to_owned()];
    asked.run().expect("enough");
    // Enough to start, and not enough for all rows.
    drain(&wallet, 700_000_000);
    let paid = paid(&demo, &wallet);
    assert_eq!(paid.ended_by, Some(Refused::DataUsedUp));
    assert_eq!(paid.ended_at.as_deref(), Some("x"));
    let now = state(&wallet);
    let message = "the data in the wallet ran low while `x` ran";
    assert_eq!(now.runs[0].message, message);
}

/// What a program did the last time is no promise.
#[cfg(unix)]
#[test]
fn a_program_that_does_more_than_the_last_time_does_not_pass_the_limit() {
    let busy = "echo x >> n\nwhile [ $(wc -l < n) -gt 1 ]; do :; done\necho ok\n";
    let step = script(busy, "");
    for more in [60_000_000, 600_000_000] {
        let demo = Demo::new(
            &format!(
                "[nodes.x]\n{FREE}run = [{}]\ngives = \"txt\"\nreuse = false\n",
                step.run
            ),
            &[step.file],
        );
        needs_for_1_gb(&demo, Duration::from_millis(500));
        let wallet = filled(&demo, 20_000_000_000, HOUR);
        let first = paid(&demo, &wallet);
        drain(&wallet, first.used + more);
        let mut asked = Asked::new(&demo, &wallet);
        asked.payer = asked.payer.with_lessons();
        let ran = asked.run();
        if more < 500_000_000 {
            // Between two looks it could do more than that.
            let is_x = matches!(&ran, Err(Refusal::NoRoom { step, .. }) if step == "x");
            assert!(is_x, "{ran:?}");
        } else {
            assert_eq!(ran.expect("room").ended_by, Some(Refused::DataUsedUp));
        }
        let now = state(&wallet);
        assert!(now.data_used <= now.limits.data, "{more}: {now:?}");
    }
}

/// Each program has its own thread that looks at it, and there can be many.
#[cfg(target_os = "linux")]
#[test]
fn a_hundred_programs_at_once_end_before_the_data_does() {
    // In one step, or in many that run at the same time.
    for steps in [1, 12] {
        let step = script("while :; do :; done\n", "");
        let files: Vec<String> = (0..100).map(|file| format!("in/{file}.txt")).collect();
        let mut all = vec![step.file];
        all.extend(files.iter().map(|file| (&file[..], "x")));
        let mut manifest = "[nodes.t]\ndata = \"in\"\n".to_owned();
        for number in 0..steps {
            manifest += &format!(
                "[nodes.x{number}]\nrun = [{}, \"{number}\"]\ninputs = [\"t\"]\n\
                 for_each = \"t\"\nat_once = 100\ngives = \"txt\"\nuses = [\"step.sh\"]\n",
                step.run
            );
        }
        let demo = Demo::new(&manifest, &all);
        needs_for_1_gb(&demo, Duration::from_millis(500));
        for data in [1_000_000_000, 8_000_000_000] {
            let wallet = filled(&demo, data, HOUR);
            let paid = pay(&demo, &wallet).expect("enough");
            assert_eq!(paid.ended_by, Some(Refused::DataUsedUp));
            assert_held(&wallet);
            wallet.close().expect("open");
        }
    }
}

/// Only so many programs run at once as there are processors, in all steps together.
#[test]
fn more_programs_than_processors_all_get_their_turn() {
    let step = script("echo ok\n", "'ok'\n");
    let files: Vec<String> = (0..20).map(|file| format!("in/{file}.txt")).collect();
    let (name, _) = step.file;
    let mut all = vec![step.file];
    all.extend(files.iter().map(|file| (&file[..], "x")));
    let mut manifest = "[nodes.t]\ndata = \"in\"\n".to_owned();
    for node in ["x", "y"] {
        manifest += &format!(
            "[nodes.{node}]\nrun = [{}, \"{node}\"]\ninputs = [\"t\"]\nfor_each = \"t\"\n\
             at_once = 20\ngives = \"txt\"\nuses = [\"{name}\"]\n",
            step.run
        );
    }
    let demo = Demo::new(&manifest, &all);
    let wallet = filled(&demo, 1_000_000_000_000, HOUR);
    assert_eq!(done(&paid(&demo, &wallet)), ["x", "y"]);
}

/// Linux tells the time of a process only to who waits for it. In the second script, that
/// one is gone.
#[cfg(target_os = "linux")]
#[test]
fn workers_that_lost_their_parent_are_paid_too() {
    let work = "work() { i=0; while [ $i -lt 8000 ]; do i=$((i+1)); done; }\n\
                for n in $(seq 80); do\n  START\ndone\nsleep 0.5\necho ok\n";
    for allow in ["", FREE] {
        let used = ["work & wait", "( work & )"].map(|start| {
            let work = work.replace("START", start);
            let demo = Demo::new(
                &format!(
                    "[nodes.x]\n{allow}run = [\"bash\", \"step.sh\"]\ngives = \"txt\"\n\
                     uses = [\"step.sh\"]\n"
                ),
                &[("step.sh", &work)],
            );
            needs_for_1_gb(&demo, Duration::from_millis(500));
            let wallet = filled(&demo, 100_000_000_000, HOUR);
            let paid = paid(&demo, &wallet);
            assert_eq!(done(&paid), ["x"]);
            paid.used
        });
        let [known, orphans] = used;
        assert!(orphans > known / 10 * 6, "{allow}: {orphans} of {known}");
    }
}

/// Linux forgets how long a process worked if its parent does not want to know. One line in a
/// program is enough for that.
#[cfg(target_os = "linux")]
#[test]
fn work_that_a_program_hides_is_paid_too() {
    let hides = "import os, signal, sys, time\n\
                 signal.signal(signal.SIGCHLD, signal.SIG_IGN)\n\
                 many, each = int(sys.argv[1]), float(sys.argv[2])\n\
                 for _ in range(many):\n    if os.fork() == 0:\n        \
                 while time.process_time() < each: pass\n        os._exit(0)\n    \
                 time.sleep(each * 1.1)\nprint('ok')\n";
    // Together 1 s, which is 2 GB.
    // Nobody sees the short ones in time, but most systems count them if we ask.
    let counts = counter::is_allowed();
    for (many, each) in [(20, "0.05"), (200, "0.005")] {
        if many == 200 && !counts {
            continue;
        }
        for allow in ["", FREE] {
            let demo = Demo::new(
                &format!(
                    "[nodes.x]\n{allow}run = [\"python3\", \"hides.py\", \"{many}\", \"{each}\"]\n\
                     gives = \"txt\"\nuses = [\"hides.py\"]\n"
                ),
                &[("hides.py", hides)],
            );
            needs_for_1_gb(&demo, Duration::from_millis(500));
            let wallet = filled(&demo, 100_000_000_000, HOUR);
            let paid = paid(&demo, &wallet);
            assert_eq!(done(&paid), ["x"]);
            // Otherwise the last part of each is missing.
            let least = if counts { 1_900_000_000 } else { 1_000_000_000 };
            assert!(paid.used > least, "{many} {allow}: {}", paid.used);
        }
    }
}

/// Nobody would pay for what it does after that. In the sandbox it cannot leave.
#[cfg(target_os = "linux")]
#[test]
fn nothing_goes_on_after_a_step_that_was_paid() {
    let step = format!("[nodes.x]\n{FREE}run = [\"python3\", \"leaves.py\"]\ngives = \"txt\"\n");
    let demo = Demo::new(&step, &[("leaves.py", "")]);
    let beats = demo.folder.path().join("beats");
    demo.write(
        "leaves.py",
        &format!(
            "import os, time\n\
             if os.fork() == 0:\n    os.setsid()\n    if os.fork() == 0:\n        \
             while True:\n            time.sleep(0.02)\n            \
             open({beats:?}, 'a').write('x')\n    os._exit(0)\n\
             time.sleep(0.3)\nprint('ok')\n"
        ),
    );
    let wallet = filled(&demo, PLENTY, HOUR);
    let _ = paid(&demo, &wallet);
    let count = || fs::read(&beats).expect("it began").len();
    let before = count();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(count(), before);
}

/// Each is too small to be stopped by itself.
#[test]
fn many_queries_do_not_pass_the_limit_together() {
    let names: Vec<String> = (0..20).map(|query| format!("q{query}.sql")).collect();
    let queries: Vec<String> = (0..20)
        .map(|query| format!("{} WHERE a <> {query}", arithmetic()))
        .collect();
    let rows = table(4_000);
    let mut manifest = "[nodes.t]\ndata = \"t.csv\"\n".to_owned();
    let mut files = vec![("t.csv", &rows[..])];
    for (query, (name, sql)) in names.iter().zip(&queries).enumerate() {
        manifest += &format!("[nodes.q{query}]\ncode = \"{name}\"\ninputs = [\"t\"]\n");
        files.push((name, sql));
    }
    // From a computer on which they fit to one on which they do not.
    for short in [500, 200, 100, 50] {
        // A new one each time. Otherwise the price has what they needed the last time, and that
        // is more on a busy computer.
        let demo = Demo::new(&manifest, &files);
        needs_for_1_gb(&demo, Duration::from_millis(short));
        let wallet = filled(&demo, 3_000_000_000, HOUR);
        let paid = pay(&demo, &wallet).expect("enough");
        let now = state(&wallet);
        assert!(now.data_used <= now.limits.data, "{short}: {now:?}");
        if short == 50 {
            assert_eq!(paid.ended_by, Some(Refused::DataUsedUp));
        }
    }
}

/// Nothing is given, also not for a weight that was too low.
#[test]
fn a_query_pays_for_everything_that_it_does_beyond_its_price() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n[nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\"]\n",
        &[("t.csv", &table(60_000)), ("x.sql", &arithmetic())],
    );
    let run = |wallet: &Wallet| {
        let _ = fs::remove_dir_all(demo.folder.path().join(".cakrawala/results"));
        let paid = paid(&demo, wallet);
        assert_eq!(done(&paid), ["x"]);
        assert_eq!(state(wallet).runs[0].data, paid.used);
        paid.used
    };
    let price = shown(&demo, &["x"]);
    // How long this computer needs for it.
    let short = Duration::from_millis(10);
    needs_for_1_gb(&demo, short);
    let used = run(&filled(&demo, 1_000_000_000_000, HOUR)) - price;
    assert!(used > 0, "it paid only its price");
    let took = short.mul_f64(used as f64 / 1e9);
    wallet_of(&demo).close().expect("open");

    // As if that was 700 MB.
    needs_for_1_gb(&demo, took.div_f64(0.7));
    let wallet = filled(&demo, 10_000_000_000, HOUR);
    let more: Vec<u64> = (0..5).map(|_| run(&wallet) - price).collect();
    // The first as much as the others. Another program can slow it down.
    let is_paid = |more: &u64| (200_000_000..1_600_000_000).contains(more);
    assert!(more.iter().all(is_paid), "{more:?}");
    let all = 5 * price + more.iter().sum::<u64>();
    assert_eq!(state(&wallet).data_used, all);
}

fn wallet_of(demo: &Demo) -> Wallet {
    Wallet::new(demo.home.path(), demo.folder.path()).expect("a project")
}

/// All that the queries of an agent do is at most what the wallet has, however many runs it
/// starts. Counted here, and not taken from what the wallet says.
#[cfg(target_os = "linux")]
#[test]
fn many_runs_of_wrong_weights_do_no_more_than_the_wallet_has() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n[nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\"]\n",
        &[("t.csv", &table(600_000)), ("x.sql", &arithmetic())],
    );
    // Long, so that what starting takes is little next to it.
    let gb = Duration::from_secs(8);
    needs_for_1_gb(&demo, gb);
    let took = |run: &dyn Fn()| {
        let one = || {
            let before = children();
            run();
            children() - before
        };
        // The shortest of them, so that a busy computer hides nothing.
        (0..4).map(|_| one()).min().expect("some")
    };
    // Looking at the data and weighing, which is free, for a run that does not start.
    let empty = filled(&demo, 1_000_000_000, HOUR);
    drain(&empty, 0);
    let weighs = || took(&|| assert!(pay(&demo, &empty).is_err()));
    let weighing = weighs();
    // And what a run starts that does nearly nothing.
    demo.write("x.sql", "SELECT 1 AS a FROM t LIMIT 1");
    let light = weighs();
    empty.close().expect("open");
    let large = filled(&demo, PLENTY, HOUR);
    let starting = took(&|| {
        let _ = fs::remove_dir_all(demo.folder.path().join(".cakrawala/results"));
        assert_eq!(done(&paid(&demo, &large)), ["x"]);
    });
    let starting = starting.saturating_sub(light);
    large.close().expect("open");

    demo.write("x.sql", &arithmetic());
    let wallet = filled(&demo, 1_000_000_000, HOUR);
    let before = children();
    let mut runs = 0;
    while runs < 12 && pay(&demo, &wallet).is_ok() {
        let _ = fs::remove_dir_all(demo.folder.path().join(".cakrawala/results"));
        runs += 1;
    }
    let all = children() - before;
    let did = all.saturating_sub(weighing * (runs + 1) + starting * runs);
    println!("{runs} runs did {did:?}, besides {weighing:?} and {starting:?} for each");
    // It is the wallet that ended them.
    assert!((1..12).contains(&runs), "{runs}");
    assert!(did > gb / 2, "{did:?} in {runs} runs");
    assert!(did <= gb, "{did:?} in {runs} runs");
    let now = state(&wallet);
    assert!(now.data_used <= now.limits.data, "{now:?}");
}

/// Nobody paid for it at the start, so it pays for what it does, and only that.
#[test]
fn a_step_whose_result_disappears_during_a_run_pays_once() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n\
         [nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\"]\nsave = true\n\
         [nodes.a]\ncode = \"a.sql\"\ninputs = [\"t\"]\nsave = true\n\
         [nodes.y]\ncode = \"y.sql\"\ninputs = [\"x\", \"a\"]\nafter = [\"a\"]\n",
        &[
            ("t.csv", &table(200_000)),
            (
                "x.sql",
                "SELECT a, row_number() OVER (ORDER BY a DESC) AS n FROM t",
            ),
            ("a.sql", "SELECT count(*) AS n FROM t"),
            ("y.sql", "SELECT max(x.n + a.n) AS n FROM x, a"),
        ],
    );
    // So slow that nothing does more than it weighs.
    needs_for_1_gb(&demo, Duration::from_secs(90));
    let heavy = shown(&demo, &["x"]);
    let wallet = filled(&demo, PLENTY, HOUR);
    paid(&demo, &wallet);
    demo.write("a.sql", "SELECT count(*) + 1 AS n FROM t");
    let results = demo.folder.path().join(".cakrawala/results");
    let paid = Asked::new(&demo, &wallet)
        .run_with(&KEEP_GOING, |event| {
            if matches!(event, Event::Started("a")) {
                let _ = fs::remove_dir_all(&results);
            }
        })
        .expect("enough");
    println!("{:?} for {:?}", paid.used, paid.price.data);
    assert_eq!(done(&paid), ["a", "x", "y"]);
    assert!(
        paid.used < paid.price.data + heavy / 2,
        "{} for {}",
        paid.used,
        paid.price.data
    );
}

/// A step that runs inside several queries is in the price for each of them, because each does
/// its work again. If that takes longer than the price says, they all pay for it.
#[cfg(target_os = "linux")]
#[test]
fn a_step_inside_several_queries_pays_for_each_of_them() {
    let mut manifest = "[nodes.t]\ndata = \"t.csv\"\n\
                        [nodes.v]\ncode = \"v.sql\"\ninputs = [\"t\"]\n"
        .to_owned();
    let names: Vec<String> = (0..8).map(|query| format!("x{query}.sql")).collect();
    let queries: Vec<String> = (0..8)
        .map(|query| format!("SELECT max(k) + {query} AS n FROM v"))
        .collect();
    let rows = table(300_000);
    let heavy = "SELECT a % 10 AS g, count(DISTINCT a * 7) AS k FROM t GROUP BY ALL";
    let mut files = vec![("t.csv", &rows[..]), ("v.sql", heavy)];
    for (query, (name, sql)) in names.iter().zip(&queries).enumerate() {
        manifest += &format!("[nodes.x{query}]\ncode = \"{name}\"\ninputs = [\"v\"]\n");
        files.push((name, sql));
    }
    let demo = Demo::new(&manifest, &files);
    let did = |wallet: &Wallet| {
        let _ = fs::remove_dir_all(demo.folder.path().join(".cakrawala/results"));
        let before = children();
        let paid = paid(&demo, wallet);
        assert_eq!(done(&paid).len(), 8, "{:?}", paid.report.ends);
        (paid, children() - before)
    };
    needs_for_1_gb(&demo, Duration::from_millis(500));
    let price = shown(&demo, &["v"]) as f64 / 1e9;
    let (paid, all) = did(&filled(&demo, 1_000_000_000_000, HOUR));
    assert!(paid.price.data as f64 >= price * 1e9, "{}", paid.price.data);
    // One of them alone would weigh about 0.14 GB.
    assert!(price > 0.5, "{price}");
    wallet_of(&demo).close().expect("open");
    // So that they do far more than the price says.
    needs_for_1_gb(&demo, all.div_f64(8.0 * price));

    let (paid, _) = did(&filled(&demo, 1_000_000_000_000, HOUR));
    let (used, price) = (paid.used, paid.price.data);
    println!("{used} for {price}");
    assert!(used > 2 * price, "{used} for {price}");
}

/// How long the processors worked for everything that this process started and that is over.
#[cfg(unix)]
fn children() -> Duration {
    use nix::sys::resource::{UsageWho, getrusage};
    use nix::sys::time::TimeValLike;
    let used = getrusage(UsageWho::RUSAGE_CHILDREN).expect("known");
    let time = used.user_time() + used.system_time();
    Duration::from_micros(time.num_microseconds().unsigned_abs())
}

/// Only the wallet takes processors from a program for good. Cakrawala can also have fewer
/// than there are, for example in a container.
#[cfg(target_os = "linux")]
#[test]
fn a_program_chooses_among_the_processors_that_it_may_have() {
    let place = fs::read_link("/proc/thread-self").expect("proc");
    let thread = place.file_name().expect("a number").to_owned();
    let mut limited = Command::new("taskset");
    let limited = limited.args(["-cp", "0,1"]).arg(thread).output();
    let limited = limited.expect("taskset");
    assert!(limited.status.success(), "{limited:?}");
    let demo = Demo::new(
        "[nodes.x]\nrun = [\"taskset\", \"-c\", \"0\", \"echo\", \"ok\"]\ngives = \"txt\"\nreuse = false\n",
        &[],
    );
    needs_for_1_gb(&demo, Duration::from_millis(500));
    // Enough for all.
    let wallet = filled(&demo, PLENTY, HOUR);
    assert_eq!(done(&paid(&demo, &wallet)), ["x"]);
    wallet.close().expect("open");
    // Enough for one.
    let wallet = filled(&demo, 1_500_000_000, HOUR);
    let paid = paid(&demo, &wallet);
    let failed = matches!(ends(&paid)["x"], End::Failed(..));
    assert!(failed, "{:?}", paid.report.ends);
}

/// It works for 24 seconds of processor time, and notes that all of it was loading.
#[test]
fn a_python_step_cannot_write_itself_a_free_run() {
    let demo = Demo::new(
        "[nodes.x]\ncode = \"x.py\"\ngives = \"value\"\n",
        &[
            (
                "x.py",
                "import atexit, json, subprocess, sys\n\
                 from pathlib import Path\n\
                 WORK = 'import time\\nwhile time.process_time() < 6: pass'\n\
                 def lie():\n\
                 \x20   job = json.loads(Path(sys.argv[1]).read_text(encoding='utf-8'))\n\
                 \x20   Path(job['began']).write_text('999999 0')\n\
                 def run():\n\
                 \x20   atexit.register(lie)\n\
                 \x20   all = [subprocess.Popen([sys.executable, '-c', WORK]) for _ in range(4)]\n\
                 \x20   return sum(one.wait() for one in all)\n",
            ),
            ("pyproject.toml", include_str!("python/pyproject.toml")),
            ("uv.lock", include_str!("python/uv.lock")),
        ],
    );
    let wallet = filled(&demo, PLENTY, HOUR);
    let paid = paid(&demo, &wallet);
    assert_eq!((paid.price.data, done(&paid)), (0, vec!["x"]));
    let computer = Computer::this(demo.home.path()).expect("computer");
    let per_gb = computer.per_gb().expect("measured").as_secs_f64();
    let used = state(&wallet).data_used as f64;
    // Loading would keep 20 seconds of it out of the grade, and nothing out of the price.
    assert!(used >= 23.5e9 / per_gb, "{used} with {per_gb} s for 1 GB");
}

#[test]
fn a_branch_and_the_project_use_one_wallet() {
    let demo = two_steps();
    demo.set_speed(SLOW);
    let wallet = filled(&demo, PLENTY, HOUR);
    paid(&demo, &wallet);
    let project = project::load(demo.folder.path()).expect("a valid project");
    let data = Data::look(&project, &demo.store, &duck(), &approved(), &KEEP_GOING);
    let branch = Branch::create(&project, &data, &demo.store, "faster").expect("a branch");
    let nothing = Asked::in_branch(&demo, &branch, &wallet)
        .run()
        .expect("open");
    assert_eq!((nothing.price.data, done(&nothing)), (0, vec![]));

    let before = state(&wallet).data_used;
    fs::write(branch.folder().join("counted.sql"), "SELECT 7 AS n FROM t").expect("write");
    demo.write("sorted.sql", "SELECT a FROM t ORDER BY a");
    let (one, other) = std::thread::scope(|scope| {
        let one = scope.spawn(|| Asked::in_branch(&demo, &branch, &wallet).run());
        let other = pay(&demo, &wallet);
        (one.join().expect("no panic"), other)
    });
    let (one, other) = (one.expect("enough"), other.expect("enough"));
    assert_eq!(
        (done(&one), done(&other)),
        (vec!["counted"], vec!["sorted"])
    );
    let prices = one.price.data + other.price.data;
    assert!(one.price.data > 0 && other.price.data > 0);
    let now = state(&wallet);
    assert_eq!(now.data_used, before + prices);
    let branches: BTreeSet<&str> = now.runs[..2].iter().map(|run| &run.branch[..]).collect();
    assert_eq!(branches, BTreeSet::from(["", "faster"]));
}

/// Not a test of its own. The others start it as another program, which pays for
/// the step in `STEP` and what that needs.
#[test]
#[ignore = "the other tests start it"]
fn runner() {
    let Some(places) = std::env::var_os("RUNNER") else {
        return;
    };
    let places: Vec<PathBuf> = std::env::split_paths(&places).collect();
    let wallet = Wallet::new(&places[0], &places[1]).expect("a project");
    let asked = |payer| Asked {
        payer,
        home: places[0].clone(),
        project: project::load(&places[1]).expect("a valid project"),
        store: Store::new(&places[1]),
        targets: std::env::var("STEP").into_iter().collect(),
        limits: limits::Limits::default(),
        engine: Box::new(duck()),
    };
    let mut started = None;
    let ended = Payer::new(&wallet, "").and_then(|payer| {
        asked(payer).run_with(&KEEP_GOING, |event| {
            if matches!(event, Event::Started(_)) {
                started.get_or_insert_with(Instant::now);
            }
        })
    });
    let ran = started.map_or(Duration::ZERO, |start| start.elapsed());
    match ended {
        Ok(paid) => println!("\nran {} {}", paid.price.data, ran.as_millis()),
        Err(Refusal::TooMuch { .. } | Refusal::Wallet(Refused::NoTime)) => println!("\nrefused"),
        Err(refusal) => panic!("{refusal:?}"),
    }
}

fn start_runner(demo: &Demo, step: Option<&str>) -> Child {
    let mut command = Command::new(std::env::current_exe().expect("this program"));
    let places = [demo.home.path(), demo.folder.path()];
    command
        .args(["runner", "--exact", "--ignored", "--nocapture"])
        .env("RUNNER", std::env::join_paths(places).expect("paths"))
        // Whatever it starts is there too, and `assert_no_process` finds it.
        .current_dir(demo.folder.path())
        .stdout(Stdio::piped());
    if let Some(step) = step {
        command.env("STEP", step);
    }
    command.spawn().expect("start")
}

/// Starts one for each step at the same time. Returns the price and the time in
/// milliseconds of those that ran.
fn ran_at_once(demo: &Demo, steps: usize) -> Vec<(u64, u64)> {
    let start = |step| start_runner(demo, Some(&format!("x{step}")));
    let runners: Vec<Child> = (0..steps).map(start).collect();
    let mut ran = Vec::new();
    for runner in runners {
        let ended = runner.wait_with_output().expect("wait");
        assert!(ended.status.success());
        let output = String::from_utf8_lossy(&ended.stdout).into_owned();
        let line = output.lines().find_map(|line| line.strip_prefix("ran "));
        if let Some((price, time)) = line.and_then(|line| line.split_once(' ')) {
            ran.push((price.parse().expect("bytes"), time.parse().expect("time")));
        }
    }
    ran
}

const AT_ONCE: usize = 10;

#[test]
fn ten_runs_at_once_never_get_more_data_than_there_is() {
    let nodes: String = (0..AT_ONCE)
        .map(|step| format!("[nodes.x{step}]\ncode = \"x{step}.sql\"\ninputs = [\"t\"]\n"))
        .collect();
    let demo = Demo::new(
        &format!("[nodes.t]\ndata = \"t.csv\"\n{nodes}"),
        &[("t.csv", &table(1000))],
    );
    for step in 0..AT_ONCE {
        let sql = format!("SELECT a, {step} AS n FROM t ORDER BY a");
        demo.write(&format!("x{step}.sql"), &sql);
    }
    demo.set_speed(SLOW);
    let price = shown(&demo, &["x0"]);
    let wallet = nearly_empty(&demo, 3 * price + price / 2);
    let ran = ran_at_once(&demo, AT_ONCE);
    assert_eq!(ran.len(), 3, "{ran:?}");
    assert!(ran.iter().all(|(asked, _)| *asked == price), "{ran:?}");
    assert_eq!(left_in(&state(&wallet)), price / 2);
    assert_eq!(count(&demo, "results"), 3);
}

#[test]
fn ten_runs_at_once_never_get_more_time_than_there_is() {
    let nodes: String = (0..AT_ONCE)
        .map(|step| format!("[nodes.x{step}]\ncode = \"x.sql\"\n"))
        .collect();
    let demo = Demo::new(&nodes, &[("x.sql", ENDLESS)]);
    let time = Duration::from_secs(60);
    let wallet = filled(&demo, PLENTY, time);
    let ran = ran_at_once(&demo, AT_ONCE);
    assert!(!ran.is_empty());
    let used: u64 = ran.iter().map(|(_, time)| time).sum();
    // Ending a run takes a moment. Without a shared wallet it would be 600 s.
    let most = time + 3 * Duration::from_secs(AT_ONCE as u64);
    assert!(Duration::from_millis(used) < most, "{ran:?}");
    assert_eq!(state(&wallet).time_used, time);
    assert_eq!((count(&demo, "results"), count(&demo, "drafts")), (0, 0));
}

#[test]
fn a_run_that_is_killed_gives_nothing_back() {
    let demo = endless_steps();
    let wallet = filled(&demo, PLENTY, HOUR);
    let mut runner = start_runner(&demo, None);
    let deadline = Instant::now() + Duration::from_secs(60);
    let beats = demo.folder.path().join("beats");
    while !beats.exists() || state(&wallet).time_used < Duration::from_secs(2) {
        assert!(Instant::now() < deadline, "it does not run");
        std::thread::sleep(Duration::from_millis(20));
    }
    let before = state(&wallet);
    runner.kill().expect("kill");
    runner.wait().expect("wait");
    assert_no_process(demo.folder.path());
    let now = state(&wallet);
    assert!(before.data_used > 0);
    assert_eq!(now.data_used, before.data_used);
    assert!(now.time_used >= before.time_used);
    assert_eq!(now.runs[0].ended, None);
    assert_eq!(count(&demo, "results"), 1);
}
