"""Compare bytes read by split nodes with bytes read by hand-written SQL. See README.md."""
import collections, concurrent.futures, csv, http.server, json, os, re, subprocess, sys, tempfile, threading, time
import cases

sent = collections.Counter()
lock = threading.Lock()


class Files(http.server.BaseHTTPRequestHandler):
    """Serves /<run>/<file> with an ETag, and counts body bytes per run and file."""
    protocol_version = "HTTP/1.1"
    folder = ""

    def reply(self, with_body):
        _, run, name = self.path.split("/")
        path = os.path.join(self.folder, name)
        size = os.path.getsize(path)
        m = re.match(r"bytes=(\d+)-(\d*)", self.headers.get("Range", ""))
        start, end = (int(m[1]), min(int(m[2] or size - 1), size - 1)) if m else (0, size - 1)
        self.send_response(206 if m else 200)
        self.send_header("ETag", '"fixed"')
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(end - start + 1))
        if m:
            self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
        self.end_headers()
        if with_body:
            with open(path, "rb") as f:
                f.seek(start)
                self.wfile.write(f.read(end - start + 1))
            with lock:
                sent[run, name] += end - start + 1

    def do_GET(self):
        self.reply(True)

    def do_HEAD(self):
        self.reply(False)

    def log_message(self, *args):
        pass


def duckdb(sql):
    done = subprocess.run(["duckdb", "-no-agent", "-c", sql], capture_output=True, text=True, timeout=120)
    if done.returncode:
        raise RuntimeError(done.stderr[-600:])


def python_node(source, target):
    with open(source) as f, open(target, "w", newline="") as out:
        writer = csv.writer(out)
        writer.writerow(["zone", "score"])
        for row in csv.DictReader(f):
            writer.writerow([row["zone"], int(row["fare"]) % 97])


def save(name, sql, tmp):
    return f"COPY ({sql}) TO '{tmp}/{name}.json' (FORMAT json);"


def split(case, shared, tmp):
    """SQL for the split version, as one script per stretch between Python nodes."""
    nodes = case["nodes"]
    text = {name: sql or "" for name, sql in nodes}
    readers = {name: [n for n in text if re.search(rf"\b(FROM|JOIN) {name}\b", text[n])] for name in text}
    outputs = list(case["hand"]) if None not in dict(nodes).values() else ["total"]
    scripts, script, together = [], "", []
    for i, (name, sql) in enumerate(nodes):
        if sql is None:
            before = nodes[i - 1][0]
            scripts.append(script + f"COPY (FROM {before}) TO '{tmp}/{before}.csv' (HEADER);")
            script = f"CREATE TEMP VIEW {name} AS FROM read_csv('{tmp}/{name}.csv');"
        elif shared == "one":
            together.append(f"{name} AS ({sql})")
        elif len(readers[name]) > 1 and shared == "save":
            script += f"CREATE TEMP TABLE {name} AS {sql};"
        else:
            script += f"CREATE TEMP VIEW {name} AS {sql};"
    if together:
        lists = ", ".join(f"(SELECT list({o}) FROM {o}) AS {o}" for o in outputs)
        script += f"CREATE TEMP TABLE everything AS WITH {', '.join(together)} SELECT {lists};"
        script += "".join(save(o, f"SELECT unnest({o}, recursive := true) FROM everything", tmp) for o in outputs)
    else:
        script += "".join(save(o, f"FROM {o}", tmp) for o in outputs)
    return scripts + [script]


def by_hand(case, tmp):
    hand = case["hand"]
    if "day" in hand:
        return [f"COPY ({hand['day']}) TO '{tmp}/day.csv' (HEADER);",
                f"CREATE TEMP VIEW scored AS FROM read_csv('{tmp}/scored.csv');" + save("total", hand["total"], tmp)]
    return [case.get("setup", "") + ";" + "".join(save(o, sql, tmp) for o, sql in hand.items())]


def measure(run, base, case, version):
    with tempfile.TemporaryDirectory() as tmp:
        scripts = by_hand(case, tmp) if version == "hand" else split(case, version, tmp)
        views = "SET threads=3;" + "".join(f"CREATE TEMP VIEW {t} AS FROM read_parquet('{base}/{run}/{t}.parquet');"
                                           for t in ("trips", "drivers") if re.search(rf"\b{t}\b", str(case["nodes"])))
        for i, script in enumerate(scripts):
            if i:
                python_node(f"{tmp}/day.csv", f"{tmp}/scored.csv")
            duckdb((views if i == 0 else "") + script)
        rows = {f: sorted(open(f"{tmp}/{f}").read().splitlines()) for f in sorted(os.listdir(tmp)) if f.endswith(".json")}
    return sum(n for (r, _), n in sent.items() if r == run), rows


def main():
    warm_up = "--warm-up" in sys.argv
    groups = {"warm-up": cases.WARM_UP} if warm_up else {"chains": cases.CHAINS, "shared": cases.SHARED, "python": cases.PYTHON}
    started = time.time()
    with tempfile.TemporaryDirectory() as folder:
        Files.folder = folder
        duckdb(f"""COPY (SELECT i AS id, DATE '2026-01-01' + (i // 40000)::INTEGER AS day, (hash(i) % 260)::INTEGER AS zone,
                     (hash(i + 1) % 1000000)::INTEGER AS driver, (hash(i + 2) % 9000)::INTEGER - 100 AS fare,
                     (hash(i + 3) % 1500)::INTEGER AS tip, (hash(i + 4) % 6)::INTEGER AS riders, 'note ' || hash(i + 5) AS note
                   FROM range(4000000) t(i)) TO '{folder}/trips.parquet' (FORMAT parquet, ROW_GROUP_SIZE 200000);
                   COPY (SELECT i::INTEGER AS driver, (hash(i) % 40)::INTEGER AS home, hash(i + 1) % 3 = 0 AS is_active, 'name ' || hash(i + 2) AS name
                   FROM range(1000000) t(i)) TO '{folder}/drivers.parquet' (FORMAT parquet, ROW_GROUP_SIZE 100000);""")
        sizes = {f: os.path.getsize(f"{folder}/{f}") for f in sorted(os.listdir(folder))}
        print("  ".join(f"{f}: {n:,} bytes" for f, n in sizes.items()) + "\n")
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Files)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        base = f"http://127.0.0.1:{server.server_port}"
        jobs = {}
        with concurrent.futures.ThreadPoolExecutor(4) as pool:
            for group, members in groups.items():
                for name, case in members.items():
                    for version in ["hand"] + (["save", "repeat", "one"] if group == "shared" else ["save"]):
                        for again in range(2):
                            jobs[group, name, version, again] = pool.submit(measure, f"r{len(jobs)}", base, case, version)
        results = []
        for group, members in groups.items():
            for name in members:
                hand = [jobs[group, name, "hand", a].result() for a in range(2)]
                for version in ["save", "repeat", "one"] if group == "shared" else ["save"]:
                    runs = [jobs[group, name, version, a].result() for a in range(2)]
                    read, target = max(r[0] for r in runs), max(h[0] for h in hand)
                    results.append(dict(group=group, case=name, shared=version if group == "shared" else None, split=[r[0] for r in runs],
                                        hand=[h[0] for h in hand], ratio=round(read / target, 3), same_rows=all(r[1] == hand[0][1] for r in runs + hand)))
        server.shutdown()
    print(f"{'case':<40}{'shared node':<13}{'split':>13}{'by hand':>13}{'ratio':>8}  rows")
    for r in results:
        print(f"{r['case']:<40}{r['shared'] or '':<13}{max(r['split']):>13,}{max(r['hand']):>13,}{r['ratio']:>8.2f}  {'same' if r['same_rows'] else 'DIFFERENT'}")
    print(f"\n{time.time() - started:.0f} s")
    if not warm_up:
        json.dump(dict(files=sizes, results=results), open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "results.json"), "w"), indent=1)


if __name__ == "__main__":
    main()
