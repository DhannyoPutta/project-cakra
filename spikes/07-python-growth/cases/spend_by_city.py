"""Revenue per city, with the city from the list of customers."""

import pandas as pd


def run(sales: pd.DataFrame, customers: pd.DataFrame):
    sales["value"] = sales["quantity"] * sales["price"]
    joined = sales.merge(customers, on="customer", how="left")
    return joined.groupby("city", as_index=False)["value"].sum()
