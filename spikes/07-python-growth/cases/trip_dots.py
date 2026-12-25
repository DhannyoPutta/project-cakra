"""Draws where all trips began."""

from pathlib import Path

import matplotlib.pyplot as plt
import polars as pl


def run(trips: pl.DataFrame, picture: Path):
    figure, axes = plt.subplots(figsize=(7, 7))
    dots = axes.scatter(trips["lon"], trips["lat"], c=trips["fare"], s=2, alpha=0.4)
    figure.colorbar(dots, label="fare")
    axes.set_title("Where trips begin")
    figure.savefig(picture, dpi=150)
    plt.close(figure)
