"""Asks `cakrawala preflight --all` about steps that never ran, and compares with truth.json.

    python exam.py trivial                       what guesses without looking would score
    python exam.py before WORK PROGRAM           part one: nothing has run yet
    python exam.py after WORK PROGRAM            part two: runs the short steps once
    python exam.py again WORK                    reads the kept screens again, asks nothing

WORK is an empty folder outside the repository, with about 2 GB free. PROGRAM is the whole
command in quotes, for example "cargo run -q --manifest-path /path/to/Cargo.toml -p cakrawala --".
Needs a Python with the packages of packages/pyproject.toml. Part two stops and asks for
`cakrawala approve`, which a person has to type.
"""

import hashlib
import json
import os
import shlex
import shutil
import subprocess
import sys
import time
from pathlib import Path

import reading
from cases import CASES
from reading import GRADES, growth

HERE = Path(__file__).resolve().parent
TRUTH = json.loads((HERE / "truth.json").read_text())
TARGETS = json.loads((HERE / "targets.json").read_text())
SHORT = [n for n, t in TRUTH.items() if t["seconds"] <= 20 and not CASES[n]["uses"] and not CASES[n]["before"]]


def unchanged():
    wrong = []
    for line in (HERE / "SHA256SUMS").read_text().splitlines():
        kept, name = line.split("  ", 1)
        path = HERE / name
        if not path.exists() or hashlib.sha256(path.read_bytes()).hexdigest() != kept:
            wrong.append(name)
    # The layout of the screen may change after the exam was set, and only this file reads it.
    if "reading.py" in wrong:
        wrong.remove("reading.py")
        print("note: reading.py was changed since the exam was set. Say in the README what and why.")
    if wrong:
        sys.exit(f"changed since the exam was set: {', '.join(wrong)}")


def toml(value):
    return "true" if value is True else "false" if value is False else json.dumps(value)


def node(name, inputs):
    """The lines of one step in cakrawala.toml. `inputs` is {parameter: name of a node}."""
    case = CASES[name]
    lines = [f"[nodes.{name}]", f'code = "nodes/{name}.py"']
    if inputs:
        lines.append("inputs = { " + ", ".join(f'{k} = "{v}"' for k, v in inputs.items()) + " }")
    if case["settings"]:
        lines.append("settings = { " + ", ".join(f"{k} = {toml(v)}" for k, v in case["settings"].items()) + " }")
    if isinstance(case["gives"], dict):
        lines.append("gives = { " + ", ".join(f'{k} = "{v}"' for k, v in case["gives"].items()) + " }")
    elif case["gives"]:
        lines.append(f'gives = "{case["gives"]}"')
    if case["uses"]:
        lines.append(f'uses = ["lib/{case["uses"]}"]')
    return "\n".join(lines) + "\n\n"


def project(folder, title, names):
    """Writes a project with these steps, and their data."""
    import tables

    if folder.exists():
        shutil.rmtree(folder)
    for part in ("nodes", "data", "lib"):
        (folder / part).mkdir(parents=True)
    for file in ("pyproject.toml", "uv.lock"):
        shutil.copy(HERE / "packages" / file, folder)
    text = f'[project]\nname = "{title}"\nformat = 1\n\n'
    for number, name in enumerate(names):
        case = CASES[name]
        shutil.copy(HERE / "cases" / f"{name}.py", folder / "nodes")
        if case["uses"]:
            shutil.copy(HERE / "cases" / "lib" / case["uses"], folder / "lib")
        inputs = {}
        for parameter, (table, share, ending) in case["inputs"].items():
            data = table if len(names) == 1 else f"{table}_{number}"
            tables.write(table, max(3, round(case["rows"] * share)), folder / "data" / f"{data}.{ending}")
            text += f'[nodes.{data}]\ndata = "data/{data}.{ending}"\n\n'
            if case["before"]:
                shutil.copy(HERE / "cases" / case["before"], folder / "nodes" / f"{parameter}.sql")
                text += f'[nodes.{parameter}]\ncode = "nodes/{parameter}.sql"\ninputs = ["{data}"]\n\n'
                data = parameter
            inputs[parameter] = data
        text += node(name, inputs)
    (folder / "cakrawala.toml").write_text(text)


def environment(work):
    """Folders of its own, so that nothing learned earlier on this computer helps."""
    return {"XDG_DATA_HOME": str(work / "home" / "data"), "XDG_CONFIG_HOME": str(work / "home" / "config"),
            "XDG_CACHE_HOME": str(work / "home" / "cache"), "UV_CACHE_DIR": os.environ.get("UV_CACHE_DIR", str(work / "uv"))}


def ask(program, work, folder, keep):
    begin = time.monotonic()
    try:
        done = subprocess.run([*program, "preflight", "--all", str(folder)], env=os.environ | environment(work),
                              stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=120)
        out, code = done.stdout, done.returncode
        (work / "said" / f"{keep}.err").write_text(done.stderr)
    except subprocess.TimeoutExpired:
        out, code = "", "longer than 120 s"
    seconds = time.monotonic() - begin
    (work / "said" / f"{keep}.txt").write_text(out)
    return {"seconds": round(seconds, 2), "code": code}


def judge(name, said):
    """What the screen said about one step: `growth` and `grade` are each right, near, unknown,
    open (a true "at least"), low or high."""
    true = growth(TRUTH[name]["growth"])[0]
    size, is_open = said["growth"], said["growth_open"]
    if size is None:
        how = "unknown"
    elif is_open:
        beyond = true > (0, 2, 1) and size >= (0, 2, 0) and size <= true
        how = "right" if beyond else "open" if size <= true else "high"
    elif size == true:
        how = "right"
    elif size[:2] == true[:2] and size[1] >= 1 and abs(size[2] - true[2]) == 1:
        how = "near"
    elif size in [growth(other)[0] for other in TRUTH[name]["not_wrong"]]:
        how = "near"
    else:
        how = "low" if size < true else "high"
    grade, truth = said["grade"], TRUTH[name]["grade"]
    if grade is None:
        weight, off = "unknown", 0
    else:
        off = GRADES.index(grade) - GRADES.index(truth)
        if said["grade_open"]:
            weight = "open" if off <= 0 else "high"
            off = max(off, 0)
        else:
            weight = "right" if off == 0 else "low" if off < 0 else "high"
    return {"growth": how, "grade": weight, "off": abs(off)}


def count(judged):
    """The numbers that the targets are about."""
    plain = [j for n, j in judged.items() if not TRUTH[n]["honest_unknown"]]
    honest = [j for n, j in judged.items() if TRUTH[n]["honest_unknown"]]
    fast = [j for n, j in judged.items() if growth(TRUTH[n]["growth"])[0] >= (0, 2, 0)]
    every = list(judged.values())
    return {
        "growth_right": sum(j["growth"] == "right" for j in plain),
        "growth_right_fast": sum(j["growth"] == "right" for j in fast),
        "growth_wrong_low": sum(j["growth"] == "low" for j in every),
        "growth_wrong_high": sum(j["growth"] == "high" for j in every),
        "honest_unknown": sum(j["growth"] in ("unknown", "open") for j in honest),
        "grade_right": sum(j["grade"] == "right" for j in every),
        "grade_wrong": sum(j["grade"] in ("low", "high") for j in every),
        "grade_far_off": sum(j["off"] >= 2 for j in every),
        "loads_only_light": sum(judged[n]["grade"] == "right" for n, t in TRUTH.items() if t["loads_only"]),
        "(growth near)": sum(j["growth"] == "near" for j in every),
        "(growth unknown)": sum(j["growth"] == "unknown" for j in every),
        "(growth at least)": sum(j["growth"] == "open" for j in every),
        "(grade unknown)": sum(j["grade"] == "unknown" for j in every),
        "(grade at least)": sum(j["grade"] == "open" for j in every),
    }


def table(numbers):
    good = True
    for key, value in numbers.items():
        target = TARGETS.get(key)
        verdict = ""
        if target:
            met = value >= target["least"] if "least" in target else value <= target["most"]
            limit = f"at least {target['least']}" if "least" in target else f"at most {target['most']}"
            verdict = f"{limit:<14}{'reached' if met else 'MISSED'}"
            good &= met
        print(f"  {key:<22}{value!s:<9}{verdict}")
    return good


def trivial():
    fixed = {"always not known": (None, None), "always O(1), light": ("O(1)", "light"),
             "always O(n), light": ("O(n)", "light"), "always O(n), medium": ("O(n)", "medium"),
             "always O(n^2), medium": ("O(n^2)", "medium")}
    for title, (big, grade) in fixed.items():
        size = growth(big)[0] if big else None
        said = {"growth": size, "growth_open": False, "grade": grade, "grade_open": False}
        print(title)
        table(count({name: judge(name, said) for name in TRUTH}))


def report(work):
    asked = json.loads((work / "asked.json").read_text())
    judged, missing = {}, []
    print(f"{'step':<18}{'said':<32}{'true':<24}{'growth':<9}{'grade':<9}seconds")
    for name, true in TRUTH.items():
        said = reading.screen((work / "said" / f"{name}.txt").read_text()).get(name)
        if said is None:
            missing.append(name)
            said = {"growth": None, "growth_open": False, "grade": None, "grade_open": False, "said": "NO ANSWER"}
        judged[name] = judge(name, said)
        print(f"{name:<18}{said['said']:<32}{true['grade'] + ' ' + true['growth']:<24}"
              f"{judged[name]['growth']:<9}{judged[name]['grade']:<9}{asked[name]['seconds']}")
    numbers = count(judged)
    numbers["slowest"] = max(asked[n]["seconds"] for n in TRUTH)
    numbers["ran_something"] = int((work / "it_ran").exists())
    print()
    good = table(numbers)
    if missing:
        print(f"  no answer at all, counted as not known: {', '.join(missing)}")
    (work / "results-before.json").write_text(json.dumps({"numbers": numbers, "steps": judged}, indent=1) + "\n")
    after = work / "said" / "after.txt"
    if after.exists():
        print("\nafter the first run")
        rows = reading.screen(after.read_text())
        same = {}
        for name in SHORT:
            row = rows.get(name) or {"grade": None, "grade_open": False, "growth": None, "growth_open": False, "said": "NO ANSWER"}
            same[name] = judge(name, row)
            if same[name]["grade"] != "right":
                print(f"  {name:<18}said {row['said']}, true {TRUTH[name]['grade']}")
        loads = [n for n in SHORT if TRUTH[n]["loads_only"]]
        numbers = {"after_grade_right": sum(j["grade"] == "right" for j in same.values()),
                   "after_loads_only_light": sum(same[n]["grade"] == "right" for n in loads)}
        good &= table(numbers)
        (work / "results-after.json").write_text(json.dumps({"numbers": numbers, "steps": same}, indent=1) + "\n")
    print("\nall targets reached" if good else "\nnot all targets reached")


def before(work, program):
    if work.exists() and any(work.iterdir()):
        sys.exit(f"{work} is not empty")
    (work / "said").mkdir(parents=True)
    asked = {}
    for name in CASES:
        folder = work / "projects" / name
        project(folder, name, [name])
        asked[name] = ask(program, work, folder, name)
        shutil.rmtree(folder / "data")
        print(f"asked about {name}", flush=True)
    folder = work / "projects" / "marker"
    project(folder, "marker", ["holiday_calendar"])
    step = folder / "nodes" / "holiday_calendar.py"
    mark = f"open({str(work / 'it_ran')!r}, 'w').close()\n"
    step.write_text(step.read_text().replace("import polars as pl\n", "import polars as pl\n\n" + mark)
                    .replace("    days = []\n", "    " + mark + "    days = []\n"))
    asked["marker"] = ask(program, work, folder, "marker")
    (work / "asked.json").write_text(json.dumps(asked, indent=1) + "\n")
    report(work)


def after(work, program):
    folder = work / "projects" / "after"
    env = environment(work)
    if not folder.exists():
        project(folder, "after", SHORT)
        typed = " ".join(f"{k}={shlex.quote(v)}" for k, v in env.items())
        print(f"Type this in a terminal, look at what it asks, and then start this again:\n\n"
              f"  {typed} {shlex.join(program)} approve {folder}\n")
        return
    for name in SHORT:
        gives = CASES[name]["gives"]
        out = f"{name}.{next(iter(gives))}" if isinstance(gives, dict) and len(gives) > 1 else name
        done = subprocess.run([*program, "run", "--allow", "extreme", "--out", f"{out}", str(folder)],
                              env=os.environ | env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                              stderr=subprocess.PIPE, text=True, timeout=900)
        print(f"ran {name}: {'fine' if done.returncode == 0 else done.stderr[-500:]}", flush=True)
        if "approval" in done.stderr:
            sys.exit("not approved yet")
    ask(program, work, folder, "after")
    report(work)


def main():
    what, *rest = sys.argv[1:] or [""]
    if what not in ("trivial", "before", "after", "again"):
        sys.exit(__doc__)
    if what != "trivial":
        unchanged()
        work = Path(rest[0]).resolve()
    if what == "trivial":
        trivial()
    elif what == "again":
        report(work)
    else:
        {"before": before, "after": after}[what](work, shlex.split(rest[1]))


if __name__ == "__main__":
    main()
