//! `cakrawala clear`.

use std::fs::File;
use std::io;

use cakrawala_engine::clear::{Leftovers, Pile};
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::project::Project;
use cakrawala_engine::store::Store;

use crate::{ask, engine, progress};
use cakrawala_engine::approval::visible;

use crate::show::{count, size};

/// With `caches`, also what steps still keep for their next run.
pub fn clear(project: &Project, caches: bool) -> Result<(), String> {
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
            .and_then(|found| match caches {
                true => found.with_used_caches(&home, project),
                false => Ok(found),
            })
            .map_err(problem)?;
        Ok((alone, found))
    };

    let (alone, shown) = find()?;
    if shown.is_empty() {
        let kept = match shown.kept_packages {
            0 => String::new(),
            bytes => format!(
                ". {} of Python packages stay, because your steps use them.",
                size(bytes as f64)
            ),
        };
        println!("There is nothing to clear{kept}");
        return Ok(());
    }
    // The answer can take a while, and until then others can go on.
    drop(alone);
    if !shown.is_all_used() {
        println!("Not used by this project any more:\n\n{}\n", list(&shown));
    }
    if !shown.used_caches.paths.is_empty() {
        let list = rows(&[(&shown.used_caches, "cache")]);
        println!("Still used, but the next run can make it again:\n\n{list}\n");
    }
    if !ask::can_answer() {
        return Err(
            "Nothing was deleted, because only you can allow it: run this in a terminal".to_owned(),
        );
    }
    eprint!("Delete them? [y/N] ");
    if !ask::yes() {
        println!("Nothing was deleted");
        return Ok(());
    }
    let (_alone, now) = find()?;
    now.delete(&shown).map_err(problem)?;
    println!("Deleted");
    Ok(())
}

fn list(found: &Leftovers) -> String {
    let sets = match found.packages.paths.len() {
        1 => "set of Python packages",
        _ => "sets of Python packages",
    };
    rows(&[
        (&found.results, "old result"),
        (&found.packages, sets),
        (&found.drafts, "unfinished run"),
        (&found.caches, "old cache"),
    ])
}

fn rows(piles: &[(&Pile, &str)]) -> String {
    let lines = piles.iter().filter(|(pile, _)| !pile.paths.is_empty());
    let lines = lines.map(|(pile, name)| {
        let number = pile.paths.len();
        let name = match name.contains(" of ") {
            true => format!("{number} {name}"),
            false => count(number, name),
        };
        (number.to_string().len(), name, size(pile.bytes as f64))
    });
    let lines: Vec<(usize, String, String)> = lines.collect();
    let digits = lines.iter().map(|line| line.0).max().unwrap_or(0);
    let names = lines.iter().map(|line| line.1.len() + digits - line.0);
    let width = names.max().unwrap_or(0);
    let sizes = lines.iter().map(|line| line.2.len()).max().unwrap_or(0);
    let lines = lines.iter().map(|(own, name, size)| {
        let name = format!("{}{name}", " ".repeat(digits - own));
        format!("  {name:<width$}  {size:>sizes$}")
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
}
