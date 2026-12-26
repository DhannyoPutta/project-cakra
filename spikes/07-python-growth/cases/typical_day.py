"""Sums up the sales in the way that the project file asks for."""

import importlib

import polars as pl


def run(sales: pl.DataFrame, package: str, how: str):
    method = getattr(importlib.import_module(package), how)
    values = (sales["quantity"] * sales["price"]).to_list()
    return str(method(values))
