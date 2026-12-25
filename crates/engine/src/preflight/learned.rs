//! Judges a step whose code does not tell how much it does, by what it used in
//! its last run on this computer. Says when that is no longer certain.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use super::{Look, Unknown, What};
use crate::complexity::{
    Amount, Basis, Grade, Growth, Kind, Learned, Open, Part, Since, Starting, Work,
};
use crate::files::{self, Belongs};
use crate::for_each;
use crate::ledger::{Computer, Ended, Ledger, MadeOf, Measurement};
use crate::measure::MOST_STARTING;
use crate::project::{Input, Kind as NodeKind, Node};
use crate::recipe::{self, Data, Key, Recipe};
use crate::run::Step;

/// What learned grades come from.
#[derive(Clone, Copy)]
pub struct Lessons<'a> {
    /// Has to know the computer. Otherwise there is nothing to learn.
    pub ledger: &'a Ledger,
    pub data: &'a Data,
}

/// Up to so many times more data, the work is scaled along. Beyond that, nobody
/// knows how it grows, so the grade says "at least".
const FAR: f64 = 3.0;

/// What a program needs to start and end, and to be noticed. That is no waiting.
const MOMENT: Duration = Duration::from_millis(20);

/// Waiting for less than this makes no step heavier.
const WAITED: f64 = 0.5;

/// What is known about a step before the size of its tables today is.
pub(super) struct Past {
    /// The last run that ended well. For `for_each`, one for each file.
    done: Option<Ran>,
    /// A later one that went over a limit.
    over: Option<Ran>,
    today: Today,
    /// See `Preflight::files`.
    pub files: Vec<(Key, Starting)>,
}

/// What one run used, or all files of a step with `for_each` together.
#[derive(Clone, Copy, Default)]
struct Ran {
    /// The work, as bytes that would take as long to go through.
    work: f64,
    starting: Starting,
    /// In seconds.
    worked: f64,
    waited: f64,
    rows: Option<f64>,
    values: f64,
    bytes: Option<f64>,
}

/// The data of today.
struct Today {
    /// Of all inputs, unless one is not there yet.
    bytes: Option<f64>,
    /// How many of the inputs are tables, and whether others are not.
    tables: usize,
    has_others: bool,
    /// The questions about them, see `question`.
    asked: Vec<String>,
    /// Which of the tables, in their order, are written out for it as another kind of file.
    written: Vec<bool>,
    /// In a step with `for_each`, only what concerns the files.
    files: Option<Files>,
}

/// The files of today, compared with those that were measured.
#[derive(Clone, Copy)]
struct Files {
    is_scaled: bool,
    is_far: bool,
}

impl Ran {
    /// `None` if nobody could measure how long it worked.
    fn new(one: &Measurement, is_python: bool) -> Option<Self> {
        let all = one.processor?;
        let starting = match one.starting {
            Some(starting) => starting,
            // It did not get as far as its own work.
            None if is_python && one.ended != Ended::Done => all.min(MOST_STARTING),
            None => Duration::ZERO,
        };
        let worked = all.saturating_sub(starting);
        let starting = all - worked;
        // A measurement from before this was noted has all of it as loading.
        let reading = one.reading.unwrap_or_default().min(starting);
        let took = one.took.unwrap_or_default();
        Some(Self {
            work: work(worked, one.per_gb),
            starting: Starting {
                times: 1,
                loading: work(starting - reading, one.per_gb),
                reading: work(reading, one.per_gb),
            },
            worked: worked.as_secs_f64(),
            waited: took.saturating_sub(worked + MOMENT).as_secs_f64(),
            rows: one.rows_in.map(|rows| rows as f64),
            values: one.values_in.unwrap_or(0) as f64,
            bytes: one.bytes_in.map(|bytes| bytes as f64),
        })
    }

    fn plus(self, other: Self) -> Self {
        let both = |one: Option<f64>, other: Option<f64>| Some(one? + other?);
        Self {
            work: self.work + other.work,
            starting: self.starting.plus(other.starting),
            worked: self.worked + other.worked,
            waited: self.waited + other.waited,
            rows: None,
            values: self.values + other.values,
            bytes: both(self.bytes, other.bytes),
        }
    }

    fn sum(all: impl Iterator<Item = Self>) -> Option<Self> {
        all.reduce(Self::plus)
    }

    /// The data that it went through then.
    fn data(self) -> Amount {
        Amount {
            bytes: self.bytes.unwrap_or(0.0),
            values: self.values,
            extra: 0.0,
        }
    }
}

/// Turns the time that a processor worked into the bytes that would take as long to go
/// through.
pub(crate) fn work(worked: Duration, per_gb: Duration) -> f64 {
    worked.as_secs_f64() / per_gb.as_secs_f64().max(1e-6) * 1e9
}

/// How heavy a run of a program turned out, for its grade and for `try`. For a step with
/// `for_each`, all its files together. Loading is not in it, and what loading was, the step
/// says itself. So nothing that somebody pays may come from here, see `paid`.
pub fn weight(measured: &[Measurement], is_python: bool) -> f64 {
    let ran = measured.iter().filter_map(|one| Ran::new(one, is_python));
    let amounts = ran.map(|ran| Amount {
        extra: ran.work,
        ..ran.data()
    });
    amounts.map(Amount::weight).sum()
}

/// What a wallet pays for one run of a program: the data that it got, and all that the
/// processors did for it, from its start until nothing of it was left. The step cannot
/// change any of that.
pub(crate) fn paid(one: &Measurement) -> f64 {
    let all = one.processor.map(|all| Amount {
        bytes: one.bytes_in.unwrap_or(0) as f64,
        values: one.values_in.unwrap_or(0) as f64,
        extra: work(all, one.per_gb),
    });
    all.map_or(0.0, Amount::weight)
}

/// The newest run that ended well, and a newer one that went over a limit.
fn newest<'m>(
    all: impl Iterator<Item = &'m Measurement>,
    is_python: bool,
) -> (Option<Ran>, Option<Ran>) {
    let (mut done, mut over) = (None, None);
    for one in all {
        let place = match one.ended {
            Ended::Done => &mut done,
            _ => &mut over,
        };
        if place.is_none() {
            *place = Ran::new(one, is_python);
        }
    }
    (done, over)
}

impl Past {
    /// Looks up what the ledger knows about a step. `usual` is the reason why
    /// nobody knows it otherwise. Also returns questions about the tables that it
    /// gets, to ask the engine.
    pub fn find(
        look: &Look<'_>,
        lessons: Lessons<'_>,
        node: &Node,
        unknown: &BTreeMap<&str, Unknown>,
        usual: Unknown,
    ) -> Result<(Self, Vec<Step>), Unknown> {
        let Lessons { ledger, data } = lessons;
        let (Some(before), Some(computer), NodeKind::Command(command)) =
            (look.before, ledger.computer(), &node.kind)
        else {
            return Err(usual);
        };
        let is_python = command.python.is_some();
        let recipe = before
            .recipes
            .get(&node.name)
            .and_then(|it| it.as_ref().ok());
        // Only the sources that ran this time, or all that could.
        let ways = match recipe {
            Some(recipe) => vec![with_sources_of(node, recipe)],
            None => super::ways(node),
        };
        let is_sure = ways.len() == 1;
        let ways = ways.iter().filter_map(|node| {
            let recipe = recipe::without_data(look.project, node, data, before.store);
            let made_of = MadeOf::new(&recipe.ok()?.ok()?);
            // A ledger that cannot be read is as good as none.
            let known = ledger.last_measured(&node.name, &made_of, computer);
            let mut known = known.unwrap_or_default();
            known.retain(|one| one.processor.is_some());
            Some((node, made_of, known))
        });
        let ways: Vec<_> = ways.collect();
        let known = ways.iter().find(|(_, _, known)| !known.is_empty());
        let Some((node, made_of, known)) = known.or(ways.first()) else {
            return Err(usual);
        };
        if known.is_empty() {
            let grade = grade_before(ledger, &node.name, made_of, computer, is_python);
            let Some(grade) = grade else {
                return Err(usual);
            };
            let now = recipe::without_data(look.project, node, data, before.store);
            let now = now.ok().and_then(Result::ok);
            let then = ledger.last_recipe(&node.name).ok().flatten();
            let what = then.zip(now).map(|(then, now)| what_changed(&then, &now));
            return Err(Unknown::Changed(what.unwrap_or(What::Several), grade));
        }

        if command.for_each.is_some() {
            let recipe = recipe.ok_or(Unknown::Input)?;
            let files = for_each::files(look.project, data, before.store, node, command, recipe);
            let files = files.ok_or(Unknown::Input)?;
            let mut past = Self::of_files(&files, known, is_python).ok_or(usual)?;
            if !command.reuse {
                past.files.clear();
            }
            return Ok((past, Vec::new()));
        }

        let (done, over) = newest(known.iter(), is_python);
        let is_table = |input: &&Input| look.project.source(input).1.is_table();
        let is_written = |input: &Input| {
            let is_remote = look.project.data_location(input);
            is_remote.is_some_and(recipe::is_remote)
                || command.converts(&input.name, look.project.source(input).1)
        };
        let tables: Vec<&Input> = node.inputs.iter().filter(is_table).collect();
        let sizes = node.inputs.iter().map(|input| look.size(input, data));
        let today = Today {
            // Nobody knows yet which of several sources it gets.
            bytes: sizes.sum::<Option<f64>>().filter(|_| is_sure),
            tables: tables.len(),
            has_others: tables.len() < node.inputs.len(),
            written: tables.iter().map(|input| is_written(input)).collect(),
            files: None,
            asked: Vec::new(),
        };
        let questions: Vec<Step> = match is_sure {
            true => tables
                .into_iter()
                .filter_map(|input| look.table(node, input, unknown))
                .collect(),
            false => Vec::new(),
        };
        let today = Today {
            asked: questions.iter().map(|step| step.name.clone()).collect(),
            ..today
        };
        let past = Self {
            done,
            over,
            today,
            files: Vec::new(),
        };
        Ok((past, questions))
    }

    /// Adds up what is known about the files of today. New ones count like the
    /// others, by their size.
    fn of_files(files: &[(Key, u64)], known: &[Measurement], is_python: bool) -> Option<Self> {
        let mut by_file: BTreeMap<&str, Vec<&Measurement>> = BTreeMap::new();
        for one in known {
            let file = one.file.as_deref()?;
            by_file.entry(file).or_default().push(one);
        }
        let last = |all: &Vec<&Measurement>| match newest(all.iter().copied(), is_python) {
            (Some(done), Some(over)) if over.work > done.work => Some((over, true)),
            (Some(done), _) => Some((done, false)),
            (None, over) => Some((over?, true)),
        };
        let ran: BTreeMap<&str, (Ran, bool)> = by_file
            .iter()
            .filter_map(|(file, all)| Some((*file, last(all)?)))
            .collect();

        let (mut same, mut new) = (Vec::new(), Vec::new());
        for (key, bytes) in files {
            match ran.get(&key.to_string()[..]) {
                Some(found) => same.push(*found),
                None => new.push(*bytes as f64),
            }
        }
        // If none is the same, all that were ever measured say what files are like.
        let like: Vec<Ran> = match same.is_empty() {
            true => ran.values().map(|(ran, _)| *ran).collect(),
            false => same.iter().map(|(ran, _)| *ran).collect(),
        };
        let all = Ran::sum(like.iter().copied())?;
        let new_bytes: f64 = new.iter().sum();
        // A new file takes as long to load as any other, however large it is, and as long to
        // read the other tables. With other tables, all files are new and count as larger.
        let one = 1.0 / like.len() as f64;
        let grown = match all.bytes {
            Some(bytes) if bytes > 0.0 && same.is_empty() => {
                new_bytes / new.len().max(1) as f64 / (bytes * one)
            }
            _ => 1.0,
        };
        let starting = Starting {
            times: 1,
            loading: all.starting.loading * one,
            reading: all.starting.reading * one * grown,
        };
        let guess = |size: &f64| {
            let times = match all.bytes {
                Some(bytes) if bytes > 0.0 => size / bytes,
                _ => one,
            };
            Ran {
                work: all.work * times,
                starting,
                bytes: Some(*size),
                ..Ran::default()
            }
        };
        let total = files.iter().map(|(_, bytes)| *bytes as f64).sum::<f64>();
        let is_far = match all.bytes {
            Some(bytes) => {
                let largest = like.iter().filter_map(|ran| ran.bytes).fold(0.0, f64::max);
                new.iter().any(|size| *size > largest * FAR) || total > bytes * FAR
            }
            // It also gets something of which nobody knows the size.
            None => files.len() as f64 > like.len() as f64 * FAR,
        };

        let is_over = same.iter().any(|(_, is_over)| *is_over);
        let measured = same.iter().map(|(ran, _)| *ran);
        let mut sum = Ran::sum(measured.chain(new.iter().map(guess)))?;
        if same.is_empty() {
            (sum.worked, sum.waited) = (all.worked, all.waited);
        }
        sum.bytes = Some(total);
        let starting = files.iter().map(|(key, _)| {
            let known = ran.get(&key.to_string()[..]);
            (key.clone(), known.map_or(starting, |(ran, _)| ran.starting))
        });
        // Of other programs, nothing is known that would be left out.
        let files = match is_python {
            true => starting.collect(),
            false => Vec::new(),
        };
        let today = Today {
            bytes: sum.bytes,
            tables: 0,
            has_others: true,
            written: Vec::new(),
            asked: Vec::new(),
            files: Some(Files {
                is_scaled: !new.is_empty(),
                is_far: new_bytes > 0.0 && is_far,
            }),
        };
        let (done, over) = match is_over {
            true => (None, Some(sum)),
            false => (Some(sum), None),
        };
        Some(Self {
            done,
            over,
            today,
            files,
        })
    }

    /// The work of today. `tables` has the answers of the engine.
    pub fn judge(&self, answers: &BTreeMap<String, Work>) -> Work {
        let asked = self.today.asked.iter();
        let tables: Vec<&Work> = asked.filter_map(|name| answers.get(name)).collect();
        let is_complete = tables.len() == self.today.tables;
        let rows = tables.iter().fold(0.0, |rows, table| rows + table.rows);
        let times = |ran: &Ran| self.today.times(ran, is_complete.then_some(rows));
        let more = |ran: &Ran| scale(times(ran).unwrap_or(1.0));
        let scaled = |ran: &Ran| ran.work * more(ran);

        // What was stopped says more only if it was heavier by then.
        let (ran, is_over) = match (&self.done, &self.over) {
            (Some(done), Some(over)) if scaled(over) <= scaled(done) => (done, false),
            (_, Some(over)) => (over, true),
            (Some(done), None) => (done, false),
            (None, None) => (&Ran::default(), true),
        };
        let times = times(ran);
        let open = if is_over {
            Some(Open::Limit)
        } else if times.is_none() {
            Some(Open::Unseen)
        } else if times > Some(FAR) || self.today.files.is_some_and(|files| files.is_far) {
            Some(Open::Larger)
        } else if ran.waited > ran.worked && ran.waited >= WAITED {
            Some(Open::Waited)
        } else {
            None
        };
        let is_scaled = match self.today.files {
            Some(files) => files.is_scaled,
            None => times.is_some_and(|times| times != 1.0),
        };

        let part = |kind, amount| Part {
            kind,
            amount,
            growth: Growth::default(),
            rows,
        };
        let work = Amount {
            extra: scaled(ran),
            ..Amount::default()
        };
        // As much as a query would count for the same data.
        let through = match is_complete && self.today.bytes.is_some() {
            true => {
                let parts = tables.iter().flat_map(|table| &table.parts);
                let parts = parts.filter(|part| part.kind == Kind::Through);
                let mut all: Amount = parts.map(|part| part.amount).sum();
                if self.today.tables == 0 {
                    all.bytes += self.today.bytes.unwrap_or(0.0);
                }
                all
            }
            false => ran.data(),
        };
        let written = tables.iter().zip(&self.today.written);
        let written = written.filter(|(_, is_written)| is_complete && **is_written);
        let written = written.flat_map(|(table, _)| &table.parts);
        let written = written.filter(|part| part.kind == Kind::Save);
        let written: Amount = written.map(|part| part.amount).sum();
        let largest = tables
            .iter()
            .max_by(|one, other| one.rows.total_cmp(&other.rows));
        let basis = tables.iter().map(|table| table.basis).max();
        Work {
            rows,
            columns: largest.map_or(0, |table| table.columns),
            basis: basis.unwrap_or(Basis::Counted),
            parts: vec![
                part(Kind::Learned, work),
                part(Kind::Through, through),
                part(Kind::Save, written),
            ],
            open,
            learned: Some(match is_scaled {
                true => Learned::Scaled,
                false => Learned::AsBefore,
            }),
            starting: Starting {
                reading: ran.starting.reading * more(ran),
                ..ran.starting
            },
            by_code: None,
            // With as many rows as then, there can still be more in one table and fewer in
            // another.
            since: times
                .filter(|times| {
                    let is_other = self.today.bytes.is_some() && self.today.bytes != ran.bytes;
                    self.today.files.is_none() && (*times != 1.0 || is_other)
                })
                .map(|times| Since {
                    times,
                    counted: scale(times),
                }),
        }
    }
}

impl Today {
    /// How many times more data there is than in that run, if that is known.
    /// Tables are compared by their rows, because the same rows can take more or
    /// less room.
    fn times(&self, ran: &Ran, rows: Option<f64>) -> Option<f64> {
        if self.files.is_some() || (self.bytes.is_some() && self.bytes == ran.bytes) {
            return Some(1.0);
        }
        let times = |now: Option<f64>, then: Option<f64>| Some(now?.max(1.0) / then?.max(1.0));
        let bytes = times(self.bytes, ran.bytes);
        let rows = times(rows, ran.rows);
        match (self.tables > 0, self.has_others) {
            (true, false) => rows.or(bytes),
            // The rows of a large table are not always counted.
            (true, true) => Some(f64::max(rows.or(bytes)?, bytes?)),
            _ => bytes,
        }
    }
}

/// The node, with only those sources of its inputs that ran.
fn with_sources_of(node: &Node, recipe: &Recipe) -> Node {
    let mut node = node.clone();
    let is_from = |input: &Input| recipe.source(&input.name) == Some(&input.node);
    node.inputs.retain(is_from);
    node
}

/// With much less data, nobody knows how much of the work is left either. This
/// rather says too much.
fn scale(times: f64) -> f64 {
    times.max(1.0 / FAR)
}

/// Which part of a program is not as it was. The data that it gets does not count.
fn what_changed(then: &Recipe, now: &Recipe) -> What {
    let (then, now) = (then.parts(), now.parts());
    let names: BTreeSet<&String> = then.keys().chain(now.keys()).collect();
    let changed = names
        .into_iter()
        .filter(|name| then.get(*name) != now.get(*name));
    let kinds = changed.filter_map(|name| match name.split(' ').next()? {
        "input" | "name" => None,
        "code" | "file" | "run" => Some(What::Code),
        "setting" => Some(What::Settings),
        "packages" | "python" => Some(What::Packages),
        _ => Some(What::Several),
    });
    let kinds: BTreeSet<What> = kinds.collect();
    match kinds.len() {
        1 => kinds.into_iter().next().unwrap_or(What::Several),
        _ => What::Several,
    }
}

/// How heavy a step was with the code, settings or packages it had before.
fn grade_before(
    ledger: &Ledger,
    node: &str,
    now: &MadeOf,
    computer: &Computer,
    is_python: bool,
) -> Option<Grade> {
    let known = ledger.measured_before(node, now, computer).ok()?;
    let mut by_file: BTreeMap<&Option<String>, Vec<&Measurement>> = BTreeMap::new();
    for one in &known {
        by_file.entry(&one.file).or_default().push(one);
    }
    let files = by_file.into_values().filter_map(|all| {
        let (done, over) = newest(all.into_iter(), is_python);
        done.or(over)
    });
    let ran = Ran::sum(files)?;
    let extra = ran.work;
    Some(
        Amount {
            extra,
            ..ran.data()
        }
        .grade(),
    )
}

impl Look<'_> {
    /// The size of what an input is kept as, if it is there.
    pub(super) fn size(&self, input: &Input, data: &Data) -> Option<f64> {
        let bytes = match self.project.data_location(input) {
            Some(_) => data.found(&input.node).ok()?.look.as_ref()?.bytes(),
            None => {
                let (path, _) = self.saved(input).ok()??;
                files::look(&path, Belongs::ToStore).ok()?.bytes()
            }
        };
        Some(bytes as f64)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Its note can be missing because the step deleted it.
    #[test]
    fn a_python_step_that_fails_without_a_note_still_has_a_grade() {
        let failed = |seconds| Measurement {
            file: None,
            ended: Ended::Failed,
            rows_in: None,
            values_in: None,
            bytes_in: None,
            rows_out: None,
            bytes_out: None,
            took: Some(Duration::from_secs(seconds)),
            processor: Some(Duration::from_secs(seconds)),
            starting: None,
            reading: None,
            memory: None,
            expected: None,
            per_gb: Duration::from_secs(1),
        };
        assert!(weight(&[failed(19)], true) < 1.0);
        assert!((weight(&[failed(60)], true) - 40e9).abs() < 1.0);
    }

    /// Every run for a file reads the same other tables. Those grow only if all files are new.
    #[test]
    fn a_large_new_file_makes_reading_no_longer() {
        let key = |code: &str| {
            let recipe = json!({ "parts": { "code": code }, "made_by": {} });
            let recipe: Recipe = serde_json::from_value(recipe).expect("a recipe");
            recipe.key()
        };
        let ran = |code: &str| Measurement {
            file: Some(key(code).to_string()),
            ended: Ended::Done,
            rows_in: None,
            values_in: None,
            bytes_in: Some(100),
            rows_out: None,
            bytes_out: None,
            took: None,
            processor: Some(Duration::from_secs(4)),
            starting: Some(Duration::from_secs(3)),
            reading: Some(Duration::from_secs(2)),
            memory: None,
            expected: None,
            per_gb: Duration::from_secs(1),
        };
        let known = [ran("a"), ran("b")];
        for (files, loading, reading) in [
            (vec![("a", 100), ("b", 100)], 2e9, 4e9),
            (vec![("a", 100), ("new", 9000)], 2e9, 4e9),
            (vec![("new", 250), ("newer", 150)], 2e9, 8e9),
        ] {
            let files: Vec<_> = files
                .iter()
                .map(|(code, bytes)| (key(code), *bytes))
                .collect();
            let past = Past::of_files(&files, &known, true).expect("known");
            let starting = past.judge(&BTreeMap::new()).starting;
            let expected = Starting {
                times: 2,
                loading,
                reading,
            };
            assert_eq!(starting, expected);
            let each = past.files.iter().map(|(_, starting)| *starting);
            assert_eq!(each.sum::<Starting>(), expected);
        }
    }

    /// The step says itself what loading was. That is for its grade only.
    #[test]
    fn what_is_paid_does_not_depend_on_what_the_step_says() {
        let ran = |starting| Measurement {
            file: None,
            ended: Ended::Done,
            rows_in: Some(10),
            values_in: Some(20),
            bytes_in: Some(3_000_000_000),
            rows_out: None,
            bytes_out: None,
            took: None,
            processor: Some(Duration::from_secs(8)),
            starting,
            reading: None,
            memory: None,
            expected: None,
            per_gb: Duration::from_secs(2),
        };
        for starting in [None, Some(1), Some(8), Some(99)] {
            let ran = ran(starting.map(Duration::from_secs));
            assert_eq!(paid(&ran), 7e9, "{starting:?}");
        }
        assert_eq!(weight(&[ran(Some(Duration::from_secs(8)))], true), 3e9);
    }
}
