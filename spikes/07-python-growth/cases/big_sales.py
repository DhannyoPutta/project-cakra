"""Which sales bring in 80% of the revenue?"""

import polars as pl


def run(sales: pl.DataFrame):
    sales = sales.with_columns((pl.col("quantity") * pl.col("price")).alias("value"))
    ranked = sales.sort("value", "customer", descending=[True, False])
    share = pl.col("value").cum_sum() / pl.col("value").sum()
    return ranked.with_columns(share.alias("share")).filter(pl.col("share") <= 0.8)
