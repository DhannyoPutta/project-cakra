"""One line per shop: revenue, best product, usual basket."""

import polars as pl


def run(sales: pl.DataFrame):
    lines = []
    for shop in sales["shop"].unique().sort():
        own = sales.filter(pl.col("shop") == shop)
        value = own["quantity"] * own["price"]
        best = own.group_by("product").agg(pl.col("quantity").sum()).sort("quantity", "product")
        lines.append({"shop": shop, "revenue": value.sum(), "basket": value.mean(), "best": best["product"][-1]})
    return pl.DataFrame(lines)
