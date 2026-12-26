"""Bus stops with no other stop close by."""

import polars as pl
from lib.places import nearest


def run(stops: pl.DataFrame, metres: int):
    points = list(stops.select("lat", "lon").iter_rows())
    away = [nearest(point, points) for point in points]
    return stops.with_columns(pl.Series("away", away)).filter(pl.col("away") > metres)
