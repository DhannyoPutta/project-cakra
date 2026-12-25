"""Marks each hour that was the warmest so far."""

import polars as pl


def run(weather: pl.DataFrame):
    warm = weather["temperature"].to_list()
    record = [i == 0 or warm[i] > max(warm[:i]) for i in range(len(warm))]
    return weather.with_columns(pl.Series("record", record))
