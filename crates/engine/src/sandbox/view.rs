//! Wall 3: a view of the computer in which only the allowed files exist. It needs
//! "user namespaces", which some systems keep from ordinary programs, such as
//! Ubuntu and Docker.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use nix::errno::Errno;
use nix::mount::{MntFlags, MsFlags, mount, umount2};
use nix::sched::{CloneFlags, unshare};
use nix::sys::statvfs::{FsFlags, statvfs};
use nix::unistd::{getgid, getuid, pivot_root};

use super::{Allowed, Refusal};

const NONE: Option<&str> = None;

/// While the view is built, `OLD` is the computer as it was.
const OLD: &str = "/old";
const NEW: &str = "/new";

/// Where most programs put temporary files.
pub(super) const TMP: &str = "/tmp";

/// Something that also exists in the view, at the same path.
pub(super) struct Place {
    pub path: PathBuf,
    /// For what can belong to the user. Otherwise a program could still change its
    /// rights and dates.
    pub read_only: bool,
    /// Only a link or an empty folder, whatever is in it outside.
    pub is_way: bool,
}

/// Moves this process there. Places that do not exist are left out. The folder
/// `temporary` also becomes `/tmp`, if nothing else in there is needed. Returns
/// whether it did.
pub(super) fn enter(
    mut places: Vec<Place>,
    temporary: Option<&PathBuf>,
    allowed: &Allowed,
) -> Result<bool, Refusal> {
    let here =
        std::env::current_dir().map_err(|error| Refusal::new("the current folder", &error))?;
    become_owner(allowed.network)?;
    make_room()?;
    // Outer folders first, or they would cover the inner ones.
    places.sort_by(|a, b| a.path.cmp(&b.path));
    for place in &places {
        show(place).map_err(at(&place.path))?;
    }
    protect(&places)?;
    // Shared memory of its own, and names that programs expect.
    let memory = inside(NEW, "/dev/shm");
    fs::create_dir_all(&memory).map_err(at(&memory))?;
    empty(&memory, "mode=1777")?;
    if let Some(bytes) = allowed.shared_memory {
        shrink(&memory, bytes).map_err(at(&memory))?;
    }
    for (name, to) in [
        ("fd", "/proc/self/fd"),
        ("stdin", "/proc/self/fd/0"),
        ("stdout", "/proc/self/fd/1"),
        ("stderr", "/proc/self/fd/2"),
    ] {
        let name = inside(NEW, "/dev").join(name);
        if fs::symlink_metadata(&name).is_err() {
            symlink(to, &name).map_err(at(&name))?;
        }
    }
    let mut needed = places.iter().map(|place| &place.path).chain([&here]);
    let is_taken = needed.any(|path| path.starts_with(TMP) || Path::new(TMP).starts_with(path));
    let temporary = temporary.filter(|_| !is_taken);
    if let Some(temporary) = temporary {
        let tmp = inside(NEW, TMP);
        fs::create_dir_all(&tmp).map_err(at(&tmp))?;
        bind(&inside(OLD, temporary), &tmp).map_err(at(&tmp))?;
    }
    // Where the program starts exists too, but can be empty.
    let start = inside(NEW, &here);
    fs::create_dir_all(&start).map_err(at(&start))?;
    leave_old()?;
    std::env::set_current_dir(&here).map_err(at(&here))?;
    Ok(temporary.is_some())
}

/// Only the owner of a namespace may build a view. The user stays the same.
fn become_owner(network: bool) -> Result<(), Refusal> {
    let (user, group) = (getuid(), getgid());
    let mut parts = CloneFlags::CLONE_NEWUSER | CloneFlags::CLONE_NEWNS | CloneFlags::CLONE_NEWIPC;
    if !network {
        parts |= CloneFlags::CLONE_NEWNET;
    }
    unshare(parts).map_err(|error| {
        let refusal = Refusal::new("a new namespace", &error.into());
        // Systems that keep them from ordinary programs do it with a limit of 0.
        let is_limit = matches!(error, Errno::ENOSPC | Errno::EUSERS);
        Refusal {
            is_for_good: refusal.is_for_good || is_limit,
            ..refusal
        }
    })?;
    // Linux wants the groups fixed first.
    for (file, text) in [
        ("/proc/self/setgroups", "deny".to_owned()),
        ("/proc/self/uid_map", format!("{user} {user} 1")),
        ("/proc/self/gid_map", format!("{group} {group} 1")),
    ] {
        fs::write(file, text).map_err(at(file))?;
    }
    Ok(())
}

/// An empty root with `OLD` and `NEW` in it.
fn make_room() -> Result<(), Refusal> {
    // Nothing from here on may show up outside.
    let private = MsFlags::MS_REC | MsFlags::MS_PRIVATE;
    mount(NONE, "/", NONE, private, NONE).map_err(at("/"))?;
    empty(Path::new("/tmp"), "mode=0755")?;
    for name in [OLD, NEW] {
        let path = inside("/tmp", name);
        fs::create_dir(&path).map_err(at(&path))?;
    }
    pivot_root("/tmp", &inside("/tmp", OLD)).map_err(at("/tmp"))?;
    std::env::set_current_dir("/").map_err(at("/"))?;
    // It has to be a mount of its own to become the root later.
    bind(Path::new(NEW), Path::new(NEW)).map_err(at(NEW))
}

fn leave_old() -> Result<(), Refusal> {
    umount2(OLD, MntFlags::MNT_DETACH).map_err(at(OLD))?;
    std::env::set_current_dir(NEW).map_err(at(NEW))?;
    // Both at the same place: the old root ends up on top, and is taken off.
    pivot_root(".", ".").map_err(at(NEW))?;
    umount2(".", MntFlags::MNT_DETACH).map_err(at(NEW))
}

fn show(place: &Place) -> io::Result<()> {
    let (from, to) = (inside(OLD, &place.path), inside(NEW, &place.path));
    let Ok(found) = fs::symlink_metadata(&from) else {
        return Ok(());
    };
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    let is_there = fs::symlink_metadata(&to).is_ok();
    if found.is_symlink() {
        // `/bin` is often a link to `/usr/bin`.
        return match is_there {
            true => Ok(()),
            false => symlink(fs::read_link(&from)?, &to),
        };
    }
    if place.is_way {
        return fs::create_dir_all(&to);
    }
    if !is_there {
        match found.is_dir() {
            true => fs::create_dir(&to)?,
            false => fs::write(&to, "")?,
        }
    }
    Ok(bind(&from, &to)?)
}

/// Makes places read-only. Each disk inside a folder has a switch of its own.
fn protect(places: &[Place]) -> Result<(), Refusal> {
    let list = inside(OLD, "/proc/self/mountinfo");
    let list = fs::read(&list).map_err(at(&list))?;
    for line in list.split(|byte| *byte == b'\n') {
        let Some(path) = line.split(|byte| *byte == b' ').nth(4).map(unescaped) else {
            continue;
        };
        let Ok(shown) = path.strip_prefix(NEW) else {
            continue;
        };
        let shown = Path::new("/").join(shown);
        let around = places.iter().filter(|place| shown.starts_with(&place.path));
        // The innermost one decides.
        let place = around.max_by_key(|place| place.path.as_os_str().len());
        if place.is_some_and(|place| place.read_only) {
            make_read_only(&path).map_err(at(&shown))?;
        }
    }
    Ok(())
}

/// `mountinfo` writes a space as `\040`, and three other characters like that.
fn unescaped(text: &[u8]) -> PathBuf {
    let mut path = Vec::new();
    let mut rest = text;
    while let Some((first, after)) = rest.split_first() {
        let code = after.get(..3).filter(|_| *first == b'\\');
        let code = code.and_then(|code| str::from_utf8(code).ok());
        match code.and_then(|code| u8::from_str_radix(code, 8).ok()) {
            Some(byte) => {
                path.push(byte);
                rest = &after[3..];
            }
            None => {
                path.push(*first);
                rest = after;
            }
        }
    }
    OsString::from_vec(path).into()
}

fn make_read_only(path: &Path) -> nix::Result<()> {
    // Linux refuses to lose limits that the place already has.
    let old = statvfs(path)?.flags();
    let mut flags = MsFlags::MS_BIND | MsFlags::MS_REMOUNT | MsFlags::MS_RDONLY;
    flags |= MsFlags::MS_NOSUID | MsFlags::MS_NODEV;
    if old.contains(FsFlags::ST_NOEXEC) {
        flags |= MsFlags::MS_NOEXEC;
    }
    mount(NONE, path, NONE, flags, NONE)
}

fn bind(from: &Path, to: &Path) -> nix::Result<()> {
    mount(
        Some(from),
        to,
        NONE,
        MsFlags::MS_BIND | MsFlags::MS_REC,
        NONE,
    )
}

/// A new and empty folder that is only in memory.
fn empty(path: &Path, mode: &str) -> Result<(), Refusal> {
    let flags = MsFlags::MS_NOSUID | MsFlags::MS_NODEV;
    mount(Some("tmpfs"), path, Some("tmpfs"), flags, Some(mode)).map_err(at(path))
}

/// Gives such a folder room for this many bytes, if that is less than it has.
fn shrink(path: &Path, bytes: u64) -> nix::Result<()> {
    let found = statvfs(path)?;
    if bytes >= found.blocks().saturating_mul(found.fragment_size()) {
        return Ok(());
    }
    let flags = MsFlags::MS_REMOUNT | MsFlags::MS_NOSUID | MsFlags::MS_NODEV;
    let size = format!("size={bytes}");
    mount(NONE, path, NONE, flags, Some(&size[..]))
}

fn inside(root: &str, path: impl AsRef<Path>) -> PathBuf {
    let path = path.as_ref();
    Path::new(root).join(path.strip_prefix("/").unwrap_or(path))
}

fn at<E: Into<io::Error>>(path: impl AsRef<Path>) -> impl Fn(E) -> Refusal {
    move |error| Refusal::new(format!("`{}`", path.as_ref().display()), &error.into())
}
