"""The 20 frozen queries. Chosen before any of them was run."""
import json, os

T = "https://d37ci6vzurychx.cloudfront.net/trip-data/"
H = "https://huggingface.co/datasets/"
yellow, green, fhv = [[T + f"{n}_tripdata_2024-01.parquet"] for n in ("yellow", "green", "fhv")]
green_q1 = [T + f"green_tripdata_2024-0{m}.parquet" for m in (1, 2, 3)]
services, stations = ["https://blobs.duckdb.org/train_services.parquet"], ["https://blobs.duckdb.org/stations.parquet"]
squad = [H + "rajpurkar/squad/resolve/main/plain_text/train-00000-of-00001.parquet"]
gsm = [H + "openai/gsm8k/resolve/main/main/train-00000-of-00001.parquet"]
imdb = [H + "stanfordnlp/imdb/resolve/main/plain_text/train-00000-of-00001.parquet"]

QUERIES = [
    ("fare by payment type", "SELECT payment_type, avg(fare_amount) AS fare FROM {0} GROUP BY 1", [yellow]),
    ("tips on long trips", "SELECT avg(tip_amount) AS tip FROM {0} WHERE trip_distance > 20", [yellow]),
    ("trips on two days", "SELECT count(*) AS n FROM {0} WHERE tpep_pickup_datetime >= TIMESTAMP '2024-01-10' AND tpep_pickup_datetime < TIMESTAMP '2024-01-12'", [yellow]),
    ("how many rows", "SELECT count(*) AS n FROM {0}", [yellow]),
    ("yellow and green mix", "SELECT 'y' AS kind, payment_type, count(*) AS n FROM {0} GROUP BY 2 UNION ALL SELECT 'g', payment_type, count(*) FROM {1} GROUP BY 2", [yellow, green]),
    ("peek at green", "SELECT * FROM {0} LIMIT 10", [green]),
    ("green trips by hour", "SELECT hour(lpep_pickup_datetime) AS h, count(*) AS n FROM {0} GROUP BY 1 ORDER BY 1", [green]),
    ("green distance, 3 months", "SELECT PULocationID, avg(trip_distance) AS d FROM {0} GROUP BY 1", [green_q1]),
    ("green vs fhv by zone", "SELECT g.z, g.n, f.n AS m FROM (SELECT PULocationID AS z, count(*) AS n FROM {0} GROUP BY 1) g JOIN (SELECT PUlocationID AS z, count(*) AS n FROM {1} GROUP BY 1) f USING (z)", [green, fhv]),
    ("distinct fhv bases", "SELECT count(DISTINCT dispatching_base_num) AS n FROM {0}", [fhv]),
    ("shared fhv rides", "SELECT PUlocationID, count(*) AS n FROM {0} WHERE SR_Flag IS NOT NULL GROUP BY 1", [fhv]),
    ("busiest stations", "SELECT station_name, count(*) AS n FROM {0} GROUP BY 1 ORDER BY 2 DESC LIMIT 10", [services]),
    ("services in Germany", "SELECT s.type, count(*) AS n FROM {0} s JOIN {1} t ON s.station_code = t.code WHERE t.country = 'D' GROUP BY 1", [services, stations]),
    ("intercity at Amsterdam", "SELECT train_number, departure_time FROM {0} WHERE station_code = 'ASD' AND type = 'Intercity'", [services]),
    ("last departures", "SELECT * FROM {0} ORDER BY departure_time DESC LIMIT 5", [services]),
    ("squad topics", "SELECT title, count(*) AS n FROM {0} GROUP BY 1", [squad]),
    ("one squad topic", "SELECT question FROM {0} WHERE title = 'New_York_City'", [squad]),
    ("squad answers per question", "SELECT avg(len(answers.text)) AS n FROM {0}", [squad]),
    ("train problems", "SELECT avg(length(answer)) AS n FROM {0} WHERE question LIKE '%train%'", [gsm]),
    ("imdb label balance", "SELECT label, count(*) AS n FROM {0} GROUP BY 1", [imdb]),
]
assert len(QUERIES) == 20
json.dump([{"name": n, "sql": q, "sources": s} for n, q, s in QUERIES],
          open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "queries.json"), "w"), indent=1)
