# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy==2.6.0", "scikit-learn==1.10.0", "scipy==1.18.1", "pandas==3.1.2", "matplotlib==3.11.2", "contourpy==1.4.0", "statsmodels==0.15.0"]
# ///
"""Makes `expected.json`: data, and what well-known packages say about it. The tests of the parts
compare our numbers with these. Run it with `uv run expected.py` after adding something."""

import json
import warnings
from pathlib import Path

import contourpy
import numpy as np
import pandas as pd
from matplotlib import cbook
from matplotlib import pyplot as plt
from scipy import signal, stats
from scipy.cluster import hierarchy
from sklearn import metrics, tree
from sklearn.calibration import calibration_curve
from statsmodels.tsa.seasonal import seasonal_decompose

random = np.random.default_rng(7)
expected = {}


def add(name, columns, **says):
    """`columns` is the table that a part reads, and `says` what the package gives for it."""
    plain = lambda one: one.tolist() if isinstance(one, np.ndarray) else one
    expected[name] = {
        "columns": {key: plain(column) for key, column in columns.items()},
        "says": {key: plain(value) for key, value in says.items()},
    }


minutes = np.round(random.gamma(3.0, 1.5, 300), 2)
counts, edges = np.histogram(minutes, bins=12)
add("histogram", {"minutes": minutes}, counts=counts, edges=edges, median=float(np.median(minutes)))

# Every value is an edge, where dividing can end just beside it.
tenths = np.round(np.arange(0, 100) % 11 * 0.1, 1)
counts, edges = np.histogram(tenths, bins=10)
add("histogram_on_edges", {"n": tenths}, counts=counts, edges=edges, median=float(np.median(tenths)))

drinks = np.array(["Coffee", "Tea", "Cake"])
truth = random.choice(drinks, 400, p=[0.5, 0.2, 0.3])
guess = np.where(random.random(400) < 0.8, truth, random.choice(drinks, 400))
add(
    "confusion_matrix",
    {"drink": truth, "guess": guess},
    names=sorted(drinks.tolist()),
    counts=metrics.confusion_matrix(truth, guess),
    row=metrics.confusion_matrix(truth, guess, normalize="true"),
    column=metrics.confusion_matrix(truth, guess, normalize="pred"),
    all=metrics.confusion_matrix(truth, guess, normalize="all"),
    right=float(metrics.accuracy_score(truth, guess)),
)

days = ["Mon", "Tue", "Wed", "Thu"]
sales = pd.DataFrame({
    "day": random.choice(days, 300),
    "drink": random.choice(["Coffee", "Tea", "Cake"], 300),
    "n": random.integers(0, 8, 300),
    "cups": np.round(random.gamma(4.0, 2.0, 300), 1),
})
taken = {"sum": "sum", "average": "mean", "median": "median", "smallest": "min", "largest": "max"}
by_day = sales.groupby(["drink", "day"])["cups"]
listed = lambda table, order: {name: table.loc[name].reindex(order).tolist() for name in table.index.levels[0]}
ranked = sales.groupby("drink")["cups"].sum().sort_values(ascending=False)
add(
    "groups",
    {name: sales[name].tolist() for name in sales},
    days=days,
    **{ours: listed(by_day.agg(theirs), days) for ours, theirs in taken.items()},
    over_n=listed(sales.groupby(["drink", "n"])["cups"].mean(), range(8)),
    ranked=ranked.index.tolist(),
    ranked_sums=ranked.tolist(),
)

x = np.round(random.uniform(-3, 30, 80), 2)
y = np.round(236 - 3.9 * x + random.normal(0, 15, 80), 2)
line = stats.linregress(x, y)
add("trend", {"x": x, "y": y}, slope=float(line.slope), intercept=float(line.intercept))

waits = {day: np.round(random.lognormal(1.2, 0.5, 60) + i, 2) for i, day in enumerate(days)}
boxes = [cbook.boxplot_stats(waits[day])[0] for day in days]
add(
    "box_plot",
    {"day": np.repeat(days, 60), "minutes": np.concatenate(list(waits.values()))},
    boxes=[
        {
            "ends": [float(one[key]) for key in ("whislo", "q1", "med", "q3", "whishi")],
            "far": sorted(one["fliers"].tolist()),
        }
        for one in boxes
    ],
)

# With two digits, many have the same score.
came = random.random(300) < 0.4
score = np.round(np.clip(random.normal(np.where(came, 0.6, 0.4), 0.2), 0, 1), 2)
alarms, found, _ = metrics.roc_curve(came, score, drop_intermediate=False)
add(
    "roc_curve",
    {"came": np.where(came, "yes", "no"), "score": score},
    false_alarms=alarms,
    found=found,
    area=float(metrics.roc_auc_score(came, score)),
)

precision, found, _ = metrics.precision_recall_curve(came, score)
add(
    "precision_recall_curve",
    {"came": np.where(came, "yes", "no"), "score": score},
    # From the highest limit to the lowest. The last one of scikit-learn stands for no limit at all.
    precision=precision[:-1][::-1],
    found=found[:-1][::-1],
    average=float(metrics.average_precision_score(came, score)),
)

# With two digits, many are exactly on an edge between two parts.
sure = np.round(random.random(400), 2)
happened = random.random(400) < sure**1.3
came_true, said = calibration_curve(happened, sure, n_bins=10, strategy="uniform")
add("calibration_curve", {"came": np.where(happened, "yes", "no"), "sure": sure}, came_true=came_true, said=said)

real = np.round(random.uniform(100, 260, 150), 1)
guessed = np.round(real * 0.95 + 9 + random.normal(0, 13, 150), 1)
off = guessed - real
add(
    "regression",
    {"cups": real, "guess": guessed},
    off=float(metrics.mean_absolute_error(real, guessed)),
    r2=float(metrics.r2_score(real, guessed)),
    mean=float(off.mean()),
    nine_of_ten=float(np.quantile(np.abs(off), 0.9)),
)

second = np.where(random.random(400) < 0.6, truth, random.choice(drinks, 400))
judged = lambda guesses, **how: [
    float(metrics.accuracy_score(truth, guesses)),
    *(float(one(truth, guesses, **how)) for one in (metrics.precision_score, metrics.recall_score, metrics.f1_score)),
]
yes_or_no = {"labels": ["Tea"], "average": "macro"}
add(
    "model_comparison",
    {"drink": truth, "new": guess, "old": second},
    all_classes=[judged(one, average="macro") for one in (guess, second)],
    tea=[judged(one, **yes_or_no) for one in (guess, second)],
)

base = random.normal(0, 1, 70)
together = pd.DataFrame({
    "cups": np.round(base * 40 + 200),
    "guests": np.round(base * 9 + random.normal(0, 4, 70) + 60),
    "minutes": np.round(random.gamma(3.0, 1.5, 70), 1),
    "rain": np.round(-base + random.normal(0, 1.5, 70), 2),
})
together.loc[::9, "guests"] = np.nan
together.loc[::11, "rain"] = np.nan
add(
    "correlation_matrix",
    {name: [None if np.isnan(one) else float(one) for one in together[name]] for name in together},
    straight=together.corr().to_numpy(),
    ranks=together.corr(method="spearman").to_numpy(),
)

warm = np.round(random.normal(18, 5, 800), 1)
sold = np.round(warm * -3 + random.normal(200, 20, 800))
hexagons = plt.hexbin(warm, sold, gridsize=(24, 6), mincnt=1)
found = sorted([*map(float, at), int(rows)] for at, rows in zip(hexagons.get_offsets(), hexagons.get_array()))
add("hexbin_plot", {"warm": warm, "sold": sold}, hexagons=found)

# Some drinks were not sold on some days. pandas leaves these places empty, and they count as 0.
sold = sales[["drink", "cups"]].assign(day=random.integers(1, 40, 300)).head(90)
wide = sold.pivot_table(index="day", columns="drink", values="cups", aggfunc="sum")
add(
    "area_chart",
    {name: sold[name].tolist() for name in ("day", "drink", "cups")},
    sums={drink: wide[drink].fillna(0).tolist() for drink in wide},
    missing=int(wide.isna().sum().sum()),
)


def curve(numbers, smooth=1.0):
    """Scott's rule is the usual one of scipy, and `smooth` widens it."""
    usual = stats.gaussian_kde(numbers)
    return stats.gaussian_kde(numbers, bw_method=usual.factor * smooth)


for name, rows in {"density_plot": 150, "density_many": 1500}.items():
    waits = {"Mon": random.gamma(6.0, 0.7, rows), "Sun": random.normal(7.0, 1.2, rows // 3)}
    waits = {day: np.round(np.abs(one), 3) for day, one in waits.items()}
    at = np.arange(0.5, 11, 0.5)
    add(
        name,
        {"day": np.repeat(list(waits), [len(one) for one in waits.values()]), "minutes": np.concatenate(list(waits.values()))},
        at=at,
        usual={day: curve(one)(at).tolist() for day, one in waits.items()},
        half={day: curve(one, 0.5)(at).tolist() for day, one in waits.items()},
        # How many are really from half below to half above a place.
        in_range={day: [float(np.mean(np.abs(one - place) <= 0.5)) for place in at] for day, one in waits.items()},
    )

waits = {day: np.round(random.lognormal(1.2, 0.5, 40) + i, 2) for i, day in enumerate(days[:3])}
shapes = {day: curve(one)(np.linspace(one.min(), one.max(), 101)) for day, one in waits.items()}
add(
    "violin_plot",
    {"day": np.repeat(days[:3], 40), "minutes": np.concatenate(list(waits.values()))},
    days=[
        {
            "ends": [float(np.quantile(one, at)) for at in (0, 0.25, 0.5, 0.75, 1)],
            "wide": (shapes[day] / shapes[day].max()).tolist(),
        }
        for day, one in waits.items()
    ],
)

# With one digit, many are the same.
waits = np.round(random.gamma(3.0, 1.5, 130), 1)
shares = stats.ecdf(waits).cdf
percents = [1, 5, 10, 20, 25, 50, 75, 90, 95, 99]
add(
    "ecdf_plot",
    {"minutes": waits},
    places=shares.quantiles,
    shares=shares.probabilities,
    percents=percents,
    within=[float(np.quantile(waits, one / 100, method="inverted_cdf")) for one in percents],
)

sold = pd.DataFrame({
    "shop": random.choice(["Harbour", "Market", "Airport"], 200, p=[0.5, 0.3, 0.2]),
    "day": random.choice(["Weekday", "Weekend"], 200),
    "cups": np.round(random.gamma(4.0, 2.0, 200), 1),
})
first = lambda name: list(dict.fromkeys(sold[name]))
crossed = {
    ours: pd.pivot_table(sold, index="shop", columns="day", values="cups", aggfunc=taken[ours], margins=True, margins_name="All")
    for ours in ("sum", "average", "median")
}
add(
    "pivot",
    {name: sold[name].tolist() for name in sold},
    **{ours: listed_rows for ours, table in crossed.items()
       for listed_rows in [{shop: table.loc[shop].reindex([*first("day"), "All"]).tolist() for shop in table.index}]},
)

visits = pd.DataFrame({
    "minutes": np.round(random.gamma(3.0, 1.5, 250), 2),
    "guests": random.integers(1, 40, 250),
    "shop": random.choice(["Harbour", "Market", "Airport", "Kiosk"], 250, p=[0.4, 0.3, 0.2, 0.1]),
}).astype({"guests": float})
for name, share in {"minutes": 0.1, "shop": 0.3}.items():
    visits[name] = visits[name].mask(random.random(250) < share)
often = visits["shop"].value_counts()
add(
    "profile",
    {name: [None if pd.isna(one) else one for one in visits[name]] for name in visits},
    median=visits[["minutes", "guests"]].median().to_dict(),
    empty=visits.isna().sum().to_dict(),
    counts=np.histogram(visits["minutes"].dropna(), bins=14)[0],
    words=f"{visits['shop'].nunique()} words, most: {often.index[0]}",
)

# Every small sample, and some large ones.
free = [*range(1, 252), 300, 500, 999, 1000, 10_000, 1_000_000, 49_999_999]
add("student", {"free": free}, free=free, t=[float(stats.t.ppf(0.975, one)) for one in free])

sold = {day: np.round(random.gamma(9.0, 20.0, rows), 1) for day, rows in {"Mon": 2, "Tue": 3, "Wed": 26, "Sun": 260}.items()}
ranges = {day: stats.t.interval(0.95, len(one) - 1, loc=one.mean(), scale=stats.sem(one)) for day, one in sold.items()}
add(
    "error_bar_plot",
    {"day": np.repeat(list(sold), [len(one) for one in sold.values()]), "cups": np.concatenate(list(sold.values()))},
    days={day: [float(one.mean()), *map(float, ranges[day])] for day, one in sold.items()},
)


def together(value, low, high):
    """What several estimates say together, each counted by its inverse variance (a fixed effect)."""
    usual = stats.norm.ppf(0.975)
    middle, weights = np.average(value, weights=(2 * usual / (high - low)) ** 2, returned=True)
    return np.array([middle, *stats.norm.interval(0.95, loc=middle, scale=weights**-0.5)])


value, error = np.round(random.normal(4, 5, 9), 1), random.uniform(1, 6, 9)
low, high = np.round(value - 1.96 * error, 2), np.round(value + 1.96 * error, 2)
shops = [f"Shop {i}" for i in range(9)]
add("forest_plot", {"s": shops, "n": value, "a": low, "b": high}, overall=together(value, low, high))
value, low, high = (np.round(np.exp(one / 10), 4) for one in (value, low, high))
add(
    "forest_plot_ratio",
    {"s": shops, "n": value, "a": low, "b": high},
    overall=np.exp(together(*map(np.log, (value, low, high)))),
)

# With whole months, several leave at the same time, and some are only watched until then.
stays, groups = [], {}
for card, usual in {"With a card": 30, "Without": 14}.items():
    leaves, watched = np.ceil(random.exponential(usual, 60)), random.integers(3, 25, 60).astype(float)
    left = leaves <= watched
    months = np.minimum(leaves, watched)
    # The last one leaves too, so nobody is left in this group.
    if card == "Without":
        left[months == months.max()] = True
    stays.append(pd.DataFrame({"card": card, "months": months, "left": np.where(left, "yes", "no")}))
    share = stats.ecdf(stats.CensoredData.right_censored(months, ~left)).sf
    with np.errstate(all="ignore"), warnings.catch_warnings():
        warnings.simplefilter("ignore")
        band = share.confidence_interval(0.95, method="linear")
    each = zip(share.quantiles, share.probabilities, band.low.probabilities, band.high.probabilities)
    groups[card] = [[None if np.isnan(one) else float(one) for one in row] for row in each]
stays = pd.concat(stays)
add("kaplan_meier_curve", {name: stays[name].tolist() for name in stays}, groups=groups)

# The parts of D58. Each has its own random numbers, so that none changes those of another one.
own = np.random.default_rng(58)


def of_normal(values, sure=0.95):
    """The normal curve through both quarters, at the middle of the share of each row, (i - 0.5) / n.
    Where chance alone takes the row in this place is the beta distribution of an order statistic."""
    values = np.sort(values)
    n, place = len(values), np.arange(1, len(values) + 1)
    first, last = np.percentile(values, [25, 75])
    wide, middle = (last - first) / (2 * stats.norm.ppf(0.75)), (first + last) / 2
    shares = [(place - 0.5) / n, *(stats.beta.ppf(one, place, n + 1 - place) for one in ((1 - sure) / 2, (1 + sure) / 2))]
    return [middle + wide * stats.norm.ppf(share) for share in shares]


waits = np.round(np.concatenate([own.normal(5, 1.2, 110), 6 + own.exponential(2.5, 10)]), 2)
curve, low, high = of_normal(waits)
add("q_q_plot", {"minutes": waits}, sorted=np.sort(waits), curve=curve, low=low, high=high)
shares = [1e-300, 1e-20, 1e-9, 0.001, 0.02425, 0.07, 0.3, 0.5, 0.61, 0.925, 0.99, 1 - 1e-9]
places = [[1, 1], [1, 2], [2, 2], [1, 30], [17, 30], [30, 30], [3, 5000], [2500, 5000], [1, 50_000_000], [10_000_000, 50_000_000]]
add(
    "normal",
    {"share": shares},
    at=stats.norm.ppf(shares),
    places=places,
    low=[float(stats.norm.ppf(stats.beta.ppf(0.025, i, n + 1 - i))) for i, n in places],
)

# An average in the middle of a whole period, with half of both ends if that is even, and then the
# average of what is left at each place of a period, less the average of all of these.
for period in (7, 12):
    place = np.arange(60)
    sold = np.round(100 + 0.8 * place + 20 * np.sin(2 * np.pi * place / period) + own.normal(0, 4, 60), 1)
    parts = seasonal_decompose(sold, model="additive", period=period, two_sided=True)
    plain = lambda all: [None if np.isnan(one) else float(one) for one in all]
    says = {"trend": plain(parts.trend), "season": plain(parts.seasonal), "left": plain(parts.resid)}
    add(f"seasonal_decomposition_{period}", {"x": place, "n": sold}, **says)

# As far as the lines between the rows go, without bringing the columns to one scale. A group of one
# row has 0.
middles = {"Every day": (20, 3), "Now and then": (9, 7), "Big orders": (5, 11)}
near = {name: own.normal(middle, 2.2, (15, 2)) for name, middle in middles.items()} | {"Alone": np.array([[0.0, 0.0]])}
each = np.round(np.concatenate(list(near.values())), 2)
group = np.repeat(list(near), [len(one) for one in near.values()])
fits = metrics.silhouette_samples(each, group)
says = {"all": float(fits.mean()), "groups": {name: sorted(fits[group == name].tolist(), reverse=True) for name in near}}
add("silhouette_plot", {"group": group.tolist(), "visits": each[:, 0], "spend": each[:, 1]}, **says)

# As `shap.plots.beeswarm` colours the points: from the 5th percentile to the 95th, or if both are the
# same from the 1st to the 99th, or else from the lowest to the highest. The strongest average is on top.
rows = []
for name, much in {"rain": 2, "heat": 9, "is_weekend": 6}.items():
    value = (own.random(60) < 0.03).astype(float) if name == "is_weekend" else np.round(own.normal(10, 4, 60), 2)
    adds = np.round(-much * (value - value.mean()) + own.normal(0, 1, 60), 3)
    rows += [(name, float(one), float(add_)) for one, add_ in zip(value, adds)]
reasons = pd.DataFrame(rows, columns=["feature", "value", "adds"])


def strength(value):
    for ends in ((5, 95), (1, 99), (0, 100)):
        low, high = np.percentile(value, ends)
        if low != high:
            break
    return np.clip((value - low) / (high - low), 0, 1).tolist()


by_name = {name: part for name, part in reasons.groupby("feature")}
order = sorted(by_name, key=lambda name: -by_name[name]["adds"].abs().mean())
says = {name: sorted(zip(part["adds"].tolist(), strength(part["value"]), part["value"].tolist())) for name, part in by_name.items()}
add("shap_beeswarm_plot", {name: reasons[name].tolist() for name in reasons}, order=order, points=says)

# The power of each pitch in windows of 128 numbers, each less its average, in decibels under the
# loudest one. One window begins every 5 numbers. Every 20th one is enough to compare.
second = np.arange(1200) / 500
level = np.round(np.sin(2 * np.pi * (60 + 30 * second) * second) + 0.3 * np.sin(2 * np.pi * 200 * second) + own.normal(0, 0.05, 1200), 4)
pitch, middle, power = signal.spectrogram(level, 500, window="hann", nperseg=128, noverlap=128 - 5, detrend="constant", scaling="density", mode="psd")
quieter = 10 * np.log10(power.max() / power[:, ::20])
add("spectrogram", {"second": second, "level": level}, pitch=pitch, middle=middle, quieter=np.round(quieter, 6))

# How long the lines of a height are, and how large the ground is that is higher. A line is straight
# from side to side of a cell. Where two hills meet in one, the average of its corners decides.
east, north = np.linspace(2, 8, 13), np.linspace(-1, 3, 9)
wide, high = np.meshgrid(east, north)
height = np.round(6 * np.exp(-((wide - 6) ** 2 + (high - 2) ** 2) / 3) + 4 * np.sin(3 * wide) * np.cos(2 * high), 3)
hills = contourpy.contour_generator(wide, high, height, fill_type="OuterOffset", line_type="Separate")


def ground(level):
    around = lambda ring: 0.5 * abs(np.dot(ring[:-1, 0], ring[1:, 1]) - np.dot(ring[1:, 0], ring[:-1, 1]))
    # The first ring is the outer edge, and the others are holes in it.
    return sum(
        (around(points[start:end]) if i == 0 else -around(points[start:end]))
        for points, offsets in zip(*hills.filled(level, 1e9))
        for i, (start, end) in enumerate(zip(offsets, offsets[1:]))
    )


levels = [float(one) for one in range(-2, 9, 2)]
long = [float(sum(np.hypot(*np.diff(line, axis=0).T).sum() for line in hills.lines(level))) for level in levels]
columns = {"east": wide.ravel(), "north": high.ravel(), "height": height.ravel()}
add("contour_plot", columns, levels=levels, long=long, ground=[float(ground(level)) for level in levels])


# More rows than arrows have room: averages in 20 × 12 boxes of the same size, those with rows only.
x, y = random.uniform(-3, 5, 450), random.uniform(0, 100, 450)
a, b = random.normal(1, 2, 450), random.normal(-1, 2, 450)
boxes = stats.binned_statistic_2d(x, y, [a, b], bins=[20, 12])
own = [(i, j) for i in range(20) for j in range(12) if not np.isnan(boxes.statistic[0][i][j])]
middles = [(edge[1:] + edge[:-1]) / 2 for edge in (boxes.x_edge, boxes.y_edge)]
add(
    "quiver_plot",
    {"x": x, "y": y, "a": a, "b": b},
    across=[float(middles[0][i]) for i, _ in own],
    up_at=[float(middles[1][j]) for _, j in own],
    right=[float(boxes.statistic[0][one]) for one in own],
    up=[float(boxes.statistic[1][one]) for one in own],
)

coffees = pd.DataFrame(np.round(random.normal([1900, 7.7, 6.0], [150, 0.5, 0.6], (25, 3)), 2), columns=["height", "acidity", "body"])
brazil = pd.DataFrame(np.round(random.normal([1080, 6.0, 7.5], [130, 0.5, 0.6], (24, 3)), 2), columns=coffees.columns)
coffees = pd.concat([coffees.assign(country="Ethiopia"), brazil.assign(country="Brazil")])
medians = coffees.groupby("country").median()
spread = coffees[medians.columns].max() - coffees[medians.columns].min()
add(
    "parallel_coordinates",
    {name: coffees[name].tolist() for name in coffees},
    # A table in the test has its columns by the alphabet.
    medians=medians[sorted(medians)].T.to_dict("list"),
    differs=(medians.diff().abs().iloc[1] / spread).idxmax(),
)

names = ["Yirgacheffe", "Sidamo", "Kenya AA", "Huila", "Tarrazu", "Antigua", "Santos", "Cerrado", "Sumatra", "Java"]
kinds = np.array([[8.6, 8.3, 5.2, 250.0], [7.0, 5.6, 6.4, 560.0], [4.0, 3.0, 8.4, 740.0]])[[0, 0, 0, 1, 1, 1, 1, 1, 2, 2]]
taste = np.round(kinds + random.normal(0, [0.55, 0.55, 0.55, 40], (10, 4)), 2)
# Each column with an average of 0 and a spread of 1, with the whole number of rows below (ddof=0).
joins = hierarchy.linkage(stats.zscore(taste), "ward")
label = hierarchy.fcluster(joins, 3, "maxclust")
add(
    "dendrogram",
    {"bean": names, **{f"taste{i}": taste[:, i] for i in range(4)}},
    at=joins[:, 2],
    order=[names[i] for i in hierarchy.leaves_list(joins)],
    groups=[[names[i] for i in np.flatnonzero(label == one)] for one in sorted(set(label))],
)

waits, card, visits = random.gamma(4, 1.4, 600), random.random(600) < 0.45, random.poisson(4, 600)
back = random.random(600) < 1 / (1 + np.exp(-(2.1 - 0.62 * (waits - 3.2) + 1.5 * card + 0.12 * (visits - 4))))
asked = np.c_[waits, card, visits]
model = tree.DecisionTreeClassifier(max_depth=3, min_samples_leaf=20, random_state=0).fit(asked, back)
own = model.tree_
parent, level = [None] * own.node_count, [0] * own.node_count
for i in range(own.node_count):
    for child in (own.children_left[i], own.children_right[i]):
        if child >= 0:
            parent[child], level[child] = i, level[i] + 1
upper = sorted((i for i in range(own.node_count) if level[i] <= 2), key=lambda i: level[i])
add(
    "decision_tree",
    {
        "node": list(range(own.node_count)),
        "parent": parent,
        "asks": [f"{['waits', 'card', 'visits'][own.feature[i]]} <= {own.threshold[i]:.2f}" if own.children_left[i] >= 0 else None for i in range(own.node_count)],
        "says": [["gone", "back"][int(one.argmax())] for one in own.value[:, 0]],
        "rows": own.n_node_samples,
        "sure": own.value[:, 0].max(axis=1),
    },
    rows=[int(own.n_node_samples[i]) for i in upper],
    levels=[level[i] for i in upper],
    hidden=own.node_count - len(upper),
    right=float(model.score(asked, back)),
)

# Two groups with many links inside, and one that knows both.
team = lambda first, many: [(f"p{first + i}", f"p{first + j}") for i in range(many) for j in range(i + 1, many) if random.random() < 0.6]
pairs = team(0, 7) + team(7, 6) + [("p0", "p13"), ("p1", "p13"), ("p7", "p13"), ("p13", "p8")]
links = [(one, other, int(random.integers(1, 15))) for one, other in pairs]
ends = pd.DataFrame(links + [(other, one, n) for one, other, n in links], columns=["who", "with", "n"])
known = ends.groupby("who").agg(strong=("n", "sum"), many=("with", "nunique")).reset_index()
known = known.sort_values(["strong", "who"], ascending=[False, True])
add(
    "network_graph",
    {"a": [one for one, _, _ in links], "b": [other for _, other, _ in links], "n": [n for _, _, n in links]},
    names=known["who"].tolist(),
    weights=known["strong"].tolist(),
    links=known["many"].tolist(),
    all=len(links),
    sum=sum(n for _, _, n in links),
)

begin, end = random.uniform(0, 700, (30, 2)), random.uniform(0, 700, (30, 2))
long = np.hypot(*(end - begin).T) * 1.55
add(
    "image_measurements",
    {"a": begin[:, 0], "b": begin[:, 1], "c": end[:, 0], "d": end[:, 1]},
    lengths=np.sort(long)[::-1],
    median=float(np.median(long)),
)

Path(__file__).with_name("expected.json").write_text(json.dumps(expected, indent=1) + "\n")
