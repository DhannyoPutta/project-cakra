"""Becomes the program in its arguments, on a Linux that seems to know nothing of
Landlock: a filter answers its first request with "does not exist"."""

import ctypes
import os
import struct
import sys

CREATE_RULESET = 444
steps = [
    (0x20, 0, 0, 0),
    (0x15, 0, 1, CREATE_RULESET),
    (0x06, 0, 0, 0x00050000 | 38),
    (0x06, 0, 0, 0x7FFF0000),
]
code = ctypes.create_string_buffer(b"".join(struct.pack("HBBI", *step) for step in steps))
program = struct.pack("HxxxxxxP", len(steps), ctypes.addressof(code))
libc = ctypes.CDLL(None, use_errno=True)
assert libc.prctl(38, 1, 0, 0, 0) == 0
assert libc.prctl(22, 2, program, 0, 0) == 0
os.execv(sys.argv[1], sys.argv[1:])
