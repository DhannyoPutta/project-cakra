//! `cakrawala clear`.

use std::fs::File;
use std::io;
use std::path::Path;

use cakrawala_engine::clear::{Kept, Leftovers, Pile, Stock};
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::project::{Project, command};
use cakrawala_engine::store::Store;

use crate::{ask, engine, progress};
use cakrawala_engine::approval::visible;

use crate::show::{To, size};

/// What only goes if the user says so.
#[derive(Clone, Copy)]
pub struct Also {
    /// What steps still keep for their next run.
    pub caches: bool,
    /// What the project was in earlier runs.
    pub history: bool,
}

pub fn clear(folder: &Path, project: &Project, also: Also) -> Result<(), String> {
    let problem = |error: io::Error| format!("could not clear `.cakrawala`: {error}");
    let store = Store::new(&project.folder);
    // Finding out what is still used can already run code of the project.
    let approved = ask::approval_to_look(project)?;
    let engine = engine()?;
    let home = ask::home()?;
    let find = || -> Result<(File, Leftovers), String> {
        let alone = store.alone().map_err(problem)?;
        let alone = alone.ok_or_else(|| {
            let name = visible(&project.name);
            format!("{name} is running now; clear it when that has ended")
        })?;
        let ledger = Ledger::open(&store).map_err(problem)?;
        let data = progress::look(project, &store, &engine, &approved, &false.into(), None);
        let found = Leftovers::find(project, &data, &store, &ledger)
            .and_then(|found| found.with_caches(&home, project))
            .and_then(|found| match also.caches {
                true => found.with_used_caches(&home, project),
                false => Ok(found),
            })
            .and_then(|found| match also.history {
                true => found.with_history(&store, &ledger),
                false => Ok(found),
            })
            .map_err(problem)?;
        Ok((alone, found))
    };

    let (alone, shown) = find()?;
    if shown.is_empty() {
        println!(
            "There is nothing to clear{}",
            match also.caches {
                true => ", and no step keeps a cache.",
                false => "",
            }
        );
        if let Some(kept) = kept(&shown.kept, also.history) {
            println!("\n{kept}");
        }
        return Ok(());
    }
    // The answer can take a while, and until then others can go on.
    drop(alone);
    let mut lists = 0;
    if !shown.is_all_used() {
        lists += 1;
        println!("Not used by this project any more:\n\n{}\n", list(&shown));
        if shown.pasts > 0 {
            println!("{}\n", without_results(shown.pasts));
        }
    }
    if !shown.used_caches.paths.is_empty() {
        lists += 1;
        let list = rows(&[of_pile(&shown.used_caches, "cache", "caches")]);
        println!("Still used, but the next run can make it again:\n\n{list}\n");
    }
    let (versions, texts) = (&shown.versions, &shown.texts);
    if !(versions.paths.is_empty() && texts.paths.is_empty()) {
        lists += 1;
        let bytes = versions.bytes + texts.bytes;
        let list = match versions.paths.len() {
            // Left by a run that broke off.
            0 => rows(&[(texts.paths.len(), TEXTS, bytes, "")]),
            number => rows(&[(number, VERSIONS, bytes, "")]),
        };
        println!("Without this, you cannot look back at earlier runs:\n\n{list}\n");
    }
    let kept = kept(&shown.kept, also.history);
    if let Some(kept) = &kept {
        println!("{kept}\n");
    }
    if !ask::can_answer() {
        let words = [(also.caches, " --caches"), (also.history, " --history")];
        let words = words.iter().filter(|(is_said, _)| *is_said);
        let words: String = words.map(|(_, word)| *word).collect();
        return Err(format!(
            "Nothing was deleted, because only you can allow it. Run this in a terminal: {}",
            command(&format!("clear{words}"), folder)
        ));
    }
    let what = match (kept, lists) {
        (None, _) => "them",
        (Some(_), 1) => "the first list",
        (Some(_), 2) => "the first two lists",
        (Some(_), _) => "the first three lists",
    };
    eprint!("Delete {what}? [y/N] ");
    if !ask::yes() {
        println!("Nothing was deleted");
        return Ok(());
    }
    let (_alone, now) = find()?;
    now.delete(&shown).map_err(problem)?;
    println!("Deleted");
    Ok(())
}

/// Such as `41 old results  1.2 GB`: how many, the words for one and for several, how many
/// bytes, and what else there is to say.
type Row<'a> = (usize, [&'a str; 2], u64, &'a str);

fn of_pile<'a>(pile: &Pile, one: &'a str, many: &'a str) -> Row<'a> {
    (pile.paths.len(), [one, many], pile.bytes, "")
}

const VERSIONS: [&str; 2] = ["version of the project", "versions of the project"];
const TEXTS: [&str; 2] = ["unfinished text", "unfinished texts"];
const PACKAGES: [&str; 2] = ["set of Python packages", "sets of Python packages"];

fn list(found: &Leftovers) -> String {
    let [set, sets] = PACKAGES;
    rows(&[
        of_pile(&found.results, "old result", "old results"),
        of_pile(&found.packages, set, sets),
        of_pile(&found.drafts, "unfinished run", "unfinished runs"),
        of_pile(&found.caches, "old cache", "old caches"),
    ])
}

const STAR: &str = "To keep those of a run, give it a star first: cakrawala history NUMBER --star";

/// What changes for the history when the old results go.
fn without_results(pasts: usize) -> String {
    match pasts {
        1 => format!("1 earlier run then keeps its code, but not all of its results.\n{STAR}"),
        _ => format!(
            "{pasts} earlier runs then keep their code, but not all of their results.\n{STAR}"
        ),
    }
}

/// What nobody deletes here, or nothing if there is nothing of that kind.
fn kept(kept: &Kept, only_stars: bool) -> Option<String> {
    let branches = ["branch of an agent", "branches of an agent"];
    let versions = ["old version of a file", "old versions of files"];
    let row = |stock: Stock, names, more| (stock.number, names, stock.bytes, more);
    let list = rows(&[
        row(kept.packages, PACKAGES, ""),
        row(kept.branches, branches, ""),
        row(kept.before, versions, ".cakrawala/before"),
        row(kept.stars, ["result", "results"], "of runs with a star"),
        row(
            kept.history,
            VERSIONS,
            match only_stars {
                true => "of runs with a star",
                false => "for earlier runs; goes with `--history`",
            },
        ),
    ]);
    (!list.is_empty()).then(|| format!("Kept, because it is still needed:\n\n{list}"))
}

/// Those of which there are any, below each other.
fn rows(rows: &[Row<'_>]) -> String {
    let some = rows.iter().filter(|(number, ..)| *number > 0);
    let lines = some.map(|(number, [one, many], bytes, more)| {
        let name = if *number == 1 { one } else { many };
        (number.to_string(), *name, size(*bytes as f64), *more)
    });
    let lines: Vec<(String, &str, String, &str)> = lines.collect();
    let widest = |of: fn(&(String, &str, String, &str)) -> usize| lines.iter().map(of).max();
    let digits = widest(|line| line.0.len()).unwrap_or(0);
    let names = widest(|line| line.1.len()).unwrap_or(0);
    let sizes = widest(|line| line.2.len()).unwrap_or(0);
    let lines = lines.iter().map(|(number, name, size, more)| {
        let line = format!("  {number:>digits$} {name:<names$}  {size:>sizes$}");
        match more.is_empty() {
            true => line,
            false => format!("{line}  {}", To::Output.grey(more)),
        }
    });
    lines.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn the_list_is_easy_to_read() {
        let pile = |number: usize, bytes| Pile {
            paths: (0..number)
                .map(|number| PathBuf::from(number.to_string()))
                .collect(),
            bytes,
        };
        let mut found = Leftovers::default();
        found.results = pile(41, 1_200_000_000);
        found.packages = pile(2, 310_000_000);
        found.drafts = pile(1, 4_000_000);
        assert_eq!(
            list(&found),
            "  41 old results              1.2 GB\n   2 sets of Python packages  310 MB\n   1 unfinished run             4 MB"
        );
        found.results = Pile::default();
        found.packages = pile(1, 5);
        assert_eq!(
            list(&found),
            "  1 set of Python packages   5 B\n  1 unfinished run          4 MB"
        );
    }

    #[test]
    fn what_stays_is_a_list_of_its_own() {
        let stock = |number, bytes| Stock { number, bytes };
        let mut all = Kept::default();
        assert_eq!(kept(&all, false), None);
        all.packages = stock(2, 170_000_000);
        all.branches = stock(3, 12_000_000);
        all.before = stock(4, 80_000);
        let start = "Kept, because it is still needed:\n\n";
        assert_eq!(
            kept(&all, false).expect("some"),
            format!(
                "{start}  2 sets of Python packages  170 MB\n  3 branches of an agent      12 MB\n  \
                 4 old versions of files     80 kB  .cakrawala/before"
            )
        );
    }
}
