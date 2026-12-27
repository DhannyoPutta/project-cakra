//! Remembers every run: when it was, how long it took and how it ended. Also
//! remembers what each step last worked with, to say later what changed, and
//! what it really used, to say later how heavy it is.
//!
//! Losing it is not a disaster. Saved results do not depend on it.

mod computer;
mod measured;
mod open;
mod past;
mod yardstick;

use std::collections::BTreeSet;
use std::fs::File;
use std::io;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

pub use computer::Computer;
pub use measured::{Ended, MadeOf, Measurement};
pub(crate) use open::FILE;
pub(crate) use past::NewPast;
pub use past::{How, Past, PastStep};

use crate::limits::Over;
use crate::recipe::{Recipe, Recipes};
use crate::store::Store;

pub struct Ledger {
    /// `None` if it cannot be used. Then the notice says why.
    db: Option<Connection>,
    notice: Option<String>,
    computer: Option<Computer>,
    /// In a branch, that of the project. It knows how heavy the steps are that did not
    /// change.
    of_project: Option<Box<Ledger>>,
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
        match Ended::parse(unsealed(text).0) {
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
    /// What the project was, as `history` keeps it.
    pub project: Option<&'a str>,
    /// The run of the project that this belongs to.
    pub past: Option<i64>,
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
        // Without it, a branch only knows less.
        let of_project = store.of_project().and_then(|store| Self::open(&store).ok());
        Ok(Self {
            of_project: of_project.map(Box::new),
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
        let computer = self.computer.clone();
        let change = self.change()?;
        add_run(&change, new, computer.as_ref())?;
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

    /// The limits that a step went over with this key since it last ran to its end, and
    /// when. The newest comes first. Only what this computer stopped, because a project
    /// can come with a ledger that somebody else filled.
    pub(crate) fn overs_with(
        &self,
        node: &str,
        key: &str,
    ) -> rusqlite::Result<Vec<(Over, SystemTime)>> {
        /// Nobody tries more limits than this.
        const MOST: usize = 100;
        let mut find = self.db()?.prepare(&format!(
            "SELECT started, seconds, outcome, message, key FROM runs
             WHERE node = ?1 AND key = ?2 AND outcome LIKE 'over %' AND id >
             (SELECT coalesce(max(id), 0) FROM runs
              WHERE node = ?1 AND key = ?2 AND outcome = 'done')
             ORDER BY id DESC LIMIT {MOST}"
        ))?;
        let Some(computer) = &self.computer else {
            return Ok(Vec::new());
        };
        let found = find.query_map([node, key], |row| {
            let text: String = row.get(2)?;
            let (over, seal) = unsealed(&text);
            let is_ours = seal == Some(&seal_of(computer, node, key, over)[..]);
            Ok((is_ours, to_run(row)?))
        })?;
        let mut overs = Vec::new();
        for one in found {
            if let (
                true,
                Run {
                    outcome: Outcome::Over(over),
                    started,
                    ..
                },
            ) = one?
            {
                overs.push((over, started));
            }
        }
        Ok(overs)
    }

    /// When the result with this key was made.
    pub fn made(&self, node: &str, key: &str) -> rusqlite::Result<Option<Run>> {
        let find = "SELECT started, seconds, outcome, message, key FROM runs
                    WHERE node = ? AND key = ? AND outcome = 'done' ORDER BY id DESC LIMIT 1";
        self.db()?.query_row(find, [node, key], to_run).optional()
    }
}

/// How a run ended, and the seal of the computer that stopped it, if there is one.
fn unsealed(outcome: &str) -> (&str, Option<&str>) {
    match outcome.rsplit_once(' ') {
        Some((over, seal)) if seal.len() == SEAL => (over, Some(seal)),
        _ => (outcome, None),
    }
}

/// How many letters a seal has. No other word in an outcome is as long.
const SEAL: usize = blake3::OUT_LEN * 2;

fn seal_of(computer: &Computer, node: &str, key: &str, over: &str) -> String {
    computer.seal(format!("over {} {node} {key} {over}", node.len()).as_bytes())
}

/// Returns the number of the run.
fn add_run(
    change: &Transaction<'_>,
    new: &NewRun<'_>,
    computer: Option<&Computer>,
) -> rusqlite::Result<i64> {
    let run = &new.run;
    let mut outcome = run.outcome.to_text();
    if let (Outcome::Over(_), Some(computer)) = (run.outcome, computer) {
        outcome += &format!(" {}", seal_of(computer, new.node, &run.key, &outcome));
    }
    change.execute(
        "INSERT INTO runs (node, key, started, seconds, outcome, message, packages, given,
                           project, past)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            new.node,
            run.key,
            millis(run.started),
            run.took.as_secs_f64(),
            outcome,
            run.message,
            new.packages,
            new.given,
            new.project,
            new.past,
        ],
    )?;
    let id = change.last_insert_rowid();
    let mut add = change.prepare("INSERT INTO items (run, key) VALUES (?, ?)")?;
    for item in new.items {
        add.execute(params![id, item])?;
    }
    Ok(id)
}

/// Since 1970.
fn millis(time: SystemTime) -> i64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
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
            project: None,
            past: None,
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
        assert!(ledger.last_run("b").expect("read").is_none());
    }

    #[test]
    fn it_knows_the_limits_that_this_computer_stopped_a_step_at() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        let computer = |name: &str| {
            let home = folder.path().join(name);
            std::fs::create_dir_all(&home).expect("create");
            Computer::this(&home).expect("a computer")
        };
        let over = |seconds| {
            Over::Time(Limit {
                most: Duration::from_secs(seconds),
                set_by: SetBy::User,
            })
        };
        let mut ledger = Ledger::open(&store).expect("open").on(computer("own"));
        let known = |ledger: &Ledger, key| -> Vec<Over> {
            let known = ledger.overs_with("a", key).expect("read");
            known.into_iter().map(|(over, _)| over).collect()
        };
        for outcome in [
            Outcome::Over(over(1)),
            Outcome::Done,
            Outcome::Over(over(2)),
            Outcome::Failed,
            Outcome::Over(over(3)),
        ] {
            add(&mut ledger, "k", outcome);
        }
        // What came before the end does not count any more.
        assert_eq!(known(&ledger, "k"), [over(3), over(2)]);
        assert_eq!(known(&ledger, "other"), []);
        let last = ledger.last_run("a").expect("read").expect("a run");
        assert_eq!(last.outcome, Outcome::Over(over(3)));
        // A seal belongs to one key.
        let change = "UPDATE runs SET key = 'other'";
        let db = ledger.db().expect("open");
        db.execute(change, []).expect("change");
        assert_eq!(known(&ledger, "other"), []);
        db.execute("UPDATE runs SET key = 'k'", []).expect("change");
        let ledger = ledger.on(computer("another"));
        assert_eq!(known(&ledger, "k"), []);
    }
}
