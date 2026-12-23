"""Cleans the sales of one shop: `Rp 25.000` becomes 25000, and rows without an
amount or below the smallest amount are left out."""

import csv
import sys

source, least, rows, report = sys.argv[1:]

with open(source, newline="") as file:
    sales = list(csv.DictReader(file))

kept = []
for sale in sales:
    digits = "".join(c for c in sale["amount"] if c.isdigit())
    if digits and int(digits) >= int(least):
        kept.append({**sale, "amount": int(digits)})

with open(rows, "w", newline="") as file:
    writer = csv.DictWriter(file, ["date", "product", "amount"])
    writer.writeheader()
    writer.writerows(kept)

with open(report, "w", newline="") as file:
    csv.writer(file).writerows([["received", "kept"], [len(sales), len(kept)]])
