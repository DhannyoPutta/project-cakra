"""Names what is running low."""

import polars as pl


def run(stock: pl.DataFrame):
    low = stock.filter(pl.col("cups_left") < 10).sort("item")
    return "Please order " + " and ".join(low["item"])
