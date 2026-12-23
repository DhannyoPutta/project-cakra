use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cakrawala_engine::duck;
use cakrawala_engine::minder;
use cakrawala_engine::project::{self, Input, Kind};
use clap::{Parser, Subcommand};

/// Know before you run.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check a project for mistakes and show its nodes in run order
    Check {
        /// The folder that contains cakrawala.toml
        #[arg(default_value = ".")]
        folder: PathBuf,
    },
    /// Check that the tools Cakrawala needs are installed
    Doctor,
    /// Runs one job for the engine, which starts this itself
    #[command(hide = true)]
    Worker,
    /// Ends the programs of steps if Cakrawala crashes
    #[command(hide = true)]
    Minder,
}

fn main() -> ExitCode {
    let healthy = match Cli::parse().command {
        Command::Check { folder } => check(&folder),
        Command::Doctor => doctor(),
        Command::Worker => return duck::worker::main(),
        Command::Minder => return minder::main(),
    };
    if healthy {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn check(folder: &Path) -> bool {
    let project = match project::load(folder) {
        Ok(project) => project,
        Err(problems) => {
            for problem in &problems {
                eprintln!("{problem}");
            }
            eprintln!("\n{}", count(problems.len(), "problem"));
            return false;
        }
    };
    println!(
        "{}: {}, longest chain {}\n",
        project.name,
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
            Kind::Command(command) => match &command.python {
                Some(python) => ("python", python.code.clone()),
                None => ("run", command.run.join(" ")),
            },
        };
        let from = |input: &Input| match &input.output {
            Some(output) => format!("{}.{output}", input.node),
            None => input.node.clone(),
        };
        let inputs: Vec<String> = node.inputs.iter().map(from).collect();
        let from = if inputs.is_empty() {
            String::new()
        } else {
            format!("  <- {}", inputs.join(", "))
        };
        let inside = match project.runs_inside(&node.name) {
            [] => String::new(),
            steps => format!("  (runs inside {})", steps.join(", ")),
        };
        println!(
            "  {:<width$}  {kind:<6}  {location}{from}{inside}",
            node.name
        );
    }
    if !project.warnings.is_empty() {
        eprintln!();
        for warning in &project.warnings {
            eprintln!("{warning}");
        }
        eprintln!("\n{}", count(project.warnings.len(), "warning"));
    }
    true
}

fn count(number: usize, thing: &str) -> String {
    let plural = if number == 1 { "" } else { "s" };
    format!("{number} {thing}{plural}")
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
