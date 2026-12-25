"""Adds the weekday to a short list of invoices."""


def run(invoices):
    import pandas as pd

    table = pd.DataFrame(invoices.to_dict(as_series=False))
    table["weekday"] = table["sent_at"].dt.day_name()
    table["weekend"] = table["weekday"].isin(["Saturday", "Sunday"])
    return table
