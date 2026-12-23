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
