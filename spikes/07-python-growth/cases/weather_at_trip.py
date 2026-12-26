"""The weather at the start of every trip."""

import pandas as pd


def run(trips: pd.DataFrame, weather: pd.DataFrame):
    trips = trips.sort_values("pickup_at")
    weather = weather.sort_values("measured_at")
    return pd.merge_asof(trips, weather, left_on="pickup_at", right_on="measured_at")
