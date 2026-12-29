mod approve;
mod ask;
mod board;
mod clear;
mod connect;
mod diff;
mod guess;
mod heavy;
mod history;
mod mcp;
mod parts;
mod preflight;
mod progress;
mod proposal;
mod run;
mod show;
mod status;
mod trial;
mod wallet;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cakrawala_engine::Problem;
use cakrawala_engine::command::Type;
use cakrawala_engine::duck::{self, Duck};
use cakrawala_engine::minder;
use cakrawala_engine::project::{self, Input, Kind, Project};
use cakrawala_engine::sandbox;
use cakrawala_engine::views;
use clap::{Parser, Subcommand};

use show::{count, plain};

/// Know before you run.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run every step that is not up to date
    Run(run::Options),
    /// Say how heavy a project is, without running anything
    Preflight {
        /// The folder that contains cakrawala.toml
        #[arg(default_value = ".")]
        folder: PathBuf,
        /// Show every step and the four parts of the grade
        #[arg(long)]
        all: bool,
    },
    /// Show for each step whether it is up to date
    Status {
        /// The folder that contains cakrawala.toml
        #[arg(default_value = ".")]
        folder: PathBuf,
    },
    /// Say why a step would run again
    Why {
        node: String,
        /// The folder that contains cakrawala.toml
        #[arg(default_value = ".")]
        folder: PathBuf,
    },
    /// Print what a step printed the last time it ran
    Log {
        node: String,
        /// The folder that contains cakrawala.toml
        #[arg(default_value = ".")]
        folder: PathBuf,
    },
    /// Delete saved results that the project does not use any more
    Clear {
        /// Also empty the caches that its steps still use
        #[arg(long)]
        caches: bool,
        /// Also delete what the project was in earlier runs. You can then not look back at them
        #[arg(long)]
        history: bool,
        /// The folder that contains cakrawala.toml
        #[arg(default_value = ".")]
        folder: PathBuf,
    },
    /// Look back at earlier runs, compare them, and bring one back
    History(history::Options),
    /// Allow a project to run programs, without running it
    Approve {
        /// Look at what an agent wants to do in this branch
        #[arg(long, value_name = "NAME")]
        branch: Option<String>,
        /// The folder that contains cakrawala.toml
        #[arg(default_value = ".")]
        folder: PathBuf,
    },
    /// Set up a database that a project needs, once per computer
    Connect {
        /// What the project calls the database
        name: String,
        /// The folder that contains cakrawala.toml
        #[arg(default_value = ".")]
        folder: PathBuf,
    },
    /// Open the project in your browser, to look at it and run it
    Board(board::Options),
    /// Check a project for mistakes and show its nodes in run order
    Check {
        /// The folder that contains cakrawala.toml
        #[arg(default_value = ".")]
        folder: PathBuf,
    },
    /// List the charts and numbers that can be on a card of a view, and what each one takes
    Parts {
        /// Only this one, such as `histogram`. `card` says how to write a card, and `style` how to change colours, scales and more
        name: Option<String>,
    },
    /// Try a program on a piece of its data, to see how heavy it would be on all of it
    ///
    /// The program really runs, several times, but no result is kept.
    Try {
        /// The step to try
        step: String,
        /// The folder that contains cakrawala.toml
        #[arg(default_value = ".")]
        folder: PathBuf,
    },
    /// Say how much an AI agent may run in a project, and see what it did with that
    Wallet(wallet::Options),
    /// See what an AI agent proposes to change in a project, and take it or not
    Proposal {
        /// The one to look at. Without a name, all are listed
        name: Option<String>,
        /// The folder that contains cakrawala.toml
        #[arg(default_value = ".")]
        folder: PathBuf,
        /// Refuse it for good. The agent can read the reason, if you give one
        #[arg(long, value_name = "REASON", requires = "name")]
        refuse: Option<Option<String>>,
    },
    /// Let an AI agent work in a project, inside of what its wallet allows
    ///
    /// An agent program starts this itself and speaks the Model Context Protocol (MCP)
    /// with it.
    Mcp {
        /// The folder that contains cakrawala.toml
        #[arg(default_value = ".")]
        folder: PathBuf,
        /// Show the agent no rows and no values from the data
        #[arg(long)]
        no_rows: bool,
    },
    /// Check that the tools Cakrawala needs are installed
    Doctor,
    /// Runs one job for the engine, which starts this itself
    #[command(hide = true)]
    Worker,
    /// Ends the programs of steps if Cakrawala crashes
    #[command(hide = true)]
    Minder,
    /// Locks itself in and then becomes the program of a step
    #[command(hide = true)]
    Sandbox {
        #[arg(last = true)]
        words: Vec<OsString>,
    },
}

fn main() -> ExitCode {
    let healthy = match Cli::parse().command {
        Command::Run(options) => return run::main(&options),
        Command::Board(options) => return board::main(&options),
        Command::Preflight { folder, all } => with(&folder, |project| {
            preflight::preflight(&folder, project, all).map(|text| println!("{text}"))
        }),
        Command::Status { folder } => with(&folder, |project| {
            status::status(project).map(|text| println!("{text}"))
        }),
        Command::Why { node, folder } => with(&folder, |project| {
            status::why(project, &node).map(|text| println!("{text}"))
        }),
        Command::Log { node, folder } => {
            with(&folder, |project| status::log(&folder, project, &node))
        }
        Command::Clear {
            caches,
            history,
            folder,
        } => {
            let also = clear::Also { caches, history };
            with(&folder, |project| clear::clear(&folder, project, also))
        }
        Command::Approve { branch, folder } => with(&folder, |project| {
            let done = match branch {
                Some(name) => approve::branch(&folder, project, &name),
                None => ask::approve(&folder, project),
            };
            done.map(|text| println!("{text}"))
        }),
        Command::Connect { name, folder } => {
            with(&folder, |project| connect::connect(&folder, project, &name))
        }
        Command::Try { step, folder } => {
            with(&folder, |project| trial::attempt(&folder, project, &step))
        }
        Command::Wallet(options) => wallet::main(&options),
        Command::History(options) => history::main(options),
        Command::Proposal {
            name,
            folder,
            refuse,
        } => {
            let (refuse, folder) = proposal::reason(refuse, folder);
            let (name, folder) = proposal::what(name, folder);
            if show::no_project(&folder) {
                return ExitCode::FAILURE;
            }
            let half = proposal::interrupted(&folder);
            // The list needs no data, and one missing file would hide it.
            let load = match (&name, &refuse) {
                (None, None) => project::load_without_data,
                _ => project::load,
            };
            with_loaded(load(&folder), |project| {
                let done = match (name, refuse) {
                    (Some(name), Some(why)) => {
                        proposal::refuse(&folder, project, &name, why, &half)
                    }
                    (Some(name), None) => proposal::show(&folder, project, &name, &half),
                    (None, Some(_)) => Err(proposal::which(&folder)),
                    (None, None) => proposal::all(&folder, project),
                };
                done.map(|text| show::say(&text))
            })
        }
        Command::Check { folder } => check(&folder),
        Command::Parts { name } => match parts::text(name.as_deref()) {
            Ok(text) => {
                show::say(&text);
                true
            }
            Err(message) => {
                eprintln!("{}", plain(&message));
                false
            }
        },
        Command::Mcp { folder, no_rows } => return mcp::main(&folder, !no_rows),
        Command::Doctor => doctor(),
        Command::Worker => return duck::worker::main(),
        Command::Minder => return minder::main(),
        Command::Sandbox { words } => return sandbox::main(words),
    };
    if healthy {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Loads a project, or prints what is wrong with it.
fn load(folder: &Path) -> Option<Project> {
    if show::no_project(folder) {
        return None;
    }
    usable(project::load(folder))
}

/// The project with the logins, or prints what is wrong with it.
fn usable(loaded: Result<Project, Vec<Problem>>) -> Option<Project> {
    let mut project = loaded.map_err(|problems| show::problems(&problems)).ok()?;
    use_logins(&mut project);
    Some(project)
}

/// Finds the user's logins for the databases of a project. Without them,
/// everything that needs none still works.
fn use_logins(project: &mut Project) {
    if let Ok(logins) = ask::logins() {
        project.use_logins(&logins);
    }
}

/// Loads a project and does something with it. Prints what went wrong.
fn with(folder: &Path, act: impl FnOnce(&Project) -> Result<(), String>) -> bool {
    load(folder).is_some_and(|project| does(&project, act))
}

/// The same with a project that was loaded in another way.
fn with_loaded(
    loaded: Result<Project, Vec<Problem>>,
    act: impl FnOnce(&Project) -> Result<(), String>,
) -> bool {
    usable(loaded).is_some_and(|project| does(&project, act))
}

fn does(project: &Project, act: impl FnOnce(&Project) -> Result<(), String>) -> bool {
    let done = act(project);
    if let Err(message) = &done {
        eprintln!("{}", plain(message));
    }
    done.is_ok()
}

fn own_program() -> Result<PathBuf, String> {
    std::env::current_exe()
        .map_err(|error| format!("could not find the program of Cakrawala: {error}"))
}

/// DuckDB and the minder run in processes of their own, which are this program
/// again.
fn engine() -> Result<Duck, String> {
    let program = own_program()?;
    minder::use_program(program.clone());
    Ok(Duck::new(program))
}

fn check(folder: &Path) -> bool {
    let Some(project) = load(folder) else {
        return false;
    };
    println!(
        "{}: {}, longest chain {}\n",
        plain(&project.name),
        count(project.nodes.len(), "node"),
        project.depth
    );
    let width = project
        .nodes
        .iter()
        .map(|node| node.name.len())
        .max()
        .unwrap_or(0);
    for node in &project.nodes {
        let (kind, location) = match &node.kind {
            Kind::Data(location) => ("data", location.clone()),
            Kind::Sql { path, .. } => ("sql", path.clone()),
            Kind::Remote(remote) => ("sql", format!("{} in {}", remote.path, remote.connection)),
            Kind::Command(command) => match &command.python {
                Some(python) => ("python", python.code.clone()),
                None => ("run", command.run.join(" ")),
            },
        };
        let from = |input: &Input| match &input.output {
            Some(output) => format!("{}.{output}", input.node),
            None => input.node.clone(),
        };
        let mut inputs: Vec<(&str, String)> = Vec::new();
        for input in &node.inputs {
            match inputs.iter_mut().find(|(name, _)| *name == input.name) {
                // Whichever of them runs.
                Some((_, sources)) => *sources += &format!(" or {}", from(input)),
                None => inputs.push((&input.name, from(input))),
            }
        }
        let inputs: Vec<String> = inputs.into_iter().map(|(_, sources)| sources).collect();
        let from = if inputs.is_empty() {
            String::new()
        } else {
            format!("  <- {}", inputs.join(", "))
        };
        let gives = match project.outputs[&node.name].values().next() {
            Some(Type::Choice) => "  -> yes or no",
            _ => "",
        };
        let says = node.after.iter().filter_map(|after| {
            let answer = after.answer?;
            Some(format!("{} says {answer}", after.node))
        });
        let says: Vec<String> = says.collect();
        let only = match &says[..] {
            [] => String::new(),
            says => format!("  only if {}", says.join(" and ")),
        };
        let inside = match project.runs_inside(&node.name) {
            [] => String::new(),
            steps => format!("  (runs inside {})", steps.join(", ")),
        };
        let location = plain(&location);
        println!(
            "  {:<width$}  {kind:<6}  {location}{from}{gives}{only}{inside}",
            node.name
        );
    }
    // A run does not look at them.
    let mut views = views::all(folder, Some(&project.outputs));
    views.extend(views::charts::all(folder, Some(&project.outputs)));
    let drawn = board::cards::draw(&project, &views, engine);
    let mistakes = preflight::mistakes(&project);
    if !mistakes.is_empty() {
        eprint!("\n{mistakes}");
    }
    let warnings = [&project.warnings[..], &drawn.warnings].concat();
    if !warnings.is_empty() {
        eprintln!();
        for warning in &warnings {
            eprintln!("{}", plain(warning));
        }
        eprintln!("\n{}", count(warnings.len(), "warning"));
    }
    let mut in_views = views::problems(folder, &views);
    in_views.extend(drawn.problems);
    in_views.sort();
    // Two things on a card can have the same reason.
    in_views.dedup();
    if !in_views.is_empty() {
        eprintln!();
        show::problems(&in_views);
    }
    in_views.is_empty()
}

fn doctor() -> bool {
    let mut healthy = true;
    for check in cakrawala_engine::doctor::run() {
        match check.result {
            Ok(detail) => println!("ok       {:<8} {detail}", check.name),
            Err(reason) => {
                healthy = false;
                println!("missing  {:<8} {reason}", check.name);
            }
        }
    }
    healthy
}
