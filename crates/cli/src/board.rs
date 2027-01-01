//! `cakrawala board`: starts the server behind the board, opens the browser and ends
//! everything with Ctrl-C. What it answers is in `board/calls.rs`, and who may ask in
//! `board/door.rs`.

mod areas;
mod browser;
mod calls;
pub mod cards;
mod closer;
mod compared;
mod door;
mod follow;
mod known;
mod light;
mod look;
mod mailbox;
mod making;
mod mistake;
mod opened;
pub mod parts;
mod past;
mod places;
mod proposals;
mod question;
mod session;
mod settings;
pub mod state;
mod stories;
mod tabs;
mod terminal;
mod tries;
mod wires;

use std::io;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use cakrawala_engine::approval::visible;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::ask;
use crate::show::{self, plain};
use door::Door;
use mailbox::{Mailbox, Said};
use tabs::Tabs;

#[derive(clap::Args)]
pub struct Options {
    /// The folder that contains cakrawala.toml [default: .]
    folder: Option<PathBuf>,
    /// Only print the address, and open no browser
    #[arg(long)]
    no_open: bool,
    /// Also show a terminal on the board. Whoever has the address can then do anything on this
    /// computer that you can
    #[arg(long)]
    terminal: bool,
    /// For a program that shows the board itself (`docs/DOOR.md`). It gets one line of JSON,
    /// needs no project, and the core ends when that program closes its input
    #[arg(long, hide = true)]
    launcher: bool,
}

/// What `docs/DOOR.md` describes. It grows with each change that an older launcher would not
/// get along with. New calls and new fields are no such change.
const DOOR: u32 = 1;

pub fn main(options: &Options) -> ExitCode {
    if options.launcher {
        return launch(options);
    }
    let folder = options.folder.as_deref().unwrap_or(Path::new("."));
    if show::no_project(folder) {
        return ExitCode::FAILURE;
    }
    let opens = !options.no_open;
    let started = |address: &str| {
        show::say(&format!(
            "The board is at {address}\nCtrl-C ends it and everything that it runs."
        ));
        if opens && !browser::open(address) {
            show::say("No browser could be opened. Open the address yourself.");
        }
    };
    let done = match serve(options, Some(folder), started) {
        Ok(Some(said)) => tell(folder, said, options.terminal),
        Ok(None) => Ok(()),
        Err(message) => Err(message),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{}", plain(&message));
            ExitCode::FAILURE
        }
    }
}

/// The same for another program. What a person would read is one line of JSON.
fn launch(options: &Options) -> ExitCode {
    let say = |mut said: Value| {
        said["door"] = DOOR.into();
        show::say(&said.to_string());
    };
    let folder = options.folder.as_deref();
    let started = |address: &str| {
        let (address, key) = address.split_once("/#key=").unwrap_or((address, ""));
        say(json!({ "address": address, "key": key }));
    };
    if let Some(folder) = folder.filter(|folder| !show::has_project(folder)) {
        let folder = folder.display();
        say(json!({ "problem": plain(&format!("there is no project in {folder}")) }));
        return ExitCode::FAILURE;
    }
    match serve(options, folder, started) {
        Ok(None) => ExitCode::SUCCESS,
        Ok(Some(Said::Problem(message))) | Err(message) => {
            say(json!({ "problem": plain(&message) }));
            ExitCode::FAILURE
        }
        Ok(Some(said)) => {
            let is_seen = said != Said::Unseen;
            let how = how(folder.unwrap_or(Path::new(".")), &said);
            say(json!({ "opened": how, "is_seen": is_seen }));
            ExitCode::SUCCESS
        }
    }
}

/// Boards that start and end at the same moment can miss each other a few times.
const TRIES: usize = 10;

/// Whoever closes the app and opens it again at once should not be told that it is open.
const ABOUT_TO_END: Duration = Duration::from_secs(3);

/// Starts the server and stays until the end. If another one is running, that one gets the
/// project, and this gives back what it said. `started` is told the address with the key.
fn serve(
    options: &Options,
    folder: Option<&Path>,
    started: impl FnOnce(&str),
) -> Result<Option<Said>, String> {
    let has_launcher = options.launcher;
    // A launcher is the browser of its own core, and not of another one.
    let opens = !options.no_open;
    let problem = |error: io::Error| format!("could not start the board: {error}");
    let home = ask::home().ok();
    let mut tries = 0;
    let since = Instant::now();
    let mailbox = loop {
        // Without the user's own folder or a lock there, each board is alone.
        let taken = home
            .as_deref()
            .map(Mailbox::take)
            .transpose()
            .ok()
            .flatten();
        match (taken, &home) {
            (Some(None), Some(home)) => {
                let Some(folder) = folder else {
                    // One that is about to end keeps its lock until it has stopped answering.
                    if since.elapsed() < ABOUT_TO_END {
                        thread::sleep(ABOUT_TO_END / 30);
                        continue;
                    }
                    return Err("Cakrawala is open already, in another window or in a browser. Go there, or close it and try again".to_owned());
                };
                if let Some(said) = mailbox::ask(home, folder, opens)? {
                    return Ok(Some(said));
                }
                tries += 1;
                if tries == TRIES {
                    return Err(
                        "could not reach the Cakrawala that is open. Close it and try again"
                            .to_owned(),
                    );
                }
            }
            (taken, _) => break taken.flatten(),
        }
    };
    // With a mistake in the settings there is none. The app says so once somebody opens them.
    let chosen = || has_launcher && ask::settings().is_ok_and(|settings| settings.terminal);
    let tabs = Arc::new(Tabs::new(options.terminal || chosen()));
    let leaving = end_with(&tabs)?;
    if let Some(folder) = folder {
        tabs.open(folder)?;
    }

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(problem)?;
    runtime.block_on(async {
        // Only this computer can reach it, and the system picks a free port.
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let listener = listener.map_err(problem)?;
        let port = listener.local_addr().map_err(problem)?.port();
        let (door, key) = Door::new(port)?;
        // Browsers do not send what is after the `#`, so it gets into no log.
        let address = format!("http://127.0.0.1:{port}/#key={key}");
        started(&address);
        if has_launcher {
            // Only now, so that it hears how it went also if it closed its input at once.
            leaving.listen();
        }
        if let Some(mailbox) = mailbox {
            let tabs = Arc::clone(&tabs);
            thread::spawn(move || {
                let is_over = || tabs.is_over();
                mailbox.serve(is_over, |folder, may_open| {
                    let opens = opens && may_open && !has_launcher;
                    let said = take_in(&tabs, folder, opens.then_some(&address[..]));
                    match said {
                        Said::Tab | Said::Unseen if has_launcher => Said::App,
                        said => said,
                    }
                });
            });
        }
        let calls = calls::all(tabs, door);
        axum::serve(listener, calls).await.map_err(problem)?;
        Ok(None)
    })
}

/// A page that goes to another tab listens again at once.
const MOMENT: Duration = Duration::from_millis(1500);

/// Opens a project for another `cakrawala board`. `address` is nothing if no browser may be
/// started.
fn take_in(tabs: &Tabs, folder: &Path, address: Option<&str>) -> Said {
    if let Err(message) = tabs.open(folder) {
        return Said::Problem(message);
    }
    let since = Instant::now();
    while !tabs.has_page() && since.elapsed() < MOMENT {
        thread::sleep(MOMENT / 15);
    }
    if tabs.has_page() {
        return Said::Tab;
    }
    match address.is_some_and(browser::open) {
        true => Said::Browser,
        false => Said::Unseen,
    }
}

/// What the second terminal says.
fn tell(folder: &Path, said: Said, has_terminal: bool) -> Result<(), String> {
    if let Said::Problem(message) = said {
        return Err(message);
    }
    if said == Said::App {
        show::say(&how(folder, &said));
        if has_terminal {
            show::say("Whether it has a terminal was decided when it was started.");
        }
        return Ok(());
    }
    if has_terminal {
        show::say(
            "Whether the board has a terminal was decided when it was started. To change that, end it and start it again with `--terminal`.",
        );
    }
    show::say(&format!(
        "{}\nTo end the board, press Ctrl-C in the terminal where you started it.",
        how(folder, &said)
    ));
    Ok(())
}

/// Where a project shows that another board took in.
fn how(folder: &Path, said: &Said) -> String {
    let folder = std::path::absolute(folder).unwrap_or_else(|_| folder.to_owned());
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    let name = visible(&name.to_string_lossy());
    match said {
        Said::App => format!("{name} is now a tab in the Cakrawala that you have open."),
        Said::Tab => format!("{name} is now a tab in the board that you have open."),
        Said::Browser => format!("{name} is open in your browser. The board was running already."),
        Said::Unseen => format!(
            "{name} is now a tab in the board that is running already. Its address is in the terminal where you started it."
        ),
        Said::Problem(message) => message.clone(),
    }
}

/// Ends the runs first, and then the program.
struct Leaving {
    tabs: Arc<Tabs>,
    has_begun: AtomicBool,
}

impl Leaving {
    /// Gives whether it was the first to say so.
    fn leave(self: &Arc<Self>) -> bool {
        if self.has_begun.swap(true, Ordering::SeqCst) {
            return false;
        }
        let leaving = Arc::clone(self);
        thread::spawn(move || {
            leaving.tabs.leave();
            end();
        });
        true
    }

    /// Hears what the launcher says about the settings, until it closes the input or crashes.
    /// Then this ends too. Otherwise the runs would go on, and nobody could see or stop them.
    fn listen(self: Arc<Self>) {
        thread::spawn(move || {
            settings::answer(io::stdin().lock(), &self.tabs);
            self.leave();
        });
    }
}

fn end() -> ! {
    browser::forget();
    std::process::exit(0)
}

/// Ctrl-C ends it, and the second one does not wait for the runs. In a terminal, one Ctrl-C
/// reaches a launcher and this, so the end of the input is no second one.
fn end_with(tabs: &Arc<Tabs>) -> Result<Arc<Leaving>, String> {
    let leaving = Arc::new(Leaving {
        tabs: Arc::clone(tabs),
        has_begun: AtomicBool::new(false),
    });
    let heard = Arc::clone(&leaving);
    let hear = move || {
        if !heard.leave() {
            end();
        }
    };
    ctrlc::set_handler(hear).map_err(|error| format!("could not listen for Ctrl-C: {error}"))?;
    Ok(leaving)
}
