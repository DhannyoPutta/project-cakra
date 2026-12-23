"""Draws the past and the predicted days in one picture."""

from pathlib import Path

import matplotlib.pyplot as plt
import polars as pl


def run(daily: pl.DataFrame, forecast: pl.DataFrame, busiest: str, picture: Path):
    figure, axes = plt.subplots(figsize=(9, 4), layout="constrained")
    axes.plot(daily["date"], daily["cups"], label="sold")
    axes.plot(forecast["date"], forecast["cups"], label="predicted", linestyle="--")
    axes.set_title(f"Cups per day. Busiest day to come: {busiest}")
    axes.legend()
    figure.savefig(picture)
