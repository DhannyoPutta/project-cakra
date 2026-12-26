"""The payments as a list with the newest at the top, numbered."""

import polars as pl


def run(payments: pl.DataFrame):
    lines = []
    for payment in payments.iter_rows():
        lines.insert(0, payment)
    return pl.DataFrame(lines, schema=payments.columns, orient="row").with_row_index("number", offset=1)
