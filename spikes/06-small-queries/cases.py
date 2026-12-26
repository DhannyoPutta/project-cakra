"""The queries of the exam. Each case is one project: step -> (SQL, inputs).

An input with a dot in it is a file of data/, and its table is named after the file. Any other input is an earlier step.
Whoever builds the weights must not see this file before the exam was run.
"""


def one(sql, *files):
    return {"answer": (sql, list(files))}


CASES = {
    # ---- Looking around, as agents do first ----
    "first rows of a small list": one("SELECT * FROM expenses LIMIT 10", "expenses.csv"),
    "first rows of a large csv": one("SELECT * FROM receipts LIMIT 20", "receipts.csv"),
    "how many orders": one("SELECT count(*) AS n FROM orders", "orders.csv"),
    "how many rides": one("SELECT count(*) AS n FROM bus_rides", "bus_rides.parquet"),
    "from when to when": one("SELECT min(moment) AS first, max(moment) AS last, count(*) AS n FROM weather_hours", "weather_hours.parquet"),
    "which kinds are there": one("SELECT DISTINCT what FROM app_events", "app_events.csv"),
    "what is empty": one("""SELECT count(*) AS n, count(*) FILTER (WHERE source IS NULL OR source = '') AS no_source,
        count(DISTINCT email) AS emails, count(DISTINCT town) AS towns FROM customers""", "customers.csv"),
    "last twenty bookings": one("SELECT * FROM bank ORDER BY booked DESC, amount LIMIT 20", "bank.csv"),
    # ---- Small tables, a few kB to about 1 MB ----
    "spent per category": one("""SELECT category, round(sum(amount), 2) AS spent, max(monthly) AS budget
        FROM expenses JOIN budget USING (category) GROUP BY category ORDER BY spent DESC""", "expenses.csv", "budget.csv"),
    "pantry soon bad": one("SELECT shelf, count(*) AS items, sum(pieces) AS pieces FROM pantry WHERE best_before < DATE '2025-07-01' GROUP BY shelf ORDER BY shelf", "pantry.parquet"),
    "rates side by side": one("""SELECT * FROM (SELECT day, currency, rate FROM rates)
        PIVOT (max(rate) FOR currency IN ('USD', 'GBP', 'JPY', 'CHF')) ORDER BY day""", "rates.csv"),
    "rate change to the day before": one("""SELECT day, currency, rate, rate / lag(rate) OVER (PARTITION BY currency ORDER BY day) - 1 AS change
        FROM rates""", "rates.csv"),
    "products by price": one("SELECT * FROM products ORDER BY price DESC", "products.csv"),
    "titles that look alike": one("""SELECT a.sku, b.sku AS other, a.title, b.title AS other_title FROM products a JOIN products b
        ON a.kind = b.kind AND a.sku < b.sku AND levenshtein(a.title, b.title) <= 2""", "products.csv"),
    "stock value": one("SELECT kind, sum(price * in_stock) AS value, median(price) AS usual FROM products GROUP BY kind", "products.csv"),
    "nearest stops": one("""SELECT a.stop, arg_min(b.stop, (a.x - b.x) ** 2 + (a.y - b.y) ** 2) AS nearest
        FROM stops a JOIN stops b ON a.stop <> b.stop GROUP BY a.stop""", "stops.parquet"),
    "wettest months": one("""SELECT s.town, date_trunc('month', d.day) AS month, sum(rain_mm) AS rain FROM weather_days d JOIN stations s USING (station)
        GROUP BY ALL ORDER BY rain DESC LIMIT 15""", "weather_days.csv", "stations.csv"),
    "week around each day": one("""SELECT station, day, warmest, avg(warmest) OVER (PARTITION BY station ORDER BY day ROWS BETWEEN 3 PRECEDING AND 3 FOLLOWING) AS smooth
        FROM weather_days ORDER BY station, day""", "weather_days.csv"),
    "survey answers by town": one("SELECT town, " + ", ".join(f"avg(q{n:03}) AS q{n:03}" for n in range(1, 31)) + " FROM survey GROUP BY town", "survey.csv"),
    "survey one question": one("SELECT q007, count(*) AS n FROM survey GROUP BY q007 ORDER BY q007", "survey.csv"),
    "survey as a long list": one("""SELECT person, question, answer FROM (UNPIVOT survey ON q001, q002, q003, q004, q005, q006, q007, q008, q009, q010
        INTO NAME question VALUE answer)""", "survey.csv"),
    "customers without names": one("SELECT sha256(email) AS who, town, joined, source FROM customers", "customers.csv"),
    "customers per town": one("SELECT town, count(*) AS n FROM customers_p GROUP BY town ORDER BY n DESC", "customers_p.parquet"),
    "customers in order": one("SELECT * FROM customers_p ORDER BY joined, email", "customers_p.parquet"),
    "words in reasons": one("""SELECT word, count(*) AS n FROM (SELECT unnest(string_split(reason, ' ')) AS word FROM returns)
        GROUP BY word ORDER BY n DESC LIMIT 25""", "returns.csv"),
    "account balance": one("SELECT account, booked, amount, sum(amount) OVER (PARTITION BY account ORDER BY booked, purpose) AS balance FROM bank", "bank.csv"),
    "invoice numbers": one("""SELECT booked, account, regexp_extract(purpose, 'invoice (\\d+)', 1) AS invoice, amount FROM bank
        WHERE amount < 0""", "bank.csv"),
    "app systems": one("""SELECT payload->>'$.device.system' AS system, what, count(*) AS n FROM app_events GROUP BY ALL ORDER BY n DESC""", "app_events.csv"),
    # ---- Some MB up to some tens of MB ----
    "orders of each month": one("""SELECT date_trunc('month', ordered_at) AS month, state, count(*) AS n FROM orders GROUP BY ALL ORDER BY month, state""", "orders.csv"),
    "orders with town": one("""SELECT o.*, c.town, c.source FROM orders o JOIN customers c USING (customer_id)""", "orders.csv", "customers.csv"),
    "sales by kind": one("""SELECT p.kind, year(o.ordered_at) AS year, round(sum(l.pieces * l.unit_price * (1 - l.discount)), 2) AS sales
        FROM order_lines l JOIN orders o USING (order_id) JOIN products p USING (sku) WHERE o.state = 'sent' GROUP BY ALL ORDER BY kind, year""",
        "order_lines.csv", "orders.csv", "products.csv"),
    "bought together": one("""SELECT a.sku, b.sku AS other, count(*) AS times FROM order_lines a JOIN order_lines b ON a.order_id = b.order_id AND a.sku < b.sku
        GROUP BY ALL HAVING count(*) > 20 ORDER BY times DESC LIMIT 50""", "order_lines.csv"),
    "customers who never ordered": one("SELECT customer_id, email FROM customers c WHERE NOT EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.customer_id)", "customers.csv", "orders.csv"),
    "all lines by amount": one("SELECT * FROM order_lines ORDER BY pieces * unit_price DESC, order_id, line", "order_lines.csv"),
    "latest order of each": one("SELECT * FROM orders QUALIFY row_number() OVER (PARTITION BY customer_id ORDER BY ordered_at DESC) = 1", "orders.csv"),
    "receipts made tidy": one("""SELECT receipt, date AS day, trim(lower(branch)) AS branch,
        replace(net::VARCHAR, ',', '.')::DECIMAL(12, 2) AS net, replace(vat::VARCHAR, ',', '.')::DECIMAL(12, 2) AS vat, nullif(field_03, 'N/A') AS field_03
        FROM receipts WHERE currency = 'EUR'""", "receipts.csv"),
    "one receipt": one("SELECT * FROM receipts WHERE receipt = 'R-2022-001234'", "receipts.csv"),
    "reviews about delivery": one("SELECT sku, avg(stars) AS stars, count(*) AS n FROM reviews WHERE body ILIKE '%delivery%late%' GROUP BY sku ORDER BY n DESC", "reviews.csv"),
    "length by stars": one("SELECT stars, avg(length(body)) AS letters, avg(len(string_split(body, ' '))) AS words FROM reviews_p GROUP BY stars", "reviews_p.parquet"),
    "reviews cleaned up": one("SELECT review_id, stars, regexp_replace(lower(body), '[aeiou]+', '_', 'g') AS body FROM reviews_p", "reviews_p.parquet"),
    "reviews put together": one("SELECT sku, string_agg(body, ' | ' ORDER BY written) AS bodies FROM reviews_p WHERE stars <= 2 GROUP BY sku", "reviews_p.parquet"),
    "words in reviews": one("SELECT word, count(*) AS n FROM (SELECT unnest(string_split(body, ' ')) AS word FROM reviews) GROUP BY word ORDER BY n DESC", "reviews.csv"),
    "who has a book too long": one("""SELECT b.title, l.member, date_diff('day', l.taken, coalesce(l.brought_back, DATE '2024-12-31')) AS days FROM loans l JOIN books b USING (book)
        WHERE date_diff('day', l.taken, coalesce(l.brought_back, DATE '2024-12-31')) > 40 ORDER BY days DESC, title""", "loans.csv", "books.csv"),
    "read by the same member": one("SELECT a.book, b.book AS other, count(*) AS n FROM loans a JOIN loans b ON a.member = b.member AND a.book < b.book GROUP BY ALL ORDER BY n DESC LIMIT 30", "loans.csv"),
    "baskets from json": one("""SELECT item->>'$.sku' AS sku, sum((item->>'$.pieces')::INT) AS pieces FROM
        (SELECT unnest(from_json(payload->'$.basket', '["JSON"]')) AS item FROM app_p WHERE what = 'buy') GROUP BY sku ORDER BY pieces DESC""", "app_p.parquet"),
    "events flat": one("""SELECT event, moment, what, payload->>'$.session' AS session, payload->>'$.device.system' AS system, payload->>'$.device.version' AS version
        FROM app_all""", "app_all.csv"),
    # ---- Through a result that was saved in between ----
    "good customers in two ways": {
        "per_customer": ("SELECT customer_id, count(*) AS orders, max(ordered_at) AS latest FROM orders WHERE state = 'sent' GROUP BY customer_id", ["orders.csv"]),
        "best": ("SELECT c.email, p.orders FROM per_customer p JOIN customers c USING (customer_id) ORDER BY p.orders DESC, c.email LIMIT 100", ["per_customer", "customers.csv"]),
        "spread": ("SELECT orders, count(*) AS customers FROM per_customer GROUP BY orders ORDER BY orders", ["per_customer"]),
    },
    "songs and listeners": {
        "listened": ("SELECT listener, song, count(*) AS times, sum(seconds) AS seconds FROM plays WHERE NOT skipped GROUP BY ALL", ["plays.parquet"]),
        "genres": ("SELECT s.genre, sum(l.seconds) / 3600.0 AS hours FROM listened l JOIN songs s USING (song) GROUP BY s.genre", ["listened", "songs.parquet"]),
        "fans": ("SELECT listener, max(times) AS most FROM listened GROUP BY listener HAVING max(times) >= 3", ["listened"]),
    },
    # ---- Larger ones, so that these do not get worse ----
    "rides per hour and line": one("SELECT line, hour(started) AS hour, count(*) AS rides, avg(seconds) AS seconds FROM bus_rides GROUP BY ALL ORDER BY line, hour", "bus_rides.parquet"),
    "rides between zones": one("""SELECT a.zone AS from_zone, b.zone AS to_zone, count(*) AS rides FROM bus_rides r JOIN stops a ON r.stop_from = a.stop
        JOIN stops b ON r.stop_to = b.stop GROUP BY ALL ORDER BY rides DESC""", "bus_rides.parquet", "stops.parquet"),
    "rides of a morning": one("SELECT * FROM bus_rides WHERE started BETWEEN TIMESTAMP '2025-02-03 06:00:00' AND TIMESTAMP '2025-02-03 10:00:00'", "bus_rides.parquet"),
    "next ride of a card": one("SELECT card, started, lead(started) OVER (PARTITION BY card ORDER BY started) - started AS pause FROM bus_rides", "bus_rides.parquet"),
    "plays in order": one("SELECT * FROM plays ORDER BY listener, moment", "plays.parquet"),
    "listeners per artist": one("SELECT s.artist, count(DISTINCT p.listener) AS listeners, count(*) AS plays FROM plays p JOIN songs s USING (song) GROUP BY s.artist ORDER BY plays DESC", "plays.parquet", "songs.parquet"),
    "used per tariff and day": one("SELECT m.tariff, r.moment::DATE AS day, sum(r.kwh) AS kwh FROM meter_readings r JOIN meters m USING (meter) GROUP BY ALL ORDER BY day, tariff", "meter_readings.parquet", "meters.parquet"),
    "highest reading of each meter": one("SELECT meter, max(kwh) AS highest, arg_max(moment, kwh) AS moment FROM meter_readings GROUP BY meter", "meter_readings.parquet"),
    "readings with a key": one("SELECT md5(meter || '-' || moment) AS key, kwh FROM meter_readings WHERE moment < TIMESTAMP '2025-01-08'", "meter_readings.parquet"),
}

# Which cases count as small. Written down here and not worked out from a measurement, so that no result can change it.
LARGE = {"rides per hour and line", "rides between zones", "rides of a morning", "next ride of a card", "plays in order", "listeners per artist",
         "used per tariff and day", "highest reading of each meter", "readings with a key", "songs and listeners"}
SMALL = [name for name in CASES if name not in LARGE]

# Not in the exam. For trying the script.
PRACTICE = {
    "practice larger parquet": one("SELECT humidity, count(*) AS n, avg(degrees) AS degrees FROM weather_hours GROUP BY humidity", "weather_hours.parquet"),
    "practice larger csv": one("SELECT till, count(*) AS n FROM receipts GROUP BY till", "receipts.csv"),
    "practice pivot": one("""SELECT * FROM (SELECT zone, x, stop % 3 AS part FROM stops) PIVOT (max(x) FOR part IN (0, 1)) ORDER BY zone""", "stops.parquet"),
    "practice unpivot": one("SELECT stop, which, place FROM (UNPIVOT stops ON x, y INTO NAME which VALUE place)", "stops.parquet"),
    "practice json": one("""SELECT part->>'$.a' AS a, count(*) AS n FROM (SELECT unnest(from_json('[{"a": ' || stop || '}]', '["JSON"]')) AS part FROM stops) GROUP BY a""", "stops.parquet"),
    "practice exists": one("SELECT song FROM songs s WHERE NOT EXISTS (SELECT 1 FROM stops t WHERE t.stop = s.song)", "songs.parquet", "stops.parquet"),
    "practice saved": {
        "middle": ("SELECT artist, genre, count(*) AS n FROM songs GROUP BY ALL", ["songs.parquet"]),
        "left_one": ("SELECT genre, sum(n) AS n FROM middle GROUP BY genre", ["middle"]),
        "right_one": ("SELECT artist, sum(n) AS n FROM middle GROUP BY artist ORDER BY n DESC", ["middle"]),
    },
    "practice join": one("SELECT genre, count(*) AS n FROM songs JOIN stops ON songs.song = stops.stop GROUP BY genre", "songs.parquet", "stops.parquet"),
    "practice csv": one("SELECT day, count(*) AS n FROM rates GROUP BY day", "rates.csv"),
}
