//! `cakrawala run`, also as a part of a pipe.

use std::fs::File;
use std::io::{self, ErrorKind, IsTerminal, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use cakrawala_engine::Problem;
use cakrawala_engine::approval::visible;
use cakrawala_engine::choice::Said;
use cakrawala_engine::clear::InUse;
use cakrawala_engine::command::Type;
use cakrawala_engine::complexity::Grade;
use cakrawala_engine::computer;
use cakrawala_engine::database::limits::size_in_words;
use cakrawala_engine::duck::Duck;
use cakrawala_engine::export::{Exported, export};
use cakrawala_engine::flow::{self, End, NotRun, Plan, Report};
use cakrawala_engine::guard::Guard;
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::limits::{Over, SetBy, time_in_words};
use cakrawala_engine::moved;
use cakrawala_engine::programs::Checked;
use cakrawala_engine::project::{self, Given, Kind, Project, Replaced, command, quoted};
use cakrawala_engine::run::Context;
use cakrawala_engine::settings;
use cakrawala_engine::similar::{did_you_mean, similar};
use cakrawala_engine::status;
use cakrawala_engine::store::{Draft, Store};

use crate::heavy::{self, Before, Heavy, Reply};
use crate::history;
use crate::preflight;
use crate::progress::{self, Progress};
use crate::proposal;
use crate::show::{self, To, plain};
use crate::{ask, connect, engine, own_program, use_logins};

/// What a shell expects from a program that was interrupted.
const INTERRUPTED: u8 = 130;

static STOP: AtomicBool = AtomicBool::new(false);
/// Whether we wait for the user, who can also answer with Ctrl-C.
static ASKING: AtomicBool = AtomicBool::new(false);

#[derive(clap::Args)]
pub struct Options {
    /// The folder that contains cakrawala.toml
    #[arg(default_value = ".")]
    folder: PathBuf,
    /// Use other data for a data node: a file, or what arrives through a pipe
    #[arg(long = "in", value_name = "NODE[=FILE]")]
    inputs: Vec<String>,
    /// Hand out a result: to a file, or through a pipe. Runs only what it needs
    #[arg(long = "out", value_name = "NODE[=FILE]")]
    outputs: Vec<String>,
    /// Stop each step that goes over this, such as time=10min, memory=4GB or disk=none.
    /// Counts instead of the limit in your settings.toml. A lower limit that the project
    /// sets for a step still holds
    #[arg(long = "limit", value_name = "WHAT=MOST")]
    limits: Vec<String>,
    /// Do not ask about steps up to this grade: light, medium, heavy or extreme. Allows
    /// no project that you have not approved
    #[arg(long, value_name = "GRADE", value_parser = grade)]
    allow: Option<Grade>,
}

impl Options {
    /// The command for the same run again, but with more allowed.
    fn again(&self, allow: Option<Grade>, limit: Option<&str>) -> String {
        let mut words = vec!["run".to_owned()];
        let mut add = |name: &str, value: &str| {
            words.extend([name.to_owned(), quoted(value)]);
        };
        for input in &self.inputs {
            add("--in", input);
        }
        for output in &self.outputs {
            add("--out", output);
        }
        if let Some(grade) = allow.max(self.allow) {
            add("--allow", &grade.to_string());
        }
        let name = |limit: &str| limit.split('=').next().map(str::to_owned);
        let is_other = |old: &&String| limit.is_none_or(|new| name(new) != name(old));
        for limit in self.limits.iter().filter(is_other) {
            add("--limit", limit);
        }
        if let Some(limit) = limit {
            add("--limit", limit);
        }
        command(&words.join(" "), &self.folder)
    }
}

fn grade(text: &str) -> Result<Grade, String> {
    settings::grade(text).ok_or_else(|| "must be light, medium, heavy or extreme".to_owned())
}

/// One `--out`.
struct Wish {
    node: String,
    output: String,
    /// The format, if it is a table.
    ending: String,
    /// Standard output if there is none.
    file: Option<PathBuf>,
}

pub fn main(options: &Options) -> ExitCode {
    match run(options) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("{}", plain(&message));
            ExitCode::FAILURE
        }
    }
}

fn run(options: &Options) -> Result<ExitCode, String> {
    let folder = &options.folder;
    if show::no_project(folder) {
        return Ok(ExitCode::FAILURE);
    }
    if !folder.join("cakrawala.toml").is_file()
        && let Err(problems) = project::load(folder)
    {
        // Without making anything in a folder that is not a project.
        show::problems(&problems);
        return Ok(ExitCode::FAILURE);
    }
    let store = Store::new(folder);
    // Until the end. Nothing may be deleted while it is needed.
    let in_use = store.in_use().map_err(|error| store_problem(&error))?;
    let Some(in_use) = in_use else {
        return Err("this project is being changed right now; try again in a moment".to_owned());
    };
    // Before anything else, because half of a proposal can also be a project with mistakes.
    proposal::interrupted(folder);
    let mut used = None;
    let code = run_with(options, &store, &mut used);
    // The work is done, so a file that cannot be deleted now is no failure.
    let _ = store.sweep(in_use);
    // Only after a run that was allowed, because this deletes something.
    if let Some(freed) = used.and_then(|used| history::make_room(&store, &used)) {
        eprintln!("{freed}");
    }
    code
}

/// `used` gets what the steps use after the run, if there is too little room.
fn run_with(
    options: &Options,
    store: &Store,
    used: &mut Option<InUse>,
) -> Result<ExitCode, String> {
    let folder = &options.folder;
    let mut settings = ask::settings()?;
    for limit in &options.limits {
        settings
            .set_limit(limit)
            .map_err(|message| format!("`--limit {limit}`: {message}"))?;
    }
    if let Some(grade) = options.allow {
        settings.allow(grade);
    }
    let mut replaced = Replaced::new();
    let mut pipe = None;
    for input in &options.inputs {
        let (node, file) = split(input, "in")?;
        let given = match file {
            Some(file) => Given::File(file),
            None if pipe.is_some() => {
                return Err("only one `--in` can take what arrives through the pipe".to_owned());
            }
            None => {
                let new = Pipe::new(folder, node, store)?;
                let path = new.path.clone();
                pipe = Some(new);
                Given::Pipe(path)
            }
        };
        if replaced.insert(node.to_owned(), given).is_some() {
            return Err(format!("`--in {node}` is there twice"));
        }
    }
    let mut project = match project::load_with(folder, &replaced) {
        Ok(project) => project,
        Err(problems) => {
            show::problems(&problems);
            return Ok(ExitCode::FAILURE);
        }
    };
    let wishes = match wishes(&options.outputs, &project) {
        Ok(wishes) => wishes,
        Err(Refused { message, meant }) => {
            let suggestion = meant.as_deref().map(did_you_mean);
            eprintln!("{}", show::suggesting(&message, suggestion));
            return Ok(ExitCode::FAILURE);
        }
    };
    let targets: Vec<String> = wishes.iter().map(|wish| wish.node.clone()).collect();
    for target in &targets {
        project.keep(target);
    }

    use_logins(&mut project);
    let missing = project.missing_logins(&targets);
    if !missing.is_empty() {
        for (name, brand, steps, missing) in missing {
            let text = connect::missing(folder, &steps, name, brand, missing);
            eprintln!("{text}\n");
        }
        eprintln!("Nothing was run.");
        return Ok(ExitCode::FAILURE);
    }
    let approved = ask::approval(&project, pipe.is_none())?;
    if let Some(pipe) = &pipe {
        pipe.fill()
            .map_err(|error| format!("could not read what arrives through the pipe: {error}"))?;
    }
    // Before this, an interruption can simply end everything.
    ctrlc::set_handler(|| {
        // The second time, whoever pressed it does not want to wait. And while a question
        // is open, nothing runs.
        if STOP.swap(true, Ordering::SeqCst) || ASKING.load(Ordering::SeqCst) {
            std::process::exit(INTERRUPTED.into());
        }
    })
    .map_err(|error| format!("could not listen for Ctrl-C: {error}"))?;

    let engine: Duck = engine()?;
    let guard = Guard::new(own_program()?).with_caches(&ask::home()?);
    let mut ledger = Ledger::open(store).map_err(|error| store_problem(&error))?;
    if let Some(computer) = ask::computer() {
        ledger = ledger.on(computer);
    }
    // In one line, also if the name has several.
    let title = visible(&project.name);
    eprint!("{title}");
    let clock = Instant::now();
    // For the board, which would otherwise start the same steps while this one still reads or
    // asks. The run is not worse if that fails.
    let runs = store.runs();
    let data = progress::look(&project, store, &engine, &approved, &STOP, Some(&title));
    let found = preflight::before_a_run(&project, &approved, &data, store, &ledger, &engine, &STOP);
    let unusable = |error: io::Error| format!("could not use the saved results: {error}");
    let found = found.map_err(unusable)?;
    let guessed = found.with_guesses();
    eprintln!("{}\n", preflight::on_one_line(&guessed));
    let mut plan = Plan::new(&project, &data, &targets);
    plan.knows(&guessed);
    let mut heavy = Vec::new();
    // How long the user thought about it.
    let mut asked = Duration::ZERO;
    if let Some(from) = settings.ask_from {
        // Without them, the run itself says at the end that the ledger cannot be used.
        let standings = status::all(&project, &data, store, &ledger).ok();
        let before = Before {
            project: &project,
            found: &found,
            guessed: &guessed,
            standings: standings.as_deref(),
        };
        let ask = |steps: &[Heavy], rest: Option<&str>| {
            if STOP.load(Ordering::Relaxed) {
                return Some(Reply::Stopped);
            }
            if !(pipe.is_none() && ask::can_answer()) {
                return Some(Reply::Nobody);
            }
            // Before the question is there, because Ctrl-C can come as soon as it is.
            ASKING.store(true, Ordering::SeqCst);
            if STOP.load(Ordering::SeqCst) {
                std::process::exit(INTERRUPTED.into());
            }
            eprint!("{}", heavy::question(steps, rest));
            let since = Instant::now();
            let is_yes = ask::yes();
            ASKING.store(false, Ordering::SeqCst);
            asked = since.elapsed();
            Some(if is_yes { Reply::Yes } else { Reply::No })
        };
        heavy = heavy::decide(&before, &mut plan, from, ask).unwrap_or_default();
    }
    let context = Context {
        project: &Checked::of_project(&project)?,
        data: &data,
        store,
        engine: &engine,
        stop: &STOP,
        limits: settings.limits(computer::limits(folder)),
        guard: &guard,
    };
    let mut progress = Progress::new(&project, &plan);
    let report = flow::run(&context, &plan, &mut ledger, |event| progress.tell(&event));
    drop(runs);
    *used = history::in_use(&project, &data, store, &ledger);

    let steps: Vec<&str> = plan.steps().collect();
    let failed = failures(&steps, &report, &heavy, store, options);
    let surprises = preflight::surprises(&project, &guessed, &report);
    let summary = progress::summary(&report.ends, &steps, clock.elapsed().saturating_sub(asked));
    eprintln!("\n{failed}{surprises}{summary}");
    if let Some(reason) = &report.not_recorded {
        eprintln!("The ledger could not be written, so `cakrawala why` knows less: {reason}");
    }
    if let Some(reason) = &report.not_kept {
        eprintln!("This version of the project could not be kept for looking back later: {reason}");
    }
    if steps
        .iter()
        .any(|step| !report.ends.get(*step).is_some_and(End::is_good))
    {
        let stopped = STOP.load(Ordering::Relaxed);
        return Ok(match stopped {
            true => ExitCode::from(INTERRUPTED),
            false => ExitCode::FAILURE,
        });
    }
    let mut missing = Vec::new();
    for wish in &wishes {
        if let Some(End::LeftOut(Said { choice, answer })) = report.ends.get(&wish.node) {
            missing.push(format!(
                "{} has no result to write, because {choice} said {answer}",
                wish.node
            ));
            continue;
        }
        let result = export(
            &context,
            &report.recipes,
            &wish.node,
            &wish.output,
            &wish.ending,
        )?;
        hand_out(wish, &result)?;
    }
    // Whoever asked must not take nothing for a result.
    match missing.is_empty() {
        true => Ok(ExitCode::SUCCESS),
        false => Err(missing.join("\n")),
    }
}

fn store_problem(error: &io::Error) -> String {
    format!("could not write to `.cakrawala`: {error}")
}

/// Splits `node=file`.
fn split<'a>(text: &'a str, option: &str) -> Result<(&'a str, Option<PathBuf>), String> {
    match text.split_once('=') {
        Some((_, "")) => Err(format!("`--{option} {text}` has no file after the `=`")),
        Some((node, file)) => Ok((node, Some(file.into()))),
        None => Ok((text, None)),
    }
}

/// What failed and why, each with a line about where to read more.
fn failures(
    steps: &[&str],
    report: &Report,
    heavy: &[Heavy],
    store: &Store,
    options: &Options,
) -> String {
    let mut text = String::new();
    for step in steps {
        let problem = match report.ends.get(*step) {
            Some(End::Failed(_, problem)) => problem,
            Some(End::Over(_, went)) => &went.problem,
            Some(End::NotRun(NotRun::OverAgain { then, now })) => {
                let (limit, more) = (before(*then), more(step, *now, options));
                text += &format!("{}: {limit}\n{more}\n\n", To::Errors.yellow(step));
                continue;
            }
            Some(End::NotRun(NotRun::NobodyHere(grade))) => {
                let found = heavy.iter().find(|heavy| heavy.step == *step);
                let weight = found.map_or(0.0, |heavy| heavy.weight);
                let is_guess = found.is_some_and(|heavy| heavy.is_guess);
                let command = options.again(Some(*grade), None);
                let how = heavy::how_to_allow(step, weight, is_guess, &command);
                text += &format!("{how}\n");
                continue;
            }
            Some(End::NotRun(NotRun::FoundOut(grade, weight))) => {
                let command = options.again(Some(*grade), None);
                let how = heavy::how_to_allow(step, *weight as f64, false, &command);
                text += &format!("{how}\n");
                continue;
            }
            _ => continue,
        };
        let message = message(step, problem);
        text += &format!("{}: {message}\n", To::Errors.red(step));
        if store.open_log(step).is_ok_and(|log| log.is_some()) {
            let command = command(&format!("log {step}"), &options.folder);
            text += &format!("Everything it printed: {command}\n");
        }
        if let Some(End::Over(_, went)) = report.ends.get(*step) {
            text += &format!("{}\n", more(step, went.over, options));
        }
        text.push('\n');
    }
    text
}

/// Why a step failed, for a place that names the step already.
pub fn message(step: &str, problem: &Problem) -> String {
    let own = problem.message.strip_prefix(&format!("node `{step}`: "));
    plain(&own.map_or_else(|| problem.to_string(), str::to_owned))
}

/// Such as "it was stopped after 10 min today at 14:02, and nothing changed since."
fn before((over, then): (Over, SystemTime)) -> String {
    let then = show::when(then).replacen(' ', " at ", 1);
    let how = match over {
        Over::Time(limit) => format!("after {}", time_in_words(limit.most)),
        Over::Memory(limit) => format!("at {} of memory", size_in_words(limit.most)),
        Over::Disk(limit) => format!("at {} on disk", size_in_words(limit.most)),
        Over::Room(limit) => format!("with {} free on the disk", size_in_words(limit.most)),
    };
    format!("it was stopped {how} {then}, and nothing changed since.")
}

/// How a step can get more than this limit.
fn more(step: &str, over: Over, options: &Options) -> String {
    let start = "To give it more:";
    if over.set_by() == SetBy::Project {
        return format!("{start} change `limits` of `{step}` in cakrawala.toml");
    }
    let limit = match over {
        Over::Room(_) => return "Make some room on the disk, and run it again.".to_owned(),
        Over::Memory(limit) if limit.set_by == SetBy::Computer => "memory=none".to_owned(),
        Over::Time(limit) => {
            let twice = limit.most.saturating_mul(2);
            let next = [60, 600, 3600, 6 * 3600, 24 * 3600]
                .map(Duration::from_secs)
                .into_iter()
                .find(|next| *next >= twice);
            format!("time={}", time_in_words(next.unwrap_or(twice)))
        }
        Over::Memory(limit) => format!("memory={}", size_in_words(limit.most.saturating_mul(2))),
        Over::Disk(limit) => format!("disk={}", size_in_words(limit.most.saturating_mul(2))),
    };
    let command = options.again(None, Some(&limit.replace(' ', "")));
    format!("{start} {}", To::Errors.yellow(command))
}

/// A place for what arrives on standard input.
struct Pipe {
    /// Named like the data it replaces, because programs may use the name.
    path: PathBuf,
    _draft: Draft,
}

impl Pipe {
    fn new(folder: &Path, node: &str, store: &Store) -> Result<Self, String> {
        if io::stdin().is_terminal() {
            return Err(format!(
                "`--in {node}` takes what arrives through a pipe, but there is none; write `--in {node}=FILE` for a file"
            ));
        }
        // A node that does not exist is reported when the project is loaded.
        let location = project::location(folder, node).unwrap_or_default();
        let may_look = !location.is_empty() && !project::is_on_another_computer(&location);
        if may_look && folder.join(&location).is_dir() {
            return Err(format!(
                "`{node}` is a folder, and a pipe carries one file; write `--in {node}=FOLDER`"
            ));
        }
        let address = location
            .split(['?', '#'])
            .next()
            .filter(|_| location.contains("://"));
        let name = Path::new(address.unwrap_or(&location)).file_name();
        let draft = store.draft().map_err(|error| store_problem(&error))?;
        let path = draft.file(&name.map_or("data".into(), |name| name.to_string_lossy()));
        // The project has to find something when it is loaded.
        File::create_new(&path).map_err(|error| store_problem(&error))?;
        Ok(Self {
            path,
            _draft: draft,
        })
    }

    fn fill(&self) -> io::Result<()> {
        let mut file = File::create(&self.path)?;
        io::copy(&mut io::stdin().lock(), &mut file).map(|_| ())
    }
}

/// Why an `--out` cannot be done.
struct Refused {
    message: String,
    /// The step that was probably meant.
    meant: Option<String>,
}

impl From<String> for Refused {
    fn from(message: String) -> Self {
        let meant = None;
        Self { message, meant }
    }
}

/// Checks every `--out` before anything runs.
fn wishes(outputs: &[String], project: &Project) -> Result<Vec<Wish>, Refused> {
    let mut wishes = Vec::new();
    for text in outputs {
        let (source, file) = split(text, "out")?;
        // As in most programs. The file with that name is `./-`.
        let file = file.filter(|file| file.as_os_str() != "-");
        let (name, output) = match source.split_once('.') {
            Some((name, output)) => (name, Some(output)),
            None => (source, None),
        };
        let steps = project.nodes.iter();
        let steps = steps.filter(|node| !matches!(node.kind, Kind::Data(_)));
        if !steps.clone().any(|node| node.name == name) {
            let meant = similar(name, steps.map(|node| &node.name[..]));
            let end = if meant.is_some() { "." } else { "" };
            return Err(Refused {
                message: format!("`--out {source}`: there is no step `{name}`{end}"),
                meant: meant.map(str::to_owned),
            });
        }
        let gives = &project.outputs[name];
        let found = match output {
            Some(output) => gives.get_key_value(output),
            None if gives.len() == 1 => gives.iter().next(),
            None => None,
        };
        let Some((output, kind)) = found else {
            let choices: Vec<String> = gives
                .keys()
                .map(|output| format!("`{name}.{output}`"))
                .collect();
            let message = format!("`--out {source}`: write {}", choices.join(" or "));
            return Err(message.into());
        };
        let wish = Wish {
            node: name.to_owned(),
            output: output.clone(),
            ending: ending(kind, file.as_deref())
                .map_err(|message| format!("`--out {text}`: {message}"))?,
            file,
        };
        if let Some(file) = &wish.file {
            refuse_link(project, file)
                .and_then(|()| keep_data(project, file))
                .map_err(|message| format!("`--out {text}`: {message}"))?;
        } else if wishes.iter().any(|wish: &Wish| wish.file.is_none()) {
            let message = "only one `--out` can go through the pipe; write the others to a file, such as `--out x=x.csv`";
            return Err(message.to_owned().into());
        }
        wishes.push(wish);
    }
    Ok(wishes)
}

/// The format for a table, from the name of the file.
fn ending(kind: &Type, file: Option<&Path>) -> Result<String, String> {
    match file {
        None if *kind == Type::Folder => {
            Err("a folder cannot go through a pipe; write `=` and the name of a new one".to_owned())
        }
        Some(file) if kind.is_table() => {
            let ending = file.extension().unwrap_or_default().to_string_lossy();
            match &ending.to_lowercase()[..] {
                "parquet" => Ok("parquet".to_owned()),
                "csv" => Ok("csv".to_owned()),
                // Such as `/dev/null`.
                "" => Ok("csv".to_owned()),
                _ => Err("a table can be written as `.csv` or `.parquet`".to_owned()),
            }
        }
        _ => Ok("csv".to_owned()),
    }
}

/// A project from someone else can have a link where its own instructions tell
/// the user to write, and that could lead to any file of the user.
fn refuse_link(project: &Project, file: &Path) -> Result<(), String> {
    let (Ok(shown), Ok(folder)) = (std::path::absolute(file), project.folder.canonicalize()) else {
        return Ok(());
    };
    // Goes to the file as the system does, because the same folder can have
    // several names: through `..`, a link, or another spelling on Windows.
    let mut place = PathBuf::new();
    for part in shown.components() {
        let is_ours = place.starts_with(&folder);
        if part == Component::ParentDir {
            place.pop();
            continue;
        }
        place.push(part);
        // `C:` alone means the current folder there.
        if matches!(part, Component::Prefix(_)) {
            continue;
        }
        let is_link = std::fs::symlink_metadata(&place).is_ok_and(|found| found.is_symlink());
        let real = place.canonicalize();
        if is_link && is_ours && !real.as_ref().is_ok_and(|real| real.starts_with(&folder)) {
            return Err("the project has a link there, which leads out of its folder".to_owned());
        }
        // What is not there yet can still be made, also a folder.
        place = real.unwrap_or(place);
    }
    Ok(())
}

/// A result must not land on top of the data it was made from.
fn keep_data(project: &Project, file: &Path) -> Result<(), String> {
    let folder = file.parent().filter(|folder| *folder != Path::new(""));
    let folder = folder.unwrap_or(Path::new("."));
    // A new file could still land in a folder with data.
    let Ok(file) = file.canonicalize().or_else(|_| folder.canonicalize()) else {
        return Ok(());
    };
    for node in &project.nodes {
        if let Kind::Data(location) = &node.kind
            && let Ok(data) = project.folder.join(location).canonicalize()
            && file.starts_with(data)
        {
            return Err(format!("that would change the data of `{}`", node.name));
        }
    }
    Ok(())
}

fn hand_out(wish: &Wish, result: &Exported) -> Result<(), String> {
    let name = &wish.node;
    let Some(file) = &wish.file else {
        return print(name, result);
    };
    let problem =
        |error: io::Error| format!("could not write `{name}` to `{}`: {error}", file.display());
    if result.kind == Type::Folder {
        return copy_folder(&result.path, file).map_err(problem);
    }
    let mut from = File::open(&result.path).map_err(problem)?;
    // Through a link, and into whatever is not a normal file, such as a device.
    let file = file.canonicalize().unwrap_or_else(|_| file.clone());
    if file.exists() && !file.is_file() {
        let mut to = File::options().write(true).open(&file).map_err(problem)?;
        return io::copy(&mut from, &mut to).map(|_| ()).map_err(problem);
    }
    // In one step at the end, so that nobody sees half a file.
    let folder = file.parent().filter(|folder| *folder != Path::new(""));
    let mut new = tempfile::Builder::new();
    let new = new.prefix(".cakrawala-");
    #[cfg(unix)]
    let new = new.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
    let mut to = new
        .tempfile_in(folder.unwrap_or(Path::new(".")))
        .map_err(problem)?;
    io::copy(&mut from, &mut to).map_err(problem)?;
    if let Ok(old) = std::fs::metadata(&file) {
        // A private file stays private.
        let access = old.permissions();
        to.as_file().set_permissions(access).map_err(problem)?;
    }
    moved::put(to.into_temp_path(), &file).map_err(problem)
}

fn copy_folder(from: &Path, to: &Path) -> io::Result<()> {
    if to.exists() && std::fs::read_dir(to)?.next().is_some() {
        return Err(io::Error::other("the folder is not empty"));
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let to = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &to)?;
        } else {
            // Not `fs::copy`, because ours cannot be changed and copies could not either.
            io::copy(&mut File::open(entry.path())?, &mut File::create_new(to)?)?;
        }
    }
    Ok(())
}

fn print(name: &str, result: &Exported) -> Result<(), String> {
    let written = || -> io::Result<bool> {
        let mut output = io::stdout().lock();
        if matches!(result.kind, Type::Value | Type::Choice) {
            // A line, whether or not the program ended it.
            let text = std::fs::read_to_string(&result.path)?;
            writeln!(output, "{}", show::value(text.trim_end()))?;
            return output.flush().map(|()| true);
        }
        drop(output);
        show::print(&mut File::open(&result.path)?)
    };
    match written() {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!(
            "`{name}` is not text, so it was not printed; write it to a file with `--out {name}=FILE`"
        )),
        // The next program in the pipe has seen enough, such as `head`.
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(()),
        Err(error) => Err(format!("could not print `{name}`: {error}")),
    }
}
