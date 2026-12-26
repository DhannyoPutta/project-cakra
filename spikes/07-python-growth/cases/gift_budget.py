"""Which gifts bring the most joy for the money that is there?"""

import polars as pl


def run(wishes: pl.DataFrame, budget: int):
    best = [0] * (budget + 1)
    for cost, joy in wishes.select("cost", "joy").iter_rows():
        for money in range(budget, cost - 1, -1):
            with_it = best[money - cost] + joy
            if with_it > best[money]:
                best[money] = with_it
    return f"{best[budget]}"
