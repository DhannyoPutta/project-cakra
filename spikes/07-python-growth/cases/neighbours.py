"""Customers of the same city who joined in the same year could meet."""

import pandas as pd


def run(customers: pd.DataFrame):
    pairs = customers.merge(customers, on="city", suffixes=("", "_other"))
    pairs = pairs[(pairs["customer"] < pairs["customer_other"]) & (pairs["since"] == pairs["since_other"])]
    return pairs.groupby(["city", "since"], as_index=False).size()
