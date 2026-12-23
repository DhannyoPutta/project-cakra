# Test 2.2: does preflight know how much data a flow goes through?

Can we say before a run how much data each step reads, without running anything? Only the columns and rows that a query needs should count, also for results that are not there yet and for files on the web.

## How it is tested

[`flows.py`](flows.py) has 20 flows with 1 to 3 SQL steps. They were written before the new estimator. Their data is not used while building it, and neither are their queries. The estimator is built on other files and queries (`dev.py`).

**What a flow really does** is measured by running it with DuckDB's profiler:

- For each read of a table: the rows that DuckDB went through, times the columns that it took. Their size is measured in the data itself, unpacked.
- For joins that compare each row with each other row: the pairs.
- For a join that gives more rows than went in: the rows that came out.
- The weight is the worse of the size and ten bytes for each value, as in D20.

Time is measured too, as processor time on one core with the files on the local disk. The estimator says nothing about time, so this checks the score against something that it was not made from.

[`measure.py`](measure.py) does all of this, for the flows of `dev.py` or with `--final` for the 20.

### Changes to the method, made before any of the 20 flows ran

Measuring the flows of `dev.py` showed that the method above was wrong in three places. The targets stay as they were.

1. **A CSV file counts as its whole size**, however few of its columns are needed. DuckDB has to read every line to find the next one: summing one of 19 columns took 55% as long as going through all of them. The result is also given the old way, with only the columns that were taken.
2. **Rows of a Parquet file count when DuckDB went through their row group.** Its profile only counts the rows that got through the filters.
3. **A `count(*)` alone counts one byte for each row.** A file answers it by itself and DuckDB writes no profile for it.

## Targets, set before any of the 20 flows ran

| | Target |
|---|---|
| **Size:** the estimate is within a factor of 3 of the weight that was measured | 17 of 20 flows |
| **Grade:** light, medium, heavy or extreme is the same for the estimate and the measured weight | 19 of 20 flows |
| **Order:** of two flows where one takes at least 3 times as long, that one also has the higher estimate | 90% of such pairs |
| **Web:** what preflight fetches of a file on the web | At most 1 MB and 2% of the file |
| **Speed:** preflight for one flow, on the owner's computer | At most 5 seconds with local files |

The estimator from step 2.1 is measured on the same flows, to see what changed. A failed target is written down as it happened.

## Results (23 December 2026)

The 20 flows ran once, after the estimator was finished, reviewed and committed (`7b5cc6d`). It was not changed because of them. Two things to know: the queries of the first 8 flows were seen on the screen by whoever built it, after the estimator was committed and before the run. And afterwards one setting was added that makes DuckDB ask web servers less often, which changes no estimate.

| | Target | Before (2.1) | Now | |
|---|---|---|---|---|
| **Size** within a factor of 3 | 17 of 20 | 6 | **19** | Reached |
| **Grade** | 19 of 20 | 12 | **20** | Reached |
| **Order** of pairs that take 3 times as long | 90% | 78 of 118, 66% | **99 of 118, 84%** | **Missed** |
| **Web**, fetched | 1 MB and 2% | not looked up | **67 and 84 kB, 0.14% and 0.45%** | Reached |
| **Speed** | 5 s | 2.1 s | **2.2 s**, most of them under 0.6 s | Reached |

With only the columns that were taken for CSV files too, as the method said at first, the size is right for 16 of 20 (before: 3) and the grade for all 20.

- **The size that was wrong**, 4.6 times too high: a join of a result with itself, on the hour. The number of zones with a trip in each hour was estimated 2.4 times too high, and the join multiplies that.
- **Why the order missed its target:** the weight that was measured gets only 103 of 118 pairs right itself, or 87%. So even a perfect estimate would have missed it. Sorting 20 million rows with all their columns took 26 seconds, about ten times as long as going through that much data without sorting.

The web part ran against a server on the same computer that counts what it sends. The real addresses were tried by hand and gave the same sizes, in 2 seconds (taxi files) and 3.5 seconds (Hugging Face).
