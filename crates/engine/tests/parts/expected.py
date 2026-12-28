# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy==2.6.0", "scikit-learn==1.10.0", "scipy==1.18.1", "pandas==3.1.2", "matplotlib==3.11.2"]
# ///
"""Makes `expected.json`: data, and what well-known packages say about it. The tests of the parts
compare our numbers with these. Run it with `uv run expected.py` after adding something."""

import json
from pathlib import Path

import numpy as np
import pandas as pd
from matplotlib import cbook
from scipy import stats
from sklearn import metrics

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

Path(__file__).with_name("expected.json").write_text(json.dumps(expected, indent=1) + "\n")
