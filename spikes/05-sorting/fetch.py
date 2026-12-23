"""Puts every file of `flows.py` in a folder.

    uv run -q --no-project --with duckdb==2.0.1 python -I fetch.py FOLDER

Give it a new folder of its own. Files that are already there are kept.
"""

import importlib.util
import sys
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import duckdb

PIECE = 2_000_000

sys.dont_write_bytecode = True
# Loaded by its path, because `-I` keeps Python from looking next to this script.
spec = importlib.util.spec_from_file_location("flows", Path(__file__).with_name("flows.py"))
flows = importlib.util.module_from_spec(spec)
spec.loader.exec_module(flows)

# Every value comes from `hash` of the row number `i` and a salt `k`, so the files do not
# depend on a random generator or on the number of threads. `u` is between 0 and 1.
MACROS = """
CREATE MACRO u(i, k) AS (hash(i, k) % 1000003) / 1000003.0;
CREATE MACRO pick(i, k, words) AS words[1 + (hash(i, k) % len(words))::INT];
"""

GENERATED = {
    # Visits to a web shop. Few users and products get most of the clicks.
    "clicks.parquet": """
        SELECT TIMESTAMP '2025-01-01' + to_seconds((i * 0.39 + u(i, 1) * 5000)::BIGINT) AS clicked_at,
               (900000 * pow(u(i, 2), 2.5))::INT AS user_id,
               (60000 * pow(u(i, 3), 3))::INT AS product_id,
               pick(i, 4, ['view','view','view','view','view','view','search','search','cart','buy']) AS event,
               pick(i, 5, ['phone','phone','laptop','tablet']) AS device,
               (1 + u(i, 6) * 600)::INT AS seconds
        FROM range(20000000) t(i)""",
    "products.csv": """
        SELECT i AS product_id,
               pick(i, 1, ['Blue','Red','Green','Classic','Mini','Large','Smart','Eco']) || ' '
                 || pick(i, 2, ['cotton','steel','wooden','leather','plastic','glass']) || ' '
                 || pick(i, 3, ['chair','lamp','shirt','bottle','bag','desk','mug','clock','shoe','frame']) || ' ' || i AS title,
               pick(i, 4, ['home','kitchen','clothes','office','garden','toys','sport']) AS category,
               'brand ' || (hash(i, 5) % 900) AS brand,
               round(2 + 300 * pow(u(i, 6), 4), 2) AS price
        FROM range(60001) t(i)""",
    # Lines of a web server in the usual combined format, with the server's name.
    "access.csv": """
        SELECT 'web-' || (hash(i, 1) % 12) AS server,
               concat(hash(i, 2) % 223 + 1, '.', hash(i, 3) % 40, '.', hash(i, 4) % 255, '.', hash(i, 5) % 255, ' - - [',
                 strftime(TIMESTAMP '2025-03-01' + to_milliseconds(i * 400), '%d/%b/%Y:%H:%M:%S'), ' +0000] "',
                 pick(i, 6, ['GET','GET','GET','GET','POST','HEAD']), ' /', pick(i, 7, ['shop','api/v1/items','api/v2/cart','blog','static/img','login']),
                 '/', hash(i, 8) % 30000, pick(i, 9, ['','','?page=2','?utm_source=mail&utm_campaign=spring','?q=lamp&sort=price','.png']),
                 ' HTTP/1.1" ', pick(i, 10, [200,200,200,200,200,200,304,301,404,500]), ' ', (200 + 90000 * pow(u(i, 11), 4))::INT, ' "-" "',
                 pick(i, 12, ['Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/123.0', 'Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) Safari/604.1',
                           'curl/8.5.0', 'Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)', 'python-requests/2.31']), '"') AS line
        FROM range(1200000) t(i)""",
    # Machines in a factory: one row a minute, sixty values in it.
    "sensors.parquet": "SELECT TIMESTAMP '2025-01-01' + to_minutes((i // 40)::BIGINT) AS read_at, (i % 40)::INT AS machine, "
        + ", ".join(f"round({20 + k} + {1 + k % 7} * sin(i / {500 + 37 * k}.0) + 3 * u(i, {k}), 2)::FLOAT AS s{k:02}" for k in range(60))
        + " FROM range(400000) t(i)",
}

# The events of GitHub come as lines of JSON. The fields every event has become
# columns, what differs per event stays JSON text.
EVENTS = """
    SELECT json->>'$.id' AS id, json->>'$.type' AS type, json->>'$.actor.login' AS actor,
           json->>'$.repo.name' AS repo, (json->>'$.created_at')::TIMESTAMP AS created_at, (json->'$.payload')::VARCHAR AS payload
    FROM read_ndjson_objects('{}')"""


def write(query, path):
    db = duckdb.connect()
    db.execute("SET threads = 2")
    for macro in filter(str.strip, MACROS.split(";")):
        db.execute(macro)
    kind = "PARQUET, COMPRESSION zstd" if path.suffix == ".parquet" else "CSV, HEADER"
    db.execute(f"COPY ({query}) TO '{path}' (FORMAT {kind})")


def piece(address, start):
    """Bytes from `start` on, and how long the whole file is."""
    headers = {"User-Agent": "Mozilla/5.0", "Range": f"bytes={start}-{start + PIECE - 1}"}
    for attempt in range(5):
        try:
            with urllib.request.urlopen(urllib.request.Request(address, headers=headers), timeout=20) as answer:
                if answer.status != 206:
                    raise RuntimeError(f"{address} does not send parts of a file")
                return answer.read(), int(answer.headers["Content-Range"].rsplit("/", 1)[1])
        except OSError:
            if attempt == 4:
                raise


def download(address, path, pool):
    first, size = piece(address, 0)
    rest = pool.map(lambda start: piece(address, start)[0], range(PIECE, size, PIECE))
    with open(path, "wb") as file:
        file.write(first)
        for part in rest:
            file.write(part)
    if path.stat().st_size != size:
        raise RuntimeError(f"{address} came in incomplete")


def get(name, address, folder, pool):
    path = folder / name
    if path.exists():
        return
    part = folder / f"part-{name}"
    if address == "generated":
        write(GENERATED[name], part)
    elif address.endswith(".json.gz"):
        raw = folder / f"raw-{name}.json.gz"
        download(address, raw, pool)
        write(EVENTS.format(raw), part)
        raw.unlink()
    else:
        download(address, part, pool)
    part.rename(path)
    print(f"{name}: {path.stat().st_size / 1e6:.1f} MB", flush=True)


if __name__ == "__main__":
    folder = Path(sys.argv[1]).resolve()
    folder.mkdir(parents=True, exist_ok=True)
    # The files are fetched in small pieces, many at a time, because one
    # connection to a far server is slow.
    with ThreadPoolExecutor(12) as pieces, ThreadPoolExecutor(8) as files, ThreadPoolExecutor(1) as making:
        jobs = [(making if a == "generated" else files).submit(get, n, a, folder, pieces) for n, a in flows.FILES.items()]
        for job in jobs:
            job.result()
    print(f"together: {sum((folder / n).stat().st_size for n in flows.FILES) / 1e6:.0f} MB")
