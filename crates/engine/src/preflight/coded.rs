//! What the code of Python steps says about their work: gives `guess.rs` the code and the
//! data of today, and puts together what the screens show. Starts nothing.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use super::{Look, Unknown, question};
use crate::command::{Command, Type};
use crate::complexity::{Amount, Basis, Grade, Growth, Kind, Learned, PER_VALUE, Part, Work};
use crate::files::{self, Belongs};
use crate::guess::{self, About, Heavy, Own, Takes, Today, Told, Untold};
use crate::project::{Input, Kind as NodeKind, Node, Project};
use crate::recipe::is_remote;
use crate::scout::Scout;

/// See the fields of `Preflight` with these names.
#[derive(Default)]
pub(super) struct Coded<'a> {
    pub steps: BTreeMap<&'a str, Result<Work, Unknown>>,
    pub heavy: BTreeMap<&'a str, Heavy>,
    pub goes_in: BTreeMap<&'a str, Work>,
}

/// One input as it is today. What nobody knows is missing.
#[derive(Default)]
struct Size {
    rows: Option<f64>,
    columns: f64,
    basis: Basis,
    /// Whether anyone counted its columns, so that they can be shown.
    is_table: bool,
    /// What there is to go through, and to write out for the step first.
    through: Option<Amount>,
    written: Amount,
    /// How many files are in it, if it is a folder.
    files: Option<f64>,
    /// It is one value, which stays one value with more data.
    is_value: bool,
}

/// Reads the code of every Python step. `steps` is what is known without it, and
/// `tables` has the sizes of the tables that go in, by question.
pub(super) fn read<'a>(
    look: &Look<'_>,
    steps: &[(&'a str, Result<Work, Unknown>)],
    tables: &BTreeMap<String, Work>,
) -> Coded<'a> {
    let mut coded = Coded::default();
    let mut left = guess::MOST_TOGETHER;
    // What comes out of the steps that were read so far.
    let mut results: BTreeMap<(&str, &str), Size> = BTreeMap::new();
    for (name, known) in steps {
        let mut nodes = look.project.nodes.iter();
        let Some(node) = nodes.find(|node| node.name == *name) else {
            continue;
        };
        let NodeKind::Command(command) = &node.kind else {
            continue;
        };
        let Some(python) = &command.python else {
            continue;
        };
        let names: Vec<&str> = node.sources().into_keys().collect();
        let sizes: Vec<Size> = names
            .iter()
            .map(|name| size(look, node, name, tables, &results))
            .collect();
        let today = Together::of(&sizes, &names, command);

        let Some(about) = about(look.project, node, command, &python.code, &names, all_bytes)
        else {
            continue;
        };
        let told = guess::read(about, &mut left);
        let told = match told {
            Ok(told) => told,
            Err(untold) => {
                // What changed since the last run says more than that.
                if !matches!(known, Ok(_) | Err(Unknown::Changed(..))) {
                    coded.steps.insert(name, Err(Unknown::Untold(untold)));
                }
                if known.is_err() && today.through.is_some() {
                    coded.goes_in.insert(name, today.work(Vec::new(), None));
                }
                continue;
            }
        };
        let Some(growth) = today.growth(told.growth) else {
            continue;
        };
        for result in command.gives.keys() {
            let size = Size {
                rows: told
                    .rows_of(result, &today.each)
                    .zip(today.runs)
                    .map(|(rows, runs)| rows * runs),
                // Most tables come out about as wide as they go in.
                columns: today.each.iter().map(|one| one.columns).fold(1.0, f64::max),
                basis: Basis::Guessed,
                ..Size::default()
            };
            results.insert((name, result), size);
        }
        let parts = today.parts(&told);
        let guessed = parts.clone().map(|parts| today.work(parts, Some(growth)));
        let work = match known {
            Ok(work) => {
                let is_other = work.since.is_some() || work.learned == Some(Learned::Scaled);
                let known = work.clone().growing(growth, parts.as_deref());
                let has_several = sizes.iter().filter(|size| !size.is_value).count() > 1;
                Ok(match is_other && has_several && growth > Growth::ONCE {
                    true => {
                        let parts = parts.iter().flatten();
                        known.at_least(parts.map(|part| part.amount.weight()).sum())
                    }
                    false => known,
                })
            }
            Err(_) => match (parts, today.through) {
                (Some(parts), Some(_)) => Ok(today.work(parts, Some(growth))),
                _ => {
                    if today.through.is_some() {
                        coded.goes_in.insert(name, today.work(Vec::new(), None));
                    }
                    Err(Unknown::Unseen(growth))
                }
            },
        };
        let heavy = told.heavy(&today.each).or_else(|| {
            let (heavy, more) = told.repeats(&today.each)?;
            let part = more * today.runs? / guessed?.amount().weight();
            makes_heavy(work.as_ref().ok()?, part).then(|| heavy.clone())
        });
        coded.steps.insert(name, work);
        if let Some(heavy) = heavy {
            coded.heavy.insert(name, heavy);
        }
    }
    coded
}

/// Whether a step is medium or heavier, and would be lighter without this part of its work.
fn makes_heavy(work: &Work, part: f64) -> bool {
    let rest = Amount {
        extra: work.amount().weight() * (1.0 - part.clamp(0.0, 1.0)),
        ..Amount::default()
    };
    let grade = work.amount().grade();
    grade >= Grade::Medium && rest.grade() < grade
}

/// See `preflight::mistakes`.
pub(super) fn mistakes(project: &Project) -> Vec<(&str, Untold)> {
    let mut left = guess::MOST_TOGETHER;
    let mut mistakes = Vec::new();
    for node in &project.nodes {
        let NodeKind::Command(command) = &node.kind else {
            continue;
        };
        let Some(python) = &command.python else {
            continue;
        };
        let names: Vec<&str> = node.sources().into_keys().collect();
        // No mistake depends on how much there is in a folder.
        let Some(about) = about(project, node, command, &python.code, &names, file_bytes) else {
            continue;
        };
        if let Err(untold) = guess::read(about, &mut left)
            && untold.why.is_mistake()
        {
            mistakes.push((&node.name[..], untold));
        }
    }
    mistakes
}

/// All inputs of a step together.
struct Together {
    /// What one run gets, in the order of the inputs.
    each: Vec<Today>,
    /// How often it runs, which only a step with `for_each` does more than once. Nothing if
    /// nobody knows how many files there are.
    runs: Option<f64>,
    is_for_each: bool,
    /// What every one of those runs gets besides its file. Nothing for other steps, and if
    /// that is no data.
    others: Option<Amount>,
    rows: f64,
    columns: f64,
    basis: Basis,
    /// Nothing if one of them is not known.
    through: Option<Amount>,
    written: Amount,
}

impl Together {
    fn of(sizes: &[Size], names: &[&str], command: &Command) -> Self {
        let is_each = |name: &&str| command.for_each.as_deref() == Some(name);
        let mut folders = sizes.iter().zip(names).filter(|(_, name)| is_each(name));
        let runs = folders.next().map_or(Some(1.0), |(size, _)| size.files);
        let each = sizes.iter().zip(names).map(|(size, name)| Today {
            rows: match is_each(name) {
                true => size.rows.zip(runs).map(|(rows, runs)| rows / runs.max(1.0)),
                false => size.rows,
            },
            columns: size.columns.max(1.0),
        });
        let tables = || sizes.iter().filter(|size| size.is_table);
        let largest = tables().max_by(|one, other| {
            one.rows
                .unwrap_or(0.0)
                .total_cmp(&other.rows.unwrap_or(0.0))
        });
        Self {
            each: each.collect(),
            runs,
            is_for_each: command.for_each.is_some(),
            others: {
                let others = sizes.iter().zip(names);
                let others = others.filter(|(size, name)| !is_each(name) && !size.is_value);
                let others = others.map(|(size, _)| size.through.unwrap_or_default());
                let others: Vec<Amount> = others.collect();
                let has_some = command.for_each.is_some() && !others.is_empty();
                has_some.then(|| others.into_iter().sum())
            },
            rows: tables().filter_map(|size| size.rows).sum(),
            columns: largest.map_or(0.0, |size| size.columns),
            basis: sizes
                .iter()
                .map(|size| size.basis)
                .max()
                .unwrap_or_default(),
            through: sizes.iter().map(|size| size.through).sum(),
            written: sizes.iter().map(|size| size.written).sum(),
        }
    }

    /// How the work of all runs together grows, if one of them grows like this. More data
    /// can be more files or larger ones, and only up to here both are the same. If each run
    /// goes through another table too, the work is that of all files times all of its rows.
    fn growth(&self, one: Growth) -> Option<Growth> {
        match (self.is_for_each, one.power) {
            (false, _) => Some(one),
            (true, 0) => Some(Growth::ONCE),
            (true, 1) if self.others.is_some() => Some(Growth { power: 2, ..one }),
            (true, 1) => Some(one),
            (true, _) => None,
        }
    }

    fn parts(&self, told: &Told) -> Option<Vec<Part>> {
        let (mut parts, runs) = (told.parts(&self.each)?, self.runs?);
        for part in &mut parts {
            part.amount.extra *= runs;
            part.growth = self.growth(part.growth)?;
        }
        if let Some(others) = self.others {
            // The first time is counted with the rest of the data.
            let extra = others.weight() * (runs - 1.0).max(0.0);
            parts.push(Part {
                kind: Kind::Through,
                amount: Amount {
                    extra,
                    ..Amount::default()
                },
                growth: Growth {
                    power: 2,
                    log: false,
                },
                rows: self.rows,
            });
        }
        Some(parts)
    }

    /// The work with these parts of the code, and with going through the data itself.
    fn work(&self, mut parts: Vec<Part>, growth: Option<Growth>) -> Work {
        let once = Growth::ONCE.min(growth.unwrap_or(Growth::ONCE));
        for (kind, amount) in [
            (Kind::Through, self.through.unwrap_or_default()),
            (Kind::Save, self.written),
        ] {
            parts.push(Part {
                kind,
                amount,
                growth: once,
                rows: self.rows,
            });
        }
        Work {
            rows: self.rows,
            columns: self.columns as usize,
            basis: self.basis,
            parts,
            by_code: growth,
            ..Work::default()
        }
    }
}

/// How much there is of an input. Of several sources, the largest counts.
fn size(
    look: &Look<'_>,
    node: &Node,
    name: &str,
    tables: &BTreeMap<String, Work>,
    results: &BTreeMap<(&str, &str), Size>,
) -> Size {
    let sources = node.inputs.iter().filter(|input| input.name == name);
    let sizes = sources.map(|input| size_of(look, node, input, tables, results));
    let larger = |one: Size, other: Size| {
        if one.through.is_none() || other.through.is_none() {
            return Size::default();
        }
        match one.rows >= other.rows {
            true => one,
            false => other,
        }
    };
    sizes.reduce(larger).unwrap_or_default()
}

fn size_of(
    look: &Look<'_>,
    node: &Node,
    input: &Input,
    tables: &BTreeMap<String, Work>,
    results: &BTreeMap<(&str, &str), Size>,
) -> Size {
    let (output, kind) = look.project.source(input);
    if let Some(table) = tables.get(&question(node, input)) {
        let sum = |kind| {
            let parts = table.parts.iter().filter(|part| part.kind == kind);
            parts.map(|part| part.amount).sum::<Amount>()
        };
        let is_far = look.project.data_location(input).is_some_and(is_remote);
        let is_written = match &node.kind {
            NodeKind::Command(command) => is_far || command.converts(&input.name, kind),
            _ => false,
        };
        return Size {
            rows: Some(table.rows),
            columns: table.columns as f64,
            basis: table.basis,
            is_table: true,
            through: Some(sum(Kind::Through)),
            written: match is_written {
                true => sum(Kind::Save),
                false => Amount::default(),
            },
            files: None,
            is_value: false,
        };
    }
    if let Some(files) = files_of(look, input).filter(|_| !kind.is_table()) {
        let visible = files.0.keys().filter(|name| files::is_visible_file(name));
        let bytes = files.bytes() as f64;
        return Size {
            rows: Some(bytes / guess::PER_LINE),
            columns: 1.0,
            through: Some(Amount {
                bytes,
                ..Amount::default()
            }),
            files: Some(visible.count() as f64),
            ..Size::default()
        };
    }
    let guessed = results.get(&(&input.node[..], output));
    let rows = match kind {
        // One line of text, whatever is in it.
        Type::Value | Type::Choice => Some(1.0),
        _ => guessed.and_then(|size| size.rows),
    };
    let columns = guessed.map_or(1.0, |size| size.columns);
    Size {
        rows,
        columns,
        basis: Basis::Guessed,
        is_value: matches!(kind, Type::Value | Type::Choice),
        through: rows.map(|rows| Amount {
            bytes: rows * columns * PER_VALUE,
            ..Amount::default()
        }),
        ..Size::default()
    }
}

/// How the files look that an input is, if they are there and anyone may look.
fn files_of(look: &Look<'_>, input: &Input) -> Option<files::Look> {
    match look.project.data_location(input) {
        Some(location) if is_remote(location) => None,
        Some(location) => {
            let path = look.may_look(input, location).ok()?;
            files::look(&path, Belongs::ToUser).ok()
        }
        None => {
            let (path, _) = look.saved(input).ok()??;
            files::look(&path, Belongs::ToStore).ok()
        }
    }
}

/// Everything about a step that its code is read with. Nothing if the code is hidden, or
/// not in the project.
fn about(
    project: &Project,
    node: &Node,
    command: &Command,
    path: &str,
    names: &[&str],
    bytes: fn(&Place, &str) -> Option<u64>,
) -> Option<About> {
    let place = Place {
        folder: project.folder.clone(),
        scout: project.scout.clone(),
    };
    let code = match project.unsaved.get(path) {
        Some(code) => code.text.clone().into_bytes(),
        None => place.read(path)?,
    };
    let takes = |name: &&str| {
        if command.for_each.as_deref() == Some(name) {
            return Takes::File;
        }
        let input = node.inputs.iter().find(|input| input.name == **name);
        match input.map(|input| project.source(input).1) {
            Some(kind) if kind.is_table() => Takes::Table,
            Some(Type::Value | Type::Choice) => Takes::Value,
            Some(Type::Folder) => Takes::Folder,
            _ => Takes::File,
        }
    };
    let uses = command.uses.iter().filter_map(|path| {
        let bytes = bytes(&place, path)?;
        Some((path.clone(), bytes))
    });
    Some(About {
        path: path.to_owned(),
        code,
        inputs: names
            .iter()
            .map(|name| ((*name).to_owned(), takes(name)))
            .collect(),
        settings: command.settings.clone(),
        gives: command.gives.clone(),
        uses: uses.collect(),
        own: {
            let path = path.to_owned();
            Box::new(move |from, module| place.module(&path, from, module))
        },
    })
}

/// The size of a file, or of everything in a folder. That can be a lot of files.
fn all_bytes(place: &Place, path: &str) -> Option<u64> {
    let look = files::look(&place.open(path)?, Belongs::ToUser).ok()?;
    Some(look.bytes())
}

/// Only the size of a file. Already asking whether a folder has links that lead outside goes
/// through all of it.
fn file_bytes(place: &Place, path: &str) -> Option<u64> {
    let is_folder = place.folder.join(path).is_dir();
    (!is_folder).then(|| all_bytes(place, path))?
}

/// The folder of the project, and how to look around in it.
struct Place {
    folder: PathBuf,
    scout: Scout,
}

impl Place {
    /// The full path of something in the project, if it is really there and not hidden.
    fn open(&self, path: &str) -> Option<PathBuf> {
        let mut parts = Path::new(path).components();
        if !parts.all(|part| matches!(part, Component::Normal(_) | Component::CurDir)) {
            return None;
        }
        let full = self.folder.join(path);
        let outside = self.scout.outside(&full, &self.folder).ok()?;
        let is_hidden =
            self.scout.is_for_agent() && !self.scout.hidden(&self.folder, path).ok()?.is_empty();
        (outside.is_empty() && !is_hidden).then_some(full)
    }

    /// A little more than anyone reads, so that too long can be told from that.
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let full = self.open(path)?;
        // Opening something else could wait for ever.
        full.is_file().then_some(())?;
        let mut code = Vec::new();
        let file = std::fs::File::open(full).ok()?;
        let most = guess::MOST_BYTES as u64 + 1;
        file.take(most).read_to_end(&mut code).ok()?;
        Some(code)
    }

    /// Finds a module where Python would: next to the file of the step, or for one with dots
    /// next to the file that asks.
    fn module(&self, step: &str, from: &str, module: &str) -> Own {
        let dots = module.chars().take_while(|c| *c == '.').count();
        let mut folder: Vec<&str> = match dots {
            0 => step,
            _ => from,
        }
        .split('/')
        .collect();
        for _ in 0..dots.max(1) {
            if folder.pop().is_none() {
                return Own::No;
            }
        }
        let names = module[dots..].split('.').filter(|name| !name.is_empty());
        folder.extend(names);
        let path = folder.join("/");
        for path in [format!("{path}/__init__.py"), format!("{path}.py")] {
            let full = self.folder.join(&path);
            if !self.scout.may_look(&full, &self.folder).unwrap_or(false) {
                return Own::File(path, None);
            }
            // Also a broken link, or one that leads outside, stands in the way of others.
            if full.symlink_metadata().is_ok() {
                let code = self.read(&path);
                return Own::File(path, code);
            }
        }
        match self.folder.join(&path).is_dir() {
            true if !path.is_empty() => Own::File(path, None),
            _ => Own::No,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `check` reads the code too, and has no use for these sizes.
    #[test]
    fn only_an_estimate_looks_into_the_folders_that_a_step_uses() {
        let folder = tempfile::tempdir().expect("a folder");
        let write = |name: &str, text: &str| {
            std::fs::write(folder.path().join(name), text).expect("write");
        };
        std::fs::create_dir(folder.path().join("words")).expect("a folder");
        write("words/a.txt", &"a word\n".repeat(20_000));
        write("list.txt", "a\nb\n");
        let place = Place {
            folder: folder.path().to_owned(),
            scout: Scout::default(),
        };
        assert_eq!(all_bytes(&place, "words"), Some(140_000));
        assert_eq!(file_bytes(&place, "words"), None);
        for bytes in [all_bytes, file_bytes] {
            assert_eq!(bytes(&place, "list.txt"), Some(4));
            assert_eq!(bytes(&place, "nothing"), None);
        }
    }
}
