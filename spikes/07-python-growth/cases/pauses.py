"""The longest pause of each driver between two trips."""

import polars as pl


def run(trips: pl.DataFrame):
    rows = sorted(
        trips.select("driver", "pickup_at", "dropoff_at").to_dicts(),
        key=lambda t: (t["driver"], t["pickup_at"]),
    )
    longest = {}
    for before, after in zip(rows, rows[1:]):
        if before["driver"] == after["driver"]:
            pause = (after["pickup_at"] - before["dropoff_at"]).total_seconds() / 60
            longest[after["driver"]] = max(pause, longest.get(after["driver"], 0))
    return pl.DataFrame({"driver": list(longest), "minutes": list(longest.values())})
