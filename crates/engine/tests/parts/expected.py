# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy==2.6.0", "scikit-learn==1.10.0", "scipy==1.18.1"]
# ///
"""Makes `expected.json`: data, and what well-known packages say about it. The tests of the parts
compare our numbers with these. Run it with `uv run expected.py` after adding something."""

import json
from pathlib import Path

import numpy as np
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

Path(__file__).with_name("expected.json").write_text(json.dumps(expected, indent=1) + "\n")
