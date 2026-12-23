//! The lines that show how a run is going.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use cakrawala_engine::approval::{Approved, visible};
use cakrawala_engine::choice::{Answer, Said};
use cakrawala_engine::duck::Duck;
use cakrawala_engine::flow::{End, Event, Plan};
use cakrawala_engine::progress as engine;
use cakrawala_engine::progress::Count;
use cakrawala_engine::project::Project;
use cakrawala_engine::recipe::Data;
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
    pub fn new(plan: &'a Plan<'a>) -> Self {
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
                                step.state,
                                State::Ended(End::Done(_) | End::Unchanged | End::LeftOut(_), _)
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
                let word = TO.blue("running  ");
                let rest = running(since.elapsed().as_secs(), progress);
                format!("{dots} {name:<width$}  {word}  {rest}")
            }
            State::Ended(end, answer) => match end {
                End::Unchanged => {
                    let said = answer.map_or(String::new(), |answer| format!("  said {answer}"));
                    start("") + &format!("{}{}", TO.green("unchanged"), TO.grey(said))
                }
                End::Done(took) => {
                    let said = answer.map_or(String::new(), |answer| format!("   said {answer}"));
                    let files = progress.files.map_or(String::new(), |files| {
                        format!("  {}", show::count(files as usize, "file"))
                    });
                    start("")
                        + &format!("{}       {}", TO.green("done"), seconds(*took))
                        + &files
                        + &said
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
            },
        }
    }
}

/// What there is to say about a step while it runs.
fn running(seconds: u64, progress: &engine::Progress) -> String {
    if let Some(count) = &progress.count {
        return show::progress(count, TO);
    }
    let more = match (&progress.printed, progress.read) {
        (Some(line), _) => plain(&line.replace('\t', " ")),
        (None, Some(bytes)) => format!("read all {}", size(bytes as f64)),
        (None, None) => return format!("{seconds:>3} s"),
    };
    format!("{seconds:>3} s  {}", TO.grey(more))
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
    let stopped = count(|end| *end == End::Stopped);
    let skipped = count(|end| matches!(end, End::Skipped(_) | End::LeftOut(_)));
    // Without a failure it only means that a choice led elsewhere.
    let (bad, fine) = match failed + stopped {
        0 => (0, skipped),
        _ => (skipped, 0),
    };
    let mut parts = Vec::new();
    for (number, word) in [
        (failed, "failed"),
        (stopped, "stopped"),
        (bad, "skipped"),
        (done, "done"),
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
        if word == "done" && failed + stopped == 0 {
            part += &format!(" in {}", seconds(took));
        }
        parts.push(part);
    }
    match parts.is_empty() {
        true => "This project has no steps to run".to_owned(),
        false => parts.join(", "),
    }
}
