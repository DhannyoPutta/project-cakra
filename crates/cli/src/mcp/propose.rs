//! What `propose` answers. It has no values from the data: the user sees those.

use std::sync::Arc;

use cakrawala_engine::agent::{Agent, Asking, NoProposal};
use cakrawala_engine::project::command;
use cakrawala_engine::proposal::compare::{Compared, Table, Unseen};
use cakrawala_engine::proposal::refusal::LONGEST;
use cakrawala_engine::proposal::{End, NotCompared, OtherColumns};

use super::answer::{Json, Map, cell, said, text};
use super::tools::{Answered, Arguments, needs, open, own_project, problem, without_values};
use crate::preflight::price;
use crate::proposal::only_spaces;

pub(super) fn propose(agent: &Arc<Agent>, asking: &Asking, mut arguments: Arguments) -> Answered {
    let name = arguments.needed("branch")?;
    let why = arguments.needed("why")?;
    arguments.end("propose")?;
    let own = own_project(asking)?;
    let branch = open(asking, &name)?;
    let proposal = asking.propose(&own, &branch, &why);
    let proposal = proposal.map_err(|why| refused(&name, why))?;
    let (before, now) = proposal.prices();
    let results = proposal.results();
    let ends: Vec<Json> = results.ends.iter().map(|end| one(end).into()).collect();
    let columns: Vec<Json> = results.columns.iter().map(columns).collect();
    let between = results.between.iter().map(said).collect();
    let next = command(&format!("proposal {name}"), agent.folder());
    Ok(Map::new()
        .with("proposal", said(&name))
        .with("project", said(price(before)))
        .with("with_this", said(price(now)))
        .with_list("results", ends)
        // Nobody should read "the same" as an answer about these.
        .with_list("changed_but_not_compared", between)
        .with_list("other_columns", columns)
        .with_list(
            "views_and_stories",
            proposal.pages().map(|page| text(page)).collect(),
        )
        .with("next", said(format!("ask the user to run: {next}"))))
}

/// Why they refused a proposal.
pub(super) fn words_of_user(why: &str) -> Json {
    cell(why, LONGEST)
}

fn refused(branch: &str, why: NoProposal) -> Map {
    match why {
        NoProposal::NeedsUser(all) => Map::new()
            .with("refused", said("needs the user"))
            .with_list("needs_user", needs(&all)),
        NoProposal::NoChange => problem(
            format!("`{branch}` has the same steps as the project, and the same views and stories"),
            "change something in the branch first",
        ),
        NoProposal::Refused { branch: other, why } => problem(
            match other == branch {
                true => format!("the user refused exactly this version of `{branch}`"),
                false => format!("the user refused exactly this in `{other}`"),
            },
            "change the branch first, or ask the user what they want",
        )
        .with_some("reason", why.map(|why| words_of_user(&why))),
        NoProposal::UserChanged { step, file } => problem(
            match step == file {
                true => format!("the user changed `{file}` after `{branch}` began, and so did you"),
                false => format!(
                    "the user changed `{file}` after `{branch}` began, and you changed it for {step} too"
                ),
            },
            "start a new branch from their version, and do your change again there",
        ),
        NoProposal::FileExists { step, file } => problem(
            format!(
                "{step} makes `{file}`, and the user has a file with that name that no step uses"
            ),
            "choose another name for your file",
        ),
        NoProposal::Because(why) => problem(why, "repair that, then propose again"),
    }
}

fn one(end: &End) -> Map {
    let name = match &end.output {
        Some(output) => format!("{}.{output}", end.step),
        None => end.step.clone(),
    };
    let map = Map::new().with("step", said(name));
    let compared = match &end.found {
        Ok(compared) => compared,
        Err(why) => return map.with("not_compared", said(not_compared(why))),
    };
    match compared {
        Compared::Same(rows) => map.with("same", true).with_some("rows", *rows),
        Compared::Table(table) => map
            .with("rows", table.rows.now)
            .with("rows_before", table.rows.before)
            .with("same_rows", table.rows.same)
            .with_list(
                "no_longer_gives",
                table.columns_gone.iter().map(|it| text(it)).collect(),
            )
            .with_list(
                "gives_too",
                table.columns_new.iter().map(|it| text(it)).collect(),
            )
            .with_list("other_types", table.types.iter().map(other_type).collect())
            .with_some("note", of_table(table)),
        Compared::Files { counts, unseen } => map
            .with("files", counts.now)
            .with("files_before", counts.before)
            .with("same_files", counts.same)
            .with_some(
                match unseen {
                    Some(Unseen {
                        is_folder: true, ..
                    }) => "folder_differs",
                    _ => "hidden_file_differs",
                },
                unseen.as_ref().map(|unseen| text(&unseen.name)),
            ),
        Compared::Nearly(found) => {
            let map = match found.written {
                true => map.with_some("same_rows", found.rows),
                false => map.with("same", true).with_some("rows", found.rows),
            };
            map.with_some(
                "note",
                note(&[
                    (found.last_digits, LAST_DIGITS),
                    (found.order, ROWS_MOVED),
                    (found.written, WRITTEN),
                ]),
            )
        }
        Compared::Values(..) => map.with("same", false),
        Compared::Lines(lines) => map
            .with("lines", lines.counts.now)
            .with("lines_before", lines.counts.before)
            .with("same_lines", lines.counts.same)
            .with_some("note", only_spaces(lines).map(said)),
        Compared::Other => map.with("same", false),
        Compared::OtherKind => map.with("not_compared", said("it gives another kind of result")),
    }
}

/// A column that has another type.
fn other_type((name, before, now): &(String, String, String)) -> Json {
    Map::new()
        .with("column", text(name))
        .with("before", text(without_values(before)))
        .with("now", text(without_values(now)))
        .into()
}

const ROWS_MOVED: &str = "the rows are in another order";
const WRITTEN: &str = "the file with them is written in another way";
const LAST_DIGITS: &str =
    "some numbers only count as the same because no more than their last digits differ";

/// What a table has next to its numbers.
fn of_table(table: &Table) -> Option<Json> {
    let may_be_close = format!(
        "up to {} of the rows that are not the same may differ only in the last digits, because \
         there are too many alike to try all of them",
        table.may_be_close
    );
    let rows = table.rows;
    let moved = match rows.same < rows.before.max(rows.now) {
        true => "the rows that both have are in another order",
        false => ROWS_MOVED,
    };
    note(&[
        (table.is_moved, "the columns are in another order"),
        (table.is_reordered, moved),
        (
            table.is_order_unknown,
            "the order of the rows was not compared",
        ),
        (table.last_digits, LAST_DIGITS),
        (table.may_be_close > 0, &may_be_close),
        (table.is_written, WRITTEN),
    ])
}

/// Those that are true.
fn note(parts: &[(bool, &str)]) -> Option<Json> {
    let parts = parts.iter().filter(|(is_so, _)| *is_so);
    let parts: Vec<&str> = parts.map(|(_, text)| *text).collect();
    (!parts.is_empty()).then(|| said(parts.join("; ")))
}

const NEW: &str = "the project does not have this step";

fn not_compared(why: &NotCompared) -> String {
    match why {
        NotCompared::New => NEW.to_owned(),
        NotCompared::NewAndNotRun => format!(
            "{NEW}, and the branch has no result of it, so nobody knows whether it works; \
             name it in `steps` of run, then propose again"
        ),
        NotCompared::NewAndSkipped(said) => format!(
            "{NEW}, and it is skipped, because {} says {}",
            said.choice, said.answer
        ),
        NotCompared::Gone => "the branch does not have this step any more".to_owned(),
        NotCompared::Data => "it is a data file in the branch".to_owned(),
        NotCompared::NoResult => {
            "the project has no result of it for its files as they are now; only the user can run that".to_owned()
        }
        NotCompared::NotRun => "the branch has no result of it; name it in `steps` of run, then propose again".to_owned(),
        NotCompared::Varies(step) => format!("{step} gives something else in every run"),
        NotCompared::YouChanged(step) => format!("the user changed {step} after the branch began"),
        NotCompared::RunsNow(said) => match said {
            Some(said) => format!("it runs now, because {} says {}", said.choice, said.answer),
            None => "it runs now, and a choice skipped it before".to_owned(),
        },
        NotCompared::SkippedNow(said) => {
            format!("it is skipped now, because {} says {}", said.choice, said.answer)
        }
        NotCompared::Skipped(said) => {
            format!("it is skipped, because {} says {}", said.choice, said.answer)
        }
        // The reason can repeat a value, so only the user sees it.
        NotCompared::Failed(_) => "comparing it failed; the user sees why".to_owned(),
    }
}

fn columns(other: &OtherColumns) -> Json {
    let names = |names: &[String]| names.iter().map(|name| text(name)).collect::<Vec<_>>();
    Map::new()
        .with("step", said(&other.step))
        .with_list("no_longer_gives", names(&other.gone))
        .with_list("gives_too", names(&other.new))
        .into()
}
