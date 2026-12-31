"""Runs one Python step. Cakrawala starts this file inside the packages of the
step, with the path of a job file as its only argument.

The user's file never imports this one, so it works without Cakrawala too."""

import importlib
import importlib.machinery
import importlib.util
import inspect
import json
import os
import shutil
import sys
import threading
import time
import traceback
from datetime import date
from decimal import Decimal
from importlib.machinery import ModuleSpec
from pathlib import Path


# What can become a `value`, written the way Python prints it.
VALUES = (str, int, float, Decimal, date)


class Mistake(Exception):
    """Something to correct in the step. Shown without a traceback."""


def main(job):
    # Otherwise Python keeps what is printed until there is a lot of it, and nobody
    # could see how far the step is.
    sys.stdout.reconfigure(line_buffering=True)
    project = Path.cwd()
    code = project / job["code"]
    # The folder of this file comes first by default, and is of no use to the step.
    # The folder of the step comes last, so that a file there cannot replace a package.
    del sys.path[0]
    sys.path.append(str(code.parent))
    ignore_compiled(project)

    found = importlib.util.find_spec(code.stem)
    if found is None or not found.has_location or not Path(found.origin).samefile(code):
        raise Mistake(f"`{code.name}` has the same name as a Python package: rename the file")
    run = getattr(importlib.import_module(code.stem), "run", None)
    if not callable(run):
        raise Mistake("it needs a function called `run`")
    check_files(project, job)

    parameters = parameters_of(run)
    load_packages(parameters, job["inputs"])
    loaded = processor_time()
    arguments, paths = fill(parameters, job)
    note = Note(job, loaded)
    note.write()
    note.count_loading()
    if job.get("tries"):
        [given] = job["gives"].values()
        Shown(Path(given["path"])).all(run(**arguments))
        return
    returned = run(**arguments)
    save(returned, {name: to for name, to in job["gives"].items() if name not in paths})
    note.end()
    # Again, because a function can import files too.
    check_files(project, job)


class Note:
    """Starting and ending Python, importing packages and reading tables is not the work of
    the step, so this notes the time between them."""

    def __init__(self, job, loaded):
        # A step works the same if nobody measures it.
        self.path = Path(job["began"]) if "began" in job else None
        self.before = processor_time()
        self.loaded = loaded
        # The time of day can jump, and this cannot. `clock.rs` reads the same one.
        self.at = time.perf_counter()

    def write(self, after=""):
        if not self.path:
            return
        # Somebody may read it at any moment, so the new one takes its place at once.
        new = self.path.with_suffix(".new")
        try:
            new.write_text(f"{self.before} {self.at} {self.loaded} {after}", encoding="utf-8")
            os.replace(new, self.path)
        except OSError:
            pass

    def end(self):
        self.write(f"{processor_time()} {time.perf_counter()}")
        # What is loaded from now on belongs to the ending, and would write over this.
        self.path = None

    def count_loading(self):
        """What the function loads itself counts as loading too. Python asks here only for
        what is not loaded yet, so importing the same again costs nothing."""
        sys.meta_path.insert(0, Loading(self))


class Loading:
    """Finds modules like the others do, and sees when one is loaded. Nothing of this runs
    between a package and who imports it: packages look at that, and warnings name it."""

    def __init__(self, note):
        self.note = note
        self.first = None
        self.asking = set()

    def find_spec(self, name, path=None, target=None):
        # Another finder may ask all others too, and then has to get past this one.
        asked = threading.get_ident(), name
        if asked in self.asking:
            return None
        self.asking.add(asked)
        try:
            spec = self.ask(name, path, target)
        finally:
            self.asking.discard(asked)
        if type(spec) is ModuleSpec:
            spec.__class__ = watched(self)
        return spec

    def ask(self, name, path, target):
        # Those before this one were asked already.
        places = [place for place, one in enumerate(sys.meta_path) if one is self]
        others = sys.meta_path[places[0] + 1 :] if places else []
        specs = (one.find_spec(name, path, target) for one in others if hasattr(one, "find_spec"))
        return next((spec for spec in specs if spec is not None), None)

    def begin(self, spec):
        # What a package imports itself is part of loading it.
        if self.first is None:
            self.first = spec
            self.is_alone = threading.active_count() == 1
            self.worked, self.waited = self.time(), time.perf_counter()

    def end(self, spec):
        if self.first is not spec:
            return
        worked = max(self.time() - self.worked, 0)
        self.first = None
        self.note.before += worked
        self.note.loaded += worked
        self.note.at += time.perf_counter() - self.waited
        if worked > 0.01:
            self.note.write()

    def time(self):
        """With all threads, because packages such as SciPy start some of their own. Unless
        the step has threads already, which can be busy with its work."""
        return processor_time() if self.is_alone else time.thread_time()


def watched(loading):
    """The class of a spec that says when Python begins and ends loading its module. That
    is where Python notes `_initializing`. If it ever stops doing so, nothing is counted."""

    class Watched(ModuleSpec):
        def __setattr__(self, name, value):
            super().__setattr__(name, value)
            if name == "_initializing":
                if value:
                    loading.begin(self)
                else:
                    self.__class__ = ModuleSpec
                    loading.end(self)

    Watched.__name__ = Watched.__qualname__ = "ModuleSpec"
    Watched.__module__ = ModuleSpec.__module__
    return Watched


def processor_time():
    # Some packages start other programs, as matplotlib does to list the fonts. On
    # Windows, the time of those is not known here.
    others = os.times()
    return time.process_time() + others.children_user + others.children_system


def ignore_compiled(project):
    """Makes Python read the source of the project's own files. In `__pycache__` it
    would accept an older version that has the same size and time."""
    look = importlib.machinery.SourceFileLoader.path_stats

    def path_stats(self, path):
        if is_own(Path(path), project):
            # Python then takes the source, without a further check.
            raise OSError("not looked up")
        return look(self, path)

    importlib.machinery.SourceFileLoader.path_stats = path_stats


def is_own(file, project):
    """Whether this is a file of the project, and not of an installed package."""
    return file.is_relative_to(project) and not file.is_relative_to(project / ".cakrawala")


def parameters_of(run):
    try:
        return inspect.signature(run, eval_str=True).parameters
    except Exception as error:
        raise Mistake(f"could not read the parameters of `run`: {error}") from error


# Pandas reads Parquet with PyArrow.
NEEDED = {
    "polars": ["polars"],
    "pandas": ["pandas", "pyarrow.parquet"],
    "pyarrow": ["pyarrow.parquet"],
}


def load_packages(parameters, inputs):
    """Imports what `read_table` needs, so that the time for that is not taken for reading.
    What is wrong with a table or a package, `read_table` says."""
    for name, parameter in parameters.items():
        if inputs.get(name, {}).get("kind") != "table" or parameter.annotation is Path:
            continue
        try:
            package, _ = package_of(parameter.annotation)
            for module in NEEDED.get(package, ()):
                importlib.import_module(module)
        except Exception:
            pass


def package_of(kind):
    """The package and the name of the type that a table is wanted as."""
    if kind is inspect.Parameter.empty:
        return "polars", "DataFrame"
    return kind.__module__.split(".")[0], getattr(kind, "__name__", "")


def fill(parameters, job):
    """The arguments for `run`, and the names of the results that it writes itself."""
    inputs, settings, gives = job["inputs"], job["settings"], job["gives"]
    arguments, paths = {}, set()
    for name, parameter in parameters.items():
        kind = parameter.annotation
        if parameter.kind in (parameter.VAR_POSITIONAL, parameter.VAR_KEYWORD):
            continue
        if parameter.kind == parameter.POSITIONAL_ONLY:
            raise Mistake("`run` cannot have a `/` in its parameters")
        if name in inputs:
            arguments[name] = read(name, inputs[name], kind)
        elif name in settings:
            arguments[name] = setting(settings[name])
        elif name in gives:
            arguments[name] = Path(gives[name]["path"])
            paths.add(name)
        elif parameter.default is parameter.empty:
            raise Mistake(
                f"`run` takes `{name}`, which is not an input, a setting or a result of this step"
            )
    for name in [*inputs, *settings]:
        if name not in arguments:
            raise Mistake(f"`run` does not take `{name}`, which this step gives it")
    return arguments, paths


def setting(given):
    text = given["text"]
    match given["kind"]:
        case "integer":
            return int(text)
        case "float":
            return float(text)
        case "boolean":
            return text == "true"
    return text


def read(name, given, kind):
    if given["kind"] == "table":
        return read_table(name, given["path"], kind)
    if given["kind"] == "value":
        return read_value(name, given["path"], kind)
    return given["path"] if kind is str else Path(given["path"])


def read_value(name, text, kind):
    if kind is bool:
        if text.lower() in ("true", "false"):
            return text.lower() == "true"
    elif kind in (int, float):
        try:
            return kind(text)
        except ValueError:
            pass
    else:
        return text
    raise Mistake(f"`{name}` is `{text}`, which is not {kind.__name__}")


def read_table(name, path, kind):
    if kind is Path:
        return Path(path)
    package, what = package_of(kind)
    try:
        match package, what:
            case "polars", "DataFrame":
                import polars

                return polars.read_parquet(path, glob=False)
            case "polars", "LazyFrame":
                import polars

                return polars.scan_parquet(path, glob=False)
            case "pandas", "DataFrame":
                import pandas

                return pandas.read_parquet(path)
            case "pyarrow", "Table":
                import pyarrow.parquet

                return pyarrow.parquet.read_table(path)
    except ImportError as error:
        missing = "pyarrow" if package == "pandas" else package
        raise Mistake(
            f"`{name}` is a table, which needs the package `{missing}`: run `uv add {missing}`"
        ) from error
    raise Mistake(
        f"`{name}` is a table: its type can be `pl.DataFrame`, `pl.LazyFrame`, `pd.DataFrame`, `pa.Table` or `Path`"
    )


def save(returned, gives):
    if not gives:
        if returned is not None:
            raise Mistake("`run` returned something, but writes all its results itself")
        return
    if [given["kind"] for given in gives.values()] == ["choice"]:
        [(name, given)] = gives.items()
        write(name, returned, given)
        return
    names = " and ".join(f"`{name}`" for name in gives)
    if isinstance(returned, dict) and set(returned) == set(gives):
        results = returned
    elif len(gives) == 1 and (not isinstance(returned, dict) or is_json(*gives.values())):
        results = {name: returned for name in gives}
    else:
        got = f"a dict with {list(returned)}" if isinstance(returned, dict) else type(returned).__name__
        raise Mistake(f"`run` must return a dict with {names}, but returned {got}")
    for name, value in results.items():
        if value is None:
            raise Mistake(
                f"there is no result `{name}`: return it, or take a parameter `{name}` and write to that path"
            )
        write(name, value, gives[name])


def write(name, value, given):
    kind, path = given["kind"], given["path"]
    if kind == "choice":
        answer = plain(value)
        if not isinstance(answer, bool):
            what = "nothing" if value is None else type(value).__name__
            raise Mistake(f"`run` must return `True` or `False`, but returned {what}")
        Path(path).write_text("yes" if answer else "no", encoding="utf-8")
    elif kind == "table":
        write_table(name, value, path)
    elif kind == "value" and isinstance(one := plain(value), VALUES):
        text = str(one).lower() if isinstance(one, bool) else str(one)
        Path(path).write_text(text, encoding="utf-8")
    elif kind == "file" and isinstance(value, bytes):
        Path(path).write_bytes(value)
    elif kind == "file" and isinstance(value, str):
        Path(path).write_text(value, encoding="utf-8", newline="")
    elif kind == "file" and isinstance(value, Path):
        shutil.copyfile(value, path)
    elif is_json(given) and isinstance(value, (dict, list)):
        try:
            text = json.dumps(value, allow_nan=False, ensure_ascii=False, default=as_json)
        except (TypeError, ValueError) as error:
            raise Mistake(f"`{name}` cannot become JSON: {error}") from error
        Path(path).write_text(text, encoding="utf-8")
    else:
        raise Mistake(
            f"`{name}` cannot be made from {type(value).__name__}: take a parameter `{name}` and write to that path"
        )


def is_json(given):
    return given["kind"] == "file" and given["path"].endswith(".json")


def as_json(value):
    """What JSON has for something that is not of Python itself."""
    if type(value).__module__ == "numpy" and value.dtype.kind in "mM":
        # With nanoseconds, NumPy gives a count of those instead of a date.
        value = value if value.dtype == "datetime64[D]" else value.astype(f"{value.dtype.kind}8[us]")
    for as_list in ("tolist", "to_list"):
        if hasattr(value, as_list):
            return getattr(value, as_list)()
    one = plain(value)
    if isinstance(one, date):
        return one.isoformat()
    if isinstance(one, Decimal):
        return float(one)
    raise TypeError(f"it has something of the type {type(value).__name__}")


# So many characters of a text and so many pictures are shown of what somebody tries.
LONGEST = 100_000
LONGEST_MISTAKE = 5_000
MOST = 20


class Shown:
    """Shows what a few lines gave that are not a step yet, whatever it is."""

    def __init__(self, folder):
        self.folder = folder

    def all(self, value):
        ends = self.value(value)
        figures = self.figures(value)
        for number, figure in enumerate(figures[:MOST], start=1):
            figure.savefig(self.folder / f"picture-{number}.png", format="png", dpi=144)
        if figures and ends in ("nothing", "other"):
            ends = "drawn"
        self.note({"ends": ends})

    def note(self, note):
        (self.folder / "note.json").write_text(json.dumps(note), encoding="utf-8")

    def value(self, value):
        if value is None:
            return "nothing"
        if (drawn := self.drawn(value)) is not None:
            return drawn
        if (table := as_table(value)) is not None:
            if type(table).__name__ == "LazyFrame":
                # The query runs only now, and its mistakes are those of the user.
                table = table.collect()
            file = self.folder / "table.parquet"
            try:
                write_table("it", table, str(file))
                return "table"
            except Exception:
                # Such as one with lists of many kinds. It can still be printed.
                file.unlink(missing_ok=True)
                value = table
        one = plain(value)
        text = value if isinstance(value, str) else repr(value)
        (self.folder / "text.txt").write_text(text[:LONGEST], encoding="utf-8", errors="replace")
        return "value" if isinstance(one, VALUES) else "other"

    def drawn(self, value):
        if self.is_figure(value):
            return "figure"
        return "axes" if self.is_figure(getattr(value, "figure", None)) else None

    def is_figure(self, value):
        figure = sys.modules.get("matplotlib.figure")
        return figure is not None and isinstance(value, figure.Figure)

    def figures(self, value):
        figures = [value] if self.is_figure(value) else []
        if not figures and self.is_figure(getattr(value, "figure", None)):
            figures = [value.figure]
        pyplot = sys.modules.get("matplotlib.pyplot")
        for number in pyplot.get_fignums() if pyplot else []:
            figure = pyplot.figure(number)
            if all(figure is not other for other in figures):
                figures.append(figure)
        return figures


def as_table(value):
    """A table, also out of one column. Nothing if it is something else."""
    package, what = type(value).__module__.split(".")[0], type(value).__name__
    if (package, what) in (("polars", "Series"), ("pandas", "Series")):
        value = value.to_frame()
    if package == "pandas" and what in ("DataFrame", "Series"):
        # Parquet wants texts as names, and `write_table` would make a column out of these.
        value = value.rename(columns=str)
    is_known = {
        "polars": ("DataFrame", "LazyFrame", "Series"),
        "pandas": ("DataFrame", "Series"),
        "pyarrow": ("Table",),
    }
    return value if what in is_known.get(package, ()) else None


def plain(value):
    """The number, text or date inside something of NumPy, Polars or pandas."""
    if not hasattr(value, "item"):
        return value
    if type(value).__name__ in ("datetime64", "timedelta64") and value.dtype != "datetime64[D]":
        # With nanoseconds, `item` gives a count of those instead of a date.
        value = value.astype(f"{value.dtype.kind}8[us]")
    try:
        return value.item()
    except ValueError:
        # There is more than one thing inside.
        return None


def write_table(name, value, path):
    package, what = type(value).__module__.split(".")[0], type(value).__name__
    csv = path.endswith(".csv")
    match package, what:
        case "polars", "DataFrame":
            value.write_csv(path) if csv else value.write_parquet(path)
        case "polars", "LazyFrame":
            value.sink_csv(path) if csv else value.sink_parquet(path)
        case "pandas", "DataFrame":
            # `groupby` moves columns into the index, and `describe` puts labels
            # there. Numbers without a name only count the rows, so they are not data.
            index = value.index
            if any(label is not None for label in index.names) or index.dtype.kind not in "iu":
                value = value.reset_index()
            value.to_csv(path, index=False) if csv else value.to_parquet(path, index=False)
        case "pyarrow", "Table":
            import pyarrow.csv
            import pyarrow.parquet

            if csv:
                pyarrow.csv.write_csv(value, path)
            else:
                pyarrow.parquet.write_table(value, path)
        case _:
            raise Mistake(f"`{name}` must be a table from Polars, pandas or Arrow, but is {what}")


def check_files(project, job):
    """A file that nobody declared could change without the step running again."""
    project = project.resolve()
    declared = [(project / path).resolve() for path in [job["code"], *job["uses"]]]
    for module in list(sys.modules.values()):
        file = getattr(module, "__file__", None)
        # Python always gives the full path. PyTorch makes up names without one.
        if not file or not Path(file).is_absolute():
            continue
        file = Path(file).resolve()
        if not is_own(file, project) or any(file.is_relative_to(path) for path in declared):
            continue
        name = file.relative_to(project).as_posix()
        raise Mistake(f'it imports `{name}`, so the step needs `uses = ["{name}"]`')


def explain(error, project):
    """What went wrong, and the user's own lines that led there. The lines inside
    packages would only hide those."""
    lines = []
    for frame in traceback.extract_tb(error.__traceback__):
        if is_own(Path(frame.filename), project):
            lines += traceback.format_list([frame])
    lines += traceback.format_exception_only(type(error), error)
    return "".join(lines).replace(str(project / "x")[:-1], "")


def say_mistake(error, job):
    """The same for lines that are not a step yet, with the number that each of them has for
    the user."""
    lines = job["tries"]["lines"]
    typed = job["tries"]["typed"].split("\n")
    code = Path(job["code"]).resolve()
    own = []
    for frame in traceback.extract_tb(error.__traceback__):
        if Path(frame.filename).resolve() == code and 0 < frame.lineno <= len(lines):
            own.append(lines[frame.lineno - 1])
    what = [str(error)] if isinstance(error, Mistake) else traceback.format_exception_only(type(error), error)
    message = "".join(what).strip()
    # The one that failed comes from inside a function if there are several.
    own = [number for number in own if number]
    way = [f"Line {number}: {typed[number - 1].strip()}" for number in own]
    if len(message) > LONGEST_MISTAKE:
        message = f"{message[:LONGEST_MISTAKE]}\n… (the rest is not shown)"
    text = "\n".join([*way, message])
    [given] = job["gives"].values()
    shown = Shown(Path(given["path"]))
    shown.note({"ends": "nothing", "mistake": text, "line": own[-1] if own else None})
    return text


if __name__ == "__main__":
    job = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    try:
        main(job)
    except Exception as error:
        if job.get("tries"):
            sys.exit(say_mistake(error, job))
        if isinstance(error, Mistake):
            sys.exit(str(error))
        sys.exit(explain(error, Path.cwd()))
