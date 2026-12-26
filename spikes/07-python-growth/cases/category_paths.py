"""The full path of each category, such as `Home / Kitchen / Mugs`."""

import polars as pl


def paths(rows, parent, before):
    found = []
    for row in rows:
        if row["parent"] == parent:
            path = f"{before} / {row['name']}" if before else row["name"]
            found.append({"id": row["id"], "path": path})
            found.extend(paths(rows, row["id"], path))
    return found


def run(categories: pl.DataFrame):
    return pl.DataFrame(paths(categories.to_dicts(), None, ""))
