"""Compares what the page of today shows (`page.json`) with what Flutter shows (`ours.json`)."""

import json
import re
import sys

page, ours = (json.load(open(name)) for name in sys.argv[1:3])
wrong = 0


def say(is_same, what, one="", other=""):
    global wrong
    wrong += not is_same
    print("same  " if is_same else "DIFFERS", what, "" if is_same else f"\n   page: {one}\n   ours: {other}")


def boxes(path):
    """The bars of the page are one path, with round corners."""
    found = re.findall(r"M([-\d.]+),([-\d.]+)h([-\d.]+)a([-\d.]+),.*?v([-\d.]+)a", path)
    return [[round(float(x) - float(r), 1), float(y), round(float(w) + 2 * float(r), 1), round(float(h) + 2 * float(r), 1)] for x, y, w, r, h in found]


def farthest(one, other):
    return max(abs(a - b) for a, b in zip(one, other))


say(page["title"] == ours["title"], "the title of the view", page["title"], ours["title"])
say(len(page["cards"]) == len(ours["cards"]), "number of cards")
for i, (one, other) in enumerate(zip(page["cards"], ours["cards"]), 1):
    said = [sorted(word["words"] for word in card["words"]) for card in (one, other)]
    say(said[0] == said[1], f"card {i}: {len(said[0])} words and numbers", set(said[0]) - set(said[1]), set(said[1]) - set(said[0]))
    say(one["tips"] == other["tips"], f"card {i}: what the pointer says at {len(one['tips'])} places", one["tips"][:3], other["tips"][:3])
    say(farthest(one["across"], other["across"]) <= 0.1, f"card {i}: lines across", one["across"], other["across"])
    for a, b in zip(one["paths"], other["paths"], strict=True):
        if a["is"] == "bars":
            a, b = boxes(a["d"]), b["boxes"]
            say(len(a) == len(b) and max(farthest(x, y) for x, y in zip(a, b)) <= 0.2, f"card {i}: {len(a)} bars", a, b)
        else:
            numbers = [[float(n) for n in re.findall(r"-?[\d.]+", path["d"])] for path in (a, b)]
            same = len(numbers[0]) == len(numbers[1])
            say(same and farthest(*numbers) <= 0.2, f"card {i}: a line with {len(numbers[0]) // 2} points", a["d"][:120], b["d"][:120])
    # Where each word stands, by its middle: the boxes of the two are measured differently.
    left = list(other["words"])
    worst = (0, "", 0, 0)
    for word in one["words"]:
        x, y, w, h = word["at"]
        near = [(abs(x + w / 2 - at[0] - at[2] / 2), abs(y + h / 2 - at[1] - at[3] / 2), n) for n, mine in enumerate(left) if mine["words"] == word["words"] for at in [mine["at"]]]
        if near:
            dx, dy, n = min(near, key=lambda one: one[0] + one[1])
            left.pop(n)
            worst = max(worst, (round(max(dx, dy), 1), word["words"], round(dx, 1), round(dy, 1)))
    print(f"       card {i}: the word farthest from its place is «{worst[1]}», {worst[2]} pixels across and {worst[3]} down. Card {one['at'][2:]} and {other['at'][2:]}")
print("wrong:", wrong)
