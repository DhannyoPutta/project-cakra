//! The projects that are open. Each is a tab of the page and has a session of its own. The
//! page names a project only by a number that it got from here.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use axum::http::StatusCode;
use cakrawala_engine::branch;
use serde_json::{Value, json};
use tokio::sync::watch;

use super::areas::Arrangement;
use super::calls::No;
use super::follow;
use super::known;
use super::look::{Choice, Look};
use super::session::{Session, conflict, lock};
use crate::ask;
use crate::proposal;
use crate::show::plain;

/// How long to wait before looking again whether a closed project still runs.
const PAUSE: Duration = Duration::from_millis(200);

pub struct Tabs {
    open: Mutex<Open>,
    /// Held while one opens, so that the same project never opens twice.
    opening: Mutex<()>,
    arrangement: Mutex<Arrangement>,
    look: Mutex<Look>,
    /// Whether the user wants terminals on the board. Only changed while `opening` is held.
    has_terminal: AtomicBool,
    /// Says that something changed in one of them, but not what.
    news: watch::Sender<()>,
    /// How many pages listen.
    pages: AtomicUsize,
    is_over: AtomicBool,
}

#[derive(Default)]
struct Open {
    tabs: Vec<Tab>,
    /// How many there ever were.
    count: u32,
    /// The one that somebody wanted to see last, and how often that happened. The page goes
    /// there.
    wanted: (u32, u32),
}

struct Tab {
    at: u32,
    session: Arc<Session>,
    /// Its folder without `..` and links, to compare it.
    real: PathBuf,
    /// A closed one stays until its run is over.
    is_shown: bool,
}

impl Tabs {
    pub fn new(has_terminal: bool) -> Self {
        let home = ask::home().ok();
        let arrangement = home.as_deref().map(Arrangement::read);
        let look = home.as_deref().map(Look::read);
        Self {
            open: Mutex::default(),
            opening: Mutex::default(),
            arrangement: Mutex::new(arrangement.unwrap_or_default()),
            look: Mutex::new(look.unwrap_or_default()),
            has_terminal: AtomicBool::new(has_terminal),
            news: watch::Sender::new(()),
            pages: AtomicUsize::new(0),
            is_over: AtomicBool::new(false),
        }
    }

    /// Opens a project, or goes to its tab if it is open. Gives its number.
    pub fn open(&self, folder: &Path) -> Result<u32, String> {
        let problem = |error: std::io::Error| format!("could not open the project: {error}");
        if branch::is_inside_one(folder).map_err(problem)? {
            // On the board, a click says yes to what a project wants. For a branch that needs
            // a terminal (D32).
            return Err(
                "this is a branch of an agent, and the board only shows your own project"
                    .to_owned(),
            );
        }
        let _alone = lock(&self.opening);
        let real = folder.canonicalize().map_err(problem)?;
        if let Some(at) = self.go_to(&real) {
            return Ok(at);
        }
        proposal::interrupted(folder);
        let session = Arc::new(Session::new(
            folder,
            self.news.clone(),
            self.has_terminal(),
        )?);
        let at = {
            let mut open = lock(&self.open);
            // Looked at while `open` is held, so `leave` sees each one that got this far.
            if self.is_over.load(Ordering::SeqCst) {
                return Err("the board is about to end".to_owned());
            }
            open.count += 1;
            let at = open.count;
            open.wanted = (at, open.wanted.1 + 1);
            open.tabs.push(Tab {
                at,
                session: Arc::clone(&session),
                real: real.clone(),
                is_shown: true,
            });
            at
        };
        // Without that, only the list behind the + lacks it.
        if let Ok(home) = ask::home() {
            let _ = known::remember(&home, &session.folder, &real);
        }
        thread::spawn(move || follow::follow(&session));
        self.news.send_replace(());
        Ok(at)
    }

    /// The number of a project that is here already. Shows it again if it was closed.
    fn go_to(&self, real: &Path) -> Option<u32> {
        let mut open = lock(&self.open);
        let tab = open.tabs.iter_mut().find(|tab| tab.real == real)?;
        tab.is_shown = true;
        tab.session.open_again();
        let at = tab.at;
        open.wanted = (at, open.wanted.1 + 1);
        drop(open);
        self.news.send_replace(());
        Some(at)
    }

    /// Closes a tab. What runs goes on, and nothing new starts by itself. Its session stays as
    /// long as there is something to do or to tell.
    pub fn close(self: &Arc<Self>, at: u32) -> Result<(), No> {
        let session = {
            let mut open = lock(&self.open);
            let tab = open.tabs.iter_mut().find(|tab| tab.at == at);
            let tab = tab.filter(|tab| tab.is_shown).ok_or_else(closed)?;
            tab.is_shown = false;
            tab.session.close();
            Arc::clone(&tab.session)
        };
        self.news.send_replace(());
        let tabs = Arc::clone(self);
        thread::spawn(move || {
            loop {
                {
                    let mut open = lock(&tabs.open);
                    let is_shown = |tab: &Tab| tab.at == at && tab.is_shown;
                    if open.tabs.iter().any(is_shown) {
                        return;
                    }
                    if session.end_if_idle() {
                        return open.tabs.retain(|tab| tab.at != at);
                    }
                }
                thread::sleep(PAUSE);
            }
        });
        Ok(())
    }

    /// The session of a tab that is there.
    pub fn session(&self, at: u32) -> Result<Arc<Session>, No> {
        let open = lock(&self.open);
        let tab = open.tabs.iter().find(|tab| tab.at == at && tab.is_shown);
        tab.map(|tab| Arc::clone(&tab.session)).ok_or_else(closed)
    }

    /// What the row of tabs shows.
    pub fn shown(&self) -> Value {
        let open = lock(&self.open);
        let tabs = open.tabs.iter().filter(|tab| tab.is_shown);
        let tabs = tabs.map(|tab| {
            let mut brief = tab.session.brief();
            brief["at"] = tab.at.into();
            brief
        });
        // Also those whose tab is closed.
        let running = open
            .tabs
            .iter()
            .filter(|tab| tab.session.ends_with_the_core());
        json!({
            "tabs": tabs.collect::<Vec<_>>(),
            "running": running.map(|tab| tab.session.brief()).collect::<Vec<_>>(),
            "wanted": { "at": open.wanted.0, "times": open.wanted.1 },
            "arrangement": *lock(&self.arrangement),
            "has_terminal": self.has_terminal(),
        })
    }

    pub fn has_terminal(&self) -> bool {
        self.has_terminal.load(Ordering::SeqCst)
    }

    /// Switches the terminals of all projects on, or off with everything that runs in them.
    pub fn switch_terminals(&self, is_on: bool) {
        // One that opens right now would keep what was.
        let _alone = lock(&self.opening);
        if self.has_terminal.swap(is_on, Ordering::SeqCst) == is_on {
            return;
        }
        let sessions: Vec<_> = {
            let open = lock(&self.open);
            let all = open.tabs.iter().map(|tab| Arc::clone(&tab.session));
            all.collect()
        };
        // Programs get a moment to end, all of them the same one.
        thread::scope(|scope| {
            for session in &sessions {
                scope.spawn(|| session.terminal.switch(is_on));
            }
        });
        self.news.send_replace(());
    }

    /// The projects in whose terminal a program runs, also if their tab is closed. Nobody is told
    /// when that changes, so it is for the moment before the core ends.
    pub fn busy_terminals(&self) -> Vec<Value> {
        let sessions: Vec<_> = {
            let open = lock(&self.open);
            let all = open.tabs.iter().map(|tab| Arc::clone(&tab.session));
            all.collect()
        };
        let busy = sessions.iter().filter(|session| session.terminal.is_busy());
        busy.map(|session| session.brief()).collect()
    }

    /// The projects that were open at some time and are not now.
    pub fn others(&self) -> Result<Value, No> {
        let trouble = |message: String| conflict("trouble", plain(&message));
        let home = ask::home().map_err(trouble)?;
        let known = known::all(&home).map_err(trouble)?;
        let open = lock(&self.open);
        let is_open = |real: &Path| {
            let mut tabs = open.tabs.iter().filter(|tab| tab.is_shown);
            tabs.any(|tab| tab.real == real)
        };
        let others = known.iter().filter(|known| !is_open(&known.real));
        let others = others.map(|known| {
            json!({
                "id": known.id,
                "name": plain(&known.name),
                "folder": plain(&known.folder.display().to_string()),
            })
        });
        Ok(others.collect())
    }

    /// Opens one of these again. The page cannot name any other folder.
    pub fn open_known(&self, id: &str) -> Result<u32, No> {
        let trouble = |message: String| conflict("trouble", plain(&message));
        let home = ask::home().map_err(trouble)?;
        let known = known::all(&home).map_err(trouble)?;
        let found = known.iter().find(|known| known.id == id);
        let gone = || conflict("no_project", "This project is not there any more.");
        self.open(&found.ok_or_else(gone)?.folder).map_err(trouble)
    }

    /// Remembers how the user arranged the page, for all projects. Only the page that did it
    /// has to know.
    pub fn put_areas(&self, arrangement: Arrangement) -> Result<(), No> {
        let mut now = lock(&self.arrangement);
        let written = ask::home().and_then(|home| arrangement.write(&home));
        written.map_err(|message| conflict("trouble", plain(&message)))?;
        *now = arrangement;
        Ok(())
    }

    /// Remembers how the board looks, for all projects. A page that is open already stays as it is.
    pub fn put_look(&self, choice: Choice) -> Result<(), No> {
        let mut now = lock(&self.look);
        let look = now.with(choice);
        let written = ask::home().and_then(|home| look.write(&home));
        written.map_err(|message| conflict("trouble", plain(&message)))?;
        *now = look;
        Ok(())
    }

    pub fn look(&self) -> Look {
        lock(&self.look).clone()
    }

    /// The page in the look that the user chose.
    pub fn dressed(&self, page: &str) -> String {
        lock(&self.look).on(page)
    }

    pub fn listen(&self) -> watch::Receiver<()> {
        self.news.subscribe()
    }

    /// Counts a page until the answer is dropped.
    pub fn page(self: &Arc<Self>) -> Page {
        self.pages.fetch_add(1, Ordering::SeqCst);
        Page(Arc::clone(self))
    }

    pub fn has_page(&self) -> bool {
        self.pages.load(Ordering::SeqCst) > 0
    }

    pub fn is_over(&self) -> bool {
        self.is_over.load(Ordering::SeqCst)
    }

    /// Ends everything in all of them at the same time.
    pub fn leave(&self) {
        self.is_over.store(true, Ordering::SeqCst);
        let sessions: Vec<_> = {
            let open = lock(&self.open);
            let sessions = open.tabs.iter().map(|tab| Arc::clone(&tab.session));
            sessions.collect()
        };
        thread::scope(|scope| {
            for session in &sessions {
                scope.spawn(|| session.leave());
            }
        });
    }
}

pub struct Page(Arc<Tabs>);

impl Drop for Page {
    fn drop(&mut self) {
        self.0.pages.fetch_sub(1, Ordering::SeqCst);
    }
}

fn closed() -> No {
    let message = "This project is not open any more.".to_owned();
    No(StatusCode::NOT_FOUND, "closed", message)
}
