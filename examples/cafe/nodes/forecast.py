"""Predicts the coming days: each gets the average of the same weekday so far."""

from datetime import timedelta

import polars as pl


def run(daily: pl.DataFrame, days: int):
    weekday = pl.col("date").dt.weekday()
    usual = daily.group_by(weekday.alias("weekday")).agg(pl.col("cups").mean().round(1))

    last = daily["date"].max()
    coming = pl.DataFrame({"date": [last + timedelta(days=n + 1) for n in range(days)]})
    cups = (
        coming.with_columns(weekday.alias("weekday"))
        .join(usual, on="weekday")
        .select("date", "cups")
        .sort("date")
    )
    busiest = cups.sort("cups", "date", descending=[True, False])["date"][0]
    return {"cups": cups, "busiest": busiest}
