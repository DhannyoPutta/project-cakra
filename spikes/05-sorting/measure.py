"""Compares the score of flows with the time they take.

    python -I measure.py DATA NEW [OLD] [--final] [--detail]

As in 04-data-sizes, whose code this uses. Without --final it takes the flows of
04-data-sizes/dev.py, and with it the unseen ones of flows.py next to this file.
"""

import importlib.util, json, os, sys
from concurrent.futures import ProcessPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
BEFORE = os.path.join(os.path.dirname(HERE), "04-data-sizes")
spec = importlib.util.spec_from_file_location("before", os.path.join(BEFORE, "measure.py"))
before = importlib.util.module_from_spec(spec)
sys.modules["before"] = before
spec.loader.exec_module(before)

# How many bytes DuckDB goes through in a second, on one core of this computer.
SPEED = 1.75e9


def main():
    final = "--final" in sys.argv
    folder, *repositories = [a for a in sys.argv[1:] if not a.startswith("--")]
    folder = os.path.abspath(folder)
    flows = before.load(os.path.join(HERE, "flows.py") if final else "dev.py")
    only = os.environ.get("ONLY")
    if only:
        flows = {name: steps for name, steps in flows.items() if name in only.split(",")}
    # One at a time for the final run, so that they do not slow each other down.
    with ProcessPoolExecutor(1 if final else 3) as pool:
        real = dict(zip(flows, pool.map(before.measure, flows.values(), [folder] * len(flows))))
        said = [pool.submit(before.ask, one, flows, folder).result() for one in repositories]
    print(f"{'flow':<34}{'seconds':>8}" + "    score  = seconds  times" * len(said))
    for name in flows:
        seconds = real[name]["seconds"]
        line = f"{name[:33]:<34}{seconds:>8.2f}"
        for one in said:
            weight = one[name]["weight"]
            line += f"{weight:>9.2g}{weight / SPEED:>11.2f}{weight / SPEED / max(seconds, 1e-3):>7.1f}"
        print(line)
        if "--detail" in sys.argv:
            print("     ", "; ".join(said[0][name]["detail"]))
    names = list(flows)
    for factor in (3, 2):
        pairs = [(a, b) for a in names for b in names
                 if real[a]["seconds"] >= factor * max(real[b]["seconds"], 0.01)]
        for number, one in enumerate(said):
            right = sum(one[a]["weight"] > one[b]["weight"] for a, b in pairs)
            print(f"score {number + 1}: order of pairs with {factor} times the time: "
                  f"{right} of {len(pairs)}, {right / max(len(pairs), 1):.0%}")
    for number, one in enumerate(said):
        times = [one[name]["weight"] / SPEED / max(real[name]["seconds"], 0.01) for name in names]
        near = sum(1 / 4 <= t <= 4 for t in times)
        print(f"score {number + 1}: within 4 times of the time: {near} of {len(names)}, "
              f"slowest answer {max(one[name]['seconds'] for name in names):.1f} s")


if __name__ == "__main__":
    main()
