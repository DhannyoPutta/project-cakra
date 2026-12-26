//! `cakrawala board`: starts the server behind the board, opens the browser and ends
//! everything with Ctrl-C. What it answers is in `board/calls.rs`, and who may ask in
//! `board/door.rs`.

mod browser;
mod calls;
mod door;
mod follow;
mod light;
mod parts;
mod places;
mod session;
mod state;

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use cakrawala_engine::branch;
use tokio::net::TcpListener;

use crate::proposal;
use crate::show::{self, plain};
use door::Door;
use session::Session;

#[derive(clap::Args)]
pub struct Options {
    /// The folder that contains cakrawala.toml
    #[arg(default_value = ".")]
    folder: PathBuf,
    /// Only print the address, and open no browser
    #[arg(long)]
    no_open: bool,
}

pub fn main(options: &Options) -> ExitCode {
    if show::no_project(&options.folder) {
        return ExitCode::FAILURE;
    }
    match serve(&options.folder, !options.no_open) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{}", plain(&message));
            ExitCode::FAILURE
        }
    }
}

fn serve(folder: &Path, opens: bool) -> Result<(), String> {
    let problem = |error: std::io::Error| format!("could not start the board: {error}");
    if branch::is_inside_one(folder).map_err(problem)? {
        // On the board, a click says yes to what a project wants. For a branch that needs a
        // terminal (D32).
        return Err(
            "this is a branch of an agent, and the board only shows your own project".to_owned(),
        );
    }
    proposal::interrupted(folder);
    let session = Arc::new(Session::new(folder)?);
    end_with_the_program(&session)?;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(problem)?;
    runtime.block_on(async {
        // Only this computer can reach it, and the system picks a free port.
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let listener = listener.map_err(problem)?;
        let port = listener.local_addr().map_err(problem)?.port();
        let (mut door, key) = Door::new(port)?;
        // Browsers do not send what is after the `#`, so it gets into no log.
        let address = format!("http://127.0.0.1:{port}/#key={key}");
        show::say(&format!(
            "The board is at {address}\nCtrl-C ends it and everything that it runs."
        ));
        let followed = Arc::clone(&session);
        thread::spawn(move || follow::follow(&followed));
        if opens {
            match browser::open(&address) {
                Some(file) => door.delete_when_open(file),
                None => show::say("No browser could be opened. Open the address yourself."),
            }
        }
        let calls = calls::all(session, door);
        axum::serve(listener, calls).await.map_err(problem)
    })
}

/// Ctrl-C ends the run first. The second one does not wait for that.
fn end_with_the_program(session: &Arc<Session>) -> Result<(), String> {
    let is_leaving = AtomicBool::new(false);
    let session = Arc::clone(session);
    ctrlc::set_handler(move || {
        if is_leaving.swap(true, Ordering::SeqCst) {
            std::process::exit(0);
        }
        let session = Arc::clone(&session);
        thread::spawn(move || {
            session.leave();
            std::process::exit(0);
        });
    })
    .map_err(|error| format!("could not listen for Ctrl-C: {error}"))
}
