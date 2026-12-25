"""How far each bus stop is from the others, on average and at least."""

import numpy as np
import polars as pl


def run(stops: pl.DataFrame):
    lat = np.radians(stops["lat"].to_numpy())
    lon = np.radians(stops["lon"].to_numpy())
    a = (
        np.sin((lat[:, None] - lat) / 2) ** 2
        + np.cos(lat[:, None]) * np.cos(lat) * np.sin((lon[:, None] - lon) / 2) ** 2
    )
    km = 12742 * np.arcsin(np.sqrt(a))
    np.fill_diagonal(km, np.inf)
    nearest = km.min(axis=1)
    np.fill_diagonal(km, 0)
    return stops.with_columns(pl.Series("nearest", nearest), pl.Series("average", km.mean(axis=1)))
