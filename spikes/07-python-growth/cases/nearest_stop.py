"""The nearest bus stop for each trip."""

import numpy as np
import polars as pl
from scipy.spatial import cKDTree


def run(trips: pl.DataFrame, stops: pl.DataFrame):
    tree = cKDTree(stops.select("lat", "lon").to_numpy())
    distance, which = tree.query(trips.select("lat", "lon").to_numpy())
    return trips.with_columns(
        pl.Series("stop", stops["stop"].to_numpy()[which]),
        pl.Series("metres", np.round(distance * 111_000)),
    )
