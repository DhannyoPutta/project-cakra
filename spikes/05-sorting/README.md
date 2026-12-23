# Test 2.2b: does the score say which flow takes longer?

[Test 2.2](../04-data-sizes/README.md) missed one target: the order of flows by time was right for 84% of the pairs instead of 90%. The score counted only how much data goes through, and sorting, working with texts and saving take longer than that says. Now they count extra.

## What counts extra

Measured with DuckDB 2.0.1 on one core. Going through a byte took 0.57 billionths of a second there, and everything else is written as the number of bytes that take as long:

| Work | Counts as |
|---|---|
| Sorting | 150 bytes for each row, and 4 times the size of the row |
| Finding equal values, for `GROUP BY` | 5 bytes for each row with few groups, up to 250 with many millions |
| The same for a join | 5 to 120 bytes for each row |
| Functions on texts | From half of the text (`LIKE`) to 40 times (`regexp_replace`). Comparing two texts letter by letter: 5 for each pair of letters |
| Other functions | 40 bytes for each row, and nothing for `+` or `sum` |
| Taking a CSV file apart | 5 times its size |
| Saving the result | 8 times its size, only for steps that are saved |

## How it is tested

[`flows.py`](flows.py) has 24 new flows with other data. An agent wrote them that was told not to read the estimator or its tests, and whoever built the score has not seen them. They ran once, one after the other, when the score was finished. [`measure.py`](measure.py) compares the score with the processor time.

The score was built with the flows of `04-data-sizes/dev.py` and with measurements of single operations.

## Targets, set before any of the 24 flows ran

| | Target |
|---|---|
| **Order:** of two flows where one takes at least 3 times as long, that one also has the higher score | 90% of such pairs |
| **Size:** the score, turned into seconds with the speed above, is within a factor of 4 of the time | 18 of 24 flows |
| **Speed:** preflight for one flow, on the owner's computer | At most 5 seconds |

The second one is new. The score does not promise seconds, but it should not be far off for one kind of work.

## Result, 24 December 2026

Ran once, with the score of commit bfc0370, on the owner's computer in WSL while only its usual services were running. The old score is the one before this change (397a83a).

| | Target | New score | Old score |
|---|---|---|---|
| **Order** of pairs with 3 times the time | 90% | **93%** (193 of 207) | 82% (169) |
| **Size** within a factor of 4 | 18 of 24 | **19 of 24** | 4 of 24 |
| **Speed**, slowest answer | 5 s | **2.9 s** | 3.2 s |

All three targets were met. For pairs with only twice the time, the order was right for 91% (old: 80%).

- **Nearly all flows take longer than the score says**, half of them about twice as long. On the flows used while building it, that was less so.
- **"Products with nearly the same name" is far off**: 26 seconds of work, and the score says 0.7. The others outside the factor of 4 are "dearest products", "machine readings smoothed", "words of the encyclopedia" and "interest per category and device", by up to 8 times.
- The time comes from one run of each flow. The agent that wrote the flows saw most of them vary by 1.5 to 3 times on a busy computer.

These flows are used up now. The next change of the score needs new ones.

A review afterwards found mistakes in what a join and a limit count, and they were corrected (966f78f). The scores of the 38 flows used while building stayed exactly the same. The unseen flows were not run again, so the table shows the score before that correction.
