//! A run that is paid from a wallet: its data before anything starts, its time
//! while it runs. What cannot be weighed before pays later, see `toll.rs` and
//! `extra.rs`. When the wallet gives no more, the whole run ends.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::again::Again;
use crate::approval::Approved;
use crate::complexity::{Growth, Load, Open, Starting, Work};
use crate::database::limits::size_in_words;
use crate::extra::{Beyond, Closes, Extra, room};
use crate::flow::{self, End, Event, NotRun, Plan, Report};
use crate::ledger::{Computer, Ledger, Outcome};
use crate::preflight::{self, Before, Lessons, Now, Preflight, Unknown};
use crate::project::{Kind, Node, Project};
use crate::recipe::{self, Data};
use crate::run::Context;
use crate::status;
use crate::toll::{Taken, Toll};
use crate::wallet::{self, Refused, RunId, Wallet};

/// How much time to take for each running step at once, and how often. It is
/// taken before it is used, so a run that is killed has paid already. What the
/// last steps leave of it is lost.
const SLICE: Duration = Duration::from_secs(1);

/// Someone who is about to run something and pays for it.
pub struct Payer<'a> {
    wallet: &'a Wallet,
    branch: &'a str,
    since: Instant,
    learns: bool,
}

/// What a run costs before it starts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Price {
    /// In bytes, as `Preflight::price_now` adds them up.
    pub data: u64,
    /// The steps that can need more than that. They pay for it on the way, see
    /// `extra.rs`.
    pub by_time: Vec<(String, ByTime)>,
}

/// Why a step can need more than its price.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ByTime {
    /// Nothing is known, so it costs no data. A query that only waits for an input
    /// pays when that is there, see `Paid::later`.
    Unknown(Unknown),
    /// It costs what is known, and there can be more.
    AtLeast(Open),
}

/// Why nothing started, and nothing was taken.
#[derive(Debug, Clone, PartialEq)]
pub enum Refusal {
    TooMuch {
        needs: u64,
        left: u64,
        heaviest: Option<Heaviest>,
        dearest: Option<Dearest>,
    },
    /// A step can need more than anyone knows, so some has to be left when it starts, see
    /// `Wallet::hold`. `needs` has the data that is known in it.
    NoRoom {
        needs: u64,
        left: u64,
        step: String,
        /// It is a query whose weight is known. It pays for what it really does.
        is_known: bool,
    },
    /// For another reason than too little data.
    Wallet(Refused),
    /// The user stopped it before it began.
    Stopped,
    /// Nobody can tell what would run or measure it, because our own files cannot
    /// be used.
    Unclear(String),
}

/// The step that the grade of the data comes from most.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heaviest {
    pub step: String,
    /// In bytes.
    pub weight: u64,
    /// Nothing if nobody knows how it grows.
    pub growth: Option<Growth>,
    /// See `Work::is_guess`.
    pub is_guess: bool,
}

impl Heaviest {
    pub fn of(load: &Load<'_>) -> Option<Self> {
        let (step, work) = load.heaviest()?;
        Some(Self {
            step: step.to_owned(),
            weight: bytes(work.amount().weight()),
            growth: work.growth(),
            is_guess: work.is_guess(),
        })
    }
}

/// The step that costs the most. Often the heaviest, but not if it mostly loads packages.
#[derive(Debug, Clone, PartialEq)]
pub struct Dearest {
    pub step: String,
    /// In bytes.
    pub price: u64,
    /// The part of the price that is in no grade.
    pub starting: Starting,
}

/// What a price mostly is, as far as it is in no grade. Then a step that does less costs
/// nearly the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mostly {
    /// Starting Python once, with its packages.
    Loads,
    /// Starting Python again for each file.
    LoadsAgain,
    /// Reading the input tables.
    Reads,
}

impl Dearest {
    pub fn of(load: &Load<'_>) -> Option<Self> {
        let (step, work) = load.dearest()?;
        Some(Self {
            step: step.to_owned(),
            price: bytes(work.price().weight()),
            starting: work.starting,
        })
    }

    pub fn mostly(&self) -> Option<Mostly> {
        let half = self.price as f64 / 2.0;
        let Starting {
            times,
            loading,
            reading,
        } = self.starting;
        if loading > half {
            return Some(match times {
                0 | 1 => Mostly::Loads,
                _ => Mostly::LoadsAgain,
            });
        }
        (loading + reading > half).then_some(Mostly::Reads)
    }
}

/// How a paid run went.
#[derive(Debug)]
pub struct Paid {
    pub id: RunId,
    /// From before anything started.
    pub price: Price,
    /// What came to that for queries that could not be weighed before, because an
    /// input was not there yet. Those that are still in `by_time` here were weighed
    /// again, and could still need more.
    pub later: Price,
    /// The data that it took from the wallet in the end: both of these, and what steps
    /// used on top of that.
    pub used: u64,
    pub report: Report,
    /// Why the wallet ended the run, if it did. Its steps are `End::Stopped`, as
    /// if the user had done it.
    pub ended_by: Option<Refused>,
    /// The step that too little data was left for, if that is why. With
    /// `Refused::NoData` it did not start.
    pub ended_at: Option<String>,
    /// Why the end is not in the wallet, if so. What was taken stays taken.
    pub not_noted: Option<Refused>,
}

impl<'a> Payer<'a> {
    /// The time counts from here, so this comes before looking at the data. That work
    /// is free if the run is refused, so a wallet that gives nothing refuses here. For
    /// the project itself, `branch` is empty.
    pub fn new(wallet: &'a Wallet, branch: &'a str) -> Result<Self, Refusal> {
        let since = Instant::now();
        wallet.may_start().map_err(Refusal::Wallet)?;
        Ok(Self {
            wallet,
            branch,
            since,
            learns: false,
        })
    }

    /// Also counts what earlier runs say about programs. Only for callers whose
    /// preflight shows that too, because the price has to be the same.
    #[must_use]
    pub fn with_lessons(self) -> Self {
        Self {
            learns: true,
            ..self
        }
    }

    /// Like `flow::run`, if the wallet has enough for it. What programs use is
    /// always measured, also if the ledger was opened without a computer.
    pub fn run(
        self,
        context: &Context<'_>,
        approved: &Approved,
        plan: &Plan<'_>,
        ledger: &mut Ledger,
        mut tell: impl FnMut(Event<'_>),
    ) -> Result<Paid, Refusal> {
        let unclear = |error: io::Error| Refusal::Unclear(error.to_string());
        ledger.measure_on(self.wallet.computer().map_err(unclear)?);
        let bill = self.bill(context, approved, plan, ledger);
        let bill = bill.map_err(unclear)?;
        // What was weighed after that says nothing.
        if context.stop.load(Ordering::Relaxed) {
            return Err(Refusal::Stopped);
        }
        let work = wallet::Work {
            branch: self.branch,
            steps: &bill.steps,
            on_sample: false,
        };
        let is_known = bill.unsure.is_none();
        let needs_room = bill.per_gb.map(|per_gb| room(per_gb, is_known));
        let taken = self
            .wallet
            .take_and_hold(&work, bill.price.data, needs_room);
        let (id, held, left) = taken.map_err(|refused| bill.refusal(refused))?;

        // The run gets a switch of its own, because the wallet can end it as well
        // as the user. Whoever is first is the reason.
        let stop = AtomicBool::new(context.stop.load(Ordering::Relaxed));
        let end = |refused: Refused| (!stop.swap(true, Ordering::Relaxed)).then_some(refused);
        let mut meter = Meter::new(self.wallet, &id, self.since);
        let too_late = meter.pay().err().and_then(end);

        let (wake, woken) = mpsc::channel();
        let extra = Extra {
            wallet: self.wallet,
            run: &id,
            end: &end,
            known: bill.known(),
            per_gb: bill.per_gb,
            taken: Mutex::new(Beyond::new(
                held.map(|held| (held, is_known)),
                left,
                bill.price.data as f64,
            )),
            paying: Mutex::default(),
            wake: Mutex::new(Some(wake)),
        };
        let toll = Toll {
            project: context.project,
            engine: context.engine,
            wallet: self.wallet,
            run: &id,
            late: bill.late.clone(),
            runs: &bill.runs,
            end: &end,
            paid: Mutex::default(),
            extra: &extra,
            open: bill.open(),
            per_gb: bill.per_gb,
            sure: Mutex::default(),
            beside: Mutex::new(bill.beside()),
        };
        let own = Context {
            engine: &toll,
            stop: &stop,
            ..*context
        };
        let mut started = BTreeSet::new();
        let (send, changes) = mpsc::channel();
        let (report, ended_by) = thread::scope(|scope| {
            let extra = &extra;
            scope.spawn(move || extra.pay_all(woken));
            // Also after a mistake of ours, or that thread would wait for ever.
            let closes = Closes(extra);
            let payer = scope.spawn(move || meter.follow(&changes).err().and_then(end));
            let mut running = BTreeSet::new();
            let report = flow::run(&own, plan, ledger, |event| {
                if context.stop.load(Ordering::Relaxed) {
                    stop.store(true, Ordering::Relaxed);
                }
                let has_changed = match event {
                    Event::Started(step) => {
                        started.insert(step.to_owned());
                        running.insert(step.to_owned())
                    }
                    Event::Ended(step, ..) => running.remove(step),
                    Event::Moved(..) | Event::Tick => false,
                };
                if has_changed {
                    let _ = send.send((Instant::now(), running.len()));
                }
                tell(event);
            });
            // Nothing runs any more. This lets the other thread end.
            drop(send);
            drop(closes);
            let ended_by = payer.join();
            (
                report,
                ended_by.unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            )
        });

        let is_complete = report.ends.values().all(End::is_good);
        let taken = toll.paid.into_inner();
        let Taken { price, refused, .. } = taken.unwrap_or_else(PoisonError::into_inner);
        let beyond = extra.taken.into_inner();
        let beyond = beyond.unwrap_or_else(PoisonError::into_inner);
        let settled = beyond.settled();
        let Beyond {
            steps,
            beside,
            paid: on_the_way,
            refused: at,
            ..
        } = beyond;
        let (ended_at, refused) = refused.or(at).unzip();
        // It can also have come too late to end anything.
        let ended_by = too_late.or(ended_by).or(refused);
        let ended_by = ended_by.filter(|_| !is_complete);
        let is_data = matches!(
            ended_by,
            Some(Refused::NoData { .. } | Refused::NoRoom { .. } | Refused::DataUsedUp)
        );
        let ended_at = ended_at.filter(|_| is_data);
        let (outcome, message) = outcome(&report, ended_by.as_ref(), ended_at.as_deref());
        let used = bill.used(context.data, &started, &report, (&steps, &beside));
        let used = used.saturating_add(price.data);
        let wallet = self.wallet;
        let noted = wallet.finish_and_release(&id, outcome, &message, Some(used), settled);
        let (used, not_noted) = match noted {
            Ok(used) => (used, None),
            // The end did not take anything any more.
            Err(refused) => {
                let taken = bill.price.data.saturating_add(price.data);
                let taken = taken
                    .saturating_add(on_the_way)
                    .saturating_add(settled.held.data);
                (taken, Some(refused))
            }
        };
        Ok(Paid {
            id,
            price: bill.price,
            later: price,
            used,
            report,
            ended_by,
            ended_at,
            not_noted,
        })
    }

    /// Weighs what would run now.
    fn bill<'p>(
        &self,
        context: &Context<'p>,
        approved: &Approved,
        plan: &Plan<'_>,
        ledger: &Ledger,
    ) -> io::Result<Bill<'p>> {
        let Context {
            project,
            data,
            store,
            engine,
            stop,
            ..
        } = *context;
        let recipes = recipe::recipes(project, data, store)?;
        let before = Before {
            recipes: &recipes,
            store,
            lessons: self.learns.then_some(Lessons { ledger, data }),
        };
        let mut found = preflight::look(project, Some(approved), true, Some(before), engine, stop);
        let mut standings = status::all(project, data, store, ledger)?;
        standings.retain(|(name, _)| plan.has(name));
        let steps = Now::new(&standings);
        let steps = found
            .steps
            .iter()
            .filter(|(name, _)| steps.runs.contains(name));
        let steps = wallet::names(&steps.map(|(name, _)| *name).collect::<Vec<_>>());
        // The user reads about those too, but what does not start costs nothing.
        let again = Again::find(project, &standings, &recipes, context.limits, ledger);
        again.without(&mut standings);

        found.leave_out_done(&standings, store);
        let load = found.price_now(&standings);
        let weight = load.price().weight();
        let (heaviest, dearest) = (Heaviest::of(&load), Dearest::of(&load));
        let now = Now::new(&standings);
        let runs = || {
            let steps = found.steps.iter();
            steps.filter(|(name, _)| now.runs.contains(name))
        };
        let by_time = runs().filter_map(|(name, work)| {
            let why = match work {
                Err(unknown) => ByTime::Unknown(unknown.clone()),
                Ok(work) => ByTime::AtLeast(work.open?),
            };
            Some(((*name).to_owned(), why))
        });
        let price = Price {
            data: bytes(weight),
            by_time: by_time.collect(),
        };
        let late = late(project, &found, &now);
        let is_program = |node: &Node| matches!(node.kind, Kind::Command(_));
        let mut nodes = project.nodes.iter();
        // What a program did the last time is no promise.
        let program = nodes.find(|node| now.runs.contains(&node.name[..]) && is_program(node));
        let unknown = price.by_time.first().map(|(step, _)| step.clone());
        let unsure = unknown.or_else(|| program.map(|node| node.name.clone()));
        let first = runs().next().map(|(name, _)| (*name).to_owned());
        let computer = ledger.computer().filter(|_| !now.runs.is_empty());
        // Without it, a run would measure nothing and not say so.
        let per_gb = computer.map(Computer::per_gb).transpose()?;
        Ok(Bill {
            price,
            weight,
            heaviest,
            dearest,
            steps,
            late,
            per_gb,
            unsure,
            first,
            runs: now.runs.iter().map(|name| (*name).to_owned()).collect(),
            found,
        })
    }
}

fn open(found: &Preflight<'_>) -> BTreeSet<String> {
    let steps = found.steps.iter();
    let open = steps.filter(|(_, work)| !work.as_ref().is_ok_and(|work| work.open.is_none()));
    open.map(|(name, _)| (*name).to_owned()).collect()
}

/// What a run costs, and what that comes from.
struct Bill<'p> {
    price: Price,
    /// The price before it was rounded.
    weight: f64,
    heaviest: Option<Heaviest>,
    dearest: Option<Dearest>,
    /// The names of the steps, for the user.
    steps: String,
    /// The queries to weigh again when their inputs are there, with the weight that
    /// is known now.
    late: BTreeMap<String, f64>,
    /// How long this computer needs for 1 GB, if anything runs.
    per_gb: Option<Duration>,
    /// A step that can do more than anyone knows, so that something has to be set aside.
    unsure: Option<String>,
    /// Any step that runs.
    first: Option<String>,
    found: Preflight<'p>,
    /// The steps that run now.
    runs: BTreeSet<String>,
}

/// See `Bill::late`. That is also so for a query that reads what a program made
/// earlier and makes again now, with `reuse = false`. It can be much more this time.
pub(crate) fn late(
    project: &Project,
    found: &Preflight<'_>,
    now: &Now<'_>,
) -> BTreeMap<String, f64> {
    let mut made_again: BTreeSet<&str> = BTreeSet::new();
    for node in &project.nodes {
        let is_new = !matches!(node.kind, Kind::Data(_) | Kind::Sql { .. })
            && now.runs.contains(&node.name[..]);
        let mut inputs = node.inputs.iter();
        if is_new || inputs.any(|input| made_again.contains(&input.node[..])) {
            made_again.insert(&node.name);
        }
    }
    let is_query = |name: &str| {
        let mut nodes = project.nodes.iter();
        nodes.any(|node| node.name == name && matches!(node.kind, Kind::Sql { .. }))
    };
    // As much of it as the price has.
    let priced = found.load_of(&|step| now.runs.contains(step));
    let priced: BTreeMap<&str, f64> = priced
        .known
        .iter()
        .map(|(name, work)| (*name, work.amount().weight()))
        .collect();
    let steps = found.steps.iter().filter(|(name, _)| is_query(name));
    let late = steps.filter_map(|(name, work)| match work {
        Ok(work) => {
            let usual = || work.amount().weight();
            let known = priced.get(name).copied().unwrap_or_else(usual);
            made_again.contains(name).then_some((*name, known))
        }
        Err(_) => Some((*name, 0.0)),
    });
    late.map(|(name, known)| (name.to_owned(), known)).collect()
}

impl Bill<'_> {
    fn refusal(&self, refused: Refused) -> Refusal {
        match refused {
            Refused::NoData { needs, left } => Refusal::TooMuch {
                needs,
                left,
                heaviest: self.heaviest.clone(),
                dearest: self.dearest.clone(),
            },
            Refused::NoRoom { needs, left } => {
                let step = self.unsure.as_ref().or(self.first.as_ref());
                Refusal::NoRoom {
                    needs,
                    left,
                    step: step.cloned().unwrap_or_default(),
                    is_known: self.unsure.is_none(),
                }
            }
            other => Refusal::Wallet(other),
        }
    }

    /// The steps that can need more than is known. Also those that were up to date, because
    /// one can run all the same, see `used`.
    fn open(&self) -> BTreeSet<String> {
        open(&self.found)
    }

    /// What the price has in it for each step, if anything is known of it. Of a program, only
    /// what it does itself, with starting, because that is counted on the way too.
    fn known(&self) -> BTreeMap<String, f64> {
        self.each(|work| work.price().weight() - work.beside())
    }

    /// See `Toll::beside`.
    fn beside(&self) -> BTreeMap<String, f64> {
        self.each(Work::beside)
    }

    fn each(&self, weight: impl Fn(&Work) -> f64) -> BTreeMap<String, f64> {
        let steps = self.found.steps.iter();
        let known = steps.filter_map(|(name, work)| Some((*name, work.as_ref().ok()?)));
        let mut all: BTreeMap<&str, f64> = known.map(|(name, work)| (name, weight(work))).collect();
        // As much as the price has: a step inside of queries that are up to date does nothing
        // for them.
        let priced = self.found.load_of(&|step| self.runs.contains(step));
        all.extend(
            priced
                .known
                .iter()
                .map(|(name, work)| (*name, weight(work))),
        );
        let all = all.into_iter();
        all.map(|(name, weight)| (name.to_owned(), weight))
            .collect()
    }

    /// The data that the run used, as far as anyone knows. At least the price.
    fn used(
        &self,
        data: &Data,
        started: &BTreeSet<String>,
        report: &Report,
        (beyond, beside): (&BTreeMap<String, u64>, &BTreeMap<String, u64>),
    ) -> u64 {
        // A step can run although it was up to date before, for example if
        // someone deleted its result in the meantime.
        let has_run = |step: &str| {
            let inside = data.runs_inside(step);
            started.contains(step) || inside.iter().any(|step| started.contains(step))
        };
        // Then nobody counted what it did. Otherwise it is in `beyond`.
        let expected = match self.per_gb {
            Some(_) => 0.0,
            None => self.found.load_of(&has_run).price().weight(),
        };
        let known = self.known();
        // Each step by itself. One that was lighter than expected does not pay
        // for another.
        let measured = report.measured.iter().map(|(step, measured)| {
            let measured: f64 = measured.iter().map(preflight::paid).sum();
            let known = known.get(step).copied().unwrap_or(0.0);
            (step, (measured - known).max(0.0))
        });
        let mut more: BTreeMap<&String, f64> = measured.collect();
        for (step, beyond) in beyond {
            // Taken on the way, so that never comes back.
            let more = more.entry(step).or_default();
            *more = more.max(*beyond as f64);
        }
        let beside = beside.values().map(|more| *more as f64);
        bytes(expected.max(self.weight) + more.values().sum::<f64>() + beside.sum::<f64>())
    }
}

/// Upwards, and what makes no sense is more than any wallet has.
pub(crate) fn bytes(weight: f64) -> u64 {
    match weight.is_nan() {
        true => u64::MAX,
        false => weight.ceil() as u64,
    }
}

/// Takes the time of a run from the wallet, always a little ahead.
struct Meter<'a> {
    wallet: &'a Wallet,
    run: &'a RunId,
    /// What the wallet gave, and what is used of that up to `at`.
    paid: Duration,
    used: Duration,
    at: Instant,
    /// How many steps run since then.
    running: u32,
    /// When to ask the wallet again, also to see whether it is still open.
    next: Instant,
}

impl<'a> Meter<'a> {
    fn new(wallet: &'a Wallet, run: &'a RunId, since: Instant) -> Self {
        let now = Instant::now();
        Self {
            wallet,
            run,
            paid: Duration::ZERO,
            used: now.saturating_duration_since(since),
            at: now,
            running: 0,
            next: now,
        }
    }

    /// Pays until the sender is gone. It sends how many steps run, and since when.
    fn follow(mut self, changes: &Receiver<(Instant, usize)>) -> Result<(), Refused> {
        loop {
            let change = match self.running {
                0 => changes.recv().map_err(|_| RecvTimeoutError::Disconnected),
                _ => {
                    let now = Instant::now();
                    changes.recv_timeout(self.deadline().saturating_duration_since(now))
                }
            };
            match change {
                Ok((at, running)) => {
                    self.move_to(at);
                    self.running = u32::try_from(running).unwrap_or(u32::MAX);
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.move_to(Instant::now());
                    self.pay()?;
                }
                Err(RecvTimeoutError::Disconnected) => {
                    // The last step can have ended a moment after its time did.
                    // Everything has ended, so a refusal changes nothing.
                    let rest = self.used.saturating_sub(self.paid);
                    if !rest.is_zero() {
                        let _ = self.wallet.take_time(self.run, rest);
                    }
                    return Ok(());
                }
            }
        }
    }

    fn move_to(&mut self, now: Instant) {
        let passed = now.saturating_duration_since(self.at);
        let used = passed.saturating_mul(self.running);
        self.used = self.used.saturating_add(used);
        self.at = self.at.max(now);
    }

    fn deadline(&self) -> Instant {
        let left = self.paid.saturating_sub(self.used);
        self.next.min(self.at + left / self.running.max(1))
    }

    /// Takes what is used, and a slice more for each step that runs. The run has
    /// to end if this is refused.
    fn pay(&mut self) -> Result<(), Refused> {
        let ahead = SLICE.saturating_mul(self.running);
        let needs = self.used.saturating_add(ahead).saturating_sub(self.paid);
        match self.wallet.take_time(self.run, needs) {
            Ok(given) => self.paid = self.paid.saturating_add(given),
            // The end of what it gave before can still be used.
            Err(Refused::NoTime) if self.paid > self.used => {}
            Err(refused) => return Err(refused),
        }
        self.next = self.at + SLICE;
        match self.paid < self.used {
            true => Err(Refused::NoTime),
            false => Ok(()),
        }
    }
}

/// Only the first three digits, because the user reads this.
fn in_words(bytes: u64) -> String {
    let unit = 10_u64.pow(bytes.checked_ilog10().unwrap_or(0).saturating_sub(2));
    size_in_words(bytes / unit * unit)
}

/// How the run ended, in words for the list of runs in the wallet.
fn outcome(
    report: &Report,
    ended_by: Option<&Refused>,
    ended_at: Option<&str>,
) -> (Outcome, String) {
    if let Some(refused) = ended_by {
        let message = match refused {
            Refused::NoTime => "the time in the wallet was used up".to_owned(),
            Refused::DataUsedUp => {
                let step = ended_at.unwrap_or_default();
                format!("the data in the wallet ran low while `{step}` ran")
            }
            Refused::NoData { needs, left } => {
                let step = ended_at.unwrap_or_default();
                format!(
                    "too little data was left in the wallet for `{step}`: it needs {}, and {} were there",
                    in_words(*needs),
                    in_words(*left)
                )
            }
            Refused::NoRoom { left, .. } => {
                let step = ended_at.unwrap_or_default();
                format!(
                    "too little data was left in the wallet for `{step}`: nobody could weigh it, and {} were there",
                    in_words(*left)
                )
            }
            Refused::Closed | Refused::UnknownRun => "the wallet was closed".to_owned(),
            Refused::Ended => "the last day of the wallet was over".to_owned(),
            Refused::Unusable(reason) => format!("the wallet could not be used: {reason}"),
            _ => "the wallet could not be used".to_owned(),
        };
        return (Outcome::Stopped, message);
    }
    if report.ends.values().any(|end| *end == End::Stopped) {
        return (Outcome::Stopped, String::new());
    }
    let is_failed = |(_, end): &(&String, &End)| {
        matches!(end, End::Failed(..) | End::Over(..) | End::NotRun(_))
    };
    let failed: Vec<&str> = report
        .ends
        .iter()
        .filter(is_failed)
        .map(|(step, _)| &step[..])
        .collect();
    if let [step] = failed[..] {
        let why = match report.ends.get(step) {
            Some(End::Over(_, went)) => {
                let how = went.over.to_string();
                let how = how.trim_start_matches("it ").trim_end_matches('.');
                Some(format!("{step} {how}"))
            }
            Some(End::NotRun(NotRun::OverAgain { .. })) => Some(format!(
                "{step} would go over the same limit again, so it did not start"
            )),
            _ => None,
        };
        if let Some(why) = why {
            return (Outcome::Failed, why);
        }
    }
    match failed.is_empty() {
        true => (Outcome::Done, String::new()),
        false => (
            Outcome::Failed,
            format!("failed: {}", wallet::names(&failed)),
        ),
    }
}
