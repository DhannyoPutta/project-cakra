"""Rain and wind per station."""

import polars as pl


def run(weather: pl.LazyFrame):
    return (
        weather.filter(pl.col("temperature") > 0)
        .group_by("station")
        .agg(
            pl.col("rain_mm").sum().alias("rain"),
            pl.col("wind").max().alias("strongest"),
            pl.len().alias("hours"),
        )
        .collect()
    )
