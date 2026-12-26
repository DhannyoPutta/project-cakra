//! The wallet: how much an agent may still run in one project. The user fills it,
//! and every run takes from it. Nothing ever comes back.
//!
//! It is a SQLite file in the user's own folder, so that several programs can take
//! from it at the same time and a crash cannot leave half a change. This file
//! knows what is in there, and nothing else does.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rusqlite::{
    Connection, ErrorCode, OpenFlags, OptionalExtension, Row, Transaction, TransactionBehavior,
    params,
};

use crate::binding;
use crate::ledger::{Computer, Outcome};

/// The folder for all wallets, in the user's own folder.
const FOLDER: &str = "wallets";

/// Raise this when `TABLES` changes.
const VERSION: i64 = 3;

/// Data is in bytes, time in microseconds, and moments in milliseconds since 1970.
/// The last wallet is the one that counts.
const TABLES: &str = "
    CREATE TABLE wallets (
        number INTEGER PRIMARY KEY,
        code TEXT NOT NULL,  -- also in the project
        opened INTEGER NOT NULL,
        ends INTEGER NOT NULL,
        seen INTEGER NOT NULL,  -- the latest moment at which someone looked
        closed INTEGER NOT NULL CHECK (closed IN (0, 1)),
        data INTEGER NOT NULL CHECK (data >= 0),
        data_used INTEGER NOT NULL CHECK (data_used >= 0),
        time INTEGER NOT NULL CHECK (time >= 0),
        time_used INTEGER NOT NULL CHECK (time_used >= 0)
    ) STRICT;
    CREATE TABLE runs (
        number INTEGER PRIMARY KEY,
        id TEXT NOT NULL UNIQUE,
        wallet INTEGER NOT NULL,
        started INTEGER NOT NULL,
        branch TEXT NOT NULL,
        steps TEXT NOT NULL,
        on_sample INTEGER NOT NULL CHECK (on_sample IN (0, 1)),
        data INTEGER NOT NULL CHECK (data >= 0),
        time INTEGER NOT NULL CHECK (time >= 0),
        ended TEXT,
        message TEXT NOT NULL
    ) STRICT;
";

/// A run sets aside this part of what is left or less, so that others can still start. But
/// always enough for one processor.
const PART_OF_LEFT: u64 = 4;
/// And at most this part of the whole wallet, or nothing unknown could run in a small one.
const PART_OF_ALL: u64 = 3;

/// How many runs to remember. An agent could ask again and again.
const MOST_RUNS: i64 = 1000;

/// The longest text to keep, in characters. Some come from an agent.
const LONGEST: usize = 200;

/// How long to wait for others that use the wallet. Long, because each of them
/// waits for the disk, and a step stops if this is over.
const PATIENCE: Duration = Duration::from_secs(60);
/// Short, because one that asks again and again leaves only small gaps.
const PAUSE: Duration = Duration::from_millis(1);

const ENDS: &[(Ended, &str)] = &[
    (Ended::Refused, "refused"),
    (Ended::Run(Outcome::Done), "done"),
    (Ended::Run(Outcome::Failed), "failed"),
    (Ended::Run(Outcome::Stopped), "stopped"),
];

/// What the user puts in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// How many bytes all runs together may go through.
    pub data: u64,
    /// How long steps may run. Two at the same time use twice as much.
    pub time: Duration,
    pub ends: SystemTime,
}

/// What something can do before we can end it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Room {
    /// The work of one processor, in bytes.
    pub one: u64,
    /// How many processors there are.
    pub processors: usize,
    /// What also has to be left when it starts, but is not set aside. Otherwise a query that
    /// does a little more than its price is ended halfway, and has paid for nothing.
    pub spare: u64,
}

impl Room {
    fn one(self) -> u64 {
        self.one.max(1)
    }

    /// What has to be there for one processor.
    fn least(self) -> u64 {
        self.one().saturating_add(self.spare)
    }
}

/// See `Wallet::hold`.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Held {
    pub data: u64,
    /// How many processors that pays for.
    pub processors: usize,
}

/// What a run is for. Only for the user to read.
#[derive(Debug, Clone, Copy)]
pub struct Work<'a> {
    pub branch: &'a str,
    pub steps: &'a str,
    pub on_sample: bool,
}

/// A run that got its data. Other programs can go on with it, too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunId(pub String);

/// Why a wallet does not give anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The user never opened one for this project.
    Missing,
    /// It was for another project that was in the same place.
    OtherProject,
    Closed,
    /// Its last day is over.
    Ended,
    /// Nobody can tell what is left.
    Damaged,
    /// Only a newer Cakrawala understands it.
    Newer,
    NoData {
        needs: u64,
        left: u64,
    },
    /// Nobody can be sure what a step needs, and there is no room for what it could do before
    /// it is ended. `needs` is that room, with the data that is known.
    NoRoom {
        needs: u64,
        left: u64,
    },
    /// A step that runs did more than anyone knew before, and what is left is not enough
    /// to let it go on, see `Wallet::hold`.
    DataUsedUp,
    NoTime,
    /// There is no such run, or it has ended.
    UnknownRun,
    /// No wallet can have these limits. With the reason.
    BadLimits(&'static str),
    /// It cannot be read or written now.
    Unusable(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Open,
    Closed,
    Ended,
}

#[derive(Debug, Clone)]
pub struct State {
    pub standing: Standing,
    pub limits: Limits,
    /// Can be more than the limit, if a run went through more than expected.
    pub data_used: u64,
    pub time_used: Duration,
    /// The newest first.
    pub runs: Vec<PastRun>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PastRun {
    pub started: SystemTime,
    pub branch: String,
    pub steps: String,
    pub on_sample: bool,
    /// What it took. What it asked for, if that was refused.
    pub data: u64,
    pub time: Duration,
    /// Nothing while it runs, and also if it was killed.
    pub ended: Option<Ended>,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// It never started, because too little was left.
    Refused,
    Run(Outcome),
}

/// The wallet of one project, whether it is there or not. Every question looks in
/// the file again, because others use it at the same time.
pub struct Wallet {
    home: PathBuf,
    project: PathBuf,
    file: PathBuf,
    clock: fn() -> SystemTime,
}

/// A row of `wallets`.
struct Current {
    number: i64,
    code: String,
    ends: i64,
    seen: i64,
    is_closed: bool,
    data: i64,
    data_used: i64,
    time: i64,
    time_used: i64,
}

impl Current {
    fn standing(&self) -> Standing {
        match (self.is_closed, self.seen >= self.ends) {
            (true, _) => Standing::Closed,
            (false, true) => Standing::Ended,
            (false, false) => Standing::Open,
        }
    }

    fn must_be_open(&self) -> Result<(), Refused> {
        match self.standing() {
            Standing::Open => Ok(()),
            Standing::Closed => Err(Refused::Closed),
            Standing::Ended => Err(Refused::Ended),
        }
    }

    /// Never below zero, because a run can use more than it took at first.
    fn data_left(&self) -> i64 {
        self.data.saturating_sub(self.data_used).max(0)
    }

    /// This much data, if it is there.
    fn price(&self, data: u64) -> Result<i64, Refused> {
        let left = self.data_left();
        let price = i64::try_from(data).ok().filter(|price| *price <= left);
        price.ok_or(Refused::NoData {
            needs: data,
            left: left.unsigned_abs(),
        })
    }

    /// The data of a run that begins, with what is set aside for it. If that is not there,
    /// the refusal says all that has to be there, so that filling it up helps.
    fn price_and_room(
        &self,
        data: u64,
        room: Option<Room>,
    ) -> Result<(i64, Option<Held>), Refused> {
        let price = self.price(data).map_err(|refused| match (refused, room) {
            (Refused::NoData { needs, left }, Some(room)) => Refused::NoData {
                needs: needs.saturating_add(room.least()),
                left,
            },
            (refused, _) => refused,
        })?;
        let held = room.map(|room| self.room(room, price)).transpose()?;
        let all = price.saturating_add_unsigned(held.map_or(0, |held| held.data));
        Ok((all, held))
    }

    /// What to set aside when this much was taken, see `Wallet::hold`.
    fn room(&self, room: Room, taken: i64) -> Result<Held, Refused> {
        let left = self.data_left().saturating_sub(taken).unsigned_abs();
        let one = room.one();
        let processors = u64::try_from(room.processors).unwrap_or(u64::MAX).max(1);
        let count = (left / PART_OF_LEFT / one).clamp(1, processors);
        let most = (self.data.unsigned_abs() / PART_OF_ALL).max(1);
        let held = one.saturating_mul(count).min(most);
        if held.saturating_add(room.spare.min(most)) > left {
            // Not what a small wallet gets by with, because a larger one sets more aside.
            return Err(Refused::NoRoom {
                needs: room.least().saturating_add(taken.unsigned_abs()),
                left: self.data_left().unsigned_abs(),
            });
        }
        Ok(Held {
            data: held,
            processors: usize::try_from(count).unwrap_or(room.processors),
        })
    }

    /// Takes this much, and says what is left.
    fn use_up(&self, change: &Transaction<'_>, data: i64) -> Result<u64, Refused> {
        add(change, "data_used", self.number, self.data_used, data)?;
        Ok(self.data_left().saturating_sub(data).max(0).unsigned_abs())
    }

    fn time_left(&self) -> i64 {
        self.time.saturating_sub(self.time_used).max(0)
    }
}

impl Wallet {
    /// `home` is a folder that belongs to the user, as for the approvals. For a
    /// branch, this needs the folder of the project itself.
    pub fn new(home: &Path, project_folder: &Path) -> io::Result<Self> {
        let name = binding::place(project_folder)?;
        Ok(Self {
            home: home.to_owned(),
            project: project_folder.to_owned(),
            file: home.join(FOLDER).join(format!("{name}.db")),
            clock: SystemTime::now,
        })
    }

    /// This computer, for the same user.
    pub(crate) fn computer(&self) -> io::Result<Computer> {
        Computer::this(&self.home)
    }

    /// Opens a wallet, or changes the limits of the open one. What was used from
    /// that stays used. Only for the user: nothing that an agent can reach may
    /// call this.
    pub fn fill(&self, limits: &Limits) -> Result<(), Refused> {
        let data = i64::try_from(limits.data);
        let data = data.map_err(|_| Refused::BadLimits("that is more data than anyone has"))?;
        let time = i64::try_from(limits.time.as_micros());
        let time = time.map_err(|_| Refused::BadLimits("that is too much time"))?;
        let now = millis((self.clock)());
        let ends = millis(limits.ends);
        if ends <= now {
            return Err(Refused::BadLimits("it would end before it starts"));
        }

        fs::create_dir_all(self.home.join(FOLDER)).map_err(unusable)?;
        // Also for the code of the project. If two could settle it at the same time,
        // each would open a wallet that the other makes useless.
        let _alone = self.lock()?;
        let known = match self.read_all() {
            Ok(current) => Some(current.code),
            Err(Refused::Missing | Refused::Damaged) => None,
            // For a newer one, the project keeps its code.
            Err(refused) => return Err(refused),
        };
        let is_there = known.is_some();
        let code = binding::settle_with(&self.home, &self.project, || Ok(known));
        let code = code.map_err(unusable)?;
        let mut db = match is_there {
            true => self.connect()?,
            false => self.start_over()?,
        };
        let change = begin(&mut db)?;
        let before = match current(&change) {
            // A new one has none yet.
            Err(rusqlite::Error::QueryReturnedNoRows) => None,
            before => Some(before.map_err(refused)?),
        };
        let open = before.filter(|before| {
            let is_over = before.seen.max(now) >= before.ends;
            before.code == code && !before.is_closed && !is_over
        });
        match open {
            Some(open) => change.execute(
                "UPDATE wallets SET data = ?, time = ?, ends = ?, seen = ? WHERE number = ?",
                params![data, time, ends, now, open.number],
            ),
            None => change.execute(
                "INSERT INTO wallets
                     (code, opened, ends, seen, closed, data, data_used, time, time_used)
                 VALUES (?, ?, ?, ?, 0, ?, 0, ?, 0)",
                params![code, now, ends, now, data, time],
            ),
        }
        .and_then(|_| change.commit())
        .map_err(refused)
    }

    /// What is in it, also if it is closed or has ended.
    pub fn state(&self) -> Result<State, Refused> {
        self.change(|change, now| {
            Ok(State {
                standing: now.standing(),
                limits: Limits {
                    data: now.data.unsigned_abs(),
                    time: micros(now.time),
                    ends: moment(now.ends),
                },
                data_used: now.data_used.unsigned_abs(),
                time_used: micros(now.time_used),
                runs: past_runs(change, now.number)?,
            })
        })
    }

    /// Whether a run could start at all, before anyone looks at what it needs. Without
    /// data that is still so, because not every step costs some.
    pub fn may_start(&self) -> Result<(), Refused> {
        self.change(|_, now| {
            now.must_be_open()?;
            match now.time_left() {
                0 => Err(Refused::NoTime),
                _ => Ok(()),
            }
        })
    }

    /// Whether `take_and_hold` would give this much now, and why not.
    pub(crate) fn would_give(&self, data: u64, room: Option<Room>) -> Result<(), Refused> {
        self.change(|_, now| now.price_and_room(data, room).map(|_| ()))
    }

    /// Takes the data for a run, before it starts. All of it or nothing.
    pub fn take(&self, work: &Work<'_>, data: u64) -> Result<RunId, Refused> {
        self.take_and_hold(work, data, None).map(|(run, ..)| run)
    }

    /// The same, and also sets something aside, see `hold`. Says what is left after that.
    pub(crate) fn take_and_hold(
        &self,
        work: &Work<'_>,
        data: u64,
        room: Option<Room>,
    ) -> Result<(RunId, Option<Held>, u64), Refused> {
        self.change(|change, now| {
            now.must_be_open()?;
            let answer = match now.time_left() {
                0 => Err(Refused::NoTime),
                _ => now.price_and_room(data, room),
            };
            let run = RunId(binding::random());
            let ended = answer.is_err().then_some(word(Ended::Refused));
            change
                .execute(
                    "INSERT INTO runs
                         (id, wallet, started, branch, steps, on_sample, data, time, ended, message)
                     VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?, '')",
                    params![
                        run.0,
                        now.number,
                        now.seen,
                        cut(work.branch),
                        cut(work.steps),
                        work.on_sample,
                        match &answer {
                            Ok((all, _)) => *all,
                            Err(Refused::NoData { needs, .. } | Refused::NoRoom { needs, .. }) => {
                                as_stored(*needs)
                            }
                            Err(_) => as_stored(data),
                        },
                        ended,
                    ],
                )
                .map_err(refused)?;
            // Those that were refused go first. Otherwise someone who asks again and
            // again could hide what a run took. One that still runs has to be found later.
            change
                .execute(
                    "DELETE FROM runs WHERE number IN (
                         SELECT number FROM runs WHERE ended IS NOT NULL
                         ORDER BY ended = 'refused' DESC, number
                         LIMIT max(0, (SELECT count(*) FROM runs) - ?))",
                    [MOST_RUNS],
                )
                .map_err(refused)?;
            let (all, held) = answer?;
            Ok((run, held, now.use_up(change, all)?))
        })
    }

    /// Takes more data for a run that goes on, if something in it could not be
    /// weighed before. All of it or nothing.
    pub fn take_more(&self, run: &RunId, data: u64) -> Result<(), Refused> {
        self.settle(run, data).map(|_| ())
    }

    /// The same for what a run did beyond its price. Also says what is left after that.
    pub(crate) fn settle(&self, run: &RunId, data: u64) -> Result<u64, Refused> {
        self.take_somehow(run, |now| Ok((now.price(data)?, ())))
            .map(|((), left)| left)
    }

    /// Sets data aside for a run in which something can do more than anyone knows. Between
    /// two looks at that, it goes on. What it can do in that time has to be in the wallet,
    /// also if another run takes all the rest. `finish` gives back what was not needed.
    ///
    /// With little left, it gets only few processors, so that this is little too. Also says
    /// what is left after that.
    pub(crate) fn hold(&self, run: &RunId, room: Room) -> Result<(Held, u64), Refused> {
        self.take_somehow(run, |now| {
            let held = now.room(room, 0)?;
            let data = as_stored(held.data);
            Ok((data, held))
        })
    }

    /// `price` says how much data that is, and what to answer. Also says what is left.
    fn take_somehow<T>(
        &self,
        run: &RunId,
        price: impl FnOnce(&Current) -> Result<(i64, T), Refused>,
    ) -> Result<(T, u64), Refused> {
        self.change(|change, now| {
            now.must_be_open()?;
            let Running { number, wallet, .. } = running(change, run)?;
            if wallet != now.number {
                return Err(Refused::Closed);
            }
            let (price, answer) = price(now)?;
            let left = now.use_up(change, price)?;
            change
                .execute(
                    "UPDATE runs SET data = min(data, ?1 - ?2) + ?2 WHERE number = ?3",
                    params![i64::MAX, price, number],
                )
                .map_err(refused)?;
            Ok((answer, left))
        })
    }

    /// Takes time for a step that runs, best before it uses it. Gives less if less
    /// is left, and refuses when nothing is. The step has to stop then.
    pub fn take_time(&self, run: &RunId, time: Duration) -> Result<Duration, Refused> {
        self.change(|change, now| {
            now.must_be_open()?;
            let Running { number, wallet, .. } = running(change, run)?;
            // The user closed the wallet of this run, and opened another one since.
            if wallet != now.number {
                return Err(Refused::Closed);
            }
            // Upwards, because many tiny pieces would otherwise be free.
            let asked = time.as_nanos().div_ceil(1000);
            let given = i64::try_from(asked)
                .unwrap_or(i64::MAX)
                .min(now.time_left());
            if now.time_left() == 0 {
                return Err(Refused::NoTime);
            }
            add(change, "time_used", now.number, now.time_used, given)?;
            change
                .execute(
                    "UPDATE runs SET time = min(time, ?1 - ?2) + ?2 WHERE number = ?3",
                    params![i64::MAX, given, number],
                )
                .map_err(refused)?;
            Ok(micros(given))
        })
    }

    /// Notes how a run ended, also after the wallet was closed. If it went through
    /// more `data` than it took, the rest is taken now, even if that is more than
    /// there is. If it was less, nothing comes back.
    pub fn finish(
        &self,
        run: &RunId,
        outcome: Outcome,
        message: &str,
        data: Option<u64>,
    ) -> Result<(), Refused> {
        self.finish_and_release(run, outcome, message, data, 0)
            .map(|_| ())
    }

    /// The same, for a run that has set aside `held`, see `hold`. What it did beyond its price
    /// is in `data`. Returns what the run took in the end.
    pub(crate) fn finish_and_release(
        &self,
        run: &RunId,
        outcome: Outcome,
        message: &str,
        data: Option<u64>,
        held: u64,
    ) -> Result<u64, Refused> {
        self.change(|change, _| {
            let run = running(change, run)?;
            let paid = run.taken.saturating_sub_unsigned(held).max(0);
            let used = data.map_or(0, as_stored);
            let used = used.max(paid);
            let more = used - run.taken;
            add(change, "data_used", run.wallet, run.wallet_used, more)?;
            change
                .execute(
                    "UPDATE runs SET data = ?, ended = ?, message = ? WHERE number = ?",
                    params![used, word(Ended::Run(outcome)), cut(message), run.number],
                )
                .map(|_| used.unsigned_abs())
                .map_err(refused)
        })
    }

    /// Ends it now. Every step that still runs stops when it asks for more time.
    pub fn close(&self) -> Result<(), Refused> {
        let closed = self.change(|change, now| {
            change
                .execute(
                    "UPDATE wallets SET closed = 1 WHERE number = ?",
                    [now.number],
                )
                .map_err(refused)?;
            // One whose runs cannot be read stays damaged when it is closed.
            past_runs(change, now.number).map(|_| ())
        });
        if closed != Err(Refused::Damaged) {
            return closed;
        }
        // One of an older version is like that for us, but a server from then can still take
        // from it. Without the file, nobody can.
        let _alone = self.lock()?;
        match self.read_all() {
            Err(Refused::Damaged) => self.remove(),
            _ => Err(Refused::Damaged),
        }
    }

    /// Does something with the wallet that no other program can come between.
    fn change<T>(
        &self,
        act: impl FnOnce(&Transaction<'_>, &Current) -> Result<T, Refused>,
    ) -> Result<T, Refused> {
        if !self.file.exists() {
            return Err(Refused::Missing);
        }
        let _alone = self.lock()?;
        let mut db = self.connect()?;
        let change = begin(&mut db)?;
        let mut now = current(&change).map_err(refused)?;
        let code = binding::code(&self.project).map_err(unusable)?;
        if code.as_ref() != Some(&now.code) {
            return Err(Refused::OtherProject);
        }
        // A clock that was set back does not open a wallet again.
        now.seen = now.seen.max(millis((self.clock)()));
        change
            .execute(
                "UPDATE wallets SET seen = ? WHERE number = ?",
                [now.seen, now.number],
            )
            .map_err(refused)?;
        let answer = act(&change, &now);
        // Also after most refusals, because the user can read about them. After
        // these, SQLite goes back to what was there before.
        if !matches!(answer, Err(Refused::Damaged | Refused::Unusable(_))) {
            change.commit().map_err(refused)?;
        }
        answer
    }

    fn connect(&self) -> Result<Connection, Refused> {
        if !self.file.exists() {
            return Err(Refused::Missing);
        }
        // Without this flag, SQLite would make a new file.
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        prepared(Connection::open_with_flags(&self.file, flags))
    }

    /// The last wallet in the file, whoever it is for.
    fn look(&self) -> Result<Current, Refused> {
        if !self.file.exists() {
            return Err(Refused::Missing);
        }
        let _alone = self.lock()?;
        self.read()
    }

    /// The same for one that has the lock already.
    fn read(&self) -> Result<Current, Refused> {
        let mut db = self.connect()?;
        current(&begin(&mut db)?).map_err(refused)
    }

    /// The same, if its runs can be read too. Otherwise nobody can look at it.
    fn read_all(&self) -> Result<Current, Refused> {
        let mut db = self.connect()?;
        let change = begin(&mut db)?;
        let current = current(&change).map_err(refused)?;
        past_runs(&change, current.number)?;
        Ok(current)
    }

    /// Makes an empty file with the tables. The caller has it alone.
    fn start_over(&self) -> Result<Connection, Refused> {
        self.remove()?;
        let mut db = prepared(Connection::open(&self.file))?;
        let change = db.transaction().map_err(refused)?;
        change
            .execute_batch(TABLES)
            .and_then(|()| change.pragma_update(None, "user_version", VERSION))
            .and_then(|()| change.commit())
            .map_err(refused)?;
        Ok(db)
    }

    /// The caller has it alone.
    fn remove(&self) -> Result<(), Refused> {
        // SQLite would take what an older file left for a part of the new one.
        for end in ["-journal", "-wal", "-shm", ""] {
            let mut path = self.file.clone().into_os_string();
            path.push(end);
            match fs::remove_file(path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    return Err(unusable(error));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Everyone who uses the file holds this lock. Otherwise one could take from the
    /// old file while another takes from the new one. Nobody shares it: agents that
    /// ask all the time would leave no gap, and keep the user out. It costs no
    /// time, because SQLite lets in only one at a time anyway. Held until the file
    /// is dropped.
    fn lock(&self) -> Result<File, Refused> {
        // Whoever is next holds this one. Someone who asks again and again has to wait here too,
        // with the same chance as the others.
        let start = Instant::now();
        let _next = self.lock_of("next", start)?;
        self.lock_of("lock", start)
    }

    fn lock_of(&self, end: &str, start: Instant) -> Result<File, Refused> {
        let mut options = File::options();
        options.write(true).create(true).truncate(false);
        let file = options
            .open(self.file.with_extension(end))
            .map_err(unusable)?;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(TryLockError::WouldBlock) if start.elapsed() < PATIENCE => {
                    thread::sleep(PAUSE);
                }
                Err(error) => return Err(unusable(error.into())),
            }
        }
    }
}

/// The code of the project that the wallet in this place is for.
pub(crate) fn code(home: &Path, project_folder: &Path) -> io::Result<Option<String>> {
    match Wallet::new(home, project_folder)?.look() {
        Ok(current) => Ok(Some(current.code)),
        Err(Refused::Unusable(reason)) => Err(io::Error::other(reason)),
        // The code is in there, but only the newer one can read it.
        Err(Refused::Newer) => Err(io::Error::other(
            "a newer Cakrawala made the wallet of this project; update this one",
        )),
        Err(_) => Ok(None),
    }
}

/// What every connection to the file needs.
fn prepared(db: rusqlite::Result<Connection>) -> Result<Connection, Refused> {
    let db = db.map_err(refused)?;
    db.busy_timeout(PATIENCE).map_err(refused)?;
    // A change is over when SQLite deletes its journal. With less than `extra`,
    // that can still be undone by a power cut, and what was taken comes back.
    db.pragma_update(None, "synchronous", "extra")
        .map_err(refused)?;
    Ok(db)
}

/// Starts a change that others have to wait for, and checks that the file is ours.
fn begin(db: &mut Connection) -> Result<Transaction<'_>, Refused> {
    let change = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(refused)?;
    let version: i64 = change
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(refused)?;
    if version > VERSION {
        return Err(Refused::Newer);
    }
    let whole: String = change
        .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
        .map_err(refused)?;
    let ours = Connection::open_in_memory()
        .and_then(|ours| ours.execute_batch(TABLES).and_then(|()| schema(&ours)));
    if version != VERSION
        || whole != "ok"
        || schema(&change).map_err(refused)? != ours.map_err(refused)?
    {
        return Err(Refused::Damaged);
    }
    Ok(change)
}

/// The text that made every table, and whatever else is in there.
fn schema(db: &Connection) -> rusqlite::Result<String> {
    let find = "SELECT coalesce(group_concat(sql, ';' ORDER BY name), '') FROM sqlite_schema";
    db.query_row(find, [], |row| row.get(0))
}

fn current(change: &Transaction<'_>) -> rusqlite::Result<Current> {
    let find = "SELECT number, code, ends, seen, closed, data, data_used, time, time_used
                FROM wallets ORDER BY number DESC LIMIT 1";
    change.query_row(find, [], |row| {
        Ok(Current {
            number: row.get(0)?,
            code: row.get(1)?,
            ends: row.get(2)?,
            seen: row.get(3)?,
            is_closed: row.get(4)?,
            data: amount(row, 5)?,
            data_used: amount(row, 6)?,
            time: amount(row, 7)?,
            time_used: amount(row, 8)?,
        })
    })
}

/// A run that has not ended.
struct Running {
    number: i64,
    /// The wallet that it took from, with all that was used.
    wallet: i64,
    wallet_used: i64,
    /// The data that it took.
    taken: i64,
}

fn running(change: &Transaction<'_>, run: &RunId) -> Result<Running, Refused> {
    let find = "SELECT runs.number, wallet, data_used, runs.data
                FROM runs JOIN wallets ON wallets.number = wallet
                WHERE id = ? AND ended IS NULL";
    let found = change.query_row(find, [&run.0], |row| {
        Ok(Running {
            number: row.get(0)?,
            wallet: row.get(1)?,
            wallet_used: amount(row, 2)?,
            taken: amount(row, 3)?,
        })
    });
    let found = found.optional().map_err(refused)?;
    found.ok_or(Refused::UnknownRun)
}

fn as_stored(data: u64) -> i64 {
    i64::try_from(data).unwrap_or(i64::MAX)
}

/// Adds to what is used. `column` is one of ours.
fn add(
    change: &Transaction<'_>,
    column: &str,
    wallet: i64,
    used: i64,
    more: i64,
) -> Result<(), Refused> {
    let used = used.saturating_add(more);
    let update = format!("UPDATE wallets SET {column} = ? WHERE number = ?");
    let done = change.execute(&update, [used, wallet]).map(|_| ());
    done.map_err(refused)
}

/// All runs of a wallet, the newest first.
fn past_runs(change: &Transaction<'_>, wallet: i64) -> Result<Vec<PastRun>, Refused> {
    let find = "SELECT started, branch, steps, on_sample, data, time, ended, message
                FROM runs WHERE wallet = ? ORDER BY number DESC";
    let mut runs = change.prepare(find).map_err(refused)?;
    let runs = runs.query_map([wallet], past_run).map_err(refused)?;
    runs.collect::<Result<_, _>>().map_err(refused)
}

fn past_run(row: &Row<'_>) -> rusqlite::Result<PastRun> {
    let ended: Option<String> = row.get(6)?;
    let ended = ended.map(|word| {
        let found = ENDS.iter().find(|(_, name)| *name == word);
        found.map(|(ended, _)| *ended).ok_or(NOT_OURS)
    });
    Ok(PastRun {
        started: moment(row.get(0)?),
        branch: row.get(1)?,
        steps: row.get(2)?,
        on_sample: row.get(3)?,
        data: amount(row, 4)?.unsigned_abs(),
        time: micros(amount(row, 5)?),
        ended: ended.transpose()?,
        message: row.get(7)?,
    })
}

/// Stands for a value that we never write.
const NOT_OURS: rusqlite::Error = rusqlite::Error::InvalidQuery;

/// An amount below zero would give something back.
fn amount(row: &Row<'_>, column: usize) -> rusqlite::Result<i64> {
    let amount: i64 = row.get(column)?;
    match amount < 0 {
        true => Err(NOT_OURS),
        false => Ok(amount),
    }
}

fn word(ended: Ended) -> &'static str {
    let found = ENDS.iter().find(|(known, _)| *known == ended);
    found.map_or("failed", |(_, word)| *word)
}

fn cut(text: &str) -> String {
    text.chars().take(LONGEST).collect()
}

/// The names of steps for `Work::steps` or a message. If not all of them fit, whole ones
/// are left out and counted.
pub(crate) fn names(all: &[&str]) -> String {
    let most = LONGEST - 40;
    let mut shown = String::new();
    for (place, name) in all.iter().enumerate() {
        // Without the first one, nobody knows what this is about.
        if place > 0 && shown.chars().count() + name.chars().count() > most {
            return format!("{shown} and {} more", all.len() - place);
        }
        if place > 0 {
            shown += ", ";
        }
        shown.extend(name.chars().take(most));
        if name.chars().count() > most {
            shown.push('\u{2026}');
        }
    }
    shown
}

fn millis(moment: SystemTime) -> i64 {
    let since = moment.duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

fn moment(millis: i64) -> SystemTime {
    let since = Duration::from_millis(millis.max(0).unsigned_abs());
    UNIX_EPOCH.checked_add(since).unwrap_or(UNIX_EPOCH)
}

fn micros(amount: i64) -> Duration {
    Duration::from_micros(amount.max(0).unsigned_abs())
}

fn unusable(error: io::Error) -> Refused {
    Refused::Unusable(error.to_string())
}

/// What a problem of SQLite means. Whatever it is, nothing is taken.
fn refused(error: rusqlite::Error) -> Refused {
    use rusqlite::Error::{
        FromSqlConversionFailure, IntegralValueOutOfRange, InvalidColumnType, InvalidQuery,
        QueryReturnedNoRows,
    };
    let is_broken = match &error {
        FromSqlConversionFailure(..)
        | IntegralValueOutOfRange(..)
        | InvalidColumnType(..)
        | InvalidQuery
        | QueryReturnedNoRows => true,
        error => matches!(
            error.sqlite_error_code(),
            Some(
                ErrorCode::DatabaseCorrupt
                    | ErrorCode::NotADatabase
                    | ErrorCode::ConstraintViolation
            )
        ),
    };
    match is_broken {
        true => Refused::Damaged,
        false => Refused::Unusable(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: Duration = Duration::from_secs(86_400);
    const WORK: Work<'_> = Work {
        branch: "a",
        steps: "x",
        on_sample: false,
    };

    fn today() -> SystemTime {
        UNIX_EPOCH + 20_000 * DAY
    }

    #[test]
    fn a_clock_that_jumps_does_not_refill_it() {
        let folder = tempfile::tempdir().expect("folder");
        let home = folder.path().join("home");
        let mut wallet = Wallet::new(&home, folder.path()).expect("a project");
        wallet.clock = today;
        let limits = Limits {
            data: 10,
            time: DAY,
            ends: today() + DAY,
        };
        wallet.fill(&limits).expect("filled");
        wallet.take(&WORK, 6).expect("enough");

        wallet.clock = || today() - 30 * DAY;
        let refused = wallet.take(&WORK, 6);
        assert_eq!(refused, Err(Refused::NoData { needs: 6, left: 4 }));
        wallet.take(&WORK, 1).expect("enough");
        // The user can still change it, and that is no refill either.
        wallet.fill(&limits).expect("changed");
        assert_eq!(wallet.state().expect("a wallet").data_used, 7);

        wallet.clock = || today() + DAY;
        assert_eq!(wallet.take(&WORK, 1), Err(Refused::Ended));
        wallet.clock = || today() - 30 * DAY;
        assert_eq!(wallet.take(&WORK, 1), Err(Refused::Ended));
        let state = wallet.state().expect("a wallet");
        assert_eq!((state.standing, state.data_used), (Standing::Ended, 7));
    }

    #[test]
    fn a_smaller_wallet_gives_nothing_back_for_what_was_paid() {
        let folder = tempfile::tempdir().expect("folder");
        let wallet = Wallet::new(&folder.path().join("home"), folder.path()).expect("a project");
        let fill = |data| {
            let ends = SystemTime::now() + DAY;
            let time = DAY;
            wallet.fill(&Limits { data, time, ends }).expect("filled");
        };
        fill(1000);
        let room = Room {
            one: 10,
            processors: 1,
            spare: 0,
        };
        let (run, held, left) = wallet.take_and_hold(&WORK, 20, Some(room)).expect("enough");
        let held = held.expect("set aside").data;
        assert_eq!((held, left), (10, 970));
        assert_eq!(wallet.settle(&run, 60), Ok(910));
        fill(100);
        let refused = Err(Refused::NoData {
            needs: 30,
            left: 10,
        });
        assert_eq!(wallet.settle(&run, 30), refused);

        // Less than what it paid on the way, and what was set aside comes back.
        let paid = wallet.finish_and_release(&run, Outcome::Done, "", Some(50), held);
        assert_eq!(paid, Ok(20 + 60));
        assert_eq!(wallet.state().expect("a wallet").data_used, 20 + 60);
    }

    /// Otherwise the list says that a run needed 80 while 90 were left.
    #[test]
    fn a_refused_run_is_listed_with_all_that_it_needed() {
        let folder = tempfile::tempdir().expect("folder");
        let wallet = Wallet::new(&folder.path().join("home"), folder.path()).expect("a project");
        let limits = Limits {
            data: 90,
            time: DAY,
            ends: SystemTime::now() + DAY,
        };
        wallet.fill(&limits).expect("filled");
        let room = Room {
            one: 5,
            processors: 1,
            spare: 7,
        };
        let refused = wallet.take_and_hold(&WORK, 80, Some(room)).err();
        let (needs, left) = (92, 90);
        assert_eq!(refused, Some(Refused::NoRoom { needs, left }));
        assert_eq!(wallet.state().expect("a wallet").runs[0].data, needs);
    }

    /// Whoever fills the wallet with what a refusal says is not refused again.
    #[test]
    fn a_refusal_says_all_that_is_needed() {
        let folder = tempfile::tempdir().expect("folder");
        let wallet = Wallet::new(&folder.path().join("home"), folder.path()).expect("a project");
        let fill = |data| {
            let ends = SystemTime::now() + DAY;
            wallet
                .fill(&Limits {
                    data,
                    time: DAY,
                    ends,
                })
                .expect("filled");
        };
        let room = Room {
            one: 50,
            processors: 4,
            spare: 30,
        };
        // The price alone is too much, or only the room, in a small wallet or a larger one.
        for (price, there) in [(10, 5), (10, 20), (1000, 900), (1000, 1010)] {
            fill(there);
            let refused = wallet.take_and_hold(&WORK, price, Some(room)).err();
            let Some(Refused::NoData { needs, .. } | Refused::NoRoom { needs, .. }) = refused
            else {
                panic!("{refused:?} for {price} with {there}");
            };
            assert_eq!(needs, price + 80);
            assert_eq!(wallet.state().expect("a wallet").runs[0].data, needs);
            assert_eq!(wallet.would_give(price, Some(room)).err(), refused);
            fill(needs);
            let given = wallet.take_and_hold(&WORK, price, Some(room));
            assert!(given.is_ok(), "{given:?} for {price} with {needs}");
            wallet.close().expect("closed");
        }
    }

    /// A server that runs since before an update can still read a wallet that we cannot, so
    /// closing it has to stop that server too.
    #[test]
    fn a_wallet_of_another_version_can_be_closed() {
        let folder = tempfile::tempdir().expect("folder");
        let wallet = Wallet::new(&folder.path().join("home"), folder.path()).expect("a project");
        let limits = Limits {
            data: 1000,
            time: DAY,
            ends: SystemTime::now() + DAY,
        };
        wallet.fill(&limits).expect("filled");
        let db = Connection::open(&wallet.file).expect("open");
        db.pragma_update(None, "user_version", VERSION - 1)
            .expect("as if it was older");
        drop(db);
        assert_eq!(wallet.take(&WORK, 1), Err(Refused::Damaged));
        assert_eq!(wallet.close(), Ok(()));
        assert!(!wallet.file.exists());
        assert_eq!(wallet.take(&WORK, 1), Err(Refused::Missing));
        assert_eq!(wallet.close(), Err(Refused::Missing));
    }

    /// Nobody can cut the power in a test, so this looks at the setting. 3 is
    /// `extra`.
    #[test]
    fn every_change_waits_until_the_disk_has_it() {
        let folder = tempfile::tempdir().expect("folder");
        let wallet = Wallet::new(&folder.path().join("home"), folder.path()).expect("a project");
        fs::create_dir_all(wallet.home.join(FOLDER)).expect("folder");
        for db in [wallet.start_over(), wallet.connect()] {
            let db = db.expect("a wallet");
            let set: i64 = db
                .pragma_query_value(None, "synchronous", |row| row.get(0))
                .expect("set");
            assert_eq!(set, 3);
        }
    }

    /// Someone asks again and again for more than there is, so that what a run took is
    /// not in the list any more.
    #[test]
    fn a_refused_run_pushes_no_other_one_out() {
        let folder = tempfile::tempdir().expect("folder");
        let wallet = Wallet::new(&folder.path().join("home"), folder.path()).expect("a project");
        let limits = Limits {
            data: 3,
            time: DAY,
            ends: SystemTime::now() + DAY,
        };
        wallet.fill(&limits).expect("filled");
        let running = wallet.take(&WORK, 1).expect("enough");
        let dear = wallet.take(&WORK, 1).expect("enough");
        wallet
            .finish(&dear, Outcome::Done, "dear", None)
            .expect("known");
        wallet.take(&WORK, 5).expect_err("too much");
        let many = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 1500)
             INSERT INTO runs (id, wallet, started, branch, steps, on_sample, data, time, ended, message)
             SELECT 'x' || i, wallet, started, branch, steps, on_sample, data, time, ended, message
             FROM runs, n WHERE number = 3";
        let db = Connection::open(&wallet.file).expect("open");
        db.execute(many, []).expect("as if there were many");
        wallet.take(&WORK, 5).expect_err("too much");
        let runs = wallet.state().expect("a wallet").runs;
        assert_eq!(runs.len(), 1000);
        assert_eq!(runs[998].message, "dear");

        // Without those that were refused, the oldest goes.
        db.execute("UPDATE runs SET ended = 'done' WHERE ended = 'refused'", [])
            .expect("as if there were many");
        wallet.take(&WORK, 1).expect("enough");
        let runs = wallet.state().expect("a wallet").runs;
        assert_eq!(runs.len(), 1000);
        assert!(runs.iter().all(|run| run.message != "dear"));
        // One that still runs is found later.
        wallet
            .finish(&running, Outcome::Done, "", None)
            .expect("known");
    }
}
