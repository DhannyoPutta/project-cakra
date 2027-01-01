//! What only an app may ask: the settings in `settings.toml` in the user's own folder, and new
//! projects (`making.rs`).
//!
//! It comes on the input of the core and not as a call. Only the program that started it can
//! write there. So whoever gets hold of the address of the board still cannot switch the
//! terminal on or take a limit away.

use std::collections::HashMap;
use std::fs;
use std::io::{self, BufRead, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use cakrawala_engine::settings::{self, Change};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use super::making::{self, Stop};
use super::places::replace;
use super::tabs::Tabs;
use crate::ask;
use crate::show::{self, plain};

/// Many times what a change needs.
const LONGEST: u64 = 64 * 1024;

/// One line of the launcher. The answer has the same number.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Asked {
    id: u32,
    /// What to change. Without anything in it, it only asks what the settings are.
    settings: Option<New>,
    place: Option<making::Place>,
    new: Option<making::New>,
    example: Option<making::Example>,
    /// The number of a `new` that nobody wants any more.
    cancel: Option<u32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct New {
    ask_from: Option<String>,
    #[serde(deserialize_with = "also_null")]
    time: Option<Option<String>>,
    #[serde(deserialize_with = "also_null")]
    memory: Option<Option<String>>,
    #[serde(deserialize_with = "also_null")]
    disk: Option<Option<String>>,
    terminal: Option<bool>,
}

/// `null` is as usual, and not the same as nothing said.
#[expect(
    clippy::option_option,
    reason = "missing, null and a text are three things"
)]
fn also_null<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Option<String>>, D::Error> {
    Option::deserialize(from).map(Some)
}

/// How long what was asked last may take when the input ends.
const PATIENCE: Duration = Duration::from_secs(5);

/// Answers each line until the input ends. The answers have a thread of their own, because
/// a disk that does not answer must not hide that nobody is there any more.
pub fn answer(mut input: impl BufRead, tabs: &Arc<Tabs>) {
    let (send, lines) = mpsc::channel::<Vec<u8>>();
    let (done, is_done) = mpsc::channel::<()>();
    let is_over = Arc::new(AtomicBool::new(false));
    let over = Arc::clone(&is_over);
    let tabs = Arc::clone(tabs);
    thread::spawn(move || {
        let _done = done;
        // To copy data can take long, and the settings do not wait for it.
        thread::scope(|all| {
            let mut making = HashMap::<u32, Arc<AtomicBool>>::new();
            for line in lines {
                let tabs = &tabs;
                let mut stop = Stop {
                    is_over: Arc::clone(&over),
                    ..Stop::default()
                };
                let asked = serde_json::from_slice::<Asked>(&line).ok();
                let is_long = asked.as_ref().is_some_and(|asked| asked.new.is_some());
                // Whoever holds the other end of it is still at work.
                making.retain(|_, is_cancelled| Arc::strong_count(is_cancelled) > 1);
                match &asked {
                    Some(asked) if is_long => {
                        making.insert(asked.id, Arc::clone(&stop.is_cancelled));
                    }
                    Some(Asked {
                        cancel: Some(id), ..
                    }) => {
                        if let Some(is_cancelled) = making.get(id) {
                            stop.is_cancelled = Arc::clone(is_cancelled);
                        }
                    }
                    _ => {}
                }
                let answer = move || show::say(&said(asked, tabs, &stop).to_string());
                match is_long {
                    true => drop(all.spawn(answer)),
                    false => answer(),
                }
            }
        });
    });
    loop {
        let mut line = Vec::new();
        match input.by_ref().take(LONGEST).read_until(b'\n', &mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
        if !line.trim_ascii().is_empty() && send.send(line).is_err() {
            break;
        }
    }
    drop(send);
    // A project that is only half there goes away again.
    is_over.store(true, Ordering::SeqCst);
    let _ = is_done.recv_timeout(PATIENCE);
}

/// `stop` belongs to what is asked for, or for `cancel` to what that is about.
fn said(asked: Option<Asked>, tabs: &Tabs, stop: &Stop) -> Value {
    let Some(asked) = asked else {
        return json!({ "id": null, "problem": "this is nothing that an app can ask" });
    };
    let (what, answer) = match asked {
        Asked {
            settings: Some(new),
            place: None,
            new: None,
            example: None,
            cancel: None,
            ..
        } => (
            "settings",
            ask::home().and_then(|home| keep(&home, new, tabs)),
        ),
        Asked {
            settings: None,
            place: Some(place),
            new: None,
            example: None,
            cancel: None,
            ..
        } => ("place", making::place(place)),
        Asked {
            settings: None,
            place: None,
            new: Some(new),
            example: None,
            cancel: None,
            ..
        } => ("project", making::new(new, tabs, stop)),
        Asked {
            settings: None,
            place: None,
            new: None,
            example: Some(example),
            cancel: None,
            ..
        } => ("project", making::example(example, tabs, stop)),
        Asked {
            settings: None,
            place: None,
            new: None,
            example: None,
            cancel: Some(id),
            ..
        } => {
            stop.is_cancelled.store(true, Ordering::SeqCst);
            ("cancelled", Ok(json!(id)))
        }
        _ => ("", Err("one thing can be asked at a time".to_owned())),
    };
    match answer {
        Ok(answer) => json!({ "id": asked.id, what: answer }),
        Err(problem) => json!({ "id": asked.id, "problem": plain(&problem) }),
    }
}

/// Gives what holds afterwards.
fn keep(home: &Path, new: New, tabs: &Tabs) -> Result<Value, String> {
    let New {
        ask_from,
        time,
        memory,
        disk,
        terminal,
    } = new;
    let change = Change {
        ask_from,
        time,
        memory,
        disk,
        terminal,
    };
    let before = settings::text_of(home)?;
    let text = settings::changed(home, &before, &change)?;
    if text != before {
        write(home, &text)?;
    }
    if let Some(is_on) = terminal {
        tabs.switch_terminals(is_on);
    }
    let words = settings::words(home, &text)?;
    Ok(json!({
        "ask_from": words.ask_from,
        "time": words.time,
        "memory": words.memory,
        "disk": words.disk,
        "terminal": tabs.has_terminal(),
        "file": plain(&home.join(settings::FILE).display().to_string()),
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

fn write(home: &Path, text: &str) -> Result<(), String> {
    let file = home.join(settings::FILE);
    let problem = |error: io::Error| format!("could not write {}: {error}", file.display());
    fs::create_dir_all(home).map_err(problem)?;
    // Some keep such files elsewhere, with a link to them. The link stays.
    let real = match file.canonicalize() {
        Ok(real) => real,
        Err(_) if file.is_symlink() => {
            let file = file.display();
            return Err(format!("{file} is a link to a file that is not there"));
        }
        Err(_) => file.clone(),
    };
    replace(real.parent().unwrap_or(home), &real, text).map_err(problem)
}
