//! Tries a program on a few rows of its data, then on more, to say how heavy it would
//! be on all of them. Keeps no result and changes no earlier one.
//!
//! Known limit: it takes the first rows. If the others are of another kind, they can
//! need more or less work.

use std::time::Duration;

use crate::command::{Command, Type};
use crate::complexity::{Amount, Growth};
use crate::limits::Over;
use crate::preflight;
use crate::problem::Problem;
use crate::project::{Input, Kind, Node, Project};
use crate::recipe::Recipes;
use crate::run::{Context, Failure, Run, Used, Why};
use crate::turn::{self, Waited};

/// So many rows come first, and then this many times more each time.
const FIRST: u64 = 1_000;
const TIMES: u64 = 4;
/// Fewer say nothing about a step.
const FEWEST: u64 = 10;

/// A run this long shows enough, if there are `POINTS` runs to compare.
const LONG: Duration = Duration::from_secs(5);
const POINTS: usize = 3;

/// No run takes longer than this, because with four times more rows the next one can
/// need any number of times longer.
const MOST: Duration = Duration::from_secs(60);

/// Less work than this between two runs can also come from something else on the
/// computer. As bytes that take as long to go through.
const NOTICED: f64 = 30e6;

/// So much more of the work has to be there with more rows. A long start never takes exactly
/// as long as the last time.
const SHARE: f64 = 0.03;

/// How far a measured power may be from a whole number to have its name.
const NEAR: f64 = 0.25;

/// Why a step cannot be tried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    NoStep,
    /// Data, or a query: nothing has to run to know how heavy it is.
    NoProgram,
    /// It runs once for each file of this input, and keeps each that is done.
    ForEach(String),
    /// None of its inputs is a table. One of them, and what it is instead.
    NoTable(Option<(String, Type)>),
    /// This step before it has no saved result yet.
    NotReady(String),
    /// The table has no rows.
    Empty(String),
    Other(String),
}

/// One run on a piece.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Try {
    pub rows: u64,
    pub took: Duration,
    /// How much work it was, as bytes that take as long to go through. `None` if it was
    /// stopped.
    pub weight: Option<f64>,
    /// The same, but until the stop if it was stopped.
    seen: f64,
    /// The limit that stopped it.
    pub stopped: Option<Over>,
    /// Whether it did nothing for most of the time, and why.
    waited: Waited,
}

/// What a run on all rows would be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    pub amount: Amount,
    /// `None` if the runs do not show it clearly.
    pub growth: Option<Growth>,
    /// If it is this much or more, and nobody knows how much.
    pub at_least: Option<Doubt>,
}

/// Why nobody knows how heavy a run on all rows is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doubt {
    /// It waited for something for most of the time, and that is no work.
    Waited,
    /// It did nothing for most of the time, but the computer was too busy to tell whether it
    /// only waited for its turn.
    Busy,
    /// The same, on a system that does not say how busy it is.
    Unseen,
    /// Too few of the runs came to an end in time.
    TooSlow,
    /// One of the runs was stopped, and nobody knows how much work was left.
    Stopped,
    /// It worked about as long on many rows as on few.
    Alike,
}

pub struct Trial<'a> {
    context: Context<'a>,
    node: Node,
    recipes: &'a Recipes,
    per_gb: Duration,
    /// The input that is cut.
    pub input: String,
    /// How many rows that has.
    pub rows: u64,
}

/// A part of one table, in place of all of it.
#[derive(Clone, Copy)]
pub(crate) struct Cut<'a> {
    pub input: &'a Input,
    pub rows: u64,
}

impl Cut<'_> {
    /// A step can get the same table under two names.
    pub fn is_of(self, input: &Input, project: &Project) -> bool {
        self.input.node == input.node && project.source(self.input).0 == project.source(input).0
    }
}

impl<'a> Trial<'a> {
    /// Finds out what to cut. `per_gb` is how long this computer needs for 1 GB.
    pub fn new(
        context: Context<'a>,
        step: &str,
        recipes: &'a Recipes,
        per_gb: Duration,
    ) -> Result<Self, Refused> {
        let project: &Project = context.project;
        let node = project.nodes.iter().find(|node| node.name == step);
        let node = node.ok_or(Refused::NoStep)?;
        let command = command_of(node).ok_or(Refused::NoProgram)?;
        if let Some(input) = &command.for_each {
            return Err(Refused::ForEach(input.clone()));
        }
        let is_table = |input: &&Input| project.source(input).1.is_table();
        if !node.inputs.iter().any(|input| is_table(&input)) {
            let other = node.inputs.first();
            let other = other.map(|input| (input.name.clone(), project.source(input).1.clone()));
            return Err(Refused::NoTable(other));
        }
        let mut trial = Self {
            context,
            node: node.clone(),
            recipes,
            per_gb,
            input: String::new(),
            rows: 0,
        };
        // A program before it can give anything, so without its result nothing is known.
        if let Some(Err(unknown)) = recipes.get(step) {
            let mut nodes = project.nodes.iter();
            let is_step = nodes
                .find(|node| node.name == unknown.node && node.name != step)
                .is_some_and(|node| !matches!(node.kind, Kind::Data(_)));
            return Err(match is_step {
                true => Refused::NotReady(unknown.node.clone()),
                false => Refused::Other(format!("`{}`: {}", unknown.node, unknown.reason)),
            });
        }
        let used = Used::default();
        let budget = context.budget_of(node, None);
        let run = Run::new(&context, &trial.node, recipes, 1, &used, &budget);
        let run = run.map_err(|problem| Refused::Other(problem.message))?;
        let missing = node
            .inputs
            .iter()
            .find(|input| project.data_location(input).is_none() && run.saved(input).is_err());
        if let Some(input) = missing {
            return Err(Refused::NotReady(input.node.clone()));
        }
        let mut largest: Option<(u64, &Input)> = None;
        for input in node.inputs.iter().filter(is_table) {
            let rows = run.rows_of(input);
            let rows = rows.map_err(|failure| Refused::Other(failure.message))?;
            if largest.is_none_or(|(most, _)| most < rows) {
                largest = Some((rows, input));
            }
        }
        let (rows, input) = largest.ok_or(Refused::NoTable(None))?;
        if rows == 0 {
            return Err(Refused::Empty(input.name.clone()));
        }
        (trial.rows, trial.input) = (rows, input.name.clone());
        Ok(trial)
    }

    /// Runs it on more and more rows. `begins` hears before each run on how many.
    pub fn run(
        &self,
        begins: &mut dyn FnMut(u64),
        ended: &mut dyn FnMut(&Try),
    ) -> Result<Estimate, Problem> {
        let mut tries: Vec<Try> = Vec::new();
        while let Some(rows) = next(&tries, self.rows) {
            begins(rows);
            let one = self.once(rows)?;
            ended(&one);
            tries.push(one);
        }
        Ok(estimate(&tries, self.rows))
    }

    fn once(&self, rows: u64) -> Result<Try, Problem> {
        let (context, node) = (&self.context, &self.node);
        let used = Used {
            per_gb: Some(self.per_gb),
            ..Used::default()
        };
        let budget = context.budget_of(node, Some(MOST));
        let mut run = Run::new(context, node, self.recipes, 1, &used, &budget)?;
        let input = node.inputs.iter().find(|input| input.name == self.input);
        // All of the rows are what a run gets, so then it gets the very same file.
        let input = input.filter(|_| rows < self.rows);
        run.cut = input.map(|input| Cut { input, rows });
        let command = command_of(node).expect("`new` has checked it");
        let ended = run.on_a_piece(command);
        let stopped = match ended {
            Ok(()) => None,
            // Limits are there to stop a run. But a full disk says nothing about the step.
            Err(Failure {
                why: Why::Over(over @ (Over::Time(_) | Over::Memory(_) | Over::Disk(_))),
                ..
            }) => Some(over),
            Err(failure) => {
                let about = format!("on {rows} rows: ");
                return Err(run.problem(failure.told(|message| about + message).message));
            }
        };
        let measured = used.measured.into_inner().unwrap_or_default();
        let one = measured.first();
        let worked = one.and_then(|one| {
            let starting = one.starting.unwrap_or_default();
            Some(one.processor?.saturating_sub(starting))
        });
        let seen = preflight::weight(&measured, command.python.is_some());
        let last = used.last.into_inner().unwrap_or_default();
        let took = last.map(|usage| usage.took).unwrap_or_default();
        let waited = last
            .zip(worked)
            .map(|(usage, worked)| turn::waited(&usage, worked));
        Ok(Try {
            rows,
            took: match stopped {
                Some(Over::Time(limit)) => limit.most,
                _ => took,
            },
            weight: one.filter(|_| stopped.is_none()).map(|_| seen),
            seen,
            stopped,
            waited: waited.unwrap_or(Waited::Little),
        })
    }
}

fn command_of(node: &Node) -> Option<&Command> {
    match &node.kind {
        Kind::Command(command) => Some(command),
        _ => None,
    }
}

/// How many rows come next, if it is worth another run.
fn next(tries: &[Try], all: u64) -> Option<u64> {
    let most = tries.iter().map(|one| one.rows).max();
    let Some(most) = most else {
        return Some(FIRST.min(all));
    };
    let is_quick = |one: &Try| one.took < LONG && one.stopped.is_none();
    if tries.iter().all(is_quick) {
        if let [.., _, before, last] = tries
            && most.saturating_mul(TIMES) <= all
            && last.took.as_secs_f64().powi(2) > before.took.as_secs_f64() * MOST.as_secs_f64()
        {
            // If it grows as before, the next one would be stopped and show nothing new.
            return None;
        }
        return (most < all).then(|| most.saturating_mul(TIMES).min(all));
    }
    // It is long enough. Fewer rows can show how it grows.
    let whole = tries
        .iter()
        .any(|one| one.rows == all && one.weight.is_some());
    let known = tries.iter().filter(|one| one.weight.is_some()).count();
    let least = tries.iter().map(|one| one.rows).min().unwrap_or(most);
    (!whole && known < POINTS && least / TIMES >= FEWEST).then_some(least / TIMES)
}

/// From work that is the same each time, such as starting, and work that grows with a
/// power of the rows. Between two runs, the first of these is gone.
fn estimate(tries: &[Try], all: u64) -> Estimate {
    let mut known: Vec<(f64, f64)> = tries
        .iter()
        .filter_map(|one| Some((one.rows as f64, one.weight?)))
        .collect();
    known.sort_by(|one, other| one.0.total_cmp(&other.0));
    let all = all as f64;
    let waited = tries
        .iter()
        .max_by_key(|one| one.rows)
        .map_or(Waited::Little, |one| one.waited);
    let cut_off = || tries.iter().filter(|one| one.stopped.is_some());
    // More rows are at least as much work as fewer.
    let least = cut_off().map(|one| one.seen).fold(0.0, f64::max);
    let is = |weight: f64, growth, at_least: Option<Doubt>| Estimate {
        amount: Amount {
            extra: weight.max(least),
            ..Amount::default()
        },
        growth,
        at_least: match waited {
            Waited::ForSomething => Some(Doubt::Waited),
            Waited::Busy => Some(Doubt::Busy),
            Waited::Unseen => Some(Doubt::Unseen),
            Waited::Little => at_least,
        },
    };
    let Some(&(rows, weight)) = known.last() else {
        return is(0.0, None, Some(Doubt::TooSlow));
    };
    // Its work grows in the same way, however long it had to wait for its turn.
    let power = power(&known).filter(|_| matches!(waited, Waited::Little | Waited::Busy));
    let growth = power.and_then(|power| {
        let whole = power.round();
        ((power - whole).abs() <= NEAR).then_some(Growth {
            power: whole.max(0.0) as u32,
            log: false,
        })
    });
    if rows >= all {
        return is(weight, growth, None);
    }
    let (Some(power), [.., (fewer, less), _]) = (power, &known[..]) else {
        let doubt = match known.len() < POINTS {
            true => Doubt::TooSlow,
            false if least > 0.0 => Doubt::Stopped,
            false => Doubt::Alike,
        };
        return is(weight, None, Some(doubt));
    };
    let power = match growth {
        Some(growth) if growth.power > 0 => f64::from(growth.power),
        _ => power,
    };
    // less = same + a * fewer^power, and weight = same + a * rows^power
    let per = (weight - less) / (rows.powf(power) - fewer.powf(power));
    let on = |many: f64| weight + per * (many.powf(power) - rows.powf(power));
    // Then something changes between the rows of the others and these.
    let is_wrong = cut_off().any(|one| on(one.rows as f64) < one.seen);
    let doubt = cut_off().next().map(|_| Doubt::Stopped);
    is(on(all), growth.filter(|_| !is_wrong), doubt)
}

/// The power of the rows that the work grows with, from the largest run and two others.
fn power(known: &[(f64, f64)]) -> Option<f64> {
    let &[.., last_but_two, last_but_one, three] = known else {
        return None;
    };
    // The last run can have only a few more rows than the one before, and what is between
    // these two is mostly chance.
    let well_below = |rows: f64| known.iter().rev().find(|one| one.0 * 2.0 <= rows).copied();
    let far = well_below(three.0).and_then(|two| Some((well_below(two.0)?, two)));
    let (one, two) = far.unwrap_or((last_but_two, last_but_one));
    let (first, second) = (two.1 - one.1, three.1 - two.1);
    if first < NOTICED.max(two.1 * SHARE) || second < NOTICED.max(three.1 * SHARE) {
        return None;
    }
    // The larger the power, the more of the work is between the last two.
    let is_more = |power: f64| {
        let [one, two, three] = [one, two, three].map(|(rows, _)| rows.powf(power));
        (three - two) / (two - one) > second / first
    };
    let (mut low, mut high) = (0.01, 8.0);
    for _ in 0..40 {
        let middle = f64::midpoint(low, high);
        match is_more(middle) {
            true => high = middle,
            false => low = middle,
        }
    }
    Some(low)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::{Limit, SetBy};

    fn one(rows: u64, weight: f64) -> Try {
        Try {
            rows,
            took: Duration::from_secs_f64(weight / 1e9),
            weight: Some(weight),
            seen: weight,
            stopped: None,
            waited: Waited::Little,
        }
    }

    /// One that was stopped after a minute.
    fn stopped(rows: u64) -> Try {
        Try {
            weight: None,
            stopped: Some(Over::Time(Limit {
                most: MOST,
                set_by: SetBy::Computer,
            })),
            ..one(rows, 60e9)
        }
    }

    /// Runs of something that needs `same` each time and `per` for each row to a power,
    /// as long as another one is wanted.
    fn tries(all: u64, same: f64, per: f64, power: f64) -> Vec<Try> {
        let mut tries = Vec::new();
        while let Some(rows) = next(&tries, all) {
            let weight = same + per * (rows as f64).powf(power);
            let mut one = one(rows, weight);
            if one.took >= MOST {
                one = stopped(rows);
            }
            tries.push(one);
        }
        tries
    }

    #[test]
    fn it_finds_how_the_work_grows() {
        let all = 2_000_000;
        for (same, per, power) in [
            (0.0, 1e5, 1.0),
            (3e9, 1e5, 1.0),
            // Starting alone takes long enough to stop.
            (6e9, 1e6, 1.0),
            (3e8, 4e1, 2.0),
            (0.0, 1e4, 2.0),
            (1e8, 0.1, 3.0),
        ] {
            let tries = tries(all, same, per, power);
            let found = estimate(&tries, all);
            let expected = same + per * (all as f64).powf(power);
            let growth = found.growth.expect("a growth");
            assert_eq!(f64::from(growth.power), power, "{tries:?}");
            let ratio = found.amount.weight() / expected;
            assert!((0.99..1.01).contains(&ratio), "{ratio}: {tries:?}");
            assert_eq!(found.at_least, None);
        }
    }

    /// Between two whole numbers there is no name, but the weight still counts.
    #[test]
    fn a_growth_without_a_name_is_not_named() {
        let all = 1_000_000;
        let found = estimate(&tries(all, 1e8, 1e4, 1.5), all);
        assert_eq!((found.growth, found.at_least), (None, None));
        let ratio = found.amount.weight() / (1e8 + 1e4 * 1e9);
        assert!((0.9..1.1).contains(&ratio), "{ratio}");
    }

    /// A long start never takes exactly as long, and the last two runs can be close to each
    /// other.
    #[test]
    fn small_differences_between_long_runs_show_no_growth() {
        let runs = |weights: [f64; 5]| {
            let rows = [1_000, 4_000, 16_000, 64_000, 80_000];
            let runs = rows.into_iter().zip(weights);
            runs.map(|(rows, weight)| one(rows, weight))
                .collect::<Vec<_>>()
        };
        for weights in [
            [3.8, 3.85, 3.9, 4.0, 4.5],
            [3.8, 3.7, 3.9, 3.95, 4.5],
            [3.8, 3.9, 4.0, 4.4, 4.5],
        ] {
            let found = estimate(&runs(weights.map(|weight| weight * 1e9)), 80_000);
            assert_eq!(found.growth, None, "{weights:?}");
            assert_eq!(found.amount.weight(), 4.5e9);
        }
        // Here the rows matter, also with some noise at the end.
        let found = estimate(&runs([3.8e9, 4.1e9, 5.4e9, 10.2e9, 12.4e9]), 80_000);
        assert_eq!(found.growth.map(|growth| growth.power), Some(1));
    }

    #[test]
    fn it_ends_when_it_knows_enough() {
        let rows = |tries: Vec<Try>| -> Vec<u64> { tries.iter().map(|one| one.rows).collect() };
        // Everything is quick, so all rows are tried.
        assert_eq!(rows(tries(5_000, 0.0, 1.0, 1.0)), [1_000, 4_000, 5_000]);
        assert_eq!(rows(tries(300, 0.0, 1.0, 1.0)), [300]);
        assert_eq!(
            rows(tries(1_000_000, 0.0, 1e6, 1.0)),
            [1_000, 4_000, 16_000]
        );
        // Too long at once, so it tries fewer.
        assert_eq!(rows(tries(1_000_000, 0.0, 1e7, 1.0)), [1_000, 250, 62]);
        // Quick so far, but the next one would be stopped after a minute and show no more.
        let pairs = [one(1_000, 2e7), one(4_000, 3e8), one(16_000, 4.9e9)];
        assert_eq!(next(&pairs, 300_000), None);
        // All rows are few enough to try them.
        assert_eq!(next(&pairs, 20_000), Some(20_000));
        // A limit of the user can be shorter than what counts as long.
        let short = Try {
            took: Duration::from_secs(2),
            ..stopped(4_000)
        };
        assert_eq!(next(&[one(1_000, 7e8), short], 5_000), Some(250));
        // Never quick enough, and it ends all the same.
        assert_eq!(rows(tries(1_000_000, 1e12, 1.0, 1.0)), [1_000, 250, 62, 15]);
    }

    /// What was stopped worked for a minute, whatever the others say.
    #[test]
    fn a_run_that_was_stopped_is_the_least_that_all_rows_need() {
        // Up to 1,000 rows it is quick, and then something changes.
        let runs = [
            one(1_000, 7e8),
            stopped(4_000),
            one(250, 2.5e8),
            one(62, 1.1e8),
        ];
        let found = estimate(&runs, 5_000);
        assert_eq!(found.growth, None);
        assert_eq!(found.at_least, Some(Doubt::Stopped));
        assert_eq!(found.amount.weight(), 60e9);
        // Nothing came to an end.
        let found = estimate(&[1_000, 250, 62, 15].map(stopped), 5_000);
        assert_eq!(found.at_least, Some(Doubt::TooSlow));
        assert_eq!(found.amount.weight(), 60e9);
        // The others say more, and how it grows.
        let all = 1_000_000;
        let found = estimate(&tries(all, 0.0, 200.0, 3.0), all);
        assert_eq!(found.growth.map(|growth| growth.power), Some(3));
        assert_eq!(found.at_least, Some(Doubt::Stopped));
        assert!(found.amount.weight() > 1.9e20);
    }

    #[test]
    fn what_was_not_seen_is_at_least() {
        let all = 1_000_000;
        let late = estimate(&tries(all, 1e12, 1.0, 1.0), all);
        assert_eq!((late.growth, late.at_least), (None, Some(Doubt::TooSlow)));
        // It works as much each time, so nobody knows what more rows do.
        let same = estimate(&tries(all, 7e9, 0.0, 1.0), all);
        assert_eq!((same.growth, same.at_least), (None, Some(Doubt::Alike)));
        assert_eq!(same.amount.weight(), 7e9);
        let mut waiting = tries(all, 0.0, 1e6, 1.0);
        waiting.last_mut().expect("a try").waited = Waited::ForSomething;
        let found = estimate(&waiting, all);
        assert_eq!((found.growth, found.at_least), (None, Some(Doubt::Waited)));
        // On a busy computer, its work still shows how it grows.
        waiting.last_mut().expect("a try").waited = Waited::Busy;
        let found = estimate(&waiting, all);
        assert_eq!(found.growth.map(|growth| growth.power), Some(1));
        assert_eq!(found.at_least, Some(Doubt::Busy));
        // All rows were tried.
        let whole = estimate(&tries(2_000, 0.0, 10.0, 1.0), 2_000);
        assert_eq!((whole.at_least, whole.amount.weight()), (None, 20_000.0));
    }
}
