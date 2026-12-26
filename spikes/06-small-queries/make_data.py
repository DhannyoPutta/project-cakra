"""Makes the files of the exam in data/, the same every time. Invented data, no real people.

    python3 -I make_data.py

Needs the DuckDB program 2.0.1, for the Parquet files.
"""

import csv, datetime as dt, json, math, os, random, subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.join(HERE, "data")
WORDS = ("bread milk soap tram ticket green garden window paper train coffee lemon market river table lamp small large "
         "summer winter often never late early fresh broken cheap quiet loud friendly slow quick empty full clean dirty "
         "again yesterday morning evening family neighbour kitchen street corner bicycle parcel letter package colour "
         "delivery refund friend service staff price quality size battery screen handle cover button wheel bottle").split()
TOWNS = ["Harborview", "Millbrook", "Eastfield", "Norden", "Lakeside", "Stonebridge", "Westmoor", "Pinehill", "Oldtown", "Riverton",
         "Fairmont", "Greenvale", "Ashford", "Kingsbay", "Southgate"]


def text(r, least, most):
    return " ".join(r.choices(WORDS, k=r.randint(least, most)))


def table(name, header, rows):
    with open(os.path.join(DATA, name), "w", newline="") as file:
        out = csv.writer(file, lineterminator="\n")
        out.writerow(header)
        out.writerows(rows)


def day(start, number):
    return (start + dt.timedelta(days=number)).isoformat()


def few_get_most(r, count):
    """A number below `count`, where the low ones are far more common."""
    return min(int(r.paretovariate(1.1)) - 1, count - 1) if r.random() < 0.6 else r.randrange(count)


def household():
    r = random.Random("household")
    shops = ["Corner Store", "Green Grocer", "City Rail", "Power & Light", "Book Nook", "Pharmacy One", "Cafe Luna", "Hardware Hall"]
    groups = ["food", "food", "travel", "home", "fun", "health", "fun", "home"]
    rows = []
    for n in range(260):
        k = r.randrange(8)
        rows.append([day(dt.date(2025, 1, 1), n), shops[k], groups[k], f"{r.lognormvariate(3, 0.8):.2f}", text(r, 0, 5)])
    table("expenses.csv", ["day", "shop", "category", "amount", "note"], rows)
    table("budget.csv", ["category", "monthly"], [["food", 400], ["travel", 120], ["home", 250], ["fun", 90], ["health", 60]])


def rates():
    r = random.Random("rates")
    rows, level = [], {"USD": 1.1, "GBP": 0.85, "JPY": 160.0, "CHF": 0.95, "SEK": 11.2, "IDR": 17500.0}
    for n in range(1500):
        if (dt.date(2020, 1, 1) + dt.timedelta(days=n)).weekday() < 5:
            for one in level:
                level[one] *= 1 + r.gauss(0, 0.004)
                rows.append([day(dt.date(2020, 1, 1), n), one, f"{level[one]:.5f}"])
    table("rates.csv", ["day", "currency", "rate"], rows)


def weather():
    r = random.Random("weather")
    stations = [[n, f"{TOWNS[n % 15]} {['North', 'South', 'Harbour', 'Airport'][n // 15]}", TOWNS[n % 15], r.randrange(2, 900)] for n in range(60)]
    table("stations.csv", ["station", "name", "town", "height"], stations)
    rows = []
    for station in range(12):
        for n in range(3650):
            warm = 11 + 9 * math.sin((n - 100) / 58.1) + r.gauss(0, 3) - station * 0.3
            rows.append([station, day(dt.date(2015, 1, 1), n), f"{warm:.1f}", f"{warm - abs(r.gauss(6, 2)):.1f}",
                         f"{max(0, r.gauss(-1, 5)):.1f}" if r.random() > 0.03 else "", r.randrange(360)])
    table("weather_days.csv", ["station", "day", "warmest", "coldest", "rain_mm", "wind_from"], rows)


def shop():
    r = random.Random("shop")
    kinds = ["garden", "kitchen", "toys", "sport", "office", "bath", "lights", "pets"]
    products = [[f"P{n:05}", f"{r.choice(WORDS)} {r.choice(WORDS)} {r.randrange(1, 90)}", r.choice(kinds), f"{r.lognormvariate(2.6, 0.9):.2f}",
                 r.randrange(0, 400)] for n in range(2400)]
    table("products.csv", ["sku", "title", "kind", "price", "in_stock"], products)
    customers = [[n, f"customer{n}@mail.example", r.choice(TOWNS), day(dt.date(2019, 1, 1), r.randrange(2200)), r.choice(["web", "app", "store", ""])]
                 for n in range(24000)]
    table("customers.csv", ["customer_id", "email", "town", "joined", "source"], customers)
    orders, lines = [], []
    for n in range(120000):
        when = dt.datetime(2023, 1, 1) + dt.timedelta(minutes=n * 8 + r.randrange(8))
        orders.append([n, few_get_most(r, 24000), when.isoformat(" "), r.choices(["sent", "returned", "waiting", "cancelled"], [90, 5, 3, 2])[0],
                       r.choice(["card", "transfer", "cash", "voucher"])])
        for line in range(r.choice([1, 1, 2, 3, 4, 6])):
            product = products[few_get_most(r, 2400)]
            lines.append([n, line + 1, product[0], r.choice([1, 1, 1, 2, 3, 12]), product[3], f"{r.choice([0, 0, 0, 0.1, 0.25]):.2f}"])
    table("orders.csv", ["order_id", "customer_id", "ordered_at", "state", "paid_with"], orders)
    table("order_lines.csv", ["order_id", "line", "sku", "pieces", "unit_price", "discount"], lines)
    table("returns.csv", ["order_id", "reason", "received"], [[one[0], text(r, 2, 12), one[2][:10]] for one in orders if one[3] == "returned"])


def reviews():
    r = random.Random("reviews")
    table("reviews.csv", ["review_id", "sku", "stars", "written", "body"],
          ([n, f"P{few_get_most(r, 2400):05}", r.choices([1, 2, 3, 4, 5], [9, 6, 12, 28, 45])[0], day(dt.date(2023, 1, 1), r.randrange(700)), text(r, 6, 70)]
           for n in range(45000)))


def receipts():
    """A wide export of an accounting program, with much that nobody needs."""
    r = random.Random("receipts")
    extra = [f"field_{n:02}" for n in range(16)]
    def rows():
        for n in range(170000):
            net = r.lognormvariate(3.5, 1.2)
            yield ([f"R-{2020 + n // 34000}-{n % 34000:06}", f"{1 + n % 28:02}.{1 + n // 1200 % 12:02}.{2020 + n // 34000}", r.choice(TOWNS), f"till {r.randrange(1, 30)}",
                    f"{net:.2f}".replace(".", ","), f"{net * 0.21:.2f}".replace(".", ","), text(r, 1, 4) + ", " + text(r, 1, 4), r.choice(["EUR", "EUR", "EUR", "USD"])]
                   + [r.choice(["", "", "0", "N/A", str(r.randrange(100000)), r.choice(WORDS)]) for _ in extra])
    table("receipts.csv", ["receipt", "date", "branch", "till", "net", "vat", "description", "currency", *extra], rows())


def survey():
    r = random.Random("survey")
    questions = [f"q{n:03}" for n in range(1, 121)]
    table("survey.csv", ["person", "town", "age", *questions],
          ([n, r.choice(TOWNS), r.randrange(16, 95)] + [r.choice([1, 2, 3, 4, 5, ""]) for _ in questions] for n in range(6000)))


def library():
    r = random.Random("library")
    books = [[n, f"The {r.choice(WORDS)} {r.choice(WORDS)}", f"{chr(65 + r.randrange(26))}. {r.choice(WORDS).title()}son", r.randrange(1950, 2025), text(r, 20, 90)] for n in range(9000)]
    table("books.csv", ["book", "title", "author", "year", "summary"], books)
    rows = []
    for n in range(60000):
        out = r.randrange(1000)
        rows.append([n, few_get_most(r, 9000), r.randrange(3000), day(dt.date(2022, 1, 1), out), day(dt.date(2022, 1, 1), out + r.randrange(1, 50)) if r.random() > 0.04 else ""])
    table("loans.csv", ["loan", "book", "member", "taken", "brought_back"], rows)


def bank():
    r = random.Random("bank")
    table("bank.csv", ["booked", "account", "other_side", "purpose", "amount"],
          ([day(dt.date(2021, 1, 1), n // 14), f"ACC{r.randrange(40):03}", f"{r.choice(WORDS).title()} {r.choice(['Ltd', 'GmbH', 'BV', 'Inc'])}",
            f"invoice {r.randrange(10**6)} {text(r, 1, 6)}", f"{r.gauss(-20, 300):.2f}"] for n in range(20000)))


def app():
    """What an app sends home: one JSON text for each event."""
    r = random.Random("app")
    def rows(count):
        for n in range(count):
            what = r.choices(["open", "search", "buy", "error"], [50, 30, 15, 5])[0]
            sent = {"device": {"system": r.choice(["android", "ios", "web"]), "version": f"{r.randrange(1, 9)}.{r.randrange(20)}"}, "session": f"{r.getrandbits(64):016x}"}
            if what == "search":
                sent["words"] = r.choices(WORDS, k=r.randint(1, 4))
            if what == "buy":
                sent["basket"] = [{"sku": f"P{r.randrange(2400):05}", "pieces": r.randrange(1, 4)} for _ in range(r.randint(1, 5))]
            yield [n, (dt.datetime(2025, 3, 1) + dt.timedelta(seconds=n * 9)).isoformat(" "), what, json.dumps(sent)]
    table("app_events.csv", ["event", "moment", "what", "payload"], rows(9000))
    table("app_all.csv", ["event", "moment", "what", "payload"], rows(220000))


PARQUET = {
    "customers_p": "SELECT * FROM read_csv('customers.csv')",
    "reviews_p": "SELECT * FROM read_csv('reviews.csv')",
    "app_p": "SELECT * FROM read_csv('app_all.csv')",
    "pantry": "SELECT i AS item, 'shelf ' || hash(i) % 12 AS shelf, (hash(i + 7) % 90)::INT AS pieces, DATE '2025-06-01' + (hash(i + 9) % 400)::INT AS best_before FROM range(1500) t(i)",
    "weather_hours": """SELECT (i % 60)::INT AS station, TIMESTAMP '2023-01-01' + to_hours(i // 60) AS moment,
        round(10 + 9 * sin(i // 60 / 1395.0) + hash(i) % 80 / 10.0, 1) AS degrees, (hash(i + 1) % 100)::INT AS humidity,
        CASE WHEN hash(i + 2) % 5 = 0 THEN hash(i + 3) % 90 / 10.0 ELSE 0 END AS rain FROM range(1000000) t(i)""",
    "bus_rides": """SELECT i AS ride, TIMESTAMP '2025-01-01' + to_seconds(i * 5 + (hash(i) % 5)::INT) AS started, (power(hash(i + 1) % 1000 / 1000.0, 3) * 90)::INT AS line,
        (hash(i + 2) % 700)::INT AS stop_from, (hash(i + 3) % 700)::INT AS stop_to, (hash(i + 4) % 3000 + 60)::INT AS seconds,
        ['day', 'single', 'month', 'student'][1 + (hash(i + 5) % 4)::INT] AS ticket, 'card' || hash(i + 6) % 160000 AS card FROM range(2200000) t(i)""",
    "stops": "SELECT i::INT AS stop, 'Stop ' || i AS name, (hash(i) % 12)::INT AS zone, hash(i + 1) % 20000 / 1000.0 AS x, hash(i + 2) % 20000 / 1000.0 AS y FROM range(700) t(i)",
    "plays": """SELECT TIMESTAMP '2025-02-01' + to_seconds(i * 2) AS moment, 'user' || (hash(i) % 50000) AS listener, (power(hash(i + 1) % 100000 / 100000.0, 6) * 30000)::INT AS song,
        (hash(i + 2) % 240)::INT AS seconds, hash(i + 3) % 5 = 0 AS skipped FROM range(1300000) t(i)""",
    "songs": "SELECT i::INT AS song, 'Song number ' || i AS title, 'Artist ' || (power(hash(i) % 1000 / 1000.0, 2) * 1800)::INT AS artist, ['pop', 'rock', 'jazz', 'folk', 'rap'][1 + (hash(i + 1) % 5)::INT] AS genre FROM range(30000) t(i)",
    "meter_readings": """SELECT (i % 2500)::INT AS meter, TIMESTAMP '2025-01-01' + to_minutes((i // 2500 * 15)::INT) AS moment, (hash(i) % 4000) / 1000.0 AS kwh,
        230 + (hash(i + 1) % 100 - 50.0) / 10 AS volt FROM range(9000000) t(i)""",
    "meters": "SELECT i::INT AS meter, ['flat', 'house', 'shop'][1 + (hash(i) % 3)::INT] AS building, 'T' || hash(i + 1) % 4 AS tariff FROM range(2500) t(i)",
}


def main():
    os.makedirs(DATA, exist_ok=True)
    for make in (household, rates, weather, shop, reviews, receipts, survey, library, bank, app):
        make()
    for name, sql in PARQUET.items():
        subprocess.run(["duckdb", "-no-agent", "-c", f"SET threads = 1; SET memory_limit = '2GB'; COPY ({sql}) TO '{name}.parquet' (FORMAT parquet)"],
                       cwd=DATA, check=True, stdout=subprocess.DEVNULL)


if __name__ == "__main__":
    main()
