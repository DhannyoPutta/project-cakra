"""Sales per hour, smoothed over a day."""

import polars as pl


def run(hourly: pl.DataFrame):
    return hourly.with_columns(
        pl.col("revenue").rolling_mean(24, min_samples=1).round(2).alias("smooth"),
        (pl.col("revenue") - pl.col("revenue").shift(24)).alias("against_yesterday"),
    )
