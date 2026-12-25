"""How likely is it that the savings last until the end? Plays it many times."""

import random


def run(start: float, monthly: float, months: int, tries: int):
    dice = random.Random(11)
    lasted = 0
    for _ in range(tries):
        money = start
        for _ in range(months):
            money = money * (1 + dice.gauss(0.004, 0.03)) - monthly
            if money <= 0:
                break
        else:
            lasted += 1
    return f"{lasted / tries:.1%}"
