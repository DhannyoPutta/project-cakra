"""A blind test set. Written by somebody who did not see how the score works."""

HF = "https://huggingface.co/datasets/"
# Where each file comes from. The `.json.gz` becomes a table
# in `fetch.py`. `generated` is made by `fetch.py` itself, the same every time.
FILES = {
    "reviews.parquet": HF + "stanfordnlp/imdb/resolve/main/plain_text/train-00000-of-00001.parquet",
    "articles.parquet": HF + "wikimedia/wikipedia/resolve/main/20231101.is/train-00000-of-00001.parquet",
    "questions.parquet": HF + "nyu-mll/glue/resolve/main/qqp/train-00000-of-00001.parquet",
    "flights.parquet": "https://raw.githubusercontent.com/vega/vega-datasets/main/data/flights-3m.parquet",
    "airports.csv": "https://davidmegginson.github.io/ourairports-data/airports.csv",
    "air.csv": HF + "dmariaa70/METRAQ-Air-Quality/resolve/main/metraq_aq-2002.csv",
    "retail.csv": HF + "aarav912/online-retail/resolve/main/online_retail.csv",
    "github.parquet": "https://data.gharchive.org/2015-06-01-15.json.gz",
    "clicks.parquet": "generated",
    "products.csv": "generated",
    "access.csv": "generated",
    "sensors.parquet": "generated",
}

# A flow is a list of steps: name, SQL and what it reads. An input is a file or
# an earlier step.
FLOWS = {
    # Mostly sorting.
    "dearest products": [
        ("x", "SELECT product_id, title, price FROM products ORDER BY price DESC, product_id LIMIT 20", {"products": "products.csv"}),
    ],
    "machine readings smoothed": [
        ("x", "SELECT machine, read_at, s07, median(s07) OVER (PARTITION BY machine ORDER BY read_at ROWS BETWEEN 59 PRECEDING AND CURRENT ROW) AS smooth FROM sensors", {"sensors": "sensors.parquet"}),
    ],
    "newest clicks": [
        ("x", "SELECT * FROM clicks ORDER BY clicked_at DESC LIMIT 200", {"clicks": "clicks.parquet"}),
    ],
    "usual and worst delay per route": [
        ("x", "SELECT origin, destination, quantile_cont(delay, 0.5) AS usual, quantile_cont(delay, 0.95) AS worst, count(*) AS n FROM flights GROUP BY ALL HAVING count(*) >= 30", {"flights": "flights.parquet"}),
    ],
    "articles from long to short": [
        ("x", "SELECT title, url, text FROM articles ORDER BY length(text) DESC, title", {"articles": "articles.parquet"}),
    ],
    "all machine readings by heat": [
        ("x", "SELECT * FROM sensors ORDER BY s12 DESC, machine", {"sensors": "sensors.parquet"}),
    ],
    "median time on a product page": [
        ("typical", "SELECT product_id, median(seconds) AS typical, count(*) AS n FROM clicks WHERE event = 'view' GROUP BY 1", {"clicks": "clicks.parquet"}),
        ("x", "SELECT title, brand, typical, n FROM typical JOIN products USING (product_id) WHERE n > 100 ORDER BY typical DESC, n DESC", {"typical": "typical", "products": "products.csv"}),
    ],
    "visits of every shopper": [
        ("gaps", "SELECT *, clicked_at - lag(clicked_at) OVER (PARTITION BY user_id ORDER BY clicked_at) AS gap FROM clicks", {"clicks": "clicks.parquet"}),
        ("visits", "SELECT user_id, count(*) FILTER (gap IS NULL OR gap > INTERVAL 30 MINUTE) AS visits, count(DISTINCT product_id) AS products, sum(seconds) AS seconds FROM gaps GROUP BY 1", {"gaps": "gaps"}),
        ("x", "SELECT visits, count(*) AS shoppers, avg(products) AS products, avg(seconds) AS seconds FROM visits GROUP BY 1 ORDER BY 1", {"visits": "visits"}),
    ],

    # Heavy work on texts.
    "projects for learning": [
        ("x", "SELECT regexp_replace(lower(repo), '^[^/]+/', '') AS project, count(DISTINCT actor) AS people, count(DISTINCT type) AS kinds, min(created_at) AS first, count(*) AS n FROM github WHERE regexp_matches(lower(repo || ' ' || actor), 'awesome|tutorial|example|course|learn') GROUP BY 1 ORDER BY n DESC", {"github": "github.parquet"}),
    ],
    "websites of airports": [
        ("x", "SELECT regexp_extract(home_link, '^https?://(?:www\\.)?([^/:]+)', 1) AS site, count(*) AS n FROM airports WHERE home_link IS NOT NULL GROUP BY 1 ORDER BY n DESC LIMIT 50", {"airports": "airports.csv"}),
    ],
    "commits in the push events": [
        ("pushes", "SELECT repo, actor, unnest(json_extract(payload, '$.commits[*]')) AS commit FROM github WHERE type = 'PushEvent'", {"github": "github.parquet"}),
        ("x", "SELECT lower(split_part(trim(commit->>'$.message'), ' ', 1)) AS verb, count(*) AS n, count(DISTINCT commit->>'$.author.name') AS people FROM pushes GROUP BY 1 ORDER BY n DESC LIMIT 100", {"pushes": "pushes"}),
    ],
    "words of good and bad reviews": [
        ("clean", "SELECT md5(text) AS review, label, trim(regexp_replace(regexp_replace(lower(text), '<[^>]+>', ' ', 'g'), '[^a-z]+', ' ', 'g')) AS words FROM reviews", {"reviews": "reviews.parquet"}),
        ("split", "SELECT review, label, unnest(string_split(words, ' ')) AS word FROM clean", {"clean": "clean"}),
        ("x", "SELECT word, count(DISTINCT review) FILTER (label = 1) AS good, count(DISTINCT review) FILTER (label = 0) AS bad FROM split GROUP BY 1 HAVING good + bad >= 20 ORDER BY abs(good - bad) DESC", {"split": "split"}),
    ],
    "same question asked twice": [
        ("x", "SELECT label, avg(levenshtein(lower(question1), lower(question2))) AS edits, avg(jaro_winkler_similarity(question1, question2)) AS alike, avg(jaccard(question1, question2)) AS letters FROM questions GROUP BY 1", {"questions": "questions.parquet"}),
    ],
    "products with nearly the same name": [
        ("x", "SELECT a.product_id AS one, b.product_id AS other, a.title AS title, b.title AS twin FROM products a JOIN products b ON a.brand = b.brand AND a.product_id < b.product_id WHERE damerau_levenshtein(a.title, b.title) <= 6", {"products": "products.csv"}),
    ],
    "errors per page in the server log": [
        ("lines", "SELECT server, regexp_extract(line, '\"(?:GET|POST|HEAD) ([^ ?\"]+)', 1) AS page, regexp_extract(line, '\" (\\d{3}) ', 1) AS status, regexp_extract(line, '\" \\d{3} (\\d+)', 1)::BIGINT AS bytes, line ILIKE '%bot%' AS robot FROM access", {"access": "access.csv"}),
        ("x", "SELECT split_part(page, '/', 2) AS part, status, robot, count(*) AS n, sum(bytes) AS bytes FROM lines GROUP BY ALL ORDER BY n DESC", {"lines": "lines"}),
    ],
    "words of the encyclopedia": [
        ("words", "SELECT id, unnest(regexp_extract_all(lower(text), '\\p{L}{3,}')) AS word FROM articles", {"articles": "articles.parquet"}),
        ("x", "SELECT word, count(*) AS n, count(DISTINCT id) AS articles FROM words GROUP BY 1 HAVING count(*) > 5 ORDER BY n DESC", {"words": "words"}),
    ],

    # Plain reading, filters, joins and groups.
    "flights leaving every airport": [
        ("x", "SELECT origin, count(*) AS n, avg(distance) AS far FROM flights GROUP BY 1 ORDER BY n DESC", {"flights": "flights.parquet"}),
    ],
    "late flights per month": [
        ("x", "SELECT month(date) AS month, count(*) AS n, avg(delay) AS delay FROM flights WHERE delay > 15 GROUP BY 1 ORDER BY 1", {"flights": "flights.parquet"}),
    ],
    "products wanted by the same shoppers": [
        ("wanted", "SELECT DISTINCT user_id, product_id FROM clicks WHERE event <> 'view' AND user_id >= 500", {"clicks": "clicks.parquet"}),
        ("x", "SELECT a.product_id AS one, b.product_id AS other, count(*) AS shoppers FROM wanted a JOIN wanted b ON a.user_id = b.user_id AND a.product_id < b.product_id GROUP BY ALL HAVING count(*) >= 5", {"wanted": "wanted"}),
    ],
    "mean of the first thirty sensors": [
        ("x", "SELECT machine, avg(COLUMNS('s[0-2]\\d')) FROM sensors GROUP BY machine", {"sensors": "sensors.parquet"}),
    ],
    "traffic smoke against ozone": [
        ("smoke", "SELECT sensor_id, entry_date, value AS no2 FROM air WHERE magnitude_name = 'NO2' AND is_interpolated = 0", {"air": "air.csv"}),
        ("ozone", "SELECT sensor_id, entry_date, value AS o3 FROM air WHERE magnitude_name = 'O3' AND is_interpolated = 0", {"air": "air.csv"}),
        ("x", "SELECT sensor_id, month(entry_date) AS month, count(*) AS hours, corr(no2, o3) AS together, max(no2) AS worst FROM smoke JOIN ozone USING (sensor_id, entry_date) GROUP BY ALL", {"smoke": "smoke", "ozone": "ozone"}),
    ],
    "what customers spend per month": [
        ("x", "SELECT Country, CustomerID, date_trunc('month', InvoiceDate) AS month, count(DISTINCT InvoiceNo) AS orders, sum(Quantity * UnitPrice) AS spent FROM retail WHERE CustomerID IS NOT NULL AND Quantity > 0 GROUP BY ALL", {"retail": "retail.csv"}),
    ],
    "interest per category and device": [
        ("x", "SELECT category, device, count(*) AS n, avg(price) AS price FROM clicks JOIN products USING (product_id) GROUP BY ALL", {"clicks": "clicks.parquet", "products": "products.csv"}),
    ],
    "what each shopper looked at": [
        ("x", "SELECT user_id, product_id, count(*) AS n, sum(seconds) AS seconds FROM clicks GROUP BY ALL", {"clicks": "clicks.parquet"}),
    ],
}
assert len(FLOWS) == 24
