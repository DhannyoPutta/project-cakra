"""Turns bookings into one row for every night."""

from datetime import timedelta

import polars as pl


def run(bookings: pl.DataFrame):
    nights = []
    for guest, arrives, count, rate in bookings.iter_rows():
        for n in range(count):
            day = arrives + timedelta(days=n)
            price = rate * (1.2 if day.weekday() in (4, 5) else 1.0)
            nights.append((guest, day, round(price, 2)))
    return pl.DataFrame(nights, schema=["guest", "night", "price"], orient="row")
