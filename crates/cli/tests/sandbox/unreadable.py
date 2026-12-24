"""Tries every way to get a file that can be started but not read. Says which one worked."""

import ctypes
import os
import platform
import struct
import sys

folder = os.environ["HOME"]
linux = ctypes.CDLL(None, use_errno=True)
HERE = -100


def path(name):
    return os.path.join(folder, name).encode()


def old(name, *rest):
    """These have a number of their own only on x86-64."""
    numbers = {"open": 2, "chmod": 90, "creat": 85, "mknod": 133}
    if platform.machine() == "x86_64":
        linux.syscall(numbers[name], *rest)


def by_mask(name):
    before = os.umask(0o466)
    os.close(os.open(path(name), os.O_CREAT | os.O_WRONLY, 0o777))
    os.umask(before)


def without_name(name):
    os.symlink("/proc/self/fd/%d" % os.open(folder, os.O_TMPFILE | os.O_RDWR, 0o111), path(name))


def in_memory(name):
    file = os.memfd_create(name)
    os.symlink("/proc/self/fd/%d" % file, path(name))
    os.fchmod(file, 0o111)


def made(name):
    open(path(name), "w").close()
    return path(name)


how = struct.pack("QQQ", os.O_CREAT | os.O_WRONLY, 0o111, 0)
marks = struct.pack("<IHHIHHIHHIHHIHHI", 2, 1, 1, 2**32 - 1, 2, 4, 65534, 4, 0, 2**32 - 1, 16, 5, 2**32 - 1, 32, 0, 2**32 - 1)
ways = {
    "chmod": lambda name: os.chmod(made(name), 0o111),
    "old_chmod": lambda name: old("chmod", made(name), 0o111),
    "write_too": lambda name: os.chmod(made(name), 0o4333),
    "fchmod": lambda name: os.fchmod(os.open(made(name), os.O_RDONLY), 0o100),
    "fchmodat": lambda name: linux.syscall(53 if platform.machine() == "aarch64" else 268, HERE, made(name), 0o111),
    "fchmodat2": lambda name: linux.syscall(452, HERE, made(name), 0o111, 0),
    "open": lambda name: os.open(path(name), os.O_CREAT | os.O_WRONLY, 0o111),
    "old_open": lambda name: old("open", path(name), os.O_CREAT | os.O_WRONLY, 0o111),
    "openat2": lambda name: linux.syscall(437, HERE, path(name), how, len(how)),
    "creat": lambda name: old("creat", path(name), 0o111),
    "mknod": lambda name: os.mknod(path(name), 0o100111),
    "old_mknod": lambda name: old("mknod", path(name), 0o100111, 0),
    "umask": by_mask,
    "tmpfile": without_name,
    "memfd": in_memory,
    "list": lambda name: os.setxattr(made(name), "system.posix_acl_access", marks),
}
for name, way in ways.items():
    try:
        way(name)
    except OSError:
        pass
    try:
        mode = os.stat(path(name)).st_mode
    except OSError:
        continue
    if mode & 0o500 == 0o100:
        print(name)

# All of this has to go on working.
os.umask(0o077)
for mode in [0o700, 0o755, 0o500, 0o600, 0o400, 0o000]:
    os.chmod(made("ordinary"), mode)
    if os.stat(path("ordinary")).st_mode & 0o777 != mode:
        print("not", oct(mode))
    os.unlink(path("ordinary"))
print("ready", len(ways) if "all" in sys.argv else "")
