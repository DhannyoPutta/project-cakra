"""How many days usually pass between two purchases of the same customer."""

from collections import defaultdict

import polars as pl


def run(sales: pl.DataFrame):
    visits = defaultdict(list)
    for customer, day in sales.select("customer", "sold_at").iter_rows():
        visits[customer].append(day)

    rhythm = []
    for customer, days in visits.items():
        gaps = []
        for before, after in zip(days, days[1:]):
            gaps.append((after - before).total_seconds() / 86400)
        if gaps:
            rhythm.append({"customer": customer, "days": sum(gaps) / len(gaps)})
    return pl.DataFrame(rhythm)
