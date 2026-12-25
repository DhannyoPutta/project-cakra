"""For each payment, how much was spent in the 24 hours up to it."""

import csv
from collections import deque
from datetime import timedelta
from pathlib import Path

import polars as pl


def run(payments: pl.DataFrame, sheet: Path):
    window = deque()
    total = 0.0
    with open(sheet, "w", newline="") as file:
        out = csv.writer(file)
        out.writerow(["booked_at", "spent_24h"])
        for when, amount in payments.select("booked_at", "amount").iter_rows():
            window.append((when, amount))
            total += amount
            while window[0][0] < when - timedelta(hours=24):
                total -= window.popleft()[1]
            out.writerow([when, round(total, 2)])
