"""Finds which pages of our site hang together through their links."""

import polars as pl


def run(links: pl.DataFrame):
    pairs = links.select("page", "leads_to").rows()
    group = {page: page for pair in pairs for page in pair}
    changed = True
    while changed:
        changed = False
        for one, other in pairs:
            lowest = min(group[one], group[other])
            if group[one] != lowest or group[other] != lowest:
                group[one] = group[other] = lowest
                changed = True
    return pl.DataFrame({"page": list(group), "group": list(group.values())})
