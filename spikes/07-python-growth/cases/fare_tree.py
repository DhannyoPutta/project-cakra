"""Learns what makes a trip expensive."""

import pandas as pd
from sklearn.tree import DecisionTreeRegressor


def run(trips: pd.DataFrame):
    table = trips.assign(hour=trips["pickup_at"].dt.hour, weekday=trips["pickup_at"].dt.weekday)
    columns = ["km", "passengers", "lat", "lon", "hour", "weekday"]
    tree = DecisionTreeRegressor(max_depth=8, random_state=0).fit(table[columns], table["fare"])
    return pd.DataFrame({"what": columns, "matters": tree.feature_importances_})
