//! Opens the file of the ledger. Makes it if it is not there, brings an older
//! one to our version, and moves a damaged one aside.

use std::fs::{self, File, TryLockError};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use rusqlite::{Connection, OpenFlags};

use crate::store::Store;

pub const FILE: &str = "ledger.db";

/// What a run says about a ledger that only a newer Cakrawala understands.
const NEWER: &str = "`.cakrawala/ledger.db` was written by a newer Cakrawala. \
                     Update this one to use it";

/// What a run says if it cannot move a damaged ledger.
const USED: &str = "the ledger is damaged, and another Cakrawala still uses it. \
                    Try again when that one has ended";

/// The name of the file that `lock` needs.
const LOCK: &str = "ledger.lock";

/// How long to wait for another Cakrawala that is writing.
const PATIENCE: Duration = Duration::from_secs(10);

/// How long to wait for one that moves the ledger, or may only have looked.
const SHORTLY: Duration = Duration::from_secs(3);
const PAUSE: Duration = Duration::from_millis(20);

/// A damaged ledger larger than this is found only when it is read, because
/// looking at every page takes about a second for each GB.
const CHECKED: i64 = 100_000_000;

/// The most memory that SQLite may take. A ledger that came with the project
/// can say that a small value is huge.
const MEMORY: i64 = 64 << 20;

/// What made each version out of the one before, starting with an empty file.
/// Ledgers made by these exist, so they never change. New tables or columns
/// come as one more entry.
const VERSIONS: &[&str] = &[
    "
    CREATE TABLE runs (
        id INTEGER PRIMARY KEY,
        node TEXT NOT NULL,
        key TEXT NOT NULL,
        started INTEGER NOT NULL,  -- milliseconds since 1970
        seconds REAL NOT NULL,
        outcome TEXT NOT NULL,
        message TEXT NOT NULL,
        packages TEXT,
        given INTEGER NOT NULL  -- whether data came from `--in`
    );
    CREATE INDEX runs_by_node ON runs (node, key);
    -- The files that a run with `for_each` worked on.
    CREATE TABLE items (run INTEGER NOT NULL, key TEXT NOT NULL);
    CREATE INDEX items_by_run ON items (run);
    -- What each step used the last time, without data from `--in`.
    CREATE TABLE used (node TEXT PRIMARY KEY, key TEXT NOT NULL);
    CREATE TABLE recipes (key TEXT PRIMARY KEY, recipe TEXT NOT NULL);
",
    "
    -- What a step really used, with one row for each run, or for each file of a
    -- run with `for_each`. Times are in microseconds.
    CREATE TABLE measured (
        node TEXT NOT NULL,
        made_of TEXT NOT NULL,  -- a hash of code, settings and packages
        computer TEXT NOT NULL,
        run INTEGER NOT NULL,
        file TEXT NOT NULL,  -- the key of the file, or empty
        ended TEXT NOT NULL,
        rows_in INTEGER,
        values_in INTEGER,
        bytes_in INTEGER,
        rows_out INTEGER,
        bytes_out INTEGER,
        took INTEGER,
        processor INTEGER,
        starting INTEGER,
        memory INTEGER,
        expected INTEGER,
        per_gb INTEGER NOT NULL,
        seal TEXT NOT NULL,  -- only this computer can make it
        PRIMARY KEY (node, made_of, computer, run, file)
    ) STRICT, WITHOUT ROWID;
",
    // The part of `starting` that a Python step took to read its input tables. Empty for
    // what was measured before.
    "
    ALTER TABLE measured ADD COLUMN reading INTEGER;
",
    // What the project was then: the name of a file in `history/projects/`. Empty for what
    // ran before, in a branch, or when it could not be kept.
    "
    ALTER TABLE runs ADD COLUMN project TEXT;
",
    // Which steps ran together, and what every other step had at that time. Runs from before
    // are put together by their times: a step starts right after another one ends.
    "
    CREATE TABLE past (
        id INTEGER PRIMARY KEY,
        project TEXT NOT NULL,
        started INTEGER NOT NULL,
        seconds REAL,  -- empty while it goes on, or if it broke off
        grade TEXT,
        given INTEGER NOT NULL,
        star INTEGER NOT NULL,
        before INTEGER  -- nothing ran, and this one was brought back right after
    );
    CREATE TABLE past_steps (
        past INTEGER NOT NULL,
        node TEXT NOT NULL,
        key TEXT NOT NULL,
        how TEXT NOT NULL,
        more TEXT NOT NULL,
        PRIMARY KEY (past, node)
    ) STRICT, WITHOUT ROWID;
    ALTER TABLE runs ADD COLUMN past INTEGER;
    CREATE INDEX runs_by_past ON runs (past, node);
    WITH timed AS (
        SELECT id, project, started, lag(project) OVER (ORDER BY id) AS last,
               max(started + seconds * 1000) OVER
                   (ORDER BY id ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING) AS ended
        FROM runs WHERE project IS NOT NULL
    ), numbered AS (
        SELECT id, sum(project IS NOT last OR started > ended + 5000) OVER (ORDER BY id) AS past
        FROM timed
    )
    UPDATE runs SET past = numbered.past FROM numbered WHERE numbered.id = runs.id;
    INSERT INTO past
        SELECT past, min(project), min(started),
               (max(started + seconds * 1000) - min(started)) / 1000, NULL, max(given), 0, NULL
        FROM runs WHERE past IS NOT NULL GROUP BY past;
    INSERT INTO past_steps
        SELECT id, node, key, 'earlier', '' FROM (
            SELECT past.id AS id, runs.node AS node, runs.key AS key, max(runs.id)
            FROM past JOIN runs ON runs.outcome = 'done' AND NOT runs.given
                AND runs.id < (SELECT min(first.id) FROM runs AS first WHERE first.past = past.id)
            WHERE NOT EXISTS (SELECT 1 FROM runs AS own
                              WHERE own.past = past.id AND own.node = runs.node)
            GROUP BY past.id, runs.node);
",
];

/// How the names of the files end that SQLite puts next to a database.
///
/// Only SQLite may open the database itself: on Linux and macOS, closing it once
/// ends every lock that this program has on it.
const SIDE_FILES: [&str; 3] = ["-journal", "-wal", "-shm"];

/// How a journal of SQLite starts. One also ends with it if it names another
/// file, which happens only when several databases change together.
const JOURNAL_MARK: [u8; 8] = [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];

/// The ledger, if it can be used, and what the user should know about it.
pub(super) struct Opened {
    pub db: Option<Connection>,
    pub notice: Option<String>,
    /// Keeps others from moving the database. Has to be dropped after it.
    pub in_use: Option<File>,
}

impl Opened {
    fn unusable(notice: &str) -> Self {
        Self {
            db: None,
            notice: Some(notice.to_owned()),
            in_use: None,
        }
    }
}

pub(super) fn open(store: &Store) -> io::Result<Opened> {
    let path = store.own_file(FILE)?;
    for file in SIDE_FILES.map(|end| format!("{FILE}{end}")) {
        // SQLite writes here too, and would follow a link.
        refuse_foreign(&store.own_file(&file)?)?;
    }
    match open_or_repair(store, &path) {
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(Opened::unusable(USED)),
        opened => opened,
    }
}

fn open_or_repair(store: &Store, path: &Path) -> io::Result<Opened> {
    let start = Instant::now();
    let mut notice = None;
    loop {
        let in_use = lock(store, File::try_lock_shared)?;
        let found = stamp(path);
        match at(path) {
            Ok(Some(db)) => {
                return Ok(Opened {
                    db: Some(db),
                    notice,
                    in_use: Some(in_use),
                });
            }
            Ok(None) => return Ok(Opened::unusable(NEWER)),
            Err(error) if is_broken(&error) && notice.is_none() => {}
            Err(error) => return Err(io::Error::other(error)),
        }
        drop(in_use);
        // Another Cakrawala may have found the same, and made a new one by now. It
        // can use that one for hours, so this does not wait for it to end. Only
        // for a while, because the damaged one can also change again and again.
        let is_new = || stamp(path) != found && start.elapsed() < PATIENCE;
        let Some(_alone) = lock_unless(store, File::try_lock, is_new)? else {
            continue;
        };
        if at(path).is_err_and(|error| is_broken(&error)) {
            let aside = move_aside(store)?;
            notice = Some(format!(
                "the ledger was damaged, so a new one was started. \
                 The old one is now `.cakrawala/{aside}`"
            ));
        }
    }
}

/// Opens it, and brings it to our version. `None` if it is a newer one.
fn at(path: &Path) -> rusqlite::Result<Option<Connection>> {
    if is_newer(path) {
        return Ok(None);
    }
    let mut db = Connection::open(path)?;
    guard(&db)?;
    // Another Cakrawala may be doing the same. If this is interrupted, SQLite
    // goes back to what was there before.
    let change = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let version = version(&change)?;
    let Ok(version) = usize::try_from(version) else {
        return Err(rusqlite::Error::InvalidQuery);
    };
    if version > VERSIONS.len() {
        return Ok(None);
    }
    let (before, after) = VERSIONS.split_at(version);
    // One that came with the project could also have triggers.
    if schema(&change)? != schema_of(before)? || !is_whole(&change)? {
        return Err(rusqlite::Error::InvalidQuery);
    }
    if !after.is_empty() {
        change.execute_batch(&after.concat())?;
        // The number is small, and SQLite stores it as this type.
        change.pragma_update(None, "user_version", VERSIONS.len() as i64)?;
    }
    change.commit()?;
    // From here on, at most the last run is forgotten if the power fails.
    db.pragma_update(None, "synchronous", "normal")?;
    Ok(Some(db))
}

/// It could have come with the project, so nothing in it may run code or take
/// all the memory.
fn guard(db: &Connection) -> rusqlite::Result<()> {
    db.busy_timeout(PATIENCE)?;
    db.pragma_update(None, "trusted_schema", false)?;
    // This one answers with a row.
    db.query_row(
        &format!("PRAGMA hard_heap_limit = {MEMORY}"),
        [],
        |_| Ok(()),
    )
}

/// Looks without being able to write, because opening some databases in the
/// usual way already changes them. Problems show later.
fn is_newer(path: &Path) -> bool {
    let newer = || -> rusqlite::Result<bool> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        guard(&db)?;
        Ok(version(&db)? > VERSIONS.len() as i64)
    };
    newer().unwrap_or(false)
}

fn version(db: &Connection) -> rusqlite::Result<i64> {
    db.pragma_query_value(None, "user_version", |row| row.get(0))
}

/// Whether every page is as SQLite left it.
fn is_whole(db: &Connection) -> rusqlite::Result<bool> {
    let size = |name| db.pragma_query_value(None, name, |row| row.get::<_, i64>(0));
    if size("page_count")?.saturating_mul(size("page_size")?) > CHECKED {
        return Ok(true);
    }
    let found: String = db.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    Ok(found == "ok")
}

/// The files that SQLite puts next to a database, and then the database.
fn files(name: &str) -> impl Iterator<Item = String> {
    let ends = SIDE_FILES.into_iter().chain([""]);
    ends.map(move |end| format!("{name}{end}"))
}

/// Everyone with an open ledger shares this lock, and whoever moves the ledger
/// has it alone. SQLite finds a journal by the name of the database, so a program
/// that still has the old one open would take the journal of the new one for its
/// own. Held until the file is dropped.
fn lock(store: &Store, take: Take) -> io::Result<File> {
    lock_unless(store, take, || false)?.ok_or_else(|| io::ErrorKind::WouldBlock.into())
}

type Take = fn(&File) -> Result<(), TryLockError>;

/// Stops waiting without the lock as soon as it is no longer needed.
fn lock_unless(store: &Store, take: Take, is_over: impl Fn() -> bool) -> io::Result<Option<File>> {
    let mut options = File::options();
    options.write(true).create(true).truncate(false);
    let file = options.open(store.own_file(LOCK)?)?;
    let start = Instant::now();
    loop {
        match take(&file) {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::WouldBlock) if is_over() => return Ok(None),
            Err(TryLockError::WouldBlock) if start.elapsed() < SHORTLY => {
                thread::sleep(PAUSE);
            }
            Err(error) => return Err(error.into()),
        }
    }
}

/// Changes if somebody puts another file there. `None` if there is none.
fn stamp(path: &Path) -> Option<(u64, SystemTime)> {
    let found = fs::metadata(path).ok()?;
    Some((found.len(), found.modified().ok()?))
}

/// Gives the ledger another name, and returns that. The files next to it go
/// first. Without the database, SQLite would delete them.
fn move_aside(store: &Store) -> io::Result<String> {
    let mut number = 1;
    let (name, places) = loop {
        let name = format!("ledger-damaged-{number}.db");
        let places = files(&name).map(|file| store.own_file(&file));
        let places = places.collect::<io::Result<Vec<_>>>()?;
        if places.iter().all(|place| place.symlink_metadata().is_err()) {
            break (name, places);
        }
        number += 1;
    };
    for (from, to) in files(FILE).zip(places) {
        if let Err(error) = fs::rename(store.own_file(&from)?, &to)
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(error);
        }
    }
    Ok(name)
}

/// Our journals never name another file, so this one came with the project.
/// SQLite would look for that file, wherever it is, and could delete it. The
/// ledger can still be good, so nothing of it is deleted here.
fn refuse_foreign(path: &Path) -> io::Result<()> {
    // What is not a file, SQLite does not read.
    if !std::fs::symlink_metadata(path).is_ok_and(|found| found.is_file()) {
        return Ok(());
    }
    // Another Cakrawala may have just finished with it.
    let Ok(mut file) = File::open(path) else {
        return Ok(());
    };
    let mut end = [0; JOURNAL_MARK.len()];
    // One that is shorter is empty or broken.
    let start = file.seek(SeekFrom::End(-(end.len() as i64)));
    if start.is_ok() && file.read_exact(&mut end).is_ok() && end == JOURNAL_MARK {
        return Err(io::Error::other(format!(
            "{} did not come from Cakrawala. Delete it",
            path.display()
        )));
    }
    Ok(())
}

/// The text that made every table.
fn schema(db: &Connection) -> rusqlite::Result<String> {
    let find = "SELECT coalesce(group_concat(sql, ';' ORDER BY name), '') FROM sqlite_schema";
    db.query_row(find, [], |row| row.get(0))
}

/// The same for a ledger that these made.
fn schema_of(versions: &[&str]) -> rusqlite::Result<String> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(&versions.concat())?;
    schema(&db)
}

fn is_broken(error: &rusqlite::Error) -> bool {
    // Ours fit into `MEMORY` many times.
    use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase, OutOfMemory};
    match error {
        rusqlite::Error::InvalidQuery => true,
        error => matches!(
            error.sqlite_error_code(),
            Some(DatabaseCorrupt | NotADatabase | OutOfMemory)
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::time::UNIX_EPOCH;

    use super::*;
    use crate::ledger::tests::add;
    use crate::ledger::{How, Ledger, Outcome};

    /// How Cakrawala made a ledger before it measured anything. A copy, because
    /// this can never change.
    const VERSION_1: &str = "
    CREATE TABLE runs (
        id INTEGER PRIMARY KEY,
        node TEXT NOT NULL,
        key TEXT NOT NULL,
        started INTEGER NOT NULL,  -- milliseconds since 1970
        seconds REAL NOT NULL,
        outcome TEXT NOT NULL,
        message TEXT NOT NULL,
        packages TEXT,
        given INTEGER NOT NULL  -- whether data came from `--in`
    );
    CREATE INDEX runs_by_node ON runs (node, key);
    -- The files that a run with `for_each` worked on.
    CREATE TABLE items (run INTEGER NOT NULL, key TEXT NOT NULL);
    CREATE INDEX items_by_run ON items (run);
    -- What each step used the last time, without data from `--in`.
    CREATE TABLE used (node TEXT PRIMARY KEY, key TEXT NOT NULL);
    CREATE TABLE recipes (key TEXT PRIMARY KEY, recipe TEXT NOT NULL);
    PRAGMA user_version = 1;
";

    /// 500 runs of the step `a`, with the keys `k1` to `k500`.
    const RUNS: &str = "
    WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 500)
    INSERT INTO runs SELECT i, 'a', 'k' || i, i * 1000, 1.5, 'done', '', 'p' || i, 0 FROM n;
    INSERT INTO items SELECT id, 'file of ' || key FROM runs;
    INSERT INTO used VALUES ('a', 'k500');
";

    /// A project whose ledger was made by this SQL.
    fn project(sql: &str) -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        let db = Connection::open(store.own_file(FILE).expect("path")).expect("open");
        db.execute_batch(sql).expect("change");
        (folder, store)
    }

    fn version_1() -> (tempfile::TempDir, Store) {
        project(&format!("{VERSION_1}{RUNS}"))
    }

    fn assert_complete(ledger: &Ledger) {
        for number in 1..=500 {
            let run = ledger.made("a", &format!("k{number}")).expect("read");
            let started = run.map(|run| run.started);
            let expected = UNIX_EPOCH + Duration::from_secs(number);
            assert_eq!(started, Some(expected), "{number}");
        }
        let (mut keys, mut packages) = (BTreeSet::new(), BTreeSet::new());
        ledger
            .still_used("a", &mut keys, &mut packages)
            .expect("read");
        // Its last run is one more.
        keys.retain(|key| !key.starts_with("new"));
        assert_eq!(keys, ["file of k500", "k500"].map(str::to_owned).into());
        assert_eq!(packages, ["p500".to_owned()].into());
    }

    /// The names of everything next to the ledger, without the lock.
    fn files(store: &Store) -> Vec<String> {
        let path = store.own_file(FILE).expect("path");
        let folder = fs::read_dir(path.parent().expect("folder")).expect("list");
        let names = folder.map(|entry| entry.expect("entry").file_name());
        let mut names: Vec<String> = names
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| name.starts_with("ledger") && name != LOCK)
            .collect();
        names.sort();
        names
    }

    #[test]
    fn an_older_one_keeps_everything() {
        let (_folder, store) = version_1();
        let mut ledger = Ledger::open(&store).expect("open");
        assert_complete(&ledger);
        assert_eq!(ledger.notice(), None);
        add(&mut ledger, "new", Outcome::Done);
        drop(ledger);

        let ledger = Ledger::open(&store).expect("open again");
        assert_complete(&ledger);
        assert!(ledger.made("a", "new").expect("read").is_some());
        assert_eq!(files(&store), ["ledger.db"]);
    }

    /// Whoever repaired it can keep it open for a whole run.
    #[test]
    fn one_that_someone_else_repaired_is_used_at_once() {
        let (_folder, store) = version_1();
        let path = store.own_file(FILE).expect("path");
        let good = std::fs::read(&path).expect("read");
        std::fs::write(&path, "not a ledger").expect("write");
        let in_use = lock(&store, File::try_lock_shared).expect("lock");
        std::thread::scope(|scope| {
            let other = scope.spawn(|| Ledger::open(&store).expect("open"));
            thread::sleep(Duration::from_millis(500));
            assert!(!other.is_finished());
            std::fs::write(&path, good).expect("write");
            let ledger = other.join().expect("join");
            assert_eq!(ledger.notice(), None);
            assert_complete(&ledger);
        });
        drop(in_use);
        assert_eq!(files(&store), ["ledger.db"]);
    }

    /// The ledger said which version of the project each step ran in before it said which
    /// steps ran together.
    #[test]
    fn steps_that_ran_together_are_put_together_in_an_older_one() {
        let (_folder, store) = project(&format!(
            "{VERSION_1}{}{}{} PRAGMA user_version = 4;
             INSERT INTO runs VALUES
                (1, 'a', 'a0', 1000, 1, 'done', '', NULL, 0, NULL),
                (2, 'a', 'a1', 50000, 2, 'done', '', NULL, 0, 'one'),
                (3, 'b', 'b1', 52010, 1, 'failed', 'why', NULL, 0, 'one'),
                (4, 'b', 'b1', 90000, 1, 'done', '', NULL, 0, 'one'),
                (5, 'a', 'a2', 91100, 1, 'done', '', NULL, 0, 'two');",
            VERSIONS[1], VERSIONS[2], VERSIONS[3]
        ));
        let ledger = Ledger::open(&store).expect("open");
        assert_eq!(ledger.notice(), None);
        let pasts = ledger.pasts(None, 10).expect("read");
        let found = pasts
            .iter()
            .map(|past| (past.id, &past.project[..], past.took));
        let took = |seconds| Some(Duration::from_millis(seconds));
        assert_eq!(
            found.collect::<Vec<_>>(),
            [
                (3, "two", took(1000)),
                (2, "one", took(1000)),
                (1, "one", took(3010))
            ]
        );
        let steps = |id| {
            let steps = ledger.past_steps(id).expect("read").into_iter();
            let mut steps: Vec<_> = steps.map(|step| (step.node, step.key, step.how)).collect();
            steps.sort_by(|one, other| one.0.cmp(&other.0));
            steps
        };
        let step = |node: &str, key: &str, how| (node.to_owned(), key.to_owned(), how);
        assert_eq!(
            steps(1),
            [step("a", "a1", How::Done), step("b", "b1", How::Failed)]
        );
        assert_eq!(
            steps(2),
            [step("a", "a1", How::Earlier), step("b", "b1", How::Done)]
        );
        assert_eq!(
            steps(3),
            [step("a", "a2", How::Done), step("b", "b1", How::Earlier)]
        );
    }

    #[test]
    fn several_can_change_the_same_older_one() {
        let (_folder, store) = version_1();
        at_once(|number| {
            let mut ledger = Ledger::open(&store).expect("open");
            assert_complete(&ledger);
            add(&mut ledger, &format!("new {number}"), Outcome::Done);
        });
        let ledger = Ledger::open(&store).expect("open");
        assert_complete(&ledger);
        for number in 0..AT_ONCE {
            let made = ledger.made("a", &format!("new {number}")).expect("read");
            assert!(made.is_some(), "{number}");
        }
        assert_eq!(files(&store), ["ledger.db"]);
    }

    const AT_ONCE: usize = 8;

    fn at_once(work: impl Fn(usize) + Sync) {
        let start = std::sync::Barrier::new(AT_ONCE);
        std::thread::scope(|scope| {
            for number in 0..AT_ONCE {
                let (start, work) = (&start, &work);
                scope.spawn(move || {
                    start.wait();
                    work(number);
                });
            }
        });
    }

    /// Like a crash or a power failure after some of it was already written.
    #[test]
    fn an_interrupted_change_loses_nothing() {
        let (_folder, store) = version_1();
        let path = store.own_file(FILE).expect("path");
        let mut db = Connection::open(&path).expect("open");
        // Without room in memory, it writes before the end.
        db.pragma_update(None, "cache_size", 1).expect("cache");
        let change = db.transaction().expect("change");
        change
            .execute_batch(
                "UPDATE runs SET key = 'changed'; DELETE FROM items; PRAGMA user_version = 2;",
            )
            .expect("change");

        let folder = tempfile::tempdir().expect("folder");
        let crashed = Store::new(folder.path());
        for name in ["ledger.db", "ledger.db-journal"] {
            let from = store.own_file(name).expect("path");
            fs::copy(from, crashed.own_file(name).expect("path")).expect("copy");
        }
        let halfway = fs::read(&path).expect("read");
        assert!(halfway.windows(7).any(|part| part == b"changed"));

        let ledger = Ledger::open(&crashed).expect("open");
        assert_complete(&ledger);
        assert_eq!(ledger.notice(), None);
    }

    /// Also if the newer one crashed and left a journal of another kind.
    #[test]
    fn a_newer_one_stays_as_it_is() {
        for journal in ["delete", "wal"] {
            let folder = tempfile::tempdir().expect("folder");
            let running = Store::new(&folder.path().join("running"));
            let store = Store::new(&folder.path().join("crashed"));
            let db = Connection::open(running.own_file(FILE).expect("path")).expect("open");
            db.execute_batch(&format!(
                "PRAGMA journal_mode = {journal}; {VERSION_1} CREATE TABLE more (a);
                 PRAGMA user_version = 99;"
            ))
            .expect("change");
            let names = files(&running);
            let names = names.iter().filter(|name| !name.ends_with("-shm"));
            let mut before = Vec::new();
            for name in names {
                let to = store.own_file(name).expect("path");
                fs::copy(running.own_file(name).expect("path"), &to).expect("copy");
                before.push((fs::read(&to).expect("read"), to));
            }

            let mut ledger = Ledger::open(&store).expect("a run goes on without it");
            assert_eq!(ledger.notice(), Some(NEWER));
            // Nobody may think that nothing ran, or `clear` would delete results.
            let read = ledger.last_run("a").map(|_| ());
            assert_eq!(read.map_err(|error| error.to_string()), Err(NEWER.into()));
            let run = crate::ledger::tests::new("k", Outcome::Done);
            let written = ledger.add(&run);
            assert_eq!(
                written.map_err(|error| error.to_string()),
                Err(NEWER.into())
            );
            drop(ledger);
            for (content, path) in before {
                let now = fs::read(&path).expect("still there");
                assert!(now == content, "{}", path.display());
            }
        }
    }

    #[test]
    fn a_damaged_one_is_moved_aside() {
        let (_folder, whole) = version_1();
        let whole = fs::read(whole.own_file(FILE).expect("path")).expect("read");
        let mut inside = whole.clone();
        // The header is fine, and a page in the middle is not.
        inside[4096 * 5..4096 * 6].fill(0xaa);
        let half = &whole[..whole.len() / 2];
        let text = b"not a database, but long enough to look at";
        for content in [&inside[..], half, text] {
            let folder = tempfile::tempdir().expect("folder");
            let store = Store::new(folder.path());
            let path = store.own_file(FILE).expect("path");
            fs::write(&path, content).expect("write");
            let mut ledger = Ledger::open(&store).expect("open");
            let expected = "the ledger was damaged, so a new one was started. \
                            The old one is now `.cakrawala/ledger-damaged-1.db`";
            assert_eq!(ledger.notice(), Some(expected));
            add(&mut ledger, "k", Outcome::Done);
            drop(ledger);
            let aside = store.own_file("ledger-damaged-1.db").expect("path");
            assert!(fs::read(aside).expect("read") == content);

            // Another one does not take its place.
            fs::write(&path, "again").expect("write");
            drop(Ledger::open(&store).expect("open"));
            assert_eq!(
                files(&store),
                ["ledger-damaged-1.db", "ledger-damaged-2.db", "ledger.db"]
            );
            assert_eq!(Ledger::open(&store).expect("open").notice(), None);
        }
    }

    /// The second one must not move the new ledger of the first one aside.
    #[test]
    fn several_can_find_the_same_damaged_one() {
        let (_folder, store) = project("CREATE TABLE runs (a)");
        at_once(|number| {
            let mut ledger = Ledger::open(&store).expect("open");
            add(&mut ledger, &format!("new {number}"), Outcome::Done);
        });
        let ledger = Ledger::open(&store).expect("open");
        for number in 0..AT_ONCE {
            let made = ledger.made("a", &format!("new {number}")).expect("read");
            assert!(made.is_some(), "{number}");
        }
        assert_eq!(files(&store), ["ledger-damaged-1.db", "ledger.db"]);
    }

    /// A run can go on for hours after the file under it was damaged.
    #[test]
    fn a_damaged_one_stays_while_it_is_used() {
        let (_folder, store) = version_1();
        let path = store.own_file(FILE).expect("path");
        let in_use = Ledger::open(&store).expect("open");
        fs::write(&path, "damaged").expect("write");
        let mut second = Ledger::open(&store).expect("a run goes on without it");
        assert_eq!(second.notice(), Some(USED));
        let run = crate::ledger::tests::new("k", Outcome::Done);
        assert!(second.add(&run).is_err());
        assert_eq!(files(&store), ["ledger.db"]);

        drop(in_use);
        drop(Ledger::open(&store).expect("open"));
        assert_eq!(files(&store), ["ledger-damaged-1.db", "ledger.db"]);
    }

    /// Such as one that a stranger made. A trigger would run with our changes.
    #[test]
    fn one_with_other_tables_is_moved_aside() {
        for sql in [
            "CREATE TABLE runs (a)".to_owned(),
            "PRAGMA user_version = 1".to_owned(),
            "PRAGMA user_version = -1".to_owned(),
            format!("{VERSION_1} PRAGMA user_version = 2"),
            format!(
                "{VERSION_1} CREATE TRIGGER t AFTER INSERT ON runs BEGIN DELETE FROM runs; END"
            ),
        ] {
            let (_folder, store) = project(&sql);
            let mut ledger = Ledger::open(&store).expect("open");
            add(&mut ledger, "k", Outcome::Done);
            assert!(ledger.made("a", "k").expect("read").is_some(), "{sql}");
            assert_eq!(files(&store), ["ledger-damaged-1.db", "ledger.db"], "{sql}");
        }
    }

    /// A small file can say that it holds something huge.
    #[test]
    fn a_huge_value_does_not_take_all_the_memory() {
        let huge = "CAST(zeroblob(80000000) AS TEXT)";
        let (_folder, store) = project(&format!(
            "{VERSION_1} INSERT INTO used VALUES ('a', 'k');
             INSERT INTO recipes VALUES ('k', {huge});
             INSERT INTO runs VALUES (1, 'a', 'k', 0, 0, 'done', {huge}, NULL, 0);"
        ));
        let ledger = Ledger::open(&store).expect("open");
        assert!(ledger.last_recipe("a").is_err());
        assert!(ledger.last_run("a").is_err());
    }

    #[test]
    fn an_empty_file_becomes_a_ledger() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        fs::write(store.own_file(FILE).expect("path"), "").expect("write");
        let ledger = Ledger::open(&store).expect("open");
        assert_eq!(ledger.notice(), None);
        assert_eq!(files(&store), ["ledger.db"]);
    }

    #[cfg(unix)]
    #[test]
    fn no_file_of_sqlite_can_be_a_link() {
        for name in [
            "ledger.db",
            "ledger.db-journal",
            "ledger.db-wal",
            "ledger.db-shm",
        ] {
            let folder = tempfile::tempdir().expect("folder");
            let store = Store::new(folder.path());
            let link = store.own_file(name).expect("path");
            std::os::unix::fs::symlink(folder.path().join("mine"), link).expect("link");
            let error = Ledger::open(&store).err().map(|error| error.to_string());
            assert!(
                error.is_some_and(|error| error.contains("is a link")),
                "{name}"
            );
        }
    }

    /// SQLite looks for the file with this name, and may delete it. On Windows,
    /// the name can also lead to another computer.
    #[test]
    fn a_journal_that_names_another_file_is_refused() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(&folder.path().join("project"));
        drop(Ledger::open(&store).expect("open"));
        let ledger = store.own_file(FILE).expect("path");
        let journal = store.own_file("ledger.db-journal").expect("path");
        // SQLite deletes only files with such a name that list the journal.
        let other = folder.path().join("other-mj000000900");
        let content = format!("{}\0", journal.display());
        std::fs::write(&other, &content).expect("write");
        std::fs::write(&journal, journal_with(&ledger, &other)).expect("write");

        let refused = Ledger::open(&store).err().map(|error| error.to_string());
        assert_eq!(std::fs::read_to_string(&other).expect("read"), content);
        let expected = format!(
            "{} did not come from Cakrawala. Delete it",
            journal.display()
        );
        assert_eq!(refused, Some(expected));

        // Nothing is lost, also not after a crash.
        std::fs::remove_file(&journal).expect("delete");
        let mut ledger = Ledger::open(&store).expect("open");
        add(&mut ledger, "k", Outcome::Done);
    }

    /// A journal without changes that belongs to one of several databases.
    fn journal_with(ledger: &Path, name: &Path) -> Vec<u8> {
        const PAGE: u32 = 4096;
        const SECTOR: u32 = 512;
        let bytes = std::fs::metadata(ledger).expect("ledger").len();
        let pages = u32::try_from(bytes).expect("small") / PAGE;
        let name = name.to_str().expect("text").as_bytes();
        let sum: u32 = name.iter().map(|byte| u32::from(*byte)).sum();
        let length = u32::try_from(name.len()).expect("short");
        let mut journal = JOURNAL_MARK.to_vec();
        for number in [0, 0, pages, SECTOR, PAGE] {
            journal.extend(number.to_be_bytes());
        }
        journal.resize(SECTOR as usize, 0);
        journal.extend((0x4000_0000 / PAGE + 1).to_be_bytes());
        journal.extend(name);
        journal.extend(length.to_be_bytes());
        journal.extend(sum.to_be_bytes());
        journal.extend(JOURNAL_MARK);
        journal
    }
}
