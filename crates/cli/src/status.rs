//! `cakrawala status`, `why` and `log`.

use std::fs::File;
use std::io::{self, ErrorKind};
use std::path::Path;
use std::time::SystemTime;

use cakrawala_engine::approval::visible;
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
        let (word, more) = words(project, name, standing);
        let line = match (word, &more[..]) {
            ("", more) => TO.grey(more.to_owned()).to_string(),
            ("skipped", more) => TO.grey(format!("{word:<10}  {more}")).to_string(),
            (_, "") => coloured(word, word.to_owned()),
            (_, more) => {
                let more = match standing {
                    Standing::UpToDate(..) => TO.grey(more).to_string(),
                    _ => more.to_owned(),
                };
                let space = " ".repeat(12_usize.saturating_sub(word.len()));
                format!("{}{space}{more}", coloured(word, word.to_owned()))
            }
        };
        text += &format!("\n  {name:<width$}  {line}");
    }
    Ok(text)
}

fn coloured(word: &str, text: String) -> String {
    let colour = match word {
        "up to date" => To::green,
        "would run" => To::blue,
        "cannot run" => To::red,
        _ => To::yellow,
    };
    colour(TO, text).to_string()
}

/// Where a step stands, such as "would run", and what there is to say next to that. For
/// the terminal and the board, so nothing here has a colour. The first is empty for a step
/// inside others.
pub fn words(project: &Project, name: &str, standing: &Standing) -> (&'static str, String) {
    match standing {
        Standing::Data => ("", String::new()),
        Standing::Inside(steps) => ("", format!("runs inside {}", steps.join(", "))),
        Standing::UpToDate(run, answer) => {
            let said = answer.map(|answer| format!("said {answer}"));
            let (word, rest) = match (reuse(project, name), run) {
                (Some(reuse), run) => {
                    let kept = progress::kept(run.as_ref().map(ended), reuse);
                    ("kept", Some(kept))
                }
                (None, Some(run)) => {
                    let ran = format!("{}, took {}", when(run.started), seconds(run.took));
                    ("up to date", Some(ran))
                }
                (None, None) => ("up to date", None),
            };
            let more: Vec<String> = said.into_iter().chain(rest).collect();
            (word, more.join(", "))
        }
        Standing::WouldRun(why) => ("would run", short(why)),
        Standing::IfSaid(said, _) => ("may run", if_says(said)),
        Standing::LeftOut(Said { choice, answer }, _) => {
            ("skipped", format!("{choice} said {answer}"))
        }
        Standing::MayRun(steps, _) => ("may run", if_changes(steps)),
        Standing::Cannot(reason) => ("cannot run", plain(reason)),
    }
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

/// The same for a card, which has room for about three words. Nothing if [`words`] fit.
pub fn brief(standing: &Standing) -> Option<String> {
    let waits = |steps: &[&str]| match steps {
        [one] => format!("waits for {}", visible(one)),
        many => format!("waits for {} steps", many.len()),
    };
    Some(match standing {
        Standing::Inside(steps) => match &steps[..] {
            [one] => format!("inside {}", visible(one)),
            many => format!("inside {} steps", many.len()),
        },
        Standing::MayRun(steps, _) => {
            waits(&steps.iter().map(|step| &step[..]).collect::<Vec<_>>())
        }
        Standing::IfSaid(said, _) => {
            waits(&said.iter().map(|said| &said.choice[..]).collect::<Vec<_>>())
        }
        Standing::WouldRun(why) => match why {
            Why::NeverFinished => "not run yet".to_owned(),
            Why::EveryTime | Why::Asks => "runs every time".to_owned(),
            Why::TooOld(_) => "answer is old".to_owned(),
            Why::Stopped(_) => "was stopped".to_owned(),
            Why::ResultGone => "result is gone".to_owned(),
            Why::Failed(_) | Why::Over(_) => return None,
            Why::Changed(comparison) => {
                let first = comparison.changed.first()?;
                // The code may have had a value for a setting that is new in the project file.
                let is_changed =
                    first.how.starts_with("was ") || first.what.starts_with("setting ");
                let how = if is_changed { "changed" } else { &first.how };
                format!("{} {how}", thing(&first.what))
            }
        },
        _ => return None,
    })
}

/// `setting `days`` is `days`, and `nodes/daily.sql` is `daily.sql`.
fn thing(what: &str) -> &str {
    let named = what.split('`').nth(1).filter(|name| !name.is_empty());
    let name = match what {
        "the server, database and user" => "database",
        "what kind of step it is" => "kind",
        what => named.unwrap_or_else(|| what.trim_start_matches("the ")),
    };
    name.rsplit('/').next().unwrap_or(name)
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
    Ok(because(project, name, standing))
}

/// Why a step would run or not, in whole sentences.
pub fn because(project: &Project, name: &str, standing: Standing) -> String {
    match standing {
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
    }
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
    let mut last = last(folder, project, name)?.ok_or_else(|| format!("{name} has not run yet"))?;
    println!("{}", TO.grey(&last.when));
    let Some(log) = &mut last.log else {
        println!("{}", last.instead);
        return Ok(());
    };
    match show::print(log) {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!(
            "what {name} printed is not text; send it to a file with `> FILE`"
        )),
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(()),
        Err(error) => Err(unreadable(name)(error)),
    }
}

/// The last run of a step.
pub struct Last {
    /// Such as "today 14:02, took 2.4 s".
    pub when: String,
    /// What it printed.
    pub log: Option<File>,
    /// What to say if it printed nothing.
    pub instead: String,
}

fn unreadable(name: &str) -> impl Fn(io::Error) -> String {
    move |error| format!("could not read the log of {name}: {error}")
}

/// Nothing if the step never ran.
pub fn last(folder: &Path, project: &Project, name: &str) -> Result<Option<Last>, String> {
    let node = project.nodes.iter().find(|node| node.name == name);
    let Some(node) = node.filter(|node| !matches!(node.kind, Kind::Data(_))) else {
        return Err(unknown(project, name));
    };
    let store = Store::new(folder);
    let problem = unreadable(name);
    let ledger = Ledger::open(&store).map_err(&problem)?;
    let last = ledger
        .last_run(name)
        .map_err(io::Error::other)
        .map_err(&problem)?;
    let Some(run) = last else {
        return Ok(None);
    };
    let ended = match run.outcome {
        Outcome::Done => "took",
        Outcome::Failed => "failed after",
        Outcome::Stopped | Outcome::Over(_) => "stopped after",
    };
    let instead = match (run.outcome, &node.kind) {
        // SQL prints nothing, but it can fail.
        (Outcome::Failed | Outcome::Over(_), _) => plain(&run.message),
        (_, Kind::Sql { .. } | Kind::Remote(_)) => "SQL prints nothing".to_owned(),
        _ => "It printed nothing".to_owned(),
    };
    Ok(Some(Last {
        when: format!("{}, {ended} {}", when(run.started), seconds(run.took)),
        log: store.open_log(name).map_err(&problem)?,
        instead,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_gets_few_words() {
        let changed = |what: &str, how: &str| {
            let change = Change {
                what: what.to_owned(),
                how: how.to_owned(),
                because: Vec::new(),
            };
            Standing::WouldRun(Why::Changed(Comparison {
                changed: vec![change],
                ..Comparison::default()
            }))
        };
        let steps = |names: &[&str]| names.iter().map(|&name| name.to_owned()).collect();
        for (standing, expected) in [
            (
                changed("setting `days`", "was 7, is now 14"),
                "days changed",
            ),
            (
                // The code had a value for it.
                changed("setting `days`", "is new"),
                "days changed",
            ),
            (
                changed("nodes/shopping.sql", "changed"),
                "shopping.sql changed",
            ),
            (changed("result `cups`", "is new"), "cups is new"),
            (changed("the packages", "changed"), "packages changed"),
            (
                changed("the server, database and user", "changed"),
                "database changed",
            ),
            (Standing::Inside(steps(&["shopping"])), "inside shopping"),
            (Standing::Inside(steps(&["a", "b"])), "inside 2 steps"),
            (
                Standing::MayRun(steps(&["forecast"]), Comparison::default()),
                "waits for forecast",
            ),
            (Standing::WouldRun(Why::NeverFinished), "not run yet"),
        ] {
            assert_eq!(brief(&standing).as_deref(), Some(expected));
        }
        assert_eq!(brief(&Standing::Data), None);
    }
}
