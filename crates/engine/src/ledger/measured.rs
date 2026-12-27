//! Remembers what steps really used, and finds what still says something about a
//! step: the same code, settings and packages, measured on this computer.

use std::collections::BTreeSet;
use std::time::Duration;

use rusqlite::{Row, ToSql, params, params_from_iter};
use serde::Serialize;

use super::{Computer, Ledger, NewRun};
use crate::limits::{Limit, Over, SetBy};
use crate::recipe::{JOINED_BY, Recipe};

/// What a step is made of: its code, settings and packages, but not the data
/// that goes into it. A measurement says nothing about a step that is made of
/// something else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MadeOf(String);

impl MadeOf {
    /// The recipe of the step, or of one of its files. Both give the same.
    pub fn new(recipe: &Recipe) -> Self {
        let is_data = |name: &str| {
            name.starts_with("input ") || name.starts_with("name ") || name == JOINED_BY
        };
        let parts = recipe.parts().iter();
        let parts: Vec<_> = parts.filter(|(name, _)| !is_data(name)).collect();
        Self(blake3::hash(&json(&parts)).to_string())
    }
}

/// What one run of a step really used, or one file of a step with `for_each`.
/// `None` where nobody could measure it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measurement {
    /// The key of the file's own recipe, in a step with `for_each`.
    pub file: Option<String>,
    pub ended: Ended,
    pub rows_in: Option<u64>,
    /// Rows times columns.
    pub values_in: Option<u64>,
    pub bytes_in: Option<u64>,
    pub rows_out: Option<u64>,
    pub bytes_out: Option<u64>,
    /// From start to end, without installing packages and without waiting for a turn on
    /// the processor, as far as the system tells that. Much more than `processor` if it
    /// mostly waited for something else.
    pub took: Option<Duration>,
    /// What all its processes worked, added up.
    pub processor: Option<Duration>,
    /// The part of `processor` that is not its own work: starting Python, loading
    /// packages, and ending both.
    pub starting: Option<Duration>,
    /// The part of `starting` for reading the input tables. That takes longer with more
    /// data, and loading packages does not.
    pub reading: Option<Duration>,
    /// The most memory that all its processes had together, in bytes.
    pub memory: Option<u64>,
    /// The weight that was worked out before it ran, in bytes.
    pub expected: Option<u64>,
    /// How long this computer needs for 1 GB, from `Computer::per_gb`. Turns
    /// `processor` into bytes.
    pub per_gb: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    Done,
    Failed,
    /// The user stopped it.
    Stopped,
    /// It went over a limit, so it would have needed at least this much.
    Over(Over),
}

const ENDS: &[(Ended, &str)] = &[
    (Ended::Done, "done"),
    (Ended::Failed, "failed"),
    (Ended::Stopped, "stopped"),
];

const SET_BY: &[(SetBy, &str)] = &[
    (SetBy::Project, "project"),
    (SetBy::User, "user"),
    (SetBy::Computer, "computer"),
];

impl Ended {
    /// One word, or such as `over memory 4000000000 user`. Times are in
    /// microseconds.
    pub(super) fn to_text(self) -> String {
        let (which, most, set_by) = match self {
            Self::Over(Over::Time(limit)) => ("time", micros(limit.most), limit.set_by),
            Self::Over(Over::Memory(limit)) => ("memory", whole(limit.most), limit.set_by),
            Self::Over(Over::Disk(limit)) => ("disk", whole(limit.most), limit.set_by),
            Self::Over(Over::Room(limit)) => ("room", whole(limit.most), limit.set_by),
            _ => {
                let found = ENDS.iter().find(|(ended, _)| *ended == self);
                return found.map_or("", |(_, name)| name).to_owned();
            }
        };
        let who = SET_BY.iter().find(|(found, _)| *found == set_by);
        format!("over {which} {most} {}", who.map_or("", |(_, name)| name))
    }

    pub(super) fn parse(text: &str) -> Option<Self> {
        let Some(over) = text.strip_prefix("over ") else {
            let found = ENDS.iter().find(|(_, name)| *name == text);
            return found.map(|(ended, _)| *ended);
        };
        let [which, most, who] = over.split(' ').collect::<Vec<_>>()[..] else {
            return None;
        };
        let most: u64 = most.parse().ok()?;
        let (set_by, _) = *SET_BY.iter().find(|(_, name)| *name == who)?;
        let bytes = Limit { most, set_by };
        Some(Self::Over(match which {
            "time" => Over::Time(Limit {
                most: Duration::from_micros(most),
                set_by,
            }),
            "memory" => Over::Memory(bytes),
            "disk" => Over::Disk(bytes),
            "room" => Over::Room(bytes),
            _ => return None,
        }))
    }
}

/// How long a key is. Anything longer is not from us, and is never loaded.
const KEY: usize = blake3::OUT_LEN * 2;

/// A measurement the way it is stored, without what it belongs to.
#[derive(Serialize)]
struct Stored {
    file: String,
    ended: String,
    /// In the order of `NUMBERS`.
    numbers: [Option<i64>; 10],
    per_gb: i64,
    /// In microseconds. Left out if there is none, because the seals of measurements from
    /// before this was noted are made without it.
    #[serde(skip_serializing_if = "Option::is_none")]
    reading: Option<i64>,
}

const NUMBERS: &str = "rows_in, values_in, bytes_in, rows_out, bytes_out,
                       took, processor, starting, memory, expected";

impl Stored {
    fn new(one: &Measurement) -> Self {
        let number = |number: Option<u64>| number.map(whole);
        let time = |time: Option<Duration>| time.map(micros);
        Self {
            file: one.file.clone().unwrap_or_default(),
            ended: one.ended.to_text(),
            numbers: [
                number(one.rows_in),
                number(one.values_in),
                number(one.bytes_in),
                number(one.rows_out),
                number(one.bytes_out),
                time(one.took),
                time(one.processor),
                time(one.starting),
                number(one.memory),
                number(one.expected),
            ],
            per_gb: micros(one.per_gb),
            reading: time(one.reading),
        }
    }

    /// From the columns `file`, `ended`, `per_gb`, `NUMBERS` and `reading`.
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        let mut numbers = [None; 10];
        for (index, number) in numbers.iter_mut().enumerate() {
            *number = row.get(3 + index)?;
        }
        Ok(Self {
            file: row.get(0)?,
            ended: row.get(1)?,
            per_gb: row.get(2)?,
            reading: row.get(3 + numbers.len())?,
            numbers,
        })
    }

    /// `None` if this Cakrawala never writes such a one.
    fn measurement(self) -> Option<Measurement> {
        let number = |number: Option<i64>| number.and_then(|number| u64::try_from(number).ok());
        let time = |time| number(time).map(Duration::from_micros);
        let [
            rows_in,
            values_in,
            bytes_in,
            rows_out,
            bytes_out,
            took,
            processor,
            starting,
            memory,
            expected,
        ] = self.numbers;
        Some(Measurement {
            file: Some(self.file).filter(|file| !file.is_empty()),
            ended: Ended::parse(&self.ended)?,
            rows_in: number(rows_in),
            values_in: number(values_in),
            bytes_in: number(bytes_in),
            rows_out: number(rows_out),
            bytes_out: number(bytes_out),
            took: time(took),
            processor: time(processor),
            starting: time(starting),
            reading: time(self.reading),
            memory: number(memory),
            expected: number(expected),
            per_gb: time(Some(self.per_gb))?,
        })
    }

    /// Only this computer can make this one, and only for this step and run.
    /// So nobody can change a measurement or give it to another step.
    fn seal(&self, node: &str, made_of: &MadeOf, run: i64, computer: &Computer) -> String {
        computer.seal(&json(&(node, &made_of.0, run, self)))
    }
}

/// SQLite has no larger numbers.
fn whole(number: u64) -> i64 {
    i64::try_from(number).unwrap_or(i64::MAX)
}

fn micros(time: Duration) -> i64 {
    i64::try_from(time.as_micros()).unwrap_or(i64::MAX)
}

fn json(value: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(value).expect("text and numbers always become JSON")
}

impl Ledger {
    /// Adds a run like `add`, and what it used: one measurement, or one for each
    /// file that ran.
    pub(crate) fn add_measured(
        &mut self,
        new: &NewRun<'_>,
        made_of: &MadeOf,
        computer: &Computer,
        measurements: &[Measurement],
    ) -> rusqlite::Result<()> {
        let change = self.change()?;
        let run = super::add_run(&change, new, Some(computer))?;
        // A row that is there already is not from us, because the run is new.
        let mut add = change.prepare(&format!(
            "INSERT OR REPLACE INTO measured
             (node, made_of, computer, run, seal, file, ended, per_gb, reading, {NUMBERS})
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
        ))?;
        for one in measurements {
            let stored = Stored::new(one);
            let seal = stored.seal(new.node, made_of, run, computer);
            let own = params![
                new.node,
                made_of.0,
                computer.name(),
                run,
                seal,
                stored.file,
                stored.ended,
                stored.per_gb,
                stored.reading
            ];
            let numbers = stored.numbers.iter().map(|number| number as &dyn ToSql);
            add.execute(params_from_iter(own.iter().copied().chain(numbers)))?;
        }
        drop(add);
        change.commit()
    }

    /// The last time that a step ran to its end, and before that a later one that
    /// went over a limit, if there is one. For a step with `for_each`, that is so
    /// for each file it ever worked on, also for files that are gone by now.
    /// Compare `file` with the files of today before adding them up. A branch asks the
    /// project about what it does not know itself.
    pub fn last_measured(
        &self,
        node: &str,
        made_of: &MadeOf,
        computer: &Computer,
    ) -> rusqlite::Result<Vec<Measurement>> {
        let mut found = Vec::new();
        let (mut done, mut over) = (BTreeSet::new(), BTreeSet::new());
        let mut add = |one: Measurement| {
            let is_news = !done.contains(&one.file)
                && match one.ended {
                    Ended::Done => done.insert(one.file.clone()),
                    Ended::Over(_) => over.insert(one.file.clone()),
                    Ended::Failed | Ended::Stopped => false,
                };
            if is_news {
                found.push(one);
            }
        };
        self.each_measured(node, made_of, computer, |one| {
            add(one);
            true
        })?;
        if let Some(project) = &self.of_project {
            let known = project.last_measured(node, made_of, computer)?;
            known.into_iter().for_each(add);
        }
        Ok(found)
    }

    /// The same for what the step was made of before `now`.
    pub fn measured_before(
        &self,
        node: &str,
        now: &MadeOf,
        computer: &Computer,
    ) -> rusqlite::Result<Vec<Measurement>> {
        /// Those that tell nothing, or that somebody else put there.
        const MOST: usize = 20;
        let mut find = self.db()?.prepare(&format!(
            "SELECT made_of FROM measured
             WHERE node = ? AND computer = ? AND made_of <> ?
             AND octet_length(made_of) = {KEY}
             GROUP BY made_of ORDER BY max(run) DESC LIMIT {MOST}"
        ))?;
        for one in find.query_map([node, computer.name(), &now.0], |row| row.get(0))? {
            let found = self.last_measured(node, &MadeOf(one?), computer)?;
            if !found.is_empty() {
                return Ok(found);
            }
        }
        Ok(Vec::new())
    }

    /// Everything measured for a step, however it ended. The newest comes first,
    /// and there are at most this many.
    pub fn measurements(
        &self,
        node: &str,
        made_of: &MadeOf,
        computer: &Computer,
        most: usize,
    ) -> rusqlite::Result<Vec<Measurement>> {
        let mut found = Vec::new();
        self.each_measured(node, made_of, computer, |one| {
            let is_wanted = found.len() < most;
            if is_wanted {
                found.push(one);
            }
            is_wanted
        })?;
        Ok(found)
    }

    /// Calls `with` for each one that counts, from the newest to the oldest,
    /// until it returns false.
    fn each_measured(
        &self,
        node: &str,
        made_of: &MadeOf,
        computer: &Computer,
        mut with: impl FnMut(Measurement) -> bool,
    ) -> rusqlite::Result<()> {
        let mut find = self.db()?.prepare(&format!(
            "SELECT file, ended, per_gb, {NUMBERS}, reading, run, seal FROM measured
             WHERE node = ? AND made_of = ? AND computer = ?
             AND octet_length(file) <= {KEY} AND octet_length(ended) <= {KEY}
             AND octet_length(seal) = {KEY}
             ORDER BY run DESC, file DESC"
        ))?;
        let mut rows = find.query(params![node, made_of.0, computer.name()])?;
        while let Some(row) = rows.next()? {
            let read = || -> rusqlite::Result<_> {
                Ok((Stored::read(row)?, row.get("run")?, row.get("seal")?))
            };
            // Values of the wrong kind are not from us either.
            let Ok((stored, run, seal)) = read() else {
                continue;
            };
            let seal: String = seal;
            if stored.seal(node, made_of, run, computer) != seal {
                continue;
            }
            if let Some(one) = stored.measurement()
                && !with(one)
            {
                break;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;
    use serde_json::json;

    use super::*;
    use crate::ledger::Outcome;
    use crate::ledger::tests::new;
    use crate::store::Store;

    struct Place {
        folder: tempfile::TempDir,
        store: Store,
        computer: Computer,
    }

    fn place() -> Place {
        let folder = tempfile::tempdir().expect("folder");
        Place {
            store: Store::new(&folder.path().join("project")),
            computer: computer(&folder, "home"),
            folder,
        }
    }

    fn computer(folder: &tempfile::TempDir, home: &str) -> Computer {
        Computer::this(&folder.path().join(home)).expect("computer")
    }

    fn made_of(parts: serde_json::Value) -> MadeOf {
        let recipe = json!({ "parts": parts, "made_by": {} });
        MadeOf::new(&serde_json::from_value(recipe).expect("recipe"))
    }

    fn code(text: &str) -> MadeOf {
        made_of(json!({ "code": text }))
    }

    fn measurement(rows: u64) -> Measurement {
        Measurement {
            file: None,
            ended: Ended::Done,
            rows_in: Some(rows),
            values_in: Some(2 * rows),
            bytes_in: Some(16 * rows),
            rows_out: Some(3),
            bytes_out: Some(24),
            took: Some(Duration::from_millis(2500)),
            processor: Some(Duration::from_micros(1_200_001)),
            starting: Some(Duration::from_millis(900)),
            reading: Some(Duration::from_millis(300)),
            memory: Some(300_000_000),
            expected: Some(5_000),
            per_gb: Duration::from_millis(570),
        }
    }

    fn of_file(file: &str, rows: u64) -> Measurement {
        Measurement {
            file: Some(file.to_owned()),
            ..measurement(rows)
        }
    }

    fn ended(ended: Ended) -> Measurement {
        Measurement {
            ended,
            ..measurement(1)
        }
    }

    impl Place {
        fn ledger(&self) -> Ledger {
            Ledger::open(&self.store).expect("open")
        }

        /// The step `a` with this code ran.
        fn ran(&self, text: &str, measurements: &[Measurement]) {
            let run = new("k", Outcome::Done);
            self.ledger()
                .add_measured(&run, &code(text), &self.computer, measurements)
                .expect("add");
        }

        fn last(&self, node: &str, made_of: &MadeOf) -> Vec<Measurement> {
            self.ledger()
                .last_measured(node, made_of, &self.computer)
                .expect("read")
        }

        /// What a stranger can do to a ledger.
        fn forge(&self, sql: &str) {
            let path = self.store.own_file("ledger.db").expect("path");
            let db = Connection::open(path).expect("open");
            db.execute_batch(sql).expect("forge");
        }
    }

    #[test]
    fn the_last_measurement_comes_back_as_it_was() {
        let place = place();
        place.ran("x", &[measurement(10)]);
        place.ran("x", &[measurement(20)]);
        assert_eq!(place.last("a", &code("x")), [measurement(20)]);
        // The run itself is there too.
        assert!(place.ledger().last_run("a").expect("read").is_some());

        let nothing = Measurement {
            rows_in: None,
            values_in: None,
            bytes_in: None,
            rows_out: None,
            bytes_out: None,
            took: None,
            processor: None,
            starting: None,
            reading: None,
            memory: None,
            expected: None,
            ..measurement(1)
        };
        place.ran("x", std::slice::from_ref(&nothing));
        assert_eq!(place.last("a", &code("x")), [nothing]);
    }

    /// One new file does not say how heavy all of them are.
    #[test]
    fn a_branch_asks_the_project_about_each_file_that_it_does_not_know() {
        let place = place();
        place.ran("x", &[of_file("one", 10), of_file("two", 20)]);
        let branch = Place {
            store: Store::new(&place.folder.path().join("branch")),
            computer: computer(&place.folder, "home"),
            folder: tempfile::tempdir().expect("folder"),
        };
        branch.ran("x", &[of_file("two", 21), of_file("three", 30)]);
        let ledger = Ledger {
            of_project: Some(Box::new(place.ledger())),
            ..branch.ledger()
        };
        let known = ledger.last_measured("a", &code("x"), &place.computer);
        let mut known = known.expect("read");
        known.sort_by_key(|one| one.rows_in);
        let expected = [of_file("one", 10), of_file("two", 21), of_file("three", 30)];
        assert_eq!(known, expected);
    }

    #[test]
    fn only_the_same_step_with_the_same_code_counts() {
        let place = place();
        place.ran("x", &[measurement(10)]);
        assert_eq!(place.last("a", &code("y")), []);
        assert_eq!(place.last("b", &code("x")), []);
        // Back to the code of before.
        place.ran("y", &[measurement(20)]);
        assert_eq!(place.last("a", &code("x")), [measurement(10)]);
    }

    #[test]
    fn data_is_not_what_a_step_is_made_of() {
        let parts = |more: serde_json::Value| {
            let mut parts = json!({ "code": "x", "packages": "p", "setting depth": "3" });
            let parts_of = parts.as_object_mut().expect("object");
            parts_of.extend(more.as_object().expect("object").clone());
            made_of(parts)
        };
        let step = parts(json!({}));
        let data = json!({ "input trips": "k1", "name trips": "may.csv", "joined by duckdb": "2" });
        assert_eq!(parts(data), step);
        for (name, value) in [
            ("code", "y"),
            ("packages", "q"),
            ("setting depth", "4"),
            ("setting input", "4"),
        ] {
            assert_ne!(parts(json!({ (name): value })), step, "{name}");
        }
    }

    #[test]
    fn a_limit_comes_back_as_it_was() {
        for set_by in [SetBy::Project, SetBy::User, SetBy::Computer] {
            let bytes = Limit { most: 5, set_by };
            let time = Limit {
                most: Duration::from_millis(1500),
                set_by,
            };
            for over in [
                Over::Time(time),
                Over::Memory(bytes),
                Over::Disk(bytes),
                Over::Room(bytes),
            ] {
                let over = Ended::Over(over);
                assert_eq!(Ended::parse(&over.to_text()), Some(over));
            }
        }
        for text in [
            "",
            "over",
            "over time",
            "over time x user",
            "over sleep 5 user",
            "over disk 5 me",
        ] {
            assert_eq!(Ended::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_run_without_an_end_says_nothing_about_the_step() {
        let place = place();
        let over = ended(Ended::Over(Over::Memory(Limit {
            most: 4_000_000_000,
            set_by: SetBy::User,
        })));
        place.ran("x", std::slice::from_ref(&over));
        for end in [Ended::Failed, Ended::Stopped] {
            place.ran("x", &[ended(end)]);
        }
        assert_eq!(place.last("a", &code("x")), std::slice::from_ref(&over));
        let all = place
            .ledger()
            .measurements("a", &code("x"), &place.computer, 2)
            .expect("read");
        assert_eq!(all, [ended(Ended::Stopped), ended(Ended::Failed)]);
    }

    #[test]
    fn a_limit_does_not_hide_the_last_good_run() {
        let place = place();
        let limit = Limit {
            most: 5,
            set_by: SetBy::User,
        };
        let over = ended(Ended::Over(Over::Disk(limit)));
        place.ran("x", std::slice::from_ref(&over));
        place.ran("x", &[measurement(10)]);
        // An older one says nothing new.
        assert_eq!(place.last("a", &code("x")), [measurement(10)]);
        place.ran("x", std::slice::from_ref(&over));
        assert_eq!(place.last("a", &code("x")), [over, measurement(10)]);
    }

    #[test]
    fn what_a_step_was_made_of_before_is_still_known() {
        let place = place();
        let before = |now| {
            let ledger = place.ledger();
            let found = ledger.measured_before("a", &code(now), &place.computer);
            found.expect("read")
        };
        assert_eq!(before("x"), []);
        place.ran("x", &[measurement(10)]);
        place.ran("y", &[measurement(20)]);
        place.ran("z", &[ended(Ended::Failed)]);
        assert_eq!(before("x"), [measurement(20)]);
        assert_eq!(before("y"), [measurement(10)]);
        assert_eq!(before("new"), [measurement(20)]);
        place.forge("UPDATE measured SET processor = 1 WHERE ended = 'done'");
        assert_eq!(before("new"), []);
    }

    /// How a ledger looked before it was noted what reading the tables took.
    #[test]
    fn a_measurement_of_an_older_ledger_still_counts() {
        let place = place();
        let old = Measurement {
            reading: None,
            ..measurement(10)
        };
        place.ran("x", std::slice::from_ref(&old));
        place.forge(
            "ALTER TABLE measured DROP COLUMN reading; DROP INDEX runs_by_past; \
             ALTER TABLE runs DROP COLUMN past; ALTER TABLE runs DROP COLUMN project; \
             DROP TABLE past; DROP TABLE past_steps; PRAGMA user_version = 2",
        );
        assert_eq!(place.last("a", &code("x")), std::slice::from_ref(&old));
        assert_eq!(place.ledger().notice(), None);
        place.ran("x", &[measurement(20)]);
        assert_eq!(place.last("a", &code("x")), [measurement(20)]);

        // Its seal was made from exactly this.
        let sealed = r#"{"file":"","ended":"done","numbers":[10,20,160,3,24,2500000,1200001,900000,300000000,5000],"per_gb":570000}"#;
        assert_eq!(json(&Stored::new(&old)), sealed.as_bytes());
    }

    /// Only files that changed run again.
    #[test]
    fn every_file_keeps_its_last_measurement() {
        let place = place();
        place.ran("x", &[of_file("f1", 10), of_file("f2", 20)]);
        let failed = Measurement {
            ended: Ended::Failed,
            ..of_file("f1", 1)
        };
        place.ran("x", &[of_file("f3", 30), failed]);
        place.ran("x", &[of_file("f2", 21)]);
        let mut last = place.last("a", &code("x"));
        last.sort_by_key(|one| one.file.clone());
        assert_eq!(
            last,
            [of_file("f1", 10), of_file("f2", 21), of_file("f3", 30)]
        );
    }

    #[test]
    fn a_ledger_from_another_computer_does_not_count() {
        let mut place = place();
        place.ran("x", &[measurement(10)]);
        place.computer = computer(&place.folder, "other");
        assert_eq!(place.last("a", &code("x")), []);
    }

    /// Someone who once got a ledger from here knows everything in it.
    #[test]
    fn a_changed_measurement_does_not_count() {
        for change in [
            "processor = 1",
            "processor = NULL",
            "reading = 1",
            "reading = NULL",
            "bytes_in = 1e15",
            "per_gb = 9000000",
            "ended = 'failed'",
            "ended = 'over time 1000000 user'",
            "file = 'f'",
            "run = run + 1",
            "seal = ''",
            "seal = replace(hex(zeroblob(32)), '00', 'aa')",
        ] {
            let place = place();
            place.ran("x", &[measurement(10)]);
            place.forge(&format!("UPDATE measured SET {change}"));
            assert_eq!(place.last("a", &code("x")), [], "{change}");
        }
        // Another step or other code cannot take a measurement over either.
        let place = place();
        place.ran("x", &[measurement(10)]);
        place.ran("y", &[measurement(20)]);
        place.forge(
            "UPDATE measured SET made_of = (SELECT max(made_of) FROM measured), run = run + 10
             WHERE made_of = (SELECT min(made_of) FROM measured);
             INSERT INTO measured SELECT 'b', made_of, computer, run, file, ended, rows_in,
             values_in, bytes_in, rows_out, bytes_out, took, processor, starting, memory,
             expected, per_gb, seal, reading FROM measured",
        );
        let found = [place.last("a", &code("x")), place.last("a", &code("y"))];
        assert_eq!(found.concat().len(), 1);
        assert_eq!(place.last("b", &code("x")), []);
        assert_eq!(place.last("b", &code("y")), []);
    }

    /// In the middle of values that no Cakrawala writes, ours are still found.
    #[test]
    fn absurd_values_do_no_harm() {
        let place = place();
        place.ran("x", &[measurement(10)]);
        for (number, change) in [
            "processor = -9223372036854775808, per_gb = 0",
            "rows_in = 9223372036854775807, took = -1",
            "file = '../../../etc/passwd'",
            "file = CAST(zeroblob(5000000) AS TEXT)",
            "ended = CAST(zeroblob(5000000) AS TEXT)",
            "seal = CAST(zeroblob(5000000) AS TEXT)",
            "seal = CAST(x'ff00ff' AS TEXT), file = CAST(x'fffefd' AS TEXT)",
        ]
        .iter()
        .enumerate()
        {
            let run = 100 + number;
            place.forge(&format!(
                "CREATE TEMP TABLE one AS SELECT * FROM measured WHERE run = 1;
                 UPDATE one SET run = {run};
                 UPDATE one SET {change};
                 INSERT INTO measured SELECT * FROM one"
            ));
        }
        assert_eq!(place.last("a", &code("x")), [measurement(10)]);
        let all = place
            .ledger()
            .measurements("a", &code("x"), &place.computer, usize::MAX)
            .expect("read");
        assert_eq!(all, [measurement(10)]);
    }

    #[test]
    fn numbers_that_do_not_fit_become_the_largest() {
        let place = place();
        let huge = Measurement {
            rows_in: Some(u64::MAX),
            processor: Some(Duration::MAX),
            per_gb: Duration::MAX,
            ..measurement(1)
        };
        place.ran("x", &[huge]);
        let last = place.last("a", &code("x"));
        assert_eq!(last[0].rows_in, Some(9_223_372_036_854_775_807));
        assert!(last[0].processor > Some(Duration::from_secs(1 << 40)));
    }
}
