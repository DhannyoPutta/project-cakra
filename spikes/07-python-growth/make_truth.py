"""Puts answers.py and measurements.json together into truth.json, and prints both side by side.

A grade comes from processor time. The first limit, 1 GB of data, is 0.57 seconds on this
computer (spikes/05-sorting: 0.57 billionths of a second for a byte). Sizes that take too
long to run are worked out from the largest that ran, with the true growth.
"""

import json
from math import log
from pathlib import Path

from answers import ALSO, ANSWERS, LOADS_ONLY
from cases import CASES
from reading import GRADES, growth

HERE = Path(__file__).resolve().parent
LIMITS = [0.57, 57, 5700]


def work(rows, size):
    exponential, power, logs = size
    return 2**rows if exponential else rows**power * (log(rows) if logs else 1)


def main():
    kept = json.loads((HERE / "measurements.json").read_text())
    truth = {}
    print(f"{'step':<18}{'said':<12}{'power that was measured':<26}{'seconds':>9}  {'grade':<9}away from a limit")
    for name, case in CASES.items():
        true, why, *honest = ANSWERS[name]
        runs = kept[name]["one_thread"]
        assert not any("failed" in r for r in runs), name
        assert [r["rows"] for r in runs] == (case["sizes"] or [0]), f"{name}: measured at other sizes"
        slopes = [log(max(b["seconds"], 1e-4) / max(a["seconds"], 1e-4)) / log(b["rows"] / a["rows"])
                  for a, b in zip(runs, runs[1:])]
        stated = kept[name]["at_stated_size"]
        if stated:
            seconds, how = stated["seconds"], "measured"
            if case["trial"]:
                seconds, how = seconds * case["trial"][1], "worked out"
        else:
            last = runs[-1]
            size = growth(true)[0]
            seconds, how = last["seconds"] * work(case["rows"], size) / work(last["rows"], size), "worked out"
        grade = GRADES[sum(seconds >= limit for limit in LIMITS)]
        away = min(max(seconds / limit, limit / max(seconds, 1e-9)) for limit in LIMITS)
        truth[name] = {"growth": true, "honest_unknown": bool(honest), "not_wrong": ALSO.get(name, []), "grade": grade, "rows": case["rows"],
                       "seconds": round(seconds, 4), "seconds_are": how, "loads_only": name in LOADS_ONLY, "why": why}
        print(f"{name:<18}{true:<12}{' '.join(f'{s:.2f}' for s in slopes):<26}{seconds:>9.3g}  {grade:<9}"
              f"{away:.1f} times{'' if away >= 2.5 else '   <- too close'}")
    (HERE / "truth.json").write_text(json.dumps(truth, indent=1) + "\n")


if __name__ == "__main__":
    main()
