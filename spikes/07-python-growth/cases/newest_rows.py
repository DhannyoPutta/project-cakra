"""The newest sales as a small text table for the morning mail."""

import polars as pl


def run(sales: pl.LazyFrame, lines: int):
    newest = sales.tail(lines).collect()
    widths = []
    for name in newest.columns:
        longest = len(name)
        for value in newest[name]:
            longest = max(longest, len(str(value)))
        widths.append(longest)
    text = [" | ".join(n.ljust(w) for n, w in zip(newest.columns, widths))]
    for row in newest.iter_rows():
        text.append(" | ".join(str(v).ljust(w) for v, w in zip(row, widths)))
    return "\n".join(text) + "\n"
