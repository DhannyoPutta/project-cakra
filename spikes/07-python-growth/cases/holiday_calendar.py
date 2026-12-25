"""A calendar of one year, with weekends and the days the shop is closed."""

from datetime import date, timedelta

import polars as pl

CLOSED = {(1, 1), (5, 1), (8, 17), (12, 25)}


def run(year: int):
    days = []
    day = date(year, 1, 1)
    while day.year == year:
        reason = None
        if (day.month, day.day) in CLOSED:
            reason = "holiday"
        elif day.weekday() >= 5:
            reason = "weekend"
        days.append({"day": day, "week": day.isocalendar().week, "closed": reason})
        day += timedelta(days=1)
    return pl.DataFrame(days)
