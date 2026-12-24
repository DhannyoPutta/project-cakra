//! `cakrawala status`, `why` and `log`.

use std::io::{self, ErrorKind};
use std::path::Path;
use std::time::SystemTime;

use cakrawala_engine::choice::Said;
use cakrawala_engine::ledger::{Ledger, Outcome, Run};
use cakrawala_engine::project::{Kind, Project, Reuse};
use cakrawala_engine::status::{self, Change, Comparison, Standing, Why};
use cakrawala_engine::store::Store;

use crate::show::{self, To, plain, seconds, when};
use crate::{ask, engine, progress};

const TO: To = To::Output;

fn look(project: &Project) -> Result<Vec<(String, Standing)>, String> {
    let approved = ask::approval_to_look(project)?;
    let store = Store::new(&project.folder);
    let engine = engine()?;
    let data = progress::look(project, &store, &engine, &approved, &false.into(), None);
    let problem = |error| format!("could not use the saved results: {error}");
    let ledger = Ledger::open(&store).map_err(problem)?;
    status::all(project, &data, &store, &ledger).map_err(problem)
}

pub fn status(project: &Project) -> Result<String, String> {
    let nodes = look(project)?;
    let steps = nodes
        .iter()
        .filter(|(_, standing)| !matches!(standing, Standing::Data));
    let width = steps.clone().map(|(name, _)| name.len()).max().unwrap_or(0);
    let mut text = format!("{}\n", plain(&project.name));
    for (name, standing) in steps {
        let start = format!("\n  {name:<width$}  ");
        text += &start;
        text += &match standing {
            Standing::Data => String::new(),
            Standing::Inside(steps) => TO
                .grey(format!("runs inside {}", steps.join(", ")))
                .to_string(),
            Standing::UpToDate(run, answer) if let Some(reuse) = reuse(project, name) => {
                let said = answer.map_or(String::new(), |answer| format!("said {answer}, "));
                let kept = progress::kept(run.as_ref().map(ended), reuse);
                let why = TO.grey(format!("{said}{kept}"));
                format!("{}        {why}", TO.yellow("kept"))
            }
            Standing::UpToDate(run, answer) => {
                let mut details = Vec::new();
                details.extend(answer.map(|answer| format!("said {answer}")));
                details.extend(
                    run.as_ref()
                        .map(|run| format!("{}, took {}", when(run.started), seconds(run.took))),
                );
                match &details[..] {
                    [] => TO.green("up to date").to_string(),
                    details => format!(
                        "{}  {}",
                        TO.green("up to date"),
                        TO.grey(details.join(", "))
                    ),
                }
            }
            Standing::WouldRun(why) => format!("{}   {}", TO.blue("would run"), short(why)),
            Standing::IfSaid(said, _) => format!("{}     {}", TO.yellow("may run"), if_says(said)),
            Standing::LeftOut(Said { choice, answer }, _) => TO
                .grey(format!("skipped     {choice} said {answer}"))
                .to_string(),
            Standing::MayRun(steps, _) => {
                format!("{}     {}", TO.yellow("may run"), if_changes(steps))
            }
            Standing::Cannot(reason) => format!("{}  {}", TO.red("cannot run"), plain(reason)),
        };
    }
    Ok(text)
}

/// What a step that asks a database has in `reuse`.
fn reuse(project: &Project, name: &str) -> Option<Reuse> {
    let node = project.nodes.iter().find(|node| node.name == name)?;
    match &node.kind {
        Kind::Remote(remote) => Some(remote.reuse),
        _ => None,
    }
}

/// When its result was there.
fn ended(run: &Run) -> SystemTime {
    run.started.checked_add(run.took).unwrap_or(run.started)
}

pub fn if_changes(steps: &[String]) -> String {
    match steps {
        [one] => format!("if the result of {one} changes"),
        many => format!("if a result of {} changes", many.join(" or ")),
    }
}

pub fn if_says(said: &[Said]) -> String {
    let says = |Said { choice, answer }: &Said| format!("{choice} says {answer}");
    let all: Vec<String> = said.iter().map(says).collect();
    format!("if {}", all.join(" and "))
}

/// One reason, and how many more there are.
pub fn short(why: &Why) -> String {
    match why {
        Why::NeverFinished => "has not run yet".to_owned(),
        Why::EveryTime => "runs every time".to_owned(),
        Why::Asks => progress::ASKS.to_owned(),
        Why::TooOld(made) => match made {
            Some(made) => format!("its answer is from {}", when(made.started)),
            None => "its answer is too old".to_owned(),
        },
        Why::Failed(_) => "failed last time".to_owned(),
        Why::Stopped(_) => "was stopped last time".to_owned(),
        Why::Over(_) => "went over a limit last time".to_owned(),
        Why::ResultGone => "its saved result is gone".to_owned(),
        Why::Changed(comparison) => {
            let Some(first) = comparison.changed.first() else {
                return String::new();
            };
            let how = match first.how.starts_with("was ") {
                true => "changed",
                false => &first.how,
            };
            let more = match comparison.changed.len() - 1 {
                0 => String::new(),
                more => format!(", and {more} more"),
            };
            format!("{} {how}{more}", first.what)
        }
    }
}

pub fn why(project: &Project, name: &str) -> Result<String, String> {
    let Some(node) = project.nodes.iter().find(|node| node.name == name) else {
        return Err(unknown(project, name));
    };
    if matches!(node.kind, Kind::Data(_)) {
        return Ok(format!("{name} is data, so it does not run"));
    }
    let nodes = look(project)?;
    let found = nodes.into_iter().find(|(found, _)| found == name);
    let standing = found.map_or(Standing::Data, |(_, standing)| standing);
    Ok(match standing {
        Standing::Data => format!("{name} is data, so it does not run"),
        Standing::Inside(steps) => {
            let steps = steps.join(" and ");
            format!("{name} has no result of its own. It runs inside {steps}")
        }
        Standing::UpToDate(run, answer) => {
            let made = run.as_ref().map(ended);
            let until = made.and_then(|made| reuse(project, name)?.until(made));
            let mut text = match reuse(project, name) {
                Some(_) => format!("{name} keeps the answer of its database"),
                None => format!("{name} is up to date"),
            };
            if let Some(run) = run {
                text += &format!(". It ran {}, and took {}", ran(&run), seconds(run.took));
            }
            if let Some(answer) = answer {
                text += &format!(". It said {answer}");
            }
            if let Some(until) = until {
                let until = when(until).replacen(' ', " at ", 1);
                text += &format!(". It asks again {until}");
            }
            text
        }
        Standing::LeftOut(Said { choice, answer }, run) => {
            let when = run.map_or(String::new(), |run| format!(", {}", ran(&run)));
            format!("{name} is skipped, because {choice} said {answer}{when}")
        }
        Standing::IfSaid(said, why) => {
            format!("Only {}: {}", if_says(&said), would_run(name, why))
        }
        Standing::WouldRun(why) => would_run(name, why),
        Standing::Cannot(reason) => format!("{name} cannot run: {}", plain(&reason)),
        Standing::MayRun(steps, comparison) => {
            format!(
                "{name} may run again, {}\n{}",
                if_changes(&steps),
                same(&comparison)
            )
        }
    })
}

/// Such as "today at 14:02".
fn ran(run: &Run) -> String {
    when(run.started).replacen(' ', " at ", 1)
}

/// Why a step does not count as up to date.
fn would_run(name: &str, why: Why) -> String {
    match why {
        Why::NeverFinished => {
            format!("{name} would run, because it has not finished a run yet")
        }
        Why::EveryTime => format!("{name} runs every time, because it has `reuse = false`"),
        Why::Asks => format!(
            "{name} runs every time, because the data in its database can change without a sign.\n\
             With `reuse = \"1 day\"` it keeps an answer for that long."
        ),
        Why::TooOld(made) => {
            let made = made.map_or(String::new(), |made| format!(", {}", ran(&made)));
            format!("{name} would run again, because its answer is older than `reuse` allows{made}")
        }
        Why::Failed(run) => format!(
            "{name} would run again, because it failed {}:\n\n{}",
            ran(&run),
            plain(&run.message)
        ),
        Why::Stopped(run) => {
            format!(
                "{name} would run again, because it was stopped {}",
                ran(&run)
            )
        }
        Why::Over(run) => format!(
            "{name} has no result, because it went over a limit {}:\n{}",
            ran(&run),
            plain(&run.message)
        ),
        Why::ResultGone => {
            format!("{name} would run again, because its saved result is gone or damaged")
        }
        Why::Changed(comparison) => {
            let since = comparison.last_run.as_ref();
            let since = since.map_or(String::new(), |run| format!(", {}", ran(run)));
            format!(
                "{name} would run again. Since the last run{since}:\n\n{}{}",
                changes(&comparison.changed),
                same(&comparison)
            )
        }
    }
}

fn changes(changed: &[Change]) -> String {
    fn lines<'a>(changed: &'a [Change], depth: usize, all: &mut Vec<(usize, &'a Change)>) {
        for change in changed {
            all.push((depth, change));
            lines(&change.because, depth + 1, all);
        }
    }
    let mut all = Vec::new();
    lines(changed, 1, &mut all);
    let long = |(depth, change): &(usize, &Change)| depth * 2 + change.what.chars().count();
    let width = all.iter().map(long).max().unwrap_or(0);
    let line = |line: &(usize, &Change)| {
        let (depth, change) = line;
        let because = if change.because.is_empty() {
            ""
        } else {
            ", because"
        };
        let space = " ".repeat(width - long(line) + 2);
        format!(
            "{}{}{space}{}{because}\n",
            "  ".repeat(*depth),
            change.what,
            change.how
        )
    };
    all.iter().map(line).collect()
}

fn same(comparison: &Comparison) -> String {
    match &comparison.same[..] {
        [] => String::new(),
        same => format!("\nThe same as before: {}", same.join(", ")),
    }
}

fn unknown(project: &Project, name: &str) -> String {
    let steps = project
        .nodes
        .iter()
        .filter(|node| !matches!(node.kind, Kind::Data(_)));
    let steps: Vec<&str> = steps.map(|node| &node.name[..]).collect();
    format!(
        "there is no step `{}`; there is {}",
        plain(&name),
        steps.join(", ")
    )
}

/// Prints what a step printed.
pub fn log(folder: &Path, project: &Project, name: &str) -> Result<(), String> {
    let node = project.nodes.iter().find(|node| node.name == name);
    let Some(node) = node.filter(|node| !matches!(node.kind, Kind::Data(_))) else {
        return Err(unknown(project, name));
    };
    let store = Store::new(folder);
    let problem = |error: io::Error| format!("could not read the log of {name}: {error}");
    let ledger = Ledger::open(&store).map_err(problem)?;
    let last = ledger
        .last_run(name)
        .map_err(io::Error::other)
        .map_err(problem)?;
    let Some(run) = last else {
        return Err(format!("{name} has not run yet"));
    };
    let ended = match run.outcome {
        Outcome::Done => "took",
        Outcome::Failed => "failed after",
        Outcome::Stopped | Outcome::Over(_) => "stopped after",
    };
    println!(
        "{}",
        TO.grey(format!(
            "{}, {ended} {}",
            when(run.started),
            seconds(run.took)
        ))
    );
    let mut log = match store.open_log(name).map_err(problem)? {
        Some(log) => log,
        // SQL prints nothing, but it can fail.
        _ if matches!(run.outcome, Outcome::Failed | Outcome::Over(_)) => {
            println!("{}", plain(&run.message));
            return Ok(());
        }
        _ => {
            println!(
                "{}",
                match node.kind {
                    Kind::Sql { .. } | Kind::Remote(_) => "SQL prints nothing",
                    _ => "It printed nothing",
                }
            );
            return Ok(());
        }
    };
    match show::print(&mut log) {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!(
            "what {name} printed is not text; send it to a file with `> FILE`"
        )),
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(()),
        Err(error) => Err(problem(error)),
    }
}
