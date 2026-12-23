"""The graphs and their hand-written versions. `trips` and `drivers` are remote Parquet files."""

SINCE = "day >= DATE '2026-03-15'"

# Each case: nodes in run order as (name, sql); outputs; the hand-written setup and one query per output.
CHAINS = {
    "filters along the chain": dict(
        nodes=[("clean", "SELECT * FROM trips WHERE fare > 0"),
               ("recent", f"SELECT * FROM clean WHERE {SINCE}"),
               ("rated", "SELECT *, tip * 100 // fare AS tip_percent FROM recent"),
               ("summary", "SELECT zone, sum(tip_percent) AS tips, count(*) AS trips FROM rated GROUP BY zone")],
        hand={"summary": f"SELECT zone, sum(tip * 100 // fare) AS tips, count(*) AS trips FROM trips WHERE fare > 0 AND {SINCE} GROUP BY zone"}),
    "filter after a group": dict(
        nodes=[("clean", "SELECT * FROM trips WHERE fare > 0"),
               ("daily", "SELECT day, zone, sum(fare) AS fares, max(note) AS last_note FROM clean GROUP BY day, zone"),
               ("fares", "SELECT day, zone, fares FROM daily"),
               ("summary", f"SELECT day, sum(fares) AS fares FROM fares WHERE {SINCE} GROUP BY day")],
        hand={"summary": f"SELECT day, sum(fare) AS fares FROM trips WHERE fare > 0 AND {SINCE} GROUP BY day"}),
    "filter after a ranking": dict(
        nodes=[("ranked", "SELECT *, row_number() OVER (PARTITION BY day ORDER BY fare DESC, id) AS place FROM trips"),
               ("best", "SELECT * FROM ranked WHERE place <= 3"),
               ("recent", f"SELECT * FROM best WHERE {SINCE}"),
               ("summary", "SELECT day, place, fare FROM recent")],
        hand={"summary": f"SELECT day, row_number() OVER (PARTITION BY day ORDER BY fare DESC, id) AS place, fare FROM trips WHERE {SINCE} QUALIFY place <= 3"}),
    "join of two files": dict(
        nodes=[("clean", "SELECT * FROM trips WHERE fare > 0"),
               ("active", "SELECT * FROM drivers WHERE is_active"),
               ("joined", "SELECT * FROM clean JOIN active USING (driver)"),
               ("summary", f"SELECT home, sum(fare) AS fares FROM joined WHERE {SINCE} GROUP BY home")],
        hand={"summary": f"SELECT home, sum(fare) AS fares FROM trips JOIN drivers USING (driver) WHERE fare > 0 AND is_active AND {SINCE} GROUP BY home"}),
}

BY_ZONE = "SELECT zone, sum(fare) AS fares FROM base GROUP BY zone"
BY_DAY = "SELECT day, sum(tip) AS tips FROM base GROUP BY day"
NARROW = f"SELECT day, zone, fare, tip FROM trips WHERE fare > 0 AND {SINCE}"

SHARED = {
    "shared, columns named": dict(
        nodes=[("base", NARROW), ("by_zone", BY_ZONE), ("by_day", BY_DAY)],
        setup=f"CREATE TEMP TABLE base AS {NARROW}", hand={"by_zone": BY_ZONE, "by_day": BY_DAY}),
    "shared, SELECT *": dict(
        nodes=[("base", f"SELECT * FROM trips WHERE fare > 0 AND {SINCE}"), ("by_zone", BY_ZONE), ("by_day", BY_DAY)],
        setup=f"CREATE TEMP TABLE base AS {NARROW}", hand={"by_zone": BY_ZONE, "by_day": BY_DAY}),
    "shared, consumers want different days": dict(
        nodes=[("base", "SELECT * FROM trips WHERE fare > 0"),
               ("january", "SELECT zone, sum(fare) AS fares FROM base WHERE day < DATE '2026-01-15' GROUP BY zone"),
               ("spring", f"SELECT day, sum(tip) AS tips FROM base WHERE {SINCE} GROUP BY day")],
        hand={"january": "SELECT zone, sum(fare) AS fares FROM trips WHERE fare > 0 AND day < DATE '2026-01-15' GROUP BY zone",
              "spring": f"SELECT day, sum(tip) AS tips FROM trips WHERE fare > 0 AND {SINCE} GROUP BY day"}),
}

ONE_DAY = "fare > 0 AND day = DATE '2026-03-15'"
TOTAL = "SELECT zone, sum(score) AS score FROM scored GROUP BY zone"

# `scored` is the Python node: it reads zone and fare, and writes zone and score.
PYTHON = {
    "Python, columns named": dict(
        nodes=[("clean", "SELECT * FROM trips WHERE fare > 0"), ("day", "SELECT zone, fare FROM clean WHERE day = DATE '2026-03-15'"),
               ("scored", None), ("total", TOTAL)],
        hand={"day": f"SELECT zone, fare FROM trips WHERE {ONE_DAY}", "total": TOTAL}),
    "Python, SELECT *": dict(
        nodes=[("clean", "SELECT * FROM trips WHERE fare > 0"), ("day", "SELECT * FROM clean WHERE day = DATE '2026-03-15'"),
               ("scored", None), ("total", TOTAL)],
        hand={"day": f"SELECT zone, fare FROM trips WHERE {ONE_DAY}", "total": TOTAL}),
}

WARM_UP = {"warm-up": dict(nodes=[("a", "SELECT * FROM trips"), ("b", "SELECT count(DISTINCT zone) AS zones FROM a")],
                           hand={"b": "SELECT count(DISTINCT zone) AS zones FROM trips"})}
