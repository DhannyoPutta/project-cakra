"""Finds the payment that belongs to each invoice."""

import csv
from pathlib import Path


def run(invoices, payments, sheet: Path):
    with open(sheet, "w", newline="") as file:
        out = csv.writer(file)
        out.writerow(["invoice", "paid_at"])
        paid = payments.select("booked_at", "amount").to_dicts()
        for invoice in invoices.to_dicts():
            match = None
            for payment in paid:
                same = abs(payment["amount"] - invoice["amount"]) < 0.005
                if same and payment["booked_at"] >= invoice["sent_at"]:
                    match = match or payment["booked_at"]
            out.writerow([invoice["invoice"], match])
