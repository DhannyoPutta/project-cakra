"""See README.md."""
import http.server, json, os, pathlib, re, subprocess, sys, tempfile, threading

import duckdb

ROWS = 1_000_000
SETTINGS = "INSTALL httpfs; LOAD httpfs; SET enable_http_metadata_cache = true;"


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    folder, sent, asked, lock = "", 0, 0, threading.Lock()

    def reply(self, body):
        version, name = self.path.strip("/").split("/")
        path = os.path.join(self.folder, name)
        size = os.path.getsize(path)
        match = re.match(r"bytes=(\d+)-(\d*)", self.headers.get("Range", ""))
        start = int(match[1]) if match else 0
        end = min(int(match[2]) if match and match[2] else size - 1, size - 1)
        self.send_response(206 if match else 200)
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(end - start + 1))
        if version == "tagged":
            self.send_header("ETag", '"v1"')
        if version == "dated":
            self.send_header("Last-Modified", "Tue, 22 Dec 2026 10:00:00 GMT")
        if match:
            self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
        self.end_headers()
        with self.lock:
            Handler.asked += 1
        if body:
            with open(path, "rb") as file:
                file.seek(start)
                data = file.read(end - start + 1)
            with self.lock:
                Handler.sent += len(data)
            self.wfile.write(data)

    def do_GET(self):
        self.reply(True)

    def do_HEAD(self):
        self.reply(False)

    def log_message(self, *_):
        pass


def in_turn(queries):
    db = duckdb.connect()
    db.execute(SETTINGS)
    return [db.execute(query).fetchall() for query in queries]


def together(queries):
    db = duckdb.connect()
    db.execute(SETTINGS)
    rows, start = {}, threading.Barrier(len(queries))

    def one(query, cursor):
        start.wait()
        rows[query] = cursor.execute(query).fetchall()

    threads = [threading.Thread(target=one, args=(query, db.cursor())) for query in queries]
    [thread.start() for thread in threads]
    [thread.join() for thread in threads]
    return [rows[query] for query in queries]


def apart(queries):
    def start(query):
        return subprocess.Popen([sys.executable, __file__, query], stdout=subprocess.PIPE, text=True)

    started = [start(query) for query in queries]
    return [[tuple(row) for row in json.loads(process.communicate()[0])] for process in started]


def count(way, queries):
    most, asked, rows = 0, 0, None
    for _ in range(3):
        Handler.sent = Handler.asked = 0
        rows = way(queries)
        most, asked = max(most, Handler.sent), max(asked, Handler.asked)
    return most, asked, rows


def main():
    results = {}
    with tempfile.TemporaryDirectory() as folder:
        Handler.folder = folder
        rows = f"""SELECT i AS id, (i * 7919) % 1000 AS price, hash(i) % 100000 AS amount,
                  'shop ' || (hash(i) % 50) AS shop, hash(i + 1) AS extra FROM range({ROWS}) _(i)"""
        duckdb.sql(f"COPY ({rows}) TO '{folder}/t.parquet' (FORMAT parquet, ROW_GROUP_SIZE 200000)")
        duckdb.sql(f"COPY ({rows}) TO '{folder}/t.csv' (FORMAT csv, HEADER)")
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        for name in ("t.parquet", "t.csv"):
            print(f"{name}: {os.path.getsize(f'{folder}/{name}'):,} bytes")
        print(f"\n{'case':<32}{'by one':>12}{'apart':>8}{'in turn':>9}{'together':>10}   requests")

        def case(name, version, file, first, second, both):
            source = f"'http://127.0.0.1:{server.server_port}/{version}/{file}'"
            queries = [sql.format(source) for sql in (first, second)]
            one, asked, _ = count(in_turn, [both.format(source)])
            found = {way.__name__: count(way, queries) for way in (apart, in_turn, together)}
            assert len({str(rows) for _, _, rows in found.values()}) == 1, "different rows"
            results[name] = {"by one": one} | {way: sent for way, (sent, _, _) in found.items()}
            ratios = [found[way][0] / one for way in ("apart", "in_turn", "together")]
            requests = [asked] + [found[way][1] for way in ("apart", "in_turn", "together")]
            print(f"{name:<32}{one:>12,}{ratios[0]:>8.2f}{ratios[1]:>9.2f}{ratios[2]:>10.2f}   {requests}")

        same = (
            "SELECT shop, sum(amount)::BIGINT FROM {} WHERE price > 500 GROUP BY shop ORDER BY shop",
            "SELECT shop, avg(price), max(amount)::BIGINT FROM {} GROUP BY shop ORDER BY shop",
            "SELECT shop, sum(amount), max(price) FROM {} GROUP BY shop ORDER BY shop",
        )
        different = (
            "SELECT shop, max(amount)::BIGINT FROM {} GROUP BY shop ORDER BY shop",
            "SELECT shop, max(price) FROM {} GROUP BY shop ORDER BY shop",
            "SELECT shop, max(amount), max(price) FROM {} GROUP BY shop ORDER BY shop",
        )
        case("Parquet, same columns", "tagged", "t.parquet", *same)
        case("Parquet, different columns", "tagged", "t.parquet", *different)
        case("CSV", "tagged", "t.csv", *same)
        case("Parquet, only a date", "dated", "t.parquet", *same)
        case("Parquet, no version", "silent", "t.parquet", *same)
        case("CSV, no version", "silent", "t.csv", *same)
    pathlib.Path(__file__).with_name("results.json").write_text(json.dumps(results, indent=2) + "\n")


if len(sys.argv) > 1:
    print(json.dumps(in_turn(sys.argv[1:])[0]))
else:
    main()
