//! The engine's side: starts a worker, waits for it, stops it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::mem;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;

use super::{
    Answer, Drawing, Drawn, Line, Listed, Listing, Reply, Request, Showing, Spread, Spreading,
    Start, TOO_LONG, Wanted, Weighed, Writing, Written,
};
use crate::budget::after;
use crate::complexity::Work;
use crate::computer;
use crate::disk::Scale;
use crate::few::{self, Few};
use crate::limits::{Limit, Over};
use crate::minder;
use crate::parts::{Figure, Said};
use crate::run::{Counting, Engine, Failure, Job, Step, Why, Worked};
use crate::usage::{LOOK_AT_DISK, LOOK_AT_WORK, closing, has_ended, worked_by, worked_in_all};

/// The only environment variables a worker gets, so passwords and tokens that
/// happen to be set stay out of it.
const ENVIRONMENT: &[&str] = &[
    // To find DuckDB's library and add-ons.
    "PATH",
    "LD_LIBRARY_PATH",
    "DYLD_LIBRARY_PATH",
    "DYLD_FALLBACK_LIBRARY_PATH",
    "HOME",
    "USERPROFILE",
    // Windows programs do not start without these.
    "SYSTEMROOT",
    "WINDIR",
    "TEMP",
    "TMP",
];

/// Added only for jobs that read remote files, because a proxy address can hold
/// a password.
const NETWORK_ENVIRONMENT: &[&str] = &[
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "SSL_CERT_DIR",
    "SSL_CERT_FILE",
];

/// How often to look whether a worker has finished or has to stop.
const PAUSE: Duration = Duration::from_millis(5);

/// So many lines of a worker can wait. With more, it waits, or a large table that somebody
/// saves on a slow disk would fill the memory.
const WAITING: usize = 64;

/// How much longer than its limit a job may take to end by itself. While DuckDB
/// plans or waits for a server, it does not react.
const GRACE: Duration = Duration::from_millis(700);

/// How long the last words of a worker that has ended may take to reach us. Usually its output
/// closes together with it. But something else can have got hold of that, and keep it open.
const LATE: Duration = Duration::from_secs(3);

/// How often to start again when something goes wrong while weighing.
const MOST_ATTEMPTS: usize = 4;

pub struct Duck {
    program: PathBuf,
}

impl Duck {
    /// `program worker` must call `worker::main`.
    pub fn new(program: PathBuf) -> Self {
        Self { program }
    }

    /// Passes on each answer as it comes. Returns why there are no more.
    fn ask(
        &self,
        request: &Request,
        stop: &AtomicBool,
        tell: &mut dyn FnMut(usize, Reply),
    ) -> Failure {
        self.ask_and_count(request, stop, None, tell)
    }

    fn ask_and_count(
        &self,
        request: &Request,
        stop: &AtomicBool,
        counting: Option<&Counting<'_>>,
        tell: &mut dyn FnMut(usize, Reply),
    ) -> Failure {
        let end = self.hear(request, stop, counting, &mut |line| {
            if let Line::Ended(Answer { job, reply }) = line {
                tell(job, reply);
            }
        });
        end.why
    }

    /// The same, and also says when each job begins.
    fn hear(
        &self,
        request: &Request,
        stop: &AtomicBool,
        counting: Option<&Counting<'_>>,
        tell: &mut dyn FnMut(Line),
    ) -> End {
        let mut child = match self.start(
            request.uses_network(),
            counting.and_then(|counting| counting.few),
        ) {
            Ok(child) => child,
            Err(error) => {
                let why = Failure::new(format!("could not start DuckDB: {error}"));
                return End {
                    why,
                    was_killed: false,
                };
            }
        };
        let finished = talk(&mut child, request, stop, counting, tell);
        // Does nothing if the worker has already ended.
        let _ = child.kill();
        let _ = child.wait();
        let status = finished.as_ref().ok().map(|(status, _)| *status);
        let why = match finished {
            _ if stop.load(Ordering::Relaxed) => Failure::stopped(),
            Ok((status, errors)) => Failure::new(crash_message(status, &errors)),
            Err(error) => Failure::new(format!("lost contact with DuckDB: {error}")),
        };
        End {
            why,
            was_killed: status.is_some_and(was_killed),
        }
    }

    fn start(&self, network: bool, few: Option<Few>) -> io::Result<Child> {
        let extra = if network { NETWORK_ENVIRONMENT } else { &[] };
        let allowed = ENVIRONMENT
            .iter()
            .chain(extra)
            .filter_map(|name| Some((name, std::env::var_os(name)?)));
        let mut command = Command::new(&self.program);
        minder::alone(&mut command);
        command
            .arg("worker")
            .env_clear()
            .envs(allowed)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        few::start(few, || command.spawn(), |child| Some(child))
    }

    /// With the time that is left after an attempt that took this long.
    fn run_again(
        &self,
        job: &Job,
        used: Duration,
        stop: &AtomicBool,
        counting: Option<&Counting<'_>>,
    ) -> Result<(), Failure> {
        let Some(limit) = job.limits.time else {
            return self.alone(job, stop, counting);
        };
        // People know the whole limit, and not what was left of it.
        let over = Failure::over(Over::Time(limit));
        let most = limit.most.saturating_sub(used);
        if most.is_zero() {
            return Err(over);
        }
        let mut job = job.clone();
        job.limits.time = Some(Limit { most, ..limit });
        self.alone(&job, stop, counting)
            .map_err(|failure| match failure.why {
                Why::Over(Over::Time(_)) => over,
                _ => failure,
            })
    }

    fn alone(
        &self,
        job: &Job,
        stop: &AtomicBool,
        counting: Option<&Counting<'_>>,
    ) -> Result<(), Failure> {
        let mut result = None;
        let request = Request::Run(vec![job.clone()]);
        let ended = self.ask_and_count(&request, stop, counting, &mut |_, reply| {
            // One that was ended by us can still have sent another answer.
            result.get_or_insert(reply.map(|_| ()));
        });
        result.unwrap_or(Err(ended))?;
        // It can grow fast between the last look and the end.
        match too_large(job) {
            Some(over) => Err(Failure::over(over)),
            None => Ok(()),
        }
    }

    fn together(
        &self,
        jobs: &[Job],
        stop: &AtomicBool,
        counting: Option<&Counting<'_>>,
        done: &mut dyn FnMut(usize, Result<(), Failure>),
    ) {
        let mut left: BTreeSet<usize> = (0..jobs.len()).collect();
        let mut started: BTreeMap<usize, Instant> = BTreeMap::new();
        let mut used: BTreeMap<usize, Duration> = BTreeMap::new();
        self.hear(
            &Request::Run(jobs.to_vec()),
            stop,
            counting,
            &mut |line| match line {
                Line::Started(job) => {
                    started.insert(job, Instant::now());
                }
                Line::Ended(Answer { job, reply }) => {
                    if reply.as_ref().is_err_and(can_come_from_others) {
                        used.extend(started.remove(&job).map(|start| (job, start.elapsed())));
                    } else if left.remove(&job) {
                        done(job, reply.map(|_| ()));
                    }
                }
                Line::Part(_) => {}
            },
        );
        // These were still running when the process ended.
        used.extend(started.iter().map(|(job, start)| (*job, start.elapsed())));
        // Company must not make a job fail, so these get another chance. It is not
        // a reason to go further than the limit either.
        for index in left {
            let job = &jobs[index];
            let used = used.get(&index).copied().unwrap_or_default();
            let result = match stop.load(Ordering::Relaxed) {
                true => Err(Failure::stopped()),
                false => match forget(job) {
                    Ok(()) => {
                        // There, it is the first one.
                        let own = |_: &[usize], more: Worked| {
                            if let Some(counting) = counting {
                                (counting.worked)(&[index], more);
                            }
                        };
                        let own = counting.map(|Counting { few, .. }| Counting {
                            few: *few,
                            worked: &own,
                        });
                        self.run_again(job, used, stop, own.as_ref())
                    }
                    Err(error) => Err(Failure::new(format!("could not start again: {error}"))),
                },
            };
            done(index, result);
        }
    }

    /// Reads some rows of a table, and nothing else.
    pub fn peek(&self, wanted: Wanted, stop: &AtomicBool) -> Result<Start, Failure> {
        self.look(&Request::Peek(wanted), stop)
    }

    /// Reads what one layer of a chart shows.
    pub fn draw(&self, wanted: Drawing, stop: &AtomicBool) -> Result<Drawn, Failure> {
        self.look(&Request::Draw(wanted), stop)
    }

    /// Counts what a ready-made part shows.
    pub fn show(&self, wanted: Showing, stop: &AtomicBool) -> Result<Figure, Failure> {
        self.look(&Request::Show(wanted), stop)
    }

    /// Reads what else the row of one point of a part has.
    pub fn row_of(
        &self,
        wanted: Showing,
        at: (f64, f64),
        stop: &AtomicBool,
    ) -> Result<Vec<Said>, Failure> {
        self.look(&Request::Row(wanted, at), stop)
    }

    /// Reads how the values of each column are spread.
    pub fn spread(&self, wanted: Spreading, stop: &AtomicBool) -> Result<Spread, Failure> {
        self.look(&Request::Spread(wanted), stop)
    }

    /// Reads which values a column has.
    pub fn list(&self, wanted: Listing, stop: &AtomicBool) -> Result<Listed, Failure> {
        self.look(&Request::List(wanted), stop)
    }

    /// Writes out a table as text. `part` gets one part after another, and the worker waits
    /// when that takes long.
    pub fn write(
        &self,
        wanted: Writing,
        stop: &AtomicBool,
        part: &mut dyn FnMut(String),
    ) -> Result<Written, Failure> {
        self.look_and_hear(&Request::Write(wanted), stop, part)
    }

    fn look<T: DeserializeOwned>(
        &self,
        request: &Request,
        stop: &AtomicBool,
    ) -> Result<T, Failure> {
        self.look_and_hear(request, stop, &mut |_| {})
    }

    fn look_and_hear<T: DeserializeOwned>(
        &self,
        request: &Request,
        stop: &AtomicBool,
        part: &mut dyn FnMut(String),
    ) -> Result<T, Failure> {
        let mut result = None;
        let ended = self.hear(request, stop, None, &mut |line| match line {
            Line::Part(text) => part(text),
            Line::Ended(Answer { reply, .. }) => {
                result.get_or_insert(reply);
            }
            Line::Started(_) => {}
        });
        let is_gone = result.is_none();
        let answer = read_answer(result.unwrap_or(Err(ended.why)));
        answer.map_err(|failure| {
            let is_engine = is_gone || can_come_from_others(&failure);
            match failure.why {
                Why::Mistake if is_engine => Failure {
                    why: Why::Engine,
                    ..failure
                },
                _ => failure,
            }
        })
    }

    /// Like `weigh`, and also says which columns each step reads and gives. A mistake
    /// in the SQL comes with its place.
    pub fn weigh_and_describe(
        &self,
        steps: &[Step],
        stop: &AtomicBool,
    ) -> Vec<Result<Weighed, Failure>> {
        let mut all: Vec<Option<Result<Weighed, Failure>>> = vec![None; steps.len()];
        let mut one_by_one = false;
        for _ in 0..MOST_ATTEMPTS {
            // Those that failed have an answer already. The others are needed
            // again, because later ones read them.
            let failed = |place: &Option<_>| matches!(place, Some(Err(_)));
            let asked: Vec<usize> = (0..steps.len())
                .filter(|step| !failed(&all[*step]))
                .collect();
            let request = Request::Weigh {
                steps: asked.iter().map(|step| steps[*step].clone()).collect(),
                one_by_one,
            };
            let mut said_why = false;
            let mut started: BTreeSet<usize> = BTreeSet::new();
            let ended = self.hear(&request, stop, None, &mut |line| match line {
                Line::Started(position) => started.extend(asked.get(position)),
                Line::Ended(Answer { job, reply }) => {
                    said_why = reply.as_ref().is_err_and(|why| why.message == TOO_LONG);
                    if let Some(step) = asked.get(job) {
                        all[*step] = Some(read_answer(reply));
                    }
                }
                Line::Part(_) => {}
            });
            let Some(first) = all.iter().position(Option::is_none) else {
                break;
            };
            if stop.load(Ordering::Relaxed) {
                break;
            }
            if ended.was_killed {
                // Trying one of these again could fill the memory again. If there is none, it
                // was a file that they need.
                started.retain(|step| all[*step].is_none());
                for (step, answer) in all.iter_mut().enumerate() {
                    if answer.is_none() && (started.is_empty() || started.contains(&step)) {
                        *answer = Some(Err(ended.why.clone()));
                    }
                }
                continue;
            }
            // It ended because of a step that takes too long, or because of one
            // of those it worked on. Which one shows when they take turns.
            if !said_why && one_by_one {
                all[first] = Some(Err(ended.why));
            }
            one_by_one |= !said_why;
        }
        let missing = || Err(Failure::new("DuckDB ended too often to find out"));
        all.into_iter()
            .map(|weighed| weighed.unwrap_or_else(missing))
            .collect()
    }
}

/// Reads what a worker sent as JSON.
fn read_answer<T: DeserializeOwned>(reply: Reply) -> Result<T, Failure> {
    let answer = serde_json::from_str(&reply?.unwrap_or_default());
    answer.map_err(|error| Failure::new(format!("DuckDB gave no answer: {error}")))
}

impl Engine for Duck {
    fn run(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure> {
        self.alone(job, stop, None)
    }

    fn run_together(
        &self,
        jobs: &[Job],
        stop: &AtomicBool,
        done: &mut dyn FnMut(usize, Result<(), Failure>),
    ) {
        self.together(jobs, stop, None, done);
    }

    fn run_and_count(
        &self,
        jobs: &[Job],
        stop: &AtomicBool,
        counting: &Counting<'_>,
        done: &mut dyn FnMut(usize, Result<(), Failure>),
    ) {
        match jobs {
            [job] => done(0, self.alone(job, stop, Some(counting))),
            jobs => self.together(jobs, stop, Some(counting), done),
        }
    }

    fn remote_version(&self, address: &str, stop: &AtomicBool) -> Reply {
        let mut result = None;
        let request = Request::RemoteVersion(address.to_owned());
        let ended = self.ask(&request, stop, &mut |_, reply| result = Some(reply));
        result.unwrap_or(Err(ended))
    }

    fn weigh(&self, steps: &[Step], stop: &AtomicBool) -> Vec<Result<Work, Failure>> {
        let weighed = self.weigh_and_describe(steps, stop).into_iter();
        weighed
            .map(|weighed| weighed.map(|weighed| weighed.work))
            .collect()
    }
}

/// Whether another job in the same DuckDB can be the reason. All of them share
/// its memory, and after a serious error it refuses to do anything more.
fn can_come_from_others(failure: &Failure) -> bool {
    let kinds = ["out of memory error", "fatal error", "internal error"];
    let message = failure.message.to_lowercase();
    kinds.iter().any(|kind| message.starts_with(kind))
}

/// Deletes what an attempt left behind. DuckDB would go on with the result, and
/// what did not fit in memory can fill the disk.
fn forget(job: &Job) -> io::Result<()> {
    let deleted = [
        fs::remove_file(&job.output),
        fs::remove_file(log_of(&job.output)),
        fs::remove_dir_all(&job.spill),
    ];
    let is_real = |error: &io::Error| error.kind() != io::ErrorKind::NotFound;
    match deleted.into_iter().filter_map(Result::err).find(is_real) {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// Where DuckDB writes first.
fn log_of(output: &Path) -> PathBuf {
    let mut log = output.to_owned().into_os_string();
    log.push(".wal");
    log.into()
}

/// The limit for the disk, if a job wrote more than that.
fn too_large(job: &Job) -> Option<Over> {
    let limit = job.limits.disk?;
    let places = [&job.output, &log_of(&job.output), &job.spill];
    // DuckDB never closes a folder, so what cannot be read is not there.
    let weigh = |place: &PathBuf| Scale::default().weigh(place, &mut |_| Ok(()));
    let bytes: u64 = places.iter().map(|place| weigh(place).unwrap_or(0)).sum();
    (bytes > limit.most).then_some(Over::Disk(limit))
}

/// The limit for what has to stay free on the disk, if it is no longer free.
fn too_full(job: &Job) -> Option<Over> {
    let limit = job.limits.room?;
    let room = computer::room(job.output.parent()?)?;
    (room < limit.most).then_some(Over::Room(limit))
}

/// The jobs of a request that are running, and since when.
struct Running<'a> {
    jobs: &'a [Job],
    started: Vec<Option<Instant>>,
    looked_at_disk: Instant,
}

impl<'a> Running<'a> {
    /// Their places.
    fn places(&self) -> Vec<usize> {
        let started = self.started.iter().enumerate();
        let running = started.filter_map(|(job, started)| started.is_some().then_some(job));
        running.collect()
    }

    fn new(request: &'a Request) -> Self {
        let jobs = match request {
            Request::Run(jobs) => &jobs[..],
            _ => &[],
        };
        Self {
            jobs,
            started: vec![None; jobs.len()],
            looked_at_disk: Instant::now(),
        }
    }

    fn set(&mut self, job: usize, started: Option<Instant>) {
        if let Some(place) = self.started.get_mut(job) {
            *place = started;
        }
    }

    /// The jobs that went over a limit and did not end by themselves.
    fn over(&mut self) -> Vec<(usize, Over)> {
        let look_at_disk = self.looked_at_disk.elapsed() > LOOK_AT_DISK;
        if look_at_disk {
            self.looked_at_disk = Instant::now();
        }
        let jobs = self.jobs.iter().zip(&self.started).enumerate();
        let over = jobs.filter_map(|(index, (job, started))| {
            let started = started.as_ref()?;
            let limit = job.limits.time;
            let time = limit
                .filter(|limit| started.elapsed() > limit.most.saturating_add(GRACE))
                .map(Over::Time);
            let disk = || {
                look_at_disk
                    .then(|| too_large(job).or_else(|| too_full(job)))
                    .flatten()
            };
            Some((index, time.or_else(disk)?))
        });
        over.collect()
    }
}

/// Tells how much a worker did since it began with its first job. Starting DuckDB is no
/// work of a step.
struct Clock<'a> {
    worked: &'a (dyn Fn(&[usize], Worked) + Sync),
    /// How long it had worked when that was told.
    told: Option<Duration>,
    next: Instant,
    /// The last jobs that ran.
    last: Vec<usize>,
}

impl Clock<'_> {
    fn look(&mut self, child: &Child, running: &Running<'_>) {
        let started = Instant::now();
        let Some(all) = worked_by(child) else {
            return;
        };
        let more = all.saturating_sub(self.told.unwrap_or(all));
        self.told = Some(all);
        let pause = after(started, LOOK_AT_WORK).saturating_duration_since(started);
        let running = running.places();
        // Between two jobs and after the last one, it still does something for that one.
        if !running.is_empty() {
            self.last = running;
        }
        if !self.last.is_empty() {
            let closing = closing(child);
            (self.worked)(&self.last, Worked { more, closing });
        }
        // Paying can take a while on a busy disk. That is no reason to look less often.
        self.next = Instant::now() + pause;
    }

    /// Closing DuckDB and clearing its memory is work for the last jobs. After a large one,
    /// that is as much as a small query.
    fn end(self, child: &mut Child) {
        let all = worked_in_all(child);
        if self.last.is_empty() {
            return;
        }
        let told = self.told.unwrap_or_default();
        let more = all.map_or(Duration::ZERO, |all| all.saturating_sub(told));
        let closing = Duration::ZERO;
        (self.worked)(&self.last, Worked { more, closing });
    }

    fn look_in_time(&mut self, child: &Child, running: &Running<'_>) {
        if self.told.is_some() && Instant::now() >= self.next {
            self.look(child, running);
        }
    }
}

/// Returns how the worker ended and its error output.
fn talk(
    child: &mut Child,
    request: &Request,
    stop: &AtomicBool,
    counting: Option<&Counting<'_>>,
    tell: &mut dyn FnMut(Line),
) -> io::Result<(ExitStatus, Vec<u8>)> {
    // Kept open until the end: a worker whose standard input closes knows that
    // the engine is gone, and ends itself.
    let mut input = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let output = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let errors = Errors::read(child.stderr.take());
    let (send, answers) = mpsc::sync_channel(WAITING);
    let waits = Arc::new(AtomicBool::new(true));
    let is_waiting = Arc::clone(&waits);
    thread::spawn(move || {
        let mut lines = BufReader::new(output).lines();
        while let Some(Ok(line)) = lines.next() {
            // Reading a long answer as JSON can take a while on a busy computer.
            waits.store(false, Ordering::Relaxed);
            // One that is cut off counts as no answer.
            let answer = serde_json::from_str::<Line>(&line);
            if answer.is_ok_and(|answer| send.send(answer).is_err()) {
                break;
            }
            waits.store(true, Ordering::Relaxed);
        }
    });

    let mut line = serde_json::to_vec(request)?;
    line.push(b'\n');
    // If the worker died at once, its exit status says more than this error.
    let _ = input.write_all(&line);

    let mut running = Running::new(request);
    let mut clock = counting.map(|counting| Clock {
        worked: counting.worked,
        told: None,
        next: Instant::now(),
        last: Vec::new(),
    });
    let mut is_gone = false;
    let mut quiet_since: Option<Instant> = None;
    loop {
        match answers.recv_timeout(PAUSE) {
            Ok(line) => {
                quiet_since = None;
                // Both before others begin and before this one is forgotten.
                if let Some(clock) = &mut clock {
                    clock.look(child, &running);
                }
                match &line {
                    Line::Started(job) => running.set(*job, Some(Instant::now())),
                    Line::Ended(answer) => running.set(answer.job, None),
                    // They can come without a pause.
                    Line::Part(_) if stop.load(Ordering::Relaxed) => child.kill()?,
                    Line::Part(_) => {}
                }
                tell(line);
            }
            Err(RecvTimeoutError::Timeout) => {
                if let Some(clock) = &mut clock {
                    clock.look_in_time(child, &running);
                }
                // Not asked again, because its number can soon belong to another program.
                is_gone = is_gone || has_ended(child);
                if is_gone {
                    if !is_waiting.load(Ordering::Relaxed) {
                        quiet_since = None;
                    } else if quiet_since.get_or_insert_with(Instant::now).elapsed() >= LATE {
                        break;
                    }
                    // No limit is for one that does nothing any more.
                    continue;
                }
                // First, because looking at the disk can take a while.
                if stop.load(Ordering::Relaxed) {
                    child.kill()?;
                }
                let over = running.over();
                if !over.is_empty() {
                    // First, because whoever hears it deletes the files. Others in
                    // this process get another one.
                    child.kill()?;
                    if let Some(clock) = clock.take() {
                        clock.end(child);
                    }
                    child.wait()?;
                    is_gone = true;
                }
                for (job, over) in over {
                    running.set(job, None);
                    let reply = Err(Failure::over(over));
                    tell(Line::Ended(Answer { job, reply }));
                }
            }
            // The worker closed its output, so it has ended or is about to.
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    if let Some(clock) = clock {
        clock.end(child);
    }
    let status = child.wait()?;
    let end = quiet_since.unwrap_or_else(Instant::now) + LATE;
    Ok((status, errors.until(end)))
}

/// What a worker writes as errors.
struct Errors {
    so_far: Arc<Mutex<Vec<u8>>>,
    /// Closes when there are no more.
    more: Receiver<()>,
}

impl Errors {
    /// Reads on another thread, because a full pipe would block the worker.
    fn read(stream: Option<impl Read + Send + 'static>) -> Self {
        let so_far = Arc::new(Mutex::default());
        let all: Arc<Mutex<Vec<u8>>> = Arc::clone(&so_far);
        let (open, more) = mpsc::channel();
        thread::spawn(move || {
            let _open = open;
            let Some(mut stream) = stream else { return };
            let mut piece = [0; 4096];
            loop {
                match stream.read(&mut piece) {
                    Ok(0) => break,
                    Ok(size) => lock(&all).extend_from_slice(&piece[..size]),
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
        });
        Self { so_far, more }
    }

    /// All of it, or what has come until then.
    fn until(self, end: Instant) -> Vec<u8> {
        let left = end.saturating_duration_since(Instant::now());
        let _ = self.more.recv_timeout(left);
        mem::take(&mut *lock(&self.so_far))
    }
}

fn lock(bytes: &Mutex<Vec<u8>>) -> MutexGuard<'_, Vec<u8>> {
    bytes.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why a worker gives no more answers.
struct End {
    why: Failure,
    was_killed: bool,
}

/// Whether the system ended a worker, or it gave up itself, as they do without memory.
fn was_killed(status: ExitStatus) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        const KILL: i32 = nix::sys::signal::Signal::SIGKILL as i32;
        const ABORT: i32 = nix::sys::signal::Signal::SIGABRT as i32;
        matches!(status.signal(), Some(KILL | ABORT))
    }
    #[cfg(not(unix))]
    {
        // Windows gives no reason, so each step gets its turn alone.
        let _ = status;
        false
    }
}

fn crash_message(status: ExitStatus, errors: &[u8]) -> String {
    let errors = String::from_utf8_lossy(errors);
    match errors.lines().rfind(|line| !line.trim().is_empty()) {
        Some(last) => format!("DuckDB ended unexpectedly ({status}): {}", last.trim()),
        None => format!("DuckDB ended unexpectedly ({status})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Limits;
    #[cfg(unix)]
    use crate::limits::SetBy;
    use crate::run::Format;

    /// A shell script instead of a worker.
    #[cfg(unix)]
    fn stand_in(folder: &Path, script: &str) -> Duck {
        use std::os::unix::fs::PermissionsExt;
        let program = folder.join("worker");
        fs::write(&program, format!("#!/bin/sh\nread -r line\n{script}")).expect("write");
        fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).expect("allow");
        Duck::new(program)
    }

    #[cfg(unix)]
    fn text(line: &Line) -> String {
        serde_json::to_string(line).expect("text")
    }

    fn job(folder: &Path, sql: &str, limits: Limits) -> Job {
        Job {
            step: None,
            helps: None,
            sql: sql.to_owned(),
            inputs: Vec::new(),
            steps: Vec::new(),
            output: folder.join("result"),
            format: Format::DuckDb,
            spill: folder.join("spill"),
            sharing: 1,
            limits,
        }
    }

    #[cfg(unix)]
    fn nothing() -> Weighed {
        use super::super::Shape;
        use crate::complexity::Basis;
        Weighed {
            work: Work::default(),
            inputs: Vec::new(),
            gives: Shape {
                columns: Vec::new(),
                rows: 0.0,
                basis: Basis::Counted,
            },
        }
    }

    #[cfg(unix)]
    fn named(name: &str) -> Step {
        Step {
            name: name.to_owned(),
            sql: String::new(),
            inputs: Vec::new(),
            is_saved: false,
        }
    }

    /// Stands in for a worker in which one step breaks DuckDB. Several steps at
    /// the same time get no answer then.
    #[cfg(unix)]
    #[test]
    fn a_crash_costs_only_the_step_that_caused_it() {
        let folder = tempfile::tempdir().expect("folder");
        let work = serde_json::to_string(&nothing()).expect("text");
        let answer = |job| {
            let reply = Ok(Some(work.clone()));
            text(&Line::Ended(Answer { job, reply }))
        };
        let script = format!(
            "case $line in
                 *breaks*'\"one_by_one\":false'*) exit 3 ;;
             esac
             echo '{}'
             case $line in *breaks*) exit 3 ;; esac
             echo '{}'",
            answer(0),
            answer(1)
        );
        let steps = ["first", "breaks", "last"].map(named);
        let all = stand_in(folder.path(), &script).weigh(&steps, &AtomicBool::new(false));
        let known: Vec<bool> = all.iter().map(Result::is_ok).collect();
        assert_eq!(known, [true, false, true], "{all:?}");
    }

    /// On macOS, something that starts at the same moment as a worker can get its output too, and
    /// keep it open for as long as we live. Here, that is something that the worker starts.
    #[cfg(unix)]
    #[test]
    fn a_worker_has_ended_also_if_somebody_else_keeps_its_output() {
        let folder = tempfile::tempdir().expect("folder");
        let work = serde_json::to_string(&nothing()).expect("text");
        let reply = Ok(Some(work));
        let script = format!(
            "echo '{}'\nsleep 30 &\n",
            text(&Line::Ended(Answer { job: 0, reply }))
        );
        let began = Instant::now();
        let keep_going = AtomicBool::new(false);
        let all = stand_in(folder.path(), &script).weigh(&["one"].map(named), &keep_going);
        assert!(all[0].is_ok(), "{all:?}");
        assert!(began.elapsed() < Duration::from_secs(15), "it waited");

        let duck = stand_in(folder.path(), "sleep 30 &\nwait\n");
        let stop = AtomicBool::new(false);
        let began = Instant::now();
        let all = thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(500));
                stop.store(true, Ordering::Relaxed);
            });
            duck.weigh(&["one"].map(named), &stop)
        });
        assert!(all[0].is_err(), "{all:?}");
        assert!(began.elapsed() < Duration::from_secs(15), "it waited");
    }

    /// While we wait for the last words of a worker that crashed, no time limit ends its job.
    #[cfg(unix)]
    #[test]
    fn a_crash_does_not_become_a_limit() {
        let folder = tempfile::tempdir().expect("folder");
        let time = Limit {
            most: Duration::from_secs(1),
            set_by: SetBy::User,
        };
        let limits = Limits {
            time: Some(time),
            ..Limits::default()
        };
        let duck = stand_in(folder.path(), "sleep 30 &\nexit 3\n");
        let job = job(folder.path(), "SELECT 1", limits);
        let failure = duck.run(&job, &AtomicBool::new(false)).expect_err("crash");
        assert!(!matches!(failure.why, Why::Over(_)), "{failure:?}");
        assert!(failure.message.contains("unexpectedly"), "{failure:?}");
    }

    /// The system kills a worker that fills the memory. Asking for the same again would fill
    /// it again.
    #[cfg(unix)]
    #[test]
    fn a_step_that_was_worked_on_when_the_worker_was_killed_is_not_tried_again() {
        let folder = tempfile::tempdir().expect("folder");
        let work = serde_json::to_string(&nothing()).expect("text");
        let ended = |job| {
            text(&Line::Ended(Answer {
                job,
                reply: Ok(Some(work.clone())),
            }))
        };
        let script = format!(
            "case $line in
                 *huge*) echo again >> '{}'; echo '{}'; echo '{}'; echo '{}'; kill -9 $$ ;;
             esac
             echo '{}'; echo '{}'",
            folder.path().join("starts").display(),
            text(&Line::Started(0)),
            ended(0),
            text(&Line::Started(1)),
            ended(0),
            ended(1),
        );
        let steps = ["first", "huge", "last"].map(named);
        let all = stand_in(folder.path(), &script).weigh(&steps, &AtomicBool::new(false));
        let known: Vec<bool> = all.iter().map(Result::is_ok).collect();
        assert_eq!(known, [true, false, true], "{all:?}");
        let starts = fs::read_to_string(folder.path().join("starts")).expect("read");
        assert_eq!(starts, "again\n");
    }

    #[test]
    fn a_second_attempt_finds_nothing_of_the_first() {
        let folder = tempfile::tempdir().expect("folder");
        let job = job(folder.path(), "", Limits::default());
        forget(&job).expect("there may be nothing");
        fs::write(&job.output, "half").expect("write");
        fs::write(folder.path().join("result.wal"), "half").expect("write");
        fs::create_dir(&job.spill).expect("create");
        fs::write(job.spill.join("block"), "large").expect("write");
        forget(&job).expect("delete");
        assert_eq!(fs::read_dir(&folder).expect("folder").count(), 0);
    }

    /// Stands in for a DuckDB that does not react, as while it waits for a
    /// server. The second job did nothing wrong, and gets a process of its own.
    #[cfg(unix)]
    #[test]
    fn a_job_that_does_not_react_is_ended_and_does_not_start_again() {
        let folder = tempfile::tempdir().expect("folder");
        let done = Line::Ended(Answer {
            job: 0,
            reply: Ok(None),
        });
        let script = format!(
            "echo '{}'
             case $line in
                 *endless*) echo again >> '{}'; exec sleep 60 ;;
             esac
             echo '{}'",
            text(&Line::Started(0)),
            folder.path().join("starts").display(),
            text(&done)
        );
        let limits = Limits::new(SetBy::User, Some(Duration::from_millis(200)), None, None);
        let job = |sql, limits| job(folder.path(), sql, limits);
        let jobs = [job("endless", limits), job("quick", Limits::default())];
        let mut ended = Vec::new();
        let stop = AtomicBool::new(false);
        stand_in(folder.path(), &script).run_together(&jobs, &stop, &mut |job, result| {
            ended.push((job, result.map_err(|failure| failure.why)));
        });
        let over = Over::Time(limits.time.expect("a limit"));
        assert_eq!(ended, [(0, Err(Why::Over(over))), (1, Ok(()))]);
        let starts = fs::read_to_string(folder.path().join("starts")).expect("read");
        assert_eq!(starts, "again\n");
    }

    /// Who hears that a step is over deletes its files. Windows does not delete
    /// one that is still open.
    #[cfg(unix)]
    #[test]
    fn a_job_is_over_only_when_its_process_is_gone() {
        let folder = tempfile::tempdir().expect("folder");
        let place = folder.path().join("number");
        let script = format!(
            "echo $$ > '{}'\necho '{}'\nexec sleep 60",
            place.display(),
            text(&Line::Started(0)),
        );
        let limits = Limits::new(SetBy::User, Some(Duration::from_millis(200)), None, None);
        let jobs = [job(folder.path(), "endless", limits)];
        let mut is_running = None;
        let stop = AtomicBool::new(false);
        stand_in(folder.path(), &script).run_together(&jobs, &stop, &mut |_, _| {
            let number = fs::read_to_string(&place).expect("read");
            let number = nix::unistd::Pid::from_raw(number.trim().parse().expect("a number"));
            is_running = Some(nix::sys::signal::kill(number, None).is_ok());
        });
        assert_eq!(is_running, Some(false));
    }

    /// The second step breaks the process of both after a second. The first one
    /// then has the rest of its time, and hangs.
    #[cfg(unix)]
    #[test]
    fn the_time_before_a_crash_of_others_counts() {
        let folder = tempfile::tempdir().expect("folder");
        let asked = folder.path().join("asked");
        let script = format!(
            "printf '%s\\n' \"$line\" >> '{}'\necho '{}'\n\
             case $line in *breaks*) echo '{}'; sleep 1; exit 3 ;; esac\nexec sleep 60",
            asked.display(),
            text(&Line::Started(0)),
            text(&Line::Started(1)),
        );
        let limits = Limits::new(SetBy::Project, Some(Duration::from_secs(2)), None, None);
        let jobs = [
            job(folder.path(), "endless", limits),
            job(folder.path(), "breaks", Limits::default()),
        ];
        let mut ended = BTreeMap::new();
        let stop = AtomicBool::new(false);
        stand_in(folder.path(), &script).run_together(&jobs, &stop, &mut |job, result| {
            ended.insert(job, result.map_err(|failure| failure.why));
        });
        let asked = fs::read_to_string(asked).expect("read");
        let Ok(Request::Run(again)) = serde_json::from_str(asked.lines().nth(1).expect("again"))
        else {
            panic!("{asked}");
        };
        let left = again[0].limits.time.expect("a limit").most;
        // About one of the two seconds. The process counts its second a bit earlier.
        assert!(left <= Duration::from_millis(1500), "{left:?}");
        // People hear the limit that they know.
        let over = Over::Time(limits.time.expect("a limit"));
        assert_eq!(ended[&0], Err(Why::Over(over)));
    }
}
