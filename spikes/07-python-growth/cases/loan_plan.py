"""How a loan is paid back, month by month."""

import polars as pl


def run(amount: float, yearly_rate: float, months: int):
    rate = yearly_rate / 12
    payment = amount * rate / (1 - (1 + rate) ** -months)
    left = amount
    plan = []
    for month in range(1, months + 1):
        interest = left * rate
        left -= payment - interest
        plan.append((month, round(payment, 2), round(interest, 2), round(max(left, 0), 2)))
    return pl.DataFrame(plan, schema=["month", "payment", "interest", "left"], orient="row")
