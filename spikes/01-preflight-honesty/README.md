# Risk test 0.1: is preflight honest?

Can we say how many bytes a query will read from remote Parquet, before running it?

**Targets, set before any run:** actual inside the range in at least 18 of 20 queries, and high / low at most 3 in at least 15 of 20.

**Closed without a second round.** The product shows a complexity score, which needs the right size class and not exact bytes.

## Round 1: failed

| | Target | Result |
|---|---|---|
| Actual inside the range | 18 of 20 | **7 of 20** |
| Range narrow enough | 15 of 20 | 18 of 20 |

The estimator and queries were frozen in their own commit before any query ran. The project history was later folded into one first commit, so that commit is no longer visible. The first attempt hit a time limit and printed nothing, so only the runner was changed to save results as they arrive. Raw results: `results-1.json`.

## Why

The estimator was developed against a local server that sent no version tag (ETag). Real servers send one, and DuckDB 2.0.1 then reads through a cache with fixed rules:

- A file up to about 2 MB is read whole, even for `count(*)`.
- A larger file is read in aligned 4 KB blocks.
- The first read of the footer grows with file size, from 16 KB up.
- A block already read is not fetched again.

These rules come from watching DuckDB's requests, not from its documentation. They can change with a DuckDB upgrade, so step 2 needs a test that compares estimate and actual on every version bump.

## Replay with the rules added

Against the same 20 recorded results: 19 inside the range, 18 of them exact to the byte. **This is a diagnosis and does not count as a pass**, because the answers were known.

The one miss, `one squad topic`, trusted DuckDB's guess at how many rows match a filter. That guess is no longer used. The replay was not repeated after that last change.

## Still wide

`LIMIT`, top-N, list columns, and filters on a small column that then load large ones. For these the file footer does not settle what is read, so the range is honest but large.

## Not covered

Hive partitions, S3, servers without ETags, slow or failing servers, and engines other than DuckDB 2.0.1 on Linux x64.

## Run it

```sh
python3 run.py --dev            # generated local files
python3 run.py out.json         # the 20 public queries; needs the internet
```
