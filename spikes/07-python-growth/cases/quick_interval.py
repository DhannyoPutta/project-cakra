"""The range in which the true average weight of a loaf lies."""


def run(average: float, spread: float, loaves: int):
    from scipy import stats

    reach = stats.t.ppf(0.975, loaves - 1) * spread / loaves**0.5
    return f"{average - reach:.1f} to {average + reach:.1f} gram"
