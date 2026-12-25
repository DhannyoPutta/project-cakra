"""The shortest round trip over three bus stops that is at least a kilometre long."""

import polars as pl


def run(stops: pl.DataFrame):
    points = list(stops.iter_rows())

    def km(a, b):
        return (((a[1] - b[1]) * 111.2) ** 2 + ((a[2] - b[2]) * 110.5) ** 2) ** 0.5

    best = None
    for i in range(len(points)):
        for j in range(i + 1, len(points)):
            for k in range(j + 1, len(points)):
                way = km(points[i], points[j]) + km(points[j], points[k]) + km(points[k], points[i])
                if way >= 1 and (best is None or way < best[0]):
                    best = (way, points[i][0], points[j][0], points[k][0])
    return pl.DataFrame([best], schema=["km", "one", "two", "three"], orient="row")
