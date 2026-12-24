//! Runs a command once for each file in a folder, several at the same time, and
//! puts the results together.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;

use crate::command::{Command, TABLE_FORMATS, Type};
use crate::few;
use crate::files::{self, Belongs, Look, Tree};
use crate::limits::Limits;
use crate::measure::{Load, Spent};
use crate::program;
use crate::project::{Input, Node, Project};
use crate::recipe::{self, Data, Key, Recipe};
use crate::run::{
    Failure, Files, Format, Given, Job, JobInput, Run, SavedInput, Source, Why, read_value,
};
use crate::store::{Draft, Saved, SavedResult, Store};

/// How many failed files to name in the message.
const SHOWN: usize = 5;

/// One file of the folder.
struct Item {
    /// Its path inside the folder, with `/` on every system.
    name: String,
    path: PathBuf,
    belongs: Belongs,
    recipe: Recipe,
    look: Look,
    /// Where to keep what the program prints about it.
    log: PathBuf,
}

/// Something all runs read, and how it looked when the step started.
struct Shared {
    name: String,
    path: PathBuf,
    look: Look,
}

/// The keys of the results for the single files, as far as the files are known.
pub(crate) fn keys(
    project: &Project,
    data: &Data,
    store: &Store,
    node: &Node,
    command: &Command,
    recipe: &Recipe,
) -> Vec<Key> {
    let Some(name) = &command.for_each else {
        return Vec::new();
    };
    let tree = |input: &Input| match project.data_location(input) {
        Some(_) => data.found(&input.node).ok()?.files.clone(),
        None => {
            let mut saved = store.get(&recipe.input_key(name)?).ok()??;
            saved.results.remove(project.source(input).0)?.files
        }
    };
    // The files of a source that did not run only give keys that nobody has.
    let sources = node.inputs.iter().filter(|input| input.name == *name);
    let mut keys = Vec::new();
    for tree in sources.filter_map(tree) {
        let files = tree.visible_files();
        keys.extend(files.map(|(file, hash)| recipe.for_file(name, file, hash).key()));
    }
    keys
}

/// The key of each file of the folder, and the bytes that a run for it reads.
/// `None` if the folder is not there yet.
pub(crate) fn files(
    project: &Project,
    data: &Data,
    store: &Store,
    node: &Node,
    command: &Command,
    recipe: &Recipe,
) -> Option<Vec<(Key, u64)>> {
    let name = command.for_each.as_ref()?;
    let (mut files, mut shared) = (Vec::new(), 0);
    for input in &node.inputs {
        let saved;
        let (tree, look) = match project.data_location(input) {
            // One on the web has no size.
            Some(_) => {
                let found = data.found(&input.node).ok()?;
                (found.files.as_ref(), found.look.clone())
            }
            None => {
                let mut found = store.get(&recipe.input_key(&input.name)?).ok()??;
                saved = found.results.remove(project.source(input).0)?;
                let look = files::look(&saved.path, Belongs::ToStore).ok()?;
                (saved.files.as_ref(), Some(look))
            }
        };
        if input.name != *name {
            shared += look.map_or(0, |look| look.bytes());
            continue;
        }
        for (file, hash) in tree?.visible_files() {
            let bytes = look.as_ref()?.file(file)?.bytes();
            files.push((recipe.for_file(name, file, hash).key(), bytes));
        }
    }
    let files = files.into_iter().map(|(key, bytes)| (key, bytes + shared));
    Some(files.collect())
}

impl Run<'_> {
    /// The runs that succeed are saved even if others fail, so only the failed
    /// and changed ones run the next time.
    pub(crate) fn for_each(
        &self,
        command: &Command,
        input: &str,
        draft: &mut Draft,
    ) -> Result<(), Failure> {
        let logs = draft.file("logs");
        std::fs::create_dir(&logs)
            .map_err(|error| format!("could not write to `.cakrawala`: {error}"))?;
        let items = self.items(input, &logs, draft)?;
        if items.is_empty() {
            return Err(Failure::new(format!("the folder `{input}` has no files")));
        }
        check_names(command, &items)?;
        let mut shared = self.shared(command, input)?;
        let given = self.given(command, Some(input), draft)?;
        shared.extend(self.converted(input, draft)?);
        // They were fetched just now, once for all files.
        self.data_is_as_in_the_recipe(recipe::is_remote)?;
        let saved = self.saved_inputs(Some(input), draft)?;
        let load = self.load(&given, &saved, Some(input));
        // The folder itself is looked at once at the end, because it can be long.
        let folder = self.saved_inputs(None, draft)?;

        // Many programs use several cores by themselves, so leave them some.
        let at_once = command.at_once.unwrap_or_else(|| few::all() / 2);
        // No more programs than processors run then anyway, see `Counts::takes_place`. More
        // threads would only keep the ones from their work that look at the programs.
        let at_once = match self.budget.is_paid() {
            true => at_once.min(few::all()),
            false => at_once,
        };
        let next = AtomicUsize::new(0);
        let ended = Mutex::new(BTreeMap::new());
        self.used.watch.has_files(items.len());
        let work = || {
            while let Some((index, item)) = {
                let index = next.fetch_add(1, Ordering::Relaxed);
                items.get(index).map(|item| (index, item))
            } {
                if self.budget.check().is_err() {
                    return;
                }
                let known = self.known(command, item);
                let is_known = matches!(known, Ok(Some(_)));
                let result = match known {
                    Ok(Some(saved)) => Ok(saved),
                    Ok(None) => {
                        let spent = OnceLock::new();
                        let load = load.with_file(&item.look);
                        let one =
                            self.one(command, input, item, &given, &shared, &saved, load, &spent);
                        let file = Some(item.recipe.key().to_string());
                        self.note(file, load, spent, &command.gives, one.as_ref());
                        one
                    }
                    Err(message) => Err(message.into()),
                };
                self.used.watch.file_ended(is_known);
                if let Ok(mut ended) = ended.lock() {
                    ended.insert(index, result);
                }
            }
        };
        thread::scope(|scope| {
            for _ in 0..at_once.clamp(1, items.len()) {
                scope.spawn(work);
            }
        });
        // Without it, everything else still works.
        let _ = self.keep_logs(&items, draft);
        let damaged = self.discard_changed(&folder)?.map(|name| {
            format!(
                "`{}` changed its input `{name}`; let it work on a copy",
                command.name()
            )
        });

        // Also after a failure. What a program leaves behind would otherwise be
        // part of the input the next time, without a word.
        let unchanged = match &damaged {
            Some(damaged) => Err(damaged.clone()),
            None => self
                .folder_is_as_before(input)
                .and_then(|()| self.files_are_as_in_the_recipe()),
        };

        let mut done = Vec::new();
        let mut failed = Vec::new();
        // Why some have no result although nothing is wrong with them.
        let mut ended_early = None;
        let ended = ended.into_inner().unwrap_or_default();
        for (index, result) in ended {
            let name = &items[index].name;
            match result {
                Ok(saved) => done.push((&name[..], saved)),
                Err(failure) if failure.why == Why::Mistake => {
                    failed.push(format!("`{name}`: {}", failure.message));
                }
                Err(failure) => ended_early = Some(failure),
            }
        }
        if done.len() == items.len() {
            unchanged?;
            return self.together(command, &done, draft);
        }
        if ended_early.is_none() && done.len() + failed.len() < items.len() {
            ended_early = self.budget.check().err();
        }
        if command.reuse
            && !done.is_empty()
            && let Some(Failure {
                why: Why::Over(over),
                message,
                ..
            }) = &mut ended_early
        {
            *message = match done.len() {
                1 => format!("{over} The file that was finished is kept."),
                some => format!("{over} The {some} finished files are kept."),
            };
            let _ = self.used.files.set(Files {
                done: done.len(),
                all: items.len(),
            });
        }
        if failed.is_empty()
            && let Some(mut failure) = ended_early
        {
            return Err(match (failure.why, unchanged, damaged) {
                // It says more than that the run was stopped.
                (Why::Stopped, _, Some(damaged)) => damaged.into(),
                (Why::Stopped, ..) | (_, Ok(()), _) => failure,
                (_, Err(changed), _) => {
                    failure.message += &format!("\n{changed}");
                    failure
                }
            });
        }
        let more = failed.len().saturating_sub(SHOWN);
        let mut message = format!(
            "{} of {} files failed{}\n{}",
            failed.len(),
            items.len(),
            match command.reuse && ended_early.is_none() {
                true => "; the results of the others are kept",
                false => "",
            },
            failed[..failed.len() - more].join("\n")
        );
        if more > 0 {
            message += &format!("\nand {more} more");
        }
        if let Err(changed) = unchanged {
            message += &format!("\n{changed}");
        }
        match ended_early {
            Some(mut failure) if failure.why != Why::Stopped => {
                failure.message += &format!("\n{message}");
                Err(failure)
            }
            // A real mistake says more than that the run was stopped.
            _ => Err(message.into()),
        }
    }

    fn items(&self, input: &str, logs: &Path, draft: &Draft) -> Result<Vec<Item>, String> {
        let gone = || format!("the folder `{input}` cannot be read");
        let found = self.node.inputs.iter().find(|found| found.name == input);
        let found = found.ok_or_else(gone)?;
        let (folder, belongs, tree, look): (PathBuf, Belongs, Tree, Look) =
            match self.project.data_location(found) {
                Some(location) => {
                    let data = self.data.found(&found.node)?;
                    let tree = data.files.clone().ok_or_else(gone)?;
                    let look = data.look.clone().ok_or_else(gone)?;
                    (self.local(location)?, self.owner(found), tree, look)
                }
                None => {
                    let saved = self.handed(found, draft)?;
                    let look = files::look(&saved.path, Belongs::ToStore)
                        .map_err(|error| format!("{}: {error}", gone()))?;
                    (
                        saved.path,
                        Belongs::ToStore,
                        saved.files.ok_or_else(gone)?,
                        look,
                    )
                }
            };
        tree.visible_files()
            .enumerate()
            .map(|(index, (name, hash))| {
                Ok(Item {
                    log: logs.join(index.to_string()),
                    name: name.to_owned(),
                    // Piece by piece, because Windows has its own separator.
                    path: name
                        .split('/')
                        .fold(folder.clone(), |path, part| path.join(part)),
                    belongs,
                    recipe: self.recipe.for_file(input, name, hash),
                    look: look.file(name).ok_or_else(gone)?,
                })
            })
            .collect()
    }

    /// Checked after each run by looking only. Reading everything again for
    /// every file could take longer than the work itself.
    fn shared(&self, command: &Command, each: &str) -> Result<Vec<Shared>, String> {
        let mut shared = Vec::new();
        for input in self.node.inputs.iter().filter(|input| input.name != each) {
            if let Some(location) = self.project.data_location(input)
                && !recipe::is_remote(location)
            {
                let look = self.data.found(&input.node)?.look.clone();
                shared.push(Shared {
                    name: input.name.clone(),
                    path: self.local(location)?,
                    look: look.ok_or_else(|| format!("`{}` cannot be read", input.name))?,
                });
            }
        }
        let folder = &self.project.folder;
        for path in recipe::command_files(folder, command, &mut |_| Ok(()))?.into_keys() {
            let full = folder.join(&path);
            let look = files::look(&full, Belongs::ToUser)
                .map_err(|error| format!("could not read `{path}`: {error}"))?;
            shared.push(Shared {
                name: path,
                path: full,
                look,
            });
        }
        self.files_are_as_in_the_recipe()?;
        Ok(shared)
    }

    /// The tables that were written out for this step. All runs read the same ones.
    fn converted(&self, each: &str, draft: &Draft) -> Result<Vec<Shared>, String> {
        let mut converted = Vec::new();
        for input in self.node.inputs.iter().filter(|input| input.name != each) {
            for ending in TABLE_FORMATS {
                let path = draft.converted(&input.name, ending);
                if path.exists() {
                    let look = files::look(&path, Belongs::ToUser)
                        .map_err(|error| format!("could not read `{}`: {error}", input.name))?;
                    converted.push(Shared {
                        name: input.name.clone(),
                        path,
                        look,
                    });
                }
            }
        }
        Ok(converted)
    }

    /// A program that leaves files next to its input would get them as input the
    /// next time. Saved folders are checked in `discard_changed`.
    fn folder_is_as_before(&self, input: &str) -> Result<(), String> {
        let Some(found) = self.node.inputs.iter().find(|found| found.name == input) else {
            return Ok(());
        };
        let Some(location) = self.project.data_location(found) else {
            return Ok(());
        };
        let Some(before) = &self.data.found(&found.node)?.look else {
            return Ok(());
        };
        let now = self
            .store
            .look_again(&self.local(location)?, Belongs::ToUser, before)
            .map_err(|error| format!("could not read `{input}`: {error}"))?;
        match before.first_change(&now) {
            None => Ok(()),
            Some(name) => Err(format!(
                "`{name}` in `{input}` is new or changed since the run started, so the results were not put together; a step can write only to its own results{}",
                before.doubt(&now)
            )),
        }
    }

    /// The result for a file, if it is there already.
    fn known(&self, command: &Command, item: &Item) -> Result<Option<Saved>, String> {
        if !command.reuse {
            return Ok(None);
        }
        let saved = self.store.get_as(&item.recipe.key(), &command.gives);
        let saved = saved.map_err(|error| format!("could not use the saved results: {error}"))?;
        if saved.is_some() {
            self.used_item(item);
        }
        Ok(saved)
    }

    #[expect(clippy::too_many_arguments, reason = "all of it is ready before")]
    fn one(
        &self,
        command: &Command,
        input: &str,
        item: &Item,
        given: &Given,
        shared: &[Shared],
        saved: &[SavedInput<'_>],
        load: Load,
        spent: &OnceLock<Spent>,
    ) -> Result<Saved, Failure> {
        let mut given = given.clone();
        given.may_read(&item.path, item.belongs)?;
        let parts = item.name.split('/').count();
        given.each = item.path.ancestors().nth(parts).map(Path::to_owned);
        if command.is_mentioned(input) {
            given.set(input, None, item.path.clone().into());
        } else {
            given.stdin = Some(item.path.clone());
        }
        let draft = self.draft()?;
        let ended = self.command(command, given, saved, &draft, load, spent);
        let _ = std::fs::rename(draft.file("log"), &item.log);
        ended?;

        let doubt = |path: &PathBuf, belongs: Belongs, look: &Look| match self
            .store
            .look_again(path, belongs, look)
        {
            Ok(now) if look.is_untouched(&now) => None,
            Ok(now) => Some(look.doubt(&now)),
            Err(_) => Some(""),
        };
        // `folder_is_as_before` says more about this one, once for all files.
        let own = doubt(&item.path, item.belongs, &item.look).map(|_| (&item.name, ""));
        let changed = own.or_else(|| {
            shared.iter().find_map(|file| {
                let doubt = doubt(&file.path, Belongs::ToUser, &file.look)?;
                Some((&file.name, doubt))
            })
        });
        if let Some((name, doubt)) = changed {
            return Err(Failure::new(format!(
                "`{name}` changed during the run, so the result was not saved{doubt}"
            )));
        }
        let saved = self
            .store
            .save(&item.recipe, draft, &command.gives)
            .map_err(|error| format!("could not save the result: {error}"))?;
        self.used_item(item);
        Ok(saved)
    }

    fn used_item(&self, item: &Item) {
        if let Ok(mut used) = self.used.items.lock() {
            used.push(item.recipe.key().to_string());
        }
    }

    /// Puts what the program printed for each file into one log.
    fn keep_logs(&self, items: &[Item], draft: &Draft) -> io::Result<()> {
        let path = draft.file("log");
        let mut all = File::create(&path)?;
        for item in items {
            // There is none for a file whose result was there already.
            let Ok(mut part) = File::open(&item.log) else {
                continue;
            };
            if part.metadata()?.len() > 0 {
                writeln!(all, "== {} ==", item.name)?;
                io::copy(&mut part, &mut all)?;
            }
        }
        drop(all);
        program::clean(&path)?;
        self.store.keep_log(&self.node.name, &path)
    }

    /// Files become a folder, and tables and values become one table.
    fn together(
        &self,
        command: &Command,
        done: &[(&str, Saved)],
        draft: &mut Draft,
    ) -> Result<(), Failure> {
        for (output, kind) in &command.gives {
            let problem = |error| format!("could not put `{output}` together: {error}");
            let results = done
                .iter()
                .map(|(name, saved)| (*name, &saved.results[output]));
            if !kind.is_table() && *kind != Type::Value {
                let parts: Vec<_> = results
                    .map(|(name, result)| (kind.renamed(name), result))
                    .collect();
                draft.collect(output, &parts).map_err(problem)?;
                continue;
            }
            let made_of: Vec<_> = results
                .clone()
                .map(|(name, result)| (name, &result.hash))
                .collect();
            draft
                .identify(output, &(&self.project.duckdb_version, kind, made_of))
                .map_err(problem)?;
            let (sql, source) = if *kind == Type::Value {
                values(results, draft.file(&format!("many-{output}.csv")))?
            } else {
                // Under their own names, because equal results are the same file.
                let folder = draft.file(&format!("many-{output}"));
                let mut names = Vec::new();
                for (name, result) in results {
                    files::link(&result.path, &folder.join(name)).map_err(problem)?;
                    names.push(name.to_owned());
                }
                let format = match kind {
                    Type::File(ending) if ending == "parquet" => Format::Parquet,
                    _ => Format::Csv,
                };
                let source = Source::Many {
                    folder,
                    names,
                    format,
                };
                ("FROM many".to_owned(), source)
            };
            let job = Job {
                step: None,
                helps: None,
                sql,
                inputs: vec![JobInput {
                    name: "many".to_owned(),
                    source,
                }],
                steps: Vec::new(),
                output: draft.result(output, &Type::Table),
                format: Format::DuckDb,
                spill: draft.file("spill"),
                sharing: self.sharing,
                limits: Limits::default(),
            };
            let tell = |message: &str| {
                // DuckDB's advice is about an option that only we can set.
                let message = match message.contains("filename adds column") {
                    true => {
                        "a table already has a column `file`, which Cakrawala adds itself: give it another name"
                    }
                    false => message,
                };
                format!("could not put the tables of `{output}` together: {message}")
            };
            let table = job.output.clone();
            self.engine_job(job).map_err(|failure| failure.told(tell))?;
            self.budget.wrote(&table)?;
        }
        Ok(())
    }
}

/// Writes all values into one file. Returns that, and the SQL that reads it.
fn values<'a>(
    results: impl Iterator<Item = (&'a str, &'a SavedResult)>,
    path: PathBuf,
) -> Result<(String, Source), String> {
    let quoted = |text: &str| format!("\"{}\"", text.replace('"', "\"\""));
    let mut csv = "file,value\n".to_owned();
    let mut values = Vec::new();
    for (name, result) in results {
        let value = read_value(&result.path)?;
        csv += &format!("{},{}\n", quoted(name), quoted(&value));
        values.push(value);
    }
    std::fs::write(&path, csv).map_err(|error| format!("could not write the values: {error}"))?;
    let sql = format!(
        "SELECT file, value::{} AS value FROM many",
        number_type(&values)
    );
    Ok((sql, Source::Values(path)))
}

/// `007` and `1.10` are often codes or versions, so values are numbers only if
/// all of them stay the same when written as one.
fn number_type(values: &[String]) -> &'static str {
    let whole = |text: &String| {
        text.parse()
            .is_ok_and(|number: i64| number.to_string() == *text)
    };
    let real = |text: &String| {
        text.parse().is_ok_and(|number: f64| {
            // Most languages print `29.0`, some print `29`.
            number.to_string() == *text || format!("{number:?}") == *text
        })
    };
    if values.iter().all(whole) {
        "BIGINT"
    } else if values.iter().all(real) {
        "DOUBLE"
    } else {
        "VARCHAR"
    }
}

/// Checks before anything runs that every result gets a place of its own.
fn check_names(command: &Command, items: &[Item]) -> Result<(), String> {
    let place = |name: &str| {
        // These systems treat `A.png` and `a.png` as the same file.
        if cfg!(any(windows, target_os = "macos")) {
            name.to_lowercase()
        } else {
            name.to_owned()
        }
    };
    for (output, together) in &command.outputs() {
        if *together != Type::Folder {
            continue;
        }
        let kind = &command.gives[output];
        let mut taken = BTreeMap::new();
        for Item { name, .. } in items {
            let result = kind.renamed(name);
            if let Some((other, _)) = taken.insert(place(&result), (name, result.clone())) {
                return Err(format!(
                    "`{other}` and `{name}` would both give `{result}`: rename one of them"
                ));
            }
        }
        for (path, (name, result)) in &taken {
            for (end, _) in path.match_indices('/') {
                if let Some((other, outer)) = taken.get(&path[..end]) {
                    return Err(format!(
                        "`{name}` would give `{result}`, inside the result `{outer}` of `{other}`: rename one of them"
                    ));
                }
            }
        }
    }
    Ok(())
}
