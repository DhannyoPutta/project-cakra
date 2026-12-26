# Test 2.5b: does the price of a small query match its work?

An agent pays for a query before it runs, as an amount of data. Small queries weigh too little today, so a wallet gives a tenth of itself for free (D27). This exam says whether that tenth can go.

**State: agreed on 25 December 2026, run once on 26 December 2026. The cases are used up**, and the next change of the weights needs new ones.

## What is in here

| File | |
|---|---|
| `cases.py` | 57 cases, 47 small and 10 larger, and a few practice queries that are not in the exam |
| `make_data.py` | Makes the invented data, the same every time. 63 bytes to 47 MB for each file, about 200 MB together. `measure.py` adds a file of 512 MB to find out how long 1 GB takes |
| `targets.json` | The targets as numbers |
| `measure.py` | Runs the exam and judges it. What the program prints is read in one place, `read_price` |
| `check.py` | Runs each case with DuckDB alone, to see that it works |
| `guesses.py` | What guesses without any thought would score |
| `SHA256SUMS` | Checksums of the files above and of the data. Not of this README, because the result goes in here |

A case is small because of what it reads, and `cases.py` lists which are. That was fixed before anything was measured with Cakrawala.

## What is compared

**Price**: the total that `cakrawala preflight --all` prints in a fresh copy of the project, before anything ran. It must not come from an earlier run.

**Work**: the processor time of the processes that run the steps, turned into data.

- Linux keeps a clock of processor time for every process. The script reads it about every half millisecond until the process ends. It is not the clock of the wall, so the jumps of WSL do not matter.
- A process that weighs is told from one that runs a step by the files it has open: only the second has some in `.cakrawala`. If the numbers of processes do not fit together, the table shows it.
- What starting takes is taken off, because D27 does not count it as data. It is measured with a step that is only `SELECT 1`. Opening a CSV file, working out its columns and saving more than one row are not in that, so they count as work.
- 1 GB is the time that DuckDB alone needs on one core to add up 512 MB of numbers from an unpacked Parquet file, scaled to 1 GB. This is the same idea as in `spikes/05-sorting`, which found 0.57 seconds. The work of 1.2 seconds in D27 that is worth 2.4 GB means 0.5. Here it was 0.49 to 0.54.
- Each case runs 5 times in a fresh copy, in rounds with another order each time, and the middle one counts. All of it stays on 4 processors.

## How much the measurement varies

Measured with the practice queries, five sessions of 5 repeats:

- Starting a step: 47 to 52 ms in the middle, single ones 44 to 130 ms.
- A tiny query (work of 10 to 25 MB): single runs lie 5 to 20 MB apart. The middle of 5 moved by up to 15 MB between sessions, and by 21 MB for a project with several steps. One millisecond is 2 MB.
- A query with work of about 440 MB: the middle moved by 3% between sessions, and single runs by 4 to 9%.

So differences below 20 MB say nothing, and the targets for single queries allow for that.

## Targets (agreed)

"Too low" means that an agent gets work for nothing, and "too high" that an honest agent pays for nothing. 20 MB are allowed on top everywhere for single queries, which is what the measurement can be off by.

| | Target | Reason |
|---|---|---|
| 1 | Small: price at least half of the work, for 90% | Twice is what one query can be off without a wallet of 1 GB being worth clearly more |
| 2 | Small: no price below a quarter of the work | One bad kind of query is enough, because an agent can repeat it |
| 3 | Small: price at most 3 times the work, for 90% | Too high costs an honest agent something, but breaks no promise, so it may be off by more |
| 4 | Small: no price above 8 times the work | Otherwise one ordinary query empties a wallet |
| 5 | All small ones together: work for at most 1.1 GB for each 1 GB of price | The same 1.1 as in the ten tries of an agent (D27) |
| 6 | All small ones together: price of at most 2 GB for each 1 GB of work | So that target 5 is not reached by making everything dear |
| 7 | 10 small ones in a row, drawn 10,000 times: work at most 1.5 times the price, in 95% | A sum over all can hide that the dear ones pay for the cheap ones |
| 8 | Larger: within 3 times in both directions, 8 of 10 | A repair for small queries must not spoil the others |
| 9 | No number, or only "at least": at most 5 of 57 | These pay on the way, so they are left out of 1 to 8. Without a limit, saying "at least" everywhere would pass. A few cases make rows out of lists, where that is honest |
| 10 | Slowest preflight: 5 seconds | As in `spikes/05-sorting` |

**The free tenth can go if 1, 2, 5, 7 and 9 are met.** The others say whether the weights are also fair and useful. The exam as a whole is passed only with all ten.

Three times and eight times are judgements, not measurements. The owner may want them stricter.

### What guesses would score

The work was taken from DuckDB alone here, so these are rough. Target 9 and 10 are met by any guess.

| Guess | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | Met, of 10 |
|---|---|---|---|---|---|---|---|---|---|
| Size of the files | 6 of 47 | 31 | 47 of 47 | 0 | 31 GB | 0.03 GB | 0% | 3 of 10 | 5 |
| 10 times the size | 17 | 10 | 46 | 1 | 3.1 GB | 0.32 GB | 3% | 3 | 4 |
| The same price for all (the mean) | 42 | 0 | 36 | 4 | 1.00 GB | 1.00 GB | 96% | 5 | 6 |
| 50 MB and 20 times the size | 42 | 4 | 45 | 2 | 1.12 GB | 0.89 GB | 81% | 7 | 4 |
| Best line through the answers (100 MB and 20 times the size) | 42 | 0 | 43 | 2 | 0.88 GB | 1.14 GB | 98% | 6 | 7 |
| The right answer, always a third too low | 47 | 0 | 47 | 0 | 1.50 GB | 0.67 GB | 78% | 10 | 8 |

The last but one knows the answers and still misses three targets.

## Running it

1. The owner agrees to the targets. Write the date into a file `AGREED`.
2. Leave the computer alone. Then `python3 -I make_data.py` and `python3 -I measure.py REPOSITORY`. It stops after about 100 seconds and goes on when it is started again, until it prints the targets. It refuses to start if something was changed, and to go on with another commit.
3. `python3 -I measure.py REPOSITORY --self-test` tries the script with the practice queries, before that.
4. A crash of the script may be repaired and repeated, with the change written down here. A bad score may not.
5. A case that Cakrawala refuses to run is left out and named here. With more than 3 of them, the exam does not count.
6. If the line with 1 GB says that something disturbed it, delete `results/exam.json` before looking at the prices, and say so here.

It needs Linux, the DuckDB program 2.0.1 and Python 3.11.

## Limits

- One computer, one kind of processor, the development build.
- JSON is only there as text inside CSV and Parquet, because a `.json` file cannot be read as a table in a project.
- No files from the web, no databases, no recursive queries, no Python. Nothing about several queries at once.
- Nothing about the wallet itself. That stays with the ten tries of a real agent.
- Cases were tried with DuckDB alone and not with Cakrawala, so it is not certain that it accepts all of them. The rarer kinds of SQL were tried with practice queries.
- Whoever wrote this had read D20, D22, D23 and D27 and the two older READMEs, which say in general what a weight counts. The code was not read.

## Result

Ran once on 26 December 2026 with commit b147122. **All ten targets were met.**

| | Target | Wanted | Result | |
|---|---|---|---|---|
| 1 | Small: not more than 2 times too low | 39 of 43 | 43 of 43 | met |
| 2 | Small: more than 4 times too low | 0 | 0 | met |
| 3 | Small: not more than 3 times too high | 39 of 43 | 43 of 43 | met |
| 4 | Small: more than 8 times too high | 0 | 0 | met |
| 5 | All small ones together: work for 1 GB of price | at most 1.1 GB | 0.83 GB | met |
| 6 | All small ones together: price for 1 GB of work | at most 2.0 GB | 1.21 GB | met |
| 7 | 10 small ones in a row, work at most 1.5 times the price | 95% of draws | 100.0% | met |
| 8 | Larger: within 3 times both ways | 8 of 10 | 9 of 10 | met |
| 9 | No number, or only "at least" | at most 5 | 4 | met |
| 10 | Slowest preflight | at most 5 s | 0.9 s | met |

43 and not 47 small ones, because the 4 that say "at least" are left out of 1 to 7, as the README says.

- The farthest off: "highest reading of each meter", 5.27 times too high. The most too low: "which kinds are there", with work 1.7 times its price.
- 1 GB took 0.60 seconds this time, and 0.49 to 0.54 when the exam was written. With 0.50, target 5 would be 0.99 GB, which is still met.

All cases and doubts are in [results/REPORT.md](results/REPORT.md).
