"""Cleans the text of reviews and counts their words."""

import re

import polars as pl

TAGS = re.compile(r"<[^>]+>")
SIGNS = re.compile(r"[^\w\s']")


def tidy(text: str) -> str:
    text = TAGS.sub(" ", text.lower())
    text = SIGNS.sub(" ", text)
    return " ".join(text.split())


def run(reviews: pl.DataFrame):
    clean = reviews.with_columns(pl.col("text").map_elements(tidy, return_dtype=pl.String))
    return clean.with_columns(pl.col("text").str.split(" ").list.len().alias("words"))
