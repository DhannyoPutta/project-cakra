"""What a trip costs per kilometre, minute and passenger."""

import polars as pl
from sklearn.linear_model import LinearRegression


def run(trips: pl.DataFrame):
    trips = trips.with_columns(
        ((pl.col("dropoff_at") - pl.col("pickup_at")).dt.total_seconds() / 60).alias("minutes"),
        pl.col("pickup_at").dt.hour().alias("hour"),
    )
    columns = ["km", "minutes", "passengers", "hour"]
    model = LinearRegression().fit(trips.select(columns).to_numpy(), trips["fare"].to_numpy())
    return pl.DataFrame({"what": [*columns, "start"], "costs": [*model.coef_, model.intercept_]})
