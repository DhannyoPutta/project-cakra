"""python3 say.py speed.json : what the speed test found, in short. Ends with 1 if something went wrong."""

import json
import sys

LETTER, FRAME, LATER = 33, 7, 2  # What 95 of 100 have to keep, in milliseconds (mark 4, `app/README.md`, mark 8).


def numbers(all, limit=None):
    if not all.get("count"):
        return f"{'-':>8}{'':16}   "
    mark = "" if limit is None else "ok" if all["of95"] <= limit else "!!"
    return f"{all['median']:8.2f}{all['of95']:8.2f}{all['worst']:8.2f} {mark:2}"


def rows(name, all):
    """All tries, and below them the quiet ones, if some were not."""
    count, quiet = len(all["tries"]), all["quiet_tries"]
    yield f"{name}, all {count}", all["all"]
    if 0 < quiet < count:
        yield f"{'':{len(name)}}  quiet {quiet}", all["quiet"]


def later(tries):
    """How much later than the empty window the frames of each try came."""
    all = sorted(one["later_than_empty"] for one in tries if one["later_than_empty"] is not None)
    if not all:
        return f"{'-':>8}"
    # Beside a window that was late itself, it says nothing.
    quiet = [one["later_than_empty"] for one in tries if one["is_quiet"] and one["later_than_empty"] is not None]
    return f"{all[len(all) // 2]:8.2f}{all[-1]:8.2f}  {sum(one <= LATER for one in quiet)} of {len(quiet)} quiet"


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

    print("\nA try is quiet if in the empty window right before and right after it 95 of 100 frames came at most 2 ms after their time.")
    heads = f"{'median':>8}{'95':>8}{'worst':>8}   "
    print(f"\n{'letters, ms':32}{'to the end of its frame':>24}   {'our own work':>24}\n{'':32}{heads}{heads}")
    for name, all in said["letters"].items():
        arrived = all.get("arrived_once_in_order")
        words = "" if arrived is None else "all arrived" if all_true(arrived) else "NOT ALL ARRIVED"
        for title, each in rows(name, all):
            missing = f", {each['not_drawn']} never drawn" if each["not_drawn"] else ""
            print(f"{title:32}{numbers(each, LETTER)}{numbers(each['own'], FRAME)}{words}{missing}")
            words = ""

    print(f"\n{'frames, ms':32}{'build':>24}   {'raster':>24}   {'from one to the next':>24}   later than empty: median, worst, at most {LATER} ms")
    for name, all in said["frames"].items():
        for i, (title, each) in enumerate(rows(name, all)):
            tries = [one for one in all["tries"] if i == 0 or one["is_quiet"]]
            print(f"{title:32}{numbers(each['build'], FRAME)}{numbers(each['raster'], FRAME)}{numbers(each['between'])}{later(tries)}")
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
