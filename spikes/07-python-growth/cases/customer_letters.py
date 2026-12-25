"""The favourite product and the total of each customer, for a letter."""

import polars as pl


def run(sales: pl.DataFrame):
    letters = []
    for customer in sales["customer"].unique():
        own = sales.filter(pl.col("customer") == customer)
        letters.append({
            "customer": customer,
            "favourite": own["product"].mode().sort()[0],
            "total": (own["quantity"] * own["price"]).sum(),
        })
    return pl.DataFrame(letters)
