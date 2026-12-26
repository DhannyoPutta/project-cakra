//! `cakrawala wallet`: the user opens the wallet of a project for agents, sees
//! what they did with it and closes it. What is in it,
//! only the engine knows.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use cakrawala_engine::approval::visible;
use cakrawala_engine::database::limits;
use cakrawala_engine::ledger::Outcome;
use cakrawala_engine::project::{Project, command};
use cakrawala_engine::wallet::{Ended, Limits, PastRun, Refused, Standing, State, Wallet};
use console::{Alignment, measure_text_width, pad_str};

use crate::show::{To, count, needed, plain, short, size, when};
use crate::{ask, show, with};

const TO: To = To::Output;

/// How many runs to show.
const MOST: usize = 20;

/// How long a wallet stays open.
const OPEN: Duration = Duration::from_secs(24 * 3600);

/// How to write both.
const EXAMPLE: &str = "--data 20GB --time 30min";

/// The screen of `cakrawala wallet --help`. The first line and the lists come from clap.
const HELP: &str = "\
{about-with-newline}
Without options, it shows the wallet. To open one for 24 hours, give both:
cakrawala wallet --data 20GB --time 30min

{usage-heading} {usage}

{all-args}";

#[derive(clap::Args)]
#[command(help_template = HELP)]
pub struct Options {
    /// The folder that contains cakrawala.toml
    #[arg(default_value = ".")]
    pub folder: PathBuf,
    /// Open it with so much data to go through, such as 20GB
    #[arg(long, value_name = "SIZE", value_parser = data)]
    data: Option<u64>,
    /// Open it with so much time for its steps, such as 30min
    #[arg(long, value_name = "TIME", value_parser = time)]
    time: Option<Duration>,
    /// Close it now. What an agent still runs in this project stops
    #[arg(long, conflicts_with_all = ["data", "time"])]
    close: bool,
}

fn data(text: &str) -> Result<u64, String> {
    limits::size(text)
}

/// In a terminal, nobody wants to write a space.
fn time(text: &str) -> Result<Duration, String> {
    let end = text.find(|c: char| !c.is_ascii_digit());
    let (number, unit) = text.split_at(end.unwrap_or(text.len()));
    limits::time(&format!("{number} {}", unit.trim_start()))
}

/// Loads the project only where its name is needed, so that a mistake in there keeps
/// nobody from closing the wallet.
pub fn main(options: &Options) -> bool {
    if !options.close {
        return with(&options.folder, |project| {
            let wallet = find(options)?;
            let text = match (options.data, options.time) {
                (None, None) => state(options, project, &wallet),
                _ => open(options, project, &wallet),
            };
            text.map(|text| println!("{text}"))
        });
    }
    let closed = find(options).and_then(|wallet| {
        let closed = wallet.close();
        closed.map_err(|refused| why_not(&refused))
    });
    match &closed {
        Ok(()) => println!("The wallet is closed."),
        // Whoever has only lost the project file can still close it.
        Err(_) if show::no_project(&options.folder) => {}
        Err(message) => eprintln!("{}", plain(message)),
    }
    closed.is_ok()
}

fn find(options: &Options) -> Result<Wallet, String> {
    let wallet = Wallet::new(&ask::home()?, &options.folder);
    wallet.map_err(|error| format!("could not find the wallet: {error}"))
}

fn state(options: &Options, project: &Project, wallet: &Wallet) -> Result<String, String> {
    let name = plain(&project.name);
    let open = command(&format!("wallet {EXAMPLE}"), &options.folder);
    let state = match wallet.state() {
        Ok(state) => state,
        Err(Refused::Missing | Refused::OtherProject) => {
            return Ok(format!(
                "{name} has no wallet, so an agent that is connected with `cakrawala mcp` gets nothing here\n\
                 {} An agent that can use a terminal can go around this.\n\n\
                 Open one: {open}",
                TO.yellow("!")
            ));
        }
        Err(Refused::Damaged) => {
            return Err(format!(
                "The wallet of {name} is damaged or from an older Cakrawala, so nobody can use it here\n\n\
                 Open a new one: {open}\n\
                 Or remove it:   {}",
                command("wallet --close", &options.folder)
            ));
        }
        Err(refused) => return Err(why_not(&refused)),
    };
    let screen = screen(&name, &state);
    match state.standing {
        Standing::Open => Ok(screen),
        Standing::Closed | Standing::Ended => Ok(format!("{screen}\n\nOpen it again: {open}")),
    }
}

fn screen(name: &str, state: &State) -> String {
    let ends = when(state.limits.ends).replacen(' ', " at ", 1);
    let standing = match state.standing {
        Standing::Open => format!("open until {ends}"),
        Standing::Closed => "closed".to_owned(),
        Standing::Ended => format!("ended {ends}"),
    };
    let (data, all) = (state.data_used as f64, state.limits.data as f64);
    let bar = TO.bar(part(data, all), To::blue);
    let mut text = format!(
        "{name}  {standing}\n\n  data  {bar}  {} of {}",
        size(data),
        size(all)
    );
    let bar = TO.bar(
        part(
            state.time_used.as_secs_f64(),
            state.limits.time.as_secs_f64(),
        ),
        To::blue,
    );
    let time = of_time(state.time_used, state.limits.time);
    text += &format!("\n  time  {bar}  {time}");

    // A line without a branch is for the questions of an agent, which are no runs.
    let runs = state.runs.iter().filter(|run| !run.branch.is_empty());
    let mut runs: Vec<[String; 7]> = runs.map(cells).collect();
    let earlier = runs.len().saturating_sub(MOST);
    runs.truncate(MOST);
    // The newest is the last one, next to where the user types.
    runs.reverse();
    if runs.is_empty() {
        return text;
    }
    text.push('\n');
    if earlier > 0 {
        let more = format!("{} before these", count(earlier, "run"));
        text += &format!("\n  {}", TO.grey(more));
    }
    text + &table(&runs)
}

/// Without a limit, everything is used.
fn part(used: f64, all: f64) -> f64 {
    if all > 0.0 { used / all } else { 1.0 }
}

/// Such as `1 of 30 minutes`, in the unit in which the user said it.
fn of_time(used: Duration, all: Duration) -> String {
    let words = limits::time_in_words(all);
    let number = words
        .split(' ')
        .next()
        .and_then(|number| number.parse().ok());
    let one: f64 = all.as_secs_f64() / number.unwrap_or(1.0);
    let shown = match short(used.as_secs_f64() / one.max(1.0)) {
        nothing if nothing == "0" && !used.is_zero() => "less than 0.1".to_owned(),
        shown => shown,
    };
    format!("{shown} of {words}")
}

/// When, the branch, the steps, how it ended, the data, the time, and why.
fn cells(run: &PastRun) -> [String; 7] {
    let when = when(run.started);
    let when = when.strip_prefix("today ").unwrap_or(&when).to_owned();
    let data = size(run.data as f64);
    let start = |word: &str| {
        (
            when,
            visible(&run.branch),
            steps(&run.steps),
            word.to_owned(),
        )
    };
    let ((when, branch, steps, word), data, took, why) = match run.ended {
        Some(Ended::Refused) => {
            let needs = match run.data {
                0 => String::new(),
                needs => format!("it needs {}", needed(needs)),
            };
            // It took nothing, so this is where the numbers are for the others.
            (start("refused"), String::new(), String::new(), needs)
        }
        Some(Ended::Run(outcome)) => {
            let word = match outcome {
                Outcome::Done => "done",
                Outcome::Stopped => "stopped",
                Outcome::Failed | Outcome::Over(_) => "failed",
            };
            let why = match run.message.strip_prefix("failed: ") {
                // Then it is clear which one failed.
                Some(failed) if failed == run.steps => "",
                Some(failed) => failed,
                None => &run.message,
            };
            (start(word), data, about(run.time), visible(why))
        }
        // It still runs, or its server was killed. Nobody knows which.
        None => {
            let took = match run.time.is_zero() {
                true => String::new(),
                false => about(run.time),
            };
            (start("not ended"), data, took, String::new())
        }
    };
    [when, branch, steps, word, data, took, why]
}

fn table(runs: &[[String; 7]]) -> String {
    let width = |column: usize| {
        let cells = runs.iter().map(|run| measure_text_width(&run[column]));
        cells.max().unwrap_or(0)
    };
    let widths = [0, 1, 2, 3, 4, 5].map(width);
    let mut text = String::new();
    for run in runs {
        let cell = |column: usize, gap: usize| {
            let room = widths[column] + gap;
            pad_str(&run[column], room, Alignment::Left, None).into_owned()
        };
        let word = cell(3, 3);
        let word = match &run[3][..] {
            "done" => TO.green(word),
            "refused" => TO.yellow(word),
            "not ended" => TO.blue(word),
            _ => TO.red(word),
        };
        let mut line = format!(
            "  {}{}{}{word}{}",
            cell(0, 2),
            cell(1, 2),
            cell(2, 2),
            cell(4, 3)
        );
        if !run[5].is_empty() {
            line += &cell(5, 2);
        }
        if !run[6].is_empty() {
            line += &TO.grey(&run[6]).to_string();
        }
        text += &format!("\n{}", line.trim_end());
    }
    text
}

/// The names of one or two steps, or of the first one of more.
fn steps(names: &str) -> String {
    if names.is_empty() {
        return "nothing to run".to_owned();
    }
    let names = visible(names);
    // The wallet itself has only the first ones of many.
    let more = names.rsplit_once(" and ").and_then(|(listed, more)| {
        let more: usize = more.strip_suffix(" more")?.parse().ok()?;
        Some((listed, more))
    });
    let (listed, more) = more.unwrap_or((&names, 0));
    match listed.split(", ").count().saturating_add(more) {
        0..=2 => names,
        all => {
            let first = listed.split(", ").next().unwrap_or_default();
            format!("{first} and {} more", all - 1)
        }
    }
}

/// Such as `38 s` or `12 min`, because nobody compares these.
fn about(time: Duration) -> String {
    match time.as_secs_f64().ceil() as u64 {
        seconds @ 0..60 => format!("{seconds} s"),
        seconds @ 60..3600 => format!("{} min", seconds / 60),
        seconds => format!("{} h {} min", seconds / 3600, seconds % 3600 / 60),
    }
}

fn open(options: &Options, project: &Project, wallet: &Wallet) -> Result<String, String> {
    let before = wallet.state().ok();
    let before = before.filter(|state| state.standing == Standing::Open);
    let known = before.as_ref().map(|state| &state.limits);
    let data = options.data.or(known.map(|limits| limits.data));
    let time = options.time.or(known.map(|limits| limits.time));
    let (Some(data), Some(time)) = (data, time) else {
        return Err(format!(
            "To open a wallet, say how much of both: `{EXAMPLE}`"
        ));
    };
    if is_from_an_agent() {
        return Err("An agent started this, and only you can open a wallet".to_owned());
    }
    if !ask::can_answer() {
        let why = "A wallet has to be opened in a terminal, because only you can do that";
        return Err(why.to_owned());
    }
    let limits = Limits {
        data,
        time,
        ends: SystemTime::now() + OPEN,
    };
    eprint!("{}", question(&project.name, &limits, before.as_ref()));
    if !ask::yes() {
        let what = if before.is_some() {
            "changed"
        } else {
            "opened"
        };
        return Err(format!("Nothing was {what}."));
    }
    wallet.fill(&limits).map_err(|refused| why_not(&refused))?;
    Ok(To::Output.green("The wallet is open.").to_string())
}

/// Claude Code says so to whatever it starts. That stops an agent that means well, and
/// no other one.
pub fn is_from_an_agent() -> bool {
    std::env::var_os("CLAUDE_CODE_CHILD_SESSION").is_some_and(|value| !value.is_empty())
}

/// The end of the matter for the user. What another wallet can repair is not here.
fn why_not(refused: &Refused) -> String {
    match refused {
        Refused::BadLimits(why) => (*why).to_owned(),
        Refused::Newer => {
            "A newer Cakrawala made the wallet of this project. Update this one".to_owned()
        }
        Refused::Unusable(reason) => format!("The wallet cannot be used now: {reason}"),
        Refused::Missing | Refused::OtherProject => "This project has no wallet".to_owned(),
        _ => "The wallet of this project is damaged".to_owned(),
    }
}

/// What to read before the answer.
fn question(name: &str, limits: &Limits, before: Option<&State>) -> String {
    let to = To::Errors;
    let name = plain(&name);
    let until = when(limits.ends).replacen(' ', " at ", 1);
    let data = to.bold(size(limits.data as f64));
    let time = to.bold(limits::time_in_words(limits.time));
    let mark = to.yellow("!");
    // Nothing comes back when an open wallet gets other limits.
    let used = before.map_or(String::new(), |before| {
        let (data, time) = (size(before.data_used as f64), about(before.time_used));
        format!("\n                 ({data} and {time} of that are used already)")
    });
    let is_over =
        |before: &&State| before.data_used >= limits.data || before.time_used >= limits.time;
    let nothing = before.filter(is_over).map_or(String::new(), |before| {
        let used = match before.data_used >= limits.data {
            true => format!("{} are", size(before.data_used as f64)),
            false => format!("{} are", about(before.time_used)),
        };
        format!("\n  {mark} {used} used already, so an agent cannot run anything with this.")
    });
    let act = if before.is_some() { "Change" } else { "Open" };
    format!(
        "{name}: until {until}, an agent may

  run steps      up to {data} to go through, and {time}{used}
  see your data  up to 20 rows at a time, which its company receives
                 (none with `cakrawala mcp --no-rows`)
  change files   in a branch, which you accept or not

  It has to ask you before it starts a new program, or reads another web
  address or a file outside this project.

  {mark} An agent that can use a terminal can go around this.{nothing}

{act} it? [y/N] "
    )
}
