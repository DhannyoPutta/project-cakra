"""A smooth curve through the measured temperatures, and how sure it is."""

import numpy as np
import polars as pl
from sklearn.gaussian_process import GaussianProcessRegressor
from sklearn.gaussian_process.kernels import RBF, WhiteKernel


def run(weather: pl.DataFrame):
    hours = np.arange(weather.height, dtype=float).reshape(-1, 1)
    model = GaussianProcessRegressor(RBF(6.0) + WhiteKernel(1.0), optimizer=None, normalize_y=True)
    model.fit(hours, weather["temperature"].to_numpy())
    coming = np.arange(weather.height, weather.height + 24, dtype=float).reshape(-1, 1)
    middle, spread = model.predict(coming, return_std=True)
    return pl.DataFrame({"hour": coming[:, 0], "temperature": middle, "spread": spread})
