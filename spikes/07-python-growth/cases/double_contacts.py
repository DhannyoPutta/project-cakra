"""Contacts that were probably typed in twice."""

from difflib import SequenceMatcher

import polars as pl


def run(contacts: pl.DataFrame, alike: float):
    people = contacts.to_dicts()
    pairs = []
    for i, one in enumerate(people):
        for other in people[i + 1 :]:
            score = SequenceMatcher(None, one["email"], other["email"]).ratio()
            if score >= alike:
                pairs.append((one["email"], other["email"], round(score, 3)))
    return pl.DataFrame(pairs, schema=["one", "other", "score"], orient="row")
