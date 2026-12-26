"""How important each page of our site is, from the links between them."""

import numpy as np
import polars as pl


def run(links: pl.DataFrame, close_enough: float):
    pages = int(max(links["page"].max(), links["leads_to"].max())) + 1
    start, end = links["page"].to_numpy(), links["leads_to"].to_numpy()
    out = np.maximum(np.bincount(start, minlength=pages), 1)
    rank = np.full(pages, 1 / pages)
    change = 1.0
    while change > close_enough:
        new = 0.15 / pages + 0.85 * np.bincount(end, rank[start] / out[start], minlength=pages)
        new += (1 - new.sum()) / pages
        change = np.abs(new - rank).sum()
        rank = new
    return pl.DataFrame({"page": np.arange(pages), "rank": rank})
