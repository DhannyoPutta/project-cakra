//! What the board remembers while it is open: the last look at the project, and the one run
//! that can go on. A run has a thread of its own, so it needs no page that watches.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use cakrawala_engine::complexity::Grade;
use cakrawala_engine::computer;
use cakrawala_engine::duck::Duck;
use cakrawala_engine::edit::{self, Change, NotWritten};
use cakrawala_engine::flow::{self, End, Event, NotRun, Plan, Report};
use cakrawala_engine::guard::Guard;
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::programs::Checked;
use cakrawala_engine::project::{self, Kind, Project};
use cakrawala_engine::recipe::{self, Data};
use cakrawala_engine::run::Context;
use cakrawala_engine::shown;
use cakrawala_engine::status;
use cakrawala_engine::store::{SavedResult, Store};
use cakrawala_engine::stories::{self, Beginning};
use cakrawala_engine::undo::{self, Kept};
use cakrawala_engine::views::{self, View, charts};
use cakrawala_engine::wires::{self as all_wires, Wire};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio::sync::{oneshot, watch};

use super::calls::No;
use super::follow::{self, Signs};
use super::light::{self, Switch};
use super::opened;
use super::parts::{self, Glances};
use super::past;
use super::places::{self, Place, Places};
use super::proposals;
use super::state::{self, Live, Seen};
use super::terminal::Terminal;
use super::tries::{self, Tries};
use super::wires::{self, Colour, Colours};
use crate::ask::{self, Asks};
use crate::heavy::{self, Before, Heavy, Reply};
use crate::show::{plain, warn};
use crate::{connect, engine, history, own_program, preflight, progress, use_logins};

/// How long to wait for the end of a run before we leave. What still works then ends with
/// us.
const PATIENCE: Duration = Duration::from_secs(10);

/// When light SQL that could not start is tried again.
const LATER: Duration = Duration::from_secs(5);

struct Gives<'a>(&'a AtomicUsize);

impl Drop for Gives<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

pub struct Session {
    pub folder: PathBuf,
    pub engine: Duck,
    pub terminal: Arc<Terminal>,
    pub tries: Tries,
    now: Mutex<Now>,
    /// How many tables are saved or copied now.
    giving: AtomicUsize,
    /// Says that something changed, but not what.
    news: watch::Sender<()>,
    /// Whether its tab is closed. Then nothing starts by itself.
    is_quiet: AtomicBool,
    /// Held while someone looks, so that an older look never replaces a newer one.
    looking: Mutex<()>,
    /// The same for the proposals of agents.
    reading: Mutex<proposals::Known>,
    /// The same for the places of the cards, for the views and for the stories.
    placing: Mutex<()>,
    /// The same for what the page changes in the project.
    editing: Mutex<()>,
    deleted: Mutex<Deleted>,
    /// And for the switch and the open cards, so that the page and its files never say
    /// different things.
    switching: Mutex<()>,
    pub glances: Mutex<Glances>,
    /// Earlier runs that the page looks at.
    pub pasts: past::Open,
    /// Whether the program ends. Then nothing new starts.
    pub is_over: AtomicBool,
}

/// The last thing that somebody deleted on the page, while it can still come back.
#[derive(Default)]
struct Deleted {
    /// Goes up with each, so that a page with an older one brings back nothing else.
    number: u64,
    files: Vec<Kept>,
}

/// What the page wrote for a step.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewCode {
    text: String,
    /// The version of the code that was changed.
    before: String,
    /// A version that the user decided against. It stays in the history.
    other: Option<String>,
}

/// One change of the project file, and where the card of a new step goes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewShape {
    change: Change,
    #[serde(default)]
    place: Option<Place>,
}

/// Something new about a chart of the canvas, and where it stands if it is a new one.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewChart {
    change: charts::Change,
    #[serde(default)]
    place: Option<Place>,
}

/// Goes up with each change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Moment {
    pub state: u64,
    pub run: u64,
}

type Results = BTreeMap<String, SavedResult>;

#[derive(Default)]
struct Now {
    moment: Moment,
    seen: Option<Arc<Seen>>,
    /// The last one that could be read. Half a sentence in the file does not take it away.
    name: Option<String>,
    /// How often someone looked. The page then asks again for the parts that it shows.
    looks: u64,
    places: Places,
    colours: Colours,
    /// How often the page moved cards or coloured wires. It then knows which state has what it did.
    placed: u64,
    views: Vec<View>,
    /// Those that stand on the canvas, each as a view with one card.
    charts: Vec<View>,
    /// How the story of each step begins.
    stories: BTreeMap<String, Beginning>,
    /// What agents propose, as the page gets it.
    proposals: Value,
    /// The steps whose cards show their settings.
    open_cards: BTreeSet<String>,
    /// The results of the steps that ended since that look.
    fresh: BTreeMap<String, Results>,
    /// What a card shows of each result, by the name of the step.
    glances: HashMap<String, Value>,
    run: Option<Going>,
    /// Whether steps run in another program, such as `cakrawala run` in a terminal.
    is_elsewhere: bool,
    /// How many clicks wait until what runs by itself is over.
    waiting: usize,
    last: Last,
    light: Switch,
    /// Why light SQL waits, or what was wrong with its last run.
    light_trouble: Option<Trouble>,
    tried: Tried,
    /// The records after a run that nobody asked for yet.
    records: Option<Signs>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Trouble {
    text: String,
    /// How to change that, for whoever asks.
    hint: Option<String>,
}

impl From<String> for Trouble {
    fn from(text: String) -> Self {
        Self { text, hint: None }
    }
}

/// What of a run could not be written down.
fn notice(report: &Report) -> Option<String> {
    let run = report.not_recorded.as_ref().map(|reason| {
        let reason = plain(reason);
        format!("This run could not be recorded, so the Why tab may be incomplete: {reason}")
    });
    run.or_else(|| {
        let reason = plain(report.not_kept.as_ref()?);
        Some(format!(
            "This version of the project could not be kept for looking back later: {reason}"
        ))
    })
}

/// What ran by itself last, so that the same is not tried again and again.
#[derive(Default)]
struct Tried {
    files: Signs,
    steps: BTreeSet<String>,
    /// If it could not even start, when it is tried again.
    again: Option<Instant>,
}

/// Why something runs.
enum Cause {
    /// Somebody wants it.
    Click(Order),
    /// It is light SQL.
    Light,
}

/// What came out of the last run, as far as a look does not say it.
#[derive(Default)]
struct Last {
    summary: Value,
    /// The steps that did not end well.
    steps: BTreeMap<String, Value>,
    /// The ones that did.
    good: Vec<String>,
    /// The question about heavy steps, if it was not answered.
    asks: Value,
    /// Whether the summary says why nothing started, and the tab was closed at that time.
    is_untold: bool,
    about: About,
}

impl Last {
    /// For whoever closed the tab before it was clear that nothing starts.
    fn not_started(step: Option<&str>, why: &str) -> Self {
        Self {
            summary: json!({
                "step": step,
                "words": format!("It did not start: {why}"),
                "is_good": false,
                "was_stopped": false,
                "notice": null,
            }),
            is_untold: true,
            ..Self::default()
        }
    }
}

/// What a run worked with, and what the disk said after it. As long as both are the same,
/// what the run said still counts.
#[derive(Default, PartialEq, Eq)]
struct About {
    files: Signs,
    records: Signs,
}

impl Now {
    /// Takes over a look at the project. What ran well by itself can run once more from this
    /// moment on, or a result that is lost right after it would stay away.
    fn see(&mut self, seen: Arc<Seen>) {
        self.tried.steps.retain(|step| seen.light.contains(step));
        self.seen = Some(seen);
    }

    /// Takes over what a look found. `older` are the steps that had ended when it began. It
    /// can have missed the others.
    fn take(&mut self, mut glances: HashMap<String, Value>, older: &BTreeSet<String>) {
        self.fresh.retain(|step, _| !older.contains(step));
        for step in self.fresh.keys() {
            glances.extend(self.glances.remove_entry(step));
        }
        self.glances = glances;
        self.looks += 1;
    }

    /// Takes over what a run of light SQL said. What someone wanted to know stays.
    fn add_light(&mut self, light: Last) {
        for step in &light.good {
            self.last.steps.remove(step);
        }
        self.last.steps.extend(light.steps);
        self.last.about = light.about;
        let notice = light.summary["notice"].as_str();
        self.light_trouble = notice.map(|notice| notice.to_owned().into());
    }
}

struct Going {
    step: Option<String>,
    is_light: bool,
    began: Instant,
    stop: Arc<AtomicBool>,
    /// In run order. Empty until it is clear what runs.
    steps: Vec<(String, Live)>,
}

/// What to run: everything that is out of date, or one step and what it needs.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Order {
    step: Option<String>,
    heavy: Option<Said>,
}

/// The answer to the question about heavy steps, which has this id.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Said {
    id: String,
    allow: bool,
}

pub enum Began {
    Started,
    /// Nothing ran, because this has to be answered first.
    Asks(Value),
    Not(No),
}

/// Tells the one who asked for the run how it began. Only the first time counts.
struct Teller(Option<oneshot::Sender<Began>>);

impl Teller {
    fn tell(&mut self, began: Began) {
        if let Some(teller) = self.0.take() {
            // Whoever asked can have gone. The run goes on.
            let _ = teller.send(began);
        }
    }
}

pub fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn conflict(error: &'static str, message: impl Into<String>) -> No {
    No(StatusCode::CONFLICT, error, message.into())
}

impl Session {
    pub fn new(folder: &Path, news: watch::Sender<()>, has_terminal: bool) -> Result<Self, String> {
        // Complete, because the texts for the user have it in them.
        let folder = std::path::absolute(folder).map_err(|error| error.to_string())?;
        let now = Now {
            light: Switch::read(&folder),
            open_cards: ask::home()
                .map(|home| opened::read(&home, &folder))
                .unwrap_or_default(),
            ..Now::default()
        };
        let terminal = Terminal::new(folder.clone(), has_terminal);
        Ok(Self {
            folder,
            engine: engine()?,
            terminal: Arc::new(terminal),
            tries: Tries::default(),
            now: Mutex::new(now),
            news,
            giving: AtomicUsize::new(0),
            is_quiet: AtomicBool::new(false),
            looking: Mutex::default(),
            reading: Mutex::default(),
            placing: Mutex::default(),
            editing: Mutex::default(),
            deleted: Mutex::default(),
            switching: Mutex::default(),
            glances: Mutex::default(),
            pasts: Mutex::default(),
            is_over: AtomicBool::new(false),
        })
    }

    pub fn listen(&self) -> watch::Receiver<()> {
        self.news.subscribe()
    }

    pub fn moment(&self) -> Moment {
        lock(&self.now).moment
    }

    /// The last look at the project. Nothing before the first one is done.
    pub fn seen(&self) -> Option<Arc<Seen>> {
        lock(&self.now).seen.clone()
    }

    /// The results of a step that fit to the project as it was seen, or else those of an
    /// earlier run. The state says which.
    pub fn results(&self, step: &str) -> Results {
        let now = lock(&self.now);
        let seen = || {
            let seen = now.seen.as_ref()?;
            seen.results.get(step).or_else(|| seen.older.get(step))
        };
        let results = now.fresh.get(step).or_else(seen);
        results.cloned().unwrap_or_default()
    }

    /// Changes something and says so. `is_state` is false for progress alone.
    fn change(&self, is_state: bool, change: impl FnOnce(&mut Now)) {
        let mut now = lock(&self.now);
        change(&mut now);
        match is_state {
            true => now.moment.state += 1,
            false => now.moment.run += 1,
        }
        drop(now);
        self.news.send_replace(());
    }

    /// Everything the page needs.
    pub fn state(&self) -> Option<Value> {
        let tries = self.tries.shown();
        let now = lock(&self.now);
        let mut state = now.seen.as_ref()?.shape.clone();
        let steps = state["steps"].as_array_mut();
        for step in steps.into_iter().flatten() {
            let name = step["name"].as_str().unwrap_or_default().to_owned();
            if let Some(fresh) = now.fresh.get(&name) {
                step["old"] = Value::Null;
                for result in step["results"].as_array_mut().into_iter().flatten() {
                    let own = result["name"].as_str().unwrap_or_default();
                    result["is_there"] = fresh.contains_key(own).into();
                    result["is_old"] = false.into();
                }
            }
            let live = now.run.as_ref().map(|run| run.steps.iter());
            let live = live.into_iter().flatten().find(|(step, _)| *step == name);
            if let Some((_, live)) = live {
                step["standing"] = live.standing();
            } else if let Some(standing) = now.last.steps.get(&name) {
                step["standing"] = standing.clone();
            }
            if let Some(Value::Object(glance)) = now.glances.get(&name) {
                for (field, value) in glance {
                    step[field] = value.clone();
                }
            }
        }
        state["run"] = now.run.as_ref().map_or(Value::Null, Going::shown);
        state["is_running_elsewhere"] = (now.is_elsewhere && now.run.is_none()).into();
        state["last_run"] = now.last.summary.clone();
        state["asks"] = now.last.asks.clone();
        state["looks"] = now.looks.into();
        state["tries"] = tries;
        state["places"] = json!(now.places.known);
        state["wire_colours"] = json!(now.colours.known);
        state["placed"] = now.placed.into();
        state["open_cards"] = json!(now.open_cards);
        state["views"] = json!(now.views);
        state["charts"] = json!(now.charts);
        state["stories"] = json!(now.stories);
        state["proposals"] = match &now.proposals {
            // Nobody looked yet.
            Value::Null => proposals::none(),
            found => found.clone(),
        };
        let unread = now.light.trouble.clone().map(Trouble::from);
        let trouble = unread.as_ref().or(now.light_trouble.as_ref());
        let next = now.seen.as_ref().map(|seen| &seen.light);
        let next = next.filter(|_| now.light.is_on && trouble.is_none());
        state["light"] = json!({
            "is_on": now.light.is_on,
            // What starts without a click as soon as nothing else runs.
            "next": next.cloned().unwrap_or_default(),
            "trouble": trouble.map(|trouble| plain(&trouble.text)),
            "hint": trouble.and_then(|trouble| trouble.hint.as_ref()).map(plain),
        });
        let problems = now.places.problems.iter().chain(&now.colours.problems);
        let problems = problems.map(
            |(file, problem)| json!({ "file": file, "line": null, "message": plain(problem) }),
        );
        if let Some(warnings) = state["warnings"].as_array_mut() {
            warnings.extend(problems);
        }
        Some(state)
    }

    /// Only what changes while a run goes on.
    pub fn run_now(&self) -> Option<Value> {
        let now = lock(&self.now);
        let run = now.run.as_ref()?;
        let steps = run.steps.iter();
        let steps: Map<String, Value> = steps
            .map(|(name, live)| (name.clone(), live.standing()))
            .collect();
        Some(json!({ "run": run.shown(), "steps": steps }))
    }

    /// Looks at the project as it is now.
    pub fn look(&self) {
        self.look_after(|now| now.last = Last::default());
    }

    /// The same after something changed on the disk. A run may have known that already.
    pub fn look_at_change(&self, files: &Signs, records: &Signs) {
        self.look_after(|now| {
            let about = &now.last.about;
            if about.files != *files || about.records != *records {
                now.last = Last::default();
            }
        });
    }

    /// The records as a run left them, once after each. The board looked at that already.
    pub fn take_records(&self) -> Option<Signs> {
        lock(&self.now).records.take()
    }

    pub fn is_running(&self) -> bool {
        lock(&self.now).run.is_some()
    }

    /// The same without what runs by itself.
    pub fn is_running_for_someone(&self) -> bool {
        let now = lock(&self.now);
        now.is_elsewhere || now.run.as_ref().is_some_and(|run| !run.is_light)
    }

    /// Whether a run or a try that the user started here would stop with the core. What runs in the
    /// terminal of the board is for `Terminal::is_busy`, and what runs in another one goes on.
    pub fn ends_with_the_core(&self) -> bool {
        let runs = lock(&self.now)
            .run
            .as_ref()
            .is_some_and(|run| !run.is_light);
        runs || self.tries.is_running()
    }

    /// Whether light SQL may start here without a click.
    pub fn runs_light(&self) -> bool {
        let is_on = lock(&self.now).light.is_on && !self.is_quiet.load(Ordering::SeqCst);
        is_on && may_start_by_itself().is_ok()
    }

    /// Remembers which cards show their settings. Only the page that opened them has to know.
    pub fn open_cards(&self, open: BTreeSet<String>) -> Result<(), No> {
        let _alone = lock(&self.switching);
        ask::home()
            .and_then(|home| opened::write(&home, &self.folder, &open))
            .map_err(|message| conflict("trouble", plain(&message)))?;
        lock(&self.now).open_cards = open;
        Ok(())
    }

    /// The names of the cards that show their settings.
    pub fn cards_open(&self) -> BTreeSet<String> {
        lock(&self.now).open_cards.clone()
    }

    pub fn looks(&self) -> u64 {
        lock(&self.now).looks
    }

    /// Something changed that is not kept in here.
    pub fn say_news(&self) {
        self.change(true, |_| {});
    }

    /// Adds a step to the project, and its card where the wires lead. `make` writes the
    /// project file.
    pub fn add_step(
        &self,
        name: &str,
        make: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<(), No> {
        let _alone = lock(&self.editing);
        let _placing = lock(&self.placing);
        make(&self.folder).map_err(|message| conflict("trouble", plain(&message)))?;
        // Where a card with this name stood before says nothing about the new one.
        let place = BTreeMap::from([(name.to_owned(), None)]);
        for done in [
            places::write(&self.folder, &place),
            self.forget_colours(name),
        ] {
            if let Err(message) = done {
                warn(&plain(&message));
            }
        }
        Ok(())
    }

    /// A step or a chart that is new does not get the colours of an earlier one, and one that goes
    /// takes them along.
    fn forget_colours(&self, card: &str) -> Result<(), String> {
        wires::forget(&self.folder, |wire| wire.is_at(card))
    }

    /// The colours of wires that do not lead to this chart any more.
    fn forget_gone(&self, chart: &str) {
        let seen = self.seen();
        let Some(project) = seen.as_ref().and_then(|seen| seen.project.as_ref()) else {
            return;
        };
        let all = all_wires::all(project);
        let gone = |wire: &Wire| wire.to == chart && !all.contains(wire);
        if let Err(message) = wires::forget(&self.folder, gone) {
            warn(&plain(&message));
        }
    }

    /// Does something with the files while nobody else changes them through the board.
    pub fn alone<T>(&self, change: impl FnOnce() -> T) -> T {
        let _alone = lock(&self.editing);
        let _placing = lock(&self.placing);
        change()
    }

    /// Finds out whether another program runs steps of the project.
    pub fn look_elsewhere(&self) {
        // Our own runs hold the same lock.
        if self.is_running() {
            return;
        }
        let is_elsewhere = Store::new(&self.folder).is_running();
        if !self.is_running() && lock(&self.now).is_elsewhere != is_elsewhere {
            self.change(true, |now| now.is_elsewhere = is_elsewhere);
        }
    }

    /// Says that a look ended in a mistake of ours, so that nobody waits for it.
    pub fn say_broken(&self) {
        let before = self.seen();
        if before.as_ref().is_some_and(|seen| seen.is_broken()) {
            return;
        }
        let is_trusted = before.is_some_and(|seen| seen.is_trusted);
        let seen = Arc::new(Seen::broken(&self.folder, is_trusted));
        self.change(true, |now| {
            now.looks += 1;
            now.see(seen);
        });
    }

    fn look_after(&self, change: impl FnOnce(&mut Now)) {
        let _alone = lock(&self.looking);
        let older: BTreeSet<String> = lock(&self.now).fresh.keys().cloned().collect();
        let seen = Arc::new(Seen::new(&self.folder, &self.engine, &self.is_over));
        let known = |glances: &Glances| parts::known_glances(&seen, glances);
        let glances = known(&lock(&self.glances));
        let placing = lock(&self.placing);
        let places = self.places(&seen);
        let colours = self.colours(&seen);
        let views = self.views(&seen);
        let charts = self.charts(&seen);
        let stories = stories::beginnings(&self.folder);
        self.change(true, |now| {
            now.places = places;
            now.colours = colours;
            now.views = views;
            now.charts = charts;
            now.stories = stories;
            if let Some(name) = seen.shape["name"].as_str() {
                now.name = Some(name.to_owned());
            }
            now.see(Arc::clone(&seen));
            now.take(glances, &older);
            change(now);
        });
        drop(placing);
        self.read_proposals();
        // This starts DuckDB for each table, so nobody waits for it.
        let is_new = parts::glance_at_all(&seen, &self.engine, &self.glances, &self.is_over);
        if is_new {
            let glances = known(&lock(&self.glances));
            self.change(true, |now| {
                for (step, glance) in glances {
                    now.glances.entry(step).or_insert(glance);
                }
            });
        }
    }

    /// Whether the user said yes to what the project wants, as far as it was seen.
    pub fn is_trusted(&self) -> bool {
        self.seen().is_some_and(|seen| seen.is_trusted)
    }

    /// Whether a chart draws a step now that has no result of its own, or no longer does.
    pub fn has_other_charts(&self) -> bool {
        let seen = self.seen();
        let project = seen.as_ref().and_then(|seen| seen.project.as_ref());
        project.is_some_and(Project::is_older_than_charts)
    }

    /// Only where the cards are and what is in the views and stories, which needs no look at anything else.
    pub fn read_places(&self) {
        if let Some(seen) = self.seen() {
            let _alone = lock(&self.placing);
            let places = self.places(&seen);
            let colours = self.colours(&seen);
            let views = self.views(&seen);
            let charts = self.charts(&seen);
            let stories = stories::beginnings(&self.folder);
            self.change(true, |now| {
                now.places = places;
                now.colours = colours;
                now.views = views;
                now.charts = charts;
                now.stories = stories;
            });
        }
    }

    /// What agents propose, next to the project as it was seen last.
    pub fn read_proposals(&self) {
        let mut known = lock(&self.reading);
        let Some(seen) = self.seen() else {
            return;
        };
        let proposals = proposals::waiting(&seen, &self.folder, &mut known);
        if lock(&self.now).proposals != proposals {
            self.change(true, |now| now.proposals = proposals);
        }
    }

    /// While the project has mistakes, nobody knows which results there are.
    fn views(&self, seen: &Seen) -> Vec<View> {
        let project = seen.project.as_ref();
        views::all(&self.folder, project.map(|project| &project.outputs))
    }

    fn charts(&self, seen: &Seen) -> Vec<View> {
        let project = seen.project.as_ref();
        charts::all(&self.folder, project.map(|project| &project.outputs))
    }

    /// Where the steps and the charts are.
    fn places(&self, seen: &Seen) -> Places {
        let charts = self.chart_cards();
        let charts = charts.iter().map(|card| &card[..]);
        places::read(&self.folder, seen.cards().chain(charts))
    }

    /// Which wires have a colour.
    fn colours(&self, seen: &Seen) -> Colours {
        let wires = seen.project.as_ref().map(all_wires::all);
        wires::read(&self.folder, wires.unwrap_or_default())
    }

    fn chart_cards(&self) -> Vec<String> {
        let charts = charts::placed(&self.folder).into_iter();
        charts.map(|chart| charts::card_of(&chart)).collect()
    }

    /// Changes one view and gives its name.
    pub fn change_view(&self, change: &views::Change) -> Result<String, No> {
        self.change_page(|results| views::change(&self.folder, change, results))
    }

    /// Changes one chart of the canvas and gives its name, and how to take back a delete. Nothing
    /// runs for it.
    pub fn change_chart(&self, new: &NewChart) -> Result<(String, Option<u64>), No> {
        let NewChart { change, place } = new;
        let mut undo = None;
        let chart = self.change_page(|results| {
            let going = match change {
                charts::Change::Delete { chart, version } => {
                    let file = Kept::going(&self.folder, &charts::file_of(chart));
                    // Only the one that somebody saw.
                    let file = file.ok().flatten().filter(|file| file.is_version(version));
                    file.zip(self.going(&charts::card_of(chart)))
                }
                _ => None,
            };
            let chart = charts::change(&self.folder, change, results)?;
            let place = match change {
                // Without one of its own, it must not get the one of an earlier chart.
                charts::Change::Add { .. } => place.clone(),
                charts::Change::Delete { .. } => None,
                charts::Change::Set { .. } => {
                    self.forget_gone(&charts::card_of(&chart));
                    return Ok(chart);
                }
            };
            let card = charts::card_of(&chart);
            let colours = self.forget_colours(&card);
            let place = BTreeMap::from([(card, place)]);
            // The chart itself is there, and stands where its wire leads.
            for done in [places::write(&self.folder, &place), colours] {
                if let Err(message) = done {
                    warn(&plain(&message));
                }
            }
            if matches!(change, charts::Change::Delete { .. }) {
                let going = going.map(|(file, others)| others.into_iter().chain([file]).collect());
                undo = self.can_undo(going);
            }
            Ok(chart)
        })?;
        Ok((chart, undo))
    }

    /// The files with the place of a card that is about to go, and with the colours of its wires.
    /// Nothing at all if nobody can read one, because then it could not come back.
    fn going(&self, card: &str) -> Option<Vec<Kept>> {
        let place = match places::name_of(card) {
            Some(name) => Kept::going(&self.folder, &name).ok()?,
            None => None,
        };
        let colours = wires::going(&self.folder, |wire| wire.is_at(card))?;
        Some(place.into_iter().chain(colours).collect())
    }

    /// Remembers what a delete took away instead of the one before, and gives its number.
    fn can_undo(&self, files: Option<Vec<Kept>>) -> Option<u64> {
        let mut deleted = lock(&self.deleted);
        // One that could not go needs nothing.
        let files = files.unwrap_or_default().into_iter();
        deleted.files = files
            .filter(|file| !file.has_stayed(&self.folder))
            .collect();
        deleted.number += 1;
        (!deleted.files.is_empty()).then_some(deleted.number)
    }

    /// Brings back what the last delete took away. If anything of it is different by now, it says
    /// so, and nothing changes.
    pub fn undo(&self, number: u64) -> Result<(), No> {
        let done = {
            let _alone = lock(&self.editing);
            // So that nobody sees a step without its place.
            let _placing = lock(&self.placing);
            let mut deleted = lock(&self.deleted);
            if deleted.number != number || deleted.files.is_empty() {
                let message = "Only the last thing that was deleted can come back, and only once.";
                return Err(conflict("over", message));
            }
            let is_chart = deleted.files.iter().any(|file| file.is_in(charts::FOLDER));
            let room = match is_chart {
                true => charts::has_room(&self.folder).map_err(undo::No::Trouble),
                false => Ok(()),
            };
            let done = room.and_then(|()| undo::bring_back(&self.folder, &deleted.files));
            if done.is_ok() {
                deleted.files.clear();
            }
            done
        };
        // The follower sees what the project file says.
        self.read_places();
        done.map_err(|no| {
            // The page offers it again, unless it is over.
            let (error, why) = match no {
                undo::No::Changed(why) => ("over", why),
                undo::No::Trouble(why) => ("trouble", why),
            };
            conflict(error, plain(&format!("Nothing was brought back: {why}")))
        })
    }

    fn change_page(
        &self,
        change: impl FnOnce(Option<&views::Results>) -> Result<String, String>,
    ) -> Result<String, No> {
        let seen = self.seen();
        let project = seen.as_ref().and_then(|seen| seen.project.as_ref());
        let changed = {
            let _alone = lock(&self.placing);
            change(project.map(|project| &project.outputs))
        };
        // Also after a refusal, because the page then has an old one.
        self.read_places();
        changed.map_err(|message| conflict("trouble", plain(&message)))
    }

    /// Writes where cards are. Nothing for a card means that it follows the wires again. Gives
    /// what `placed` is in every state that has it.
    pub fn place(&self, changes: &BTreeMap<String, Option<Place>>) -> Result<u64, No> {
        let seen = self.seen().filter(|seen| seen.project.is_some());
        let seen = seen.ok_or_else(|| conflict("mistakes", "the project has mistakes"))?;
        let charts = self.chart_cards();
        let is_there =
            |name: &String| seen.cards().any(|card| card == name) || charts.contains(name);
        // A chart whose file has a wrong name is shown, but has no place of its own. The others
        // are tidied up all the same.
        let shown = charts::all(&self.folder, None);
        let shown: Vec<String> = shown.iter().map(|one| charts::card_of(&one.name)).collect();
        let (changes, others): (BTreeMap<_, _>, BTreeMap<_, _>) = changes
            .clone()
            .into_iter()
            .partition(|(name, _)| is_there(name));
        if let Some(name) = others.keys().find(|name| !shown.contains(name)) {
            return Err(parts::no_step(name));
        }
        let _alone = lock(&self.placing);
        let written = places::write(&self.folder, &changes);
        // Also if only some of them could be written.
        let places = self.places(&seen);
        let mut placed = 0;
        self.change(true, |now| {
            now.places = places;
            now.placed += 1;
            placed = now.placed;
        });
        written.map_err(|message| conflict("trouble", plain(&message)))?;
        Ok(placed)
    }

    /// Gives a wire a colour, or lets it look as usual again. Gives what `placed` is in every state
    /// that has it.
    pub fn colour_wire(&self, wire: &Wire, colour: Option<Colour>) -> Result<u64, No> {
        let _alone = lock(&self.placing);
        // What was seen last can be from before a change. A colour for a wire that just went would
        // be in the way when it comes back.
        let project = project::load_without_data(&self.folder);
        let project = project.map_err(|_| conflict("mistakes", "the project has mistakes"))?;
        let all = all_wires::all(&project);
        if !all.contains(wire) {
            return Err(conflict("no_wire", "This wire is not there any more."));
        }
        let written = wires::colour(&self.folder, wire, colour);
        let colours = wires::read(&self.folder, all);
        let mut placed = 0;
        self.change(true, |now| {
            now.colours = colours;
            now.placed += 1;
            placed = now.placed;
        });
        written.map_err(|message| conflict("trouble", plain(&message)))?;
        Ok(placed)
    }

    /// Writes new code for a step. If the file changed in the meantime, it gives what is in it
    /// now, and nothing is written. The follower sees the change like one of any other editor.
    pub fn write_code(&self, step: &str, new: &NewCode) -> Result<Value, No> {
        let _alone = lock(&self.editing);
        let NewCode {
            text,
            before,
            other,
        } = new;
        answer_of(edit::write_code(
            &self.folder,
            step,
            text,
            before,
            other.as_deref(),
        ))
    }

    /// The same for the story of a step.
    pub fn write_story(&self, step: &str, new: &NewCode) -> Result<Value, No> {
        let NewCode {
            text,
            before,
            other,
        } = new;
        let written = {
            let _alone = lock(&self.placing);
            stories::write(&self.folder, step, text, before, other.as_deref())
        };
        self.read_places();
        answer_of(written)
    }

    /// Changes the project file, and where the card is. The follower sees that like a change in
    /// any other editor. Gives how to take back what deletes something.
    pub fn change_project(&self, new: &NewShape) -> Result<Option<u64>, No> {
        let NewShape { change, place } = new;
        let trouble = |message: String| conflict("trouble", plain(&message));
        let _alone = lock(&self.editing);
        // So that nobody sees the one without the other.
        let _placing = lock(&self.placing);
        if let Change::Rename { step, name } = change {
            stories::may_rename(&self.folder, step, name).map_err(trouble)?;
        }
        let going = match change {
            Change::Delete { step } => self.going(step),
            Change::Disconnect { step, input, from } => wires::going(&self.folder, |wire| {
                wires::is_this(wire, step, input.as_deref(), from)
            }),
            _ => Some(Vec::new()),
        };
        let changed = edit::change(&self.folder, change).map_err(trouble)?;
        let seen = self.seen();
        let cards = |name: &str| {
            let cards = seen.iter().flat_map(|seen| seen.cards());
            let others = cards.filter(|card| *card != name).map(str::to_owned);
            others.chain(self.chart_cards()).collect::<Vec<_>>()
        };
        let placed = match change {
            Change::AddStep { name, .. } | Change::AddData { name, .. } => {
                let place = BTreeMap::from([(name.clone(), place.clone())]);
                places::write(&self.folder, &place)
            }
            Change::Rename { step, name } if step != name => {
                for rename in [views::rename, charts::rename, stories::rename] {
                    if let Err(message) = rename(&self.folder, step, name) {
                        warn(&plain(&message));
                    }
                }
                // A chart that is gone can still come back.
                for file in &mut lock(&self.deleted).files {
                    file.follow_to(|file, text| wires::renamed(file, text, step, name));
                    match file {
                        file if file.is_in(charts::FOLDER) => {
                            file.follow(|text| charts::renamed(text, step, name));
                        }
                        file if file.is_in(places::FOLDER) => {
                            file.follow(|text| places::renamed(text, step, name));
                        }
                        _ => {}
                    }
                }
                let cards = cards(step);
                places::rename(
                    &self.folder,
                    step,
                    Some(name),
                    cards.iter().map(|card| &card[..]),
                )
            }
            Change::Delete { step } => {
                let cards = cards(step);
                places::rename(&self.folder, step, None, cards.iter().map(|card| &card[..]))
            }
            _ => Ok(()),
        };
        // The change itself is done, and the card then stands where the wires lead.
        for done in [placed, wires::follow_change(&self.folder, change)] {
            if let Err(message) = done {
                warn(&plain(&message));
            }
        }
        if !matches!(change, Change::Delete { .. } | Change::Disconnect { .. }) {
            return Ok(None);
        }
        let file = Kept::changed("cakrawala.toml", &changed.before, &changed.after);
        Ok(self.can_undo(going.map(|going| going.into_iter().chain([file]).collect())))
    }

    /// Says yes for the user, if this is the question that is open now.
    pub fn allow(&self, id: &str) -> Result<(), No> {
        let trouble = |message: String| conflict("trouble", plain(&message));
        let mut project = project::load(&self.folder).map_err(|_| {
            self.look();
            conflict("mistakes", "the project has mistakes")
        })?;
        use_logins(&mut project);
        let answer = match ask::asks(&project).map_err(trouble)? {
            Asks::Nothing | Asks::Approved => Ok(()),
            // The very same question is saved, so nothing can get in between.
            Asks::This(question) if question.id() == id => {
                ask::allow(&question).map(|_| ()).map_err(trouble)
            }
            Asks::This(_) => Err(conflict(
                "question_changed",
                "The project changed and now asks for something else. Please read it again.",
            )),
        };
        self.look();
        answer
    }

    /// Ends the run, if there is one.
    pub fn stop(&self) -> bool {
        let now = lock(&self.now);
        let run = now.run.as_ref();
        run.is_some_and(|run| {
            run.stop.store(true, Ordering::SeqCst);
            true
        })
    }

    /// Whoever saves or copies a table holds this until the engine is through with it.
    pub fn gives(&self) -> Result<impl Drop + use<'_>, No> {
        self.giving.fetch_add(1, Ordering::SeqCst);
        let gives = Gives(&self.giving);
        // `leave` first says that it is over, and then looks how many there are.
        match self.is_over.load(Ordering::SeqCst) {
            true => Err(conflict("trouble", "Cakrawala is closing")),
            false => Ok(gives),
        }
    }

    /// Ends everything, and lets nothing start any more.
    pub fn leave(&self) {
        self.is_over.store(true, Ordering::SeqCst);
        self.stop();
        self.tries.stop();
        self.terminal.end();
        let until = Instant::now() + PATIENCE;
        // One that is sorted has files of its own on the disk, and deletes them at its end.
        let gives = || self.giving.load(Ordering::SeqCst) > 0;
        let works = || lock(&self.now).run.is_some() || self.tries.is_working() || gives();
        while works() && Instant::now() < until {
            thread::sleep(Duration::from_millis(20));
        }
        self.tries.forget_results();
    }

    /// Whether light SQL runs by itself from now on. Remembers that for this project.
    pub fn turn_light(&self, is_on: bool) -> Result<(), No> {
        let _alone = lock(&self.switching);
        let light = Switch::write(&self.folder, is_on);
        let light = light.map_err(|message| conflict("trouble", plain(&message)))?;
        self.change(true, |now| {
            now.light = light;
            now.light_trouble = None;
            now.tried = Tried::default();
        });
        Ok(())
    }

    /// Forgets the question about heavy steps with this id. Nobody wants an answer any more.
    pub fn dismiss(&self, id: &str) {
        let is_open = |now: &Now| now.last.asks["id"] == *id;
        if is_open(&lock(&self.now)) {
            self.change(true, |now| {
                if is_open(now) {
                    now.last.asks = Value::Null;
                }
            });
        }
    }

    /// What its tab shows: the name, and what is going on in a word.
    pub fn brief(&self) -> Value {
        let now = lock(&self.now);
        let shape = now.seen.as_ref().map(|seen| &seen.shape);
        let mistakes = shape.and_then(|shape| shape["mistakes"].as_array());
        let mistakes = mistakes.map_or(0, Vec::len);
        let has_failed = || {
            let shape = shape?;
            let mut steps = shape["steps"].as_array()?.iter();
            let is_bad =
                |standing: &Value| standing["is"] == "failed" || standing["is"] == "cannot_run";
            Some(steps.any(|step| {
                let name = step["name"].as_str().unwrap_or_default();
                let is_new = now.fresh.contains_key(name);
                let last = now.last.steps.get(name);
                !step["mistake"].is_null() || is_bad(last.unwrap_or(&step["standing"])) && !is_new
            }))
        };
        let is_running = now.run.as_ref().is_some_and(|run| !run.is_light) || now.is_elsewhere;
        let is = if is_running {
            Some("running")
        } else if !now.last.asks.is_null() {
            Some("asks")
        } else if mistakes > 0 {
            Some("mistakes")
        } else {
            has_failed().unwrap_or(false).then_some("failed")
        };
        json!({
            "name": now.name,
            "folder": plain(&self.folder.display().to_string()),
            "is": is,
            "mistakes": mistakes,
        })
    }

    /// Its tab is closed. What runs goes on.
    pub fn close(&self) {
        self.is_quiet.store(true, Ordering::SeqCst);
    }

    pub fn open_again(&self) {
        let mut now = lock(&self.now);
        now.last.is_untold = false;
        self.is_quiet.store(false, Ordering::SeqCst);
    }

    /// Ends this session if nothing runs, also no shell, and if there is nothing that the user has to know
    /// when the tab is open again. Then nothing can start any more.
    pub fn end_if_idle(&self) -> bool {
        let now = lock(&self.now);
        let is_idle = now.run.is_none()
            && now.waiting == 0
            && now.last.asks.is_null()
            && !now.last.is_untold
            && !self.tries.is_running()
            && self.giving.load(Ordering::SeqCst) == 0
            && self.terminal.end_if_idle();
        if is_idle {
            self.is_over.store(true, Ordering::SeqCst);
        }
        is_idle
    }

    /// Compares the scratchpad with the last look, if it was not yet.
    pub fn follow_tries(self: &Arc<Self>) {
        tries::follow(self);
    }

    /// Runs light SQL that is out of date. `files` are those of the last look.
    pub fn run_light(self: &Arc<Self>, files: &Signs) {
        let mut now = lock(&self.now);
        let Some(seen) = now.seen.clone() else {
            return;
        };
        // A run would close a question that is open.
        let may_run = !self.is_quiet.load(Ordering::SeqCst)
            && now.light.is_on
            && seen.is_trusted
            && now.run.is_none()
            && !now.is_elsewhere
            && now.waiting == 0
            && now.last.asks.is_null();
        if !may_run {
            return;
        }
        let is_same = now.tried.files == *files;
        let has_waited = now.tried.again.is_some_and(|again| again <= Instant::now());
        if seen.light.is_empty() {
            let waited = now.tried.again.take().is_some();
            drop(now);
            if waited {
                self.change(true, |now| now.light_trouble = None);
            }
            return;
        }
        let is_tried = now.tried.again.is_some() || seen.light.is_subset(&now.tried.steps);
        if is_same && is_tried && !has_waited {
            return;
        }
        now.tried = Tried {
            files: files.clone(),
            steps: seen.light.clone(),
            again: None,
        };
        drop(now);
        match may_start_by_itself() {
            // If someone was faster, their run does it.
            Ok(()) => drop(self.start(Cause::Light)),
            Err(trouble) => self.wait_with_light(trouble, |_| {}),
        }
    }

    /// Says why light SQL does not start, and lets it try again later.
    fn wait_with_light(&self, trouble: Trouble, change: impl FnOnce(&mut Now)) {
        self.change(true, |now| {
            change(now);
            now.light_trouble = Some(trouble);
            now.tried.again = Some(Instant::now() + LATER);
        });
    }

    /// Starts a run for someone. There is only one at a time, but what runs by itself is soon
    /// over and in nobody's way.
    pub fn run(self: &Arc<Self>, order: Order) -> Result<oneshot::Receiver<Began>, No> {
        lock(&self.now).waiting += 1;
        let is_light = || lock(&self.now).run.as_ref().is_some_and(|run| run.is_light);
        while is_light() {
            thread::sleep(Duration::from_millis(20));
        }
        let began = self.start(Cause::Click(order));
        lock(&self.now).waiting -= 1;
        began
    }

    fn start(self: &Arc<Self>, cause: Cause) -> Result<oneshot::Receiver<Began>, No> {
        let stop = Arc::new(AtomicBool::new(false));
        let is_light = matches!(cause, Cause::Light);
        // Not while `now` is held, because a try asks for both.
        if !is_light && self.tries.is_running_python() {
            let message = "A try in the scratchpad runs. Wait for its end, or stop it first.";
            return Err(conflict("busy", message));
        }
        {
            let mut now = lock(&self.now);
            // Looked at while `now` is held, so `leave` sees each run that got this far.
            if self.is_over.load(Ordering::SeqCst) {
                return Err(conflict("over", "the board is about to end"));
            }
            if is_light && self.is_quiet.load(Ordering::SeqCst) {
                return Err(conflict("closed", "its tab is closed"));
            }
            if now.run.is_some() {
                return Err(conflict("busy", "A run is already in progress."));
            }
            if !is_light {
                now.tried = Tried::default();
                now.light_trouble = None;
            }
            now.run = Some(Going {
                step: match &cause {
                    Cause::Click(order) => order.step.clone(),
                    Cause::Light => None,
                },
                is_light,
                began: Instant::now(),
                stop: Arc::clone(&stop),
                steps: Vec::new(),
            });
        }
        self.change(true, |_| {});
        let (teller, began) = oneshot::channel();
        let session = Arc::clone(self);
        thread::spawn(move || {
            let mut teller = Teller(Some(teller));
            // Before it reads any of them. What changes later is new to it.
            let files = follow::files(&session);
            let run = AssertUnwindSafe(|| session.go(&cause, &stop, &mut teller));
            let ended = catch_unwind(run).unwrap_or_else(|_| {
                let message =
                    "Something went wrong in Cakrawala. This is a bug on our side.".to_owned();
                Err(Began::Not(No(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "mistake",
                    message,
                )))
            });
            let ended = match ended {
                // Nothing ran, so there is nothing new to look at.
                Err(Began::Not(No(_, error, why))) if is_light && error != "mistake" => {
                    let trouble = format!("Paused: {why}").into();
                    return session.wait_with_light(trouble, |now| now.run = None);
                }
                ended => ended,
            };
            let (mut last, not) = match ended {
                Ok(last) => (last, None),
                Err(Began::Asks(asks)) => {
                    let last = Last {
                        asks: asks.clone(),
                        ..Last::default()
                    };
                    (last, Some(Began::Asks(asks)))
                }
                Err(other) => (Last::default(), Some(other)),
            };
            // While `now` is held, so that it is either told or said when the tab is back.
            let reason = match (&not, &cause) {
                (Some(Began::Not(No(_, _, why))), Cause::Click(order)) => {
                    Some(Last::not_started(order.step.as_deref(), why))
                }
                _ => None,
            };
            // Then the look below knows more about these steps.
            if is_light && follow::files(&session) != files {
                last.steps.clear();
            }
            let records = follow::records(&session);
            last.about = About {
                files,
                records: records.clone(),
            };
            if session.is_over.load(Ordering::SeqCst) {
                session.change(true, |now| now.run = None);
            } else {
                let end = AssertUnwindSafe(|| {
                    session.look_after(|now| {
                        now.run = None;
                        now.records = Some(records);
                        if is_light {
                            now.add_light(last);
                        } else {
                            now.last = last;
                        }
                        if let Some(reason) = reason
                            && session.is_quiet.load(Ordering::SeqCst)
                        {
                            now.last = Last {
                                about: std::mem::take(&mut now.last.about),
                                ..reason
                            };
                        }
                    });
                });
                if catch_unwind(end).is_err() {
                    session.change(true, |now| now.run = None);
                }
            }
            // After the look, so the page finds a new question or mistake in the state.
            if let Some(not) = not {
                teller.tell(not);
            }
        });
        Ok(began)
    }

    /// The same steps as `cakrawala run`. What differs is who is told and who is asked.
    fn go(&self, cause: &Cause, stop: &AtomicBool, teller: &mut Teller) -> Result<Last, Began> {
        let by_itself = Order::default();
        let (order, is_light) = match cause {
            Cause::Click(order) => (order, false),
            Cause::Light => (&by_itself, true),
        };
        let not = |error: &'static str| {
            move |message: String| Began::Not(conflict(error, plain(&message)))
        };
        let trouble = not("trouble");
        let store_problem =
            |error: std::io::Error| trouble(format!("could not use the saved results: {error}"));
        let load = || {
            let loaded = project::load(&self.folder);
            loaded.map_err(|_| not("mistakes")("the project has mistakes".to_owned()))
        };
        let is_allowed = |project: &Project| match ask::asks(project).map_err(trouble)? {
            Asks::This(_) => {
                let message = "Allow this project first.".to_owned();
                Err(not("asks_first")(message))
            }
            Asks::Nothing | Asks::Approved => Ok(()),
        };
        // Before anything is written into the project. This is looked at again below, with
        // the project that runs.
        if !self.is_trusted() {
            let mut project = load()?;
            use_logins(&mut project);
            is_allowed(&project)?;
        }
        let store = Store::new(&self.folder);
        // Until the end. Nothing may be deleted while it is needed.
        let in_use = store.in_use().map_err(store_problem)?.ok_or_else(|| {
            let advice = if is_light {
                ""
            } else {
                " Try again in a moment."
            };
            trouble(format!(
                "Another Cakrawala command is changing this project.{advice}"
            ))
        })?;
        // The same step twice at the same time would only cost more.
        if store.is_running() {
            return Err(not("busy")(
                "A run is already in progress in a terminal.".to_owned(),
            ));
        }
        let runs = store.runs().map_err(store_problem)?;
        let settings = ask::settings().map_err(trouble)?;
        let mut project = load()?;
        let targets: Vec<String> = order.step.iter().cloned().collect();
        for target in &targets {
            let mut nodes = project.nodes.iter();
            if !nodes.any(|node| node.name == *target && !matches!(node.kind, Kind::Data(_))) {
                return Err(Began::Not(parts::no_step(target)));
            }
            project.keep(target);
        }
        use_logins(&mut project);
        let missing = project.missing_logins(&targets);
        if !missing.is_empty() {
            let missing = missing.into_iter().map(|(name, brand, steps, missing)| {
                let text = connect::missing(&self.folder, &steps, name, brand, missing);
                console::strip_ansi_codes(&text).into_owned()
            });
            let missing: Vec<String> = missing.collect();
            return Err(not("needs_login")(missing.join("\n\n")));
        }
        is_allowed(&project)?;
        let approved = ask::approval(&project, false).map_err(trouble)?;

        let home = ask::home().map_err(trouble)?;
        let guard = Guard::new(own_program().map_err(trouble)?).with_caches(&home);
        let mut ledger = Ledger::open(&store).map_err(store_problem)?;
        if let Some(computer) = ask::computer() {
            ledger = ledger.on(computer);
        }
        let data = progress::look(&project, &store, &self.engine, &approved, stop, None);
        let found = preflight::before_a_run(
            &project,
            &approved,
            &data,
            &store,
            &ledger,
            &self.engine,
            stop,
        );
        let found = found.map_err(store_problem)?;
        let guessed = found.with_guesses();
        let mut plan = Plan::new(&project, &data, &targets);
        plan.knows(&guessed);
        let standings = status::all(&project, &data, &store, &ledger).ok();
        let mut held = BTreeSet::new();
        if is_light {
            // Of the project as it is now, and not as it was seen.
            let standings = standings.as_deref().unwrap_or_default();
            let light = light::steps(&project, &guessed, standings);
            held = plan.steps().filter(|step| !light.contains(step)).collect();
            for step in &held {
                plan.hold(step, NotRun::NobodyHere(Grade::Light));
            }
        }
        // By itself, nothing starts that turns out to be heavier.
        let ask_from = match is_light {
            true => Some(Grade::Medium),
            false => settings.ask_from,
        };
        if let Some(from) = ask_from {
            let before = Before {
                project: &project,
                found: &found,
                guessed: &guessed,
                standings: standings.as_deref(),
            };
            let mut open = Value::Null;
            let ask = |steps: &[Heavy], rest: Option<&str>| {
                if stop.load(Ordering::Relaxed) {
                    return Some(Reply::Stopped);
                }
                if is_light {
                    return Some(Reply::Nobody);
                }
                let asks = state::asks(order.step.as_deref(), steps, rest);
                match &order.heavy {
                    Some(said) if asks["id"] == said.id[..] => {
                        Some(if said.allow { Reply::Yes } else { Reply::No })
                    }
                    _ => {
                        open = asks;
                        None
                    }
                }
            };
            if heavy::decide(&before, &mut plan, from, ask).is_none() {
                return Err(Began::Asks(open));
            }
        }

        let context = Context {
            project: &Checked::of_project(&project).map_err(trouble)?,
            data: &data,
            store: &store,
            engine: &self.engine,
            stop,
            limits: settings.limits(computer::limits(&self.folder)),
            guard: &guard,
        };
        // The others only wait for a click, as before.
        let steps = plan.steps().filter(|step| !held.contains(step));
        let steps = steps.map(|step| {
            let waits = plan.waits_for(step).into_iter().map(str::to_owned);
            (step.to_owned(), Live::Waiting(waits.collect()))
        });
        let steps: Vec<_> = steps.collect();
        self.change(true, |now| {
            if let Some(run) = &mut now.run {
                run.steps = steps;
            }
            if !is_light {
                now.last = Last::default();
            }
        });
        teller.tell(Began::Started);
        let clock = Instant::now();
        let report = thread::scope(|scope| {
            let (ended, names) = mpsc::channel();
            scope.spawn(|| self.show_results(&project, &data, &store, names));
            // `ended` is dropped with this, and then the other thread ends too.
            flow::run(&context, &plan, &mut ledger, move |event| {
                if let Event::Ended(name, end, _) = &event
                    && end.is_good()
                {
                    let _ = ended.send((*name).to_owned());
                }
                self.hear(&event);
            })
        });

        let steps: Vec<&str> = plan.steps().collect();
        let is_good = |step: &&str| report.ends.get(*step).is_some_and(End::is_good);
        let bad = report
            .ends
            .iter()
            .filter(|(_, end)| !is_light || matches!(end, End::Failed(..) | End::Over(..)))
            .filter_map(|(step, end)| Some((step.clone(), state::ended_badly(step, end)?)));
        // Nothing runs from here on, or making room would not wait for whoever looks.
        drop(runs);
        // The work is done, so a file that cannot be deleted now is no failure.
        let _ = store.sweep(in_use);
        let used = history::in_use(&project, &data, &store, &ledger);
        let freed = used.and_then(|used| history::make_room(&store, &used));
        Ok(Last {
            summary: json!({
                "step": order.step,
                "words": progress::summary(&report.ends, &steps, clock.elapsed()),
                "is_good": steps.iter().all(is_good),
                "was_stopped": stop.load(Ordering::Relaxed),
                "notice": notice(&report).or(freed),
            }),
            steps: bad.collect(),
            good: steps
                .iter()
                .filter(|step| is_good(step))
                .map(|step| (*step).to_owned())
                .collect(),
            ..Last::default()
        })
    }

    fn hear(&self, event: &Event<'_>) {
        let (name, is_state) = match event {
            Event::Started(name) | Event::Ended(name, ..) => (*name, true),
            Event::Moved(name, _) => (*name, false),
            Event::Tick => return,
        };
        self.change(is_state, |now| {
            let steps = now.run.iter_mut().flat_map(|run| &mut run.steps);
            for (step, live) in steps {
                match step == name {
                    true => live.hear(event),
                    false => live.hear_of_another(event),
                }
            }
        });
    }

    /// Finds the results of steps that ended, while others still run.
    fn show_results(&self, project: &Project, data: &Data, store: &Store, ended: Receiver<String>) {
        while let Ok(first) = ended.recv() {
            let steps: Vec<String> = [first].into_iter().chain(ended.try_iter()).collect();
            let Ok(recipes) = recipe::recipes(project, data, store) else {
                continue;
            };
            for step in steps {
                let Ok(Some(saved)) = shown::saved(project, store, &recipes, &step) else {
                    continue;
                };
                let results = saved.results;
                let glance = parts::glance(&results, &self.engine, &self.glances, &self.is_over);
                self.change(true, |now| {
                    now.fresh.insert(step.clone(), results);
                    now.glances.insert(step, glance);
                });
            }
        }
    }
}

/// Whoever wants to be asked about light steps is asked. Nobody can answer here.
fn may_start_by_itself() -> Result<(), Trouble> {
    let settings = ask::settings().map_err(|why| format!("Paused: {why}"))?;
    if settings.ask_from != Some(Grade::Light) {
        return Ok(());
    }
    let place = ask::home().map(|home| home.join("settings.toml").display().to_string());
    Err(Trouble {
        text: "Paused: your settings ask before every step.".to_owned(),
        hint: place
            .ok()
            .map(|place| format!("To change this, edit `ask_from` in {place}")),
    })
}

impl Going {
    fn shown(&self) -> Value {
        json!({
            "step": self.step,
            "seconds": self.began.elapsed().as_secs_f64(),
            "is_light": self.is_light,
            "is_stopping": self.stop.load(Ordering::Relaxed),
            // Before that, it looks at the data and weighs.
            "has_started": !self.steps.is_empty(),
        })
    }
}

/// What the page gets for a text that it wrote.
fn answer_of(written: Result<String, NotWritten>) -> Result<Value, No> {
    match written {
        Ok(version) => Ok(json!({ "version": version, "now": null })),
        Err(NotWritten::Changed(now)) => {
            let now = json!({ "text": now.text, "version": now.version });
            Ok(json!({ "version": null, "now": now }))
        }
        Err(NotWritten::Trouble(message)) => Err(conflict("trouble", plain(&message))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A look takes seconds, and a step can end in the middle of it.
    #[test]
    fn a_step_that_ended_during_a_look_keeps_its_result() {
        let mut now = Now::default();
        for step in ["before", "during"] {
            now.fresh.insert(step.to_owned(), Results::new());
            now.glances.insert(step.to_owned(), json!({ "rows": 1 }));
        }
        let older = BTreeSet::from(["before".to_owned()]);
        let found = HashMap::from([("before".to_owned(), json!({ "rows": 2 }))]);
        now.take(found, &older);
        assert_eq!(now.fresh.keys().collect::<Vec<_>>(), ["during"]);
        assert_eq!(now.glances["before"], json!({ "rows": 2 }));
        assert_eq!(now.glances["during"], json!({ "rows": 1 }));
    }

    /// Not only the next time that somebody asks for files. Its result can be lost before.
    #[test]
    fn what_ran_well_by_itself_can_run_again_from_the_same_look_on() {
        let mut now = Now::default();
        now.tried.steps = BTreeSet::from(["a".to_owned()]);
        // Nothing in there would run.
        now.see(Arc::new(Seen::broken(Path::new("/p"), true)));
        assert!(now.tried.steps.is_empty() && now.seen.is_some());
    }

    /// The light run is the newer one, so what it did well is no longer a failure.
    #[test]
    fn light_sql_adds_to_what_the_run_of_the_user_said() {
        let failed = |step: &str| (step.to_owned(), json!({ "is": "failed" }));
        let mut now = Now {
            last: Last {
                summary: json!({ "words": "2 failed", "notice": null }),
                steps: BTreeMap::from([failed("repaired"), failed("other")]),
                ..Last::default()
            },
            ..Now::default()
        };
        now.add_light(Last {
            summary: json!({ "words": "1 failed", "notice": "The ledger is full" }),
            steps: BTreeMap::from([failed("new")]),
            good: vec!["repaired".to_owned()],
            ..Last::default()
        });
        assert_eq!(now.last.steps.keys().collect::<Vec<_>>(), ["new", "other"]);
        assert_eq!(now.last.summary["words"], "2 failed");
        let trouble = Trouble::from("The ledger is full".to_owned());
        assert_eq!(now.light_trouble, Some(trouble));
        // The next one could be written.
        now.add_light(Last::default());
        assert_eq!(now.light_trouble, None);
    }

    /// Otherwise a click would be refused just because someone saved a file.
    #[test]
    fn a_click_waits_for_light_sql_and_then_comes_first() {
        let folder = tempfile::tempdir().expect("folder");
        let session = Arc::new(
            Session::new(folder.path(), watch::Sender::new(()), false).expect("a session"),
        );
        let going = |is_light| Going {
            step: None,
            is_light,
            began: Instant::now(),
            stop: Arc::default(),
            steps: Vec::new(),
        };
        lock(&session.now).run = Some(going(false));
        assert!(
            session.run(Order::default()).is_err(),
            "one of the user goes on"
        );

        lock(&session.now).run = Some(going(true));
        let other = Arc::clone(&session);
        let click = thread::spawn(move || other.run(Order::default()).is_ok());
        while lock(&session.now).waiting == 0 {
            thread::yield_now();
        }
        thread::sleep(Duration::from_millis(100));
        assert!(!click.is_finished());
        lock(&session.now).run = None;
        assert!(click.join().expect("no panic"));
        assert_eq!(lock(&session.now).waiting, 0);
    }

    /// Its tab is closed, so nobody hears why. The words wait until it is open again.
    #[test]
    fn a_run_that_did_not_start_says_why_when_the_tab_is_open_again() {
        let folder = tempfile::tempdir().expect("folder");
        std::fs::write(folder.path().join("cakrawala.toml"), "[project").expect("write");
        let session = Arc::new(
            Session::new(folder.path(), watch::Sender::new(()), false).expect("a session"),
        );
        session.close();
        let began = session.run(Order::default()).expect("it tries");
        assert!(matches!(began.blocking_recv(), Ok(Began::Not(_))));
        assert!(!session.end_if_idle());
        session.open_again();
        let summary = lock(&session.now).last.summary.clone();
        assert_eq!(
            summary["words"],
            "It did not start: the project has mistakes"
        );
        assert_eq!(summary["is_good"], false);
        assert!(session.end_if_idle());
    }

    #[test]
    fn nothing_starts_by_itself_in_a_closed_tab() {
        let folder = tempfile::tempdir().expect("folder");
        let session = Arc::new(
            Session::new(folder.path(), watch::Sender::new(()), false).expect("a session"),
        );
        session.close();
        assert!(session.start(Cause::Light).is_err());
        // Someone waits for their turn.
        lock(&session.now).waiting = 1;
        assert!(!session.end_if_idle());
    }
}
