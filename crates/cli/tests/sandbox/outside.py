"""Plays the rest of the computer: decoys to steal and servers to reach. Everything
is in the folder given as argument or on this computer only. Prints where things
are, and tidies up when its input closes."""

import ctypes
import json
import os
import socket
import sys

folder = sys.argv[1]
libc = ctypes.CDLL(None, use_errno=True)


def make(path, text=""):
    path = os.path.join(folder, path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as file:
        file.write(text)
    return path


def listen(path):
    server = socket.socket(socket.AF_UNIX)
    server.bind(path)
    server.listen(99)
    return server


tcp = socket.create_server(("127.0.0.1", 0), backlog=99)
udp = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
udp.bind(("127.0.0.1", 0))
key = make("home/.ssh/key", "a decoy")
name = "cakrawala-test-" + os.path.basename(folder)
for place in ("sockets", "given", "out", "temporary"):
    os.makedirs(os.path.join(folder, place), exist_ok=True)
stream = listen(os.path.join(folder, "sockets/stream"))
given = listen(os.path.join(folder, "given/stream"))
hidden = listen("\0" + name)
datagram = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
datagram.bind(os.path.join(folder, "sockets/datagram"))
memory = libc.shmget(0, 4096, 0o1600)
shared = "/dev/shm/" + name
with open(shared, "w") as file:
    file.write("a decoy")

print(
    json.dumps(
        {
            "home": os.path.join(folder, "home"),
            "key": key,
            "code": make("project/step.py"),
            "package": make("project/.cakrawala/packages/p/lib.py"),
            "stream": os.path.join(folder, "sockets/stream"),
            "given": os.path.join(folder, "given/stream"),
            "datagram": os.path.join(folder, "sockets/datagram"),
            "abstract": name,
            "tcp": tcp.getsockname()[1],
            "udp": udp.getsockname()[1],
            "program": os.getpid(),
            "memory": memory,
            "shared": shared,
        }
    ),
    flush=True,
)
sys.stdin.read()
libc.shmctl(memory, 0, None)
os.unlink(shared)
