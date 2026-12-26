"""Groups trips into areas by where they began."""

import polars as pl
from sklearn.cluster import AgglomerativeClustering


def run(trips: pl.DataFrame, areas: int):
    places = trips.select("lat", "lon").to_numpy()
    groups = AgglomerativeClustering(n_clusters=areas).fit_predict(places)
    return trips.with_columns(pl.Series("area", groups))
