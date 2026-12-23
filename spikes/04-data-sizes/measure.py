"""Compares what preflight says with what DuckDB really goes through.

    python -I measure.py DATA NEW [OLD] [--final]

DATA is the folder with the files. NEW and OLD are repositories of Cakrawala to
ask, with the estimator to test and the one before it. Without --final it takes
the flows of dev.py. See README.md for how a weight is measured.
"""

import http.server, json, os, re, subprocess, sys, tempfile, threading, time
from concurrent.futures import ProcessPoolExecutor

import duckdb

HERE = os.path.dirname(os.path.abspath(__file__))
PAIRS = {"NESTED_LOOP_JOIN", "BLOCKWISE_NL_JOIN", "CROSS_PRODUCT", "PIECEWISE_MERGE_JOIN", "IE_JOIN"}
WIDTHS = {"BOOLEAN": 1, "TINYINT": 1, "UTINYINT": 1, "SMALLINT": 2, "USMALLINT": 2, "INTEGER": 4, "UINTEGER": 4,
          "DATE": 4, "FLOAT": 4, "HUGEINT": 16, "UHUGEINT": 16, "UUID": 16, "INTERVAL": 16}


def load(name):
    space = {}
    exec(open(os.path.join(HERE, name)).read(), space)
    return space["FLOWS"]


def reader(path):
    kind = "read_csv" if path.endswith(".csv") else "read_parquet"
    return f"{kind}('{path}')"


def as_list(value):
    return [value] if isinstance(value, str) and value else value or []


class Tables:
    """The real unpacked size of columns, looked up once."""

    def __init__(self, duckdb):
        self.duckdb, self.kinds, self.sizes = duckdb, {}, {}

    def columns(self, name):
        if name not in self.kinds:
            rows = self.duckdb.execute(f"DESCRIBE FROM {name}").fetchall()
            self.kinds[name] = {row[0]: row[1] for row in rows}
        return self.kinds[name]

    def width(self, name, column):
        if (name, column) not in self.sizes:
            kind = self.columns(name)[column]
            width = WIDTHS.get(kind, 8)
            if kind in ("VARCHAR", "BLOB") or "[" in kind or "STRUCT" in kind:
                sql = f'SELECT coalesce(avg(strlen("{column}"::VARCHAR)), 0) FROM {name}'
                width = self.duckdb.execute(sql).fetchone()[0]
            self.sizes[name, column] = width
        return self.sizes[name, column]


def measure(steps, folder):
    """Runs a flow step by step, as the engine does, and adds up its work."""
    with tempfile.TemporaryDirectory() as place:
        looker = duckdb.connect()
        looker.execute("SET threads = 2")
        tables = Tables(looker)
        bytes_, narrow, values, seconds, detail = 0.0, 0.0, 0.0, 0.0, []
        for name, sql, inputs in steps:
            result = os.path.join(place, name + ".duckdb")
            db = duckdb.connect()
            db.execute("SET threads = 1; SET preserve_insertion_order = true")
            db.execute(f"ATTACH '{result}' AS result")
            sources = {}
            for alias, source in inputs.items():
                source = source.removeprefix("web:")
                path = os.path.join(folder, source)
                if "." in source:
                    sources[alias] = (reader(path), os.path.getsize(path) if path.endswith(".csv") else None)
                else:
                    db.execute(f"ATTACH '{os.path.join(place, source)}.duckdb' AS \"in {source}\" (READ_ONLY)")
                    looker.execute(f"ATTACH IF NOT EXISTS '{os.path.join(place, source)}.duckdb' AS \"in {source}\" (READ_ONLY)")
                    sources[alias] = (f'"in {source}".result', None)
                db.execute(f"CREATE VIEW {alias} AS FROM {sources[alias][0]}")
            profile = os.path.join(place, "profile.json")
            db.execute(f"PRAGMA enable_profiling='json'; SET profiling_output='{profile}'; PRAGMA profiling_mode='detailed'")
            start = time.process_time()
            db.execute(f"CREATE TABLE result.result AS ({sql})")
            seconds += time.process_time() - start
            db.close()
            if not os.path.exists(profile):
                # DuckDB writes none for a `count(*)` that a file answers by
                # itself. As in the score, each row counts as one byte.
                for source, _ in sources.values():
                    rows = looker.execute(f"SELECT count(*) FROM {source}").fetchone()[0]
                    bytes_, narrow = bytes_ + rows, narrow + rows
                continue
            tree = json.load(open(profile))["operator"][0]
            widest = [1.0, 1.0]
            joins = []

            def visit(one):
                for child in one.get("children", []):
                    visit(child)
                nonlocal bytes_, narrow, values
                kind, extra = one["name"], one["extra_info"]
                if one["type"] == "TABLE_SCAN" or kind == "SEQ_SCAN":
                    file = extra.get("Filename(s)", "")
                    table = extra.get("Table", "").replace('"', "")
                    found = [s for s in sources.values() if (file and f"'{file}'" in s[0]) or
                             (table and s[0].replace('"', "") == table.replace(".main.", "."))]
                    if not found:
                        return
                    source, whole = found[0]
                    known = tables.columns(source)
                    filters = [f for f in as_list(extra.get("Filters")) if not f.startswith("optional")]
                    words = set(re.findall(r"\w+", " ".join(filters)))
                    used = {c.split(".")[0] for c in as_list(extra.get("Projections"))} | {c for c in known if c in words}
                    used &= set(known)
                    rows = one["rows_scanned"]
                    groups = one.get("total_row_groups_to_scan")
                    others = " ".join(as_list(extra.get("Dynamic Filters")))
                    looks_up = "row_number" in others or "rowid" in others
                    if "parquet" in source and (filters or others) and groups and not looks_up:
                        # It counts only what comes through the filters.
                        all_rows = looker.execute(f"SELECT count(*) FROM {source}").fetchone()[0]
                        rows = max(rows, all_rows * one["row_groups_scanned"] / groups)
                    width = sum(tables.width(source, c) for c in used)
                    own = rows * max(width, 1)
                    narrow += own
                    if whole:
                        all_rows = looker.execute(f"SELECT count(*) FROM {source}").fetchone()[0]
                        own = whole * rows / max(all_rows, 1)
                    bytes_ += own
                    values += rows * len(used)
                    widest[0] = max(widest[0], own / max(rows, 1))
                    widest[1] = max(widest[1], len(used))
                    detail.append(f"{name}: {kind} {rows:.3g} x {len(used)}")
                elif "JOIN" in kind or kind == "CROSS_PRODUCT":
                    went_in = [child["intermediate_rows"] for child in one["children"][:2]]
                    out = one["intermediate_rows"]
                    if kind in PAIRS and min(went_in) > 1:
                        joins.append((went_in[0] * went_in[1], kind))
                    elif kind not in PAIRS and out > sum(went_in):
                        joins.append((out, kind))

            visit(tree)
            for rows, kind in joins:
                bytes_ += rows * widest[0]
                narrow += rows * widest[0]
                values += rows * widest[1]
                detail.append(f"{name}: {kind} {rows:.3g}")
        return {"weight": max(bytes_, values * 10), "narrow": max(narrow, values * 10), "seconds": seconds, "detail": detail}


class Server(http.server.ThreadingHTTPServer):
    """Sends the files of a folder, or parts of them, and counts the bytes."""

    def __init__(self, folder):
        class Answer(http.server.BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def do_HEAD(self):
                self.answer(False)

            def do_GET(self):
                self.answer(True)

            def log_message(self, *_):
                pass

            def answer(self, with_content):
                path = os.path.join(folder, os.path.basename(self.path))
                size = os.path.getsize(path)
                first, last, asked = 0, size - 1, self.headers.get("Range")
                if asked:
                    first, end = asked.removeprefix("bytes=").split("-")
                    first, last = int(first), min(int(end or last), last)
                self.send_response(206 if asked else 200)
                self.send_header("Content-Length", str(last - first + 1))
                self.send_header("Accept-Ranges", "bytes")
                self.send_header("ETag", '"1"')
                if asked:
                    self.send_header("Content-Range", f"bytes {first}-{last}/{size}")
                self.end_headers()
                if with_content:
                    self.server.sent += last - first + 1
                    with open(path, "rb") as file:
                        file.seek(first)
                        try:
                            self.wfile.write(file.read(last - first + 1))
                        except (BrokenPipeError, ConnectionResetError):
                            pass

        super().__init__(("127.0.0.1", 0), Answer)
        self.sent = 0
        threading.Thread(target=self.serve_forever, daemon=True).start()


def ask(repository, flows, folder):
    """Asks the worker of a Cakrawala, as the engine does."""
    server = Server(folder)
    address = f"http://127.0.0.1:{server.server_port}"
    answers = {}
    for name, steps in flows.items():
        request = []
        for step, sql, inputs in steps:
            sources = []
            for alias, source in inputs.items():
                path = os.path.join(folder, source.removeprefix("web:"))
                if source.startswith("web:"):
                    path = f"{address}/{source.removeprefix('web:')}"
                if "." not in source:
                    source = {"Step": source}
                else:
                    source = {"Csv" if source.endswith(".csv") else "Parquet": path}
                sources.append({"name": alias, "source": source})
            request.append({"name": step, "sql": sql, "inputs": sources})
        server.sent = 0
        start = time.monotonic()
        worker = subprocess.Popen(["cargo", "run", "-q", "-p", "cakrawala", "--", "worker"], cwd=repository,
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env=environment(repository))
        # Before this file was there, steps were estimated one after another.
        together = os.path.exists(os.path.join(repository, "crates/engine/src/duck/crew.rs"))
        request = {"Weigh": {"steps": request, "one_by_one": False} if together else request}
        worker.stdin.write(json.dumps(request) + "\n")
        worker.stdin.flush()
        lines = [json.loads(line) for line in worker.stdout]
        worker.wait()
        bytes_, values, extra, detail = 0.0, 0.0, 0.0, []
        for line in lines:
            reply = line["reply"]
            if "Err" in reply:
                detail.append(str(reply["Err"]["message"]))
                continue
            work = json.loads(reply["Ok"])
            bytes_ += sum(part["amount"]["bytes"] for part in work["parts"])
            values += sum(part["amount"]["values"] for part in work["parts"])
            # Since step 2.2b.
            extra += sum(part["amount"].get("extra", 0) for part in work["parts"])
            parts = ", ".join(f"{part.get('kind', '')} {part['rows']:.3g}→{part['amount']['values'] or part['amount'].get('extra') or 0:.3g}"
                              for part in work["parts"])
            detail.append(f"{steps[line['job']][0]}: {work['rows']:.3g} x {work['columns']} [{parts}]")
        answers[name] = {"weight": max(bytes_, values * 10) + extra, "seconds": time.monotonic() - start, "detail": detail,
                         "fetched": server.sent}
    return answers


def environment(repository):
    target = os.environ.get("OLD_TARGET")
    is_old = target and repository != os.path.dirname(os.path.dirname(HERE))
    return {**os.environ, "CARGO_TARGET_DIR": target} if is_old else dict(os.environ)


def grade(weight):
    return sum(weight >= limit for limit in (1e9, 1e11, 1e13))


def main():
    final = "--final" in sys.argv
    folder, *repositories = [a for a in sys.argv[1:] if not a.startswith("--")]
    folder = os.path.abspath(folder)
    flows = load("flows.py" if final else "dev.py")
    only = os.environ.get("ONLY")
    if only:
        flows = {name: steps for name, steps in flows.items() if name in only.split(",")}
    with ProcessPoolExecutor(6) as pool:
        asked = [pool.submit(ask, repository, flows, folder) for repository in repositories]
        real = dict(zip(flows, pool.map(measure, flows.values(), [folder] * len(flows))))
        estimates = [one.result() for one in asked]
    print(f"{'flow':<18}{'measured':>10}{'columns':>10}{'cpu s':>7}" + "   estimate  times" * len(estimates) + "   asked s")
    for name in flows:
        one = real[name]
        line = f"{name:<18}{one['weight']:>10.3g}{one['narrow']:>10.3g}{one['seconds']:>7.2f}"
        for estimate in estimates:
            weight = estimate[name]["weight"]
            line += f"{weight:>11.3g}{weight / max(one['weight'], 1):>7.2f}"
        print(line + f"{estimates[0][name]['seconds']:>10.2f}")
        if "--detail" in sys.argv:
            print("     real:", "; ".join(one["detail"]))
            print("     said:", "; ".join(estimates[0][name]["detail"]))
    names = list(flows)
    pairs = [(a, b) for a in names for b in names if real[a]["seconds"] >= 3 * real[b]["seconds"]]
    for number, estimate in enumerate(estimates):
        said = [estimate[name]["weight"] for name in names]
        for measured in ("weight", "narrow"):
            truth = [real[name][measured] for name in names]
            near = sum(1 / 3 <= s / max(t, 1) <= 3 for s, t in zip(said, truth))
            grades = sum(grade(s) == grade(t) for s, t in zip(said, truth))
            print(f"estimator {number + 1}, {measured}: size {near} of {len(names)}, grade {grades} of {len(names)}")
        right = sum(estimate[a]["weight"] > estimate[b]["weight"] for a, b in pairs)
        print(f"estimator {number + 1}: order {right} of {len(pairs)} pairs, slowest {max(e['seconds'] for e in estimate.values()):.1f} s")
    for name, steps in flows.items():
        web = {i.removeprefix("web:") for _, _, inputs in steps for i in inputs.values() if i.startswith("web:")}
        if web:
            size = sum(os.path.getsize(os.path.join(folder, file)) for file in web)
            fetched = estimates[0][name]["fetched"]
            print(f"on the web: {name} fetched {fetched / 1e3:.0f} KB of {size / 1e6:.1f} MB, {fetched / size:.2%}")
    right = sum(real[a]["weight"] > real[b]["weight"] for a, b in pairs)
    print(f"the measured weight itself: order {right} of {len(pairs)} pairs")


if __name__ == "__main__":
    main()
