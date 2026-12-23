"""Follow-up questions asked after seeing the results. Not part of the scored test."""
import concurrent.futures, http.server, re, tempfile, threading
import cases, run

DAY_FILTER = f"fare > 0 AND {cases.SINCE}"
VIEW = "SET threads=3; CREATE TEMP VIEW trips AS FROM read_parquet('{0}/trips.parquet'); CREATE TEMP VIEW drivers AS FROM read_parquet('{0}/drivers.parquet');"


def saved(case, outputs):
    return "".join(f"CREATE TEMP TABLE {n} AS {sql};" for n, sql in case["nodes"])


def lazy(case):
    return "".join(f"CREATE TEMP VIEW {n} AS {sql};" for n, sql in case["nodes"]) + "".join(f"CREATE TEMP TABLE out_{o} AS FROM {o};" for o in case["hand"])


with tempfile.TemporaryDirectory() as folder:
    run.Files.folder = folder
    run.duckdb(run.DATA.format(folder=folder))
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), run.Files)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{server.server_port}"
    asks = {
        "group: by hand": f"SELECT day, sum(fare) FROM trips WHERE {DAY_FILTER} GROUP BY day;",
        "group: by hand, keeping the zone step": f"SELECT day, sum(f) FROM (SELECT day, zone, sum(fare) f FROM trips WHERE {DAY_FILTER} GROUP BY day, zone) GROUP BY day;",
        "group: by hand, plus reading zone": f"SELECT day, sum(fare), max(zone) FROM trips WHERE {DAY_FILTER} GROUP BY day;",
    }
    for name, case in cases.CHAINS.items():
        asks[f"every edge saved: {name}"] = saved(case, case["hand"])
    for name, case in cases.SHARED.items():
        asks[f"repeat: {name}"] = lazy(case)
        asks[f"repeat, no block cache: {name}"] = "SET enable_external_file_cache=false;" + lazy(case)
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        list(pool.map(lambda a: run.duckdb(VIEW.format(f"{base}/{a[0]}") + a[1][1]), enumerate(asks.items())))
    for i, name in enumerate(asks):
        print(f"{name:<62}{sum(n for (r, _), n in run.sent.items() if r == str(i)):>13,}")
    server.shutdown()
