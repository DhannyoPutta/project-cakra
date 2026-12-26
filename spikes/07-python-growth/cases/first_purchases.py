"""The first purchase of every customer."""

import polars as pl


def run(sales: pl.DataFrame):
    seen = []
    first = []
    for sale in sales.iter_rows(named=True):
        if sale["customer"] not in seen:
            seen.append(sale["customer"])
            first.append(sale)
    return pl.DataFrame(first)
