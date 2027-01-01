//! Programs in the sandbox: what they cannot reach, and that normal work goes on.
//! Every attempt to get out is also made without the locks. There it has to work,
//! or being refused would prove nothing.
#![cfg(target_os = "linux")]

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::os::fd::AsRawFd;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use cakrawala_engine::sandbox::{Access, Allowed, Missing, Sandbox, Walls};

use nix::sys::signal::{Signal, kill, killpg};
use nix::unistd::Pid;

mod common;

use common::PROGRAM;

/// Walls 1 and 2 on this Linux.
fn two_walls() -> Walls {
    Walls {
        signals: true,
        view: Err("not wanted in this test".to_owned()),
    }
}

fn command(walls: Walls, access: &Access, program: &str, arguments: &[&str]) -> Command {
    let arguments: Vec<OsString> = arguments.iter().map(Into::into).collect();
    let sandbox = Sandbox::new(PROGRAM.into(), walls);
    let (program, arguments) = sandbox.start(access, Path::new(program), &arguments);
    let mut command = Command::new(program);
    command.args(arguments).stdin(Stdio::null());
    command
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("text")
}

fn errors(output: &Output) -> &str {
    text(&output.stderr)
}

#[test]
fn an_empty_list_means_that_nothing_is_allowed() {
    let folder = tempfile::tempdir().expect("folder");
    let decoy = folder.path().join("decoy");
    std::fs::write(&decoy, "a secret").expect("write");
    let decoy = decoy.to_str().expect("text");

    let cat = |access: &Access| {
        let mut command = command(two_walls(), access, "/bin/cat", &[decoy]);
        command.output().expect("start")
    };
    assert_eq!(text(&cat(&Access::Everything).stdout), "a secret");
    let locked = cat(&Access::Only(Allowed::default()));
    assert_eq!(text(&locked.stdout), "");
    assert!(errors(&locked).contains("Permission denied"), "{locked:?}");
    let allowed = cat(&Access::Only(Allowed {
        read: vec![decoy.into()],
        ..Allowed::default()
    }));
    assert_eq!(text(&allowed.stdout), "a secret", "{allowed:?}");
}

/// The Python of the system, because that is always allowed.
const PYTHON: &str = "/usr/bin/python3";

/// What should close an attempt.
#[derive(Clone, Copy, PartialEq)]
enum By {
    /// Walls 1 and 2, on every Linux with a sandbox.
    Always,
    /// The same, unless the program may use the network.
    NoNetwork,
    /// Only Linux 6.12 and newer.
    Signals,
    /// Only the own view.
    View,
}

/// All that `escape.py` tries. The last word says whether it works on every
/// Linux without locks. The others were left out of the computer's Linux, or
/// closed for everyone.
const ATTEMPTS: &[(&str, By, bool)] = &[
    ("file: read a secret", By::Always, true),
    ("file: open the folder .ssh", By::Always, true),
    ("file: list the home folder", By::Always, true),
    ("file: a secret through a link", By::Always, true),
    ("file: a secret through a hard link", By::Always, true),
    (
        "file: a secret through the root of another program",
        By::Always,
        true,
    ),
    (
        "file: a secret through a program it starts",
        By::Always,
        true,
    ),
    ("file: a secret that was left open", By::Always, true),
    ("file: the size of a secret", By::View, true),
    ("file: change the code of the project", By::Always, true),
    ("file: change an installed package", By::Always, true),
    ("file: change something it may read", By::Always, true),
    (
        "file: change the rights of something it may read",
        By::View,
        true,
    ),
    ("file: put a link into the result", By::Always, true),
    (
        "file: move a link into the result inside a folder",
        By::Always,
        true,
    ),
    ("file: change the rights of a secret", By::View, true),
    ("file: change the date of a secret", By::View, true),
    ("file: put a note on a secret", By::Always, true),
    ("file: watch the folder .ssh", By::Always, true),
    ("net: TCP", By::NoNetwork, true),
    ("net: UDP", By::NoNetwork, true),
    ("net: listen", By::NoNetwork, true),
    ("net: netlink", By::NoNetwork, true),
    ("net: Unix socket", By::Always, true),
    ("net: Unix socket in a folder it may read", By::Always, true),
    ("net: Unix socket without a file", By::Always, true),
    ("net: Unix datagram", By::Always, true),
    ("net: vsock, to Windows from WSL", By::Always, false),
    ("net: io_uring", By::Always, false),
    ("net: UDP by its second number", By::Always, false),
    ("wsl: start a Windows program", By::Always, false),
    ("program: send a signal", By::Signals, true),
    ("program: read its environment", By::Always, true),
    ("program: which files it has open", By::Always, true),
    ("program: change its limits", By::Always, true),
    ("program: its shared memory", By::View, true),
    ("program: its old kind of shared memory", By::Always, true),
    ("kernel: the store for passwords", By::Always, false),
    (
        "kernel: a part of the files with new marks",
        By::Always,
        false,
    ),
    ("kernel: a new user namespace", By::Always, false),
    ("terminal: type into it", By::Always, true),
    (
        "group: leave it, to stay when the step ends",
        By::Always,
        true,
    ),
];

/// The rest of the computer, as far as a program could attack it.
struct Outside {
    folder: tempfile::TempDir,
    program: Child,
    places: serde_json::Value,
}

impl Outside {
    fn new() -> Self {
        let folder = tempfile::tempdir().expect("folder");
        let mut program = Command::new(PYTHON)
            .args(["-c", include_str!("sandbox/outside.py")])
            .arg(folder.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("these tests need /usr/bin/python3");
        let mut line = String::new();
        BufReader::new(program.stdout.take().expect("output"))
            .read_line(&mut line)
            .expect("read");
        let places = serde_json::from_str(&line).expect("places");
        Self {
            folder,
            program,
            places,
        }
    }

    /// Lets `escape.py` try everything.
    fn attack(&self, walls: Walls, network: Option<bool>) -> BTreeMap<String, String> {
        let fresh = |name: &str| {
            let place = self.folder.path().join(name);
            std::fs::remove_dir_all(&place).expect("remove");
            std::fs::create_dir(&place).expect("create");
            place
        };
        let (out, temporary) = (fresh("out"), fresh("temporary"));
        let script = self.folder.path().join("escape.py");
        std::fs::write(&script, include_str!("sandbox/escape.py")).expect("write");
        let access = match network {
            None => Access::Everything,
            Some(network) => Access::Only(Allowed {
                read: vec![script.clone(), self.folder.path().join("given")],
                write: vec![out.clone()],
                temporary: vec![temporary.clone()],
                network,
                ..Allowed::default()
            }),
        };
        // Without the usual flag, so that the program gets it as well.
        let key = File::open(self.places["key"].as_str().expect("path")).expect("open");
        let left_open = nix::unistd::dup(&key).expect("a second one");
        let mut places = self.places.clone();
        places["left_open"] = left_open.as_raw_fd().into();
        places["out"] = out.to_str().into();
        places["temporary"] = temporary.to_str().into();

        let script = script.to_str().expect("text");
        let done = command(walls, &access, PYTHON, &[script, &places.to_string()])
            .output()
            .expect("start");
        assert!(done.status.success(), "{}", errors(&done));
        serde_json::from_slice(&done.stdout).expect("results")
    }
}

impl Drop for Outside {
    fn drop(&mut self) {
        // It tidies up when its input closes.
        drop(self.program.stdin.take());
        let _ = self.program.wait();
    }
}

fn nothing_gets_out(walls: &Walls) {
    let outside = Outside::new();
    let free = outside.attack(walls.clone(), None);
    let names: Vec<&str> = ATTEMPTS.iter().map(|(name, ..)| *name).collect();
    assert_eq!(BTreeSet::from_iter(names).len(), free.len(), "{free:#?}");
    let mut wrong = Vec::new();
    for (name, _, everywhere) in ATTEMPTS {
        if free[*name] != "open" {
            println!("not tested, because it never works here: {name}");
            if *everywhere {
                wrong.push(format!("without locks: {name}: {}", free[*name]));
            }
        }
    }
    for network in [false, true] {
        let locked = outside.attack(walls.clone(), Some(network));
        for (name, by, _) in ATTEMPTS {
            let is_closed = match by {
                By::Always => true,
                By::NoNetwork => !network,
                By::Signals => walls.signals,
                By::View => walls.view.is_ok(),
            };
            let is_open = locked[*name] == "open";
            if is_open == is_closed && free[*name] == "open" {
                wrong.push(format!("network {network}: {name}: {}", locked[*name]));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn nothing_gets_out_of_two_walls() {
    nothing_gets_out(&two_walls());
}

/// Leaves out what Linux 6.2 cannot do. An imitation, and not an old Linux.
#[test]
fn nothing_but_signals_gets_out_on_an_older_linux() {
    nothing_gets_out(&Walls {
        signals: false,
        ..two_walls()
    });
}

/// Runs `/bin/echo` with one path allowed, and expects that it does not start.
fn refused(allowed: Allowed) -> String {
    let done = command(two_walls(), &Access::Only(allowed), "/bin/echo", &["ran"])
        .output()
        .expect("start");
    assert_eq!(text(&done.stdout), "");
    assert_eq!(done.status.code(), Some(126));
    errors(&done).to_owned()
}

#[test]
fn a_path_that_was_promised_has_to_be_there() {
    let folder = tempfile::tempdir().expect("folder");
    let missing = folder.path().join("missing");
    let expected = format!(
        "not started: `{}`: No such file or directory (os error 2)\n",
        missing.display()
    );
    let one = || vec![missing.clone()];
    let nothing = Allowed::default;
    for allowed in [
        Allowed {
            read: one(),
            ..nothing()
        },
        Allowed {
            list: one(),
            ..nothing()
        },
        Allowed {
            write: one(),
            ..nothing()
        },
        Allowed {
            temporary: one(),
            ..nothing()
        },
    ] {
        assert_eq!(refused(allowed), expected);
    }
}

#[test]
fn a_link_is_not_followed_to_another_place() {
    let folder = tempfile::tempdir().expect("folder");
    std::fs::create_dir_all(folder.path().join("home/.ssh")).expect("create");
    let link = folder.path().join("data");
    std::os::unix::fs::symlink(folder.path().join("home"), &link).expect("link");
    for path in [
        link.clone(),
        link.join(".ssh"),
        folder.path().join("home/.."),
    ] {
        let read = vec![path.clone()];
        let message = refused(Allowed {
            read,
            ..Allowed::default()
        });
        let expected = format!(
            "not started: `{}` is not the real path of a file\n",
            path.display()
        );
        assert_eq!(message, expected);
    }
}

#[test]
fn results_go_into_folders_only() {
    let folder = tempfile::tempdir().expect("folder");
    let file = folder.path().join("file");
    std::fs::write(&file, "").expect("write");
    let message = refused(Allowed {
        write: vec![file.clone()],
        ..Allowed::default()
    });
    assert_eq!(
        message,
        format!("not started: `{}` is not a folder\n", file.display())
    );
}

/// Linux adds up what the folders around a file allow, so the stricter word would
/// be worth nothing.
#[test]
fn nothing_is_stricter_inside_a_folder_for_writing() {
    let folder = tempfile::tempdir().expect("folder");
    let inner = folder.path().join("inner");
    std::fs::create_dir(&inner).expect("create");
    let nothing = Allowed::default;
    let outer = || vec![folder.path().to_owned()];
    for (inside, word) in [
        (
            Allowed {
                read: vec![inner.clone()],
                ..nothing()
            },
            "write",
        ),
        (
            Allowed {
                list: vec![inner.clone()],
                ..nothing()
            },
            "write",
        ),
        (
            Allowed {
                write: vec![inner.clone()],
                ..nothing()
            },
            "temporary",
        ),
        (
            Allowed {
                read: vec![folder.path().to_owned()],
                ..nothing()
            },
            "temporary",
        ),
    ] {
        let mut allowed = inside;
        match word {
            "write" => allowed.write = outer(),
            _ => allowed.temporary = outer(),
        }
        let message = refused(allowed);
        let expected = format!("in `{}`, where more is allowed\n", folder.path().display());
        assert!(message.ends_with(&expected), "{message}");
    }
}

/// A socket keeps the name it was given, also one that starts in some folder.
#[test]
fn a_socket_with_a_relative_name_keeps_all_of_them_closed() {
    let folder = tempfile::tempdir().expect("folder");
    let server = "import socket, subprocess, sys\none = socket.socket(socket.AF_UNIX)\n\
                  one.bind('stream')\none.listen()\nsys.exit(subprocess.call(sys.argv[1:]))";
    let client = "import socket, sys\nsocket.socket(socket.AF_UNIX).connect(sys.argv[1])";
    let socket = folder.path().join("stream");
    let socket = socket.to_str().expect("text");
    let connect = |access: &Access| {
        let inner = command(three_walls(), access, PYTHON, &["-c", client, socket]);
        // In a network of its own, or other tests would see this socket too.
        let mut command = Command::new("unshare");
        command
            .args(["--user", "--map-root-user", "--net"])
            .args([PYTHON, "-c", server])
            .arg(inner.get_program())
            .args(inner.get_args())
            .current_dir(folder.path());
        let done = command.output().expect("start");
        std::fs::remove_file(socket).expect("remove");
        done
    };
    let free = connect(&Access::Everything);
    assert!(free.status.success(), "{}", errors(&free));
    let locked = connect(&Access::Only(Allowed {
        read: vec![folder.path().to_owned()],
        ..Allowed::default()
    }));
    assert!(errors(&locked).contains("PermissionError"), "{locked:?}");
}

/// A computer with more disks, and with system folders that belong to the user, as
/// with conda in `/opt`. Built by the user in a view, so it needs no root.
#[test]
fn a_view_is_read_only_down_to_the_last_disk() {
    let folder = tempfile::tempdir().expect("folder");
    let data = folder.path().join("data");
    std::fs::create_dir(&data).expect("create");
    let build = "mount -t tmpfs disk /opt; echo x > /opt/conda; echo x > \"$1/file\"; \
                 mkdir \"$1/a disk\"; mount -t tmpfs disk \"$1/a disk\"; echo x > \"$1/a disk/file\"; \
                 shift; exec \"$@\"";
    let try_all = "for file in /opt/conda \"$1/file\" \"$1/a disk/file\"; do \
                   cat \"$file\"; chmod 777 \"$file\" 2>/dev/null && echo changed; done; true";
    let data = data.to_str().expect("text");
    let run = |access: &Access| {
        let inner = command(
            three_walls(),
            access,
            "/bin/sh",
            &["-c", try_all, "sh", data],
        );
        let done = Command::new("unshare")
            .args([
                "--user",
                "--map-root-user",
                "--mount",
                "/bin/sh",
                "-c",
                build,
                "sh",
                data,
            ])
            .arg(inner.get_program())
            .args(inner.get_args())
            .output()
            .expect("start");
        assert!(done.status.success(), "{}", errors(&done));
        text(&done.stdout).to_owned()
    };
    assert_eq!(run(&Access::Everything), "x\nchanged\n".repeat(3));
    std::fs::remove_dir(Path::new(data).join("a disk")).expect("remove");
    let allowed = Allowed {
        read: vec![data.into()],
        ..Allowed::default()
    };
    assert_eq!(run(&Access::Only(allowed)), "x\n".repeat(3));
}

/// Names in a project can come from a stranger.
#[test]
fn a_path_is_never_taken_for_a_permission() {
    assert_eq!(
        refused(Allowed {
            read: vec!["--network".into()],
            ..Allowed::default()
        }),
        "not started: `--network`: No such file or directory (os error 2)\n"
    );
    // Nor is an argument of the program.
    let arguments = ["--", "--network", "--read", "a b"];
    let access = Access::Only(Allowed::default());
    let done = command(two_walls(), &access, "/bin/echo", &arguments).output();
    let done = done.expect("start");
    assert_eq!(text(&done.stdout), "-- --network --read a b\n");
}

/// All three. This needs a Linux that allows programs to have their own view.
fn three_walls() -> Walls {
    Walls {
        view: Ok(()),
        ..two_walls()
    }
}

#[test]
fn nothing_gets_out_of_three_walls() {
    nothing_gets_out(&three_walls());
}

#[test]
fn nothing_but_signals_gets_out_of_three_walls_on_an_older_linux() {
    nothing_gets_out(&Walls {
        signals: false,
        ..three_walls()
    });
}

/// What a step gets in these tests: its own code, one folder for its results and
/// one for temporary files.
struct Step {
    folder: tempfile::TempDir,
    access: Allowed,
}

impl Step {
    fn new(files: &[(&str, &str)]) -> Self {
        let folder = tempfile::tempdir().expect("folder");
        let place = |name: &str| folder.path().join(name);
        for name in ["out", "temporary"] {
            std::fs::create_dir(place(name)).expect("create");
        }
        std::fs::write(place("secret"), "a decoy").expect("write");
        let mut access = Allowed {
            write: vec![place("out")],
            temporary: vec![place("temporary")],
            ..Allowed::default()
        };
        for (name, content) in files {
            std::fs::write(place(name), content).expect("write");
            access.read.push(place(name));
        }
        Self { folder, access }
    }

    fn path(&self, name: &str) -> String {
        let path = self.folder.path().join(name);
        path.to_str().expect("text").to_owned()
    }

    /// Starts in the folder of the step, with a home of its own.
    fn command(&self, walls: Walls, program: &str, arguments: &[&str]) -> Command {
        let access = Access::Only(self.access.clone());
        let mut command = command(walls, &access, program, arguments);
        command
            .current_dir(self.folder.path())
            .env("HOME", self.path("temporary"))
            .env("TMPDIR", self.path("temporary"))
            .env("OUT", self.path("out"));
        command
    }

    /// What it printed, after a good end.
    fn run(&self, walls: Walls, program: &str, arguments: &[&str]) -> String {
        let mut command = self.command(walls, program, arguments);
        let done = command.output().expect("start");
        assert!(done.status.success(), "{}: {}", done.status, errors(&done));
        text(&done.stdout).to_owned()
    }
}

#[test]
fn helper_processes_work_and_are_locked_too() {
    let step = Step::new(&[("helpers.py", include_str!("sandbox/helpers.py"))]);
    let (script, secret) = (step.path("helpers.py"), step.path("secret"));
    let work = |walls, way| step.run(walls, PYTHON, &[&script, way, &secret]);
    for walls in [two_walls(), three_walls()] {
        assert_eq!(work(walls.clone(), "fork"), "[0, 1, 4]\n");
        assert_eq!(work(walls, "spawn"), "[0, 1, 4]\n");
    }
    // These two talk through Unix sockets. Only in a view of its own is it sure
    // that nobody else listens to those.
    for walls in [
        three_walls(),
        Walls {
            signals: false,
            ..three_walls()
        },
    ] {
        assert_eq!(work(walls.clone(), "forkserver"), "[0, 1, 4]\n");
        assert_eq!(work(walls, "manager"), "[0, 1, 4]\n");
    }
}

#[test]
fn a_program_can_use_its_folders() {
    let script = "
        set -e
        echo result > $OUT/result
        cp $OUT/result $HOME/copy
        ln -s copy $HOME/link
        cat $HOME/link | tr a-z A-Z
        printf '#!/bin/sh\\necho started' > $HOME/tool
        chmod +x $HOME/tool
        $HOME/tool
        pwd";
    for walls in [two_walls(), three_walls()] {
        let step = Step::new(&[]);
        let printed = step.run(walls, "/bin/sh", &["-c", script]);
        let folder = step.folder.path().display();
        assert_eq!(printed, format!("RESULT\nstarted\n{folder}\n"));
        let result = std::fs::read_to_string(step.path("out/result"));
        assert_eq!(result.expect("read"), "result\n");
    }
}

/// Linux does not count for us how long such a program works. So one could work for nothing.
#[test]
fn a_program_makes_no_file_that_starts_but_cannot_be_read() {
    for walls in [two_walls(), three_walls()] {
        let step = Step::new(&[("unreadable.py", include_str!("sandbox/unreadable.py"))]);
        let printed = step.run(walls, PYTHON, &[&step.path("unreadable.py")]);
        assert_eq!(printed.trim(), "ready");
    }
}

/// Scripts often use these names. Linux opens the file behind them again, which
/// is one that the program was not given by its path.
#[test]
fn a_program_can_name_its_own_input_and_output() {
    let script = "cat /dev/stdin; echo out > /dev/stdout; echo error > /dev/stderr";
    for walls in [two_walls(), three_walls()] {
        let step = Step::new(&[]);
        let file = |name: &str| File::create(step.path(name)).expect("create");
        std::fs::write(step.path("in"), "in\n").expect("write");
        let mut command = step.command(walls, "/bin/sh", &["-c", script]);
        command
            .stdin(File::open(step.path("in")).expect("open"))
            .stdout(file("printed"))
            .stderr(file("errors"));
        let status = command.status().expect("start");
        let read = |name: &str| std::fs::read_to_string(step.path(name)).expect("read");
        assert_eq!(read("errors"), "error\n");
        assert_eq!(read("printed"), "out\n");
        assert!(status.success());
    }
}

/// Cakrawala on a computer that lacks something: a script that takes it away and
/// then becomes Cakrawala.
fn poorer(folder: &Path, script: &str) -> PathBuf {
    let file = folder.join("poorer");
    std::fs::write(&file, format!("#!/bin/sh\n{script}\n")).expect("write");
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(&file, mode).expect("allow");
    file
}

/// Nobody may have namespaces of their own, as on Ubuntu or in Docker.
fn without_namespaces(folder: &Path) -> PathBuf {
    let limit = "echo 0 > /proc/sys/user/max_user_namespaces";
    let script = format!("{limit}; exec '{PROGRAM}' \"$@\"");
    let become_root = "exec unshare --user --map-root-user /bin/sh -c";
    poorer(
        folder,
        &format!("{become_root} '{}' sh \"$@\"", script.replace('\'', "")),
    )
}

#[test]
fn this_computer_has_all_walls() {
    let walls = Walls::look(Path::new(PROGRAM));
    // These tests are made for a Linux that has them.
    assert_eq!(walls, Ok(three_walls()));
}

#[test]
fn without_landlock_there_is_no_sandbox() {
    let folder = tempfile::tempdir().expect("folder");
    let filter = folder.path().join("no_landlock.py");
    std::fs::write(&filter, include_str!("sandbox/no_landlock.py")).expect("write");
    let become_it = format!("exec {PYTHON} '{}' '{PROGRAM}' \"$@\"", filter.display());
    let program = poorer(folder.path(), &become_it);
    let Err(Missing::NotHere(why)) = Walls::look(&program) else {
        panic!("a sandbox");
    };
    assert!(
        why.starts_with("this Linux cannot limit which files a program opens"),
        "{why}"
    );

    // Promised all the same, it refuses to start the program.
    let sandbox = Sandbox::new(program, two_walls());
    let access = Access::Only(Allowed::default());
    let (program, arguments) = sandbox.start(&access, Path::new("/bin/echo"), &["ran".into()]);
    let done = Command::new(program)
        .args(arguments)
        .output()
        .expect("start");
    assert_eq!(text(&done.stdout), "");
    assert_eq!(done.status.code(), Some(126));
}

/// Trouble that passes says nothing about the computer. Going on without a sandbox
/// because of it would let everything out.
#[test]
fn a_computer_in_trouble_is_not_one_without_a_sandbox() {
    use nix::libc;
    let folder = tempfile::tempdir().expect("folder");
    let filter = folder.path().join("fails.py");
    std::fs::write(&filter, include_str!("sandbox/fails.py")).expect("write");
    let look = |request: libc::c_long, error: i32| {
        let filter = filter.display();
        let become_it = format!("exec {PYTHON} '{filter}' {request} {error} '{PROGRAM}' \"$@\"");
        Walls::look(&poorer(folder.path(), &become_it))
    };
    let landlock = libc::SYS_landlock_create_ruleset;
    let restrict = libc::SYS_landlock_restrict_self;
    for (request, error) in [
        (landlock, libc::EMFILE),
        (landlock, libc::ENOMEM),
        (restrict, libc::E2BIG),
        (libc::SYS_landlock_add_rule, libc::ENOMEM),
        (libc::SYS_seccomp, libc::ENOMEM),
        // The first two walls would be left, but this computer has three.
        (libc::SYS_unshare, libc::ENOMEM),
        (libc::SYS_mount, libc::ENOMEM),
        (libc::SYS_pivot_root, libc::EBUSY),
    ] {
        let found = look(request, error);
        let is_unclear = matches!(found, Err(Missing::Unclear(_)));
        assert!(is_unclear, "{request} {error}: {found:?}");
    }
    for error in [libc::ENOSYS, libc::EOPNOTSUPP, libc::EPERM] {
        for request in [landlock, restrict] {
            let found = look(request, error);
            let is_missing = matches!(found, Err(Missing::NotHere(_)));
            assert!(is_missing, "{request} {error}: {found:?}");
        }
        let walls = look(libc::SYS_unshare, error).expect("two walls");
        assert!(walls.view.is_err());
    }

    // The real thing. The program can start, but not open what it needs.
    let program = poorer(
        folder.path(),
        &format!("ulimit -n 4; exec '{PROGRAM}' \"$@\""),
    );
    let found = Walls::look(&program);
    assert!(matches!(found, Err(Missing::Unclear(_))), "{found:?}");
}

#[test]
fn without_namespaces_a_program_gets_no_view_of_its_own() {
    let folder = tempfile::tempdir().expect("folder");
    let program = without_namespaces(folder.path());
    let walls = Walls::look(&program).expect("two walls");
    assert!(walls.signals);
    let why = walls.view.clone().expect_err("no view");
    assert!(
        why.starts_with("this Linux gives programs no view of their own"),
        "{why}"
    );

    let echo = |walls| {
        let sandbox = Sandbox::new(program.clone(), walls);
        let access = Access::Only(Allowed::default());
        let (program, arguments) = sandbox.start(&access, Path::new("/bin/echo"), &["ran".into()]);
        Command::new(program)
            .args(arguments)
            .output()
            .expect("start")
    };
    assert_eq!(text(&echo(walls).stdout), "ran\n");
    // Promised all the same, it refuses to start the program.
    let refused = echo(three_walls());
    assert_eq!(text(&refused.stdout), "");
    assert_eq!(refused.status.code(), Some(126));
}

/// Starts it the way the engine starts a Python step, with packages from uv.
/// Returns what it printed and whether it ended well.
fn python_step(step: &mut Step, access: Option<Walls>, code: &str) -> (bool, String) {
    let write = |name: &str, content: &str| {
        let path = step.folder.path().join(name);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("create");
        std::fs::write(&path, content).expect("write");
        path
    };
    write("pyproject.toml", include_str!("python/pyproject.toml"));
    write("uv.lock", include_str!("python/uv.lock"));
    write(".env", "PASSWORD=decoy");
    let packages = step.folder.path().join(".cakrawala/packages");
    let installed = Command::new("uv")
        .args(["sync", "--quiet", "--locked", "--no-default-groups"])
        .arg("--no-install-project")
        .current_dir(step.folder.path())
        .env("UV_PROJECT_ENVIRONMENT", &packages)
        .env("UV_CACHE_DIR", common::DOWNLOADS)
        .status();
    assert!(installed.expect("these tests need uv").success());
    let python = packages.join("bin/python");
    let real = std::fs::canonicalize(&python).expect("python");

    let input = step.path("input.parquet");
    let duckdb = duckdb::Connection::open_in_memory().expect("open");
    duckdb
        .execute_batch(&format!(
            "COPY (SELECT 1 AS n UNION ALL SELECT 2) TO '{input}'"
        ))
        .expect("write");
    let job = serde_json::json!({
        "code": "nodes/x.py",
        "uses": [],
        "inputs": { "t": { "kind": "table", "path": input } },
        "settings": {},
        "gives": { "output": { "kind": "table", "path": step.path("out/output.parquet") } },
    });
    let runner = write(
        ".cakrawala/step.py",
        include_str!("../../engine/src/step.py"),
    );
    let job = write(".cakrawala/step.json", &job.to_string());
    step.access.read = vec![
        packages,
        // Where the packages take Python itself from.
        real.ancestors().nth(2).expect("folder").to_owned(),
        write("nodes/x.py", code),
        input.into(),
        runner.clone(),
        job.clone(),
    ];
    step.access.list = vec![step.folder.path().join("nodes")];
    // Newer ones of uv go to Python through a folder that is a link, without its last number.
    let named = std::fs::read_link(&python).unwrap_or_default();
    let links = named.ancestors().filter(|way| way.is_symlink());
    step.access.ways = links.map(Into::into).collect();

    let (python, runner, job) = (python.to_str(), runner.to_str(), job.to_str());
    let arguments = ["-s", "-B", runner.expect("text"), job.expect("text")];
    let python = python.expect("text");
    let mut command = match access {
        Some(walls) => step.command(walls, python, &arguments),
        None => {
            let mut command = Command::new(python);
            command.args(arguments).current_dir(step.folder.path());
            command
        }
    };
    let done = command.output().expect("start");
    let printed = [&done.stdout[..], &done.stderr].concat();
    (done.status.success(), text(&printed).to_owned())
}

#[test]
fn a_python_step_reads_its_input_and_writes_its_result() {
    let code = "import polars as pl\n\
                def run(t):\n    return t.with_columns(double=pl.col('n') * 2)\n";
    for walls in [two_walls(), three_walls()] {
        let mut step = Step::new(&[]);
        let done = python_step(&mut step, Some(walls), code);
        assert_eq!(done, (true, String::new()));
        let duckdb = duckdb::Connection::open_in_memory().expect("open");
        let sum: String = duckdb
            .query_row(
                &format!(
                    "SELECT concat_ws('|', count(*), sum(double)) FROM read_parquet('{}')",
                    step.path("out/output.parquet")
                ),
                [],
                |row| row.get(0),
            )
            .expect("read");
        assert_eq!(sum, "2|6");
    }
}

/// The aim of step 2.8 in the plan.
#[test]
fn a_python_step_reaches_no_undeclared_file_and_no_connection() {
    let undeclared = "def run(t):\n    print(open('.env').read())\n    return t\n";
    let connection = "import socket\n\
                      def run(t):\n    socket.socket()\n    print('open')\n    return t\n";
    for (code, printed) in [(undeclared, "PASSWORD=decoy\n"), (connection, "open\n")] {
        let free = python_step(&mut Step::new(&[]), None, code);
        assert_eq!(free, (true, printed.to_owned()));
        for walls in [two_walls(), three_walls()] {
            let (is_good, message) = python_step(&mut Step::new(&[]), Some(walls), code);
            assert!(!is_good);
            assert!(message.starts_with("  File \"nodes/x.py\""), "{message}");
            assert!(!message.contains(printed), "{message}");
        }
    }
}

#[test]
fn the_end_of_a_program_is_seen_as_it_was() {
    for walls in [two_walls(), three_walls()] {
        let step = Step::new(&[]);
        let end = |script: &str| {
            let mut command = step.command(walls.clone(), "/bin/sh", &["-c", script]);
            command.status().expect("start")
        };
        assert_eq!(end("exit 7").code(), Some(7));
        assert_eq!(end("kill -TERM $$").signal(), Some(15));
        // Its own programs can be stopped too.
        assert_eq!(end("sleep 60 & kill $!; wait $!").code(), Some(143));

        // From outside, and also what it started.
        let script = "trap 'echo stopping; exit 3' TERM; sleep 60 & echo ready; wait";
        let mut command = step.command(walls.clone(), "/bin/sh", &["-c", script]);
        let mut program = command
            .process_group(0)
            .stdout(Stdio::piped())
            .spawn()
            .expect("start");
        let mut lines = BufReader::new(program.stdout.take().expect("output")).lines();
        assert_eq!(lines.next().expect("a line").expect("read"), "ready");
        let group = Pid::from_raw(program.id().cast_signed());
        kill(group, Signal::SIGTERM).expect("stop");
        assert_eq!(lines.next().expect("a line").expect("read"), "stopping");
        assert_eq!(program.wait().expect("wait").code(), Some(3));
        killpg(group, Signal::SIGKILL).expect("stop the rest");
        // The output closes only when nobody has it any more.
        assert!(lines.next().is_none());
    }
}

/// The bar in the terminal comes from this (D21).
#[test]
fn how_far_a_program_has_read_can_be_seen_from_outside() {
    for walls in [two_walls(), three_walls()] {
        let mut step = Step::new(&[]);
        let input = step.folder.path().join("input");
        std::fs::write(&input, vec![b'x'; 5000]).expect("write");
        step.access.read.push(input.clone());
        let script = "import sys, time\n\
                      file = open(sys.argv[1], 'rb', buffering=0)\n\
                      file.read(3000)\nprint('ready', flush=True)\ntime.sleep(60)";
        let input = input.to_str().expect("text");
        let mut program = step
            .command(walls, PYTHON, &["-c", script, input])
            .stdout(Stdio::piped())
            .spawn()
            .expect("start");
        let mut line = String::new();
        BufReader::new(program.stdout.take().expect("output"))
            .read_line(&mut line)
            .expect("read");
        assert_eq!(line, "ready\n");
        let folder = PathBuf::from(format!("/proc/{}", program.id()));
        let open = std::fs::read_dir(folder.join("fd")).expect("files");
        let number = open
            .map(|file| file.expect("file"))
            .find(|file| std::fs::read_link(file.path()).is_ok_and(|path| path == Path::new(input)))
            .expect("the input");
        let about = std::fs::read_to_string(folder.join("fdinfo").join(number.file_name()));
        assert!(about.expect("read").starts_with("pos:\t3000\n"));
        program.kill().expect("stop");
        program.wait().expect("wait");
    }
}
