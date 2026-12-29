//! Draws each card of the views and each chart of the canvas once for `cakrawala check`, in the same way as the board, and
//! names those that would only show a reason there. Nothing here starts a step.
//!
//! A picture is not looked at, because only a browser can say whether it can be shown. Only the
//! page knows whether the ends in a style leave anything to see.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use cakrawala_engine::Problem;
use cakrawala_engine::approval::visible;
use cakrawala_engine::duck::{Across, Drawn, Duck};
use cakrawala_engine::parts::{Body, Show};
use cakrawala_engine::project::{Kind, Node, Project};
use cakrawala_engine::recipe::is_remote;
use cakrawala_engine::status::Standing;
use cakrawala_engine::store::Store;
use cakrawala_engine::views::{self, Card, Mistake, Shows, Style, View};

use super::calls::No;
use super::parts::{self, Layer, Of, Scene};
use super::state::Seen;

/// How long one card may take, and all of them together. On the board, whoever waits for a chart
/// can leave, but a check has to end by itself.
const PATIENCE: Duration = Duration::from_secs(10);
const PATIENCE_FOR_ALL: Duration = Duration::from_secs(60);

/// Of a table, if the card does not say how many. The same as in the page.
const ROWS: usize = 5;

/// What the page says itself about a chart made of layers (`page/src/views/layers.ts` and
/// `page/src/parts/chart/plot.ts`).
const DIFFERENT: &str = "These do not fit into one chart, because one has dates or numbers from left to right, and another one has something else.";
/// Steps of a database cannot have `save`.
const KEEPS: &str =
    "Add a chart of it on the canvas. Then it keeps its result, and this card can show it too.";
const NOTHING: &str = "There is nothing to draw yet, because no row has a number.";

/// What drawing the cards found out.
#[derive(Default)]
pub struct Found {
    pub problems: Vec<Problem>,
    /// About cards that nobody knows anything about.
    pub warnings: Vec<Problem>,
}

/// Without anything to draw, `engine` is not asked for.
pub fn draw(
    project: &Project,
    views: &[View],
    engine: impl FnOnce() -> Result<Duck, String>,
) -> Found {
    draw_in(project, views, engine, (PATIENCE, PATIENCE_FOR_ALL))
}

fn draw_in(
    project: &Project,
    views: &[View],
    engine: impl FnOnce() -> Result<Duck, String>,
    (for_one, for_all): (Duration, Duration),
) -> Found {
    let mut found = Found::default();
    let cards = views
        .iter()
        .flat_map(|view| view.cards.iter().map(move |card| (view, card)));
    let cards =
        cards.filter(|(_, card)| card.mistake.is_none() && !drawn_from(&card.shows).is_empty());
    let cards: Vec<(&View, &Card)> = cards.collect();
    if cards.is_empty() {
        return found;
    }
    let own = cards[0].0.folder;
    let mut warn = |file: &str, line: Option<usize>, message: String| {
        let warning = Problem::new(file, line, format!("warning: {message}"));
        found.warnings.push(warning);
    };
    let began = Instant::now();
    let names = cards.iter().flat_map(|(_, card)| drawn_from(&card.shows));
    let needs_steps = names
        .map(parts::step_of)
        .any(|(step, _)| !is_data(project, step));
    let engine = match engine() {
        Ok(engine) => engine,
        Err(why) => {
            warn(own, None, format!("no card was drawn: {why}"));
            return found;
        }
    };
    let look = |stop: &AtomicBool| Seen::for_views(project.clone(), needs_steps, &engine, stop);
    let seen = match in_time(for_all, look) {
        Some(Ok(seen)) => Arc::new(seen),
        Some(Err(why)) => {
            warn(own, None, format!("no card was drawn: {why}"));
            return found;
        }
        None => {
            let why = "no card was drawn, because reading the data takes too long";
            warn(own, None, why.to_owned());
            return found;
        }
    };
    // Nothing may be deleted before all of them are drawn.
    let has_results = seen.all_results().next().is_some();
    let _in_use = has_results.then(|| Store::new(&project.folder).in_use());
    for (place, (view, card)) in cards.iter().enumerate() {
        let left = for_all.saturating_sub(began.elapsed());
        if left.is_zero() {
            let rest = cards.len() - place;
            let why = format!(
                "{rest} of {} cards were not drawn, because all of them together take too long",
                cards.len()
            );
            warn(own, None, why);
            break;
        }
        let look = |stop: &AtomicBool| {
            let scene = Scene {
                folder: &project.folder,
                engine: &engine,
                stop,
                of: Of::Look(&seen),
            };
            mistakes(scene, &seen, card)
        };
        match in_time(for_one.min(left), look) {
            Some(Err(why)) => warn(
                &view.file(),
                Some(card.line),
                format!("nobody knows whether this card can be drawn: {why}"),
            ),
            Some(Ok(mistakes)) => {
                let problem = |one: Mistake| Problem::new(&view.file(), one.line, one.message);
                found.problems.extend(mistakes.into_iter().map(problem));
            }
            None => warn(
                &view.file(),
                Some(card.line),
                "nobody knows whether this card can be drawn, because it takes too long".to_owned(),
            ),
        }
    }
    found
}

/// The results that somebody has to read to draw a card.
fn drawn_from(shows: &Shows) -> Vec<&str> {
    let mut names = shows.results();
    let picture = shows.picture.as_deref();
    if let Some(place) = names.iter().position(|name| Some(*name) == picture) {
        names.swap_remove(place);
    }
    names
}

fn is_data(project: &Project, step: &str) -> bool {
    let mut nodes = project.nodes.iter();
    nodes.any(|node| node.name == step && matches!(node.kind, Kind::Data(_)))
}

/// Does something that ends early when it is told to stop. Nothing if it took longer than that.
fn in_time<T>(most: Duration, work: impl FnOnce(&AtomicBool) -> T) -> Option<T> {
    let stop = AtomicBool::new(false);
    let (is_done, done) = mpsc::channel::<()>();
    let found = thread::scope(|scope| {
        let stop = &stop;
        scope.spawn(move || {
            if done.recv_timeout(most) == Err(RecvTimeoutError::Timeout) {
                stop.store(true, Ordering::SeqCst);
            }
        });
        let found = work(stop);
        drop(is_done);
        found
    });
    (!stop.load(Ordering::SeqCst)).then_some(found)
}

/// What the board would say on a card instead of showing something. Fails if the engine has
/// trouble that is not about the card.
fn mistakes(scene: Scene<'_>, seen: &Seen, card: &Card) -> Result<Vec<Mistake>, String> {
    let Shows {
        value,
        across,
        draw,
        show,
        table,
        rows,
        style,
        ..
    } = &card.shows;
    let mut found = Vec::new();
    let mut trouble = None;
    let mut look = |names: &[&str], line: usize, draw: &dyn Fn() -> Result<(), Wrong>| {
        let wrong = match are_there(scene, seen, names) {
            Ok(true) => draw().err(),
            Ok(false) => None,
            Err(message) => Some(Wrong::from(message)),
        };
        match wrong {
            Some(wrong) if wrong.is_engine => trouble = Some(wrong.message),
            Some(wrong) => found.push(Mistake {
                line: Some(wrong.line.unwrap_or(line)),
                message: wrong.message,
            }),
            None => {}
        }
    };
    if let Some(name) = value {
        look(&[name], card.line, &|| one_value(scene, name));
    }
    if let Some(Style::Named(name)) = style {
        look(&[name], card.line, &|| {
            let (step, result) = parts::step_of(name);
            parts::look(scene, step, result)?;
            Ok(())
        });
    }
    if let Some(across) = across.as_ref().filter(|_| !draw.is_empty()) {
        let names: Vec<&str> = draw.iter().map(|layer| &layer.from[..]).collect();
        look(&names, card.line, &|| layers(scene, across, draw));
    }
    if let Some(show) = show {
        let names: Vec<&str> = show.results().map(|(_, name)| name).collect();
        look(&names, show.line, &|| part(scene, show));
    }
    if let Some(name) = table {
        look(&[name], card.line, &|| {
            let (step, result) = parts::step_of(name);
            parts::rows(scene, step, result, 0, Some(rows.unwrap_or(ROWS)))?;
            Ok(())
        });
    }
    match trouble {
        // What is surely wrong is worth more.
        Some(why) if found.is_empty() => Err(why),
        _ => Ok(found),
    }
}

/// Why something cannot be shown, with its line if it is not that of the card.
struct Wrong {
    line: Option<usize>,
    message: String,
    /// Whether it says nothing about the card.
    is_engine: bool,
}

impl From<String> for Wrong {
    fn from(message: String) -> Self {
        Self {
            line: None,
            message,
            is_engine: false,
        }
    }
}

impl From<No> for Wrong {
    fn from(No(_, word, message): No) -> Self {
        Self {
            is_engine: word == parts::NO_ENGINE,
            ..message.into()
        }
    }
}

/// Whether there is something of each to show now. If not, that is no mistake: a step did not run
/// yet, or the user has to allow something first. It is one if no run would ever change it.
fn are_there(scene: Scene<'_>, seen: &Seen, names: &[&str]) -> Result<bool, String> {
    let Some(project) = &seen.project else {
        return Ok(false);
    };
    let mut are_there = true;
    for name in names {
        let (step, result) = parts::step_of(name);
        if is_data(project, step) {
            are_there &= seen.may_show(step);
            continue;
        }
        let results = scene.results(step);
        let is_there = result.map_or(!results.is_empty(), |result| results.contains_key(result));
        if !is_there && is_inside(project, seen, step) {
            let mut nodes = project.nodes.iter();
            let is_of_database =
                nodes.any(|node| node.name == step && matches!(node.kind, Kind::Remote(_)));
            let help = match is_of_database {
                true => KEEPS,
                false => "To show it here, add `save = true` to it in `cakrawala.toml`.",
            };
            let name = visible(name);
            return Err(format!(
                "`{name}` runs inside other steps and has no result of its own. {help}"
            ));
        }
        are_there &= is_there;
    }
    Ok(are_there)
}

/// Whether a step runs only as a part of others.
fn is_inside(project: &Project, seen: &Seen, step: &str) -> bool {
    if let Some(standings) = &seen.standings {
        let mut standings = standings.iter();
        return standings.any(|(name, is)| name == step && matches!(is, Standing::Inside(_)));
    }
    // Before a look at the data, nobody knows whether a file on the web changes, and then a step
    // that reads it can run by itself.
    let is_web = |node: &Node| matches!(&node.kind, Kind::Data(at) if is_remote(at));
    !project.nodes.iter().any(is_web) && !project.runs_inside(step).is_empty()
}

/// A large value.
fn one_value(scene: Scene<'_>, name: &str) -> Result<(), Wrong> {
    let (step, result) = parts::step_of(name);
    let results = scene.results(step);
    let saved = result.map_or_else(|| results.values().next(), |result| results.get(result));
    if saved.is_some_and(|saved| !saved.kind.is_table()) {
        return Ok(());
    }
    let table = parts::table_of(scene, step, result)?;
    let glance = parts::table(name, table, scene.engine, scene.stop);
    // If it could not be read, the board does not say why.
    if glance.is_some_and(|glance| glance.get("look").is_none() && !glance["rows"].is_null()) {
        let name = visible(name);
        let message = format!("`{name}` is a table. A large value needs one row with one column");
        return Err(message.into());
    }
    Ok(())
}

/// A chart made of layers.
fn layers(scene: Scene<'_>, across: &str, draw: &[views::Layer]) -> Result<(), Wrong> {
    let mut all: Vec<Drawn> = Vec::new();
    for layer in draw {
        let (step, result) = parts::step_of(&layer.from);
        let mut columns = layer.columns.iter().cloned();
        let wanted = Layer {
            result: result.map(str::to_owned),
            way: layer.way,
            across: across.to_owned(),
            column: columns.next().unwrap_or_default(),
            upper: columns.next(),
            past: None,
        };
        let drawn = parts::drawn(scene, step, wanted);
        all.push(drawn.map_err(|no| Wrong {
            line: Some(layer.line),
            ..no.into()
        })?);
    }
    let kind = |drawn: &Drawn| match drawn.across {
        Across::Day | Across::Time => Across::Time,
        other => other,
    };
    if all.windows(2).any(|two| kind(&two[0]) != kind(&two[1])) {
        return Err(DIFFERENT.to_owned().into());
    }
    let mut points = all.iter().flat_map(|drawn| &drawn.points);
    match points.any(|(_, numbers)| numbers.iter().any(Option::is_some)) {
        true => Ok(()),
        false => nothing(scene, draw.iter().map(|layer| &layer.from[..]), NOTHING),
    }
}

/// A ready-made part.
fn part(scene: Scene<'_>, show: &Show) -> Result<(), Wrong> {
    match parts::figure(scene, show.clone(), scene.stop)?.body {
        Body::Nothing { why } => nothing(scene, show.tables().map(|(_, name)| name), &why),
        _ => Ok(()),
    }
}

/// There is nothing to draw. That is no mistake of the card if a table has no rows, such as one
/// with the errors of today.
fn nothing<'a>(
    scene: Scene<'_>,
    mut names: impl Iterator<Item = &'a str>,
    why: &str,
) -> Result<(), Wrong> {
    let has_no_rows = names.any(|name| {
        let (step, result) = parts::step_of(name);
        let found = parts::rows(scene, step, result, 0, Some(1));
        found.is_ok_and(|found| found["rows"].as_array().is_some_and(Vec::is_empty))
    });
    match has_no_rows {
        true => Ok(()),
        false => Err(why.to_owned().into()),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    use std::fs::{self, Permissions};
    use std::os::unix::fs::PermissionsExt;

    use cakrawala_engine::project;

    /// A project with this view, and what drawing it with this program instead of DuckDB finds.
    fn drawn_by(script: &str, view: &str, limits: (Duration, Duration)) -> Found {
        let folder = tempfile::tempdir().expect("folder");
        let write = |name: &str, text: &str| {
            fs::write(folder.path().join(name), text).expect("written");
        };
        write(
            "cakrawala.toml",
            "[project]\nname = \"p\"\nformat = 1\n[nodes.a]\ndata = \"a.csv\"\n",
        );
        write("a.csv", "n\n1\n");
        write("worker", script);
        let program = folder.path().join("worker");
        fs::set_permissions(&program, Permissions::from_mode(0o700)).expect("allowed");
        fs::create_dir(folder.path().join(views::FOLDER)).expect("folder");
        write("views/v.toml", view);
        let project = project::load(folder.path()).expect("a project");
        let views = views::all(folder.path(), Some(&project.outputs));
        draw_in(&project, &views, || Ok(Duck::new(program)), limits)
    }

    fn said(found: &Found) -> Vec<String> {
        assert_eq!(found.problems, []);
        found.warnings.iter().map(ToString::to_string).collect()
    }

    /// The card can be right, so nobody should look for a mistake in it.
    #[test]
    fn trouble_with_duckdb_is_no_mistake_of_a_card() {
        let limits = (PATIENCE, PATIENCE_FOR_ALL);
        let script = "#!/bin/sh\necho no memory >&2\nexit 1\n";
        let found = drawn_by(script, "[[card]]\ntable = \"a\"\n", limits);
        assert_eq!(
            said(&found),
            [
                "views/v.toml:1: warning: nobody knows whether this card can be drawn: \
              DuckDB ended unexpectedly (exit status: 1): no memory"
            ]
        );
    }

    /// A project from somebody else can have a card that never ends, or very many.
    #[test]
    fn a_card_that_never_ends_does_not_hold_up_the_check() {
        let began = Instant::now();
        let limits = (Duration::from_millis(600), Duration::from_millis(1000));
        let view = "[[card]]\ntable = \"a\"\n".repeat(3);
        let found = drawn_by("#!/bin/sh\nexec sleep 100\n", &view, limits);
        assert!(began.elapsed() < Duration::from_secs(20));
        assert_eq!(
            said(&found),
            [
                "views/v.toml:1: warning: nobody knows whether this card can be drawn, because it takes too long",
                "views/v.toml:3: warning: nobody knows whether this card can be drawn, because it takes too long",
                "views: warning: 1 of 3 cards were not drawn, because all of them together take too long",
            ]
        );
    }
}
