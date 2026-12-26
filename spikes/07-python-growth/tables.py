"""Makes the invented tables that the steps read. No real people, shops or places.

Every table grows with `rows`: more rows also means more customers, contacts and
places, as in real life. Shops, products, cities and weather stations stay the same.
"""

from datetime import datetime

import numpy as np
import polars as pl

START = datetime(2025, 1, 1)
FIRST = ["Ayu", "Bima", "Citra", "Dewi", "Eko", "Fitri", "Gilang", "Hana", "Indra", "Joko", "Kirana", "Lukman"]
LAST = ["Santosa", "Wijaya", "Lestari", "Pratama", "Utami", "Hidayat", "Kusuma", "Rahayu", "Nugroho", "Halim"]
WORDS = ("great slow delivery arrived broken lovely colour cheap strong smell taste good bad again never "
         "always friend gift box small large battery works stopped after two weeks would buy recommend "
         "price fair coffee mug handle lid leaks warm cold nice paper torn").split()
SHOPS = ["Harbour", "Station", "Market", "Airport", "Old Town", "Campus", "Hillside", "Riverside"]
MERCHANTS = ["SUPERMARKET 0231", "City Rail ticket", "Netstream monthly", "PHARMACY PLUS", "Rent transfer",
             "Corner Bakery", "Fuel stop 88", "Salary", "Bookshop online", "Water and power", "Cinema Orion",
             "Cash machine", "Gym membership", "Noodle house", "Phone top-up"]


def times(rng, rows, seconds):
    steps = rng.integers(1, 2 * seconds, rows)
    return (np.datetime64(START, "us") + np.cumsum(steps).astype("timedelta64[s]"))


def ids(letter, numbers):
    return pl.select(pl.lit(letter) + pl.Series(numbers).cast(pl.String).str.zfill(7)).to_series()


def sales(rng, rows):
    return {
        "sold_at": times(rng, rows, 40),
        "shop": rng.choice(SHOPS, rows),
        "product": ids("P", rng.integers(0, 200, rows)),
        "customer": ids("C", rng.integers(0, rows // 10 + 1, rows)),
        "quantity": rng.integers(1, 6, rows),
        "price": np.round(rng.gamma(2.0, 9.0, rows) + 1, 2),
    }


def customers(rng, rows):
    return {"customer": ids("C", rng.permutation(rows)), "city": ids("T", rng.integers(0, 30, rows)),
            "since": rng.integers(2005, 2026, rows)}


def trips(rng, rows):
    begin = times(rng, rows, 30)
    minutes = rng.gamma(2.5, 6.0, rows) + 2
    return {
        "driver": ids("D", rng.integers(0, 60, rows)),
        "pickup_at": begin,
        "dropoff_at": begin + (minutes * 60).astype("timedelta64[s]"),
        "lat": np.round(-6.2 + rng.normal(0, 0.05, rows), 6),
        "lon": np.round(106.8 + rng.normal(0, 0.05, rows), 6),
        "km": np.round(minutes * 0.42 + rng.normal(0, 0.4, rows) ** 2, 2),
        "passengers": rng.integers(1, 5, rows),
        "fare": np.round(3 + minutes * 0.8 + rng.normal(0, 1, rows) ** 2, 2),
        "tip": np.round(np.maximum(0, rng.normal(1, 1.5, rows)), 2),
    }


def stops(rng, rows):
    return {"stop": ids("S", np.arange(rows)), "lat": np.round(-6.2 + rng.normal(0, 0.06, rows), 6),
            "lon": np.round(106.8 + rng.normal(0, 0.06, rows), 6)}


def weather(rng, rows):
    hours = np.arange(rows)
    return {
        "measured_at": np.datetime64(START, "us") + hours.astype("timedelta64[h]"),
        "station": ids("W", hours % 40),
        "temperature": np.round(18 + 8 * np.sin(hours / 24 * 2 * np.pi) + rng.normal(0, 2, rows), 1),
        "rain_mm": np.round(np.maximum(0, rng.normal(-1, 2, rows)), 1),
        "wind": np.round(rng.gamma(2, 3, rows), 1),
    }


def payments(rng, rows):
    return {
        "booked_at": times(rng, rows, 900),
        "description": rng.choice(MERCHANTS, rows),
        "account": rng.choice(["daily", "savings", "shared"], rows),
        "amount": np.round(rng.normal(-20, 60, rows), 2),
    }


def invoices(rng, rows):
    return {"invoice": ids("I", np.arange(rows)), "sent_at": times(rng, rows, 900),
            "amount": np.round(rng.gamma(2, 80, rows), 2)}


def contacts(rng, rows):
    first, last = rng.choice(FIRST, rows), rng.choice(LAST, rows)
    number = rng.integers(0, 10 * rows, rows)
    return {"name": [f"{a} {b}" for a, b in zip(first, last)],
            "email": [f"{a}.{b}{n}@example.org".lower() for a, b, n in zip(first, last, number)],
            "city": ids("T", rng.integers(0, 30, rows))}


def reviews(rng, rows):
    texts = []
    for begin in range(0, rows, 50_000):
        some = min(50_000, rows - begin)
        words, length = rng.choice(WORDS, (some, 24)), rng.integers(6, 25, some)
        texts += [" ".join(w[:k]) + "!!  <br>" for w, k in zip(words, length)]
    return {"product": ids("P", rng.integers(0, 200, rows)), "stars": rng.integers(1, 6, rows),
            "text": texts}


def prices(rng, rows):
    return {"valid_from": times(rng, rows, 40), "price": np.round(rng.gamma(3, 4, rows) + 1, 2)}


def roads(rng, rows):
    places = max(3, rows // 4)
    return {"start": rng.integers(0, places, rows), "end": rng.integers(0, places, rows),
            "minutes": rng.integers(1, 60, rows)}


def categories(rng, rows):
    numbers = np.arange(rows)
    return {"id": numbers, "parent": [None] + [int(rng.integers(0, n)) for n in numbers[1:]],
            "name": ids("K", numbers)}


def bookings(rng, rows):
    return {"guest": ids("G", rng.integers(0, rows // 3 + 1, rows)),
            "arrives": np.datetime64("2025-01-01") + rng.integers(0, 365, rows).astype("timedelta64[D]"),
            "nights": rng.integers(1, 9, rows), "rate": np.round(rng.gamma(9, 9, rows), 2)}


def wishes(rng, rows):
    return {"item": ids("G", np.arange(rows)), "cost": rng.integers(500, 9000, rows), "joy": rng.integers(1, 100, rows)}


def links(rng, rows):
    pages = max(3, rows // 8)
    return {"page": rng.integers(0, pages, rows), "leads_to": rng.integers(0, pages, rows)}


def make(table, rows, seed=7):
    return pl.DataFrame(globals()[table](np.random.default_rng([seed, rows]), rows))


def write(table, rows, path, seed=7):
    frame = make(table, rows, seed)
    if str(path).endswith(".csv"):
        frame.write_csv(path, datetime_format="%Y-%m-%d %H:%M:%S")
    else:
        frame.write_parquet(path)
