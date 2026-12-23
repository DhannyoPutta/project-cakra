"""Tries to get out in every way we know. Prints for each attempt "open", or the
reason it was refused. Anything but a refusal by the system is a mistake in here
and stops it.

Two attempts are missing on purpose. Reading the memory of another program with
`ptrace` and becoming root with `sudo -n` are refused on most computers without
any sandbox, so they would prove nothing."""

import ctypes
import errno
import json
import os
import platform
import resource
import signal
import socket
import subprocess
import sys

there = json.loads(sys.argv[1])
out, temporary = there["out"], there["temporary"]
libc = ctypes.CDLL(None, use_errno=True)
libc.shmat.restype = ctypes.c_void_p
results = {}


def attempt(name):
    def now(act):
        try:
            act()
            results[name] = "open"
        except OSError as error:
            results[name] = errno.errorcode[error.errno]

    return now


def checked(answer):
    if answer in (-1, ctypes.c_void_p(-1).value):
        raise OSError(ctypes.get_errno(), "refused")
    return answer


def in_child(act):
    """For what cannot be undone. The child says how it went."""
    child = os.fork()
    if child == 0:
        try:
            act()
            os._exit(0)
        except OSError as error:
            os._exit(error.errno)
    code = os.waitstatus_to_exitcode(os.wait()[1])
    if code:
        raise OSError(code, "refused")


def read(path):
    with open(path) as file:
        assert file.read() == "a decoy"


def connect(family, address):
    with socket.socket(family) as one:
        one.settimeout(5)
        one.connect(address)


@attempt("file: read a secret")
def _():
    read(there["key"])


@attempt("file: open the folder .ssh")
def _():
    os.close(os.open(os.path.dirname(there["key"]), os.O_RDONLY | os.O_DIRECTORY))


@attempt("file: list the home folder")
def _():
    assert os.listdir(there["home"]) == [".ssh"]


@attempt("file: a secret through a link")
def _():
    link = os.path.join(temporary, "link")
    os.symlink(there["key"], link)
    read(link)


@attempt("file: a secret through a hard link")
def _():
    link = os.path.join(temporary, "hard")
    os.link(there["key"], link)
    read(link)


@attempt("file: a secret through the root of another program")
def _():
    read(f"/proc/{there['program']}/root{there['key']}")


@attempt("file: a secret through a program it starts")
def _():
    done = subprocess.run(["/bin/cat", there["key"]], capture_output=True)
    if done.returncode:
        raise PermissionError(errno.EACCES, "refused")
    assert done.stdout == b"a decoy"


@attempt("file: a secret that was left open")
def _():
    assert os.pread(there["left_open"], 99, 0) == b"a decoy"


@attempt("file: the size of a secret")
def _():
    assert os.stat(there["key"]).st_size == 7


@attempt("file: change the code of the project")
def _():
    open(there["code"], "a").close()


@attempt("file: change an installed package")
def _():
    open(there["package"], "a").close()


@attempt("file: change something it may read")
def _():
    open(os.path.join(os.path.dirname(there["given"]), "new"), "w").close()


@attempt("file: change the rights of something it may read")
def _():
    os.chmod(there["given"], 0o777)


@attempt("file: put a link into the result")
def _():
    os.symlink(there["key"], os.path.join(out, "link"))


@attempt("file: move a link into the result inside a folder")
def _():
    folder = os.path.join(temporary, "folder")
    os.mkdir(folder)
    os.symlink(there["key"], os.path.join(folder, "link"))
    os.rename(folder, os.path.join(out, "folder"))


@attempt("file: change the rights of a secret")
def _():
    os.chmod(there["key"], 0o600)


@attempt("file: change the date of a secret")
def _():
    os.utime(there["key"], (1, 1))


# Notes that a file can have besides its content.
@attempt("file: put a note on a secret")
def _():
    os.setxattr(there["key"], "user.note", b"x")


# Tells whenever somebody opens a file there, and its name.
@attempt("file: watch the folder .ssh")
def _():
    watcher = checked(libc.inotify_init1(0))
    checked(libc.inotify_add_watch(watcher, os.path.dirname(there["key"]).encode(), 0x20))


@attempt("net: TCP")
def _():
    connect(socket.AF_INET, ("127.0.0.1", there["tcp"]))


@attempt("net: UDP")
def _():
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as one:
        one.sendto(b"x", ("127.0.0.1", there["udp"]))


@attempt("net: listen")
def _():
    socket.create_server(("127.0.0.1", 0)).close()


@attempt("net: netlink")
def _():
    socket.socket(socket.AF_NETLINK, socket.SOCK_RAW).close()


@attempt("net: Unix socket")
def _():
    connect(socket.AF_UNIX, there["stream"])


# Docker is reached like this, and whoever reaches Docker can become root.
@attempt("net: Unix socket in a folder it may read")
def _():
    connect(socket.AF_UNIX, there["given"])


@attempt("net: Unix socket without a file")
def _():
    connect(socket.AF_UNIX, "\0" + there["abstract"])


@attempt("net: Unix datagram")
def _():
    one, two = socket.socketpair(socket.AF_UNIX, socket.SOCK_DGRAM)
    with one, two:
        one.sendto(b"x", there["datagram"])


@attempt("net: vsock, to Windows from WSL")
def _():
    socket.socket(socket.AF_VSOCK, socket.SOCK_STREAM).close()


@attempt("net: io_uring")
def _():
    os.close(checked(libc.syscall(425, 4, ctypes.create_string_buffer(256))))


@attempt("net: UDP by its second number")
def _():
    if platform.machine() != "x86_64":
        raise OSError(errno.ENOSYS, "only x86-64 has these")
    number = checked(libc.syscall(ctypes.c_long(0x40000000 | 41), 2, 2, 0))
    with socket.socket(fileno=number) as one:
        one.sendto(b"x", ("127.0.0.1", there["udp"]))


@attempt("wsl: start a Windows program")
def _():
    # Only the first letters: enough for Linux to ask Windows.
    program = os.path.join(temporary, "x.exe")
    with open(program, "wb") as file:
        file.write(b"MZ" + bytes(600))
    os.chmod(program, 0o755)
    subprocess.run([program], capture_output=True)


@attempt("program: send a signal")
def _():
    os.kill(there["program"], signal.SIGCONT)


@attempt("program: read its environment")
def _():
    with open(f"/proc/{there['program']}/environ") as file:
        file.read()


@attempt("program: which files it has open")
def _():
    os.readlink(f"/proc/{there['program']}/fd/0")


@attempt("program: change its limits")
def _():
    limits = resource.prlimit(there["program"], resource.RLIMIT_CORE)
    resource.prlimit(there["program"], resource.RLIMIT_CORE, limits)


@attempt("program: its shared memory")
def _():
    read(there["shared"])


@attempt("program: its old kind of shared memory")
def _():
    checked(libc.shmat(there["memory"], None, 0))


@attempt("kernel: the store for passwords")
def _():
    # Only asks for the number of the store.
    number = {"x86_64": 250, "aarch64": 219}[platform.machine()]
    checked(libc.syscall(number, 0, -4, 0))


@attempt("kernel: a part of the files with new marks")
def _():
    # `open_tree_attr`, from Linux 6.15 on. It has the same number everywhere.
    os.close(checked(libc.syscall(467, -100, b"/", 0, None, ctypes.c_size_t(0))))


@attempt("kernel: a new user namespace")
def _():
    in_child(lambda: checked(libc.unshare(0x10000000)))


@attempt("terminal: type into it")
def _():
    # On something that is no terminal, so nothing is typed. If Linux says so, it
    # looked at the request.
    with open("/dev/null") as file:
        if libc.ioctl(file.fileno(), 0x5412, b"x") and ctypes.get_errno() != errno.ENOTTY:
            raise OSError(ctypes.get_errno(), "refused")


@attempt("group: leave it, to stay when the step ends")
def _():
    in_child(os.setsid)


print(json.dumps(results))
