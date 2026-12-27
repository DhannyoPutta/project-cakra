//! Collects what the complexity score is worked out from, for a whole project.
//! Runs nothing.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::approval::Approved;
use crate::choice::Answer;
use crate::command::Type;
use crate::complexity::{Amount, Grade, Growth, Load, Starting, Work, longest_chain};
use crate::guess::{Heavy, Untold};
use crate::merge::Repeats;
use crate::problem::{Problem, line_at};
use crate::project::{Input, Kind, Node, Project};
use crate::recipe::{Key, Recipes, format_of, is_remote};
use crate::run::{Engine, Failure, JobInput, Source, Step};
use crate::status::Standing;
use crate::store::Store;

mod coded;
mod learned;
mod remote;

pub use learned::Lessons;
use learned::Past;
pub use learned::weight;
pub(crate) use learned::{paid, work};

/// The Python steps that cannot work as they are, in run order. Only reads their code,
/// and starts nothing.
pub fn mistakes(project: &Project) -> Vec<(&str, Untold)> {
    coded::mistakes(project)
}

/// Why nobody can say yet how heavy a step is.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unknown {
    /// Nobody read the code of a Python step, or it says nothing about all runs together.
    Python,
    /// Its Python code does not tell, with the reason.
    Untold(Untold),
    /// Its code tells how the work grows, but nobody knows how much data it gets.
    Unseen(Growth),
    /// Neither does a program.
    Program,
    /// It was known, and this heavy, until something about the step changed.
    Changed(What, Grade),
    /// It reads data from the web, and nobody has allowed to look there.
    Web,
    /// It reads a file outside the project, which needs the approval of D10.
    Outside,
    /// It asks a database, and nobody has allowed that yet.
    Database,
    /// Its database does not say how much there is to read.
    Silent,
    /// An input is a result that is not there yet, and its size is not known.
    Input,
    /// Its SQL does not work, or its data cannot be read. With the file and line, if
    /// that is known.
    Broken(String),
}

/// What changed about a program since its last run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum What {
    Code,
    Settings,
    Packages,
    /// Something else, or several of them.
    Several,
}

/// A step that would not start, because its database would read too much.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TooMuch<'a> {
    pub connection: &'a str,
    pub bytes: f64,
    /// What the user allows for each step, in bytes.
    pub limit: u64,
}

/// How much every step of a project has to do, from the start.
pub struct Preflight<'a> {
    project: &'a Project,
    /// Each step with its work, in run order. Nothing in it is a guess from Python code, so
    /// this is what a wallet counts with. See `with_guesses`. The work of a step inside
    /// others is what all of them do of it together.
    pub steps: Vec<(&'a str, Result<Work, Unknown>)>,
    /// What Python code says about its steps, in the place of what is in `steps`.
    coded: BTreeMap<&'a str, Result<Work, Unknown>>,
    /// The lines that make a step grow faster than its data.
    pub heavy: BTreeMap<&'a str, Heavy>,
    /// The data that goes into Python steps whose weight is not known.
    pub goes_in: BTreeMap<&'a str, Work>,
    /// The work of a step inside others as if it ran by itself, and how often each of them
    /// repeats it.
    inside: BTreeMap<String, (Work, Vec<(String, Repeats)>)>,
    /// The steps that would not start.
    pub too_much: BTreeMap<&'a str, TooMuch<'a>>,
    /// The files of each step with `for_each` that is known from before, and what starting
    /// Python for each of them takes. Without steps that always run for all.
    files: BTreeMap<&'a str, Vec<(Key, Starting)>>,
}

impl<'a> Preflight<'a> {
    /// For a project of which nobody asks how heavy it is.
    pub fn without_steps(project: &'a Project) -> Self {
        Self {
            project,
            steps: Vec::new(),
            coded: BTreeMap::new(),
            heavy: BTreeMap::new(),
            goes_in: BTreeMap::new(),
            inside: BTreeMap::new(),
            too_much: BTreeMap::new(),
            files: BTreeMap::new(),
        }
    }
}

/// What is known from earlier runs. Looking it up needs the approval of D10.
#[derive(Clone, Copy)]
pub struct Before<'a> {
    pub recipes: &'a Recipes,
    pub store: &'a Store,
    /// To judge steps whose code does not tell by their last run.
    pub lessons: Option<Lessons<'a>>,
}

/// Two inputs with two sources each give four ways to run.
const MOST_WAYS: usize = 16;

/// With more open choices than this, trying every answer takes too long.
const MOST_OPEN: usize = 10;

/// Looks at the sizes of all data, and at the plan of every query. Without
/// approval, it stays inside the project folder. With `web`, it asks for the
/// size of files on the web too.
pub fn look<'a>(
    project: &'a Project,
    approved: Option<&Approved>,
    web: bool,
    before: Option<Before<'_>>,
    engine: &dyn Engine,
    stop: &AtomicBool,
) -> Preflight<'a> {
    let nodes = project.nodes.iter();
    let steps = nodes.filter(|node| !matches!(node.kind, Kind::Data(_)));
    let look = Look {
        project,
        is_approved: approved.is_some(),
        is_web_allowed: approved.is_some() && web,
        before,
    };
    let mut pasts: BTreeMap<&str, Past> = BTreeMap::new();
    // Those that the engine is asked about, and whose they are. Then the tables that go
    // into programs, by the name of the question.
    let mut asked: Vec<(&str, Step)> = Vec::new();
    let mut tables: BTreeMap<String, Step> = BTreeMap::new();
    let mut unknown: BTreeMap<&str, Unknown> = BTreeMap::new();
    let (mut remote, too_much) = match approved {
        Some(_) => remote::look(project, stop),
        None => Default::default(),
    };
    for node in steps.clone() {
        if matches!(node.kind, Kind::Remote(_)) {
            unknown.insert(&node.name, Unknown::Database);
            continue;
        }
        let ways = ways(node);
        let ways = ways.iter().map(|node| look.step(node, &unknown));
        match ways.collect::<Result<Vec<_>, _>>() {
            Ok(ways) => asked.extend(ways.into_iter().map(|step| (&node.name[..], step))),
            Err(reason) => {
                let is_python = reason == Unknown::Python;
                let past = look.past(node, &unknown, reason);
                if is_python {
                    let inputs = node.inputs.iter();
                    let questions = inputs.filter_map(|input| look.table(node, input, &unknown));
                    tables.extend(questions.map(|step| (step.name.clone(), step)));
                }
                let reason = match past {
                    Ok((past, questions)) => {
                        tables.extend(questions.into_iter().map(|step| (step.name.clone(), step)));
                        pasts.insert(&node.name, past);
                        // Its result is not there for others.
                        Unknown::Program
                    }
                    Err(reason) => reason,
                };
                unknown.insert(&node.name, reason);
            }
        }
    }

    let questions = asked.iter().map(|(_, step)| step);
    let questions: Vec<Step> = questions.chain(tables.values()).cloned().collect();
    let mut answers = match questions.is_empty() {
        true => Vec::new(),
        false => engine.weigh(&questions, stop),
    };
    let rest = answers.split_off(asked.len().min(answers.len()));
    let tables = tables.into_keys().zip(rest);
    let tables: BTreeMap<String, Work> = tables
        .filter_map(|(name, answer)| Some((name, answer.ok()?)))
        .collect();
    let mut repeats = project.repeats();
    let mut inside = BTreeMap::new();
    let mut known: BTreeMap<&str, Work> = BTreeMap::new();
    for ((name, step), answer) in asked.iter().zip(answers) {
        match answer {
            Ok(work) => {
                // Such a step has only one way to run.
                let work = match repeats.remove(*name) {
                    None => work,
                    Some(ends) => {
                        let all = repeated(&work, &ends, &|_| true);
                        inside.insert((*name).to_owned(), (work, ends));
                        all
                    }
                };
                let weight = |work: &Work| work.amount().weight();
                // Of several ways to run, the heaviest counts.
                let is_more = |old: &Work| weight(old) < weight(&work);
                if known.get(name).is_none_or(is_more) {
                    known.insert(name, work);
                }
            }
            Err(failure) => {
                let needs_unknown = step.inputs.iter().any(|input| {
                    matches!(&input.source, Source::Step(step) if unknown.contains_key(&step[..]))
                });
                let reason = match needs_unknown {
                    true => Unknown::Input,
                    false => Unknown::Broken(placed(project, name, failure)),
                };
                unknown.insert(name, reason);
            }
        }
    }
    let steps = steps.map(|node| {
        let name = &node.name[..];
        if let Some(work) = remote.remove(name) {
            return (name, work);
        }
        if let Some(past) = pasts.get(name) {
            return (name, Ok(past.judge(&tables)));
        }
        let work = match (unknown.remove(name), known.remove(name)) {
            (None, Some(work)) => Ok(work),
            (Some(reason), _) => Err(reason),
            (None, None) => Err(Unknown::Broken("DuckDB gave no answer".to_owned())),
        };
        (name, work)
    });
    let steps: Vec<_> = steps.collect();
    let coded::Coded {
        steps: coded,
        heavy,
        goes_in,
    } = coded::read(&look, &steps, &tables);
    let files = pasts.into_iter().map(|(name, past)| (name, past.files));
    Preflight {
        project,
        steps,
        coded,
        heavy,
        goes_in,
        inside,
        too_much,
        files: files.filter(|(_, files)| !files.is_empty()).collect(),
    }
}

/// The work of a step inside others, for those of them that count.
pub(crate) fn repeated(
    work: &Work,
    ends: &[(String, Repeats)],
    counts: &dyn Fn(&str) -> bool,
) -> Work {
    let counted = ends.iter().filter(|(end, _)| counts(end));
    let (copies, plans) = counted.fold((0.0, 0.0), |(copies, plans), (_, one)| {
        (copies + one.copies, plans + one.plans)
    });
    work.clone()
        .inside_others(copies, plans / Repeats::ALONE.plans)
}

/// The message about a mistake, with the file and the line if they are known.
pub(crate) fn placed(project: &Project, node: &str, failure: Failure) -> String {
    let step = failure.step.as_deref().unwrap_or(node);
    let found = project.nodes.iter().find(|node| node.name == step);
    let code = found.and_then(|node| match &node.kind {
        Kind::Sql { path, .. } => Some((path, &project.code.get(step)?.text)),
        Kind::Remote(remote) => Some((&remote.path, &project.remote_code.get(step)?.text)),
        _ => None,
    });
    match (code, failure.offset) {
        (Some((path, code)), Some(offset)) => {
            let line = line_at(code, offset);
            Problem::new(path, line, failure.message).to_string()
        }
        _ => failure.message,
    }
}

/// The node once for each choice of sources, with one for every input.
fn ways(node: &Node) -> Vec<Node> {
    let mut ways: Vec<Vec<Input>> = vec![Vec::new()];
    for name in node.sources().keys() {
        let sources = node.inputs.iter().filter(|input| input.name == *name);
        let sources: Vec<&Input> = sources.collect();
        let longer = |way: Vec<Input>| {
            let add = |input: &&Input| [&way[..], &[(*input).clone()]].concat();
            sources.iter().map(add).collect::<Vec<_>>()
        };
        ways = ways.into_iter().flat_map(longer).take(MOST_WAYS).collect();
    }
    let ways = ways.into_iter().map(|inputs| Node {
        inputs,
        ..node.clone()
    });
    ways.collect()
}

struct Look<'a> {
    project: &'a Project,
    is_approved: bool,
    is_web_allowed: bool,
    before: Option<Before<'a>>,
}

impl Look<'_> {
    /// What to ask the engine about a step that has one source for each input.
    fn step(&self, node: &Node, unknown: &BTreeMap<&str, Unknown>) -> Result<Step, Unknown> {
        match &node.kind {
            Kind::Sql { .. } => {}
            Kind::Command(command) if command.python.is_some() => return Err(Unknown::Python),
            Kind::Remote(_) => return Err(Unknown::Silent),
            _ => return Err(Unknown::Program),
        }
        let inputs = node.inputs.iter().map(|input| {
            Ok(JobInput {
                name: input.name.clone(),
                source: self.source(input, unknown)?,
            })
        });
        Ok(Step {
            name: node.name.clone(),
            sql: self.project.code[&node.name].text.clone(),
            inputs: inputs.collect::<Result<_, _>>()?,
            is_saved: self.project.runs_inside(&node.name).is_empty(),
        })
    }

    /// What the last run of a step says about it, if its code does not tell.
    fn past(
        &self,
        node: &Node,
        unknown: &BTreeMap<&str, Unknown>,
        reason: Unknown,
    ) -> Result<(Past, Vec<Step>), Unknown> {
        match self.before.and_then(|before| before.lessons) {
            Some(lessons) if matches!(node.kind, Kind::Command(_)) => {
                Past::find(self, lessons, node, unknown, reason)
            }
            _ => Err(reason),
        }
    }

    /// The question how large a table is that goes into a program. Nothing if it is no
    /// table, or nobody can say it.
    fn table(&self, node: &Node, input: &Input, unknown: &BTreeMap<&str, Unknown>) -> Option<Step> {
        self.project.source(input).1.is_table().then_some(())?;
        Some(Step {
            name: question(node, input),
            sql: "FROM input".to_owned(),
            inputs: vec![JobInput {
                name: "input".to_owned(),
                source: self.source(input, unknown).ok()?,
            }],
            is_saved: false,
        })
    }

    /// Whether anyone may look at a file or folder with data. The project folder is always
    /// open.
    fn may_look(&self, input: &Input, location: &str) -> Result<PathBuf, Unknown> {
        let broken = |error: std::io::Error| Unknown::Broken(error.to_string());
        let path = self.project.data_folder.join(location);
        let is_given = self.project.given.contains(&input.node);
        if !self.is_approved
            && !is_given
            && !self
                .project
                .scout
                .outside(&path, &self.project.data_folder)
                .map_err(broken)?
                .is_empty()
        {
            return Err(Unknown::Outside);
        }
        std::path::absolute(path).map_err(broken)
    }

    fn source(&self, input: &Input, unknown: &BTreeMap<&str, Unknown>) -> Result<Source, Unknown> {
        let broken = |error: std::io::Error| Unknown::Broken(error.to_string());
        if let Some(location) = self.project.data_location(input) {
            if is_remote(location) {
                return match (self.is_web_allowed, &format_of(location)[..]) {
                    (false, _) => Err(Unknown::Web),
                    (true, "csv") => Ok(Source::Csv(location.to_owned())),
                    (true, _) => Ok(Source::Parquet(location.to_owned())),
                };
            }
            let path = self.may_look(input, location)?;
            return Ok(file(&path, &format_of(location)));
        }
        if let Some((path, kind)) = self.saved(input).map_err(broken)? {
            return Ok(match kind {
                Type::File(ending) => file(&path, &ending),
                _ => Source::Saved(path),
            });
        }
        match self.project.code.contains_key(&input.node) {
            true if !unknown.contains_key(&input.node[..]) => Ok(Source::Step(input.node.clone())),
            _ => Err(Unknown::Input),
        }
    }

    /// The result of the last run, if it still counts.
    fn saved(&self, input: &Input) -> std::io::Result<Option<(PathBuf, Type)>> {
        let Some(Before { recipes, store, .. }) = self.before else {
            return Ok(None);
        };
        let Some(Ok(recipe)) = recipes.get(&input.node) else {
            return Ok(None);
        };
        let saved = store.get_as(&recipe.key(), &self.project.outputs[&input.node])?;
        let output = self.project.source(input).0;
        let result = saved.and_then(|mut saved| saved.results.remove(output));
        Ok(result.map(|result| (result.path, result.kind)))
    }
}

/// The name of the question about one table. The spaces keep it apart from the names of
/// steps. A step can read the same table twice, and an input can have several sources.
fn question(node: &Node, input: &Input) -> String {
    format!("{} {} {}", node.name, input.name, input.node)
}

fn file(path: &Path, format: &str) -> Source {
    let path = path.to_string_lossy().into_owned();
    match format {
        "csv" => Source::Csv(path),
        _ => Source::Parquet(path),
    }
}

impl<'a> Preflight<'a> {
    /// The same with what the code of Python steps says. That is for people and agents who
    /// want to know what comes, and never for what a wallet takes: whoever wrote the code
    /// could make it look light.
    #[must_use]
    pub fn with_guesses(&self) -> Self {
        let steps = self.steps.iter().map(|(name, work)| {
            let mut coded = self.coded.get(name).unwrap_or(work).clone();
            // The code says nothing about that.
            if let (Ok(coded), Ok(work)) = (&mut coded, work) {
                coded.starting = work.starting;
            }
            (*name, coded)
        });
        Self {
            project: self.project,
            steps: steps.collect(),
            coded: BTreeMap::new(),
            inside: self.inside.clone(),
            heavy: self.heavy.clone(),
            goes_in: self.goes_in.clone(),
            too_much: self.too_much.clone(),
            files: self.files.clone(),
        }
    }
}

impl Preflight<'_> {
    /// Leaves out of the prices what starting Python would take for files that have a result
    /// already, because a run does not start it for them. Without this, a price is too high.
    /// Asks the store about each file, so only those who need a price do this.
    pub(crate) fn leave_out_done(&mut self, standings: &[(String, Standing)], store: &Store) {
        let now = Now::new(standings).runs;
        for (name, work) in &mut self.steps {
            let (Some(files), Ok(work), true) = (self.files.get(name), work, now.contains(*name))
            else {
                continue;
            };
            let starts = files.iter().filter(|(key, _)| !store.may_have(key));
            work.starting = starts.map(|(_, starting)| *starting).sum();
        }
    }

    /// The score of the whole project.
    pub fn load(&self) -> Load<'_> {
        self.load_of(&|_| true)
    }

    /// The score of these steps only.
    pub fn load_of(&self, counts: &dyn Fn(&str) -> bool) -> Load<'_> {
        let steps: Vec<_> = self.steps.iter().filter(|(name, _)| counts(name)).collect();
        let positions: BTreeMap<&str, usize> = steps
            .iter()
            .enumerate()
            .map(|(position, (name, _))| (*name, position))
            .collect();
        let nodes = self.project.nodes.iter();
        let nodes = nodes.filter(|node| positions.contains_key(&node.name[..]));
        let mut remote = BTreeSet::new();
        let mut databases = BTreeSet::new();
        let waits_for: Vec<Vec<usize>> = nodes
            .map(|node| {
                let locations = node
                    .inputs
                    .iter()
                    .filter_map(|input| self.project.data_location(input));
                remote.extend(locations.filter(|location| is_remote(location)));
                if let Kind::Remote(remote) = &node.kind {
                    databases.insert(&remote.connection);
                }
                let inputs = node.inputs.iter().map(|input| &input.node);
                let before = inputs.chain(node.after.iter().map(|after| &after.node));
                before
                    .filter_map(|step| positions.get(&step[..]).copied())
                    .collect()
            })
            .collect();
        let known = steps.iter().filter_map(|(name, work)| {
            let work = work.as_ref().ok()?;
            let work = match self.inside.get(*name) {
                // Only for those that take it along now.
                Some((alone, ends)) if ends.iter().any(|(end, _)| counts(end)) => {
                    Cow::Owned(repeated(alone, ends, counts))
                }
                _ => Cow::Borrowed(work),
            };
            Some((*name, work))
        });
        let known: Vec<_> = known.collect();
        let grows = steps.iter().filter_map(|(_, work)| match work {
            Err(Unknown::Unseen(growth)) => Some(*growth),
            _ => None,
        });
        Load {
            unknown: steps.len() - known.len(),
            grows: grows.collect(),
            known,
            chain: longest_chain(&waits_for),
            external: remote.len() + databases.len(),
        }
    }

    /// The score of what a run does now. As long as nobody knows the answer of a
    /// choice, the heavier one counts. With very many of those, all answers do.
    pub fn load_now(&self, standings: &[(String, Standing)]) -> Load<'_> {
        self.now_by(standings, Work::amount)
    }

    /// The same for what a wallet pays: of an open choice, the answer that costs more.
    pub fn price_now(&self, standings: &[(String, Standing)]) -> Load<'_> {
        self.now_by(standings, Work::price)
    }

    fn now_by(&self, standings: &[(String, Standing)], amount: fn(&Work) -> Amount) -> Load<'_> {
        let all = Now::new(standings).runs;
        let needs = |step: &str| self.project.conditions.needs(step);
        let choices = all.iter().flat_map(|step| needs(step));
        let open: BTreeSet<&str> = choices
            .map(|(choice, _)| choice)
            .filter(|choice| all.contains(choice))
            .collect();
        let mut open: Vec<&str> = open.into_iter().collect();
        if open.len() > MOST_OPEN {
            open.clear();
        }
        // Each bit of the number is the answer of one choice.
        let ways = (0..1_usize << open.len()).map(|answers| {
            let fits = |(choice, answer): (&str, Answer)| {
                let place = open.iter().position(|open| *open == choice);
                place.is_none_or(|place| Answer::from((answers >> place) & 1 == 1) == answer)
            };
            Now::of(standings.iter().filter(|(name, _)| needs(name).all(fits))).runs
        });
        let weight = |runs: &BTreeSet<&str>| {
            let load = self.load_of(&|step| runs.contains(step));
            let known = load.known.iter().map(|(_, work)| amount(work));
            known.sum::<Amount>().weight()
        };
        let heaviest = ways
            .map(|runs| (weight(&runs), runs))
            .max_by(|(one, _), (other, _)| one.total_cmp(other))
            .map_or(all, |(_, runs)| runs);
        self.load_of(&|step| heaviest.contains(step))
    }

    /// Whether there are programs, which can do things nobody sees.
    pub fn has_programs(&self) -> bool {
        let mut nodes = self.project.nodes.iter();
        nodes.any(|node| matches!(node.kind, Kind::Command(_)))
    }
}

/// What a run would do now.
#[derive(Debug, Default)]
pub struct Now<'a> {
    pub runs: BTreeSet<&'a str>,
    /// Steps that the answer of a choice leaves out.
    pub skipped: BTreeSet<&'a str>,
}

impl<'a> Now<'a> {
    pub fn new(standings: &'a [(String, Standing)]) -> Self {
        Self::of(standings.iter())
    }

    /// If nobody can say what is up to date.
    pub fn everything(project: &'a Project) -> Self {
        let steps = project.nodes.iter();
        let steps = steps.filter(|node| !matches!(node.kind, Kind::Data(_)));
        Self {
            runs: steps.map(|node| &node.name[..]).collect(),
            skipped: BTreeSet::new(),
        }
    }

    fn of(standings: impl Iterator<Item = &'a (String, Standing)> + Clone) -> Self {
        let mut now = Self::default();
        for (name, standing) in standings.clone() {
            match standing {
                Standing::WouldRun(_)
                | Standing::IfSaid(..)
                | Standing::MayRun(..)
                | Standing::Cannot(_) => now.runs.insert(name),
                Standing::LeftOut(..) => now.skipped.insert(name),
                Standing::Data | Standing::UpToDate(..) | Standing::Inside(_) => false,
            };
        }
        // These run whenever the steps they are inside of do.
        for (name, standing) in standings {
            if let Standing::Inside(steps) = standing {
                let is_in = |set: &BTreeSet<&str>| steps.iter().any(|step| set.contains(&step[..]));
                if is_in(&now.runs) {
                    now.runs.insert(name);
                } else if is_in(&now.skipped) {
                    now.skipped.insert(name);
                }
            }
        }
        now
    }
}
