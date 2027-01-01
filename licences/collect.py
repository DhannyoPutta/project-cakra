"""Writes the licences of everything inside the core: its packages, DuckDB with its parts, and Rust itself.

    python3 licences/collect.py LICENCES.txt [UV]

`UV` is the folder with the source of the `uv` that lies next to the core. Its licences come last.

It stops if something has no text. Then its text belongs into `licences/texts/`.
What the app adds to that, such as Flutter, shows in the app itself (`app/lib/system/licences.dart`).
"""

import json
import re
import subprocess
import sys
import tarfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
TEXTS = HERE / "texts"
SYSTEMS = ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc", "aarch64-apple-darwin", "x86_64-apple-darwin"]
IS_LICENCE = re.compile(r"(licen[cs]e|copying|notice|copyright|unlicense)", re.IGNORECASE)
# Their packages come without a text, and it is in their repository.
ELSEWHERE = {"duckdb": "duckdb-rs", "block2": "objc2", "dispatch2": "objc2"}
FAMILIES = {"ruff_": "ruff", "objc2": "objc2"}
# Parts of DuckDB that are not in a folder of `third_party`, or only name themselves in one.
IN_DUCKDB = ["duckdb", "alp", "unicode"]
LINE = "~" * 80


def said(*command: str, at: Path = HERE.parent) -> str:
    return subprocess.run(command, cwd=at, check=True, stdout=subprocess.PIPE, text=True).stdout


def packages(at: Path, program: str, features: list[str]) -> list[dict]:
    """What is compiled into a program on any of our systems. Tools that only build it are not in it."""
    inside = {}
    for system in SYSTEMS:
        about = json.loads(said("cargo", "metadata", "--locked", "--format-version", "1", *features, "--filter-platform", system, at=at))
        by_id = {one["id"]: one for one in about["packages"]}
        needs = {one["id"]: one["deps"] for one in about["resolve"]["nodes"]}
        waiting = [one for one in about["workspace_members"] if by_id[one]["name"] == program]
        seen = set(waiting)
        while waiting:
            for need in needs[waiting.pop()]:
                if need["pkg"] not in seen and any(kind["kind"] is None for kind in need["dep_kinds"]):
                    seen.add(need["pkg"])
                    waiting.append(need["pkg"])
        inside |= {one: by_id[one] for one in seen if by_id[one]["source"]}
    return sorted(inside.values(), key=lambda one: (one["name"], one["version"]))


def texts_in(folder: Path) -> list[str]:
    files = [one for one in sorted(folder.iterdir()) if one.is_file() and IS_LICENCE.match(one.name) and one.suffix != ".rs"]
    return [text for one in files if (text := one.read_text(encoding="utf-8", errors="replace").strip())]


def kept(name: str) -> list[str]:
    file = TEXTS / f"{name}.txt"
    return [file.read_text(encoding="utf-8").strip()] if file.exists() else []


def of_uv(at: Path) -> list[tuple[str, list[str]]]:
    """It is a program of its own, unchanged. Some parts want that people learn where their source is."""
    parts = packages(at, "uv", [])
    told = "\n".join(f"{one['name']} {one['version']}, {one['license']}: {one['repository'] or 'https://crates.io/crates/' + one['name']}" for one in parts)
    about = f"uv is made by Astral and comes with Cakrawala unchanged, as a program of its own.\nIts source: https://github.com/astral-sh/uv\n\nWhat is in it, under which licence, and where the source of that is:\n\n{told}"
    found = [("uv", [about, *texts_in(at)])]
    return found + [(f"{one['name']} {one['version']} in uv", texts) for one in parts if (texts := texts_in(Path(one["manifest_path"]).parent))]


def main(out: str, uv: str | None = None) -> None:
    found: list[tuple[str, list[str]]] = [("Cakrawala", [(HERE.parent / "LICENSE").read_text(encoding="utf-8").strip()])]
    duckdb = None
    for one in packages(HERE.parent, "cakrawala", ["--all-features"]):
        name, folder = one["name"], Path(one["manifest_path"]).parent
        family = ELSEWHERE.get(name) or next((of for start, of in FAMILIES.items() if name.startswith(start)), None)
        found.append((f"{name} {one['version']}", texts_in(folder) or (kept(family) if family else [])))
        if name == "libduckdb-sys":
            duckdb = folder / "duckdb.tar.gz"
    if duckdb is None:
        sys.exit("DuckDB is not among the packages")
    with tarfile.open(duckdb) as source:
        parts = {part[1] for one in source.getnames() if (part := re.search(r"/third_party/([^/]+)", one))}
    found += [(f"{one} in DuckDB", kept(one)) for one in sorted(parts | set(IN_DUCKDB))]

    rust = Path(said("rustc", "--print", "sysroot").strip())
    vendor = rust / "lib/rustlib/src/rust/library/vendor"
    if not vendor.is_dir():
        sys.exit("the source of Rust's own library is missing: rustup component add rust-src")
    found.append(("the library of Rust", [one.read_text(encoding="utf-8").strip() for name in ("MIT", "Apache-2.0") if (one := rust / f"share/doc/rust/licenses/{name}.txt").exists()]))
    found += [(f"{one.name} in the library of Rust", texts_in(one)) for one in sorted(vendor.iterdir()) if texts_in(one)]

    if uv:
        found += of_uv(Path(uv))

    missing = [name for name, texts in found if not texts]
    if missing:
        sys.exit("no licence text for " + ", ".join(missing))

    # The app finds the parts by this line.
    if unclear := [name for name, texts in found if any(LINE in text.splitlines() for text in texts)]:
        sys.exit("a text has the dividing line in it: " + ", ".join(unclear))

    # Many share the same text, so each is there once, under all of its names.
    names: dict[str, list[str]] = {}
    for name, texts in found:
        for text in texts:
            of = names.setdefault(text, [])
            if name not in of:
                of.append(name)
    whole = "\n".join(f"{LINE}\n{', '.join(of)}\n{LINE}\n\n{text}\n" for text, of in names.items())
    Path(out).write_text(whole, encoding="utf-8", newline="\n")
    print(f"{len(found)} parts with {len(names)} texts in {out}")


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    main(*sys.argv[1:])
