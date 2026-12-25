"""Tries which presents fit the budget and bring the most joy."""

from itertools import combinations

import polars as pl


def run(wishes: pl.DataFrame, budget: int):
    rows = wishes.to_dicts()
    best, joy = (), 0
    for count in range(len(rows) + 1):
        for some in combinations(rows, count):
            if sum(r["cost"] for r in some) <= budget:
                happy = sum(r["joy"] for r in some)
                if happy > joy:
                    best, joy = some, happy
    return pl.DataFrame({"item": [r["item"] for r in best]}, schema={"item": pl.String})
