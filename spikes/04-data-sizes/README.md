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

## Targets, set before any of the 20 flows ran

| | Target |
|---|---|
| **Size:** the estimate is within a factor of 3 of the weight that was measured | 17 of 20 flows |
| **Grade:** light, medium, heavy or extreme is the same for the estimate and the measured weight | 19 of 20 flows |
| **Order:** of two flows where one takes at least 3 times as long, that one also has the higher estimate | 90% of such pairs |
| **Web:** what preflight fetches of a file on the web | At most 1 MB and 2% of the file |
| **Speed:** preflight for one flow, on the owner's computer | At most 5 seconds with local files |

The estimator from step 2.1 is measured on the same flows, to see what changed. A failed target is written down as it happened.
