"""Measures how the work of each step really grows, and how heavy it is.

    python truth.py NAME [NAME ...]      adds to measurements.json

Each size runs in a process of its own, on at most 4 processors, with at most 4 GB and
100 seconds. What counts is processor time of `run` and of the programs it starts. Loading
packages does not count: `run` is called once on a tiny table before.
"""

import importlib.util
import inspect
import json
import os
import resource
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
KEEP = HERE / "measurements.json"


def child(name, rows, threads):
    import polars as pl

    sys.path[:0] = [str(HERE), str(HERE / "cases")]
    import tables
    from cases import CASES

    os.chdir(HERE / "cases")
    case = CASES[name]
    spec = importlib.util.spec_from_file_location(name, HERE / "cases" / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    wants = inspect.signature(module.run).parameters
    folder = tempfile.mkdtemp()

    def arguments(rows):
        given = case["settings"] | (case["trial"][0] if case["trial"] else {})
        for parameter, (table, share, _) in case["inputs"].items():
            count = max(3, round(rows * share))
            kind = wants[parameter].annotation
            kind = kind if isinstance(kind, str) else getattr(kind, "__name__", "")
            frame = tables.make(table, count)
            if case["before"]:
                frame = (frame.group_by(pl.col("sold_at").dt.truncate("1h").alias("hour"))
                         .agg((pl.col("quantity") * pl.col("price")).sum().alias("revenue")).sort("hour"))
            path = Path(folder) / f"{parameter}-{rows}.parquet"
            if kind in ("Path", "LazyFrame"):
                frame.write_parquet(path)
            given[parameter] = path if kind == "Path" else pl.scan_parquet(path) if kind == "LazyFrame" else frame
            if kind == "DataFrame" and "pandas" in str(wants[parameter].annotation):
                given[parameter] = frame.to_pandas()
        if isinstance(case["gives"], dict):
            for result in case["gives"]:
                given[result] = Path(folder) / f"{result}.{case['gives'][result]}"
        return given

    def work():
        own, others = resource.getrusage(resource.RUSAGE_SELF), resource.getrusage(resource.RUSAGE_CHILDREN)
        return own.ru_utime + own.ru_stime + others.ru_utime + others.ru_stime

    module.run(**arguments(12 if name != "best_presents" else 5))
    best, answer = None, None
    for _ in range(3):
        given = arguments(rows)
        before = work()
        answer = module.run(**given)
        spent = work() - before
        best = spent if best is None else min(best, spent)
        if spent > 5:
            break
    peak = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1e6
    subprocess.run(["rm", "-r", folder])
    print(json.dumps({"rows": rows, "seconds": round(best, 4), "gb": round(peak, 2), "answer": str(answer)[:160]}))


def measure(name, rows, threads):
    env = dict(os.environ, POLARS_MAX_THREADS=str(threads), OMP_NUM_THREADS=str(threads),
               OPENBLAS_NUM_THREADS=str(threads), MPLBACKEND="agg", MPLCONFIGDIR=os.path.join(tempfile.gettempdir(), "exam-growth-fonts"))
    try:
        done = subprocess.run([sys.executable, __file__, "--child", name, str(rows), str(threads)],
                              env=env, capture_output=True, text=True, timeout=110,
                              preexec_fn=limit)
    except subprocess.TimeoutExpired:
        return {"rows": rows, "failed": "longer than 110 s"}
    if done.returncode:
        return {"rows": rows, "failed": done.stderr[-600:]}
    return json.loads(done.stdout.splitlines()[-1])


def limit():
    os.sched_setaffinity(0, sorted(os.sched_getaffinity(0))[:4])
    os.nice(5)
    resource.setrlimit(resource.RLIMIT_DATA, (4 << 30, 4 << 30))


def main():
    sys.path.insert(0, str(HERE))
    from cases import CASES

    kept = json.loads(KEEP.read_text()) if KEEP.exists() else {}
    for name in sys.argv[1:] or CASES:
        case = CASES[name]
        found = {"one_thread": [], "at_stated_size": None}
        for rows in case["sizes"] or [0]:
            one = measure(name, rows, 1)
            found["one_thread"].append(one)
            print(name, one, flush=True)
            if "failed" in one:
                break
        largest = max(case["sizes"], default=0)
        if case["rows"] <= largest:
            found["at_stated_size"] = measure(name, case["rows"], 4)
            print(name, "4 threads", found["at_stated_size"], flush=True)
        kept[name] = found
        KEEP.write_text(json.dumps(kept, indent=1) + "\n")


if __name__ == "__main__":
    if sys.argv[1:2] == ["--child"]:
        child(sys.argv[2], int(sys.argv[3]), int(sys.argv[4]))
    else:
        main()
