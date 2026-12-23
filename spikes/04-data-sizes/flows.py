"""The frozen flows. Written before the new estimator, and not run while building it."""

T = "https://d37ci6vzurychx.cloudfront.net/trip-data/"
# Where each file comes from. `tpch` is made by DuckDB's own generator, with six
# million rows in `lineitem`.
FILES = {
    "rides.parquet": T + "fhvhv_tripdata_2023-05.parquet",
    "aug.parquet": T + "yellow_tripdata_2023-08.parquet",
    "sep.parquet": T + "yellow_tripdata_2023-09.parquet",
    "green.parquet": T + "green_tripdata_2023-08.parquet",
    "zones.csv": "https://d37ci6vzurychx.cloudfront.net/misc/taxi_zone_lookup.csv",
    "news.parquet": "https://huggingface.co/datasets/fancyzhx/ag_news/resolve/main/data/train-00000-of-00001.parquet",
    "lineitem.parquet": "tpch", "orders.parquet": "tpch", "customer.csv": "tpch",
    "orders.csv": "tpch", "part.parquet": "tpch", "partsupp.csv": "tpch", "nation.csv": "tpch",
}

# A flow is a list of steps: name, SQL and what it reads. An input is a file or
# an earlier step. `web:` reads the same file from its address.
FLOWS = {
    "tips by company": [
        ("x", "SELECT hvfhs_license_num, avg(tips / nullif(base_passenger_fare, 0)) AS tip FROM rides GROUP BY 1", {"rides": "rides.parquet"}),
    ],
    "all rides sorted": [
        ("x", "SELECT * FROM rides ORDER BY trip_miles DESC", {"rides": "rides.parquet"}),
    ],
    "rides of one day": [
        ("x", "SELECT PULocationID, count(*) AS n FROM rides WHERE pickup_datetime >= '2023-05-14' AND pickup_datetime < '2023-05-15' GROUP BY 1", {"rides": "rides.parquet"}),
    ],
    "busiest routes with names": [
        ("routes", "SELECT PULocationID AS a, DOLocationID AS b, count(*) AS n FROM rides GROUP BY ALL", {"rides": "rides.parquet"}),
        ("named", "SELECT x.Zone AS start, y.Zone AS stop, n FROM routes JOIN zones x ON a = x.LocationID JOIN zones y ON b = y.LocationID ORDER BY n DESC LIMIT 50", {"routes": "routes", "zones": "zones.csv"}),
    ],
    "revenue per hour of the week": [
        ("x", "SELECT dayofweek(tpep_pickup_datetime) AS d, hour(tpep_pickup_datetime) AS h, sum(total_amount) AS total FROM aug GROUP BY ALL ORDER BY ALL", {"aug": "aug.parquet"}),
    ],
    "two months compared": [
        ("a", "SELECT PULocationID AS zone, count(*) AS n, sum(fare_amount) AS fare FROM t GROUP BY 1", {"t": "aug.parquet"}),
        ("b", "SELECT PULocationID AS zone, count(*) AS n, sum(fare_amount) AS fare FROM t GROUP BY 1", {"t": "sep.parquet"}),
        ("x", "SELECT zone, b.n - a.n AS more, b.fare - a.fare AS richer FROM a JOIN b USING (zone)", {"a": "a", "b": "b"}),
    ],
    "zones with similar demand": [
        ("demand", "SELECT PULocationID AS zone, date_trunc('hour', tpep_pickup_datetime) AS hour, count(*) AS n FROM aug GROUP BY ALL", {"aug": "aug.parquet"}),
        ("similar", "SELECT a.zone AS one, b.zone AS other, corr(a.n, b.n) AS c FROM demand a JOIN demand b ON a.hour = b.hour AND a.zone < b.zone GROUP BY ALL", {"demand": "demand"}),
    ],
    "every pair of zones": [
        ("mean", "SELECT PULocationID AS zone, avg(trip_distance) AS d FROM aug GROUP BY 1", {"aug": "aug.parquet"}),
        ("pairs", "SELECT a.zone AS one, b.zone AS other, abs(a.d - b.d) AS gap FROM mean a JOIN mean b ON a.zone < b.zone", {"mean": "mean"}),
    ],
    "green rides near in time": [
        ("x", "SELECT count(*) AS n FROM green a JOIN green b ON b.lpep_pickup_datetime BETWEEN a.lpep_pickup_datetime AND a.lpep_pickup_datetime + INTERVAL 1 MINUTE", {"green": "green.parquet"}),
    ],
    "how many news of each kind": [
        ("x", "SELECT label, count(*) AS n FROM news GROUP BY 1", {"news": "news.parquet"}),
    ],
    "news about oil": [
        ("x", "SELECT label, count(*) AS n, avg(length(text)) AS long FROM news WHERE text ILIKE '%oil%' GROUP BY 1", {"news": "news.parquet"}),
    ],
    "pricing summary": [
        ("x", "SELECT l_returnflag, l_linestatus, sum(l_quantity) AS q, sum(l_extendedprice * (1 - l_discount)) AS price, count(*) AS n FROM lineitem WHERE l_shipdate <= DATE '1998-09-02' GROUP BY ALL ORDER BY ALL", {"lineitem": "lineitem.parquet"}),
    ],
    "late orders": [
        ("late", "SELECT l_orderkey, max(l_receiptdate - l_commitdate) AS days FROM lineitem WHERE l_receiptdate > l_commitdate GROUP BY 1", {"lineitem": "lineitem.parquet"}),
        ("x", "SELECT o_orderpriority, count(*) AS n, avg(days) AS days FROM late JOIN orders ON l_orderkey = o_orderkey GROUP BY 1", {"late": "late", "orders": "orders.parquet"}),
    ],
    "best customers": [
        ("spent", "SELECT o_custkey, sum(o_totalprice) AS total, count(*) AS n FROM orders GROUP BY 1", {"orders": "orders.csv"}),
        ("x", "SELECT c_name, c_mktsegment, total FROM spent JOIN customer ON o_custkey = c_custkey ORDER BY total DESC LIMIT 100", {"spent": "spent", "customer": "customer.csv"}),
    ],
    "segments by country": [
        ("x", "SELECT n_name, c_mktsegment, count(*) AS n, avg(c_acctbal) AS balance FROM customer JOIN nation ON c_nationkey = n_nationkey GROUP BY ALL", {"customer": "customer.csv", "nation": "nation.csv"}),
    ],
    "parts often bought together": [
        ("x", "SELECT a.l_partkey AS one, b.l_partkey AS other, count(*) AS n FROM lineitem a JOIN lineitem b ON a.l_orderkey = b.l_orderkey AND a.l_partkey < b.l_partkey GROUP BY ALL HAVING count(*) > 3", {"lineitem": "lineitem.parquet"}),
    ],
    "stock of small brass parts": [
        ("parts", "SELECT p_partkey, p_mfgr FROM part WHERE p_size = 15 AND p_type LIKE '%BRASS'", {"part": "part.parquet"}),
        ("x", "SELECT p_mfgr, min(ps_supplycost) AS cost, sum(ps_availqty) AS stock FROM parts JOIN partsupp ON p_partkey = ps_partkey GROUP BY 1", {"parts": "parts", "partsupp": "partsupp.csv"}),
    ],
    "orders per year, then per clerk": [
        ("yearly", "SELECT o_clerk, year(o_orderdate) AS y, count(*) AS n FROM orders GROUP BY ALL", {"orders": "orders.parquet"}),
        ("ranked", "SELECT *, rank() OVER (PARTITION BY y ORDER BY n DESC) AS place FROM yearly", {"yearly": "yearly"}),
        ("top", "SELECT * FROM ranked WHERE place <= 3 ORDER BY y, place", {"ranked": "ranked"}),
    ],
    "web: airport rides": [
        ("x", "SELECT count(*) AS n, avg(Airport_fee) AS fee FROM sep WHERE Airport_fee > 0", {"sep": "web:sep.parquet"}),
    ],
    "web: news titles": [
        ("x", "SELECT label, split_part(text, ' ', 1) AS first, count(*) AS n FROM news GROUP BY ALL ORDER BY n DESC LIMIT 20", {"news": "web:news.parquet"}),
    ],
}
assert len(FLOWS) == 20
