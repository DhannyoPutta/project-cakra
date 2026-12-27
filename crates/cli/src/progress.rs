//! The lines that show how a run is going.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant, SystemTime};

use cakrawala_engine::approval::{Approved, visible};
use cakrawala_engine::choice::{Answer, Said};
use cakrawala_engine::duck::Duck;
use cakrawala_engine::flow::{End, Event, NotRun, Plan};
use cakrawala_engine::limits::SetBy;
use cakrawala_engine::progress as engine;
use cakrawala_engine::progress::Count;
use cakrawala_engine::project::{Kind, Project, Reuse};
use cakrawala_engine::recipe::Data;
use cakrawala_engine::run::Files;
use cakrawala_engine::store::Store;
use console::{Term, truncate_str};

use crate::show::{self, To, plain, seconds, size};

const TO: To = To::Errors;

/// How far one step is.
enum State {
    /// The steps it waits for.
    Waiting(Vec<String>),
    Running(Instant),
    Ended(End, Option<Answer>),
}

struct Step {
    name: String,
    state: State,
    /// What was last heard of it while it was running.
    progress: engine::Progress,
}

pub struct Progress<'a> {
    plan: &'a Plan<'a>,
    /// What each step that asks a database has in `reuse`.
    reuse: BTreeMap<&'a str, Reuse>,
    term: Term,
    /// In run order.
    steps: Vec<Step>,
    width: usize,
    /// Whether to change the lines in place. Otherwise each step gets one line
    /// when it has ended.
    live: bool,
    /// How many lines are on the screen already.
    drawn: usize,
}

impl<'a> Progress<'a> {
    pub fn new(project: &'a Project, plan: &'a Plan<'a>) -> Self {
        let remote = project.nodes.iter().filter_map(|node| match &node.kind {
            Kind::Remote(remote) => Some((&node.name[..], remote.reuse)),
            _ => None,
        });
        let term = Term::stderr();
        let steps: Vec<_> = plan
            .steps()
            .map(|step| {
                let waits = plan.waits_for(step).into_iter().map(str::to_owned);
                Step {
                    name: step.to_owned(),
                    state: State::Waiting(waits.collect()),
                    progress: engine::Progress::default(),
                }
            })
            .collect();
        // Lines that scrolled away cannot be changed any more.
        let fits = usize::from(term.size().0) > steps.len() + 8;
        Self {
            plan,
            reuse: remote.collect(),
            width: steps.iter().map(|step| step.name.len()).max().unwrap_or(0),
            live: term.features().is_attended() && fits,
            drawn: 0,
            term,
            steps,
        }
    }

    pub fn tell(&mut self, event: &Event<'_>) {
        match event {
            Event::Started(name) => self.set(name, State::Running(Instant::now())),
            Event::Ended(name, end, answer) => {
                self.set(name, State::Ended((*end).clone(), *answer));
                if !self.live
                    && let Some(step) = self.steps.iter().find(|step| step.name == *name)
                {
                    let _ = self.term.write_line(&self.line(step));
                }
            }
            Event::Moved(name, progress) => {
                if let Some(step) = self.steps.iter_mut().find(|step| step.name == *name) {
                    step.progress = (*progress).clone();
                }
                // Something else always follows.
                return;
            }
            Event::Tick => {}
        }
        if self.live {
            self.draw();
        }
    }

    fn set(&mut self, name: &str, state: State) {
        if let Some(step) = self.steps.iter_mut().find(|step| step.name == name) {
            step.state = state;
        }
    }

    fn draw(&mut self) {
        let columns = usize::from(self.term.size().1);
        // What a program prints can be wider than it says. A line that wraps
        // would count as two, so the terminal has to cut it off.
        let mut text = "\x1b[?7l".to_owned();
        if self.drawn > 0 {
            text += &format!("\x1b[{}A", self.drawn);
        }
        for step in &self.steps {
            let line = self.line(step);
            text += &format!("\r{}\x1b[K\n", truncate_str(&line, columns, "…"));
        }
        text += "\x1b[?7h";
        self.drawn = self.steps.len();
        // In one piece, so that it does not flicker.
        let _ = self.term.write_str(&text);
    }

    fn line(&self, step: &Step) -> String {
        let Step {
            name,
            state,
            progress,
        } = step;
        let width = self.width;
        let start = |word: &str| format!("  {name:<width$}  {word}");
        match state {
            State::Waiting(needs) => {
                let running = |need: &&String| {
                    let mut steps = self.steps.iter();
                    steps.any(|step| {
                        step.name == **need
                            && !matches!(
                                &step.state,
                                State::Ended(end, _) if end.is_good()
                            )
                    })
                };
                let needs: Vec<&str> = needs.iter().filter(running).map(|need| &need[..]).collect();
                let rest = match &needs[..] {
                    [] => "waiting".to_owned(),
                    needs => {
                        let or = match self.plan.needs_one_of(name, needs) {
                            true => " or ",
                            false => ", ",
                        };
                        format!("waiting    for {}", needs.join(or))
                    }
                };
                start("") + &TO.grey(rest).to_string()
            }
            State::Running(since) => {
                let dots = TO.blue(show::dots(*since));
                let seconds = since.elapsed().as_secs();
                if progress.gets_packages {
                    let word = TO.blue("getting Python packages");
                    let more = downloads(progress)
                        .map_or(String::new(), |more| format!("  {}", TO.grey(more)));
                    return format!("{dots} {name:<width$}  {word}  {seconds:>3} s{more}");
                }
                let word = TO.blue("running  ");
                let rest = running(seconds, progress);
                format!("{dots} {name:<width$}  {word}  {rest}")
            }
            State::Ended(end, answer) => match end {
                End::Unchanged => {
                    let said = answer.map_or(String::new(), |answer| format!("  said {answer}"));
                    start("") + &format!("{}{}", TO.green("unchanged"), TO.grey(said))
                }
                End::Kept(made) => {
                    let said = answer.map_or(String::new(), |answer| format!("said {answer}, "));
                    let reuse = self.reuse.get(&name[..]).copied();
                    let kept = kept(*made, reuse.unwrap_or(Reuse::Always));
                    let why = TO.grey(format!("{said}{kept}"));
                    start("") + &format!("{}       {why}", TO.yellow("kept"))
                }
                End::Done(took) => {
                    let asks = match self.reuse.get(&name[..]) {
                        Some(Reuse::Never) => format!("   {}", TO.grey(ASKS)),
                        _ => String::new(),
                    };
                    let said = answer.map_or(String::new(), |answer| format!("   said {answer}"));
                    let files = progress.files.map_or(String::new(), |files| {
                        format!("  {}", show::count(files as usize, "file"))
                    });
                    start("")
                        + &format!("{}       {}", TO.green("done"), seconds(*took))
                        + &files
                        + &said
                        + &asks
                }
                End::Failed(took, _) => {
                    let word = TO.red("failed   ");
                    start("") + &format!("{word}  {}", seconds(*took))
                }
                End::Skipped(cause) => {
                    let why = TO.grey(format!("needs {cause}"));
                    start("") + &format!("{}    {why}", TO.yellow("skipped"))
                }
                End::LeftOut(Said { choice, answer }) => {
                    let why = format!("skipped    {choice} said {answer}");
                    start("") + &TO.grey(why).to_string()
                }
                End::Stopped => start("") + &TO.yellow("stopped").to_string(),
                End::Over(took, went) => {
                    let files = went.files.map_or(String::new(), |Files { done, all }| {
                        let are = if done == 1 { "is" } else { "are" };
                        let files = TO.bold(format!("{done} of {}", show::count(all, "file")));
                        format!(", {files} {are} done")
                    });
                    let word = TO.red("stopped");
                    start("") + &format!("{word}    after {}{files}", seconds(*took))
                }
                End::NotRun(why) => {
                    let why = TO.grey(not_run(why));
                    start("") + &format!("{}    {why}", TO.yellow("not run"))
                }
            },
        }
    }
}

/// Why a step did not start, although everything that it needs is there.
pub fn not_run(why: &NotRun) -> String {
    match why {
        NotRun::SaidNo(grade) => format!("{grade}, and you said no"),
        NotRun::NobodyHere(grade) => format!("{grade}, and nobody is here to say yes"),
        NotRun::FoundOut(grade, _) => format!("{grade}, which nobody knew before"),
        NotRun::OverAgain { now, .. } => match now.set_by() {
            SetBy::User => "it would go over your limit again".to_owned(),
            SetBy::Computer => "it would need too much memory again".to_owned(),
            SetBy::Project => "it would go over its limit again".to_owned(),
        },
    }
}

/// Such as "answer from today 03:34, asks again tomorrow 03:34".
pub fn kept(made: Option<SystemTime>, reuse: Reuse) -> String {
    let Some(made) = made else {
        return "answer from an earlier run".to_owned();
    };
    let until = reuse.until(made).map(show::when);
    let again = until.map_or(String::new(), |until| format!(", asks again {until}"));
    format!("answer from {}{again}", show::when(made))
}

/// Why a step runs although nothing changed.
pub const ASKS: &str = "asks its database every time";

/// What there is to say about a step while it runs.
fn running(seconds: u64, progress: &engine::Progress) -> String {
    if let Some(count) = &progress.count {
        return show::progress(count, TO);
    }
    match says(progress) {
        Some(more) => format!("{seconds:>3} s  {}", TO.grey(more)),
        None => format!("{seconds:>3} s"),
    }
}

/// What a running step says if nothing can be counted: its last line, or that it has read
/// all of its input.
pub fn says(progress: &engine::Progress) -> Option<String> {
    match (&progress.printed, progress.read) {
        (Some(line), _) => Some(plain(&line.replace('\t', " "))),
        (None, bytes) => Some(format!("read all {}", size(bytes? as f64))),
    }
}

/// Which packages of a step are on their way.
pub fn downloads(progress: &engine::Progress) -> Option<String> {
    let (name, bytes) = progress.downloads.first()?;
    let more = match progress.downloads.len() - 1 {
        0 => String::new(),
        more => format!(", and {more} more"),
    };
    Some(format!("downloading {name}, {}{more}", size(*bytes as f64)))
}

/// Looks at all data, and shows how far that is. Only what takes a while is
/// shown, so usually nothing is. `title` is what the line has already, if
/// anything. It is there again at the end.
pub fn look(
    project: &Project,
    store: &Store,
    engine: &Duck,
    approved: &Approved,
    stop: &AtomicBool,
    title: Option<&str>,
) -> Data {
    let mut reading = Reading::new(title);
    let tell = &mut |location: &str, count: &Count| reading.tell(location, count);
    let data = Data::look_and_tell(project, store, engine, approved, stop, tell);
    reading.end();
    data
}

struct Reading<'a> {
    term: Term,
    title: Option<&'a str>,
    since: Instant,
    is_shown: bool,
}

/// How long nothing is shown.
const QUICK: Duration = Duration::from_millis(500);

impl<'a> Reading<'a> {
    fn new(title: Option<&'a str>) -> Self {
        Self {
            term: Term::stderr(),
            title,
            since: Instant::now(),
            is_shown: false,
        }
    }

    fn tell(&mut self, location: &str, count: &Count) {
        if !self.term.features().is_attended() || self.since.elapsed() < QUICK {
            return;
        }
        let name = Path::new(location).file_name().unwrap_or_default();
        let line = format!(
            "{} reading {}  {}",
            TO.blue(show::dots(self.since)),
            visible(&name.to_string_lossy()),
            show::progress(count, TO)
        );
        let line = truncate_str(&line, usize::from(self.term.size().1), "…").into_owned();
        let start = match self.title {
            Some(_) if !self.is_shown => "\n\n",
            _ => "",
        };
        let _ = self
            .term
            .write_str(&format!("{start}\x1b[?7l\r{line}\x1b[K\x1b[?7h"));
        self.is_shown = true;
    }

    /// Takes the line away again.
    fn end(self) {
        if self.is_shown {
            let back = self.title.map(|title| format!("\x1b[2A{title}"));
            let back = back.unwrap_or_default();
            let _ = self.term.write_str(&format!("\r\x1b[K{back}"));
        }
    }
}

/// The last line, such as `1 step done in 2.4 s, 3 unchanged`.
pub fn summary(ends: &BTreeMap<String, End>, steps: &[&str], took: Duration) -> String {
    let count = |is: fn(&End) -> bool| {
        let mut found = steps.iter().filter_map(|step| ends.get(*step));
        found.by_ref().filter(|end| is(end)).count()
    };
    let done = count(|end| matches!(end, End::Done(_)));
    let failed = count(|end| matches!(end, End::Failed(..)));
    let stopped = count(|end| matches!(end, End::Stopped | End::Over(..)));
    let not_run = count(|end| matches!(end, End::NotRun(_)));
    let skipped = count(|end| matches!(end, End::Skipped(_) | End::LeftOut(_)));
    // Without a failure it only means that a choice led elsewhere.
    let wrong = failed + stopped + not_run;
    let (bad, fine) = match wrong {
        0 => (0, skipped),
        _ => (skipped, 0),
    };
    let mut parts = Vec::new();
    for (number, word) in [
        (failed, "failed"),
        (stopped, "stopped"),
        (not_run, "not run"),
        (bad, "skipped"),
        (done, "done"),
        (count(|end| matches!(end, End::Kept(_))), "kept"),
        (count(|end| *end == End::Unchanged), "unchanged"),
        (fine, "skipped"),
    ] {
        if number == 0 {
            continue;
        }
        let mut part = format!("{number} {word}");
        if parts.is_empty() {
            let steps = if number == 1 { "step" } else { "steps" };
            part = format!("{number} {steps} {word}");
        }
        if word == "done" && wrong == 0 {
            part += &format!(" in {}", seconds(took));
        }
        parts.push(part);
    }
    match parts.is_empty() {
        true => "This project has no steps to run".to_owned(),
        false => parts.join(", "),
    }
}
