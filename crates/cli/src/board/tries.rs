//! The scratchpad: a few lines of SQL or Python that somebody tries on the results of the
//! project. They are kept only on this computer, and what comes out only until the board ends.
//! No card, no file and no result of the project changes.
//!
//! Light SQL answers without a click, as light steps do. Everything else waits for one.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use cakrawala_engine::command::Type;
use cakrawala_engine::computer;
use cakrawala_engine::duck::{Sift, Wanted};
use cakrawala_engine::flow::Plan;
use cakrawala_engine::guard::Guard;
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::preflight::Unknown;
use cakrawala_engine::programs::Checked;
use cakrawala_engine::recipe;
use cakrawala_engine::run::{Context, Source};
use cakrawala_engine::scratch::shelf::{self, Kept};
use cakrawala_engine::scratch::{self, Attempt, Ends, Language, Mistake, NotRun, Outcome};
use cakrawala_engine::status;
use cakrawala_engine::store::Store;
use serde::Deserialize;
use serde_json::{Value, json};

use super::calls::No;
use super::parts::{self, Found, shown_text};
use super::session::{Session, conflict, lock};
use super::{light, question, state};
use crate::ask::{self, Asks};
use crate::heavy::{self, Before, Heavy, Reply};
use crate::show::plain;
use crate::{own_program, preflight, progress, use_logins};

/// More than anybody can look at.
const MOST: usize = 50;

#[derive(Default)]
pub struct Tries {
    all: Mutex<All>,
}

#[derive(Default)]
struct All {
    /// Whether they were read from the disk. Before the yes to the project nothing is.
    is_read: bool,
    tries: BTreeMap<u32, One>,
    /// Goes up with everything that begins, so that nothing old comes after something new.
    count: u64,
    /// The highest number so far. A page can still know the try that had it.
    highest: u32,
}

struct One {
    language: Language,
    text: String,
    /// Goes up with each change of the text.
    edit: u64,
    said: Said,
    ran: Option<Arc<Ran>>,
    /// Finds out how heavy it is. Light SQL runs in there too.
    look: Option<Work>,
    /// What somebody started.
    run: Option<Work>,
    /// What ran to its end last or was stopped by the user, so that the same does not run again
    /// and again.
    tried: Option<String>,
    /// What went wrong when it ran, and with what. Another look finds no more of that.
    failed: Option<(String, Mistake)>,
    /// The look at the project that it was compared with.
    looks: u64,
}

impl One {
    fn new(language: Language, text: String) -> Self {
        Self {
            language,
            text,
            edit: 0,
            said: Said::default(),
            ran: None,
            look: None,
            run: None,
            tried: None,
            failed: None,
            looks: 0,
        }
    }

    /// What went wrong when it ran with this.
    fn failed_with(&self, key: Option<&String>) -> Option<Mistake> {
        let (failed, mistake) = self.failed.as_ref()?;
        (Some(failed) == key).then(|| mistake.clone())
    }

    fn work(&self, id: u64) -> bool {
        let works = self.look.iter().chain(&self.run);
        works.into_iter().any(|work| work.id == id)
    }
}

struct Work {
    id: u64,
    stop: Arc<AtomicBool>,
    /// Since when the lines themselves run.
    since: Option<Instant>,
}

/// What is known about a text without running it.
#[derive(Debug, Clone, Default)]
struct Said {
    /// Which text this is about. Nothing before the first look.
    edit: Option<u64>,
    /// What it depends on: the text and what it reads.
    key: Option<String>,
    reads: Vec<String>,
    weight: Value,
    unknown: Value,
    mistake: Option<Mistake>,
    /// The step that has to run first.
    needs: Option<String>,
    /// What the user has to allow first.
    question: Value,
    /// The question whether something this heavy may start.
    asks: Value,
    /// Whether it starts without a click.
    is_light: bool,
}

/// What came out of it. The files are there as long as this is.
struct Ran {
    id: u64,
    key: String,
    took: Duration,
    /// How many its table has, if that could be counted.
    rows: Option<u64>,
    outcome: Outcome,
}

/// Why something starts.
#[derive(Clone)]
enum Cause {
    /// The text or the project is new.
    News,
    /// Somebody wants it. With the question about heavy work that was answered.
    Click(Option<String>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct New {
    language: Language,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Text {
    language: Language,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Click {
    /// The answer to the question with this id.
    #[serde(default)]
    allow: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Name {
    name: String,
}

fn no_try() -> No {
    let message = "This try is not there any more.".to_owned();
    No(StatusCode::NOT_FOUND, "no_try", message)
}

fn trouble(message: &str) -> No {
    conflict("trouble", plain(&message))
}

fn store_trouble(error: &std::io::Error) -> No {
    trouble(&format!("The scratchpad could not be saved: {error}"))
}

impl Tries {
    /// Those that are there. Reads them once the project is allowed.
    fn all(&self, session: &Session) -> MutexGuard<'_, All> {
        // Not while they are held, because whoever asks for the state holds that first.
        let is_trusted = session.is_trusted();
        let mut all = lock(&self.all);
        if !all.is_read && is_trusted {
            all.is_read = true;
            let kept = shelf::all(&Store::new(&session.folder)).into_iter();
            let kept = kept.take(MOST);
            all.tries = kept
                .map(|one| (one.id, One::new(one.language, one.text)))
                .collect();
            let last = all.tries.last_key_value().map(|(id, _)| *id);
            all.highest = last.unwrap_or_default();
        }
        all
    }

    /// For the page.
    pub fn shown(&self) -> Value {
        let all = lock(&self.all);
        let tries = all.tries.iter().map(|(id, one)| one.shown(*id));
        tries.collect()
    }

    /// Ends all of them.
    pub fn stop(&self) {
        for one in lock(&self.all).tries.values() {
            for work in one.look.iter().chain(&one.run) {
                work.stop.store(true, Ordering::SeqCst);
            }
        }
    }

    pub fn is_working(&self) -> bool {
        let all = lock(&self.all);
        let mut tries = all.tries.values();
        tries.any(|one| one.look.is_some() || one.run.is_some())
    }

    /// Whether somebody waits for one of them.
    pub fn is_running(&self) -> bool {
        lock(&self.all).tries.values().any(|one| one.run.is_some())
    }

    /// Whether one of them can use all of the memory.
    pub fn is_running_python(&self) -> bool {
        let all = lock(&self.all);
        let mut tries = all.tries.values();
        tries.any(|one| one.language == Language::Python && one.run.is_some())
    }

    /// Takes all results away, before the board ends.
    pub fn forget_results(&self) {
        for one in lock(&self.all).tries.values_mut() {
            one.ran = None;
        }
    }

    fn ran(&self, id: u32) -> Result<Arc<Ran>, No> {
        let all = lock(&self.all);
        let ran = all.tries.get(&id).ok_or_else(no_try)?.ran.clone();
        let message = "it has not run yet".to_owned();
        ran.ok_or(No(StatusCode::NOT_FOUND, "no_result", message))
    }
}

impl One {
    fn shown(&self, id: u32) -> Value {
        let said = &self.said;
        let is_known = said.edit == Some(self.edit);
        let since = [&self.run, &self.look].into_iter().flatten();
        let since = since.filter_map(|work| work.since).min();
        let mistake = |mistake: &Mistake| json!({ "line": mistake.line, "message": shown_text(&mistake.message) });
        json!({
            "id": id,
            "language": self.language,
            "text": self.text,
            "edit": self.edit,
            // Whether what follows is about this text, and not about the one before.
            "is_known": is_known,
            "reads": said.reads,
            "weight": said.weight,
            "unknown": said.unknown,
            "mistake": said.mistake.as_ref().map(mistake),
            "needs": said.needs,
            "question": said.question,
            "asks": said.asks,
            "is_light": said.is_light,
            // Somebody started it, and can stop it.
            "is_running": self.run.is_some(),
            "seconds": since.map(|since| since.elapsed().as_secs_f64()),
            "ran": self.ran.as_ref().map(|ran| json!({
                "id": ran.id,
                "is_current": is_known && said.key.as_ref() == Some(&ran.key),
                "seconds": ran.took.as_secs_f64(),
                "has_rows": ran.outcome.table.is_some(),
                "rows": ran.rows,
                "pictures": ran.outcome.pictures.len(),
                "text": ran.outcome.text.as_deref().map(shown_text),
                "printed": shown_text(&ran.outcome.printed),
                "mistake": ran.outcome.mistake.as_ref().map(mistake),
            })),
        })
    }
}

/// Another one at the end.
pub fn add(session: &Arc<Session>, new: &New) -> Result<Value, No> {
    if !session.is_trusted() {
        return Err(conflict("asks_first", "Allow this project first."));
    }
    let id = {
        let mut all = session.tries.all(session);
        if all.tries.len() >= MOST {
            return Err(trouble(&format!(
                "There are {MOST} tries already. Delete one first."
            )));
        }
        let id = all.highest.saturating_add(1);
        let one = One::new(new.language, String::new());
        let kept = Kept {
            id,
            language: one.language,
            text: String::new(),
        };
        shelf::keep(&Store::new(&session.folder), &kept).map_err(|error| store_trouble(&error))?;
        all.tries.insert(id, one);
        all.highest = id;
        id
    };
    session.say_news();
    Ok(json!({ "id": id }))
}

/// What somebody typed. Nobody else can have changed it, so the last one counts.
pub fn write(session: &Arc<Session>, id: u32, new: Text) -> Result<Value, No> {
    let edit = {
        let mut all = session.tries.all(session);
        let one = all.tries.get_mut(&id).ok_or_else(no_try)?;
        if new.text.len() > shelf::LONGEST {
            return Err(trouble("This is too long to try."));
        }
        let kept = Kept {
            id,
            language: new.language,
            text: new.text.clone(),
        };
        shelf::keep(&Store::new(&session.folder), &kept).map_err(|error| store_trouble(&error))?;
        if one.language != new.language {
            // What the other language gave says nothing about this one.
            one.ran = None;
            one.tried = None;
            one.failed = None;
        }
        (one.language, one.text) = (new.language, new.text);
        one.edit += 1;
        // An answer to the old query is of no use. Python can take long, and somebody wanted it.
        if one.language == Language::Sql
            && let Some(run) = one.run.take()
        {
            run.stop.store(true, Ordering::SeqCst);
        }
        one.edit
    };
    start(session, id, Cause::News)?;
    Ok(json!({ "edit": edit }))
}

pub fn run(session: &Arc<Session>, id: u32, click: Click) -> Result<Value, No> {
    start(session, id, Cause::Click(click.allow))?;
    Ok(json!({ "started": true }))
}

pub fn stop(session: &Session, id: u32) -> Result<Value, No> {
    let mut all = session.tries.all(session);
    let one = all.tries.get_mut(&id).ok_or_else(no_try)?;
    one.tried.clone_from(&one.said.key);
    for work in one.look.iter().chain(&one.run) {
        work.stop.store(true, Ordering::SeqCst);
    }
    Ok(json!({ "stopping": true }))
}

pub fn delete(session: &Session, id: u32) -> Result<Value, No> {
    {
        let mut all = session.tries.all(session);
        let one = all.tries.get(&id).ok_or_else(no_try)?;
        for work in one.look.iter().chain(&one.run) {
            work.stop.store(true, Ordering::SeqCst);
        }
        shelf::forget(&Store::new(&session.folder), id).map_err(|error| store_trouble(&error))?;
        all.tries.remove(&id);
    }
    session.say_news();
    Ok(json!({ "deleted": true }))
}

/// Says yes to what this try wants, if that is the question that is open now.
pub fn allow(session: &Arc<Session>, id: u32, asked: &str) -> Result<Value, No> {
    let (language, text) = {
        let all = session.tries.all(session);
        let one = all.tries.get(&id).ok_or_else(no_try)?;
        (one.language, one.text.clone())
    };
    let attempt = scratch::load(&session.folder, language, &text);
    let mut attempt = attempt.map_err(|mistake| trouble(&mistake.message))?;
    use_logins(&mut attempt.project);
    match ask::asks(&attempt.project).map_err(|message| trouble(&message))? {
        Asks::Nothing | Asks::Approved => {}
        // The very same question is saved, so nothing can get in between.
        Asks::This(question) if question.id() == asked => {
            ask::allow(&question).map_err(|message| trouble(&message))?;
        }
        Asks::This(_) => {
            return Err(conflict(
                "question_changed",
                "This try changed and now asks for something else. Please read it again.",
            ));
        }
    }
    start(session, id, Cause::News)?;
    Ok(json!({ "allowed": true }))
}

/// Makes a step out of it, with its own file and its wires. The try is gone then.
pub fn make_step(session: &Arc<Session>, id: u32, new: &Name) -> Result<Value, No> {
    let (language, text, ends) = {
        let all = session.tries.all(session);
        let one = all.tries.get(&id).ok_or_else(no_try)?;
        let is_same = |ran: &&Arc<Ran>| {
            one.said.edit == Some(one.edit) && one.said.key.as_ref() == Some(&ran.key)
        };
        let ends: Option<Ends> = one.ran.as_ref().filter(is_same).map(|ran| ran.outcome.ends);
        (one.language, one.text.clone(), ends)
    };
    session.add_step(&new.name, |folder| {
        let made = scratch::make_step(folder, language, &text, &new.name, ends);
        made.map_err(|mistake| match mistake.line {
            Some(line) => format!("Line {line}: {}", mistake.message),
            None => mistake.message,
        })
    })?;
    delete(session, id)?;
    Ok(json!({ "step": new.name }))
}

pub fn rows(session: &Session, id: u32, from: usize, most: Option<usize>) -> Result<Value, No> {
    let ran = session.tries.ran(id)?;
    let gone = || {
        No(
            StatusCode::NOT_FOUND,
            "no_result",
            "it gave no table".to_owned(),
        )
    };
    let table = ran.outcome.table.clone().ok_or_else(gone)?;
    let page = (from, most);
    let stop = &session.is_over;
    parts::rows_of(&session.engine, table, page, Sift::default(), stop)
}

/// The picture with this number, from 1 on. It stays until it is sent.
pub fn picture(session: &Session, id: u32, number: usize) -> Result<Found, No> {
    let ran = session.tries.ran(id)?;
    let path: Option<PathBuf> = number
        .checked_sub(1)
        .and_then(|at| ran.outcome.pictures.get(at).cloned());
    let gone = || {
        No(
            StatusCode::NOT_FOUND,
            "no_result",
            "there is no such picture".to_owned(),
        )
    };
    Ok(Found {
        path: path.ok_or_else(gone)?,
        kind: Type::File("png".to_owned()),
        keep: Some(ran),
    })
}

/// Compares all of them with the project after somebody looked at it. Light SQL whose results
/// are new answers again.
pub fn follow(session: &Arc<Session>) {
    let looks = session.looks();
    if !session.is_trusted() {
        return;
    }
    let ids: Vec<u32> = {
        let all = session.tries.all(session);
        // One that runs is compared when it is done.
        let old = all.tries.iter();
        let old = old.filter(|(_, one)| one.run.is_none() && one.looks != looks);
        old.map(|(id, _)| *id).collect()
    };
    for id in ids {
        // One that is gone needs nothing.
        let _ = start(session, id, Cause::News);
    }
}

fn start(session: &Arc<Session>, id: u32, cause: Cause) -> Result<(), No> {
    let is_click = matches!(cause, Cause::Click(_));
    let stop = Arc::new(AtomicBool::new(false));
    let job = {
        // Not while the tries are held, because a run asks for both.
        let is_busy = is_click && session.is_running_for_someone();
        // Before it reads anything. What changes later is new to it.
        let looks = session.looks();
        let mut all = session.tries.all(session);
        if session.is_over.load(Ordering::SeqCst) {
            return Err(conflict("over", "the board is about to end"));
        }
        all.count += 1;
        let work = Work {
            id: all.count,
            stop: Arc::clone(&stop),
            since: None,
        };
        let number = work.id;
        let runs_already = all.tries.values().any(|one| one.run.is_some());
        let one = all.tries.get_mut(&id).ok_or_else(no_try)?;
        if is_click {
            if one.run.is_some() {
                return Err(conflict("busy", "It runs already."));
            }
            // Each program can use all of the memory.
            if one.language == Language::Python && (is_busy || runs_already) {
                return Err(conflict(
                    "busy",
                    "Something else runs. Wait for its end first.",
                ));
            }
            one.run = Some(work);
        }
        if let Some(old) = one.look.take() {
            old.stop.store(true, Ordering::SeqCst);
        }
        one.looks = looks;
        if !is_click {
            one.look = Some(Work {
                id: number,
                stop: Arc::clone(&stop),
                since: None,
            });
        }
        Job {
            session: Arc::clone(session),
            id,
            number,
            edit: one.edit,
            language: one.language,
            text: one.text.clone(),
            tried: one.tried.clone(),
            cause,
            stop,
        }
    };
    session.say_news();
    thread::spawn(move || job.go());
    Ok(())
}

/// One look at a try, and maybe its run.
struct Job {
    session: Arc<Session>,
    id: u32,
    /// The number of its work.
    number: u64,
    edit: u64,
    language: Language,
    text: String,
    tried: Option<String>,
    cause: Cause,
    stop: Arc<AtomicBool>,
}

impl Job {
    fn go(self) {
        let mut said = Said {
            edit: Some(self.edit),
            ..Said::default()
        };
        let done = catch_unwind(AssertUnwindSafe(|| self.look(&mut said)));
        if done.is_err() {
            let message = "Something went wrong in Cakrawala. This is a bug on our side.";
            said.mistake = Some(mistake(message));
        }
        self.end(Some(said));
        if matches!(self.cause, Cause::Click(_)) {
            follow(&self.session);
        }
    }

    /// Changes the try, unless something newer took its place.
    fn tell(&self, change: impl FnOnce(&mut One)) {
        let mut all = lock(&self.session.tries.all);
        let one = all
            .tries
            .get_mut(&self.id)
            .filter(|one| one.work(self.number));
        if let Some(one) = one {
            change(one);
        }
        drop(all);
        self.session.say_news();
    }

    fn end(&self, said: Option<Said>) {
        let is_stopped = self.stop.load(Ordering::SeqCst);
        self.tell(|one| {
            for work in [&mut one.look, &mut one.run] {
                if work.as_ref().is_some_and(|work| work.id == self.number) {
                    *work = None;
                }
            }
            // A look that was stopped knows nothing. The text can be another one by now.
            if let Some(said) = said
                && said.edit == Some(one.edit)
                && (!is_stopped || said.key.is_some())
            {
                one.said = said;
            }
        });
    }

    /// Finds out all about the text, and runs it if it may. What it gives is told at once.
    fn look(&self, said: &mut Said) {
        if let Err(message) = self.try_it(said)
            && !self.stop.load(Ordering::SeqCst)
        {
            said.mistake.get_or_insert(mistake(&message));
        }
    }

    fn try_it(&self, said: &mut Said) -> Result<(), String> {
        let (session, stop) = (&*self.session, &*self.stop);
        if self.text.trim().is_empty() {
            return Ok(());
        }
        let mut attempt = match scratch::load(&session.folder, self.language, &self.text) {
            Ok(attempt) => attempt,
            Err(mistake) => {
                said.mistake = Some(mistake);
                return Ok(());
            }
        };
        said.reads.clone_from(&attempt.reads);
        let seen = session.seen();
        attempt.use_saved(|step| {
            seen.as_ref()
                .is_some_and(|seen| seen.results.contains_key(step))
        });
        use_logins(&mut attempt.project);
        let project = &attempt.project;
        if let Asks::This(question) = ask::asks(project)? {
            said.question = question::shape(project, &question);
            return Ok(());
        }
        let approved = ask::approval(project, false)?;
        let store = Store::new(&session.folder);
        let trouble = |error: std::io::Error| format!("could not use the saved results: {error}");
        // Until the end. Nothing may be deleted while it is needed.
        let _in_use = store
            .in_use()
            .map_err(trouble)?
            .ok_or("Another Cakrawala command is changing this project. Try again in a moment.")?;
        let settings = ask::settings()?;
        let guard = Guard::new(own_program()?).with_caches(&ask::home()?);
        let mut ledger = Ledger::open(&store).map_err(trouble)?;
        if let Some(computer) = ask::computer() {
            ledger = ledger.on(computer);
        }
        let engine = &session.engine;
        let data = progress::look(project, &store, engine, &approved, stop, None);
        let recipes = recipe::recipes(project, &data, &store).map_err(trouble)?;
        match recipes.get(&attempt.step) {
            Some(Ok(recipe)) => said.key = Some(recipe.key().to_string()),
            Some(Err(unknown))
                if unknown.node != attempt.step && attempt.is_step(&unknown.node) =>
            {
                said.needs = Some(unknown.node.clone());
                return Ok(());
            }
            Some(Err(unknown)) => return Err(unknown.reason.clone()),
            None => {}
        }
        let found =
            preflight::before_a_run(project, &approved, &data, &store, &ledger, engine, stop);
        let found = found.map_err(trouble)?;
        let guessed = found.with_guesses();
        if stop.load(Ordering::SeqCst) {
            said.key = None;
            return Ok(());
        }
        let mut shape = json!({});
        if let Some((_, work)) = guessed.steps.iter().find(|(step, _)| *step == attempt.step) {
            if let (Language::Sql, Err(Unknown::Broken(message))) = (self.language, work) {
                said.mistake = Some(attempt.placed(message));
                return Ok(());
            }
            state::weigh(&mut shape, &attempt.step, work, &guessed);
        }
        said.weight = shape["weight"].take();
        said.unknown = shape["unknown"].take();
        let standings = status::all(project, &data, &store, &ledger).unwrap_or_default();
        said.is_light = self.language == Language::Sql
            && light::steps(project, &guessed, &standings).contains(&attempt.step[..]);
        let allowed = match &self.cause {
            Cause::News => {
                let key = said.key.clone();
                let runs = said.is_light && session.runs_light() && self.tried != key;
                self.tell(|one| {
                    if !runs {
                        said.mistake = one.failed_with(key.as_ref());
                    }
                    one.said = said.clone();
                });
                if !runs {
                    return Ok(());
                }
                None
            }
            Cause::Click(allowed) => allowed.as_ref(),
        };
        // The same question as before a run of the project.
        if let Some(from) = settings.ask_from {
            let before = Before {
                project,
                found: &found,
                guessed: &guessed,
                standings: Some(&standings),
            };
            let targets = [attempt.step.clone()];
            let mut plan = Plan::new(project, &data, &targets);
            let mut open = Value::Null;
            let ask = |steps: &[Heavy], rest: Option<&str>| {
                let asks = state::asks(None, steps, rest);
                if allowed.is_some_and(|allowed| asks["id"] == allowed[..]) {
                    return Some(Reply::Yes);
                }
                open = asks;
                None
            };
            if heavy::decide(&before, &mut plan, from, ask).is_none() {
                said.asks = open;
                return Ok(());
            }
        }
        let context = Context {
            project: &Checked::of_project(project)?,
            data: &data,
            store: &store,
            engine,
            stop,
            limits: settings.limits(computer::limits(&session.folder)),
            guard: &guard,
        };
        self.run(&attempt, &context, &recipes, said)
    }

    fn run(
        &self,
        attempt: &Attempt,
        context: &Context<'_>,
        recipes: &recipe::Recipes,
        said: &mut Said,
    ) -> Result<(), String> {
        let clock = Instant::now();
        self.tell(|one| {
            for work in one.look.iter_mut().chain(&mut one.run) {
                if work.id == self.number {
                    work.since = Some(clock);
                }
            }
        });
        match attempt.run(context, recipes) {
            Ok(outcome) => {
                let took = clock.elapsed();
                let count = |source: &Source| {
                    let wanted = Wanted {
                        source: source.clone(),
                        columns: Vec::new(),
                        skip: 0,
                        rows: 1,
                        counts: true,
                        characters: 1,
                        sift: Sift::default(),
                    };
                    self.session.engine.peek(wanted, &self.stop).ok()?.all_rows
                };
                let rows = outcome.table.as_ref().and_then(count);
                let ran = Arc::new(Ran {
                    id: self.number,
                    key: said.key.clone().unwrap_or_default(),
                    took,
                    rows,
                    outcome,
                });
                // Also if the text is another one by now. Then it says so.
                self.tell(|one| one.ran = Some(ran));
            }
            // It can run once more, when what it needs is there.
            Err(NotRun::Stopped) => return Ok(()),
            Err(NotRun::NotReady(step)) => {
                said.needs = Some(step);
                return Ok(());
            }
            Err(NotRun::Over(over)) => said.mistake = Some(mistake(&over.to_string())),
            Err(NotRun::Mistake(mistake)) => said.mistake = Some(mistake),
        }
        self.tell(|one| {
            one.tried.clone_from(&said.key);
            one.failed = said.key.clone().zip(said.mistake.clone());
        });
        Ok(())
    }
}

fn mistake(message: &str) -> Mistake {
    Mistake {
        line: None,
        message: message.to_owned(),
    }
}
