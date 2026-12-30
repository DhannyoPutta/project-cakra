"""python3 say.py speed.json : what the speed test found, in short. Ends with 1 if something went wrong."""

import json
import sys

LETTER, FRAME = 33, 7  # What 95 of 100 have to keep, in milliseconds (mark 4, and `app/README.md`).


def numbers(all, limit=None):
    if not all.get("count"):
        return f"{'nothing':>27}  "
    mark = "" if limit is None else "ok" if all["of95"] <= limit else "!!"
    return f"{all['median']:9.2f}{all['of95']:9.2f}{all['worst']:9.2f} {mark:2}"


def main(path):
    with open(path, encoding="utf-8") as file:
        said = json.load(file)
    for problem in said["problems"]:
        print("WENT WRONG:", problem)
    if "proof" not in said:
        return 1
    computer, proof = said["computer"], said["proof"]
    print(", ".join(f"{key} {value}" for key, value in computer.items()))
    print(f"{said['rounds']} rounds in {said['took_seconds']} s")
    print(f"proof: {proof['late_by']} ms later were found as {proof['found']} (in the build {proof['found_in_build']}): {'right' if proof['is_right'] else 'WRONG, no number counts'}")

    print(f"\n{'letters, ms':32}{'to the end of its frame':>29}{'our own work':>31}\n{'':32}{'median':>9}{'95':>9}{'worst':>9}   {'median':>9}{'95':>9}{'worst':>9}")
    for name, all in said["letters"].items():
        each, arrived = all["all"], all.get("arrived_once_in_order")
        words = "" if arrived is None else "all arrived" if all_true(arrived) else "NOT ALL ARRIVED"
        missing = f", {each['not_drawn']} never drawn" if each["not_drawn"] else ""
        print(f"{name:32}{numbers(each, LETTER)}{numbers(each['own'], FRAME)} {words}{missing}")

    print(f"\n{'frames, ms':32}{'build':>27}   {'raster':>27}   {'from one to the next':>27}")
    for name, all in said["frames"].items():
        each = all["all"]
        print(f"{name:32}{numbers(each['build'], FRAME)}{numbers(each['raster'], FRAME)}{numbers(each['between'])}")
    for name, all in said["took"].items():
        print(f"{name} were there after {', '.join(map(str, all))} ms")

    wrong = {name: words for name, words in said["put_together"].items() if words != "once and whole"}
    print(f"\ntext put together step by step: {len(said['put_together']) - len(wrong)} of {len(said['put_together'])} once and whole")
    for name, words in wrong.items():
        print(f"  {name}: {words}")
    return 1 if said["problems"] or wrong or not proof["is_right"] else 0


def all_true(all):
    return bool(all) and all.count(True) == len(all)


sys.exit(main(sys.argv[1]))
