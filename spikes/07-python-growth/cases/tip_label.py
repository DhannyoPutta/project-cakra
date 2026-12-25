"""Labels each trip by how generous the tip was."""

import pandas as pd


def label(trip):
    share = trip["tip"] / trip["fare"] if trip["fare"] else 0
    if trip["passengers"] > 2:
        share *= 1.1
    if share == 0:
        return "none"
    return "small" if share < 0.1 else "good" if share < 0.2 else "generous"


def run(trips: pd.DataFrame):
    trips["tipping"] = trips.apply(label, axis=1)
    return trips[["driver", "pickup_at", "fare", "tip", "tipping"]]
