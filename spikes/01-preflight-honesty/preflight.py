"""Risk test 0.1: estimate the bytes a DuckDB query will read from remote Parquet.

Uses only the query plan (EXPLAIN) and the file footers. Never runs the query.
Throwaway code. The rules, not the Python, are what step 2 should keep.
"""
import functools, itertools, json, math, re, subprocess

WHOLE = 2_097_152  # files up to this size are read whole when the server sends an ETag
GRID = 4_096       # larger ones are read in aligned blocks of this size
GAP = 16_384    # nearby column chunks are fetched together, including the bytes between
BLOCK = 1_000_000  # list columns are fetched in blocks of this size
BLOCKING = {"ORDER_BY", "TOP_N", "HASH_GROUP_BY", "PERFECT_HASH_GROUP_BY", "UNGROUPED_AGGREGATE", "WINDOW"}


def duckdb(sql, timeout=100):
    done = subprocess.run(["duckdb", "-no-agent", "-json", "-c", sql], capture_output=True, text=True, timeout=timeout)
    if done.returncode:
        raise RuntimeError(done.stderr[-800:])
    return done.stdout


def as_list(value):
    return [value] if isinstance(value, str) else list(value or [])


def fill(sql, sources):
    return sql.format(*[f"read_parquet({json.dumps(s).replace(chr(34), chr(39))})" for s in sources])


@functools.lru_cache(maxsize=None)
def footer(url):
    """File size, footer size and every column chunk. One session, so the footer is fetched once."""
    out = duckdb(f"""SET parquet_metadata_cache = true;
        SELECT file_size_bytes, footer_size FROM parquet_file_metadata('{url}');
        SELECT row_group_id AS rg, path_in_schema AS path,
            least(coalesce(nullif(dictionary_page_offset, 0), data_page_offset), data_page_offset) AS start,
            total_compressed_size AS size, coalesce(stats_min_value, stats_min) AS lo,
            coalesce(stats_max_value, stats_max) AS hi, bloom_filter_offset AS bloom FROM parquet_metadata('{url}')""")
    head, end = json.JSONDecoder().raw_decode(out)
    groups = {}
    for c in json.loads(out[end:]):
        groups.setdefault(c["rg"], []).append(c)
    return {**head[0], "groups": groups}


def scans(node, above=()):
    """Every Parquet scan, with the operators above it (nearest last) and which child each came through."""
    if node["name"] in ("PARQUET_SCAN", "READ_PARQUET"):
        info = node["extra_info"]
        yield {"columns": [p for p in as_list(info.get("Projections")) if p], "filters": as_list(info.get("Filters")),
               "above": above}
    for i, child in enumerate(node["children"]):
        yield from scans(child, above + ((node, i),))


def has_filter(node):
    info = node["extra_info"]
    return node["name"] in ("FILTER", "LIMIT", "STREAMING_LIMIT", "TOP_N") or bool(info.get("Filters")) \
        or any(has_filter(c) for c in node["children"])


def leaf(path):
    return path.replace(", ", ".").replace('"', "")


def wanted(path, names):
    """A chunk is wanted if a projected path equals it or contains it. `st.a` wants `st, a`, `st` wants both."""
    p = leaf(path)
    return any(p == n or p.startswith(n + ".") for n in names)


def mentioned(text, roots):
    bare = re.sub(r"'(?:[^']|'')*'", "", text)
    return {r for r in roots if re.search(rf"(?<![\w.]){re.escape(r)}(?!\w)", bare)}


def value(text):
    text = re.sub(r"::[A-Z_ ]+$", "", text.strip()).strip("'")
    try:
        return float(text)
    except ValueError:
        return text


def ruled_out(chunks, filters):
    """True if min/max statistics prove that no row in the group can match."""
    stats = {leaf(c["path"]): c for c in chunks}
    for text in filters:
        if " OR " in text or text.startswith("optional"):
            continue
        for part in text.split(" AND "):
            m = re.fullmatch(r"\(*\"?([\w ]+?)\"? (=|<|>|<=|>=) ('.*'(?:::[A-Z_ ]+)?|-?[\d.]+)\)*", part.strip())
            c = m and stats.get(m[1])
            if not c or c["lo"] is None or c["hi"] is None:
                continue
            lo, hi, v = value(c["lo"]), value(c["hi"]), value(m[3])
            if not type(lo) is type(hi) is type(v):
                continue
            if {"=": v < lo or v > hi, "<": lo >= v, "<=": lo > v, ">": hi <= v, ">=": hi < v}[m[2]]:
                return True
    return False


def bloom_excluded(url, group_filters, chunks):
    """Row groups whose bloom filter proves an equality filter cannot match. Reads only the filters."""
    out = set()
    blooms = {leaf(c["path"]) for c in chunks if c["bloom"]}
    for text in group_filters:
        m = re.fullmatch(r"\(*\"?([\w ]+?)\"? = ('(?:[^']|'')*'|-?[\d.]+)\)*", text.strip())
        if m and m[1] in blooms:
            out |= {r["row_group_id"] for r in json.loads(duckdb(
                f"SELECT row_group_id FROM parquet_bloom_probe('{url}', '{m[1]}', {m[2]}) WHERE bloom_filter_excludes"))}
    return out


def tail(file):
    """Blocks read from the end of the file to get the footer. The first guess grows with file size."""
    size, footer = int(file["file_size_bytes"]), int(file["footer_size"]) + 8
    guess = max(16_384, 2 ** int(math.log2(max(1, size / 512))))
    return set(range(max(0, size - max(guess, footer)) // GRID, (size - 1) // GRID + 1))


def blocks(chunks, size, generous=False):
    """Aligned blocks covering the chunks. Generous: also the gaps between near chunks, and whole list blocks."""
    out, end = set(), None
    for c in sorted(chunks, key=lambda c: int(c["start"])):
        start, stop = int(c["start"]), int(c["start"]) + int(c["size"])
        if generous and re.search(r", (list|key_value),", c["path"]):
            stop = min(size, start + 256 + -(-int(c["size"]) // BLOCK) * BLOCK)
        if generous and end is not None and 0 < start - end <= GAP:
            start = end
        out.update(range(start // GRID, (stop - 1) // GRID + 1))
        end = max(end or 0, stop)
    return out


def scan_range(scan, url, file):
    """(blocks surely read, blocks possibly read, reasons) for one scan of one file."""
    roots = {leaf(c["path"]).split(".")[0] for g in file["groups"].values() for c in g}
    static = [f for f in scan["filters"] if not f.startswith("optional")]
    filter_cols = set().union(*(mentioned(f, roots) for f in scan["filters"])) if scan["filters"] else set()
    skipped = bloom_excluded(url, static, [c for g in file["groups"].values() for c in g])
    alive = {rg: g for rg, g in file["groups"].items() if rg not in skipped and not ruled_out(g, static)}
    reasons = [f"{len(alive)}/{len(file['groups'])} row groups"]
    need = {rg: [c for c in g if wanted(c["path"], set(scan["columns"]) | filter_cols)] for rg, g in alive.items()}

    size, most = int(file["file_size_bytes"]), set()
    for rg, group in alive.items():
        whole, part = sum(int(c["size"]) for c in group), sum(int(c["size"]) for c in need[rg])
        most |= blocks(group if whole and part >= 0.95 * whole else need[rg], size, generous=True)

    sure, must = dict(need), None  # must: columns read even if no row survives
    if static and set(scan["columns"]) - filter_cols:  # the planner's guess at matching rows is not evidence
        must = filter_cols
        reasons.append("other columns are read only if rows match")
    streaming = True
    for node, side in reversed(scan["above"]):
        name, info = node["name"], node["extra_info"]
        if name == "HASH_JOIN" and side == 0 and info.get("Join Type") in ("INNER", "SEMI", "RIGHT") and has_filter(node["children"][1]):
            keys = set().union(*(mentioned(c, roots) for c in as_list(info.get("Conditions"))))
            if keys:
                must = (must if must is not None else keys | filter_cols) & (keys | filter_cols)
                reasons.append("join may skip rows")
            else:  # late materialisation: fetch full rows only for the winners
                sure = dict(list(sure.items())[:1])
                reasons.append("only winning rows are fetched")
        if name in ("LIMIT", "STREAMING_LIMIT") and streaming:
            sure = dict(list(sure.items())[:1])
            reasons.append("LIMIT may stop early")
        if name == "TOP_N" and any(f.startswith("optional") for f in scan["filters"]):
            sure = dict(list(sure.items())[:1])
            reasons.append("top-N may skip groups")
        streaming = streaming and name not in BLOCKING
    if must is not None:
        sure = {rg: [c for c in g if wanted(c["path"], must)] for rg, g in sure.items()}
    return blocks([c for g in sure.values() for c in g], size), most, reasons


def estimate(sql, sources):
    plan = json.loads(duckdb("EXPLAIN (FORMAT json) " + fill(sql, sources)))
    files = {u: footer(u) for s in sources for u in s}
    found = [s for root in plan for s in scans(root)]

    def fits(scan, source):
        f = files[source[0]]
        paths = [leaf(c["path"]) for g in f["groups"].values() for c in g]
        return all(any(p == c or p.startswith(c + ".") for p in paths) for c in scan["columns"])

    options = []
    choices = [[i for i, s in enumerate(sources) if fits(scan, s)] for scan in found]
    for pick in itertools.product(*choices):
        if found and len(set(pick)) < min(len(found), len(sources)):
            continue
        low, high, reasons = {}, {}, []
        for scan, i in zip(found, pick):
            for url in sources[i]:
                surely, maybe, why = scan_range(scan, url, files[url])
                low.setdefault(url, set()).update(surely)
                high.setdefault(url, set()).update(maybe)
                reasons += why
        options.append((total(low, files), total(high, files), sorted(set(reasons))))
    return {"low": min(o[0] for o in options), "high": max(o[1] for o in options), "why": max(options, key=lambda o: o[1])[2]}


def total(read, files):
    """Repeated reads hit DuckDB's cache, so each file costs its distinct blocks."""
    out = 0
    for url, f in files.items():
        size = int(f["file_size_bytes"])
        hit = read.get(url, set()) | tail(f)
        cut = GRID - size % GRID if size % GRID and (size - 1) // GRID in hit else 0
        out += size if size <= WHOLE else len(hit) * GRID - cut
    return out
