"""Puts every payment into a category, by words in its description."""

import polars as pl

RULES = {
    "food": ["supermarket", "bakery", "noodle", "restaurant", "butcher"],
    "travel": ["rail", "fuel", "airline", "taxi", "parking"],
    "home": ["rent", "water", "power", "internet", "phone"],
    "health": ["pharmacy", "gym", "dentist"],
    "fun": ["cinema", "netstream", "bookshop", "concert"],
}


def run(payments: pl.DataFrame):
    found = []
    for payment in payments.iter_rows(named=True):
        text = payment["description"].lower()
        category = "other"
        for name, words in RULES.items():
            for word in words:
                if word in text:
                    category = name
        found.append(category)
    return payments.with_columns(pl.Series("category", found))
