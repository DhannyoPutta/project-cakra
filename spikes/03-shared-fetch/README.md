# Test 1.7c: does a shared DuckDB fetch a remote file once?

Two branches of a project can read the same file from the web. Today each runs in a DuckDB process of its own, so the file is fetched twice. Step 1.7c wants both in one process. This test checks that DuckDB then reuses what it has already downloaded.

Written before the first run.

## What is compared

A local web server counts the bytes it sends. Two queries read the same file, in three ways:

- **apart**: each in its own process, as today
- **in turn**: one process, one query after the other
- **together**: one process, both at the same time

The score is bytes sent, divided by the bytes for one query that needs everything both of them need.

| Case | Why |
|---|---|
| Parquet, both read the same columns | The usual one: a shared cleaning step |
| Parquet, different columns | Only the overlap can be reused |
| CSV | Has to be read whole each time |
| Parquet and CSV from a server that names no version | DuckDB cannot tell whether the file is still the same |

Every way runs three times, and the largest count is used. The settings are those of the engine.

## Targets

- **In turn or together** has to stay at 1.10 or less in every case where the server names a version. If both do, together is used, because no step then waits for another.
- The cases without a version are measured and not scored.

If neither way passes for one kind of file, that kind stays apart, and step 1.7c says so.

## Run

`uv run --no-project --with duckdb==2.0.1 python run.py`

## Result: passed, together (23 December 2026)

Everything above this line was committed before the run, and the numbers are in `results.json`. A first try with 3 million rows did not finish in the time it had, because this web server is slow, and showed no numbers. A try with 300,000 rows followed, and gave the same picture as the run below with 1 million. All ways returned the same rows.

| Case | Apart | In turn | Together |
|---|---|---|---|
| Parquet, same columns | 2.00 | 1.00 | 1.00 |
| Parquet, different columns | 1.15 | 1.00 | 1.00 |
| CSV | 2.00 | 1.00 | 1.00 |
| Parquet, server gives only a date (added after the target was set) | 2.00 | 1.00 | 1.00 |
| Parquet, no version (not scored) | 2.00 | 2.00 | 2.00 |
| CSV, no version (not scored) | 2.00 | 1.78 | 2.00 |

Both ways passed, so the queries run together. If a server names no version, DuckDB fetches the file again, and a shared process gains nothing.

Limits: one generated dataset, a local server, two queries, and memory large enough to hold everything.
