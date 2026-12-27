//! Tries a few lines of SQL or Python on the results of a project, before they are a step.
//!
//! For one run, the lines are one more step of the project, which is only in memory. So
//! everything that holds for a step holds for them too: it reads only the results that it
//! names, in the same sandbox, within the same limits, and only in a project that the user
//! allowed. What comes out goes away with [`Outcome`]. Nothing is saved, and no file of the
//! project is different.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, Value};

use crate::approval::visible;
use crate::command::{OUTPUT, Type};
use crate::edit;
use crate::files;
use crate::limits::Over;
use crate::problem::Problem;
use crate::program;
use crate::project::{self, Kind, Outputs as Results, Project, Unsaved};
use crate::recipe::Recipes;
use crate::run::{Context, Failure, Run, Source, Used, Why};
use crate::similar::{did_you_mean, similar};
use crate::store::Draft;

mod python;
pub mod shelf;
mod sql;

/// The step that the lines are for one run. With a number, if the project has one.
const NAME: &str = "scratchpad";
/// The folder that Python writes into.
const SHOWN: &str = "shown";

/// So much is kept of a text that the lines gave or printed, in bytes.
const LONGEST_TEXT: u64 = 32 * 1024;
/// The same for what the runner says about them.
const LONGEST_NOTE: u64 = 256 * 1024;
const MOST_PICTURES: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    Sql,
    Python,
}

impl Language {
    pub fn ending(self) -> &'static str {
        match self {
            Self::Sql => "sql",
            Self::Python => "py",
        }
    }
}

/// Why lines cannot run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mistake {
    /// The line in what was typed.
    pub line: Option<usize>,
    pub message: String,
}

impl Attempt {
    /// A mistake that was found before a run, which starts with the file and the line.
    pub fn placed(&self, message: &str) -> Mistake {
        let own = format!("{}.{}:", self.step, self.language.ending());
        let placed = message.strip_prefix(&own).and_then(|rest| {
            let (line, message) = rest.split_once(": ")?;
            Some(Mistake::new(Some(line.parse().ok()?), message))
        });
        placed.unwrap_or_else(|| Mistake::new(None, message))
    }
}

impl Mistake {
    fn new(line: Option<usize>, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }
}

/// What the lines read: the name of each input, with the step and the result it stands for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Wires {
    inputs: BTreeMap<String, (String, String)>,
}

impl Wires {
    /// One that is called by the name of its step.
    fn add_only(&mut self, step: &str, result: &str) {
        let source = (step.to_owned(), result.to_owned());
        self.inputs.insert(step.to_owned(), source);
    }

    /// One of several, and gives the name for it. No step and nothing in the text has that.
    fn add(&mut self, step: &str, result: &str, results: &Results, text: &str) -> String {
        let source = (step.to_owned(), result.to_owned());
        let mut known = self.inputs.iter();
        if let Some((name, _)) = known.find(|(name, known)| **known == source && *name != step) {
            return name.clone();
        }
        let mut name = format!("{step}_{result}");
        while results.contains_key(&name) || text.contains(&name) {
            name.push('_');
        }
        self.inputs.insert(name.clone(), source);
        name
    }

    fn as_toml(&self) -> Value {
        let is_plain = self
            .inputs
            .iter()
            .all(|(name, (step, result))| name == step && result == OUTPUT);
        if is_plain {
            return Value::Array(self.inputs.keys().map(|name| &name[..]).collect::<Array>());
        }
        let inputs = self.inputs.iter();
        let inputs = inputs.map(|(name, (step, result))| (&name[..], source_of(step, result)));
        Value::InlineTable(inputs.collect::<InlineTable>())
    }
}

/// As the project file names it.
fn source_of(step: &str, result: &str) -> String {
    match result {
        OUTPUT => step.to_owned(),
        result => format!("{step}.{result}"),
    }
}

/// The result that is meant by the name of a step alone.
fn only_result<'a>(step: &str, gives: &'a BTreeMap<String, Type>) -> Result<&'a str, String> {
    let mut all = gives.iter();
    match (all.next(), all.next()) {
        (Some((_, Type::Choice)), None) => Err(format!(
            "`{step}` only says yes or no, so there is nothing to read."
        )),
        (Some((only, _)), None) => Ok(only),
        (None, _) => Err(format!("`{step}` gives no result.")),
        _ => {
            let all = all_results(step, gives);
            let all: Vec<String> = all.iter().map(|name| format!("`{name}`")).collect();
            Err(format!(
                "`{step}` gives several results. Write {}.",
                all.join(" or ")
            ))
        }
    }
}

fn all_results(step: &str, gives: &BTreeMap<String, Type>) -> Vec<String> {
    gives.keys().map(|result| source_of(step, result)).collect()
}

fn no_result<'a>(name: &str, known: impl Iterator<Item = &'a str>) -> String {
    let start = format!("There is no result `{}`.", visible(name));
    match similar(name, known) {
        Some(meant) => format!("{start} {}", did_you_mean(meant)),
        None => start,
    }
}

/// A project with some lines as one more step, and nothing else but what those need.
#[derive(Debug)]
pub struct Attempt {
    pub project: Project,
    /// The name of that step.
    pub step: String,
    /// The results that it reads, such as `daily` or `forecast.cups`.
    pub reads: Vec<String>,
    language: Language,
    wires: Wires,
    group: Option<String>,
    /// The code of its step.
    text: String,
    lines: Option<python::Lines>,
    wants_pandas: bool,
}

/// Reads the lines and puts them into the project. Nothing runs and nothing is written.
pub fn load(folder: &Path, language: Language, text: &str) -> Result<Attempt, Mistake> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let broken = |_| Mistake::new(None, "The project has mistakes. Correct those first.");
    let project = project::load(folder).map_err(broken)?;
    let step = free_name(&project);
    let results = project.outputs;
    let path = format!("{step}.{}", language.ending());
    let mut table = Table::new();
    table.insert("code", (&path[..]).into());
    let (mut wants_pandas, mut group) = (false, None);
    let (code, wires, lines) = match language {
        Language::Sql => {
            let (text, wires) = sql::read(&text, &results)?;
            let code = Unsaved {
                text,
                ..Unsaved::default()
            };
            (code, wires, None)
        }
        Language::Python => {
            let lines = python::read(&text, &results)?;
            let listed = project::listed_packages(folder);
            let listed = listed.map_err(|why| Mistake::new(None, why))?;
            let packages = Packages::of(&listed, &lines);
            wants_pandas = packages.wants_pandas;
            let run = lines.to_run(wants_pandas);
            table.insert("gives", InlineTable::from_iter([(SHOWN, "folder")]).into());
            group = packages.group;
            if let Some(group) = &group {
                table.insert("packages", (&group[..]).into());
            }
            let code = Unsaved {
                text: run.text,
                lines: run.lines,
                typed: text,
            };
            (code, lines.wires.clone(), Some(lines))
        }
    };
    if !wires.inputs.is_empty() {
        table.insert("inputs", Item::Value(wires.as_toml()));
    }
    let text = code.text.clone();
    let add = |file: &str| add(file, &step, table);
    let loaded = project::load_with_unsaved(folder, add, &path, code);
    let mut project = loaded.map_err(|problems| from_problems(&problems, &path))?;
    project.only(std::slice::from_ref(&step));
    let reads = wires.inputs.values();
    Ok(Attempt {
        project,
        reads: reads
            .map(|(step, result)| source_of(step, result))
            .collect(),
        step,
        language,
        wires,
        group,
        text,
        lines,
        wants_pandas,
    })
}

/// Makes a step out of the lines, with its code in a file of its own and with its wires.
/// `ends` is what they gave when they ran last, which only Python needs.
pub fn make_step(
    folder: &Path,
    language: Language,
    text: &str,
    name: &str,
    ends: Option<Ends>,
) -> Result<(), Mistake> {
    let attempt = load(folder, language, text)?;
    let mistake = |message: String| Mistake::new(None, message);
    let mut what = Vec::new();
    if !attempt.wires.inputs.is_empty() {
        what.push(("inputs", attempt.wires.as_toml()));
    }
    let mut text = attempt.text;
    if let Some(lines) = &attempt.lines {
        let ends = ends.ok_or_else(|| {
            mistake("Run it once, so that it is clear what the step gives.".to_owned())
        })?;
        let mut picture = "picture".to_owned();
        while text.contains(&picture) || attempt.wires.inputs.contains_key(&picture) {
            picture.push('_');
        }
        let (code, gives) = match ends {
            Ends::Table => (python::Ends::Returned, None),
            Ends::Value => (python::Ends::Returned, Some(Value::from("value"))),
            Ends::Figure => (python::Ends::Figure(&picture), None),
            Ends::Axes => (python::Ends::Axes(&picture), None),
            Ends::Drawn => (python::Ends::Drawn(&picture), None),
            Ends::Other | Ends::Nothing => {
                let message = "This gives nothing that a step could hand on. End it with a table, a number or a chart.";
                return Err(mistake(message.to_owned()));
            }
        };
        let is_picture = matches!(ends, Ends::Figure | Ends::Axes | Ends::Drawn);
        let picture_too = || InlineTable::from_iter([(&picture[..], "png")]).into();
        if let Some(gives) = gives.or_else(|| is_picture.then(picture_too)) {
            what.push(("gives", gives));
        }
        if let Some(group) = attempt.group {
            what.push(("packages", group.into()));
        }
        text = lines.to_keep(attempt.wants_pandas, code);
    }
    let ending = language.ending();
    let text = text.trim_end().to_owned() + "\n";
    edit::add_tried(
        folder,
        edit::Tried {
            name,
            ending,
            text,
            what,
        },
    )
    .map_err(mistake)
}

/// One that is neither a step nor the code of one.
fn free_name(project: &Project) -> String {
    let files: Vec<String> = project.nodes.iter().flat_map(project::named_by).collect();
    let is_code = |name: &str| {
        let mut own = [Language::Sql, Language::Python]
            .into_iter()
            .map(|language| format!("{name}.{}", language.ending()));
        own.any(|own| files.iter().any(|file| files::is_same(file, &own)))
    };
    let more = (2..).map(|number| format!("{NAME}_{number}"));
    let mut names = [NAME.to_owned()].into_iter().chain(more);
    let free = names.find(|name| !project.outputs.contains_key(name) && !is_code(name));
    free.unwrap_or_default()
}

fn add(file: &str, step: &str, table: Table) -> Option<String> {
    let mut file: DocumentMut = file.parse().ok()?;
    let nodes = file.entry("nodes").or_insert_with(|| {
        let mut nodes = Table::new();
        nodes.set_implicit(true);
        Item::Table(nodes)
    });
    let is_inline = nodes.is_value();
    let item = match is_inline {
        true => Item::Value(table.into_inline_table().into()),
        false => Item::Table(table),
    };
    nodes.as_table_like_mut()?.insert(step, item);
    Some(file.to_string())
}

/// The one in the lines comes first, because the others are none that the user can see here.
fn from_problems(problems: &[Problem], path: &str) -> Mistake {
    let own = problems.iter().find(|problem| problem.file == path);
    let Some(problem) = own.or(problems.first()) else {
        return Mistake::new(None, "This cannot be tried.");
    };
    Mistake {
        line: problem.line.filter(|_| own.is_some()),
        message: problem.message.clone(),
    }
}

/// Which packages lines of Python get.
struct Packages {
    /// The group in `pyproject.toml`.
    group: Option<String>,
    wants_pandas: bool,
}

impl Packages {
    /// The group that has the most of what the lines import. Mostly that is none, because the
    /// packages for all steps are always there.
    fn of(listed: &str, lines: &python::Lines) -> Self {
        let file: DocumentMut = listed.parse().unwrap_or_default();
        let names = |list: Option<&Item>| -> Vec<String> {
            let list = list.and_then(Item::as_array).into_iter().flatten();
            list.filter_map(Value::as_str).map(package_name).collect()
        };
        let for_all = file.get("project").and_then(|all| all.get("dependencies"));
        let for_all = names(for_all);
        let groups = file.get("dependency-groups").and_then(Item::as_table_like);
        let mut group = None;
        let mut most = 0;
        let mut there = for_all.clone();
        for (name, list) in groups.into_iter().flat_map(|groups| groups.iter()) {
            let own = names(Some(list));
            let wanted = lines.modules.iter().map(|module| package_of(module));
            let count = wanted
                .filter(|name| own.contains(name) && !for_all.contains(name))
                .count();
            if count > most {
                (group, most) = (Some(name.to_owned()), count);
                there = [for_all.clone(), own].concat();
            }
        }
        let has = |name: &str| there.iter().any(|own| own == name);
        let imports = |name: &str| lines.modules.contains(name);
        Self {
            group,
            wants_pandas: match (imports("polars"), imports("pandas")) {
                (true, _) => false,
                (false, true) => true,
                (false, false) => has("pandas") && !has("polars"),
            },
        }
    }
}

/// The name in `polars[pyarrow]>=1.0`, as uv compares it.
fn package_name(wanted: &str) -> String {
    let end = wanted.find(|c: char| !c.is_ascii_alphanumeric() && !"-_.".contains(c));
    let name = wanted[..end.unwrap_or(wanted.len())].to_lowercase();
    name.replace(['_', '.'], "-")
}

/// The package that has a module, for the usual ones that are called something else.
fn package_of(module: &str) -> String {
    let other = match module {
        "bs4" => "beautifulsoup4",
        "cv2" => "opencv-python",
        "PIL" => "pillow",
        "skimage" => "scikit-image",
        "sklearn" => "scikit-learn",
        "yaml" => "pyyaml",
        module => module,
    };
    package_name(other)
}

/// What came out. All of it is gone when this is.
pub struct Outcome {
    pub table: Option<Source>,
    pub pictures: Vec<PathBuf>,
    /// The last value, if it is neither.
    pub text: Option<String>,
    pub printed: String,
    /// Why it did not get to its end. Then the others have what there was until there.
    pub mistake: Option<Mistake>,
    /// What a step out of it would give.
    pub ends: Ends,
    _draft: Draft,
}

/// What the last value was. A step out of the same lines gives that.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ends {
    Table,
    /// A number, a text or a date.
    Value,
    Figure,
    Axes,
    /// Something was drawn on the way, and the value is none of the others.
    Drawn,
    Other,
    #[default]
    Nothing,
}

/// Why lines did not run at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotRun {
    /// This step has to run first.
    NotReady(String),
    Stopped,
    Over(Over),
    Mistake(Mistake),
}

impl From<String> for NotRun {
    fn from(message: String) -> Self {
        Self::Mistake(Mistake::new(None, message))
    }
}

impl Attempt {
    /// Lets what the lines read come from its saved result, wherever `is_saved`. Otherwise a
    /// query would do the work of the steps before it again.
    pub fn use_saved(&mut self, is_saved: impl Fn(&str) -> bool) {
        let reads: Vec<String> = self
            .wires
            .inputs
            .values()
            .map(|(step, _)| step.clone())
            .collect();
        for step in reads.iter().filter(|step| is_saved(step)) {
            self.project.keep(step);
        }
    }

    /// Whether something before the lines is a step, and no data.
    pub fn is_step(&self, name: &str) -> bool {
        let mut nodes = self.project.nodes.iter();
        nodes.any(|node| node.name == name && !matches!(node.kind, Kind::Data(_)))
    }

    /// Runs it. The context is about [`Self::project`].
    pub fn run(&self, context: &Context<'_>, recipes: &Recipes) -> Result<Outcome, NotRun> {
        let nodes = &context.project.nodes;
        let node = nodes.iter().find(|node| node.name == self.step);
        let node = node.ok_or_else(|| "it is not in the project".to_owned())?;
        let used = Used::default();
        let budget = context.budget_of(node, None);
        if let Some(Err(unknown)) = recipes.get(&self.step) {
            let is_other = unknown.node != self.step && self.is_step(&unknown.node);
            return Err(match is_other {
                true => NotRun::NotReady(unknown.node.clone()),
                false => unknown.reason.clone().into(),
            });
        }
        let run = Run::new(context, node, recipes, 1, &used, &budget);
        let run = run.map_err(|problem| problem.message)?;
        for input in &node.inputs {
            let is_inside = !context.data.runs_inside(&input.node).is_empty();
            if !is_inside
                && context.project.data_location(input).is_none()
                && run.saved(input).is_err()
            {
                return Err(NotRun::NotReady(input.node.clone()));
            }
        }
        match &node.kind {
            Kind::Command(command) => {
                let draft = run.draft()?;
                let ended = run.leave_in(command, &draft);
                self.outcome(draft, ended)
            }
            _ => {
                let query = run
                    .query()
                    .map_err(|broken| without_step(&broken.problem.message, &self.step))?;
                let ended = context.engine.run(&query.job, context.stop);
                match ended {
                    Ok(()) => {
                        let path = Path::new(&query.job.output).to_owned();
                        Ok(Outcome {
                            table: Some(Source::Saved(path)),
                            pictures: Vec::new(),
                            text: None,
                            printed: String::new(),
                            mistake: None,
                            ends: Ends::Table,
                            _draft: query.draft,
                        })
                    }
                    Err(failure) => {
                        let broken = run.explain(budget.explain(failure));
                        let path = format!("{}.{}", self.step, self.language.ending());
                        Err(match broken.why {
                            Why::Stopped => NotRun::Stopped,
                            Why::Over(over) => NotRun::Over(over),
                            _ => NotRun::Mistake(Mistake {
                                line: broken.problem.line.filter(|_| broken.problem.file == path),
                                message: without_step(&broken.problem.message, &self.step),
                            }),
                        })
                    }
                }
            }
        }
    }

    /// What a program left, also if it failed.
    fn outcome(&self, draft: Draft, ended: Result<(), Failure>) -> Result<Outcome, NotRun> {
        let folder = draft.result(SHOWN, &Type::Folder);
        let note: Note = own_text(&folder.join("note.json"), LONGEST_NOTE)
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let mistake = match ended {
            Ok(()) => None,
            Err(failure) => match (failure.why, note.mistake) {
                (Why::Stopped, _) => return Err(NotRun::Stopped),
                (Why::Over(over), _) => return Err(NotRun::Over(over)),
                (_, Some(mistake)) => Some(Mistake::new(
                    note.line,
                    program::without_passwords(&mistake),
                )),
                (_, None) => Some(Mistake::new(
                    None,
                    without_step(&failure.message, &self.step),
                )),
            },
        };
        let is_there = |path: &PathBuf| is_plain_file(path);
        let table = Some(folder.join("table.parquet")).filter(is_there);
        let pictures =
            (1..=MOST_PICTURES).map(|number| folder.join(format!("picture-{number}.png")));
        let printed = end_of(&draft.file("log")).unwrap_or_default();
        let printed = program::without_passwords(&printed);
        Ok(Outcome {
            table: table.map(|path| Source::Parquet(path.to_string_lossy().into_owned())),
            pictures: pictures.filter(is_there).collect(),
            text: own_text(&folder.join("text.txt"), LONGEST_TEXT)
                .map(|text| program::without_passwords(&text)),
            printed: match &mistake {
                // It is said already.
                Some(mistake) => without_end(&printed, &mistake.message),
                None => printed,
            },
            mistake,
            ends: note.ends,
            _draft: draft,
        })
    }
}

/// What the runner says besides what it shows.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Note {
    ends: Ends,
    mistake: Option<String>,
    line: Option<usize>,
}

/// The user has never seen the name of the step.
fn without_step(message: &str, step: &str) -> String {
    let message = message
        .strip_prefix(&format!("node `{step}`: "))
        .unwrap_or(message);
    let message = message
        .strip_prefix(&format!("`{step}.py`: "))
        .unwrap_or(message);
    message.to_owned()
}

fn without_end(printed: &str, message: &str) -> String {
    let printed = printed.trim_end();
    let rest = printed.strip_suffix(message.trim_end());
    rest.unwrap_or(printed).to_owned()
}

/// A program made it, so it can be a link to anywhere.
fn is_plain_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| found.is_file())
}

/// Python ends its lines in another way on Windows. What it said of a mistake does not.
fn with_plain_ends(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

/// Its start, and a word about the rest if there is more.
fn own_text(path: &Path, longest: u64) -> Option<String> {
    is_plain_file(path).then_some(())?;
    let mut bytes = Vec::new();
    let file = fs::File::open(path).ok()?;
    let has_more = file.metadata().ok()?.len() > longest;
    file.take(longest).read_to_end(&mut bytes).ok()?;
    let mut text = with_plain_ends(&bytes);
    if has_more {
        text.push_str("\n… (the rest is not shown)");
    }
    Some(text)
}

/// The end of what it printed, from the start of a line on.
fn end_of(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(LONGEST_TEXT);
    io::Seek::seek(&mut file, io::SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let text = with_plain_ends(&bytes);
    if start == 0 {
        return Ok(text);
    }
    let rest = match text.split_once('\n') {
        Some((_, rest)) if !rest.is_empty() => rest,
        // One line without an end.
        _ => &text,
    };
    Ok(format!("… (the start is not shown)\n{rest}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mistake_is_said_once_also_with_the_lines_of_windows() {
        let folder = tempfile::tempdir().expect("folder");
        let log = folder.path().join("log");
        fs::write(&log, "so far\r\nLine 1: a\r\nNameError: a\r\n").expect("write");
        let printed = end_of(&log).expect("read");
        assert_eq!(without_end(&printed, "Line 1: a\nNameError: a"), "so far\n");
    }
}
