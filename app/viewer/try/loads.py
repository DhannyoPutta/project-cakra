# python3 -I loads.py VIEWER.EXE : where Windows may look for the libraries that it is linked with, out of its header.
import struct, sys
data = open(sys.argv[1], "rb").read()
pe = struct.unpack_from("<I", data, 0x3C)[0]
count, size = struct.unpack_from("<H", data, pe + 6)[0], struct.unpack_from("<H", data, pe + 20)[0]
assert struct.unpack_from("<H", data, pe + 24)[0] == 0x20B, "only for 64 bits"
sections = [struct.unpack_from("<8sIIII", data, pe + 24 + size + 40 * i) for i in range(count)]
at = lambda place: next(place - start + raw for _, length, start, rawsize, raw in sections if start <= place < start + max(length, rawsize))
where = lambda number: struct.unpack_from("<I", data, pe + 24 + 112 + 8 * number)[0]
flags = struct.unpack_from("<H", data, at(where(10)) + 78)[0]
names, one = [], at(where(1))
while (name := struct.unpack_from("<I", data, one + 12)[0]):
    names.append(data[at(name):].split(b"\0", 1)[0].decode())
    one += 20
print(f"DependentLoadFlags 0x{flags:x}", "(only System32)" if flags == 0x800 else "(NOT LIMITED)")
print("linked with", ", ".join(names))
