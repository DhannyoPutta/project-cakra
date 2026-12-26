"""Fills the time between two readings, so that there is one for every minute."""

from datetime import timedelta

import polars as pl


def run(payments: pl.DataFrame):
    rows = payments.select("booked_at", "amount").rows()
    filled = []
    for (when, amount), (following, _) in zip(rows, rows[1:]):
        while when < following:
            filled.append((when, amount))
            when += timedelta(minutes=1)
    return pl.DataFrame(filled, schema=["minute", "amount"], orient="row")
