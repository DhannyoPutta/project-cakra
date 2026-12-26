"""Reads the screen of `cakrawala preflight --all`. If its layout changes, only this file changes.

    python reading.py       checks this file with made-up lines
"""

import re

GRADES = ["light", "medium", "heavy", "extreme"]


def screen(text):
    """{step: {"grade", "grade_open", "growth", "growth_open"}} for each line of the table.

    `grade` is None if the screen says that it does not know. `open` means "at least".
    `growth` is a tuple that grows with the growth, see `growth`, or None for unknown.
    """
    steps = {}
    for line in re.sub(r"\x1b\[[0-9;]*m", "", text).splitlines():
        row = re.match(r"^\s*(?:[^\w\s]\s*)?([a-z][a-z0-9_]*)\s{2,}(.*\[[^\[\]]+\])[\w\s]*$", line)
        if not row:
            continue
        name, rest = row.groups()
        cell = re.findall(r"\[([^\[\]]+)\]", rest)[-1]
        weight = re.search(r"\b(at least |over |more than )?(light|medium|heavy|extreme|not known)\b", rest.lower())
        if not weight or name in steps:
            raise ValueError(f"cannot read this line, repair reading.py: {line!r}")
        known = weight[2] != "not known"
        size, open_end = growth(cell)
        steps[name] = {"grade": weight[2] if known else None, "grade_open": bool(weight[1]),
                       "growth": size, "growth_open": open_end, "said": f"{weight[0]} [{cell}]"}
    return steps


def growth(cell):
    """("O(n log n)") -> ((0, 1, 1), False): exponential or not, power of n, power of log n."""
    text = cell.lower().replace("²", "^2").replace("³", "^3").replace("⁴", "^4").replace("⁵", "^5").replace("ⁿ", "^n")
    if re.search(r"unknown|not known|\?", text):
        return None, False
    open_end = bool(re.search(r"at least|or worse|worse than|more than|or more|>|≥", text))
    inside = re.search(r"o\((.*)\)", text)
    if not inside:
        raise ValueError(f"cannot read this growth, repair reading.py: {cell!r}")
    return max(term(t) for t in inside[1].split("+")), open_end


def term(text):
    if re.search(r"\^\s*[a-z]|!", text):
        return (1, 0, 0)
    logs = len(re.findall(r"log", text))
    text = re.sub(r"log\s*\(?\s*[a-z]\s*\)?", "", text)
    power = 0.0
    for letter, exponent in re.findall(r"([a-z])(?:\^\(?([\d.]+)\)?)?", text):
        power += float(exponent or 1)
    return (0, power, logs)


def test():
    old = "  ▲ daily     light      126   2        2.7 kB  37 kB  reading  2.1 times the work  [O(n log n)]\n" \
          "    forecast  not known  -     -        -       -      -        -                   [unknown]\n" \
          "  work       at least light  37 kB, for 2.7 kB of data, and 3 steps not known\n"
    read = screen(old)
    assert set(read) == {"daily", "forecast"}
    assert read["daily"]["grade"] == "light" and read["daily"]["growth"] == (0, 1, 1)
    assert read["forecast"]["grade"] is None and read["forecast"]["growth"] is None
    new = screen("    pairs  python  at least heavy  8,000  3  1 MB  9 GB  code  4 times the work  [at least O(n²)]\n")
    assert new["pairs"]["grade"] == "heavy" and new["pairs"]["grade_open"] and new["pairs"]["growth_open"]
    order = ["O(1)", "O(log n)", "O(n)", "O(n log n)", "O(n^1.5)", "O(n²)", "O(n² log n)", "O(n³)", "O(2ⁿ)"]
    sizes = [growth(o)[0] for o in order]
    assert sizes == sorted(sizes) and len(set(sizes)) == len(sizes)
    assert growth("O(n·m)")[0] == growth("O(n^2)")[0] and growth("O(n + m)")[0] == growth("O(n)")[0]
    print("reading.py works")


if __name__ == "__main__":
    test()
