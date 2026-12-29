//! Runs nodes. Knows nothing about DuckDB: anything that implements `Engine`
//! can do the work.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::approval::visible;
use crate::arguments::{self, Piece, Places};
use crate::budget::{Account, Budget};
use crate::choice::Answer;
use crate::command::{Command, Mention, OUTPUT, Part, Python, Type, parts, table_format};
use crate::complexity::{Amount, Grade, Work};
use crate::few::Few;
use crate::files::{self, Belongs, Look};
use crate::guard::Guard;
use crate::ledger::Measurement;
use crate::limits::{Limits, Over, SetBy};
use crate::manifest::FILE;
use crate::measure::{BEGAN, Load, SoFar, Spent};
use crate::piece;
use crate::problem::{Problem, line_at};
use crate::program::{self, Program, Watched};
use crate::programs::Checked;
use crate::progress::Watch;
use crate::project::{Input, Kind, Node, Project, Unsaved};
use crate::python;
use crate::reach::Reach;
use crate::recipe::{self, Data, Recipe, Recipes};
use crate::store::{Draft, RESULTS, Saved, SavedResult, Store};
use crate::trial::Cut;
use crate::undeclared::{self, Advice};
use crate::usage::Usage;

/// Something that can run SQL. Several steps may use it at the same time.
pub trait Engine: Sync {
    /// Runs the job and leaves its result in `job.output`. Setting `stop` to
    /// true ends it early.
    fn run(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure>;

    /// Runs jobs that have remote files in common, if possible in such a way
    /// that each file is fetched once. Reports every job once, as soon as it
    /// ends. They all have the same `spill` and `sharing`, which are then for
    /// all of them together. None of them has a limit for memory or disk. One that
    /// has to start again because of the others goes on with the time it has left.
    fn run_together(
        &self,
        jobs: &[Job],
        stop: &AtomicBool,
        done: &mut dyn FnMut(usize, Result<(), Failure>),
    ) {
        for (index, job) in jobs.iter().enumerate() {
            done(index, self.run(job, stop));
        }
    }

    /// Like `run`, or `run_together` if there are several. Says from time to time how
    /// long the processors worked since the last time, and which jobs ran then. An
    /// engine that cannot tell says nothing.
    fn run_and_count(
        &self,
        jobs: &[Job],
        stop: &AtomicBool,
        _: &Counting<'_>,
        done: &mut dyn FnMut(usize, Result<(), Failure>),
    ) {
        match jobs {
            [job] => done(0, self.run(job, stop)),
            jobs => self.run_together(jobs, stop, done),
        }
    }

    /// Who wants to know what programs do while they run. Only a run that is paid from a
    /// wallet has someone.
    fn counts(&self) -> Option<&dyn Counts> {
        None
    }

    /// A text that changes when the remote file does, or `None` if its server
    /// does not say.
    fn remote_version(&self, address: &str, stop: &AtomicBool) -> Result<Option<String>, Failure>;

    /// How much each of these has to do, without running any. They come in run
    /// order, and `Source::Step` means the result of an earlier one.
    fn weigh(&self, steps: &[Step], _: &AtomicBool) -> Vec<Result<Work, Failure>> {
        let unknown = || Err(Failure::new("this engine cannot tell"));
        steps.iter().map(|_| unknown()).collect()
    }
}

/// Someone who pays for what jobs do.
#[derive(Clone, Copy)]
pub struct Counting<'a> {
    /// How many processors the jobs may have together. `None` are all.
    pub few: Option<Few>,
    /// Hears which jobs ran, by their place, and what was done for them.
    pub worked: &'a (dyn Fn(&[usize], Worked) + Sync),
}

/// What the processors did for jobs since the last time that somebody looked.
#[derive(Debug, Clone, Copy, Default)]
pub struct Worked {
    pub more: Duration,
    /// How long closing the engine and clearing its memory will take, if it had to end now.
    /// That comes in any case, so it has to be left in the wallet.
    pub closing: Duration,
}

/// Hears what a program does while it does it.
pub trait Counts: Sync {
    /// How many processors they may have together. `None` are all.
    fn few(&self, step: &str) -> Option<Few>;

    /// Whether one more program may start now. If so, `gives_place_back` comes when it is gone.
    fn takes_place(&self) -> bool;

    fn gives_place_back(&self);

    /// A program has started, or has ended. These are the numbers of its groups. If nothing
    /// may go on, all of them are frozen, and whoever started them ends them.
    fn runs(&self, groups: &[u32], is_running: bool);

    /// All that the programs of this step did so far, in bytes as `preflight::paid`
    /// counts them, with loading.
    fn did(&self, step: &str, paid: f64);
}

/// The folder in a draft with code that is in no file of the project.
const CODE: &str = "code";

/// One piece of SQL and everything it may touch.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    /// The step whose own SQL this is. Nothing if we only prepare or put together
    /// something for a step.
    pub step: Option<String>,
    /// That step.
    pub helps: Option<String>,
    pub sql: String,
    pub inputs: Vec<JobInput>,
    /// Earlier steps that run as part of this query. Each comes after the ones
    /// it reads.
    pub steps: Vec<Step>,
    /// Where the result goes.
    pub output: PathBuf,
    pub format: Format,
    /// A folder for data that does not fit in memory.
    pub spill: PathBuf,
    /// How many jobs may have to share the memory of the computer.
    pub sharing: usize,
    /// The time counts from when it gets its turn.
    pub limits: Limits,
}

/// SQL without a result of its own.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    pub name: String,
    pub sql: String,
    /// The names here have nothing to do with those of other steps.
    pub inputs: Vec<JobInput>,
    /// Whether it runs by itself, so that others read its result from a file.
    #[serde(default)]
    pub is_saved: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    /// A DuckDB file with one table, `result`. It keeps every type exactly.
    DuckDb,
    /// With the column names in the first line.
    Csv,
    Parquet,
    /// The word `yes` or `no`, from one row with one column that is true or
    /// false. Anything else is a failure.
    Choice,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobInput {
    /// The table name the SQL uses.
    pub name: String,
    pub source: Source,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Source {
    /// A path or address.
    Csv(String),
    Parquet(String),
    /// The output of an earlier job.
    Saved(PathBuf),
    /// One of the `steps` of this job.
    Step(String),
    /// Many files that become one table, with their names in a column `file`.
    Many {
        folder: PathBuf,
        names: Vec<String>,
        format: Format,
    },
    /// A CSV file that we wrote, with the text columns `file` and `value`.
    Values(PathBuf),
    /// What a database sent, as in `database::Form::Csv`.
    Typed {
        file: String,
        columns: Vec<(String, String)>,
        longest: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub message: String,
    /// The byte in the SQL that caused it, if known.
    pub offset: Option<usize>,
    /// Whose SQL that is, if it is one of the `steps`.
    pub step: Option<String>,
    /// The user's login for a database is the reason, or one of its limits.
    #[serde(default)]
    pub is_login: bool,
    #[serde(default)]
    pub why: Why,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Why {
    /// Something is wrong, in the project, with its data or on this computer.
    #[default]
    Mistake,
    /// The user stopped the whole run.
    Stopped,
    /// We ended it, because it went over a limit.
    Over(Over),
    /// DuckDB could not start, ended by itself or had too little memory. That says nothing about
    /// what it was asked. Only known for what somebody looks at.
    Engine,
    /// It did not start: it is this heavy, in bytes, and the user was not asked.
    TooHeavy(Grade, u64),
}

impl Failure {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            offset: None,
            step: None,
            is_login: false,
            why: Why::Mistake,
        }
    }

    pub fn stopped() -> Self {
        Self {
            why: Why::Stopped,
            ..Self::new("stopped")
        }
    }

    pub(crate) fn too_heavy(amount: Amount) -> Self {
        let weight = crate::paid::bytes(amount.weight());
        Self {
            why: Why::TooHeavy(amount.grade(), weight),
            ..Self::new("nobody was asked about it")
        }
    }

    pub fn over(over: Over) -> Self {
        Self {
            why: Why::Over(over),
            ..Self::new(format!("{over} Its unfinished result was deleted."))
        }
    }

    /// Says more about a mistake. What we ended ourselves needs no explanation.
    #[must_use]
    pub(crate) fn told(mut self, tell: impl FnOnce(&str) -> String) -> Self {
        if self.why == Why::Mistake {
            self.message = tell(&self.message);
        }
        self
    }

    pub(crate) fn of_login(message: impl Into<String>) -> Self {
        Self {
            is_login: true,
            ..Self::new(message)
        }
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::new(message)
    }
}

/// Why a step gave no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broken {
    pub why: Why,
    /// The same for people.
    pub problem: Problem,
}

impl From<Problem> for Broken {
    fn from(problem: Problem) -> Self {
        let why = Why::Mistake;
        Self { why, problem }
    }
}

/// What every step of a run has in common.
#[derive(Clone, Copy)]
pub struct Context<'a> {
    /// Without the check for a yes, there is nothing to run.
    pub project: &'a Checked<'a>,
    /// From before the run.
    pub data: &'a Data,
    pub store: &'a Store,
    pub engine: &'a dyn Engine,
    pub stop: &'a AtomicBool,
    /// The user's own limits for each step. A project can only make them
    /// stricter.
    pub limits: Limits,
    /// What holds its programs back. It says whether there was anything.
    pub guard: &'a Guard,
}

impl<'a> Context<'a> {
    /// What a step may use, and for how long at most if that is given.
    pub(crate) fn budget_of(&self, node: &Node, most: Option<Duration>) -> Budget<'a> {
        let short = Limits::new(SetBy::Computer, most, None, None);
        let limits = self.limits_of(node).stricter(short);
        Budget::new(self.stop, limits).writes_to(self.store.root())
    }

    /// The limits that hold for a step. In a database, those of the login do too.
    pub(crate) fn limits_of(&self, node: &Node) -> Limits {
        match node.kind {
            // Its memory is that of the database.
            Kind::Remote(_) => Limits {
                memory: None,
                ..self.limits
            },
            _ => node.limits.stricter(self.limits),
        }
    }
}

/// What a step used that its result does not show. Filled in on the way, so
/// that it is also there after a failure.
#[derive(Debug, Default)]
pub struct Used {
    /// The keys of the results for single files, in a step with `for_each`.
    pub(crate) items: Mutex<Vec<String>>,
    /// The id of its Python packages.
    pub(crate) packages: Mutex<Option<String>>,
    /// How far it is. Others look at this while the step runs.
    pub(crate) watch: Arc<Watch>,
    /// How long this computer needs for 1 GB. Without it, nothing is measured.
    pub(crate) per_gb: Option<Duration>,
    /// One for each time that a program ran.
    pub(crate) measured: Mutex<Vec<Measurement>>,
    /// What the last one of them used, with what the ledger does not keep.
    pub(crate) last: Mutex<Option<Usage>>,
    /// Only if a step with `for_each` was stopped halfway.
    pub(crate) files: OnceLock<Files>,
}

/// How far a step got that runs once for each file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Files {
    /// Their results are kept for the next run.
    pub done: usize,
    pub all: usize,
}

/// Runs one node and saves its results under its recipe. The results of its
/// inputs must be saved already, except of those that run inside it. `sharing`
/// is how many steps may run at the same time as this one, with itself.
pub fn node(
    context: &Context<'_>,
    node: &Node,
    recipes: &Recipes,
    sharing: usize,
    used: &Used,
) -> Result<Saved, Broken> {
    let budget = context.budget_of(node, None);
    let account = context.engine.counts();
    let account = account.map(|counts| Account::new(counts, &node.name));
    let budget = budget.counted_by(account);
    let run = Run::new(context, node, recipes, sharing, used, &budget)?;
    let problem = |failure: Failure| run.broken(failure);
    if matches!(node.kind, Kind::Sql { .. }) {
        let query = run.query()?;
        let result = context.engine.run(&query.job, context.stop);
        return run.save_query(query, result);
    }
    let mut draft = run.begin().map_err(|message| run.problem(message))?;
    if let Kind::Remote(remote) = &node.kind {
        return run.remote(remote, draft);
    }
    let Kind::Command(command) = &node.kind else {
        return Err(run.problem("data does not need to run").into());
    };
    match &command.for_each {
        Some(input) => run.for_each(command, input, &mut draft).map_err(problem)?,
        None => {
            let given = run.given(command, None, &draft).map_err(problem)?;
            let saved = run
                .saved_inputs(None, &draft)
                .map_err(|message| run.problem(message))?;
            let load = run.load(&given, &saved, None);
            let spent = OnceLock::new();
            let ended = run.command(command, given, &saved, &draft, load, &spent);
            // Without it, everything else still works.
            let log = draft.file("log");
            let _ = program::clean(&log).and_then(|()| context.store.keep_log(&node.name, &log));
            let result = ended
                .and_then(|()| run.nothing_changed())
                .and_then(|()| Ok(run.save(draft)?));
            run.note(None, load, spent, &command.gives, result.as_ref());
            return result.map_err(problem);
        }
    }
    run.save(draft)
        .map_err(|message| run.problem(message).into())
}

/// A SQL node that is ready for the engine.
pub(crate) struct Query {
    pub job: Job,
    pub draft: Draft,
}

pub(crate) fn recipe_of<'a>(recipes: &'a Recipes, node: &str) -> Result<&'a Recipe, String> {
    match recipes.get(node) {
        Some(Ok(recipe)) => Ok(recipe),
        Some(Err(unknown)) => Err(format!("`{}`: {}", unknown.node, unknown.reason)),
        None => Err("it was added after the run started".to_owned()),
    }
}

fn all_inputs<'a>(project: &'a Project, data: &Data, node: &'a Node) -> Vec<&'a Input> {
    let mut nodes = vec![node];
    let mut inputs = Vec::new();
    let mut next = 0;
    while let Some(node) = nodes.get(next) {
        next += 1;
        for input in &node.inputs {
            inputs.push(input);
            let is_new = !nodes.iter().any(|node| node.name == input.node);
            if is_new && !data.runs_inside(&input.node).is_empty() {
                nodes.extend(project.nodes.iter().find(|node| node.name == input.node));
            }
        }
    }
    inputs
}

/// The remote files that a SQL node reads, also through steps that run inside
/// it. Leaves out those without a version: DuckDB fetches them each time anyway.
pub(crate) fn remote_files(project: &Project, data: &Data, node: &Node) -> BTreeSet<String> {
    if !matches!(node.kind, Kind::Sql { .. }) {
        return BTreeSet::new();
    }
    all_inputs(project, data, node)
        .into_iter()
        .filter(|input| {
            let recipe = data.recipe(&input.node);
            recipe.is_ok_and(|recipe| !recipe.is_unversioned())
        })
        .filter_map(|input| project.data_location(input))
        .filter(|location| recipe::is_remote(location))
        .map(str::to_owned)
        .collect()
}

/// Everything about one run of one node.
#[derive(Clone, Copy)]
pub(crate) struct Run<'a> {
    pub project: &'a Project,
    pub node: &'a Node,
    pub data: &'a Data,
    pub recipes: &'a Recipes,
    /// The one of `node`.
    pub recipe: &'a Recipe,
    pub store: &'a Store,
    pub engine: &'a dyn Engine,
    pub stop: &'a AtomicBool,
    pub sharing: usize,
    pub used: &'a Used,
    pub budget: &'a Budget<'a>,
    pub guard: &'a Guard,
    checked: &'a Checked<'a>,
    /// Only for a try: one table is cut.
    pub cut: Option<Cut<'a>>,
}

impl<'a> Run<'a> {
    pub fn new(
        context: &Context<'a>,
        node: &'a Node,
        recipes: &'a Recipes,
        sharing: usize,
        used: &'a Used,
        budget: &'a Budget<'a>,
    ) -> Result<Self, Problem> {
        let recipe = recipe_of(recipes, &node.name).map_err(|message| {
            let message = format!("node `{}`: {message}", node.name);
            Problem::new(FILE, node.line, message)
        })?;
        Ok(Self {
            project: context.project,
            node,
            data: context.data,
            recipes,
            recipe,
            store: context.store,
            engine: context.engine,
            stop: context.stop,
            sharing,
            used,
            budget,
            guard: context.guard,
            checked: context.project,
            cut: None,
        })
    }

    pub fn problem(&self, message: impl std::fmt::Display) -> Problem {
        let message = format!("node `{}`: {message}", self.node.name);
        Problem::new(FILE, self.node.line, message)
    }

    pub fn broken(&self, failure: Failure) -> Broken {
        Broken {
            why: failure.why,
            problem: self.problem(failure.message),
        }
    }

    /// Runs a job that is only a part of the work of this step.
    pub fn engine_job(&self, mut job: Job) -> Result<(), Failure> {
        job.limits = self.budget.left()?;
        job.helps = Some(self.node.name.clone());
        let ended = self.engine.run(&job, self.stop);
        ended.map_err(|failure| self.budget.explain(failure))
    }

    /// The first half of running a SQL node.
    pub fn query(&self) -> Result<Query, Broken> {
        let draft = self.begin().map_err(|message| self.problem(message))?;
        let mut steps = Vec::new();
        let inputs = self
            .sql_inputs(&mut steps)
            .map_err(|message| self.problem(message))?;
        let (kind, format) = match self.node.kind {
            Kind::Sql { choice: true, .. } => (Type::Choice, Format::Choice),
            _ => (Type::Table, Format::DuckDb),
        };
        let job = Job {
            step: Some(self.node.name.clone()),
            helps: None,
            sql: self.project.code[&self.node.name].text.clone(),
            inputs,
            steps,
            output: draft.result(OUTPUT, &kind),
            format,
            spill: draft.file("spill"),
            sharing: self.sharing,
            limits: self.budget.left().map_err(|failure| self.broken(failure))?,
        };
        Ok(Query { job, draft })
    }

    /// The second half, after the engine.
    pub fn save_query(&self, query: Query, result: Result<(), Failure>) -> Result<Saved, Broken> {
        result.map_err(|failure| self.explain(self.budget.explain(failure)))?;
        self.nothing_changed()
            .and_then(|()| Ok(self.save(query.draft)?))
            .map_err(|failure| self.broken(failure))
    }

    /// Says where in the SQL the mistake is.
    pub(crate) fn explain(&self, failure: Failure) -> Broken {
        if failure.why != Why::Mistake {
            return self.broken(failure);
        }
        // It can be in a step that runs inside this one.
        let step = failure.step.and_then(|name| self.other(&name).ok());
        let node = step.map_or(self.node, |step| step.node);
        let Kind::Sql { path, .. } = &node.kind else {
            return self.problem(failure.message).into();
        };
        let code = &self.project.code[&node.name].text;
        let line = failure.offset.map(|offset| line_at(code, offset));
        Problem::new(path, line, failure.message).into()
    }

    pub(crate) fn save(&self, draft: Draft) -> Result<Saved, String> {
        let gives = &self.project.outputs[&self.node.name];
        self.store
            .save(self.recipe, draft, gives)
            .map_err(|error| format!("could not save the result: {error}"))
    }

    /// Runs a program with `cut`, and keeps nothing but what it used.
    pub fn on_a_piece(&self, command: &Command) -> Result<(), Failure> {
        self.leave_in(command, &self.draft()?)
    }

    /// Runs a program and leaves all that it gives in the draft.
    pub fn leave_in(&self, command: &Command, draft: &Draft) -> Result<(), Failure> {
        let given = self.given(command, None, draft)?;
        let saved = self.saved_inputs(None, draft)?;
        let load = self.load(&given, &saved, None);
        let spent = OnceLock::new();
        let ended = self.command(command, given, &saved, draft, load, &spent);
        let failure = ended.as_ref().err();
        // Nobody asks what it gave.
        let nothing = Failure::stopped();
        let result = Err(failure.unwrap_or(&nothing));
        self.note(None, load, spent, &BTreeMap::new(), result);
        ended
    }

    /// How many rows a table has.
    pub fn rows_of(&self, input: &Input) -> Result<u64, Failure> {
        let draft = self.draft()?;
        let output = draft.file("rows.csv");
        self.engine_job(Job {
            step: None,
            helps: None,
            sql: format!("SELECT count(*) AS n FROM \"{}\"", input.name),
            inputs: vec![JobInput {
                name: input.name.clone(),
                source: self.table(input)?,
            }],
            steps: Vec::new(),
            output: output.clone(),
            format: Format::Csv,
            spill: draft.file("spill"),
            sharing: self.sharing,
            limits: Limits::default(),
        })?;
        let text = std::fs::read_to_string(output).unwrap_or_default();
        let rows = text.lines().nth(1).and_then(|line| line.parse().ok());
        rows.ok_or_else(|| Failure::new(format!("could not count the rows of `{}`", input.name)))
    }

    /// The same run, seen from another node.
    fn other(&self, name: &str) -> Result<Self, String> {
        let node = self.project.nodes.iter().find(|node| node.name == name);
        Ok(Self {
            node: node.ok_or_else(|| format!("there is no node `{name}`"))?,
            recipe: recipe_of(self.recipes, name)?,
            ..*self
        })
    }

    /// What the SQL of this node reads. Collects the steps that run inside it.
    fn sql_inputs(&self, steps: &mut Vec<Step>) -> Result<Vec<JobInput>, String> {
        let mut inputs = Vec::new();
        for input in &self.node.inputs {
            let name = &input.node;
            let source = if self.data.runs_inside(name).is_empty() {
                self.table(input)?
            } else {
                if !steps.iter().any(|step| step.name == *name) {
                    let inputs = self.other(name)?.sql_inputs(steps)?;
                    steps.push(Step {
                        name: name.clone(),
                        sql: self.project.code[name].text.clone(),
                        inputs,
                        is_saved: false,
                    });
                }
                Source::Step(name.clone())
            };
            inputs.push(JobInput {
                name: input.name.clone(),
                source,
            });
        }
        Ok(inputs)
    }

    /// Every input of this node and of the steps that run inside it.
    fn all_inputs(&self) -> Vec<&'a Input> {
        all_inputs(self.project, self.data, self.node)
    }

    /// A place for the results. What the last run printed is out of date now.
    fn begin(&self) -> Result<Draft, String> {
        let draft = self.draft()?;
        self.store
            .forget_log(&self.node.name)
            .map_err(|error| format!("could not write to `.cakrawala`: {error}"))?;
        Ok(draft)
    }

    pub(crate) fn draft(&self) -> Result<Draft, String> {
        self.store
            .draft()
            .map_err(|error| format!("could not write to `.cakrawala`: {error}"))
    }
    /// Prepares the settings and inputs of a command, except the input `later`.
    pub(crate) fn given(
        &self,
        command: &Command,
        later: Option<&str>,
        draft: &Draft,
    ) -> Result<Given, Failure> {
        let mut given = Given::default();
        for (setting, value) in &command.settings {
            given.set(setting, None, (&value.text).into());
        }
        self.checked
            .got_what_was_checked(&self.node.name, self.recipes, self.data)?;
        given.folder = self.checked.folder(&self.node.name, draft, self.budget)?;
        self.checked
            .is_as_in_the_recipe(&self.node.name, self.recipes, self.data)?;
        given.program = match &command.python {
            None => program::find(&given.folder, &command.run[0])?,
            Some(python) => self.install(python, &given.folder)?,
        };
        given.reach = self.reach(command, &given)?;
        // Packages are there from now on, so they do not count.
        self.budget.start();
        for input in &self.node.inputs {
            let name = &input.name;
            if later == Some(name) {
                continue;
            }
            let is_table = self.project.source(input).1.is_table();
            for (place, format) in command.formats(name).into_iter().enumerate() {
                let (path, belongs) = self.file(input, format, draft)?;
                given.may_read(&path, belongs)?;
                let is_cut = |cut: Cut<'_>| cut.is_of(input, self.project);
                if self.cut.is_some_and(is_cut) {
                    given.cut = Some(path.clone());
                }
                if is_table && place == 0 {
                    given.tables.push(path.clone());
                }
                if !command.is_mentioned(name) {
                    given.stdin = Some(path);
                    continue;
                }
                if *self.project.source(input).1 == Type::Value {
                    given.set(name, format, read_value(&path)?.into());
                } else {
                    given.reads.push(path.clone());
                    given.set(name, format, path.into());
                }
            }
        }
        Ok(given)
    }

    /// What the step may open, or `None` if nothing holds it back.
    fn reach(&self, command: &Command, given: &Given) -> Result<Option<Reach>, String> {
        if command.allow.everything {
            return Ok(None);
        }
        let Some(sandbox) = self.guard.sandbox()? else {
            if self.checked.needs_sandbox(&self.node.name)? {
                return Err(
                    "nobody was asked about this program, because there was a sandbox. Now there is none, so it was not started".to_owned(),
                );
            }
            return Ok(None);
        };
        let program = &given.program;
        // For a branch, that is the whole project around it.
        let installed = self.guard.installed(&self.project.data_folder);
        let mut reach = Reach::new(
            sandbox,
            &given.folder,
            &self.project.data_folder,
            command,
            installed,
            self.unsaved(command).is_some(),
        )?;
        reach.program(program)?;
        if command.python.is_some()
            && let Some(packages) = program.ancestors().nth(2)
        {
            reach.packages(packages)?;
        }
        Ok(Some(reach))
    }

    /// Its code and the name of that, if it is in no file.
    fn unsaved(&self, command: &Command) -> Option<(&'a String, &'a Unsaved)> {
        let python = command.python.as_ref()?;
        self.project.unsaved.get_key_value(&python.code)
    }

    /// What to add to the project file, if a program missed a file in its copy.
    fn not_copied(&self, command: &Command, copy: &Path, printed: &str) -> Option<Advice> {
        let version = self.checked.version(&self.node.name).ok()??;
        let project = self.project.folder.canonicalize().ok()?;
        let is_there = |path: &Path| {
            let path = path.strip_prefix(&project);
            path.is_ok_and(|path| version.names(path))
        };
        let printed = undeclared::without(copy, printed);
        undeclared::advice(&project, command, &is_there, &printed)
    }

    /// Makes sure the packages of a Python step are there, and returns the Python
    /// that has them.
    fn install(&self, python: &Python, from: &Path) -> Result<PathBuf, Failure> {
        let group = python.packages.as_deref();
        let packages = self.data.packages(&python.packages)?;
        let now = python::packages(self.project, from, group, &packages.home, self.stop)?;
        if now.id() != packages.id() {
            return Err(Failure::new(
                "the Python packages changed since the run started",
            ));
        }
        if let Ok(mut used) = self.used.packages.lock() {
            *used = Some(packages.id());
        }
        let place = self
            .store
            .packages(&packages.id())
            .map_err(|error| format!("could not write to `.cakrawala`: {error}"))?;
        packages.install(
            self.project,
            from,
            group,
            &place,
            &self.used.watch,
            self.stop,
        )
    }

    /// Writes down what a Python step gets, and returns the arguments that make
    /// Python run it.
    fn python(
        &self,
        python: &Python,
        command: &Command,
        given: &Given,
        draft: &Draft,
    ) -> Result<Vec<OsString>, String> {
        let text = |name: &str| {
            let found = given.texts.iter().find(|((given, _), _)| given == name);
            let text = found.and_then(|(_, text)| text.to_str());
            text.ok_or_else(|| format!("the path of `{name}` is not valid text"))
        };
        let kind_of = |kind: &Type| match kind {
            kind if kind.is_table() => "table",
            Type::Value => "value",
            Type::Choice => "choice",
            Type::Folder => "folder",
            _ => "file",
        };
        let mut inputs = BTreeMap::new();
        for input in &self.node.inputs {
            let kind = match command.for_each.as_ref() == Some(&input.name) {
                true => "file",
                false => kind_of(self.project.source(input).1),
            };
            inputs.insert(
                &input.name,
                json!({ "kind": kind, "path": text(&input.name)? }),
            );
        }
        let mut gives = BTreeMap::new();
        for (name, kind) in &command.gives {
            gives.insert(name, json!({ "kind": kind_of(kind), "path": text(name)? }));
        }
        let settings = command.settings.iter();
        let settings: BTreeMap<_, _> = settings
            .map(|(name, value)| (name, json!({ "kind": value.kind, "text": value.text })))
            .collect();
        let to_write = |error| format!("could not write to `.cakrawala`: {error}");
        // Whoever tries something gets to see it, whatever it is.
        let mut tries = serde_json::Value::Null;
        let mut code = PathBuf::from(&python.code);
        if let Some((name, unsaved)) = self.unsaved(command) {
            let folder = draft.file(CODE);
            code = folder.join(name);
            std::fs::create_dir(&folder)
                .and_then(|()| std::fs::write(&code, &unsaved.text))
                .map_err(to_write)?;
            tries = json!({ "lines": unsaved.lines, "typed": unsaved.typed });
        }
        let code = code
            .to_str()
            .ok_or("the path of the project is not valid text")?;
        let job = json!({
            "code": code,
            "tries": tries,
            "uses": command.uses,
            "inputs": inputs,
            "settings": settings,
            "gives": gives,
            "began": draft.file(BEGAN).to_str(),
        });
        let runner = draft.file("step.py");
        let place = draft.file("step.json");
        std::fs::write(&runner, python::RUNNER)
            .and_then(|()| std::fs::write(&place, job.to_string()))
            .map_err(to_write)?;
        // Without packages of the user and without writing `__pycache__`.
        Ok(vec!["-s".into(), "-B".into(), runner.into(), place.into()])
    }

    /// The arguments with everything in them. In a branch, none of them may lead out of
    /// the copy, and nobody could tell that before the values were there.
    fn fill(
        &self,
        command: &Command,
        given: &Given,
        draft: &Draft,
    ) -> Result<Vec<OsString>, String> {
        let is_path = |name: &str| {
            let mut inputs = self.node.inputs.iter().filter(|input| input.name == name);
            command.gives.contains_key(name)
                || command.for_each.as_deref() == Some(name)
                || inputs.any(|input| *self.project.source(input).1 != Type::Value)
        };
        let fill = |argument: &String| {
            let mut filled = Vec::new();
            for part in parts(argument) {
                let piece = match part {
                    Part::Text(text) => Piece::Text(text.to_owned()),
                    Part::Mention(mention) => {
                        let text = given.text(mention);
                        // A value was read as text, and so was a setting.
                        match is_path(mention.name) {
                            true => Piece::Path(text.clone()),
                            false => Piece::Text(text.to_string_lossy().into_owned()),
                        }
                    }
                };
                arguments::add(&mut filled, piece);
            }
            filled
        };
        let filled: Vec<Vec<Piece>> = command.run[1..].iter().map(fill).collect();
        if self.checked.version(&self.node.name)?.is_some() {
            let texts = given.texts.iter();
            let paths = texts.filter(|((name, _), _)| is_path(name));
            let results = draft.file(RESULTS);
            let may: Vec<&Path> = paths
                .map(|(_, path)| Path::new(path))
                .chain(given.stdin.as_deref())
                .chain(given.each.as_deref())
                .chain([results.as_path()])
                .collect();
            let places = Places::new(&given.folder, &self.project.data_folder, &may)
                .map_err(|error| format!("the project cannot be found: {error}"))?;
            for argument in &filled {
                let whole: OsString = argument.iter().map(Piece::as_text).collect();
                let shown = visible(&whole.to_string_lossy());
                // Those that Cakrawala chose are not only text.
                let is_ours = matches!(argument[..], [Piece::Path(_), ..]);
                if !is_ours {
                    arguments::refuse_far(&whole)?;
                }
                if !places.is_named_in(argument) && !places.leads_back(argument) {
                    continue;
                }
                return Err(format!(
                    "`{}` leads into the project, to something that nobody checked, so it was not started: write it as a path from the folder of the project file, or make it an input",
                    shown
                ));
            }
        }
        let text = |argument: &Vec<Piece>| argument.iter().map(Piece::as_text).collect();
        Ok(filled.iter().map(text).collect())
    }

    /// Runs the program once and leaves its results in the draft.
    pub(crate) fn command(
        &self,
        command: &Command,
        mut given: Given,
        saved: &[SavedInput<'_>],
        draft: &Draft,
        load: Load,
        spent: &OnceLock<Spent>,
    ) -> Result<(), Failure> {
        let name = command.name();
        for (output, kind) in &command.gives {
            let path = draft.result(output, kind);
            if *kind == Type::Folder {
                std::fs::create_dir(&path)
                    .map_err(|error| format!("could not make a folder: {error}"))?;
            }
            given.set(output, None, path.into());
        }
        let (mut arguments, mut environment) = match &command.python {
            None => (self.fill(command, &given, draft)?, Vec::new()),
            Some(python) => {
                let environment = python::STEP_ENVIRONMENT.iter();
                (
                    self.python(python, command, &given, draft)?,
                    environment
                        .map(|(name, value)| (*name, (*value).into()))
                        .collect(),
                )
            }
        };
        let printed = command
            .gives
            .iter()
            .find(|(output, _)| !command.is_mentioned(output))
            .map(|(output, kind)| draft.result(output, kind));
        let home = draft.file("home");
        std::fs::create_dir(&home).map_err(|error| format!("could not make a folder: {error}"))?;
        let mut cache = None;
        if let Some(reach) = &mut given.reach {
            if command.python.is_some() {
                reach.input(&draft.file("step.py"), Belongs::ToStore)?;
                reach.input(&draft.file("step.json"), Belongs::ToStore)?;
                if let Some((name, _)) = self.unsaved(command) {
                    reach.code(&draft.file(CODE).join(name))?;
                }
            }
            let results = draft.file(RESULTS);
            let memory = self.budget.memory();
            cache = self
                .guard
                .cache(self.project, &self.node.name, &command.allow);
            let start = reach.start(
                &given.program,
                &arguments,
                &results,
                &home,
                cache.as_ref().map(|cache| cache.folder.as_path()),
                memory,
            )?;
            given.program = start.program;
            arguments = start.arguments;
            environment.extend(start.environment);
        }
        let usage = OnceLock::new();
        let began = command.python.is_some().then(|| draft.file(BEGAN));
        let ended = Program {
            path: &given.program,
            arguments: &arguments,
            folder: &given.folder,
            environment: &environment,
            has_network: given.reach.is_none() || command.allow.network,
            stdin: given.stdin.as_deref(),
            stdout: printed.as_deref(),
            log: &draft.file("log"),
            cache: cache.as_ref().map(|cache| cache.folder.as_path()),
            // With several at the same time, only the files are counted.
            watched: command.for_each.is_none().then(|| Watched {
                watch: &self.used.watch,
                inputs: &given.reads,
                is_uv: false,
            }),
            usage: self.used.per_gb.map(|_| &usage),
            so_far: self.used.per_gb.map(|per_gb| SoFar::new(load, per_gb)),
        }
        .run(self.budget)
        .map_err(|failure| {
            let reach = given.reach.as_ref();
            failure.told(|message| {
                let printed = program::last_words(&draft.file("log")).unwrap_or_default();
                let advice = self.not_copied(command, &given.folder, &printed);
                let advice = advice.or_else(|| reach.and_then(|reach| reach.advice(&printed)));
                let Some(advice) = advice else {
                    return format!("`{name}`: {message}");
                };
                // It is a guess, so what the program said itself has to be there too.
                let message = match (advice.is_reason, message.split_once('\n')) {
                    // The rest is in its log.
                    (true, Some((how, lines))) => {
                        let last = lines.lines().last().unwrap_or_default();
                        format!("{how}\n{last}")
                    }
                    _ => message.to_owned(),
                };
                format!("`{name}`: {message}\n{}", advice.text)
            })
        });
        if let Some(usage) = usage.into_inner() {
            let _ = spent.set(Spent::new(usage, began.as_deref()));
        }
        // Otherwise what was too much would stay there for good.
        let is_full = |failure: &Failure| matches!(failure.why, Why::Over(Over::Disk(_)));
        if let (Some(cache), true) = (&cache, ended.as_ref().is_err_and(is_full)) {
            let _ = crate::store::remove(&cache.folder);
        }
        // Also after a failure, because the damage is done either way.
        let damaged = self.discard_changed(saved)?;
        match (ended, damaged) {
            (Ok(()), None) => {}
            (Ok(()), Some(input)) => {
                return Err(Failure::new(format!(
                    "`{name}` changed its input `{input}`, so the result was not saved; let it work on a copy"
                )));
            }
            // Otherwise nobody would know why the step that made it runs again.
            (Err(mut failure), Some(input)) if failure.why != Why::Stopped => {
                failure.message +=
                    &format!("\n`{name}` changed its input `{input}`; let it work on a copy");
                return Err(failure);
            }
            (Err(failure), _) => return Err(failure),
        }

        for (output, kind) in &command.gives {
            let path = draft.result(output, kind);
            let checked = match files::size(&path, kind) {
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    Err(format!("`{name}` ended without writing `{{{output}}}`"))
                }
                Err(error) => Err(format!("the result `{output}` cannot be used: {error}")),
                Ok(_) if *kind == Type::Value => read_value(&path).map(|_| ()),
                Ok(_) if *kind == Type::Choice => settle_answer(&path),
                Ok(_) => Ok(()),
            };
            checked?;
        }
        Ok(())
    }

    /// The saved results this step reads, and how they look now. Leaves out the
    /// input `except`. Of what was handed out as a copy, that is the copy.
    pub(crate) fn saved_inputs(
        &self,
        except: Option<&str>,
        draft: &Draft,
    ) -> Result<Vec<SavedInput<'_>>, String> {
        let is_saved = |input: &&Input| {
            self.project.data_location(input).is_none() && except != Some(&input.name)
        };
        let inputs = self.node.inputs.iter().filter(is_saved);
        inputs
            .map(|input| {
                let mut saved = self.saved(input)?;
                saved.path = draft.handed_out(&input.name, &saved.path);
                let look = files::look(&saved.path, Belongs::ToStore)
                    .map_err(|error| format!("could not read `{}`: {error}", input.name))?;
                Ok((&input.name[..], saved, look))
            })
            .collect()
    }

    /// Deletes the results that do not look the same any more, so that the
    /// steps that made them run again. Returns the name of one, if any.
    pub(crate) fn discard_changed<'n>(
        &self,
        before: &[SavedInput<'n>],
    ) -> Result<Option<&'n str>, String> {
        let mut changed = None;
        for (name, saved, look) in before {
            if files::look(&saved.path, Belongs::ToStore).is_ok_and(|now| look.is_untouched(&now)) {
                continue;
            }
            self.store
                .discard(saved)
                .map_err(|error| format!("could not delete the damaged `{name}`: {error}"))?;
            changed = Some(*name);
        }
        Ok(changed)
    }

    /// An input as something SQL can read.
    fn table(&self, input: &Input) -> Result<Source, String> {
        let (path, format) = match self.project.data_location(input) {
            Some(location) if recipe::is_remote(location) => {
                (location.to_owned(), recipe::format_of(location))
            }
            Some(location) => {
                let path = self.local(location)?.to_string_lossy().into_owned();
                (path, recipe::format_of(location))
            }
            None => {
                let saved = self.saved(input)?;
                match saved.kind {
                    Type::File(ending) => (saved.path.to_string_lossy().into_owned(), ending),
                    _ => return Ok(Source::Saved(saved.path)),
                }
            }
        };
        Ok(match &format[..] {
            "csv" => Source::Csv(path),
            _ => Source::Parquet(path),
        })
    }

    /// An input as a file or folder that a program can open. A table is written
    /// out as CSV, unless the step asks for another format. Also says whose it is.
    fn file(
        &self,
        input: &Input,
        format: Option<&str>,
        draft: &Draft,
    ) -> Result<(PathBuf, Belongs), Failure> {
        let kind = self.project.source(input).1;
        let ending = table_format(format);
        let cut = self.cut.filter(|cut| cut.is_of(input, self.project));
        let is_remote = self
            .project
            .data_location(input)
            .is_some_and(recipe::is_remote);
        let is_other = is_remote || *kind != Type::File(ending.to_owned());
        if kind.is_table() && (is_other || cut.is_some()) {
            let output = draft.converted(&input.name, ending);
            // A real run hands over the file as it is, so a piece has the same text. What
            // cannot be cut like that, such as a compressed file or Parquet, DuckDB writes
            // anew: the same rows, but maybe with other quotes or another separator.
            if let Some(cut) = cut.filter(|_| !is_other && ending == "csv")
                && self.piece(input, cut.rows, &output)?
            {
                return Ok((output, Belongs::ToStore));
            }
            let job = Job {
                step: None,
                helps: None,
                sql: match cut {
                    Some(Cut { rows, .. }) => format!("FROM \"{}\" LIMIT {rows}", input.name),
                    None => format!("FROM \"{}\"", input.name),
                },
                inputs: vec![JobInput {
                    name: input.name.clone(),
                    source: self.table(input)?,
                }],
                steps: Vec::new(),
                output: output.clone(),
                format: match ending {
                    "csv" => Format::Csv,
                    _ => Format::Parquet,
                },
                spill: draft.file("spill"),
                sharing: self.sharing,
                limits: Limits::default(),
            };
            let written = self.engine_job(job);
            let name = &input.name;
            written.map_err(|failure| {
                failure.told(|message| format!("could not write `{name}` as `{ending}`: {message}"))
            })?;
            self.budget.wrote(&output)?;
            return Ok((output, Belongs::ToStore));
        }
        match self.project.data_location(input) {
            Some(location) => Ok((self.local(location)?, self.owner(input))),
            None => Ok((self.handed(input, draft)?.path, Belongs::ToStore)),
        }
    }

    /// Writes the first rows of a CSV file as they are there. False if that is no text.
    fn piece(&self, input: &Input, rows: u64, output: &Path) -> Result<bool, Failure> {
        let whole = match self.project.data_location(input) {
            Some(location) => self.local(location)?,
            None => self.saved(input)?.path,
        };
        let heed = &mut |_| {
            self.budget
                .check()
                .map_err(|why| io::Error::other(why.message))
        };
        let is_cut = piece::cut(&whole, output, rows, heed);
        self.budget.check()?;
        let name = &input.name;
        let is_cut = is_cut.map_err(|error| format!("could not cut `{name}`: {error}"))?;
        if is_cut {
            self.budget.wrote(output)?;
        }
        Ok(is_cut)
    }

    /// Whose the data of a data node is.
    pub(crate) fn owner(&self, input: &Input) -> Belongs {
        match self.project.piped.contains(&input.node) {
            true => Belongs::ToStore,
            false => Belongs::ToUser,
        }
    }

    /// Programs work in other folders, so the path has to be complete.
    pub(crate) fn local(&self, location: &str) -> Result<PathBuf, String> {
        let path = self.project.folder.join(location.trim_end_matches('/'));
        std::path::absolute(path).map_err(|error| format!("could not find `{location}`: {error}"))
    }

    pub(crate) fn saved(&self, input: &Input) -> Result<SavedResult, String> {
        let name = &input.name;
        let saved = self
            .recipe
            .input_key(name)
            .map(|key| self.store.get(&key))
            .transpose()
            .map_err(|error| format!("could not read the result of `{name}`: {error}"))?
            .flatten();
        let output = self.project.source(input).0;
        let mut result = saved
            .and_then(|mut saved| saved.results.remove(output))
            .ok_or_else(|| format!("its input `{name}` has no saved result"))?;
        result.path = std::path::absolute(&result.path).map_err(|error| error.to_string())?;
        Ok(result)
    }

    /// The same, where a program may have it.
    pub(crate) fn handed(&self, input: &Input, draft: &Draft) -> Result<SavedResult, String> {
        let mut saved = self.saved(input)?;
        saved.path = draft
            .hand_out(&input.name, &saved.path)
            .map_err(|error| format!("could not copy `{}`: {error}", input.name))?;
        Ok(saved)
    }

    /// A file that changed while it was being read may be half old and half new.
    fn nothing_changed(&self) -> Result<(), Failure> {
        self.data_is_as_in_the_recipe(|_| true)?;
        Ok(self.files_are_as_in_the_recipe()?)
    }

    /// Reads the data again, as far as its location is one to `check`.
    pub(crate) fn data_is_as_in_the_recipe(&self, check: fn(&str) -> bool) -> Result<(), Failure> {
        let folder = &self.project.folder;
        let mut checked = Vec::new();
        for input in self.all_inputs() {
            let Some(location) = self.project.data_location(input) else {
                continue;
            };
            if !check(location) || checked.contains(&&input.node) {
                continue;
            }
            checked.push(&input.node);
            let before = self.data.found(&input.node)?;
            if before.recipe.is_unversioned() {
                continue;
            }
            let now = recipe::data_file(
                folder,
                location,
                self.store,
                self.engine,
                self.stop,
                &mut |_| {},
            )?;
            // The step may have read something else, even if all is as before again.
            let doubt = match &before.look {
                _ if now.recipe != before.recipe => Some(""),
                None => None,
                Some(look) => {
                    let path = self.local(location)?;
                    match self.store.look_again(&path, Belongs::ToUser, look) {
                        Ok(now) => look.first_touched(&now).map(|_| look.doubt(&now)),
                        // One that is gone is touched too.
                        Err(_) => Some(""),
                    }
                }
            };
            if let Some(doubt) = doubt {
                return Err(Failure::new(format!(
                    "the data of `{}` changed during the run, so the result was not saved{doubt}",
                    input.node
                )));
            }
        }
        Ok(())
    }

    /// The project files a command uses, such as its script.
    pub(crate) fn files_are_as_in_the_recipe(&self) -> Result<(), String> {
        if let Kind::Command(command) = &self.node.kind {
            for (path, hash) in
                recipe::command_files(&self.project.folder, command, &mut |_| Ok(()))?
            {
                if self.recipe.parts().get(&format!("file {path}")) != Some(&hash) {
                    return Err(format!(
                        "`{path}` changed during the run, so the result was not saved; a step can write only to its own results"
                    ));
                }
            }
        }
        Ok(())
    }
}

/// The name of an input, the saved result behind it, and how that looked.
pub(crate) type SavedInput<'a> = (&'a str, SavedResult, Look);

/// What the arguments of a command stand for.
#[derive(Clone, Default)]
pub(crate) struct Given {
    /// By name and format.
    texts: BTreeMap<(String, Option<String>), OsString>,
    /// Where to start it.
    folder: PathBuf,
    /// The path of what to start.
    program: PathBuf,
    pub stdin: Option<PathBuf>,
    /// The whole folder, if this is for one file of it.
    pub each: Option<PathBuf>,
    /// The paths among the texts that are inputs.
    reads: Vec<PathBuf>,
    /// `None` without a sandbox.
    reach: Option<Reach>,
    /// The inputs that are tables, each once.
    pub tables: Vec<PathBuf>,
    /// The one with only a part of the rows.
    pub cut: Option<PathBuf>,
}

impl Given {
    pub fn set(&mut self, name: &str, format: Option<&str>, text: OsString) {
        let key = (name.to_owned(), format.map(str::to_owned));
        self.texts.insert(key, text);
    }

    /// Lets the step open an input.
    pub fn may_read(&mut self, path: &Path, belongs: Belongs) -> Result<(), String> {
        match &mut self.reach {
            Some(reach) => reach.input(path, belongs),
            None => Ok(()),
        }
    }

    fn text(&self, mention: Mention<'_>) -> &OsString {
        &self.texts[&(mention.name.to_owned(), mention.format.map(str::to_owned))]
    }
}

/// More bytes than anyone needs for `yes` or `no`.
const LONGEST_ANSWER: u64 = 1000;
/// How many letters of a wrong answer to show.
const LONGEST_SHOWN: usize = 100;

/// Makes sure that a program answered, and leaves only the word in the file.
fn settle_answer(path: &Path) -> Result<(), String> {
    let problem = |error| format!("could not read the answer: {error}");
    let mut start = Vec::new();
    let read = std::fs::File::open(path)
        .and_then(|file| file.take(LONGEST_ANSWER).read_to_end(&mut start))
        .map_err(problem)?;
    let text = String::from_utf8_lossy(&start);
    let word = text.trim_start_matches('\u{feff}').trim();
    // What comes after so much could be anything.
    let is_whole = (read as u64) < LONGEST_ANSWER;
    let answer = Answer::parse(word).filter(|_| is_whole).ok_or_else(|| {
        let gave = match word.lines().next().map(str::trim) {
            None if is_whole => "nothing".to_owned(),
            None => "a lot of empty space".to_owned(),
            Some(line) => match line.split_whitespace().next().and_then(Answer::parse) {
                Some(answer) => format!("more than the word `{answer}`"),
                None => match start_of_answer(&start, is_whole) {
                    shown if shown.is_empty() => "a long text".to_owned(),
                    shown => format!("`{}`", visible(&shown)),
                },
            },
        };
        format!("a choice has to answer `yes` or `no`, and this gave {gave}")
    })?;
    // A new file, because the old one can have a second name outside.
    std::fs::remove_file(path)
        .and_then(|()| std::fs::write(path, answer.to_string()))
        .map_err(problem)
}

/// The first line of what a program gave as its answer, for an error message. Without
/// the passwords that it got from us.
fn start_of_answer(answer: &[u8], is_whole: bool) -> String {
    let end = match is_whole {
        true => answer.len(),
        // The last word can be the first half of a password, which nobody would
        // recognise.
        false => {
            let last = answer.iter().rposition(u8::is_ascii_whitespace);
            last.unwrap_or(0)
        }
    };
    let text = program::secrets().hide_bytes(&answer[..end]);
    let text = String::from_utf8_lossy(&text);
    let text = text.trim_start_matches('\u{feff}').trim();
    let line = text.lines().next().unwrap_or_default().trim();
    match line.char_indices().nth(LONGEST_SHOWN) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line.to_owned(),
    }
}

/// The text of a value, without the line end that most programs print.
pub(crate) fn read_value(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("could not read a value: {error}"))?;
    let text = String::from_utf8(bytes).map_err(|_| "a value has to be text".to_owned())?;
    let value = text.trim_end_matches(['\r', '\n']);
    if value.contains(['\r', '\n', '\0']) || value.is_empty() {
        return Err("a value has to be one line of text".to_owned());
    }
    Ok(value.to_owned())
}
