"""Compares the price of each query of cases.py with the work it really does.

    python3 -I make_data.py                 # once, makes data/
    python3 -I measure.py REPOSITORY        # the exam, once
    python3 -I measure.py REPOSITORY --self-test    # queries that are not in the exam

See README.md for what is measured and how. Needs Linux and Python 3.11, no packages.
"""

import ctypes, hashlib, json, os, re, resource, shutil, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
CORES = 4
REPEATS = 5
# Data that `cost of 1 GB` goes through: 8 columns of 8 bytes.
RULER_ROWS = 8_000_000
RULER_GB = RULER_ROWS * 64 / 1e9


# ---- Reading what the program prints. The only place that knows its layout. ----

UNITS = {"B": 1, "kB": 1e3, "KB": 1e3, "MB": 1e6, "GB": 1e9, "TB": 1e12}
TOTAL = re.compile(r"^\s*work\s+(at least\s+)?(?:light|medium|heavy|extreme)\s+[~≈]?\s*([\d.,]+)\s*(B|kB|KB|MB|GB|TB)\b", re.M)


def read_price(text):
    """Bytes of the whole project from `preflight --all`, and whether it says "at least",
    which means that nobody knows it all and the query pays on the way.

    None if it gives no number, for example "not known yet".
    """
    found = TOTAL.search(re.sub(r"\x1b\[[0-9;]*m", "", text).replace("At least", "at least"))
    if not found:
        return None, False
    return float(found[2].replace(",", "")) * UNITS[found[3]], bool(found[1])


# ---- Processor time of the workers, seen from outside. ----

def used():
    """Processor time of all programs started from here that have ended."""
    all_ = resource.getrusage(resource.RUSAGE_CHILDREN)
    return all_.ru_utime + all_.ru_stime


LIBC = ctypes.CDLL(None, use_errno=True)


class Time(ctypes.Structure):
    _fields_ = [("seconds", ctypes.c_long), ("nano", ctypes.c_long)]


def cpu_clock(pid):
    """Processor time of another process with all its threads, in seconds, or None if it is gone."""
    now = Time()
    if LIBC.clock_gettime(ctypes.c_int((~pid << 3) | 2), ctypes.byref(now)):
        return None
    return now.seconds + now.nano / 1e9


def children(pid):
    try:
        found = []
        for thread in os.listdir(f"/proc/{pid}/task"):
            found += open(f"/proc/{pid}/task/{thread}/children").read().split()
        return [int(one) for one in found]
    except OSError:
        return []


def has_open(pid, folder):
    try:
        # Just after it was made, a worker is still a copy of the program that makes it, with the same files open.
        with open(f"/proc/{pid}/cmdline", "rb") as file:
            if b"\0worker" not in file.read():
                return False
        for one in os.listdir(f"/proc/{pid}/fd"):
            try:
                if os.readlink(f"/proc/{pid}/fd/{one}").startswith(folder):
                    return True
            except OSError:
                pass
    except OSError:
        pass
    return False


def watch(command, project, env):
    """Runs a command. Gives its output, the time of all steps, and the time of everything."""
    before = used()
    log = tempfile.TemporaryFile("w+")
    process = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT, env=env, cwd="/")
    own = os.path.join(project, ".cakrawala") + "/"
    workers, steps, started = {}, set(), time.monotonic()
    while process.poll() is None:
        for pid in children(process.pid):
            spent = cpu_clock(pid)
            if spent is not None:
                workers[pid] = max(spent, workers.get(pid, 0.0))
            # A worker that weighs opens nothing in there. One that runs a step does. If this ever goes wrong,
            # the number of workers is not one more than the number of steps, and the table says so.
            if pid not in steps and has_open(pid, own):
                steps.add(pid)
        if time.monotonic() - started > 115:
            process.kill()
            process.wait()
            raise SystemExit(f"longer than 115 seconds: {project}")
        time.sleep(0.0005)
    after = used()
    log.seek(0)
    everything = after - before
    return {"code": process.returncode, "text": log.read(), "steps": sum(workers[pid] for pid in steps),
            "seconds": time.monotonic() - started, "how_many": len(steps), "workers": len(workers), "everything": everything}


# ---- Projects ----


def environment(repository, home):
    """Asks cargo once which libraries the development build needs, so that cargo itself is never measured."""
    os.makedirs(home, exist_ok=True)
    real = os.path.expanduser("~")
    env = {"PATH": os.environ["PATH"] + f":{real}/.cargo/bin", "HOME": home, "LANG": "C.UTF-8",
           "CARGO_HOME": os.environ.get("CARGO_HOME", f"{real}/.cargo"),
           "RUSTUP_HOME": os.environ.get("RUSTUP_HOME", f"{real}/.rustup")}
    show = os.path.join(home, "show.sh")
    with open(show, "w") as file:
        file.write('#!/bin/sh\necho "PROGRAM $(realpath "$1")"\necho "LIBRARIES $LD_LIBRARY_PATH"\n')
    os.chmod(show, 0o755)
    host = re.search(r"host: (\S+)", subprocess.run(["rustc", "-vV"], env=env, capture_output=True, text=True).stdout)[1]
    said = subprocess.run(["cargo", "run", "-q", "-p", "cakrawala", "--config", f'target.{host}.runner="{show}"', "--", "x"],
                          cwd=repository, env=env, capture_output=True, text=True)
    program = re.search(r"^PROGRAM (.+)$", said.stdout, re.M)
    if not program:
        raise SystemExit("cargo run failed:\n" + said.stderr)
    env["LD_LIBRARY_PATH"] = re.search(r"^LIBRARIES (.*)$", said.stdout, re.M)[1]
    return program[1], env


def write_project(folder, steps, data):
    """steps: name -> (sql, [inputs]). An input with a dot in it is a file, any other an earlier step."""
    shutil.rmtree(folder, ignore_errors=True)
    os.makedirs(os.path.join(folder, "nodes"))
    os.makedirs(os.path.join(folder, "data"))
    lines = ["[project]", 'name = "case"', "format = 1", ""]
    for file in sorted({one for _, inputs in steps.values() for one in inputs if "." in one}):
        os.link(os.path.join(data, file), os.path.join(folder, "data", file))
        lines += [f"[nodes.{file.split('.')[0]}]", f'data = "data/{file}"', ""]
    for name, (sql, inputs) in steps.items():
        with open(os.path.join(folder, "nodes", f"{name}.sql"), "w") as file:
            file.write(sql.strip() + "\n")
        lines += [f"[nodes.{name}]", f'code = "nodes/{name}.sql"']
        if inputs:
            lines += ["inputs = " + json.dumps([one.split(".")[0] for one in inputs])]
        lines += [""]
    with open(os.path.join(folder, "cakrawala.toml"), "w") as file:
        file.write("\n".join(lines))


class Bench:
    def __init__(self, repository, data):
        self.place = tempfile.mkdtemp(prefix="work-", dir=HERE)
        self.data = data
        self.program, self.env = environment(os.path.abspath(repository), os.path.join(self.place, "home"))
        os.sched_setaffinity(0, sorted(os.sched_getaffinity(0))[:CORES])

    def price(self, steps):
        folder = os.path.join(self.place, "project")
        write_project(folder, steps, self.data)
        seen = watch([self.program, "preflight", "--all", folder], folder, self.env)
        return (*read_price(seen["text"]), seen["text"], seen["seconds"], seen["everything"])

    def run(self, steps):
        """Processor time of the steps in a project that has never run."""
        folder = os.path.join(self.place, "project")
        write_project(folder, steps, self.data)
        seen = watch([self.program, "run", "--allow", "extreme", folder], folder, self.env)
        if seen["code"] or not seen["how_many"]:
            raise RuntimeError(seen["text"][-1500:] or "no step was seen")
        return seen

    def close(self):
        shutil.rmtree(self.place, ignore_errors=True)


NOTHING = {"nothing": ("SELECT 1 AS x", [])}
RULER = {"added_up": ("SELECT " + ", ".join(f"sum(c{n}) AS c{n}" for n in range(8)) + " FROM ruler", ["ruler.parquet"])}


def make_ruler(data):
    """512 MB of numbers that no format can make smaller, as a Parquet file without packing."""
    path = os.path.join(data, "ruler.parquet")
    if not os.path.exists(path):
        columns = ", ".join(f"(hash(i * 8 + {n}) >> 12)::BIGINT AS c{n}" for n in range(8))
        subprocess.run(["duckdb", "-no-agent", "-c", f"SET threads = 2; SET memory_limit = '2GB'; COPY (SELECT {columns} FROM range({RULER_ROWS}) t(i)) "
                        f"TO '{path}' (FORMAT parquet, COMPRESSION uncompressed)"], check=True, capture_output=True)


def busy():
    """Cores that all programs together kept busy during one second."""
    def look():
        parts = [int(one) for one in open("/proc/stat").readline().split()[1:9]]
        return sum(parts) - parts[3] - parts[4]
    first, began = look(), time.monotonic()
    time.sleep(1)
    return (look() - first) / os.sysconf("SC_CLK_TCK") / (time.monotonic() - began)


# ---- Judging ----


def judge(cases, small, goal):
    """cases: name -> {"price": bytes or None, "at_least": bool, "work": bytes}. Gives (target, reached, wanted, passed) lines.

    A case without a number or with "at least" pays on the way (D27). So it is left out, and there may only be a few.
    """
    unsure = [name for name, one in cases.items() if one["price"] is None or one["at_least"]]
    cases = {name: one for name, one in cases.items() if name not in unsure}
    spare = goal["allowance_mb"] * 1e6
    lines = []

    def line(what, reached, wanted, passed):
        lines.append((what, reached, wanted, passed))

    def low(name, factor):
        one = cases[name]
        return one["price"] + spare < one["work"] / factor

    def high(name, factor):
        one = cases[name]
        return one["price"] > one["work"] * factor + spare

    small = [name for name in small if name in cases]
    large = [name for name in cases if name not in small]
    for word, wrong in (("low", low), ("high", high)):
        need = -(-len(small) * goal[f"{word}_share"] // 1)
        good = sum(not wrong(name, goal[f"{word}_factor"]) for name in small)
        line(f"small: not more than {goal[f'{word}_factor']} times too {word}", f"{good} of {len(small)}", f"{need:.0f}", good >= need)
        worst = [name for name in small if wrong(name, goal[f"{word}_never"])]
        line(f"small: none more than {goal[f'{word}_never']} times too {word}", f"{len(worst)}", "0", not worst)
    work = sum(cases[name]["work"] for name in small)
    price = sum(cases[name]["price"] for name in small) or 1
    line("all small ones together: work for 1 GB of price", f"{work / price:.2f} GB", f"at most {goal['sum_work_per_price']}", work / price <= goal["sum_work_per_price"])
    line("all small ones together: price for 1 GB of work", f"{price / work:.2f} GB", f"at most {goal['sum_price_per_work']}", price / work <= goal["sum_price_per_work"])
    import random
    r, held, tries = random.Random(1), 0, 10000
    for _ in range(tries):
        row = r.sample(small, goal["row_length"])
        held += sum(cases[n]["work"] for n in row) <= goal["row_work_per_price"] * (sum(cases[n]["price"] for n in row) or 1)
    line(f"{goal['row_length']} small ones in a row: work at most {goal['row_work_per_price']} times the price", f"{held / tries:.1%}", f"{goal['row_share']:.0%}", held / tries >= goal["row_share"])
    if large:
        need = -(-len(large) * goal["large_share"] // 1)
        good = sum(not low(name, goal["large_factor"]) and not high(name, goal["large_factor"]) for name in large)
        line(f"larger: within {goal['large_factor']} times", f"{good} of {len(large)}", f"{need:.0f}", good >= need)
    line('no number, or only "at least"', f"{len(unsure)}", f"at most {goal['unsure']}", len(unsure) <= goal["unsure"])
    slowest = max(one.get("asked", 0) for one in [*cases.values()])
    line("slowest preflight", f"{slowest:.1f} s", f"at most {goal['slowest_preflight_seconds']} s", slowest <= goal["slowest_preflight_seconds"])
    return lines


# ---- The exam ----


def checksums():
    wrong = []
    for row in open(os.path.join(HERE, "SHA256SUMS")):
        wanted, name = row.split()
        with open(os.path.join(HERE, name), "rb") as file:
            if hashlib.file_digest(file, "sha256").hexdigest() != wanted:
                wrong.append(name)
    return wrong


def main():
    practice = "--self-test" in sys.argv
    repository = [a for a in sys.argv[1:] if not a.startswith("--")][0]
    import cases as exam
    goal = json.load(open(os.path.join(HERE, "targets.json")))
    chosen = exam.PRACTICE if practice else exam.CASES
    place = os.path.join(HERE, "results", "practice.json" if practice else "exam.json")
    if not practice:
        if not os.path.exists(os.path.join(HERE, "AGREED")):
            raise SystemExit("The owner has not agreed to the targets yet. Once that happened, write the date into a file AGREED.")
        wrong = checksums()
        if wrong:
            raise SystemExit("changed since they were agreed: " + ", ".join(wrong))
    commit = subprocess.run(["git", "describe", "--always", "--dirty", "--abbrev=12"], cwd=repository, capture_output=True, text=True).stdout.strip()
    # Longer than 100 seconds is too much at once, so it stops in between. Start it again to go on.
    state = json.load(open(place)) if os.path.exists(place) else {"commit": commit, "busy": [], "starts": [], "rulers": [], "cases": {}}
    if state["commit"] != commit:
        raise SystemExit(f"{place} belongs to commit {state['commit']}, and this is {commit}")
    os.makedirs(os.path.dirname(place), exist_ok=True)
    data = os.path.join(HERE, "data")
    make_ruler(data)
    began = time.monotonic()
    waited = busy()
    while waited > 1.5 and time.monotonic() - began < 60:
        time.sleep(3)
        waited = busy()
    state["busy"].append(round(waited, 2))
    began = time.monotonic()
    bench = Bench(repository, data)

    def save():
        with open(place, "w") as file:
            json.dump(state, file, indent=1)

    def enough():
        save()
        if time.monotonic() - began > 100:
            print("stopped in between, start it again to go on")
            raise SystemExit(3)

    try:
        for name, steps in chosen.items():
            if name not in state["cases"]:
                bytes_, least, said, asked, cost = bench.price(steps)
                state["cases"][name] = {"price": bytes_, "at_least": least, "said": said, "asked": asked, "asking_cpu": cost, "cpu": [], "workers": []}
                enough()
        for turn in range(REPEATS):
            if len(state["starts"]) <= turn * 5:
                state["starts"] += [bench.run(NOTHING)["steps"] for _ in range(5)]
                state["rulers"].append(ruler_seconds(data) / RULER_GB)
                enough()
            order = sorted(chosen, key=lambda name: hashlib.sha256(f"{turn}{name}".encode()).digest())
            for name in order:
                one = state["cases"][name]
                if len(one["cpu"]) <= turn and "failed" not in one:
                    try:
                        seen = bench.run(chosen[name])
                        one["cpu"].append(seen["steps"])
                        one["workers"].append([seen["how_many"], seen["workers"]])
                    except RuntimeError as error:
                        one["failed"] = str(error)
                    enough()
    finally:
        save()
        bench.close()

    start, unit = statistics.median(state["starts"]), statistics.median(state["rulers"])
    print(f"commit {state['commit']}, others kept {state['busy']} cores busy")
    print(f"starting a step: {start * 1e3:.0f} ms ({min(state['starts']) * 1e3:.0f} to {max(state['starts']) * 1e3:.0f}). "
          f"1 GB: {unit:.2f} s ({min(state['rulers']):.2f} to {max(state['rulers']):.2f})")
    if not 0.35 <= unit <= 0.85:
        print("NOTE: 1 GB usually takes 0.5 to 0.6 s here. Something disturbed the measurement.")
    done = {}
    print(f"\n{'case':<34}{'price MB':>10}{'work MB':>10}{'price/work':>12}{'spread':>8}")
    for name, one in state["cases"].items():
        if "failed" in one:
            print(f"{name:<34} DID NOT RUN: {one['failed'].splitlines()[0] if one['failed'] else ''}")
            continue
        saved = statistics.median(pair[0] for pair in one["workers"])
        each = [max(cpu - start * saved, 0) / unit * 1e9 for cpu in one["cpu"]]
        done[name] = {"price": one["price"], "at_least": one["at_least"], "asked": one["asked"], "work": statistics.median(each)}
        price = one["price"]
        said = "none" if price is None else ("+" if one["at_least"] else "") + f"{price / 1e6:.1f}"
        ratio = f"{(price or 0) / max(done[name]['work'], 1):.2f}"
        odd = "" if all(pair[1] == pair[0] + 1 for pair in one["workers"]) else "  workers: " + str(one["workers"])
        print(f"{name:<34}{said:>10}{done[name]['work'] / 1e6:>10.1f}{ratio:>12}{(max(each) - min(each)) / 1e6:>8.0f}{odd}")
    print(f"\nprocessor time of all preflights together: {sum(one['asking_cpu'] for one in state['cases'].values()):.1f} s")
    if practice:
        return
    print()
    for what, reached, wanted, passed in judge(done, exam.SMALL, goal):
        print(f"{'met   ' if passed else 'MISSED'}  {what:<62}{reached:>12}   target {wanted}")


def ruler_seconds(data):
    """One core, with DuckDB alone, as in spikes/05-sorting."""
    def spent(sql):
        before = used()
        subprocess.run(["duckdb", "-no-agent", "-c", "SET threads = 1; " + sql], cwd=data, check=True, capture_output=True)
        after = used()
        return after - before
    full = statistics.median(spent(RULER["added_up"][0].replace("FROM ruler", "FROM 'ruler.parquet'")) for _ in range(3))
    return full - statistics.median(spent("SELECT 1") for _ in range(3))


if __name__ == "__main__":
    main()
