//! Hashes files and whole folders.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::approval::visible;
use crate::command::Type;
use crate::far;

/// Programs write these while they read a folder. They are not its content.
const NOT_CONTENT: &[&str] = &["__pycache__", ".cakrawala"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Belongs {
    /// Part of the project. A link to a file counts as that file.
    ToUser,
    /// A result. It has to stand on its own, so links are refused.
    ToStore,
}

pub(crate) struct Entry {
    /// Relative, with `/` on every system. A folder ends in `/`.
    pub name: String,
    pub path: PathBuf,
    seen: Seen,
    pub is_link: bool,
}

/// What a file looks like without reading it. As long as this stays the same, nobody
/// wrote to it, as far as anyone can tell. `linked.rs` knows what changes it without
/// harm.
///
/// Known limits: if a folder of data, or a link to a file, is replaced during a run and
/// put back, the files in it look as before. Windows does not notice a file either that
/// was changed and got its old time back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Seen {
    bytes: u64,
    modified: SystemTime,
    /// Only for files of the user, because we give saved results more names ourselves.
    /// Windows does not tell.
    system: Option<BySystem>,
}

/// What only the system decides. Programs can set the other time, but none of this.
#[cfg_attr(windows, allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct BySystem {
    id: FileId,
    /// How many names the file has.
    names: u64,
    /// When anything about it changed, in seconds and the rest of a second.
    changed: (i64, i64),
}

/// The device and the number of a file, which are the same for all its names.
#[cfg_attr(windows, allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct FileId(u64, u64);

impl Seen {
    pub fn new(found: &fs::Metadata, belongs: Belongs) -> io::Result<Self> {
        #[cfg(unix)]
        let system = {
            use std::os::unix::fs::MetadataExt;
            (belongs == Belongs::ToUser).then(|| BySystem {
                id: FileId(found.dev(), found.ino()),
                names: found.nlink(),
                changed: (found.ctime(), found.ctime_nsec()),
            })
        };
        #[cfg(not(unix))]
        let system = {
            let _ = belongs;
            None
        };
        Ok(Self {
            bytes: found.len(),
            modified: found.modified()?,
            system,
        })
    }

    pub fn id(&self) -> Option<FileId> {
        Some(self.system?.id)
    }

    pub fn names(&self) -> u64 {
        self.system.map_or(1, |system| system.names)
    }

    /// Whether nothing is different `now` but some new names, and what comes with them.
    pub fn has_only_more_names(&self, now: &Self, most: u64) -> bool {
        let new = now.names().checked_sub(self.names());
        new.is_some_and(|new| (1..=most).contains(&new))
            && self.id() == now.id()
            && (self.bytes, self.modified) == (now.bytes, now.modified)
    }
}

/// What counts of a single file when two versions of a project are compared.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Content {
    hash: String,
    /// Whether it can be started as a program. Nothing where the system does not know that,
    /// such as on Windows. Then it is the same as both others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    starts: Option<bool>,
}

impl PartialEq for Content {
    fn eq(&self, other: &Self) -> bool {
        let starts = self.starts.zip(other.starts);
        self.hash == other.hash && starts.is_none_or(|(one, other)| one == other)
    }
}

impl Content {
    /// Of a file that these bytes are in.
    pub fn of(bytes: &[u8], starts: Option<bool>) -> Self {
        Self {
            hash: blake3::hash(bytes).to_string(),
            starts,
        }
    }

    /// Of something that is no file. It is not the same as any file.
    pub fn no_file() -> Self {
        Self {
            hash: String::new(),
            starts: None,
        }
    }

    /// `hash` is the one of the file that is there now.
    pub fn with(hash: String, path: &Path) -> io::Result<Self> {
        let starts = starts(&fs::metadata(path)?);
        Ok(Self { hash, starts })
    }

    pub fn read(path: &Path, heed: Heed<'_>) -> io::Result<Self> {
        Self::with(hash_file(path, heed)?, path)
    }

    pub fn starts(&self) -> Option<bool> {
        self.starts
    }

    /// If nobody knows whether it can be started.
    pub fn without_starts(self) -> Self {
        Self {
            starts: None,
            ..self
        }
    }
}

/// Whether the owner of a file can start it as a program. Windows has no such right.
pub(crate) fn starts(found: &fs::Metadata) -> Option<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        Some(found.permissions().mode() & 0o100 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = found;
        None
    }
}

/// Gives a file the right to be started, for everybody who can read it, or takes it away.
/// All its other rights stay.
pub(crate) fn let_start(path: &Path, starts: bool) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(path)?.permissions().mode();
        let mode = match starts {
            true => mode | (mode & 0o444) >> 2,
            false => mode & !0o111,
        };
        fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = (path, starts);
    Ok(())
}

/// What a folder contains: the name of each file with a hash of its content.
/// Folders are listed too, with a `/` at the end and no hash.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tree(pub Vec<(String, String)>);

impl Tree {
    fn read(folder: &Path, belongs: Belongs, heed: Heed<'_>) -> io::Result<Self> {
        let entries = list_with(folder, belongs, heed)?;
        let entries = entries.into_iter().map(|entry| {
            let hash = if entry.name.ends_with('/') {
                String::new()
            } else {
                hash_file(&entry.path, heed)?
            };
            Ok((entry.name, hash))
        });
        Ok(Self(entries.collect::<io::Result<_>>()?))
    }

    /// Only the files, without the hidden ones that systems and editors leave
    /// behind, such as `.DS_Store`.
    pub fn visible_files(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .iter()
            .map(|(name, hash)| (&name[..], &hash[..]))
            .filter(|(name, _)| is_visible_file(name))
    }

    pub fn hash(&self) -> String {
        let mut hasher = blake3::Hasher::new();
        for (name, hash) in &self.0 {
            hasher.update(&(name.len() as u64).to_le_bytes());
            hasher.update(name.as_bytes());
            hasher.update(hash.as_bytes());
        }
        hasher.finalize().to_string()
    }
}

/// A hash of the content, and the list behind it for a folder. It depends on
/// the names inside a folder, but not on the name of the file or folder itself.
pub fn read(path: &Path, belongs: Belongs) -> io::Result<(String, Option<Tree>)> {
    read_with(path, belongs, &mut |_| Ok(()))
}

/// Hears how many bytes were read just now, and can end the reading.
pub type Heed<'a> = &'a mut dyn FnMut(usize) -> io::Result<()>;

pub fn read_with(
    path: &Path,
    belongs: Belongs,
    heed: Heed<'_>,
) -> io::Result<(String, Option<Tree>)> {
    let found = fs::metadata(path).map_err(|error| named(path, error))?;
    if found.is_dir() {
        let tree = Tree::read(path, belongs, heed)?;
        Ok((tree.hash(), Some(tree)))
    } else {
        Ok((hash_file(path, heed)?, None))
    }
}

/// A file, and who hears how much of it was read.
pub struct Heard<'a>(pub File, pub Heed<'a>);

impl io::Read for Heard<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.0.read(buffer)?;
        (self.1)(read)?;
        Ok(read)
    }
}

pub(crate) fn is_visible_file(name: &str) -> bool {
    !name.ends_with('/') && !name.split('/').any(|part| part.starts_with('.'))
}

pub fn hash(path: &Path, belongs: Belongs) -> io::Result<String> {
    Ok(read(path, belongs)?.0)
}

/// Reads the file piece by piece, so its size does not matter for memory.
fn hash_file(path: &Path, heed: Heed<'_>) -> io::Result<String> {
    let mut hasher = blake3::Hasher::new();
    File::open(path)
        .and_then(|file| hasher.update_reader(Heard(file, heed)).map(|_| ()))
        .map_err(|error| named(path, error))?;
    Ok(hasher.finalize().to_string())
}

/// The size of a result, or an error if it is not what `kind` says.
pub fn size(path: &Path, kind: &Type) -> io::Result<u64> {
    let found = fs::symlink_metadata(path)?;
    let wrong = |what: &str| {
        let expected = kind.describe();
        Err(io::Error::other(format!("it is {what} and not {expected}")))
    };
    if found.is_symlink() {
        return wrong("a link");
    }
    match (kind, found.is_dir()) {
        (Type::Folder, true) => {
            let entries = list(path, Belongs::ToStore)?;
            Ok(entries.iter().map(|entry| entry.seen.bytes).sum())
        }
        (Type::Folder, false) => wrong("a file"),
        (_, true) => wrong("a folder"),
        (_, false) if !found.is_file() => wrong("something special"),
        (_, false) => Ok(found.len()),
    }
}

/// Names, sizes and times: enough to notice that a program changed something,
/// and much faster than hashing it. A single file has the name "".
#[derive(Debug, Clone)]
pub struct Look(pub(crate) BTreeMap<String, Seen>);

impl Look {
    pub fn bytes(&self) -> u64 {
        self.0.values().map(|seen| seen.bytes).sum()
    }

    /// The same for one file in the folder.
    pub fn file(&self, name: &str) -> Option<Self> {
        let found = *self.0.get(name)?;
        Some(Self(BTreeMap::from([(String::new(), found)])))
    }

    /// The first visible file that is new, gone or different in `other`.
    pub fn first_change<'a>(&'a self, other: &'a Self) -> Option<&'a str> {
        let names = self.0.keys().chain(other.0.keys());
        let changed = names
            .filter(|name| is_visible_file(name))
            .filter(|name| !self.has_as_in(name, other));
        changed.min().map(|name| &name[..])
    }

    /// The first file of this one that somebody wrote to since, also if it has the
    /// same content again.
    pub fn first_touched<'a>(&'a self, now: &Self) -> Option<&'a str> {
        let mut names = self.0.keys().map(|name| &name[..]);
        names.find(|name| !self.has_as_in(name, now))
    }

    /// Whether there are the same files, and nobody wrote to any of them.
    pub fn is_untouched(&self, now: &Self) -> bool {
        self.0.len() == now.0.len() && self.first_touched(now).is_none()
    }

    fn has_as_in(&self, name: &str, now: &Self) -> bool {
        let both = self.0.get(name).zip(now.0.get(name));
        both.is_some_and(|(before, now)| before == now)
    }

    /// What to add to a message that says that this changed. Only the system's own time
    /// tells then, and that is also different after `chmod` or `ln`.
    pub fn doubt(&self, now: &Self) -> &'static str {
        match self.stamp() == now.stamp() {
            true => {
                ". Its size and time are as before, so maybe it only got other rights or another name. Nobody can tell that from changed content. Running it again helps, unless the step did this itself"
            }
            false => "",
        }
    }

    /// A short text that is different when the size or time of anything here is.
    pub fn stamp(&self) -> String {
        let mut hasher = blake3::Hasher::new();
        for (name, seen) in &self.0 {
            let since = seen.modified.duration_since(SystemTime::UNIX_EPOCH);
            hasher.update(&(name.len() as u64).to_le_bytes());
            hasher.update(name.as_bytes());
            hasher.update(&seen.bytes.to_le_bytes());
            hasher.update(&since.map_or(0, |since| since.as_nanos()).to_le_bytes());
        }
        hasher.finalize().to_string()
    }
}

pub fn look(path: &Path, belongs: Belongs) -> io::Result<Look> {
    let found = match belongs {
        Belongs::ToUser => fs::metadata(path)?,
        Belongs::ToStore => fs::symlink_metadata(path)?,
    };
    if !found.is_dir() {
        let look = Seen::new(&found, belongs)?;
        return Ok(Look(BTreeMap::from([(String::new(), look)])));
    }
    let entries = list(path, belongs)?.into_iter();
    let look = entries.map(|entry| (entry.name, entry.seen));
    Ok(Look(look.collect()))
}

/// How a file or folder of the user looks, in more detail than `Look`, and when
/// it last changed. On Unix that includes a time that programs cannot set.
#[cfg_attr(windows, allow(unused_mut))]
pub fn print(path: &Path) -> io::Result<(String, SystemTime)> {
    let mut hasher = blake3::Hasher::new();
    let mut newest = SystemTime::UNIX_EPOCH;
    let mut add = |name: &str, path: &Path| {
        let found = fs::metadata(path).map_err(|error| named(path, error))?;
        let mut times = vec![found.modified()?];
        let mut numbers = vec![found.len(), u64::from(found.is_dir())];
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let seconds =
                std::time::Duration::from_secs(found.ctime().try_into().unwrap_or_default());
            let rest =
                std::time::Duration::from_nanos(found.ctime_nsec().try_into().unwrap_or_default());
            times.push(SystemTime::UNIX_EPOCH + seconds + rest);
            numbers.extend([found.dev(), found.ino()]);
        }
        for time in times {
            newest = newest.max(time);
            let since = time
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default();
            numbers.extend([since.as_secs(), since.subsec_nanos().into()]);
        }
        hasher.update(&(name.len() as u64).to_le_bytes());
        hasher.update(name.as_bytes());
        for number in numbers {
            hasher.update(&number.to_le_bytes());
        }
        io::Result::Ok(())
    };
    if fs::metadata(path)?.is_dir() {
        for entry in list(path, Belongs::ToUser)? {
            add(&entry.name, &entry.path)?;
        }
    } else {
        add("", path)?;
    }
    Ok((hasher.finalize().to_string(), newest))
}

/// Whether any part of a path begins with a dot. Such files often have passwords.
pub fn is_hidden(path: &Path) -> bool {
    let starts_with_dot = |part: Component| matches!(part, Component::Normal(name) if name.to_string_lossy().starts_with('.'));
    path.components().any(starts_with_dot)
}

/// Every file and folder in a folder of the user, by its name there and where it is.
/// The name of a folder ends in `/`. A single file has the name "".
pub fn entries(path: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let found = fs::metadata(path)?;
    if found.is_file() {
        return Ok(vec![(String::new(), path.to_owned())]);
    }
    if !found.is_dir() {
        return Err(io::Error::other("it is not a normal file"));
    }
    let entries = list(path, Belongs::ToUser)?.into_iter();
    Ok(entries.map(|entry| (entry.name, entry.path)).collect())
}

/// The links in a folder of the user, however deep. None for a file.
pub fn links(path: &Path) -> io::Result<Vec<PathBuf>> {
    if !path.is_dir() {
        return Ok(Vec::new());
    }
    let links = list(path, Belongs::ToUser)?.into_iter();
    let links = links.filter(|entry| entry.is_link);
    Ok(links.map(|entry| entry.path).collect())
}

/// Gives a file, or every file in a folder, a second name without copying it.
/// Copies only where the disk cannot do that.
pub fn link(from: &Path, to: &Path) -> io::Result<()> {
    if fs::symlink_metadata(from)?.is_dir() {
        fs::create_dir_all(to)?;
        for entry in list(from, Belongs::ToStore)? {
            let to = to.join(&entry.name);
            if entry.name.ends_with('/') {
                fs::create_dir_all(to)?;
            } else {
                link_file(&entry.path, &to)?;
            }
        }
        return Ok(());
    }
    link_file(from, to)
}

fn link_file(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::hard_link(from, to).or_else(|_| fs::copy(from, to).map(|_| ()))
}

/// Makes sure a result is on the disk and not only in memory, and that a later
/// step cannot change it by accident.
pub fn settle(path: &Path) -> io::Result<()> {
    if fs::metadata(path)?.is_dir() {
        for entry in list(path, Belongs::ToStore)? {
            if !entry.name.ends_with('/') {
                settle_file(&entry.path)?;
            }
        }
        return Ok(());
    }
    settle_file(path)
}

fn settle_file(path: &Path) -> io::Result<()> {
    let found = fs::metadata(path)?;
    // The other name may be a file of the user, and must not change with ours. Rust
    // cannot see this on Windows. `Linked::separate` comes before this.
    if Seen::new(&found, Belongs::ToUser)?.names() > 1 {
        return Err(io::Error::other(format!(
            "`{}` still has another name",
            path.display()
        )));
    }
    let mut permissions = found.permissions();
    // A program may have done this already, and then Windows cannot sync it.
    if !permissions.readonly() {
        fs::OpenOptions::new().write(true).open(path)?.sync_all()?;
        permissions.set_readonly(true);
        fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

/// Copies a file or folder. Links of the user become the file behind them.
pub fn copy(from: &Path, to: &Path, belongs: Belongs, heed: Heed<'_>) -> io::Result<()> {
    if !fs::metadata(from)?.is_dir() {
        if let Some(folder) = to.parent() {
            fs::create_dir_all(folder)?;
        }
        return copy_file(from, to, heed);
    }
    fs::create_dir_all(to)?;
    for entry in list_with(from, belongs, heed)? {
        let to = to.join(&entry.name);
        if entry.name.ends_with('/') {
            fs::create_dir_all(to)?;
        } else {
            copy(&entry.path, &to, belongs, heed)?;
        }
    }
    Ok(())
}

/// How much of a file is copied before anyone is asked whether to go on.
const PIECE: u64 = 64 * 1024 * 1024;

fn copy_file(from: &Path, to: &Path, heed: Heed<'_>) -> io::Result<()> {
    let found = fs::metadata(from)?;
    heed(0)?;
    if found.len() <= PIECE {
        return fs::copy(from, to).map(|_| ());
    }
    let (mut source, mut copy) = (File::open(from)?, File::create(to)?);
    loop {
        let copied = io::copy(&mut io::Read::take(&mut source, PIECE), &mut copy)?;
        if copied == 0 {
            break;
        }
        heed(copied as usize)?;
    }
    fs::set_permissions(to, found.permissions())
}

fn list(folder: &Path, belongs: Belongs) -> io::Result<Vec<Entry>> {
    list_with(folder, belongs, &mut |_| Ok(()))
}

/// Everything in a folder, sorted by name.
pub(crate) fn list_with(folder: &Path, belongs: Belongs, heed: Heed<'_>) -> io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    let mut waiting = vec![(String::new(), folder.to_owned())];
    while let Some((prefix, folder)) = waiting.pop() {
        for file in fs::read_dir(&folder).map_err(|error| named(&folder, error))? {
            heed(0)?;
            let path = file?.path();
            let refuse = |reason: &str| {
                let shown = path.display();
                Err(io::Error::other(format!("`{shown}` {reason}")))
            };
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                return refuse("has a name that is not valid text");
            };
            if belongs == Belongs::ToUser && NOT_CONTENT.contains(&name) {
                continue;
            }
            let mut found = fs::symlink_metadata(&path).map_err(|error| named(&path, error))?;
            let is_link = found.is_symlink();
            if is_link {
                if belongs == Belongs::ToStore {
                    return refuse("is a link, and a result has to contain the file itself");
                }
                if far::is_link(&folder, &path) {
                    return refuse(far::LINK);
                }
                found = fs::metadata(&path).map_err(|error| named(&path, error))?;
                if found.is_dir() {
                    return refuse("is a link to a folder, which is not supported");
                }
            }
            if found.is_dir() {
                let name = format!("{prefix}{name}/");
                waiting.push((name.clone(), path.clone()));
                entries.push(Entry {
                    name,
                    path,
                    seen: Seen {
                        bytes: 0,
                        modified: SystemTime::UNIX_EPOCH,
                        system: None,
                    },
                    is_link: false,
                });
            } else if found.is_file() {
                entries.push(Entry {
                    name: format!("{prefix}{name}"),
                    seen: Seen::new(&found, belongs)?,
                    path,
                    is_link,
                });
            } else {
                return refuse("is not a normal file");
            }
        }
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

/// Names that Windows keeps for devices, also with an ending, as in `nul.txt`.
const DEVICES: &[&str] = &["con", "prn", "aux", "nul", "conin$", "conout$"];

/// Whether Windows opens a device instead of a file with this name.
pub fn is_device(name: &str) -> bool {
    let name = name.split('.').next().unwrap_or_default();
    let name = name.trim_end().to_lowercase();
    // Windows takes some small raised digits for digits too.
    let is_numbered = |rest: &str| {
        let mut rest = rest.chars();
        rest.next()
            .is_some_and(|c| c.is_ascii_digit() || "\u{b9}\u{b2}\u{b3}".contains(c))
            && rest.next().is_none()
    };
    let number = name.strip_prefix("com").or(name.strip_prefix("lpt"));
    DEVICES.contains(&&name[..]) || number.is_some_and(is_numbered)
}

/// An argument of a command as a path for `inside`. On Windows people write `\` in
/// those. Everywhere else, that is a character like any other.
pub fn with_slashes(argument: &str) -> String {
    match cfg!(windows) {
        true => argument.replace('\\', "/"),
        false => argument.to_owned(),
    }
}

/// Whether both name the same file of a project. On Windows and on most Macs, `A` is `a`.
pub fn is_same(one: &str, other: &str) -> bool {
    let parts = |path: &str| Some(inside(path).ok()?.join("/").to_lowercase());
    parts(one).is_some_and(|one| Some(one) == parts(other))
}

/// The parts of a path that stays in the folder where it starts, on every system.
/// Links are another matter: they do not show in the path.
pub fn inside(path: &str) -> Result<Vec<&str>, String> {
    let is_bad = |c: char| c == '\\' || c == ':' || c.is_control();
    if path.starts_with('/') || path.contains(is_bad) || path.split('/').any(|part| part == "..") {
        let shown = visible(path);
        return Err(format!(
            "`{shown}` must be a path inside the project, written with `/`"
        ));
    }
    let parts: Vec<&str> = path
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    let reason = if parts.is_empty() {
        "is not a file"
    } else if parts.iter().any(|part| is_device(part)) {
        "has a name that Windows keeps for itself"
    } else if parts.iter().any(|part| part.ends_with(['.', ' '])) {
        "has a name that Windows would change"
    } else {
        return Ok(parts);
    };
    Err(format!("`{}` {reason}", visible(path)))
}

pub(crate) fn named(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().expect("folder");
        for (path, content) in files {
            let path = folder.path().join(path);
            fs::create_dir_all(path.parent().expect("parent")).expect("create");
            fs::write(path, content).expect("write");
        }
        folder
    }

    fn hash_of(files: &[(&str, &str)]) -> String {
        hash(folder(files).path(), Belongs::ToUser).expect("hash")
    }

    #[test]
    fn a_folder_hash_notices_every_change_but_not_the_order() {
        let base = hash_of(&[("a", "1"), ("b/c", "2")]);
        assert_eq!(base, hash_of(&[("b/c", "2"), ("a", "1")]));
        for other in [
            &[("a", "1"), ("b/c", "3")][..],
            &[("a", "1"), ("b/d", "2")],
            &[("a", "1"), ("bc", "2")],
            &[("a", "1")],
            &[("a", "1"), ("b/c", "2"), ("e", "")],
        ] {
            assert_ne!(base, hash_of(other), "{other:?}");
        }
    }

    #[test]
    fn python_leftovers_are_not_content() {
        let clean = hash_of(&[("a.py", "1")]);
        assert_eq!(clean, hash_of(&[("a.py", "1"), ("__pycache__/a.pyc", "x")]));
    }

    #[cfg(unix)]
    #[test]
    fn links_count_as_their_file_and_are_refused_in_results() {
        let outside = folder(&[("real", "1")]);
        let linked = folder(&[]);
        let link = linked.path().join("a");
        std::os::unix::fs::symlink(outside.path().join("real"), &link).expect("link");
        assert_eq!(
            hash(linked.path(), Belongs::ToUser).expect("hash"),
            hash_of(&[("a", "1")])
        );
        assert!(size(linked.path(), &Type::Folder).is_err());
        assert!(size(&link, &Type::File(String::new())).is_err());
    }

    #[test]
    fn copying_a_large_file_can_be_stopped() {
        let folder = folder(&[]);
        let from = folder.path().join("large");
        let file = File::create(&from).expect("file");
        file.set_len(3 * PIECE + 1)
            .expect("a file with nothing in it");
        let to = folder.path().join("copy");
        copy(&from, &to, Belongs::ToUser, &mut |_| Ok(())).expect("copied");
        assert_eq!(fs::metadata(&to).expect("there").len(), 3 * PIECE + 1);

        let mut pieces = 0;
        let stopped = copy(&from, &to, Belongs::ToUser, &mut |bytes| {
            pieces += usize::from(bytes > 0);
            match pieces {
                2 => Err(io::Error::other("enough")),
                _ => Ok(()),
            }
        });
        stopped.expect_err("stopped");
        assert_eq!(fs::metadata(&to).expect("there").len(), 2 * PIECE);
    }
}
