"""The ten trips that earned most per kilometre."""

import heapq

import polars as pl


def run(trips: pl.DataFrame):
    rows = trips.iter_rows(named=True)
    best = heapq.nlargest(10, rows, key=lambda t: (t["fare"] + t["tip"]) / max(t["km"], 0.5))
    return pl.DataFrame(best)
