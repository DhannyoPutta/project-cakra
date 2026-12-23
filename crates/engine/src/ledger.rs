//! Remembers every run: when it was, how long it took and how it ended. Also
//! remembers what each step last worked with, to say later what changed.
//!
//! Losing it is not a disaster. Saved results do not depend on it.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::recipe::{Recipe, Recipes};
use crate::store::Store;

const FILE: &str = "ledger.db";

/// Raise this when the tables change. A ledger with another number is replaced.
const VERSION: i64 = 1;

const TABLES: &str = "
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
";

/// How a journal of SQLite starts. One also ends with it if it names another
/// file, which happens only when several databases change together.
const JOURNAL_MARK: [u8; 8] = [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];

pub struct Ledger {
    db: Connection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Failed,
    Stopped,
}

const OUTCOMES: &[(Outcome, &str)] = &[
    (Outcome::Done, "done"),
    (Outcome::Failed, "failed"),
    (Outcome::Stopped, "stopped"),
];

/// One time that a step ran.
#[derive(Debug, Clone)]
pub struct Run {
    /// The key of what it worked with.
    pub key: String,
    pub started: SystemTime,
    pub took: Duration,
    pub outcome: Outcome,
    /// Why it failed.
    pub message: String,
}

/// What goes into the ledger after a step ran.
pub(crate) struct NewRun<'a> {
    pub node: &'a str,
    pub run: Run,
    pub packages: Option<&'a str>,
    pub given: bool,
    pub items: &'a [String],
}

impl Ledger {
    pub fn open(store: &Store) -> io::Result<Self> {
        let path = store.own_file(FILE)?;
        let extra = ["-journal", "-wal", "-shm"].map(|end| format!("{FILE}{end}"));
        for file in &extra {
            // SQLite writes here too, and would follow a link.
            refuse_foreign(&store.own_file(file)?)?;
        }
        match Self::at(&path) {
            Ok(ledger) => Ok(ledger),
            // Also the case for one that came with the project and is broken.
            Err(error) if is_broken(&error) => {
                for file in extra.iter().map(|file| store.own_file(file)) {
                    let _ = std::fs::remove_file(file?);
                }
                std::fs::remove_file(&path)?;
                Self::at(&path).map_err(io::Error::other)
            }
            Err(error) => Err(io::Error::other(error)),
        }
    }

    fn at(path: &Path) -> rusqlite::Result<Self> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(10))?;
        // It could have come with the project, so nothing in it may run code.
        db.pragma_update(None, "trusted_schema", false)?;
        // At most the last run is forgotten if the power fails.
        db.pragma_update(None, "synchronous", "normal")?;
        // Another Cakrawala may be doing the same.
        let change = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: i64 = change.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version == 0 && schema(&change)?.is_empty() {
            change.execute_batch(TABLES)?;
            change.pragma_update(None, "user_version", VERSION)?;
        }
        // One that came with the project could also have triggers.
        let ours = Connection::open_in_memory()?;
        ours.execute_batch(TABLES)?;
        if (version != 0 && version != VERSION) || schema(&change)? != schema(&ours)? {
            return Err(rusqlite::Error::InvalidQuery);
        }
        change.commit()?;
        Ok(Self { db })
    }

    pub(crate) fn add(&mut self, new: &NewRun<'_>) -> rusqlite::Result<()> {
        let run = &new.run;
        let outcome = OUTCOMES.iter().find(|(outcome, _)| *outcome == run.outcome);
        let started = run.started.duration_since(UNIX_EPOCH).unwrap_or_default();
        let change = self.db.transaction()?;
        change.execute(
            "INSERT INTO runs (node, key, started, seconds, outcome, message, packages, given)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                new.node,
                run.key,
                i64::try_from(started.as_millis()).unwrap_or(i64::MAX),
                run.took.as_secs_f64(),
                outcome.map(|(_, name)| *name),
                run.message,
                new.packages,
                new.given,
            ],
        )?;
        let id = change.last_insert_rowid();
        let mut add = change.prepare("INSERT INTO items (run, key) VALUES (?, ?)")?;
        for item in new.items {
            add.execute(params![id, item])?;
        }
        drop(add);
        change.commit()
    }

    /// Remembers what a step and everything before it were made of.
    pub(crate) fn use_recipe(&mut self, node: &str, recipes: &Recipes) -> rusqlite::Result<()> {
        let Some(Ok(own)) = recipes.get(node) else {
            return Ok(());
        };
        let change = self.db.transaction()?;
        change.execute(
            "INSERT OR REPLACE INTO used (node, key) VALUES (?, ?)",
            params![node, own.key().to_string()],
        )?;
        let mut add =
            change.prepare("INSERT OR IGNORE INTO recipes (key, recipe) VALUES (?, ?)")?;
        // Its own is there too. The others are needed to look further back.
        for recipe in recipes.values().flatten() {
            let text = serde_json::to_string(recipe).unwrap_or_default();
            add.execute(params![recipe.key().to_string(), text])?;
        }
        drop(add);
        change.commit()
    }

    /// What a step worked with the last time it was up to date.
    pub fn last_recipe(&self, node: &str) -> rusqlite::Result<Option<Recipe>> {
        let key: Option<String> = self
            .db
            .query_row("SELECT key FROM used WHERE node = ?", [node], |row| {
                row.get(0)
            })
            .optional()?;
        key.map_or(Ok(None), |key| self.recipe(&key))
    }

    /// The recipe with this key, if it was seen before.
    pub fn recipe(&self, key: &str) -> rusqlite::Result<Option<Recipe>> {
        let find = "SELECT recipe FROM recipes WHERE key = ?";
        let text = self
            .db
            .query_row(find, [key], |row| row.get(0))
            .optional()?;
        Ok(text
            .and_then(|text: String| serde_json::from_str::<Recipe>(&text).ok())
            .filter(|recipe| recipe.key().to_string() == key))
    }

    /// Collects the keys of the results that a step still uses, and the ids of
    /// its packages. After a failure that includes the files that went well.
    pub(crate) fn still_used(
        &self,
        node: &str,
        keys: &mut BTreeSet<String>,
        packages: &mut BTreeSet<String>,
    ) -> rusqlite::Result<()> {
        let mut own: BTreeSet<String> = BTreeSet::new();
        for find in [
            "SELECT key FROM used WHERE node = ?",
            "SELECT key FROM runs WHERE node = ? AND NOT given ORDER BY id DESC LIMIT 1",
        ] {
            let key = self.db.query_row(find, [node], |row| row.get(0));
            own.extend(key.optional()?);
        }
        for key in own {
            let mut items = self.db.prepare(
                "SELECT items.key FROM items JOIN runs ON runs.id = items.run
                 WHERE runs.node = ? AND runs.key = ?",
            )?;
            for item in items.query_map([node, &key], |row| row.get(0))? {
                keys.insert(item?);
            }
            let find = "SELECT packages FROM runs
                        WHERE node = ? AND key = ? AND packages IS NOT NULL";
            for id in self
                .db
                .prepare(find)?
                .query_map([node, &key], |row| row.get(0))?
            {
                packages.insert(id?);
            }
            keys.insert(key);
        }
        Ok(())
    }

    /// The last time a step ran, however it ended.
    pub fn last_run(&self, node: &str) -> rusqlite::Result<Option<Run>> {
        let find = "SELECT started, seconds, outcome, message, key FROM runs
                    WHERE node = ? ORDER BY id DESC LIMIT 1";
        self.db.query_row(find, [node], to_run).optional()
    }

    /// When the result with this key was made.
    pub fn made(&self, node: &str, key: &str) -> rusqlite::Result<Option<Run>> {
        let find = "SELECT started, seconds, outcome, message, key FROM runs
                    WHERE node = ? AND key = ? AND outcome = 'done' ORDER BY id DESC LIMIT 1";
        self.db.query_row(find, [node, key], to_run).optional()
    }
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

fn to_run(row: &Row<'_>) -> rusqlite::Result<Run> {
    let started: i64 = row.get(0)?;
    let started = Duration::from_millis(started.try_into().unwrap_or_default());
    let seconds: f64 = row.get(1)?;
    let name: String = row.get(2)?;
    let outcome = OUTCOMES.iter().find(|(_, found)| *found == name);
    Ok(Run {
        started: UNIX_EPOCH.checked_add(started).unwrap_or(UNIX_EPOCH),
        took: Duration::try_from_secs_f64(seconds).unwrap_or_default(),
        outcome: outcome.map_or(Outcome::Failed, |(outcome, _)| *outcome),
        message: row.get(3)?,
        key: row.get(4)?,
    })
}

fn is_broken(error: &rusqlite::Error) -> bool {
    use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
    match error {
        rusqlite::Error::InvalidQuery => true,
        error => matches!(
            error.sqlite_error_code(),
            Some(DatabaseCorrupt | NotADatabase)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(key: &str, outcome: Outcome) -> Run {
        Run {
            key: key.to_owned(),
            started: SystemTime::now(),
            took: Duration::from_millis(1500),
            outcome,
            message: String::new(),
        }
    }

    fn add(ledger: &mut Ledger, key: &str, outcome: Outcome) {
        let new = NewRun {
            node: "a",
            run: run(key, outcome),
            packages: None,
            given: false,
            items: &[],
        };
        ledger.add(&new).expect("add");
    }

    #[test]
    fn it_remembers_runs_when_opened_again() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        let mut ledger = Ledger::open(&store).expect("open");
        add(&mut ledger, "k1", Outcome::Done);
        add(&mut ledger, "k2", Outcome::Failed);
        drop(ledger);

        let ledger = Ledger::open(&store).expect("open");
        let last = ledger.last_run("a").expect("read").expect("a run");
        assert_eq!(last.outcome, Outcome::Failed);
        assert_eq!(last.took, Duration::from_millis(1500));
        assert!(ledger.made("a", "k1").expect("read").is_some());
        assert!(ledger.made("a", "k2").expect("read").is_none());
        assert!(ledger.last_run("b").expect("read").is_none());
    }

    #[test]
    fn one_with_other_tables_is_replaced() {
        for extra in [
            "CREATE TABLE runs (a)",
            "PRAGMA user_version = 1",
            "PRAGMA user_version = 7",
        ] {
            let folder = tempfile::tempdir().expect("folder");
            let store = Store::new(folder.path());
            let db = Connection::open(store.own_file(FILE).expect("path")).expect("open");
            db.execute_batch(extra).expect("change");
            drop(db);
            let mut ledger = Ledger::open(&store).expect("open");
            add(&mut ledger, "k", Outcome::Done);
        }
    }

    #[test]
    fn a_broken_one_is_replaced() {
        for content in ["", "not a database, but long enough to look at"] {
            let folder = tempfile::tempdir().expect("folder");
            let store = Store::new(folder.path());
            let path = store.own_file(FILE).expect("path");
            std::fs::write(&path, content).expect("write");
            let mut ledger = Ledger::open(&store).expect("open");
            add(&mut ledger, "k", Outcome::Done);
            assert!(ledger.last_run("a").expect("read").is_some());
        }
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
