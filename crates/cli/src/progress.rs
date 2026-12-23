//! The lines that show how a run is going.

use std::collections::BTreeMap;
use std::time::Instant;

use cakrawala_engine::choice::{Answer, Said};
use cakrawala_engine::flow::{End, Event, Plan};
use console::{Term, truncate_str};

use crate::show::{To, seconds};

const TO: To = To::Errors;

/// How far one step is.
enum State {
    /// The steps it waits for.
    Waiting(Vec<String>),
    Running(Instant),
    Ended(End, Option<Answer>),
}

pub struct Progress<'a> {
    plan: &'a Plan<'a>,
    term: Term,
    /// In run order.
    steps: Vec<(String, State)>,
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
                (step.to_owned(), State::Waiting(waits.collect()))
            })
            .collect();
        // Lines that scrolled away cannot be changed any more.
        let fits = usize::from(term.size().0) > steps.len() + 8;
        Self {
            plan,
            width: steps.iter().map(|(name, _)| name.len()).max().unwrap_or(0),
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
                    && let Some((name, state)) = self.steps.iter().find(|(step, _)| step == name)
                {
                    let _ = self.term.write_line(&self.line(name, state));
                }
            }
            Event::Tick => {}
        }
        if self.live {
            self.draw();
        }
    }

    fn set(&mut self, name: &str, state: State) {
        for (step, old) in &mut self.steps {
            if step == name {
                *old = state;
                return;
            }
        }
    }

    fn draw(&mut self) {
        let columns = usize::from(self.term.size().1);
        let mut text = String::new();
        if self.drawn > 0 {
            text += &format!("\x1b[{}A", self.drawn);
        }
        for (name, state) in &self.steps {
            // A line that wraps would count as two.
            let line = self.line(name, state);
            text += &format!("\r{}\x1b[K\n", truncate_str(&line, columns, "…"));
        }
        self.drawn = self.steps.len();
        // In one piece, so that it does not flicker.
        let _ = self.term.write_str(&text);
    }

    fn line(&self, name: &str, state: &State) -> String {
        let width = self.width;
        let start = |word: &str| format!("  {name:<width$}  {word}");
        match state {
            State::Waiting(needs) => {
                let running = |need: &&String| {
                    let mut steps = self.steps.iter();
                    steps.any(|(name, state)| {
                        name == *need
                            && !matches!(
                                state,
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
                let word = TO.blue("running  ");
                start("") + &format!("{word}  {} s", since.elapsed().as_secs())
            }
            State::Ended(end, answer) => match end {
                End::Unchanged => {
                    let said = answer.map_or(String::new(), |answer| format!("  said {answer}"));
                    start("") + &TO.grey(format!("unchanged{said}")).to_string()
                }
                End::Done(took) => {
                    let said = answer.map_or(String::new(), |answer| format!("   said {answer}"));
                    start("done       ") + &seconds(*took) + &said
                }
                End::Failed(took, _) => {
                    let word = TO.orange("failed   ");
                    start("") + &format!("{word}  {}", seconds(*took))
                }
                End::Skipped(cause) => {
                    start("") + &TO.grey(format!("skipped    needs {cause}")).to_string()
                }
                End::LeftOut(Said { choice, answer }) => {
                    let why = format!("skipped    {choice} said {answer}");
                    start("") + &TO.grey(why).to_string()
                }
                End::Stopped => start("") + &TO.grey("stopped").to_string(),
            },
        }
    }
}

/// The last line, such as `1 step done in 2.4 s, 3 unchanged`.
pub fn summary(ends: &BTreeMap<String, End>, steps: &[&str], took: std::time::Duration) -> String {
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
