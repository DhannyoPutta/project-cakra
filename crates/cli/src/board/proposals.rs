//! What agents propose, for the page: which proposals wait, what one of them would do, and the
//! answer of the user. The facts are the same as those of `cakrawala proposal`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::http::StatusCode;
use cakrawala_engine::approval::visible;
use cakrawala_engine::changes::Change;
use cakrawala_engine::past::back::RUN;
use cakrawala_engine::programs::Text;
use cakrawala_engine::project::{self, Project};
use cakrawala_engine::proposal::compare::Compared;
use cakrawala_engine::proposal::refusal::LONGEST;
use cakrawala_engine::proposal::{
    self, Against, End, Interrupted, Merged, NotCompared, Price, Proposal, Refused, Since,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::calls::No;
use super::past::{MOST_LINES, changed_lines};
use super::session::{Session, conflict};
use super::state::{Seen, shows};
use super::{compared, question};
use crate::approve::{NO_LINE, NO_LONGER_STARTS, NOW_STARTS, ONLY_ENDS};
use crate::proposal::{
    because, cannot, find, free, halves, listed, news, not_compared, weigh, write,
};
use crate::show::{plain, size};
use crate::{ask, use_logins, wallet};

const MANIFEST: &str = "cakrawala.toml";

fn trouble(message: impl Into<String>) -> No {
    conflict("trouble", plain(&message.into()))
}

fn unreadable(error: std::io::Error) -> No {
    trouble(format!("could not read the proposals: {error}"))
}

fn no_proposal(name: &str) -> No {
    let message = format!("There is no proposal “{}” any more.", visible(name));
    No(StatusCode::NOT_FOUND, "no_proposal", message)
}

/// The files to ask about again and again, to hear of something new.
pub fn signs(folder: &Path) -> Vec<PathBuf> {
    let home = ask::home().ok();
    let signs = home.and_then(|home| proposal::signs(&home, folder).ok());
    signs.unwrap_or_default()
}

pub fn none() -> Value {
    json!({ "all": [], "halves": [], "trouble": null })
}

/// Those that wait for an answer, the newest first, and what was taken only in part.
/// `trouble` says why nobody knows.
pub fn waiting(seen: &Seen, folder: &Path) -> Value {
    let found = match &seen.project {
        None => Err(has_mistakes()),
        Some(_) if !seen.is_trusted => Err(asks_first()),
        Some(own) => all(own),
    };
    let (all, trouble) = match found {
        Ok(all) => (all, None),
        Err(No(_, _, why)) => (Vec::new(), Some(why)),
    };
    // A project can have mistakes because of one, so these come in any case.
    let halves = halves(folder).unwrap_or_default();
    json!({
        "all": all,
        "halves": halves.iter().map(half).collect::<Vec<_>>(),
        "trouble": trouble,
    })
}

fn all(own: &Project) -> Result<Vec<Value>, No> {
    let home = ask::home().map_err(trouble)?;
    let (all, damaged) = Proposal::all(&home, own).map_err(unreadable)?;
    let all = all.iter().filter_map(|proposal| {
        let steps = match proposal.against(own) {
            Ok(against) => against.steps(),
            Err(_) => Vec::new(),
        };
        // One that is taken already is only waiting to be deleted.
        let is_taken = steps.is_empty() && proposal.against(own).is_ok();
        (!is_taken).then(|| {
            json!({
                "name": proposal.name,
                "id": proposal.id(),
                "at": at(proposal.made()),
                "steps": steps,
                "is_damaged": false,
            })
        })
    });
    let damaged = damaged.iter().map(|name| {
        json!({
            "name": visible(name), "id": "", "at": null, "steps": [], "is_damaged": true,
        })
    });
    Ok(all.chain(damaged).collect())
}

fn at(time: SystemTime) -> u64 {
    let since = time.duration_since(UNIX_EPOCH);
    since.map(|since| since.as_secs()).unwrap_or_default()
}

/// Taking it did not get to its end, because the computer went off.
fn half(half: &Interrupted) -> Value {
    json!({
        "name": visible(&half.name),
        // An earlier run that came back is written in the same way.
        "run": half.name.strip_prefix(RUN).map(visible),
        "changed": half.changed,
        "same": half.same,
        "new": half.new,
        "before": plain(&half.before.display()),
    })
}

/// The project as it was seen last. Nothing is shown before the yes, because the results can
/// be from anybody.
fn trusted(session: &Session) -> Result<Arc<Seen>, No> {
    let seen = session.seen().filter(|seen| seen.is_trusted);
    seen.ok_or_else(asks_first)
}

fn asks_first() -> No {
    conflict(
        "asks_first",
        "Allow this project first, and then you can answer what your agent proposes.",
    )
}

fn has_mistakes() -> No {
    let message = "The project has mistakes now, so nothing can be compared with it.";
    conflict("mistakes", message)
}

/// What one of them would do. `take` are the steps that the user wants, or nothing for all that
/// can be taken. `id` in the answer says what exactly was shown, and without one it cannot be
/// taken like that.
pub fn show(session: &Session, name: &str, take: Option<&[String]>) -> Result<Value, No> {
    let seen = trusted(session)?;
    let own = seen.project.as_ref().ok_or_else(has_mistakes)?;
    let proposal = find(own, name).map_err(trouble)?;
    let proposal = proposal.ok_or_else(|| no_proposal(name))?;
    let mut shown = json!({
        "name": proposal.name,
        "proposal": proposal.id(),
        "at": at(proposal.made()),
        "why": proposal.why(),
        "id": null,
        "trouble": null,
    });
    let against = match proposal.against(own) {
        Ok(against) => against,
        Err(why) => {
            shown["trouble"] = cannot(&why).into();
            return Ok(shown);
        }
    };
    let steps = against.steps();
    if steps.is_empty() {
        proposal.nothing_is_left(own).map_err(unreadable)?;
        return Err(no_proposal(name));
    }
    let picked = Picked::new(&against, &steps, take);
    let since = against.since();
    let is_all = picked.is_all(&steps);
    let (price, mistakes) = match &picked.merged {
        Some(merged) if !is_all || is_other(&since) => {
            weigh(&session.folder, own, merged, name).map_err(trouble)?
        }
        _ => (proposal.prices().1.clone(), Vec::new()),
    };
    // Some steps alone can be a project that does not work. All of them were tried by the
    // agent, and what the user changed since is said.
    let is_broken = !is_all && !mistakes.is_empty();
    if let Some(merged) = picked.merged.as_ref().filter(|_| !is_broken) {
        shown["id"] = id(&proposal, merged).into();
    }
    let mistakes = mistakes
        .iter()
        .map(|(step, why)| json!({ "step": step, "why": plain(why) }));
    shown["mistakes"] = mistakes.collect();
    shown["is_all"] = is_all.into();
    shown["before"] = weight(proposal.prices().0);
    shown["now"] = weight(&price);
    shown["steps"] = picked.rows(&against, own, &steps, proposal.prices());
    shown["reasons"] = json!(picked.reasons);
    shown["since"] = json!(sentences(&since));
    shown["results"] = results(&against, own);
    shown["between"] = json!(against.results().between);
    if let Some(merged) = &picked.merged {
        let (news, has_sandbox) = news(own, merged).map_err(trouble)?;
        shown["rights"] = match news.is_empty() {
            true => Value::Null,
            false => question::rights(&news, has_sandbox),
        };
        shown["files"] = files(&merged.changes(), &proposal.place());
        shown["others"] = merged
            .others
            .iter()
            .map(|(step, file)| json!({ "step": step, "file": plain(file) }))
            .collect();
        shown["stay"] = json!(merged.stay);
    }
    Ok(shown)
}

/// Whether what was worked out for the proposal is no longer true for the project.
fn is_other(since: &Since) -> bool {
    !since.by_user.is_empty() || !since.partly.is_empty()
}

/// Another one as soon as anything is different of what the user saw.
fn id(proposal: &Proposal, merged: &Merged) -> String {
    let taken: Vec<&String> = merged.taken().iter().collect();
    let all = json!([proposal.id(), merged.id(), taken]).to_string();
    blake3::hash(all.as_bytes()).to_string()
}

/// The steps that somebody picked.
struct Picked {
    /// Nothing if they cannot be taken together, or if there are none.
    merged: Option<Merged>,
    /// Each step that comes along, behind the one that needs it.
    along: Vec<(String, String)>,
    /// All that can be taken.
    free: Vec<String>,
    /// Why others cannot.
    reasons: Vec<String>,
}

impl Picked {
    fn new(against: &Against<'_>, steps: &[String], take: Option<&[String]>) -> Self {
        let whole = against.with(steps);
        let (free, reasons) = match &whole {
            Ok(_) => (steps.to_vec(), Vec::new()),
            Err(why) => free(against, steps, why),
        };
        let wanted = |step: &&String| take.is_none_or(|take| take.contains(step));
        let wanted: Vec<String> = free.iter().filter(wanted).cloned().collect();
        let mut reasons: Vec<String> = reasons.iter().map(cannot).collect();
        let found = match &wanted[..] {
            [] => None,
            wanted if wanted == steps => whole.ok(),
            wanted => match against.with(wanted) {
                Ok(found) => Some(found),
                Err(why) => {
                    let why = because(&why);
                    if !reasons.iter().any(|reason| reason.starts_with(&why)) {
                        reasons.push(why);
                    }
                    None
                }
            },
        };
        let (merged, along) = found.unzip();
        Self {
            merged,
            along: along.unwrap_or_default(),
            free,
            reasons,
        }
    }

    fn is_all(&self, steps: &[String]) -> bool {
        let merged = self.merged.as_ref();
        merged.is_some_and(|merged| steps.iter().all(|step| merged.taken().contains(step)))
    }

    /// One row for each step that would change.
    fn rows(
        &self,
        against: &Against<'_>,
        own: &Project,
        steps: &[String],
        (before, now): (&Price, &Price),
    ) -> Value {
        let results = against.results();
        let rows = steps.iter().map(|step| {
            let is_own = own.nodes.iter().any(|node| node.name == *step);
            let is = match (is_own, against.keeps(step)) {
                (false, _) => "new",
                (true, false) => "gone",
                (true, true) => "changed",
            };
            let users = own.nodes.iter();
            let users = users.filter(|node| node.inputs.iter().any(|input| input.node == *step));
            let is_free = self.free.contains(step);
            let why_not: Option<Refused> = match is_free {
                true => None,
                false => against.with(std::slice::from_ref(step)).err(),
            };
            let needed = self.along.iter().filter(|(_, needed)| needed == step);
            let needed: BTreeSet<&String> = needed.map(|(by, _)| by).collect();
            let columns = results.columns.iter().find(|other| other.step == *step);
            json!({
                "name": step,
                "is": is,
                "is_picked": self.merged.as_ref().is_some_and(|merged| merged.taken().contains(step)),
                "is_free": is_free,
                "why_not": why_not.as_ref().map(because),
                "needed_by": needed,
                "used_by": users.map(|node| &node.name).collect::<Vec<_>>(),
                "files": against.files_of(step),
                "work": [work(before, step), work(now, step)],
                "columns_gone": columns.map(|columns| &columns.gone),
                "columns_new": columns.map(|columns| &columns.new),
            })
        });
        rows.collect()
    }
}

/// How much a step works, if anybody knows.
fn work(price: &Price, step: &str) -> Option<String> {
    let (weight, is_all) = (*price.steps.get(step)?)?;
    Some(match is_all {
        true => size(weight),
        false => format!("at least {}", size(weight)),
    })
}

fn weight(price: &Price) -> Value {
    let steps = price.steps.iter();
    let known = steps.filter_map(|(step, weight)| Some((step, weight.as_ref()?.0)));
    let known: Vec<(&String, f64)> = known.collect();
    let heaviest = known.iter().max_by(|one, other| one.1.total_cmp(&other.1));
    let heaviest = heaviest.filter(|(_, weight)| weight * 2.0 > price.weight && known.len() > 1);
    let is_known = price.complete || !known.is_empty();
    json!({
        "grade": is_known.then(|| price.grade.to_string()),
        "growth": price.growth.map(|growth| growth.to_string()),
        "at_least": !price.complete,
        "work": is_known.then(|| size(price.weight)),
        "mostly": heaviest.map(|(step, _)| step),
    })
}

/// How each result at the end of the flow differs, compared on all data.
fn results(against: &Against<'_>, own: &Project) -> Value {
    let results = against.results();
    let results = results.ends.iter().map(|end| {
        let mut one = match &end.found {
            Ok(found) => compared::shape(found),
            Err(why) => json!({
                "is": "not_compared",
                "words": not_compared(&end.step, why),
                "notes": [],
            }),
        };
        let shows = kind(end, own);
        if shows == Some("picture") && matches!(end.found, Ok(Compared::Other | Compared::Lines(_)))
        {
            one = json!({ "is": "other", "words": "a different picture", "notes": [] });
        }
        one["step"] = end.step.clone().into();
        one["result"] = json!(end.output);
        one["shows"] = json!(shows);
        // Nobody should take a result that nobody compared for one that is the same.
        one["tone"] = match &end.found {
            Ok(Compared::Same(_)) => "same",
            Err(NotCompared::Skipped(_) | NotCompared::New) => "soft",
            _ => "note",
        }
        .into();
        one
    });
    results.collect()
}

fn kind(end: &End, own: &Project) -> Option<&'static str> {
    let outputs = own.outputs.get(&end.step)?;
    let kind = match &end.output {
        Some(output) => outputs.get(output)?,
        None => outputs.values().next()?,
    };
    Some(shows(kind))
}

/// What changed in the project after everything here was worked out.
fn sentences(since: &Since) -> Vec<Value> {
    let named = |steps: &[String]| {
        let steps: Vec<&str> = steps.iter().map(|step| &step[..]).collect();
        listed(&steps)
    };
    let mut all = Vec::new();
    let mut add = |steps: &[String], is_notice: bool, text: fn(String) -> String| {
        if !steps.is_empty() {
            all.push(json!({ "text": text(named(steps)), "is_notice": is_notice }));
        }
    };
    add(&since.taken, false, |steps| {
        format!(
            "You took {steps} already. The weight and the results are compared with how it was before that."
        )
    });
    add(&since.taken_older, false, |steps| {
        format!(
            "You took an earlier version of {steps}. The weight and the results are compared with how it was before that."
        )
    });
    let by_user: Vec<String> = since.by_user.iter().chain(&since.partly).cloned().collect();
    add(&by_user, true, |steps| {
        format!("You changed {steps} since. The results are compared with how it was before that.")
    });
    add(&since.data, true, |steps| {
        format!("The data of {steps} changed since. The results are about the old data.")
    });
    all
}

/// The files with their changed lines. `place` has them, for whoever wants to read one that
/// cannot be shown.
fn files(changes: &[Change], place: &Path) -> Value {
    let mut left = MOST_LINES;
    let files = changes.iter().map(|change| {
        let Change {
            name, before, now, ..
        } = change;
        let lines = |text: &Option<Text>| match text {
            Some(Text::Lines(lines)) => Some(lines.clone()),
            None => Some(Vec::new()),
            Some(Text::TooLong | Text::NotText) => None,
        };
        let look = |why: &str| {
            let place = plain(&place.join(name.trim_matches('"')).display());
            format!("This file {why}. Look at it yourself before you take it: {place}")
        };
        let mut notes = Vec::new();
        if let Some(starts) = change.starts {
            notes.push(if starts { NOW_STARTS } else { NO_LONGER_STARTS }.to_owned());
        }
        let shown = match (lines(before), lines(now)) {
            _ if change.only_starts => None,
            (Some(before), Some(now)) if before == now => {
                notes.push(match change.only_ends {
                    true => ONLY_ENDS.to_owned(),
                    false if change.before.is_none() => {
                        "This is a new file with nothing in it.".to_owned()
                    }
                    false => NO_LINE.to_owned(),
                });
                None
            }
            (Some(before), Some(now)) => Some(changed_lines(&before, &now, &mut left)),
            (None, Some(now)) => {
                notes
                    .push("The one before cannot be shown. This is all of the new one.".to_owned());
                Some(changed_lines(&[], &now, &mut left))
            }
            (_, None) => {
                notes.push(match now {
                    Some(Text::NotText) => look("is no text"),
                    _ => look("is too long to show"),
                });
                None
            }
        };
        json!({
            "file": name,
            "is_project": name == MANIFEST,
            "is_new": before.is_none(),
            "lines": shown,
            "notes": notes,
        })
    });
    files.collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wanted {
    steps: Vec<String>,
    /// What the user saw.
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unwanted {
    /// Of the proposal, and not of what would be taken.
    id: String,
    why: Option<String>,
}

/// The project as it is on the disk now, if the user said yes to it.
fn present(session: &Session) -> Result<Project, No> {
    if wallet::is_from_an_agent() {
        let message = "An agent started this board, and only you can answer a proposal.";
        return Err(conflict("trouble", message));
    }
    trusted(session)?;
    let mut own = project::load(&session.folder).map_err(|_| has_mistakes())?;
    use_logins(&mut own);
    match ask::is_trusted(&own) {
        true => Ok(own),
        false => Err(asks_first()),
    }
}

fn has_changed() -> No {
    let message =
        "Something changed since you looked at it, so nothing was taken. Look at it again.";
    conflict("changed", message)
}

/// Writes the files of these steps, if this is still exactly what the user saw.
pub fn take(session: &Session, name: &str, wanted: &Wanted) -> Result<Value, No> {
    let taken = session.alone(|| {
        let own = present(session)?;
        let proposal = find(&own, name).map_err(trouble)?;
        let proposal = proposal.ok_or_else(|| no_proposal(name))?;
        let (merged, is_all, is_other) = {
            let against = proposal.against(&own).map_err(|_| has_changed())?;
            let steps = against.steps();
            let (merged, _) = against.with(&wanted.steps).map_err(|_| has_changed())?;
            let is_all = steps.iter().all(|step| merged.taken().contains(step));
            (merged, is_all, is_other(&against.since()))
        };
        if merged.taken().is_empty() || id(&proposal, &merged) != wanted.id {
            return Err(has_changed());
        }
        if !is_all || is_other {
            let (_, mistakes) = weigh(&session.folder, &own, &merged, name).map_err(trouble)?;
            if let Some((step, why)) = mistakes.first().filter(|_| !is_all) {
                let message = format!("{step} would not work with only these steps: {why}");
                return Err(trouble(message));
            }
        }
        write(&session.folder, &own, proposal, &merged, is_all).map_err(trouble)
    });
    // Also after a refusal, because the page then has an old one.
    session.look();
    let taken = taken?;
    let before = taken.before.map(|(place, copy)| {
        json!({ "place": plain(&place.display()), "command": copy, "files": taken.old })
    });
    Ok(json!({
        "files": taken.files,
        "new": taken.new,
        "before": before,
        "is_other": taken.is_other,
    }))
}

/// Deletes a proposal for good. The agent can read the reason.
pub fn refuse(session: &Session, name: &str, unwanted: &Unwanted) -> Result<Value, No> {
    let why = unwanted.why.as_deref().map(str::trim);
    let why = why.filter(|why| !why.is_empty()).map(str::to_owned);
    if why
        .as_ref()
        .is_some_and(|why| why.chars().count() > LONGEST)
    {
        let message = format!("The reason can have at most {LONGEST} characters.");
        return Err(No(StatusCode::BAD_REQUEST, "too_long", message));
    }
    let own = present(session)?;
    let proposal = find(&own, name).map_err(trouble)?;
    let proposal = proposal.ok_or_else(|| no_proposal(name))?;
    let is_same = proposal.id() == unwanted.id;
    let is_done = is_same
        && proposal
            .refuse(&own, why)
            .map_err(|error| trouble(format!("could not delete the proposal: {error}")))?;
    session.read_proposals();
    match is_done {
        true => Ok(json!({})),
        false => {
            let message = "Your agent has just proposed something else under this name, so nothing was refused.";
            Err(conflict("changed", message))
        }
    }
}
