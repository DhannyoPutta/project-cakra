# Risk test 0.2: do lazy edges work?

If every node saved its output, a filter in node 3 could not reduce what node 1 reads. So the engine wants to leave edges between SQL nodes unfinished and let DuckDB run the neighbours as one query. This test checks that splitting a query across nodes costs no extra reading.

Written before the first run.

## What is compared

Each case is a small graph of nodes and a version of the same work written by hand by someone who can see all of it. Both must give the same rows. The score is bytes sent by a web server, split version divided by hand-written version. Every version runs in a fresh DuckDB, twice, and the larger count is used.

The split version follows these rules:

- A node with one consumer becomes a view.
- A result that crosses into or out of Python is saved.
- A node with several consumers is tried three ways: **save** its result once, **repeat** it inside each consumer, or put it all in **one** statement.

## Targets

| Group | Pass |
|---|---|
| Chains (4 cases) | Every case at 1.10 or less |
| Shared node (3 cases) | One way of the three keeps every case at 1.10 or less. If several do, take the first in the order save, repeat, one |
| Python in the middle, columns named | 1.10 or less |
| Python in the middle, `SELECT *` | Not scored. The engine cannot see which columns Python uses, so extra reading is expected and only measured |

If chains fail, every edge saves its result. If the shared group fails, shared nodes save their result and the extra reading is shown to the user.

## Run

`python3 run.py` takes about a minute. `python3 run.py --warm-up` tries the harness on one trivial case.

## Result: chains missed the target (23 December 2026)

Everything above this line was committed before the run. Bytes are in `results.json`. All versions returned the same rows, and both runs of a version read the same number of bytes, except the one-statement version of "different days" (24.5 and 22.9 MB).

| Case | Split / by hand |
|---|---|
| Filters along the chain | 1.00 |
| **Filter after a group** | **1.55, missed** |
| Filter after a ranking | 1.00 |
| Join of two files | 1.00 |
| Python, columns named | 1.00 |
| Python, `SELECT *` (not scored) | 8.18 |

| Shared node | Save | Repeat | One statement |
|---|---|---|---|
| Columns named | 1.00 | 1.00 | 1.00 |
| `SELECT *` | 6.52 | 1.00 | 1.00 |
| Consumers want different days | 19.97 | 1.00 | 4.07 |

- **Chains: failed.** Three of four cases passed, and the target was all four.
- **Shared node: passed**, with repeat as the only way that kept every case under 1.10.
- **Python with named columns: passed.**

## Checked afterwards

These questions came after seeing the result (`after.py`), so they explain it and do not change it.

- **Why the group case missed.** The nodes total by day and zone, then by day. The hand-written version goes straight to days and never reads `zone`. Hand-written SQL that keeps both steps reads the same 3,839,136 bytes as the split version. The cost comes from an extra grouping step that DuckDB does not remove, whether or not it sits in its own node.
- **What the written fallback would cost.** Saving every edge reads 120.6 to 142.8 MB on the four chains, against 2.5 to 12.2 MB by hand. That is 12 to 49 times more.
- **Repeat depends on DuckDB's memory.** Blocks downloaded for the first consumer are reused by the second in the same process. With that cache off, repeat read up to 1.53 times the hand-written amount. The shared node's work is also computed once per consumer.

Limits: one generated dataset, a local server, two outputs per shared node, and memory large enough to hold every block.
