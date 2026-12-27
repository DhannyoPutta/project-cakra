//! Remembers each run of the project as a whole: which version of the project it was, and
//! what every step had at its end, also those that did not have to run.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{OptionalExtension, Row, params};

use super::{Ledger, Outcome, millis};
use crate::complexity::Grade;
use crate::settings;

/// One run of the project.
#[derive(Debug, Clone, PartialEq)]
pub struct Past {
    pub id: i64,
    /// What the project was, as `history` keeps it.
    pub project: String,
    pub started: SystemTime,
    /// Nothing while it goes on, or if it broke off.
    pub took: Option<Duration>,
    /// Of the heaviest step that ran, if that is known.
    pub grade: Option<Grade>,
    /// Whether data came from `--in`.
    pub given: bool,
    /// Whether the user wants to keep it for good.
    pub has_star: bool,
    /// Nothing ran: this is what the project was right before the user brought back this run.
    pub before: Option<i64>,
}

/// How a step stood at the end of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// It is data, or its query runs inside another step.
    Read,
    /// It ran in this run.
    Done,
    /// It had this result already.
    Same,
    /// It has a result, but not one that fits what it was at that time.
    Earlier,
    /// It never ran to its end.
    Never,
    Failed,
    Stopped,
    Over,
    /// Another step went wrong, which is in `more`.
    Skipped,
    /// The answer of a choice left it out. Both are in `more`.
    LeftOut,
    /// It would have to run and did not start.
    NotRun,
}

const HOWS: [(How, &str); 11] = [
    (How::Read, "read"),
    (How::Done, "done"),
    (How::Same, "same"),
    (How::Earlier, "earlier"),
    (How::Never, "never"),
    (How::Failed, "failed"),
    (How::Stopped, "stopped"),
    (How::Over, "over"),
    (How::Skipped, "skipped"),
    (How::LeftOut, "left out"),
    (How::NotRun, "not run"),
];

impl How {
    fn to_text(self) -> &'static str {
        let found = HOWS.iter().find(|(how, _)| *how == self);
        found.map_or("never", |(_, text)| text)
    }

    /// What nobody can read is no result.
    fn parse(text: &str) -> Self {
        let found = HOWS.iter().find(|(_, own)| *own == text);
        found.map_or(Self::Never, |(how, _)| *how)
    }

    pub fn has_result(self) -> bool {
        matches!(self, Self::Done | Self::Same | Self::Earlier)
    }
}

/// A step at the end of a run.
#[derive(Debug, Clone, PartialEq)]
pub struct PastStep {
    pub node: String,
    /// The key of its result, or of what it would have been. Empty if nobody knows.
    pub key: String,
    pub how: How,
    pub more: String,
    /// How long it ran, how that ended and why it failed. Only if it ran.
    pub ran: Option<(Duration, Outcome, String)>,
}

/// What goes into the ledger when the first step of a run starts.
pub(crate) struct NewPast<'a> {
    pub project: &'a str,
    pub started: SystemTime,
    pub given: bool,
    pub before: Option<i64>,
}

const COLUMNS: &str = "id, project, started, seconds, grade, given, star, before";

impl Ledger {
    pub(crate) fn begin_past(&mut self, new: &NewPast<'_>) -> rusqlite::Result<i64> {
        let change = self.change()?;
        change.execute(
            "INSERT INTO past (project, started, given, star, before) VALUES (?, ?, ?, 0, ?)",
            params![new.project, millis(new.started), new.given, new.before],
        )?;
        let id = change.last_insert_rowid();
        change.commit()?;
        Ok(id)
    }

    pub(crate) fn end_past(
        &mut self,
        id: i64,
        took: Duration,
        grade: Option<Grade>,
        steps: &[PastStep],
    ) -> rusqlite::Result<()> {
        let change = self.change()?;
        change.execute(
            "UPDATE past SET seconds = ?, grade = ? WHERE id = ?",
            params![took.as_secs_f64(), grade.map(|grade| grade.to_string()), id],
        )?;
        let mut add = change.prepare(
            "INSERT OR REPLACE INTO past_steps (past, node, key, how, more)
             VALUES (?, ?, ?, ?, ?)",
        )?;
        for step in steps {
            add.execute(params![
                id,
                step.node,
                step.key,
                step.how.to_text(),
                step.more
            ])?;
        }
        drop(add);
        change.commit()
    }

    /// The runs of the project, the newest first, from before the one with this number on.
    pub fn pasts(&self, before: Option<i64>, most: usize) -> rusqlite::Result<Vec<Past>> {
        let mut find = self.db()?.prepare(&format!(
            "SELECT {COLUMNS} FROM past WHERE id < ? ORDER BY id DESC LIMIT ?"
        ))?;
        let most = i64::try_from(most).unwrap_or(i64::MAX);
        let found = find.query_map(params![before.unwrap_or(i64::MAX), most], to_past)?;
        found.collect()
    }

    pub fn past(&self, id: i64) -> rusqlite::Result<Option<Past>> {
        let find = format!("SELECT {COLUMNS} FROM past WHERE id = ?");
        self.db()?.query_row(&find, [id], to_past).optional()
    }

    /// Every step of a run. One that broke off knows only those that had ended.
    pub fn past_steps(&self, id: i64) -> rusqlite::Result<Vec<PastStep>> {
        let mut find = self.db()?.prepare(
            "SELECT runs.node, runs.key, NULL, '', runs.seconds, runs.outcome, runs.message
             FROM runs WHERE runs.past = ?1
             AND runs.node NOT IN (SELECT node FROM past_steps WHERE past = ?1)
             UNION ALL
             SELECT past_steps.node, past_steps.key, past_steps.how, past_steps.more,
                    runs.seconds, runs.outcome, runs.message
             FROM past_steps LEFT JOIN runs ON runs.id =
                 (SELECT max(id) FROM runs WHERE runs.past = ?1 AND runs.node = past_steps.node)
             WHERE past_steps.past = ?1",
        )?;
        let found = find.query_map([id], |row| {
            let how: Option<String> = row.get(2)?;
            let ran = match row.get::<_, Option<f64>>(4)? {
                Some(seconds) => Some((
                    Duration::try_from_secs_f64(seconds).unwrap_or_default(),
                    Outcome::parse(&row.get::<_, String>(5)?),
                    row.get(6)?,
                )),
                None => None,
            };
            let ended = ran.as_ref().map(|(_, outcome, _)| match outcome {
                Outcome::Done => How::Done,
                Outcome::Failed => How::Failed,
                Outcome::Stopped => How::Stopped,
                Outcome::Over(_) => How::Over,
            });
            let how = how.map(|how| How::parse(&how));
            Ok(PastStep {
                node: row.get(0)?,
                key: row.get(1)?,
                how: how.or(ended).unwrap_or(How::Never),
                more: row.get(3)?,
                ran,
            })
        })?;
        found.collect()
    }

    /// Keeps a run for good, or not any more. Says whether there is such a run.
    pub fn star(&mut self, id: i64, has_star: bool) -> rusqlite::Result<bool> {
        let change = self.change()?;
        let changed = change.execute(
            "UPDATE past SET star = ? WHERE id = ?",
            params![has_star, id],
        )?;
        change.commit()?;
        Ok(changed > 0)
    }
}

fn to_past(row: &Row<'_>) -> rusqlite::Result<Past> {
    let started: i64 = row.get(2)?;
    let started = Duration::from_millis(started.try_into().unwrap_or_default());
    let seconds: Option<f64> = row.get(3)?;
    let grade: Option<String> = row.get(4)?;
    Ok(Past {
        id: row.get(0)?,
        project: row.get(1)?,
        started: UNIX_EPOCH.checked_add(started).unwrap_or(UNIX_EPOCH),
        took: seconds.and_then(|seconds| Duration::try_from_secs_f64(seconds).ok()),
        grade: grade.and_then(|grade| settings::grade(&grade)),
        given: row.get(5)?,
        has_star: row.get(6)?,
        before: row.get(7)?,
    })
}
