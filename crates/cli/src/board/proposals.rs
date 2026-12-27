//! What agents propose, for the page: which proposals wait, what one of them would do, and the
//! answer of the user. The facts are the same as those of `cakrawala proposal`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::http::StatusCode;
use cakrawala_engine::approval::visible;
use cakrawala_engine::changes::{Change, name_of_file};
use cakrawala_engine::past::back::RUN;
use cakrawala_engine::programs::Text;
use cakrawala_engine::project::{self, Project};
use cakrawala_engine::proposal::compare::Compared;
use cakrawala_engine::proposal::refusal::LONGEST;
use cakrawala_engine::proposal::{
    self, Against, End, Interrupted, Merged, NotCompared, Outline, Price, Proposal, Refused, Since,
    open_steps,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::calls::No;
use super::follow::{self, Signs};
use super::past::{MOST_LINES_OF_ALL, changed_lines};
use super::session::{Session, conflict};
use super::state::{Seen, shows};
use super::{compared, question};
use crate::approve::{NO_LINE, NO_LONGER_STARTS, NOW_STARTS, ONLY_ENDS};
use crate::proposal::{
    News, because, cannot, find, free, halves, left, listed, news, not_compared, weigh, weigh_own,
    write,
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

/// The proposals as they were read last. Reading one copies all of its files, and the project
/// is looked at far more often than an agent proposes something.
#[derive(Default)]
pub struct Known(Option<(Of, Vec<Outline>)>);

/// What the proposals were read for: their files, and the data that the project misses.
type Of = (Signs, Vec<String>);

/// Those that wait for an answer, the newest first, and what was taken only in part.
/// `trouble` says why nobody knows.
pub fn waiting(seen: &Seen, folder: &Path, known: &mut Known) -> Value {
    let found = match &seen.project {
        None => Err(has_mistakes()),
        Some(_) if !seen.is_trusted => Err(asks_first()),
        Some(own) => all(own, folder, known),
    };
    let (all, trouble) = match found {
        Ok(all) => (all, None),
        Err(No(_, _, why)) => (Vec::new(), Some(why)),
    };
    // A project can have mistakes because of one, so these also come then.
    let is_asked = seen.project.is_some() && !seen.is_trusted;
    let halves = match is_asked {
        true => Vec::new(),
        false => halves(folder).unwrap_or_default(),
    };
    json!({
        "all": all,
        "halves": halves.iter().map(half).collect::<Vec<_>>(),
        "trouble": trouble,
    })
}

fn all(own: &Project, folder: &Path, known: &mut Known) -> Result<Vec<Value>, No> {
    let missing = own.missing_data().into_iter();
    let of = (
        follow::signs_of(signs(folder)),
        missing.map(str::to_owned).collect(),
    );
    // Taken out, so that nothing stays if this ends early.
    let before = known.0.take().filter(|(before, _)| *before == of);
    let (outlines, damaged) = match before {
        Some((_, outlines)) => (outlines, Vec::new()),
        None => {
            let home = ask::home().map_err(trouble)?;
            let (all, damaged) = Proposal::all(&home, own).map_err(unreadable)?;
            (all.into_iter().map(Proposal::outline).collect(), damaged)
        }
    };
    let steps = open_steps(&outlines, own).map_err(trouble)?;
    let all = outlines.iter().zip(&steps).filter_map(|(outline, steps)| {
        // One that is taken already is only waiting to be deleted.
        let is_taken = steps.as_ref().is_some_and(Vec::is_empty);
        (!is_taken).then(|| {
            json!({
                "name": outline.name,
                "id": outline.id,
                "at": at(outline.made),
                "steps": steps.as_deref().unwrap_or_default(),
                "is_damaged": false,
            })
        })
    });
    let damaged_ones = damaged.iter().map(|name| {
        json!({
            "name": visible(name), "id": "", "at": null, "steps": [], "is_damaged": true,
        })
    });
    let all = all.chain(damaged_ones).collect();
    if damaged.is_empty() && !outlines.iter().any(Outline::can_change) {
        known.0 = Some((of, outlines));
    }
    Ok(all)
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
    let mut since = against.since();
    let is_all = picked.is_all(&steps);
    // The prices from when it was made only say something about all of it, and about the
    // project as it was then.
    let (before, now, mistakes) = match &picked.merged {
        Some(merged) if !is_all || since.is_any() => {
            let (now, mistakes) = weigh(&session.folder, own, merged, name).map_err(trouble)?;
            let before = weigh_own(&session.folder, own).map_err(trouble)?;
            (before, now, mistakes)
        }
        _ => {
            let (before, now) = proposal.prices();
            (before.clone(), now.clone(), Vec::new())
        }
    };
    // Those of an interrupted one were not the user.
    if halves_of(session, name).is_empty() {
        since.by_user.append(&mut since.partly);
    }
    // Some steps alone can be a project that does not work. All of them were tried by the
    // agent, and what the user changed since is said.
    let is_broken = !is_all && !mistakes.is_empty();
    if let Some(merged) = picked.merged.as_ref().filter(|_| !is_broken) {
        shown["id"] = id(&proposal, merged, &against).into();
    }
    let mistakes = mistakes
        .iter()
        .map(|(step, why)| json!({ "step": step, "why": plain(why) }));
    shown["mistakes"] = mistakes.collect();
    shown["is_all"] = is_all.into();
    shown["before"] = weight(&before);
    shown["now"] = weight(&now);
    shown["steps"] = picked.rows(&against, own, &steps, (&before, &now));
    shown["reasons"] = json!(picked.reasons);
    shown["since"] = json!(sentences(&since));
    shown["results"] = results(&against, own);
    shown["between"] = json!(against.results().between);
    if let Some(merged) = &picked.merged {
        let news = news(own, merged).map_err(trouble)?;
        shown["rights"] = match news.wants.is_empty() {
            true => Value::Null,
            false => question::rights(&news.wants, news.has_sandbox),
        };
        shown["code"] = code(&news);
        shown["files"] = files(&merged.changes(), &proposal.place());
        shown["others"] = merged
            .others
            .iter()
            .map(|(step, file)| json!({ "step": step, "file": name_of_file(&plain(file)) }))
            .collect();
        shown["stay"] = json!(merged.stay);
    }
    Ok(shown)
}

/// The programs with other code that nobody asks about again.
fn code(news: &News) -> Value {
    if news.other_code.is_empty() {
        return Value::Null;
    }
    let notice = (!news.has_sandbox).then(|| ask::without_sandbox().map(|piece| piece.text));
    json!({ "steps": news.other_code, "notice": notice.map(|pieces| pieces.concat()) })
}

/// Another one as soon as anything is different of what the user saw. A change in another step
/// can break it, or make the result a different one.
fn id(proposal: &Proposal, merged: &Merged, against: &Against<'_>) -> String {
    let taken: Vec<&String> = merged.taken().iter().collect();
    let all = json!([proposal.id(), merged.id(), taken, against.own_id()]).to_string();
    blake3::hash(all.as_bytes()).to_string()
}

fn halves_of(session: &Session, name: &str) -> Vec<Interrupted> {
    let mut halves = halves(&session.folder).unwrap_or_default();
    halves.retain(|half| half.name == name);
    halves
}

/// What was changed already when taking it did not get to its end. The versions from before
/// are then in another place than those of today.
fn earlier(session: &Session, own: &Project, halves: &[Interrupted]) -> Value {
    let halves = halves.iter().map(|half| {
        let left = left(&session.folder, own, half);
        let (place, command) = left.before.unzip();
        json!({
            "files": left.files,
            "new": left.new,
            "place": place.map(|place| plain(&place.display())),
            "command": command.flatten(),
        })
    });
    halves.collect()
}

/// The steps that somebody picked.
struct Picked {
    wanted: Vec<String>,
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
            wanted,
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
            let is = match (against.is_there(step), against.keeps(step)) {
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
            // Also those that do not fit together, or nobody would know what to change.
            let is_picked = match &self.merged {
                Some(merged) => merged.taken().contains(step),
                None => self.wanted.contains(step),
            };
            let columns = results.columns.iter().find(|other| other.step == *step);
            json!({
                "name": step,
                "is": is,
                "is_picked": is_picked,
                "is_free": is_free,
                "why_not": why_not.as_ref().map(because),
                "needed_by": needed,
                "used_by": users.map(|node| &node.name).collect::<Vec<_>>(),
                "files": against.files_of(step),
                "work": [work(before, step), work(now, step)],
                "columns_gone": columns.map(|columns| &columns.gone),
                "columns_new": columns.map(|columns| &columns.new),
                "view": against.view(step).map(|(before, now)| {
                    json!({ "before": before, "now": now })
                }),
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
        format!("You took {steps} already. The results are compared with how it was before that.")
    });
    add(&since.taken_older, false, |steps| {
        format!(
            "You took an earlier version of {steps}. The results are compared with how it was before that."
        )
    });
    add(&since.by_user, true, |steps| {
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
    let mut left = MOST_LINES_OF_ALL;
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
            (before, Some(now)) => {
                if before.is_none() {
                    let note = "The one before cannot be shown. This is all of the new one.";
                    notes.push(note.to_owned());
                }
                let before = before.unwrap_or_default();
                let (lines, unseen) = changed_lines(&before, &now, &mut left);
                if unseen > 0 {
                    notes.push(look("has more changes than fit here"));
                }
                Some(lines)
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
        let (merged, is_all, id) = {
            let against = proposal.against(&own).map_err(|_| has_changed())?;
            let steps = against.steps();
            let (merged, _) = against.with(&wanted.steps).map_err(|_| has_changed())?;
            let is_all = steps.iter().all(|step| merged.taken().contains(step));
            let id = id(&proposal, &merged, &against);
            (merged, is_all, id)
        };
        if merged.taken().is_empty() || id != wanted.id {
            return Err(has_changed());
        }
        if !is_all {
            let (_, mistakes) = weigh(&session.folder, &own, &merged, name).map_err(trouble)?;
            if let Some((step, why)) = mistakes.first() {
                let message = format!("{step} would not work with only these steps: {why}");
                return Err(trouble(message));
            }
        }
        // Before the note about it is gone.
        let halves = halves_of(session, name);
        let earlier = earlier(session, &own, &halves);
        let taken = write(&session.folder, &own, proposal, &merged, is_all).map_err(trouble)?;
        Ok((taken, earlier))
    });
    // Also after a refusal, because the page then has an old one.
    session.look();
    let (taken, earlier) = taken?;
    let before = taken.before.map(|(place, copy)| {
        json!({ "place": plain(&place.display()), "command": copy, "files": taken.old })
    });
    Ok(json!({
        "files": taken.files,
        "new": taken.new,
        "before": before,
        "earlier": earlier,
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
    let earlier = earlier(session, &own, &halves_of(session, name));
    let is_same = proposal.id() == unwanted.id;
    let is_done = is_same
        && proposal
            .refuse(&own, why)
            .map_err(|error| trouble(format!("could not delete the proposal: {error}")))?;
    session.read_proposals();
    match is_done {
        true => Ok(json!({ "earlier": earlier })),
        false => {
            let message = "Your agent has just proposed something else under this name, so nothing was refused.";
            Err(conflict("changed", message))
        }
    }
}
