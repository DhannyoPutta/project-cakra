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
