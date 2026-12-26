"""Counts the words of all reviews with the script we already had."""

import subprocess
from pathlib import Path

import polars as pl


def run(reviews: pl.DataFrame, counts: Path):
    text = "\n".join(reviews["text"])
    with open(counts, "w") as file:
        subprocess.run(["bash", "lib/words.sh"], input=text, text=True, stdout=file, check=True)
