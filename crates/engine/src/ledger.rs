//! Remembers every run: when it was, how long it took and how it ended. Also
//! remembers what each step last worked with, to say later what changed, and
//! what it really used, to say later how heavy it is.
//!
//! Losing it is not a disaster. Saved results do not depend on it.

mod computer;
mod measured;
mod open;
mod yardstick;

use std::collections::BTreeSet;
use std::fs::File;
use std::io;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

pub use computer::Computer;
pub use measured::{Ended, MadeOf, Measurement};

use crate::limits::Over;
use crate::recipe::{Recipe, Recipes};
use crate::store::Store;

pub struct Ledger {
    /// `None` if it cannot be used. Then the notice says why.
    db: Option<Connection>,
    notice: Option<String>,
    computer: Option<Computer>,
    /// Rust drops these in this order, so the database is closed by then.
    _in_use: Option<File>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Failed,
    /// The user stopped it.
    Stopped,
    /// It went over a limit.
    Over(Over),
}

impl Outcome {
    fn to_text(self) -> String {
        match self {
            Self::Done => Ended::Done,
            Self::Failed => Ended::Failed,
            Self::Stopped => Ended::Stopped,
            Self::Over(over) => Ended::Over(over),
        }
        .to_text()
    }

    /// What nobody can read is no success.
    fn parse(text: &str) -> Self {
        match Ended::parse(text) {
            Some(Ended::Done) => Self::Done,
            Some(Ended::Stopped) => Self::Stopped,
            Some(Ended::Over(over)) => Self::Over(over),
            Some(Ended::Failed) | None => Self::Failed,
        }
    }
}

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
    /// Opens the ledger of a project, or starts one. An older one is brought to
    /// our version and keeps all its runs.
    ///
    /// One that a newer Cakrawala wrote stays as it is, and a damaged one is moved
    /// aside unless someone still uses it. Everything asked of a ledger that
    /// cannot be used fails with the text of `notice`, so a run goes on and says
    /// so, and nobody thinks that nothing ran.
    pub fn open(store: &Store) -> io::Result<Self> {
        let opened = open::open(store)?;
        Ok(Self {
            db: opened.db,
            notice: opened.notice,
            computer: None,
            _in_use: opened.in_use,
        })
    }

    /// What the user should know: where a damaged ledger is now, or why this one
    /// cannot be used. Nothing if all is well.
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// Turns measuring on. What runs from now on was measured on this computer.
    #[must_use]
    pub fn on(self, computer: Computer) -> Self {
        let computer = Some(computer);
        Self { computer, ..self }
    }

    /// The same for a ledger that someone else opened.
    pub(crate) fn measure_on(&mut self, computer: Computer) {
        self.computer = Some(computer);
    }

    pub fn computer(&self) -> Option<&Computer> {
        self.computer.as_ref()
    }

    fn db(&self) -> rusqlite::Result<&Connection> {
        self.db.as_ref().ok_or_else(|| self.closed())
    }

    fn change(&mut self) -> rusqlite::Result<Transaction<'_>> {
        let closed = self.closed();
        self.db.as_mut().ok_or(closed)?.transaction()
    }

    fn closed(&self) -> rusqlite::Error {
        let code = rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CANTOPEN);
        rusqlite::Error::SqliteFailure(code, self.notice.clone())
    }

    pub(crate) fn add(&mut self, new: &NewRun<'_>) -> rusqlite::Result<()> {
        let change = self.change()?;
        add_run(&change, new)?;
        change.commit()
    }

    /// Remembers what a step and everything before it were made of.
    pub(crate) fn use_recipe(&mut self, node: &str, recipes: &Recipes) -> rusqlite::Result<()> {
        let Some(Ok(own)) = recipes.get(node) else {
            return Ok(());
        };
        let change = self.change()?;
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
            .db()?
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
            .db()?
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
            let key = self.db()?.query_row(find, [node], |row| row.get(0));
            own.extend(key.optional()?);
        }
        for key in own {
            let mut items = self.db()?.prepare(
                "SELECT items.key FROM items JOIN runs ON runs.id = items.run
                 WHERE runs.node = ? AND runs.key = ?",
            )?;
            for item in items.query_map([node, &key], |row| row.get(0))? {
                keys.insert(item?);
            }
            let find = "SELECT packages FROM runs
                        WHERE node = ? AND key = ? AND packages IS NOT NULL";
            for id in self
                .db()?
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
        self.db()?.query_row(find, [node], to_run).optional()
    }

    /// The last time that a step ran with this key, however it ended.
    pub(crate) fn last_with(&self, node: &str, key: &str) -> rusqlite::Result<Option<Run>> {
        let find = "SELECT started, seconds, outcome, message, key FROM runs
                    WHERE node = ? AND key = ? ORDER BY id DESC LIMIT 1";
        self.db()?.query_row(find, [node, key], to_run).optional()
    }

    /// When the result with this key was made.
    pub fn made(&self, node: &str, key: &str) -> rusqlite::Result<Option<Run>> {
        let find = "SELECT started, seconds, outcome, message, key FROM runs
                    WHERE node = ? AND key = ? AND outcome = 'done' ORDER BY id DESC LIMIT 1";
        self.db()?.query_row(find, [node, key], to_run).optional()
    }
}

/// Returns the number of the run.
fn add_run(change: &Transaction<'_>, new: &NewRun<'_>) -> rusqlite::Result<i64> {
    let run = &new.run;
    let started = run.started.duration_since(UNIX_EPOCH).unwrap_or_default();
    change.execute(
        "INSERT INTO runs (node, key, started, seconds, outcome, message, packages, given)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            new.node,
            run.key,
            i64::try_from(started.as_millis()).unwrap_or(i64::MAX),
            run.took.as_secs_f64(),
            run.outcome.to_text(),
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
    Ok(id)
}

fn to_run(row: &Row<'_>) -> rusqlite::Result<Run> {
    let started: i64 = row.get(0)?;
    let started = Duration::from_millis(started.try_into().unwrap_or_default());
    let seconds: f64 = row.get(1)?;
    let name: String = row.get(2)?;
    Ok(Run {
        started: UNIX_EPOCH.checked_add(started).unwrap_or(UNIX_EPOCH),
        took: Duration::try_from_secs_f64(seconds).unwrap_or_default(),
        outcome: Outcome::parse(&name),
        message: row.get(3)?,
        key: row.get(4)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::{Limit, SetBy};

    fn run(key: &str, outcome: Outcome) -> Run {
        Run {
            key: key.to_owned(),
            started: SystemTime::now(),
            took: Duration::from_millis(1500),
            outcome,
            message: String::new(),
        }
    }

    pub(super) fn new(key: &str, outcome: Outcome) -> NewRun<'static> {
        NewRun {
            node: "a",
            run: run(key, outcome),
            packages: None,
            given: false,
            items: &[],
        }
    }

    pub(super) fn add(ledger: &mut Ledger, key: &str, outcome: Outcome) {
        ledger.add(&new(key, outcome)).expect("add");
    }

    #[test]
    fn it_remembers_runs_when_opened_again() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        let mut ledger = Ledger::open(&store).expect("open");
        add(&mut ledger, "k1", Outcome::Done);
        add(&mut ledger, "k2", Outcome::Failed);
        let limit = Limit {
            most: Duration::from_secs(1),
            set_by: SetBy::User,
        };
        let over = Outcome::Over(Over::Time(limit));
        add(&mut ledger, "k3", over);
        add(&mut ledger, "k2", Outcome::Failed);
        drop(ledger);

        let ledger = Ledger::open(&store).expect("open");
        let last = ledger.last_run("a").expect("read").expect("a run");
        assert_eq!(last.outcome, Outcome::Failed);
        assert_eq!(last.took, Duration::from_millis(1500));
        assert!(ledger.made("a", "k1").expect("read").is_some());
        assert!(ledger.made("a", "k2").expect("read").is_none());
        assert!(ledger.made("a", "k3").expect("read").is_none());
        let before = ledger.last_with("a", "k3").expect("read").expect("a run");
        assert_eq!(before.outcome, over);
        assert!(ledger.last_run("b").expect("read").is_none());
    }
}
