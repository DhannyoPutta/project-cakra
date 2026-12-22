"""Does DuckDB's io.total_bytes_read match the bytes an HTTP server really sent?

Precondition for risk test 1. Needs `duckdb` 2.x on PATH and its httpfs and
dryrun extensions installed. Prints one row per query.
"""
import http.server, json, os, re, subprocess, tempfile, threading

sent = 0
lock = threading.Lock()


class RangeHandler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    path_on_disk = ""

    def reply(self, body):
        global sent
        size = os.path.getsize(self.path_on_disk)
        match = re.match(r"bytes=(\d+)-(\d*)", self.headers.get("Range", ""))
        start = int(match[1]) if match else 0
        end = min(int(match[2]) if match and match[2] else size - 1, size - 1)
        self.send_response(206 if match else 200)
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(end - start + 1))
        if match:
            self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
        self.end_headers()
        if body:
            with open(self.path_on_disk, "rb") as f:
                f.seek(start)
                data = f.read(end - start + 1)
            self.wfile.write(data)
            with lock:
                sent += len(data)

    def do_GET(self):
        self.reply(True)

    def do_HEAD(self):
        self.reply(False)

    def log_message(self, *args):
        pass


def duckdb(sql):
    done = subprocess.run(["duckdb", "-no-agent", "-json", "-c", sql], capture_output=True, text=True, timeout=60)
    if done.returncode:
        raise SystemExit(done.stderr)
    return done.stdout


def find(tree, group, name):
    return tree.get(group, {}).get(name, tree.get(f"{group}.{name}"))


with tempfile.TemporaryDirectory() as tmp:
    RangeHandler.path_on_disk = f"{tmp}/t.parquet"
    duckdb(f"""COPY (SELECT i AS id, hash(i) AS h, random() AS r, 'label_' || (i % 50) AS s
               FROM range(4000000) t(i)) TO '{tmp}/t.parquet' (FORMAT parquet, ROW_GROUP_SIZE 200000)""")
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), RangeHandler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{server.server_port}/t.parquet"
    print(f"file: {os.path.getsize(RangeHandler.path_on_disk):,} bytes, 20 row groups\n")
    print(f"{'query':<22}{'server sent':>14}{'io metric':>14}{'scanned':>14}{'dryrun est.':>14}{'sent/est':>10}")
    for name, sql in {
        "one column": f"SELECT avg(r) FROM '{url}'",
        "all columns": f"SELECT avg(r), max(h), max(s), max(id) FROM '{url}'",
        "filter, prunable": f"SELECT avg(r) FROM '{url}' WHERE id < 300000",
        "filter, not prunable": f"SELECT avg(r) FROM '{url}' WHERE s = 'label_7'",
        "count(*)": f"SELECT count(*) FROM '{url}'",
        "limit 10": f"SELECT * FROM '{url}' LIMIT 10",
        "point lookup on id": f"SELECT * FROM '{url}' WHERE id = 1234567",
    }.items():
        quoted = sql.replace("'", "''")
        estimate = json.loads(duckdb(f"LOAD dryrun; SELECT * FROM dryrun('{quoted}')"))[0]
        sent = 0
        profile = f"{tmp}/{name.replace(' ', '_')}.json"
        duckdb(f"SET enable_profiling='json'; SET profiling_output='{profile}'; {sql}")
        got = sent
        tree = json.load(open(profile)) if os.path.exists(profile) else {}
        est = int(estimate["estimated_bytes"]) + int(estimate["estimated_metadata_bytes"] or 0)
        cells = [got, find(tree, "io", "total_bytes_read"), find(tree, "query", "total_bytes_scanned"), est]
        print(f"{name:<22}" + "".join(f"{'n/a' if c is None else format(int(c), ','):>14}" for c in cells)
              + f"{got / est if est else float('nan'):>10.2f}")
