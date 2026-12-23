//! Runs a whole project: every step as soon as what it needs is there, several
//! at the same time. When one fails, the branches that do not need it go on.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use crate::choice::{self, Answer, Said, State, Turn};
use crate::command::Command;
use crate::ledger::{Ledger, NewRun, Outcome, Run};
use crate::manifest::FILE;
use crate::problem::Problem;
use crate::project::{Kind, Node, Project};
use crate::recipe::{self, Data, Recipes};
use crate::run::{self, Context, Used, recipe_of};
use crate::store::Saved;

/// The most steps at the same time, so that each still gets 5% of the memory.
const MOST: usize = 16;

/// How often to report that time has passed.
const TICK: Duration = Duration::from_millis(100);

/// How a step ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// Its saved result still fits.
    Unchanged,
    Done(Duration),
    Failed(Duration, Problem),
    /// This other step failed, and it is needed, maybe through others.
    Skipped(String),
    /// This answer leads to other steps. Not a failure.
    LeftOut(Said),
    Stopped,
}

#[derive(Debug)]
pub enum Event<'a> {
    Started(&'a str),
    /// With the answer, if it is a choice.
    Ended(&'a str, &'a End, Option<Answer>),
    /// Nothing happened for a moment.
    Tick,
}

/// What came out of a run.
#[derive(Debug, Default)]
pub struct Report {
    pub ends: BTreeMap<String, End>,
    /// What the choices said that ran or did not have to.
    pub answers: BTreeMap<String, Answer>,
    /// What each step was made of. Its result is saved under the key of that.
    pub recipes: Recipes,
    /// Why the ledger is not complete, if it is not.
    pub not_recorded: Option<String>,
}

/// The part of a project that has to run.
pub struct Plan<'a> {
    /// Every node that matters, in run order, also data and merged steps.
    nodes: Vec<&'a Node>,
    /// The nodes that have to be ready before each one.
    needs: BTreeMap<&'a str, BTreeSet<&'a str>>,
    /// The same, but with everything further back.
    all_needs: BTreeMap<&'a str, BTreeSet<&'a str>>,
    project: &'a Project,
    data: &'a Data,
}

impl<'a> Plan<'a> {
    /// The steps that `targets` need, with themselves. Without targets, all.
    pub fn new(project: &'a Project, data: &'a Data, targets: &[String]) -> Self {
        let mut needs = BTreeMap::new();
        let mut all_needs: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for node in &project.nodes {
            let inputs = node.inputs.iter().map(|input| &input.node[..]);
            let after = node.after.iter().map(|after| &after.node[..]);
            let own: BTreeSet<&str> = inputs.chain(after).collect();
            let mut all = own.clone();
            for need in &own {
                all.extend(&all_needs[need]);
            }
            needs.insert(&node.name[..], own);
            all_needs.insert(&node.name[..], all);
        }
        let is_wanted = |node: &&Node| {
            let mut targets = targets.iter();
            targets.len() == 0
                || targets.any(|target| {
                    *target == node.name || all_needs[&target[..]].contains(&node.name[..])
                })
        };
        Self {
            nodes: project.nodes.iter().filter(is_wanted).collect(),
            needs,
            all_needs,
            project,
            data,
        }
    }

    /// The steps that run by themselves, in run order.
    pub fn steps(&self) -> impl Iterator<Item = &'a str> {
        self.nodes
            .iter()
            .filter(|node| self.runs(node))
            .map(|node| &node.name[..])
    }

    /// What a step waits for, as names of other steps that run.
    pub fn waits_for(&self, step: &str) -> Vec<&'a str> {
        let mut found = Vec::new();
        for need in &self.needs[step] {
            if self.is_step(need) {
                found.push(*need);
            } else {
                found.extend(self.waits_for(need));
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Whether the result of only one of these is needed, whichever runs.
    pub fn needs_one_of(&self, step: &str, needs: &[&str]) -> bool {
        let node = self.nodes.iter().find(|node| node.name == step);
        let sources = node.map(|node| node.sources()).unwrap_or_default();
        let mut sources = sources.values().filter(|sources| sources.len() > 1);
        sources.any(|sources| needs.iter().all(|need| sources.contains(need)))
    }

    fn is_step(&self, name: &str) -> bool {
        self.steps().any(|step| step == name)
    }

    fn runs(&self, node: &Node) -> bool {
        !matches!(node.kind, Kind::Data(_)) && self.data.runs_inside(&node.name).is_empty()
    }

    /// Whether data from `--in` ends up in this node.
    fn uses_given(&self, node: &str) -> bool {
        let given = &self.project.given;
        given.contains(node)
            || self.all_needs[node]
                .iter()
                .any(|need| given.contains(*need))
    }

    /// How many steps can run at the same time as this one, with itself.
    fn sharing(&self, step: &str, ended: &BTreeMap<String, End>, most: usize) -> usize {
        let others = self.steps().filter(|other| {
            *other != step
                && !ended.contains_key(*other)
                && !self.all_needs[*other].contains(step)
                && !self.all_needs[step].contains(*other)
                && !self.project.conditions.exclude(step, other)
        });
        (others.count() + 1).min(most)
    }
}

/// What a thread sends back.
struct Finished<'a> {
    node: &'a Node,
    started: SystemTime,
    took: Duration,
    result: Result<Saved, Problem>,
    used: Used,
}

/// Runs what is not up to date. `tell` hears about everything on the way.
pub fn run(
    context: &Context<'_>,
    plan: &Plan<'_>,
    ledger: &mut Ledger,
    mut tell: impl FnMut(Event<'_>),
) -> Report {
    // More would only make each of them slower. Two always fit, because many
    // steps wait for a disk or the network.
    let most = thread::available_parallelism()
        .map_or(1, usize::from)
        .clamp(2, MOST);
    let mut report = Report::default();
    let mut waiting = plan.nodes.clone();
    let mut running = 0;
    let (send, receive) = mpsc::channel();
    thread::scope(|scope| {
        loop {
            // In run order, so whatever this settles counts for the next one.
            let mut index = 0;
            while let Some(node) = waiting.get(index).copied() {
                let stopping = context.stop.load(Ordering::Relaxed);
                let Some(next) = decide(context, plan, node, &mut report, stopping) else {
                    index += 1;
                    continue;
                };
                let end = match next {
                    Next::Start(_) if running >= most => {
                        index += 1;
                        continue;
                    }
                    Next::Start(now) => {
                        let sharing = plan.sharing(&node.name, &report.ends, most);
                        let recipes = report.recipes.clone();
                        let send = send.clone();
                        let context = *context;
                        scope.spawn(move || {
                            let _ = send.send(work(&context, node, &now, &recipes, sharing));
                        });
                        running += 1;
                        tell(Event::Started(&node.name));
                        None
                    }
                    Next::Ready => None,
                    Next::End(end) => Some(end),
                };
                waiting.remove(index);
                if let Some(end) = end {
                    if end == End::Unchanged && !plan.uses_given(&node.name) {
                        let kept = ledger.use_recipe(&node.name, &report.recipes);
                        note(&mut report, kept);
                    }
                    if plan.runs(node) {
                        let answer = report.answers.get(&node.name).copied();
                        tell(Event::Ended(&node.name, &end, answer));
                    }
                    report.ends.insert(node.name.clone(), end);
                }
            }
            if running == 0 {
                break;
            }
            match receive.recv_timeout(TICK) {
                Ok(finished) => {
                    running -= 1;
                    let node = finished.node;
                    let end = record(context, plan, finished, ledger, &mut report);
                    let answer = report.answers.get(&node.name).copied();
                    tell(Event::Ended(&node.name, &end, answer));
                    report.ends.insert(node.name.clone(), end);
                }
                Err(RecvTimeoutError::Timeout) => tell(Event::Tick),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    });
    report
}

/// What happens to a node whose turn it could be.
enum Next {
    /// The node, with only those sources of its inputs that ran.
    Start(Box<Node>),
    /// There is nothing to run: it is data, or part of another step.
    Ready,
    End(End),
}

/// Returns nothing if the node has to wait. Works out its recipe if not.
fn decide(
    context: &Context<'_>,
    plan: &Plan<'_>,
    node: &Node,
    report: &mut Report,
    stopping: bool,
) -> Option<Next> {
    let runs = plan.runs(node);
    let needs = &plan.needs[&node.name[..]];
    let is_stopped = |need: &&str| report.ends.get(*need) == Some(&End::Stopped);
    if needs.iter().any(is_stopped) {
        return Some(Next::End(End::Stopped));
    }
    let state = |need: &str| match report.ends.get(need) {
        Some(End::Unchanged | End::Done(_)) => State::There,
        Some(End::LeftOut(said)) => State::LeftOut(said.clone()),
        Some(_) => State::Broken,
        // Data and merged steps have no end of their own, only a recipe.
        None if report.recipes.contains_key(need) && !plan.is_step(need) => State::There,
        None => State::Open,
    };
    let answer = |choice: &str| report.answers.get(choice).copied();
    let turn = choice::turn(context.project, node, state, answer);
    let (now, twice) = match turn {
        Turn::Wait => return None,
        Turn::LeftOut(said) => return Some(Next::End(End::LeftOut(said))),
        Turn::Broken(need) => {
            let cause = match report.ends.get(need) {
                Some(End::Skipped(cause)) => cause,
                _ => need,
            };
            return Some(Next::End(End::Skipped(cause.to_owned())));
        }
        Turn::Go(node) => (node, None),
        Turn::Twice(message) => (Box::new(node.clone()), Some(message)),
    };
    if stopping {
        return Some(Next::End(End::Stopped));
    }
    let failed = |message: String| {
        let message = format!("node `{}`: {message}", node.name);
        let problem = Problem::new(FILE, node.line, message);
        Some(Next::End(End::Failed(Duration::ZERO, problem)))
    };
    if let Some(message) = twice {
        return failed(message);
    }
    let store_error = |error| failed(format!("could not use the saved results: {error}"));
    // One that has to wait for a free place was here before.
    if !report.recipes.contains_key(&node.name) {
        let known = &report.recipes;
        match recipe::of_node(
            context.project,
            &now,
            context.data,
            context.store,
            known,
            &|_| false,
        ) {
            Ok(recipe) => report.recipes.insert(node.name.clone(), recipe),
            Err(error) => return store_error(error),
        };
    }
    if !runs {
        return Some(Next::Ready);
    }
    let recipe = match recipe_of(&report.recipes, &node.name) {
        Ok(recipe) => recipe,
        Err(message) => return failed(message),
    };
    if matches!(node.kind, Kind::Command(Command { reuse: false, .. })) {
        return Some(Next::Start(now));
    }
    let gives = &context.project.outputs[&node.name];
    match context.store.get_as(&recipe.key(), gives) {
        Ok(Some(saved)) => match choice::answer(&saved) {
            Ok(answer) => {
                let answer = answer.map(|answer| (node.name.clone(), answer));
                report.answers.extend(answer);
                Some(Next::End(End::Unchanged))
            }
            Err(message) => failed(message),
        },
        Ok(None) => Some(Next::Start(now)),
        Err(error) => store_error(error),
    }
}

/// On a thread of its own. `now` is the node as it runs this time.
fn work<'a>(
    context: &Context<'_>,
    node: &'a Node,
    now: &Node,
    recipes: &Recipes,
    sharing: usize,
) -> Finished<'a> {
    let started = SystemTime::now();
    let clock = Instant::now();
    let used = Used::default();
    let run = || run::node(context, now, recipes, sharing, &used);
    // Without this, everyone would wait for a thread that is gone.
    let result = catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| {
        let message = format!("node `{}`: Cakrawala itself made a mistake here", node.name);
        Err(Problem::new(FILE, node.line, message))
    });
    Finished {
        node,
        started,
        took: clock.elapsed(),
        result,
        used,
    }
}

fn record(
    context: &Context<'_>,
    plan: &Plan<'_>,
    finished: Finished<'_>,
    ledger: &mut Ledger,
    report: &mut Report,
) -> End {
    let name = &finished.node.name;
    let took = finished.took;
    let answered = finished.result.and_then(|saved| {
        choice::answer(&saved).map_err(|message| {
            let message = format!("node `{name}`: {message}");
            Problem::new(FILE, finished.node.line, message)
        })
    });
    let (end, outcome, message) = match answered {
        Ok(answer) => {
            let answer = answer.map(|answer| (name.clone(), answer));
            report.answers.extend(answer);
            (End::Done(took), Outcome::Done, String::new())
        }
        Err(_) if context.stop.load(Ordering::Relaxed) => {
            (End::Stopped, Outcome::Stopped, String::new())
        }
        Err(problem) => {
            let message = problem.to_string();
            (End::Failed(took, problem), Outcome::Failed, message)
        }
    };
    let recipe = report
        .recipes
        .get(name)
        .and_then(|recipe| recipe.as_ref().ok());
    let key = recipe.map(|recipe| recipe.key().to_string());
    let added = ledger.add(&NewRun {
        node: name,
        run: Run {
            key: key.unwrap_or_default(),
            started: finished.started,
            took,
            outcome,
            message,
        },
        packages: finished
            .used
            .packages
            .into_inner()
            .unwrap_or_default()
            .as_deref(),
        given: plan.uses_given(name),
        items: &finished.used.items.into_inner().unwrap_or_default(),
    });
    note(report, added);
    if outcome == Outcome::Done && !plan.uses_given(name) {
        let kept = ledger.use_recipe(name, &report.recipes);
        note(report, kept);
    }
    end
}

fn note(report: &mut Report, written: rusqlite::Result<()>) {
    if let Err(error) = written {
        report.not_recorded.get_or_insert(error.to_string());
    }
}
