"""The quickest way between any two places on the map."""

import polars as pl


def run(roads: pl.DataFrame):
    places = sorted(set(roads["start"]) | set(roads["end"]))
    number = {place: i for i, place in enumerate(places)}
    far = float("inf")
    time = [[0 if a == b else far for b in places] for a in places]
    for start, end, minutes in roads.iter_rows():
        a, b = number[start], number[end]
        time[a][b] = time[b][a] = min(time[a][b], minutes)
    for via in range(len(places)):
        for a in range(len(places)):
            for b in range(len(places)):
                if time[a][via] + time[via][b] < time[a][b]:
                    time[a][b] = time[a][via] + time[via][b]
    longest = [max(t for t in row if t < far) for row in time]
    return pl.DataFrame({"place": places, "farthest": longest})
