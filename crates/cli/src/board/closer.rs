//! Looking closer at what a step gave: which files there are, what each of them is, a part of
//! one, and what the tables of the project say about them.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use cakrawala_engine::command::Type;
use cakrawala_engine::complexity::Amount;
use cakrawala_engine::duck::{Start, Wanted};
use cakrawala_engine::looking;
use cakrawala_engine::project::Project;
use cakrawala_engine::run::Source;
use cakrawala_engine::shown;
use cakrawala_engine::store::Store;
use cakrawala_engine::things::{self, Place, Thing, ways};
use serde::Deserialize;
use serde_json::{Value, json};

use super::calls::No;
use super::parts::{Scene, asks_before, failed, no_result, place_of, table_of, trouble};
use crate::show::size;

/// One file of a result.
#[derive(Deserialize)]
pub struct Which {
    pub result: Option<String>,
    /// As the list has it. Nothing if the result is one file.
    pub name: Option<String>,
    /// The kind that the user chose, if it is not what it looks like.
    pub read_as: Option<String>,
    /// The number of an earlier run.
    pub past: Option<i64>,
    /// Whether the user knows how much there is to read.
    #[serde(default)]
    pub knows: bool,
}

/// A part of it.
#[derive(Deserialize)]
pub struct Asking {
    #[serde(flatten)]
    pub which: Which,
    /// What the reader of its format understands.
    pub ask: Value,
}

fn files_of(scene: Scene<'_>, step: &str, result: Option<&str>) -> Result<Place, No> {
    let (at, inside) = (shown::files_at, shown::files_in);
    place_of(scene, step, result, |kind| !kind.is_table(), at, inside)
}

/// Nothing may be deleted while it is read. Data is not ours.
macro_rules! in_use {
    ($scene:ident, $step:ident) => {
        let store = Store::new($scene.folder);
        let _in_use = (!$scene.results($step).is_empty()).then(|| store.in_use());
    };
}

/// All files of a result. `is_alone` is one that has no folder, and so no name.
pub fn things(scene: Scene<'_>, step: &str, result: Option<&str>) -> Result<Value, No> {
    in_use!(scene, step);
    match files_of(scene, step, result)? {
        Place::Folder(folder) => {
            let all = things::list(&folder).map_err(|error| trouble(error.to_string()))?;
            let mut all = json!(all);
            all["is_alone"] = json!(false);
            Ok(all)
        }
        place @ Place::Alone(_) => {
            let thing = Thing::open(&place, None, step).map_err(no_result)?;
            Ok(json!({
                "is_alone": true, "names": [thing.called], "bytes": [thing.bytes], "left_out": 0,
            }))
        }
    }
}

/// What a file is.
pub fn about(scene: Scene<'_>, step: &str, which: &Which, stop: &AtomicBool) -> Result<Value, No> {
    in_use!(scene, step);
    let thing = thing_of(scene, step, which)?;
    let about = looking::about(&thing, which.read_as.as_deref(), which.knows, stop);
    or_asks(about)
}

pub fn part(scene: Scene<'_>, step: &str, wanted: Asking, stop: &AtomicBool) -> Result<Value, No> {
    in_use!(scene, step);
    let Asking { which, ask } = wanted;
    let thing = thing_of(scene, step, &which)?;
    let part = looking::read(&thing, which.read_as.as_deref(), ask, which.knows, stop);
    or_asks(part)
}

fn thing_of(scene: Scene<'_>, step: &str, which: &Which) -> Result<Thing, No> {
    let place = files_of(scene, step, which.result.as_deref())?;
    Thing::open(&place, which.name.as_deref(), step).map_err(no_result)
}

/// The answer, or how much there is to read for it, in the words that a large table has too.
fn or_asks(answer: Result<Value, looking::No>) -> Result<Value, No> {
    let bytes = match answer {
        Ok(answer) => return Ok(answer),
        Err(looking::No::Wrong(why)) => return Err(trouble(why)),
        Err(looking::No::Heavy(bytes)) => bytes as f64,
    };
    let amount = Amount {
        bytes,
        ..Amount::default()
    };
    let grade = amount.grade();
    Ok(json!({ "asks": {
        "words": grade.to_string(), "grade": grade.to_string(), "work": size(bytes),
    } }))
}

/// So many rows tell whether a column has names of files.
const SAMPLE: usize = 50;

/// So many tables are looked into, the nearest ones first.
const MOST_TABLES: usize = 40;

/// The longest path of a file, and the longest word about it, in characters.
const LONGEST: usize = 300;

/// The tables near a step with a column that names its files, such as the labels or what a model
/// says about each picture.
pub fn tables_about(
    scene: Scene<'_>,
    step: &str,
    result: Option<&str>,
    stop: &AtomicBool,
) -> Result<Value, No> {
    in_use!(scene, step);
    let Place::Folder(folder) = files_of(scene, step, result)? else {
        return Ok(json!([]));
    };
    let all = things::list(&folder).map_err(|error| trouble(error.to_string()))?;
    let known = Known::new(&all.names);
    let seen = scene.seen();
    let project = seen.as_ref().and_then(|seen| seen.project.as_ref());
    let Some(project) = project else {
        return Ok(json!([]));
    };
    let mut tables = Vec::new();
    let near = near(project, step, Type::is_table);
    for one in near.into_iter().take(MOST_TABLES) {
        let Near { step, result, .. } = one;
        in_use!(scene, step);
        let Ok(source) = table_of(scene, step, result) else {
            continue;
        };
        // One that cannot be read says so where it is shown.
        let Ok(start) = scene.engine.peek(some(source, Vec::new(), SAMPLE), stop) else {
            continue;
        };
        let Some(file) = known.column_in(&start, one.is_connected) else {
            continue;
        };
        let columns = start.columns.iter().enumerate();
        let columns = columns.filter(|(column, _)| *column != file);
        let columns = columns.map(
            |(_, (name, kind))| json!({ "name": name, "type": kind, "is_number": is_number(kind) }),
        );
        tables.push(json!({
            "step": step, "result": result, "file": start.columns[file].0,
            "columns": columns.collect::<Vec<_>>(),
        }));
    }
    Ok(json!(tables))
}

/// So many folders are looked into. Each of them can have half a million files.
const MOST_FOLDERS: usize = 10;

/// The other way round: the folders near a table with the files that one of its columns names. So a
/// table of the worst guesses can show as the pictures that they are about.
pub fn files_named(
    scene: Scene<'_>,
    step: &str,
    result: Option<&str>,
    stop: &AtomicBool,
) -> Result<Value, No> {
    in_use!(scene, step);
    let source = table_of(scene, step, result)?;
    let start = scene
        .engine
        .peek(some(source, Vec::new(), SAMPLE), stop)
        .map_err(failed)?;
    let seen = scene.seen();
    let project = seen.as_ref().and_then(|seen| seen.project.as_ref());
    let Some(project) = project else {
        return Ok(json!([]));
    };
    let mut folders = Vec::new();
    let near = near(project, step, |kind| !kind.is_table()).into_iter();
    let near = near.filter_map(|one| match files_of(scene, one.step, one.result) {
        Ok(Place::Folder(folder)) => Some((one, folder)),
        _ => None,
    });
    for (one, folder) in near.take(MOST_FOLDERS) {
        let Near { step, result, .. } = one;
        in_use!(scene, step);
        // One that is gone by now says so where it is shown.
        let Ok(all) = things::list(&folder) else {
            continue;
        };
        if let Some(file) = Known::new(&all.names).column_in(&start, one.is_connected) {
            let file = &start.columns[file].0;
            folders.push(json!({ "step": step, "result": result, "file": file }));
        }
    }
    Ok(json!(folders))
}

/// So many files of a folder are looked at to find those that belong together. A large folder has
/// mostly files of one kind. So many are told.
const MOST_LOOKED_AT: usize = 50;
const MOST_BESIDE: usize = 40;

/// The files of other steps that one moves through like this one, the nearest steps first. So the
/// genes and the reads can lie on the genome, whichever steps they come from.
pub fn beside(scene: Scene<'_>, step: &str, which: &Which, stop: &AtomicBool) -> Result<Value, No> {
    in_use!(scene, step);
    let wrong = |_| trouble("nobody knows what this file is".to_owned());
    let (_, shape) = looking::seems(&thing_of(scene, step, which)?).map_err(wrong)?;
    let seen = scene.seen();
    let project = seen.as_ref().and_then(|seen| seen.project.as_ref());
    let Some(project) = project else {
        return Ok(json!([]));
    };
    let mut files = Vec::new();
    let its_own = step;
    for one in near(project, step, |kind| !kind.is_table()) {
        let Near { step, result, .. } = one;
        // The files beside it in the same folder are in `things`.
        if step == its_own {
            continue;
        }
        in_use!(scene, step);
        // One that is not there yet says so where it is shown.
        let Ok(place) = files_of(scene, step, result) else {
            continue;
        };
        let names = match &place {
            Place::Alone(_) => vec![None],
            Place::Folder(folder) => match things::list(folder) {
                Ok(all) => all.names.into_iter().map(Some).collect(),
                Err(_) => continue,
            },
        };
        for name in names.into_iter().take(MOST_LOOKED_AT) {
            if files.len() >= MOST_BESIDE || stop.load(SeqCst) {
                return Ok(json!(files));
            }
            let Ok(thing) = Thing::open(&place, name.as_deref(), step) else {
                continue;
            };
            if let Ok((kind, its)) = looking::seems(&thing)
                && its == shape
            {
                files.push(json!({
                    "step": step, "result": result, "name": name, "kind": kind, "bytes": thing.bytes,
                }));
            }
        }
    }
    Ok(json!(files))
}

struct Near<'a> {
    step: &'a str,
    result: Option<&'a str>,
    /// Steps lead from one to the other.
    is_connected: bool,
}

/// The results of the steps around one, the nearest ones first: those that use it, what else these
/// use, those that use them, what it is made from, and then all others. Data has no name for its
/// result. Only results of some kinds are wanted.
fn near<'a>(project: &'a Project, step: &'a str, wants: impl Fn(&Type) -> bool) -> Vec<Near<'a>> {
    let inputs = |name: &str| {
        let node = project.nodes.iter().find(move |node| node.name == name);
        let inputs = node.into_iter().flat_map(|node| &node.inputs);
        inputs.map(|input| &input.node[..])
    };
    let users = |name: &'a str| {
        let users = project.nodes.iter();
        let users = users.filter(move |node| node.inputs.iter().any(|input| input.node == name));
        users.map(|node| &node.name[..])
    };
    let mut names = vec![step];
    let mut add = |more: Vec<&'a str>| {
        for name in more {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names.clone()
    };
    let first = add(users(step).collect());
    let beside = add(first[1..].iter().flat_map(|name| inputs(name)).collect());
    add(beside[1..].iter().flat_map(|name| users(name)).collect());
    let connected = add(inputs(step).collect()).len();
    // A table with labels often lies beside the pictures, and no step uses both yet.
    let names = add(project.nodes.iter().map(|node| &node.name[..]).collect());
    let results = names.into_iter().enumerate().flat_map(|(at, name)| {
        let near = |result| Near {
            step: name,
            result,
            is_connected: at < connected,
        };
        let gives = project.outputs.get(name).into_iter().flatten();
        let tables = gives.filter(|(_, kind)| wants(kind));
        let mut tables: Vec<_> = tables.map(|(result, _)| near(Some(&result[..]))).collect();
        if tables.is_empty()
            && project
                .outputs
                .get(name)
                .is_none_or(|gives| gives.is_empty())
        {
            tables.push(near(None));
        }
        tables
    });
    results.collect()
}

fn some(source: Source, columns: Vec<String>, rows: usize) -> Wanted {
    Wanted {
        source,
        columns,
        skip: 0,
        rows,
        counts: false,
        characters: LONGEST,
        sift: cakrawala_engine::duck::Sift::default(),
    }
}

/// Whether a type of DuckDB holds numbers.
fn is_number(kind: &str) -> bool {
    let kind = kind.split('(').next().unwrap_or(kind);
    let integers = ["TINYINT", "SMALLINT", "INTEGER", "BIGINT", "HUGEINT"];
    let is_integer = integers.contains(&kind.strip_prefix('U').unwrap_or(kind));
    is_integer || ["FLOAT", "DOUBLE", "DECIMAL"].contains(&kind)
}

/// The files of a folder by their names.
struct Known<'a> {
    names: HashMap<&'a str, usize>,
    /// Without some of its folders, and without folder and ending, as many tables name them. Nothing
    /// for what several have.
    short: HashMap<&'a str, Option<usize>>,
}

impl<'a> Known<'a> {
    fn new(names: &'a [String]) -> Self {
        let mut short = HashMap::new();
        for (at, name) in names.iter().enumerate() {
            let ends = name.match_indices('/').map(|(slash, _)| &name[slash + 1..]);
            for way in ends.chain([without_ending(last(name))]) {
                match short.entry(way) {
                    Entry::Vacant(free) => _ = free.insert(Some(at)),
                    Entry::Occupied(taken) if *taken.get() == Some(at) => {}
                    Entry::Occupied(mut taken) => _ = taken.insert(None),
                }
            }
        }
        let names = names.iter().enumerate();
        Self {
            names: names.map(|(at, name)| (&name[..], at)).collect(),
            short,
        }
    }

    fn find(&self, value: &str) -> Option<usize> {
        let path = value.replace('\\', "/");
        let named = ways(&path).find_map(|way| self.names.get(way).copied());
        // Only all of a value can mean one in a folder that it does not say. Else `dog/9.png` would
        // be a picture of a cat.
        named.or_else(|| *self.short.get(&path[..])?)
    }

    /// The column of a table that names most of the files, if at least half of its values do. Of two
    /// that are as good, the first one. In many tables, the rows have numbers. Without a step that
    /// connects both, it is a coincidence that files are called like these.
    fn column_in(&self, start: &Start, is_connected: bool) -> Option<usize> {
        let share = |column: usize| {
            let values = start.rows.iter().filter_map(|row| row[column].as_deref());
            let (mut all, mut found) = (0, 0);
            for value in values {
                all += 1;
                let is_number = value.bytes().all(|byte| byte.is_ascii_digit());
                found += usize::from((is_connected || !is_number) && self.find(value).is_some());
            }
            (found * 2 >= all && found > 0).then_some(found)
        };
        let all = (0..start.columns.len()).filter_map(|column| Some((share(column)?, column)));
        let best = all.rev().max_by_key(|(found, _)| *found);
        best.map(|(_, column)| column)
    }
}

fn last(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

fn without_ending(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(start, _)| start)
}

/// Some columns of a table that has a row for each file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Telling {
    /// The result with the files.
    result: Option<String>,
    pub past: Option<i64>,
    from: From,
    /// The column of `from` with the name of the file.
    file: String,
    columns: Vec<String>,
    #[serde(default)]
    knows: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct From {
    step: String,
    result: Option<String>,
}

/// Nobody looks at more rows than there can be files.
const MOST_ROWS: usize = 500_000;

const MOST_COLUMNS: usize = 12;

/// `things` are the places of the files in the list, and each column has one value for each of
/// them. A file with several rows gets the first one.
pub fn told(scene: Scene<'_>, step: &str, wanted: Telling, stop: &AtomicBool) -> Result<Value, No> {
    in_use!(scene, step);
    let Telling {
        result,
        past: _,
        from,
        file,
        columns,
        knows,
    } = wanted;
    if columns.len() > MOST_COLUMNS {
        return Err(trouble(format!("at most {MOST_COLUMNS} columns at once")));
    }
    let Place::Folder(folder) = files_of(scene, step, result.as_deref())? else {
        return Err(no_result("this result is only one file"));
    };
    let all = things::list(&folder).map_err(|error| trouble(error.to_string()))?;
    let known = Known::new(&all.names);
    let step = &from.step[..];
    in_use!(scene, step);
    let source = table_of(scene, step, from.result.as_deref())?;
    if !knows && let Some(asks) = asks_before(scene.engine, &source, stop) {
        return Ok(json!({ "asks": asks }));
    }
    let picked = std::iter::once(file).chain(columns).collect();
    let start = scene
        .engine
        .peek(some(source, picked, MOST_ROWS), stop)
        .map_err(failed)?;
    let (mut things, mut rows, mut lost, mut again) = (Vec::new(), Vec::new(), 0, 0);
    let mut is_there = vec![false; all.names.len()];
    for (at, row) in start.rows.iter().enumerate() {
        match row[0].as_deref().and_then(|value| known.find(value)) {
            None => lost += 1,
            Some(thing) if is_there[thing] => again += 1,
            Some(thing) => {
                is_there[thing] = true;
                things.push(thing);
                rows.push(at);
            }
        }
    }
    let columns = start.columns.iter().enumerate().skip(1);
    let columns = columns.map(|(column, (name, kind))| {
        let values = rows.iter().map(|row| start.rows[*row][column].as_deref());
        match is_number(kind) {
            true => json!({ "name": name, "numbers": numbers(values) }),
            false => {
                let (words, at) = words(values);
                json!({ "name": name, "words": words, "at": at })
            }
        }
    });
    let columns: Vec<Value> = columns.collect();
    Ok(json!({
        "things": things, "columns": columns,
        "rows": start.rows.len(), "lost": lost, "again": again, "has_more": start.has_more,
    }))
}

/// What is no number, such as `nan`, is nothing.
fn numbers<'a>(values: impl Iterator<Item = Option<&'a str>>) -> Vec<Option<f64>> {
    let number = |value: &str| value.parse().ok().filter(|number: &f64| number.is_finite());
    values.map(|value| value.and_then(number)).collect()
}

/// Each word once, and which one each file has. Labels repeat thousands of times.
fn words<'a>(values: impl Iterator<Item = Option<&'a str>>) -> (Vec<&'a str>, Vec<Option<usize>>) {
    let mut words = Vec::new();
    let mut known = HashMap::new();
    let at = values.map(|value| {
        value.map(|word| {
            *known.entry(word).or_insert_with(|| {
                words.push(word);
                words.len() - 1
            })
        })
    });
    let at = at.collect();
    (words, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_can_name_a_file_in_many_ways() {
        let names = ["cat/1.png", "cat/2.png", "dog/2.png"].map(str::to_owned);
        let known = Known::new(&names);
        for (value, at) in [
            ("cat/1.png", Some(0)),
            ("/data/photos/dog/2.png", Some(2)),
            ("photos\\cat\\2.png", Some(1)),
            ("1", Some(0)),
            // Without the folder, but only one file ends like that.
            ("1.png", Some(0)),
            ("dog/9.png", None),
            ("/x/1.png", None),
            // Two files are called like that.
            ("2", None),
            ("2.png", None),
            ("3", None),
            ("", None),
        ] {
            assert_eq!(known.find(value), at, "{value}");
        }
    }

    #[test]
    fn words_stand_there_once() {
        let (words, at) = words([Some("cat"), None, Some("dog"), Some("cat")].into_iter());
        assert_eq!(words, ["cat", "dog"]);
        assert_eq!(at, [Some(0), None, Some(1), Some(0)]);
        let got = numbers([Some("0.5"), Some("nan"), None, Some("x")].into_iter());
        assert_eq!(got, [Some(0.5), None, None, None]);
    }

    #[test]
    fn types_with_numbers_are_known() {
        for kind in ["DOUBLE", "UBIGINT", "DECIMAL(5,2)", "INTEGER"] {
            assert!(is_number(kind), "{kind}");
        }
        for kind in ["VARCHAR", "UUID", "DATE", "INTEGER[]", "BOOLEAN"] {
            assert!(!is_number(kind), "{kind}");
        }
    }
}
