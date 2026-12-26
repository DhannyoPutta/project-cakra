"""The balance after every payment, as a sheet."""

import numpy as np
import pandas as pd


def run(payments: pd.DataFrame, opening: float):
    balances = np.array([])
    balance = opening
    for amount in payments["amount"]:
        balance += amount
        balances = np.append(balances, round(balance, 2))
    sheet = payments[["booked_at", "description", "amount"]].copy()
    sheet["balance"] = balances
    return sheet
