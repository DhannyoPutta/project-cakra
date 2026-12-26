"""Finds every stretch of hours without rain and how long it was."""

import polars as pl


def run(weather: pl.DataFrame):
    rain = weather["rain_mm"].to_list()
    when = weather["measured_at"].to_list()
    spells = []
    i = 0
    while i < len(rain):
        if rain[i] > 0:
            i += 1
            continue
        j = i
        while j < len(rain) and rain[j] == 0:
            j += 1
        spells.append((when[i], j - i))
        i = j
    return pl.DataFrame(spells, schema=["begins", "hours"], orient="row")
