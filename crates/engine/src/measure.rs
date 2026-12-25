//! Puts together what one run of a program really used: the work, the memory, and
//! the data that went in and came out. Only notes it. A step never fails because
//! something could not be measured.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::command::Type;
use crate::files::{self, Look};
use crate::ledger::{Ended, Measurement};
use crate::preflight;
use crate::run::{Failure, Given, Run, SavedInput, Why};
use crate::store::Saved;
use crate::tally::{Tally, tally};
use crate::turn;
use crate::usage::Usage;

/// The file in which a Python step notes that its own work begins now. It is in the
/// home of the step, because the sandbox lets it write there.
pub(crate) const BEGAN: &str = "home/step.began";

/// Starting and ending Python never counts for more than this. The rest is work of the
/// step.
///
/// Known limit: up to here, a Python step can look lighter than it is, and with
/// `for_each` that is so for every file. The step can write its own note, and what the
/// user's files do at their top counts as loading, because nobody can tell that from
/// importing packages.
pub(crate) const MOST_STARTING: Duration = Duration::from_secs(20);

/// The data that goes into one run of a program.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Load {
    /// Of all tables, if there are any and all could be counted.
    tables: Option<Counted>,
    /// The size of every input as it is kept, before it is written out for the
    /// program.
    bytes: Option<u64>,
}

impl Load {
    /// The same with one file of a folder.
    pub fn with_file(self, file: &Look) -> Self {
        let bytes = self.bytes.map(|bytes| bytes + file.bytes());
        Self { bytes, ..self }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Counted {
    rows: u64,
    values: u64,
}

fn count(tables: impl Iterator<Item = Option<Tally>>) -> Option<Counted> {
    let add = |sum: Counted, one: Option<Tally>| {
        let Tally { rows, columns } = one?;
        Some(Counted {
            rows: sum.rows.checked_add(rows)?,
            values: sum.values.checked_add(rows.checked_mul(columns)?)?,
        })
    };
    let mut tables = tables.peekable();
    tables.peek()?;
    tables.try_fold(Counted::default(), add)
}

/// What one run of a program used.
pub(crate) struct Spent {
    usage: Usage,
    /// The processor time around the user's own function, before and after it.
    starting: Option<Duration>,
}

impl Spent {
    /// `began` is the note of a Python step. Starting Python and loading packages
    /// takes a second or more, and says nothing about the step. With many packages,
    /// ending Python takes a while too.
    pub fn new(mut usage: Usage, began: Option<&Path>) -> Self {
        let Some(Note { before, at, after }) = began.and_then(read) else {
            let starting = None;
            return Self { usage, starting };
        };
        // The clock can jump, or the step can have changed its own note.
        let since = UNIX_EPOCH.checked_add(at);
        let own = since.and_then(|at| SystemTime::now().duration_since(at).ok());
        usage.took = usage.took.min(own.unwrap_or(usage.took));
        Self {
            usage,
            starting: usage.processor.map(|all| {
                let ending = after.map_or(Duration::ZERO, |after| all.saturating_sub(after));
                // What takes longer than loading everything is something that the step
                // left running, and that is its work.
                let around = before.saturating_add(ending.min(before));
                around.min(all).min(MOST_STARTING)
            }),
        }
    }
}

/// What one run of a program did up to now, in the same way as at its end.
pub(crate) struct SoFar<'a> {
    load: Load,
    per_gb: Duration,
    /// The note of a Python step.
    began: Option<&'a Path>,
}

impl<'a> SoFar<'a> {
    pub fn new(load: Load, per_gb: Duration, began: Option<&'a Path>) -> Self {
        Self {
            load,
            per_gb,
            began,
        }
    }

    /// Like `preflight::weight` at the end, and never more than that will be, except while
    /// the function itself loads a package: the note hears of that afterwards.
    pub fn weight(&self, processor: Option<Duration>) -> f64 {
        let note = self.began.and_then(read);
        // Ending Python can still take as long as starting it.
        let around = |note: Note| note.before.saturating_mul(2).min(MOST_STARTING);
        let starting = processor.and_then(|all| Some(around(note?).min(all)));
        let measured = Measurement {
            file: None,
            ended: Ended::Stopped,
            rows_in: self.load.tables.map(|tables| tables.rows),
            values_in: self.load.tables.map(|tables| tables.values),
            bytes_in: self.load.bytes,
            rows_out: None,
            bytes_out: None,
            took: None,
            processor,
            starting,
            memory: None,
            expected: None,
            per_gb: self.per_gb,
        };
        preflight::weight(&[measured], self.began.is_some())
    }
}

/// What a Python step writes down, as seconds with a space between them.
struct Note {
    /// The processor time before the user's own function began.
    before: Duration,
    /// The time of day then.
    at: Duration,
    /// The processor time after it, if it got that far.
    after: Option<Duration>,
}

fn read(note: &Path) -> Option<Note> {
    // The step could have put a pipe there, and opening one waits forever.
    if !note.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    let file = File::open(note).ok()?;
    file.take(100).read_to_string(&mut text).ok()?;
    let seconds = |text: &str| Duration::try_from_secs_f64(text.parse().ok()?).ok();
    let mut parts = text.trim_end().split(' ').map(seconds);
    Some(Note {
        before: parts.next()??,
        at: parts.next()??,
        after: parts.next().flatten(),
    })
}

impl Run<'_> {
    /// What every run of the program gets. Has to be asked before one starts,
    /// because a program can do anything to its input. `later` is the folder of
    /// which each run gets one file.
    pub fn load(&self, given: &Given, saved: &[SavedInput<'_>], later: Option<&str>) -> Load {
        if self.used.per_gb.is_none() {
            return Load::default();
        }
        let sizes = self.node.inputs.iter().map(|input| {
            if later == Some(&input.name) {
                return Some(0);
            }
            if self.cut.is_some_and(|cut| cut.is_of(input, self.project)) {
                return Some(given.cut.as_ref()?.metadata().ok()?.len());
            }
            if self.project.data_location(input).is_some() {
                // Files on the web have none.
                return Some(self.data.found(&input.node).ok()?.look.as_ref()?.bytes());
            }
            let found = saved.iter().find(|(name, ..)| *name == input.name);
            found.map(|(_, _, look)| look.bytes())
        });
        Load {
            bytes: sizes.sum(),
            tables: count(given.tables.iter().map(|path| tally(path))),
        }
    }

    /// Notes one run of the program, however it ended. `file` is the key of the
    /// file it worked on, in a step with `for_each`.
    pub fn note(
        &self,
        file: Option<String>,
        load: Load,
        spent: OnceLock<Spent>,
        gives: &BTreeMap<String, Type>,
        result: Result<&Saved, &Failure>,
    ) {
        // Without the second, it did not start.
        let (Some(per_gb), Some(Spent { usage, starting })) =
            (self.used.per_gb, spent.into_inner())
        else {
            return;
        };
        if let Ok(mut last) = self.used.last.lock() {
            *last = Some(usage);
        }
        let results = result.ok().map(|saved| &saved.results);
        let results = || results.into_iter().flat_map(BTreeMap::values);
        let tables = results().filter(|result| result.kind.is_table());
        let sizes = gives.iter().map(|(name, kind)| {
            let result = result.ok()?.results.get(name)?;
            files::size(&result.path, kind).ok()
        });
        let came_out = count(tables.map(|result| tally(&result.path)));
        let measurement = Measurement {
            file,
            ended: match result.map_err(|failure| failure.why) {
                Ok(_) => Ended::Done,
                Err(Why::Mistake) => Ended::Failed,
                Err(Why::Stopped) => Ended::Stopped,
                Err(Why::Over(over)) => Ended::Over(over),
                // A program is never weighed that late.
                Err(Why::TooHeavy(..)) => return,
            },
            rows_in: load.tables.map(|tables| tables.rows),
            values_in: load.tables.map(|tables| tables.values),
            bytes_in: load.bytes,
            rows_out: came_out.map(|tables| tables.rows),
            bytes_out: sizes.sum(),
            took: Some(turn::without_turns(&usage)),
            processor: usage.processor,
            starting,
            memory: usage.memory,
            expected: None,
            per_gb,
        };
        self.budget.has_done(&measurement);
        if let Ok(mut all) = self.used.measured.lock() {
            all.push(measurement);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spent(note: &Path) -> Spent {
        let second = Duration::from_secs(1);
        let usage = Usage {
            took: second,
            processor: Some(second),
            ..Usage::default()
        };
        Spent::new(usage, Some(note))
    }

    /// Otherwise a step would pay more than it would have at its end.
    #[test]
    fn what_is_counted_on_the_way_is_never_more_than_at_the_end() {
        let folder = tempfile::tempdir().expect("folder");
        let note = folder.path().join("began");
        let load = Load {
            tables: None,
            bytes: Some(5_000_000_000),
        };
        let second = Duration::from_secs(1);
        let so_far = |began, seconds| {
            let all = Some(Duration::from_secs(seconds));
            SoFar::new(load, second, began).weight(all) / 1e9
        };
        assert!((so_far(None, 3) - 8.0).abs() < 1e-6, "all of it is its own");
        // It has not begun, and loading can take that long.
        assert!((so_far(Some(&note), 3) - 5.0).abs() < 1e-6);
        assert!((so_far(Some(&note), 23) - 8.0).abs() < 1e-6);
        // Ending it can take as long as starting it did.
        std::fs::write(&note, "2 0").expect("write");
        assert!((so_far(Some(&note), 3) - 5.0).abs() < 1e-6);
        assert!((so_far(Some(&note), 30) - 31.0).abs() < 1e-6);
        std::fs::write(&note, "999999 0").expect("write");
        assert!((so_far(Some(&note), 30) - 15.0).abs() < 1e-6);
    }

    /// The code of the step can write anything there.
    #[test]
    fn a_note_that_makes_no_sense_does_no_harm() {
        let folder = tempfile::tempdir().expect("folder");
        let note = folder.path().join("began");
        let long = "1".repeat(1_000_000);
        for text in [
            "", "1", "x y", "-1 -1", "nan nan", "inf inf", "1e300 1", &long,
        ] {
            std::fs::write(&note, text).expect("write");
            let found = spent(&note);
            assert_eq!(found.starting, None, "{text:.20}");
            assert_eq!(found.usage.took, Duration::from_secs(1), "{text:.20}");
        }
        // Never more than all of it, and never longer than it took.
        for text in ["9 0", "9 1e18", "9 99999999999"] {
            std::fs::write(&note, text).expect("write");
            let found = spent(&note);
            assert_eq!(found.starting, Some(Duration::from_secs(1)), "{text}");
            assert!(found.usage.took <= Duration::from_secs(1), "{text}");
        }
    }

    /// It can say that nearly everything was loading, on purpose or by mistake.
    #[test]
    fn a_note_makes_no_more_than_20_seconds_free() {
        let folder = tempfile::tempdir().expect("folder");
        let note = folder.path().join("began");
        let usage = |seconds| Usage {
            took: Duration::from_secs(seconds),
            processor: Some(Duration::from_secs(seconds)),
            ..Usage::default()
        };
        for (text, all, free) in [
            ("999999 0", 60, 20),
            ("999999 0 0", 60, 20),
            ("15 0 50", 60, 20),
            ("999999 0", 19, 19),
            ("3 0 58", 60, 5),
        ] {
            std::fs::write(&note, text).expect("write");
            let found = Spent::new(usage(all), Some(&note));
            assert_eq!(found.starting, Some(Duration::from_secs(free)), "{text}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_note_that_is_no_file_is_not_opened() {
        use nix::sys::stat::Mode;
        let folder = tempfile::tempdir().expect("folder");
        let note = folder.path().join("began");
        // Opening a pipe would wait for a writer who never comes.
        nix::unistd::mkfifo(&note, Mode::S_IRWXU).expect("pipe");
        assert_eq!(spent(&note).starting, None);
        std::fs::remove_file(&note).expect("remove");
        std::fs::write(folder.path().join("other"), "0.5 1").expect("write");
        std::os::unix::fs::symlink(folder.path().join("other"), &note).expect("link");
        assert_eq!(spent(&note).starting, None);
    }
}
