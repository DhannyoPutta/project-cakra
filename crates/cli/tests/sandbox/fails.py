"""Becomes the program in its last arguments, on a Linux where one request fails:
`fails.py REQUEST ERROR PROGRAM...`. Asking Landlock only for its version works."""

import ctypes
import os
import struct
import sys

CREATE_RULESET = 444
request, error = int(sys.argv[1]), int(sys.argv[2])
is_version = request == CREATE_RULESET
steps = [
    (0x20, 0, 0, 0),
    (0x15, 0, 3, request),
    # The third argument has the flags.
    (0x20, 0, 0, 32),
    (0x15, 1, 0, 1 if is_version else 0xFFFFFFFF),
    (0x06, 0, 0, 0x00050000 | error),
    (0x06, 0, 0, 0x7FFF0000),
]
code = ctypes.create_string_buffer(b"".join(struct.pack("HBBI", *step) for step in steps))
program = struct.pack("HxxxxxxP", len(steps), ctypes.addressof(code))
libc = ctypes.CDLL(None, use_errno=True)
assert libc.prctl(38, 1, 0, 0, 0) == 0
assert libc.prctl(22, 2, program, 0, 0) == 0
os.execv(sys.argv[3], sys.argv[3:])
