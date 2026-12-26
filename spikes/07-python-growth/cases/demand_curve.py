"""Fits how demand falls when the price goes up."""

import numpy as np
import polars as pl
from scipy.optimize import minimize


def run(sales: pl.DataFrame):
    price = sales["price"].to_numpy()
    sold = sales["quantity"].to_numpy()

    def miss(guess):
        top, slope, base = guess
        return ((top * np.exp(-slope * price) + base - sold) ** 2).mean()

    best = minimize(miss, [5.0, 0.1, 1.0], method="Nelder-Mead")
    return pl.DataFrame({"what": ["top", "slope", "base"], "value": best.x})
