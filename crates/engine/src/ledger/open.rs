//! Opens the file of the ledger, and makes it if it is not there.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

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

pub(super) fn open(store: &Store) -> io::Result<Connection> {
    let path = store.own_file(FILE)?;
    let extra = ["-journal", "-wal", "-shm"].map(|end| format!("{FILE}{end}"));
    for file in &extra {
        // SQLite writes here too, and would follow a link.
        refuse_foreign(&store.own_file(file)?)?;
    }
    match at(&path) {
        Ok(db) => Ok(db),
        // Also the case for one that came with the project and is broken.
        Err(error) if is_broken(&error) => {
            for file in extra.iter().map(|file| store.own_file(file)) {
                let _ = std::fs::remove_file(file?);
            }
            std::fs::remove_file(&path)?;
            at(&path).map_err(io::Error::other)
        }
        Err(error) => Err(io::Error::other(error)),
    }
}

fn at(path: &Path) -> rusqlite::Result<Connection> {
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
    Ok(db)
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
    use crate::ledger::tests::add;
    use crate::ledger::{Ledger, Outcome};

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
