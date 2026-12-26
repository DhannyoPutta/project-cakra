"""What each sale would have cost at the list price of that moment."""

from bisect import bisect_right

import polars as pl


def run(sales: pl.DataFrame, prices: pl.DataFrame):
    since = prices["valid_from"].to_list()
    price = prices["price"].to_list()
    listed = []
    for when in sales["sold_at"]:
        place = bisect_right(since, when) - 1
        listed.append(price[place] if place >= 0 else None)
    return sales.with_columns(pl.Series("list_price", listed))
