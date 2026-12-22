"""Estimate, then run, then compare. `--dev` uses generated local files; without it, the frozen queries."""
import concurrent.futures, functools, http.server, json, os, re, sys, tempfile, threading, time
from preflight import duckdb, estimate, fill


class RangeHandler(http.server.SimpleHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        path = self.translate_path(self.path)
        size = os.path.getsize(path)
        m = re.match(r"bytes=(\d+)-(\d*)", self.headers.get("Range", ""))
        start, end = (int(m[1]), min(int(m[2] or size - 1), size - 1)) if m else (0, size - 1)
        self.send_response(206 if m else 200)
        self.send_header("ETag", '"dev"')
        self.send_header("Content-Length", str(end - start + 1))
        self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
        self.end_headers()
        with open(path, "rb") as f:
            f.seek(start)
            self.wfile.write(f.read(end - start + 1))

    def do_HEAD(self):
        self.send_response(200)
        self.send_header("ETag", '"dev"')
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(os.path.getsize(self.translate_path(self.path))))
        self.end_headers()

    def log_message(self, *args):
        pass


def actual(sql, tmp, name):
    """Bytes from DuckDB's counter, and separately from the sizes in its HTTP log."""
    profile = f"{tmp}/{name}.json"
    out = duckdb(f"""CALL enable_logging('HTTP', storage='memory'); SET enable_profiling='json';
        SET profiling_output='{profile}'; CREATE TEMP TABLE result AS {sql};
        SET enable_profiling='no_output';
        SELECT coalesce(sum(TRY_CAST(response.headers['Content-Length'] AS BIGINT)), 0)::BIGINT AS logged
        FROM duckdb_logs_parsed('HTTP') WHERE request.type = 'GET' AND response.status::VARCHAR IN ('OK_200', 'PartialContent_206')""", timeout=600)
    logged = int(json.loads(out[out.rindex('[{"logged"'):])[0]["logged"])
    tree = json.load(open(profile)) if os.path.exists(profile) else {}
    counted = tree.get("io", {}).get("total_bytes_read")
    return (None if counted is None else int(counted)), logged


def one(q, tmp):
    started = time.time()
    try:
        guess = estimate(q["sql"], q["sources"])
        planned = time.time() - started
        counted, logged = actual(fill(q["sql"], q["sources"]), tmp, q["name"].replace(" ", "_"))
    except Exception as e:
        return {"name": q["name"], "error": str(e)[-400:]}
    read = counted if counted else logged
    return {"name": q["name"], **guess, "actual": read, "counted": counted, "logged": logged,
            "inside": guess["low"] <= read <= guess["high"], "width": guess["high"] / max(1, guess["low"]), "preflight_s": round(planned, 1), "total_s": round(time.time() - started, 1)}


def report(rows):
    print(f"{'query':<30}{'low':>12}{'actual':>12}{'high':>12}{'width':>7}  in   why")
    for r in rows:
        if "error" in r:
            print(f"{r['name']:<30} ERROR {r['error']}")
        else:
            print(f"{r['name']:<30}{r['low']:>12,}{r['actual']:>12,}{r['high']:>12,}{r['width']:>7.1f}  {'yes' if r['inside'] else 'NO ':<4} {'; '.join(r['why'])}"
                  + ("" if r["counted"] in (None, 0, r["logged"]) else f"  [log says {r['logged']:,}]"))
    ok = [r for r in rows if "error" not in r]
    print(f"\ninside range: {sum(r['inside'] for r in ok)}/{len(rows)}   width <= 3: {sum(r['width'] <= 3 for r in ok)}/{len(rows)}   errors: {len(rows) - len(ok)}")


if __name__ == "__main__":
    out_path = next((a for a in sys.argv[1:] if a.endswith(".json")), "results.json")
    with tempfile.TemporaryDirectory() as tmp:
        if "--dev" in sys.argv:
            duckdb(f"""COPY (SELECT i AS id, hash(i) AS h, random() AS r, 'label_'||(i%50) AS s, {{'a':i,'b':random()}} AS st, [i,i+1] AS li
                       FROM range(1000000) t(i)) TO '{tmp}/a.parquet' (ROW_GROUP_SIZE 100000);
                       COPY (SELECT i*1000 AS id, 'n'||i AS name, i%7 AS grp FROM range(500) t(i)) TO '{tmp}/b.parquet'""")
            server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(RangeHandler, directory=tmp))
            threading.Thread(target=server.serve_forever, daemon=True).start()
            base = f"http://127.0.0.1:{server.server_port}/"
            a, b = [base + "a.parquet"], [base + "b.parquet"]
            queries = [{"name": n, "sql": s, "sources": f} for n, s, f in [
                ("agg", "SELECT avg(r) FROM {0}", [a]), ("count", "SELECT count(*) FROM {0}", [a]),
                ("star limit", "SELECT * FROM {0} LIMIT 10", [a]), ("topn", "SELECT * FROM {0} ORDER BY r DESC LIMIT 5", [a]),
                ("nested", "SELECT avg(st.a), avg(len(li)) FROM {0}", [a]), ("range", "SELECT avg(h) FROM {0} WHERE id < 150000", [a]),
                ("rare", "SELECT max(h) FROM {0} WHERE r < 0.0000001", [a]), ("common", "SELECT max(h) FROM {0} WHERE s = 'label_3'", [a]),
                ("join filtered", "SELECT avg(r) FROM {0} a JOIN {1} b USING (id) WHERE grp = 3", [a, b]),
                ("join plain", "SELECT count(*), avg(r) FROM {0} a JOIN {1} b USING (id)", [a, b]),
                ("two files", "SELECT s, count(*) FROM {0} GROUP BY 1", [a + b[:0] + a]),
                ("self join", "SELECT count(*) FROM {0} x JOIN {1} y USING (id) WHERE x.r > 0.5 AND y.s = 'label_1'", [a, a])]]
        else:
            queries = json.load(open(os.path.join(os.path.dirname(__file__), "queries.json")))
        rows = []
        with concurrent.futures.ThreadPoolExecutor(4 if "--dev" in sys.argv else 7) as pool:
            for done in concurrent.futures.as_completed([pool.submit(one, q, tmp) for q in queries]):
                rows.append(done.result())
                print(f"{time.strftime('%X')} {rows[-1]['name']}", file=sys.stderr, flush=True)
                if "--dev" not in sys.argv:
                    json.dump(rows, open(out_path, "w"), indent=1)
        rows.sort(key=lambda r: [q["name"] for q in queries].index(r["name"]))
    report(rows)
