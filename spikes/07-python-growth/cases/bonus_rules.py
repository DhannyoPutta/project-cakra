"""Works out the bonus of each sale with the rules from the office."""

import polars as pl

COUNTED = {"min": min, "max": max, "round": round}


def run(sales: pl.DataFrame, rule: str):
    bonus = [
        eval(rule, {"__builtins__": COUNTED}, sale)
        for sale in sales.select("quantity", "price").iter_rows(named=True)
    ]
    return sales.with_columns(pl.Series("bonus", bonus, dtype=pl.Float64))
