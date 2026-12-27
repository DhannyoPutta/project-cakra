//! Keeps the results of earlier runs from filling the disk. When they take more than the
//! limit of the project, those go first that are quick to make again.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;

use crate::clear::{InUse, size};
use crate::database::limits;
use crate::ledger::Ledger;
use crate::store::{Store, remove};

/// As long as the user says nothing else.
pub const USUAL: u64 = 5_000_000_000;

const FILE: &str = "history-limit";

/// Deleting smaller ones gives little back, so they only go if nothing else is left.
const SMALL: u64 = 1_000_000;

/// How many bytes the results of earlier runs may take. Nothing if there is no limit.
pub fn limit(store: &Store) -> Option<u64> {
    let text = store.read_small(FILE, 100).ok().flatten();
    match text.as_deref().map(str::trim) {
        Some("none") => None,
        Some(text) => Some(limits::size(text).unwrap_or(USUAL)),
        None => Some(USUAL),
    }
}

/// `text` is a size such as `20GB`, or `none`.
pub fn set_limit(store: &Store, text: &str) -> Result<(), String> {
    let text = text.trim();
    if text != "none" {
        limits::size(text)?;
    }
    let written = store.write_small(FILE, text);
    written.map_err(|error| format!("could not write to `.cakrawala`: {error}"))
}

/// What the results of earlier runs take that no step uses now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Room {
    pub bytes: u64,
    /// The part of it that belongs to runs with a star, which nobody deletes here.
    pub stars: u64,
}

impl Room {
    pub fn look(store: &Store, ledger: &Ledger) -> io::Result<Self> {
        let old = Old::look(store, ledger, &InUse::default())?;
        Ok(Self {
            bytes: old.bytes(|_| true),
            stars: old.bytes(|path| old.starred.contains(path)),
        })
    }
}

/// What had to go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Freed {
    pub results: usize,
    pub bytes: u64,
    /// The limit.
    pub most: u64,
}

/// Whether all results together take more than the limit, those that the steps use now too.
/// Nearly always there is enough room, and that is quick to see.
pub fn is_tight(store: &Store) -> bool {
    let all = |most: u64| {
        let results = store.everything("results")?;
        let sizes = results.iter().map(|path| size(path));
        Ok::<_, io::Error>(sizes.sum::<io::Result<u64>>()? > most)
    };
    limit(store).is_some_and(|most| all(most).unwrap_or(false))
}

/// Deletes results of earlier runs if they take more than the limit, but none that is
/// `in_use`. Does nothing while something else uses the store: the next run looks again.
pub fn make(store: &Store, ledger: &Ledger, in_use: &InUse) -> io::Result<Option<Freed>> {
    let Some(most) = limit(store) else {
        return Ok(None);
    };
    let Some(_alone) = store.alone()? else {
        return Ok(None);
    };
    let old = Old::look(store, ledger, in_use)?;
    let mut bytes = old.bytes(|_| true);
    if bytes <= most {
        return Ok(None);
    }
    // A bit more, so that the next run does not have to do it again.
    let enough = most - most / 10;
    let mut freed = Freed {
        results: 0,
        bytes: 0,
        most,
    };
    let mut free = |path: &PathBuf| {
        // Only what is there as a result. What names one can come from somebody else.
        let Some(size) = old.sizes.get(path) else {
            return bytes <= enough;
        };
        // Another program can have it open.
        if remove(path).is_ok() {
            bytes -= size;
            freed.bytes += size;
            freed.results += 1;
        }
        bytes <= enough
    };
    let mut needed = old.needed.clone();
    // Those that nothing names any more.
    let lost = old.sizes.keys().filter(|path| !needed.contains_key(*path));
    let mut is_enough = false;
    for path in lost {
        is_enough = free(path);
    }
    for key in &old.keys {
        if is_enough {
            break;
        }
        // First, because without one nobody looks for the result.
        if remove(&key.path).is_err() {
            continue;
        }
        for path in &key.results {
            let left = needed.get_mut(path).map_or(0, |left| {
                *left -= 1;
                *left
            });
            if left == 0 {
                is_enough = free(path);
            }
        }
    }
    Ok((freed.results > 0).then_some(freed))
}

/// A result of a step that it does not use now.
struct OldKey {
    path: PathBuf,
    results: BTreeSet<PathBuf>,
}

struct Old {
    /// Every result that no step and no branch uses now.
    sizes: BTreeMap<PathBuf, u64>,
    starred: BTreeSet<PathBuf>,
    /// How many keys name a result.
    needed: BTreeMap<PathBuf, usize>,
    /// Those that may go, in this order.
    keys: Vec<OldKey>,
}

impl Old {
    fn look(store: &Store, ledger: &Ledger, in_use: &InUse) -> io::Result<Self> {
        let mut used = ledger.used_now().map_err(io::Error::other)?;
        used.extend(in_use.keys.iter().cloned());
        let stars = ledger.keys_with_star().map_err(io::Error::other)?;
        let seconds = ledger.seconds_of_keys().map_err(io::Error::other)?;
        let mut needed: BTreeMap<PathBuf, usize> = BTreeMap::new();
        let mut stays = BTreeSet::new();
        let mut starred = BTreeSet::new();
        for path in store.keys_of_branches()? {
            stays.extend(store.results_of(&path));
        }
        let mut found = Vec::new();
        for path in store.everything("keys")? {
            let results: BTreeSet<PathBuf> = store.results_of(&path).into_iter().collect();
            for result in &results {
                *needed.entry(result.clone()).or_default() += 1;
            }
            let key = path.file_stem().and_then(|key| key.to_str());
            let key = key.unwrap_or_default().to_owned();
            if used.contains(&key) {
                stays.extend(results);
            } else if stars.contains(&key) {
                starred.extend(results);
            } else {
                found.push((key, OldKey { path, results }));
            }
        }
        let mut sizes = BTreeMap::new();
        for path in store.everything("results")? {
            if !stays.contains(&path) {
                let bytes = size(&path)?;
                sizes.insert(path, bytes);
            }
        }
        for path in stays {
            *needed.entry(path).or_default() += 1;
        }
        found.sort_by_cached_key(|(key, old)| {
            let bytes = old.results.iter().filter_map(|path| sizes.get(path));
            let is_small = bytes.sum::<u64>() < SMALL;
            // The parts of a step that ran once for each file are in its own result too.
            let seconds = seconds.get(key).copied().unwrap_or(0.0);
            (is_small, (seconds * 1000.0) as u64, key.clone())
        });
        Ok(Self {
            sizes,
            starred,
            needed,
            keys: found.into_iter().map(|(_, old)| old).collect(),
        })
    }

    fn bytes(&self, counts: impl Fn(&PathBuf) -> bool) -> u64 {
        let sizes = self.sizes.iter().filter(|(path, _)| counts(path));
        sizes.map(|(_, bytes)| bytes).sum()
    }
}
