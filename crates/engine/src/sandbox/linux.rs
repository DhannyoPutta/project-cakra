//! Locks this process in, on Linux.

use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use landlock::{
    ABI, Access as _, AccessFs, AccessNet, BitFlags, CompatLevel, Compatible, PathBeneath, PathFd,
    PathFdError, Ruleset, RulesetAttr, RulesetCreated, RulesetCreatedAttr, RulesetError,
    RulesetStatus, Scope,
};
use nix::libc;
use nix::sys::stat::{SFlag, fstat};

use super::view::{self, Place};
use super::{Allowed, Order, Refusal, SYSTEM, calls};
use crate::few;

/// About the computer and its programs. DuckDB and joblib do not work without the
/// whole of `/proc`. Linux itself keeps the memory and settings in it closed.
const ABOUT: &[&str] = &[
    "/proc",
    "/sys/devices/system",
    "/sys/fs/cgroup",
    "/sys/kernel/mm",
];
const DEVICES: &[&str] = &[
    "/dev/null",
    "/dev/zero",
    "/dev/full",
    "/dev/random",
    "/dev/urandom",
];
/// `multiprocessing` keeps its locks here.
const SHARED_MEMORY: &str = "/dev/shm";
/// How the devices of graphics cards begin. `dxg` is the one inside WSL.
const GPUS: &[&str] = &["nvidia", "dri", "kfd", "dxg"];
/// Where to ask for the address of a website. Often a link to a place that is not
/// in `SYSTEM`.
const NAME_SERVERS: &str = "/etc/resolv.conf";

/// The oldest Linux with a sandbox is 6.2.
const OLDEST: ABI = ABI::V3;
/// From Linux 6.12 on, signals are limited too.
const WITH_SIGNALS: ABI = ABI::V6;

/// Only comes back if that did not work.
pub(super) fn become_program(program: &[OsString], has_tmp: bool) -> Result<(), String> {
    let (program, arguments) = program.split_first().ok_or("there is no program")?;
    let mut command = Command::new(program);
    command.env_remove(few::LIMITED);
    if has_tmp {
        // Unix sockets are made there, and their path has to be short.
        command.env("TMPDIR", view::TMP);
    }
    let error = command.args(arguments).exec();
    Err(format!(
        "could not start `{}` inside its sandbox: {error}",
        program.display()
    ))
}

/// Whether Linux says with this that it does not know or permit something. It has
/// other errors for trouble that passes, such as too little memory.
pub(super) fn is_unknown(error: &io::Error) -> bool {
    let known = [
        libc::ENOSYS,
        libc::EOPNOTSUPP,
        libc::EPERM,
        libc::EACCES,
        // A part of a request, or a kind of disk.
        libc::EINVAL,
        libc::ENODEV,
    ];
    error
        .raw_os_error()
        .is_some_and(|code| known.contains(&code))
}

/// The same for the error of a library, which has the one of Linux inside. Without
/// that, the library itself found that Linux or the processor is not enough.
fn refused(what: &str, error: &(dyn Error + 'static)) -> Refusal {
    let mut cause = Some(error);
    let mut linux = None;
    while let Some(error) = cause {
        linux = linux.or(error.downcast_ref::<io::Error>());
        cause = error.source();
    }
    Refusal {
        why: format!("{what}: {error}"),
        is_for_good: linux.is_none_or(is_unknown),
    }
}

/// Has to work completely or not at all. Returns whether the program has a `/tmp`
/// of its own.
pub(super) fn lock(order: &Order) -> Result<bool, Refusal> {
    order.allowed.paths().try_for_each(check)?;
    refuse_nested(&order.allowed)?;
    close_leftovers().map_err(|error| format!("could not close open files: {error}"))?;
    let places = places(&order.allowed);
    let unix_sockets = order.view && !reaches_others(order, &places);
    let mut has_tmp = false;
    if order.view {
        let temporary = order.allowed.temporary.first();
        has_tmp = view::enter(places, temporary, &order.allowed)
            .map_err(|refusal| refusal.about("this Linux gives programs no view of their own"))?;
    }
    limit_files(&order.allowed, order.signals).map_err(|error| {
        refused(
            "this Linux cannot limit which files a program opens",
            &*error,
        )
    })?;
    let few_processors = std::env::var_os(few::LIMITED).is_some();
    calls::limit(
        order.allowed.network,
        unix_sockets,
        order.view,
        few_processors,
    )
    .map_err(|error| refused("this Linux cannot limit what a program asks for", &*error))?;
    Ok(has_tmp)
}

/// A link could lead somewhere else than when the user was asked.
fn check((word, path): (&str, &PathBuf)) -> Result<(), String> {
    let shown = path.display();
    if word == "--way" {
        let found = fs::symlink_metadata(path).map_err(|error| format!("`{shown}`: {error}"))?;
        let is_way = found.is_symlink() || found.is_dir();
        let folder = path.parent().unwrap_or(path);
        return match is_way && fs::canonicalize(folder).is_ok_and(|real| real == folder) {
            true => Ok(()),
            false => Err(format!(
                "`{shown}` is not a link or folder in a real folder"
            )),
        };
    }
    let real = fs::canonicalize(path).map_err(|error| format!("`{shown}`: {error}"))?;
    if real != *path {
        return Err(format!("`{shown}` is not the real path of a file"));
    }
    if word != "--read" && !real.is_dir() {
        return Err(format!("`{shown}` is not a folder"));
    }
    Ok(())
}

/// Wall 1 adds up what the folders around a file allow, so a stricter word inside
/// one of these would mean nothing.
fn refuse_nested(allowed: &Allowed) -> Result<(), String> {
    let (read, list) = (&allowed.read, &allowed.list);
    let (write, temporary) = (&allowed.write, &allowed.temporary);
    for (outer, inner) in [
        (write, vec![read, list]),
        (temporary, vec![read, list, write]),
    ] {
        for (outer, inner) in outer.iter().flat_map(|outer| {
            inner
                .iter()
                .copied()
                .flatten()
                .map(move |inner| (outer, inner))
        }) {
            if inner.starts_with(outer) {
                return Err(format!(
                    "`{}` is in `{}`, where more is allowed",
                    inner.display(),
                    outer.display()
                ));
            }
        }
    }
    Ok(())
}

/// Everything that wall 1 allows, for wall 3. Shared memory is made new there.
fn places(allowed: &Allowed) -> Vec<Place> {
    let all = |paths: &[&str]| paths.iter().map(PathBuf::from).collect::<Vec<_>>();
    // Most of it belongs to nobody, but `/opt` can have programs of the user.
    let mut system = all(SYSTEM);
    let mut devices = [all(&["/proc", "/sys"]), all(DEVICES)].concat();
    if allowed.network {
        system.extend(fs::canonicalize(NAME_SERVERS));
    }
    if allowed.gpu {
        devices.extend(gpus());
    }
    let system = [(system, true), (devices, false)];
    let system = system.into_iter().flat_map(|(paths, read_only)| {
        let place = move |path| Place {
            path,
            read_only,
            is_way: false,
        };
        paths.into_iter().map(place)
    });
    let own = allowed.paths().map(|(word, path)| Place {
        path: path.clone(),
        read_only: matches!(word, "--read" | "--list"),
        is_way: word == "--way",
    });
    system.chain(own).collect()
}

/// Whether a program in its own view could still talk to one outside through a
/// Unix socket, for example to Docker. Linux before 7.1 cannot limit those by path.
fn reaches_others(order: &Order, places: &[Place]) -> bool {
    // Some have no file. They belong to the network, or are closed with signals.
    if order.allowed.network && !order.signals {
        return true;
    }
    let Ok(all) = fs::read("/proc/net/unix") else {
        return true;
    };
    // The first line names the columns.
    let mut names = all.split(|byte| *byte == b'\n').skip(1).map(socket_name);
    names.any(|name| match name.first() {
        // It has no name, or one without a file. See above.
        None | Some(b'@') => false,
        Some(b'/') => {
            let path = Path::new(OsStr::from_bytes(name));
            let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
            places.iter().any(|place| path.starts_with(&place.path))
        }
        // It starts in a folder that nobody can tell any more.
        Some(_) => true,
    })
}

/// The last of eight columns in `/proc/net/unix`. It can have spaces.
fn socket_name(line: &[u8]) -> &[u8] {
    let mut rest = line.trim_ascii_start();
    for _ in 0..7 {
        let end = rest.iter().position(u8::is_ascii_whitespace);
        rest = rest[end.unwrap_or(rest.len())..].trim_ascii_start();
    }
    rest
}

/// Files that whoever started us left open would stay open for the program.
fn close_leftovers() -> io::Result<()> {
    let open: Vec<i32> = fs::read_dir("/proc/self/fd")?
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
        .filter(|number| *number > 2)
        .collect();
    for number in open {
        // One of them is the list itself, which is closed already.
        let _ = nix::unistd::close(number);
    }
    Ok(())
}

/// Wall 1, Landlock: which files, and no signals to programs outside.
fn limit_files(allowed: &Allowed, signals: bool) -> Result<(), Box<dyn Error>> {
    let look = AccessFs::ReadFile | AccessFs::ReadDir;
    let start = look | AccessFs::Execute;
    let device = AccessFs::ReadFile | AccessFs::WriteFile;
    let everything = AccessFs::from_all(WITH_SIGNALS);
    let folder = everything & !(AccessFs::MakeChar | AccessFs::MakeBlock | AccessFs::IoctlDev);
    let result =
        folder & !(AccessFs::MakeSym | AccessFs::MakeSock | AccessFs::MakeFifo | AccessFs::Execute);
    // `Refer` is moving to another folder. A folder with a link in it could get
    // into the results that way. Programs copy instead, as between two disks.
    let temporary = folder & !AccessFs::Refer;

    let abi = if signals { WITH_SIGNALS } else { OLDEST };
    let mut ruleset = Ruleset::default()
        // An error instead of a weaker lock.
        .set_compatibility(CompatLevel::HardRequirement)
        .handle_access(AccessFs::from_all(abi))?;
    if signals {
        ruleset = ruleset.scope(Scope::Signal | Scope::AbstractUnixSocket)?;
        if !allowed.network {
            // Wall 2 refuses these as well.
            ruleset = ruleset.handle_access(AccessNet::from_all(abi))?;
        }
    }
    let mut rules = Rules {
        ruleset: ruleset.create()?,
        known: AccessFs::from_all(abi),
    };

    rules.system(SYSTEM, start)?;
    rules.system(ABOUT, look)?;
    rules.system(DEVICES, device)?;
    rules.system(&[SHARED_MEMORY], result)?;
    if allowed.network {
        rules.system(&[NAME_SERVERS], AccessFs::ReadFile.into())?;
    }
    if allowed.gpu {
        rules.system(&gpus(), device | AccessFs::ReadDir | AccessFs::IoctlDev)?;
    }
    for (paths, access) in [
        (&allowed.read, start),
        (&allowed.list, AccessFs::ReadDir.into()),
        (&allowed.write, result),
        (&allowed.temporary, temporary),
    ] {
        for path in paths {
            rules.add(PathFd::new(path)?, access)?;
        }
    }

    // Names such as `/dev/stderr` open these again. If they are files, the program
    // has them open anyway, so this gives it nothing new.
    let (input, output, errors) = (io::stdin(), io::stdout(), io::stderr());
    let write = AccessFs::WriteFile | AccessFs::Truncate;
    for (stream, access) in [
        (input.as_fd(), AccessFs::ReadFile.into()),
        (output.as_fd(), write),
        (errors.as_fd(), write),
    ] {
        if is(stream, SFlag::S_IFREG) {
            rules.add(stream, access)?;
        }
    }

    let status = rules.ruleset.restrict_self()?;
    if status.ruleset != RulesetStatus::FullyEnforced || !status.no_new_privs {
        return Err("only a part of it works".into());
    }
    Ok(())
}

struct Rules {
    ruleset: RulesetCreated,
    /// What this version of Landlock can refuse. It accepts no rule about more.
    known: BitFlags<AccessFs>,
}

impl Rules {
    fn add(&mut self, place: impl AsFd, access: BitFlags<AccessFs>) -> Result<(), RulesetError> {
        let mut access = access & self.known;
        if !is(place.as_fd(), SFlag::S_IFDIR) {
            access &= AccessFs::from_file(WITH_SIGNALS);
        }
        (&mut self.ruleset).add_rule(PathBeneath::new(place, access))?;
        Ok(())
    }

    /// Skips what this system does not have, or does not show to the user.
    fn system(
        &mut self,
        paths: &[impl AsRef<Path>],
        access: BitFlags<AccessFs>,
    ) -> Result<(), Box<dyn Error>> {
        for path in paths {
            match PathFd::new(path) {
                Ok(place) => self.add(place, access)?,
                Err(PathFdError::OpenCall { source, .. })
                    if matches!(
                        source.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
                    ) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }
}

fn is(place: BorrowedFd, kind: SFlag) -> bool {
    let found = fstat(place).map(|found| SFlag::from_bits_truncate(found.st_mode));
    found.is_ok_and(|found| found & SFlag::S_IFMT == kind)
}

fn gpus() -> Vec<PathBuf> {
    let is_gpu = |path: &PathBuf| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        GPUS.iter().any(|gpu| name.starts_with(gpu))
    };
    let devices = fs::read_dir("/dev").into_iter().flatten();
    devices
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(is_gpu)
        .collect()
}
