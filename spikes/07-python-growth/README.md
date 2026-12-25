# Test 2.5b: can Cakrawala read from Python code how its work grows?

**Status: ran once on 26 December 2026, with commit b147122. 10 of 13 targets were met and 3 missed. The result is in [REPORT.md](REPORT.md). These steps are used up now.** They were set on 25 December 2026, and the owner agreed to the targets before the run.

Before a Python step has ever run, `cakrawala preflight --all` will say how its work grows with the rows of its inputs and roughly how heavy it is, or that it does not know. This test has 53 steps that whoever builds that has not seen. Whoever wrote them has not seen the code of Cakrawala or its history. The brief did not say how the reading of code will work.

## The steps

[`cases/`](cases) has one Python file for each step, and [`cases.py`](cases.py) says what it gets. The data is invented by [`tables.py`](tables.py). They use plain Python, Polars, pandas, numpy, scipy, scikit-learn, pyarrow and matplotlib.

- **47 steps have an answer that the code tells**, sometimes together with the data. In many of them the first look is wrong: loops inside loops that see each row once, and single lines that compare everything with everything.
- **For 6 steps "not known" is the honest answer**, because a setting, another program or the values decide.
- **4 steps only load a package inside `run`** and do almost nothing with it.

| True growth | Steps | | True grade | Steps |
|---|---|---|---|---|
| O(1) | 8 | | light | 21 |
| O(n) | 20 | | medium | 23 |
| O(n log n) | 9 | | heavy | 7 |
| O(n²) | 12 | | extreme | 2 |
| O(n³) and O(2ⁿ) | 4 | | | |

## What counts as true

[`answers.py`](answers.py) has the growth and the reason, and [`measurements.json`](measurements.json) what was measured with [`truth.py`](truth.py). `python make_truth.py` shows both next to each other.

- **Growth is with the rows, and all inputs of a step grow together.** Settings stay as they are. With the rows, customers, contacts and places grow too. Shops, products, cities and weather stations do not.
- **The growth comes from reasoning, and measuring checks it.** Each step with rows ran with 3 to 5 sizes on one core. Measuring cannot tell O(n) from O(n log n).
- **The grade is for one size**, given in `cases.py`. It comes from processor time without loading packages. 1 GB of data is 0.57 seconds on this computer ([test 2.2b](../05-sorting/README.md)), so medium begins at 0.57 seconds, heavy at 57 and extreme at 5,700. Every step is at least 2.9 times away from each limit.
- **8 of the 9 heavy and extreme steps were too long to run whole.** Their time is worked out from the largest size that ran. For the ninth, whose work depends on a setting, the setting was 100 times smaller.

## How an answer is judged

- **Right**: the same growth, or the same grade. For growth above O(n²), "worse than O(n²)" is right too.
- **Near**: O(n) for O(n log n) or the other way round. This is not right, but it is not counted as wrong either, because the difference is too small to mislead or to measure.
- **Not known** and a true "at least" are neither right nor wrong.
- **Sure and wrong**: everything else. Too low and too high are counted apart.
- For the 6 honest steps, naming the growth that was measured is neither right nor wrong. For one of them the worst case is accepted in the same way.

## Targets, set before the run

| | Target | Always "not known" | Always O(n), medium | Why this number |
|---|---|---|---|---|
| **Names the growth** | 33 of 47 | 0 | 17 | 70%. `cakrawala try` may run the step and named 12 of 18, or 67% |
| The same for O(n²) and faster | 11 of 16 | 0 | 0 | These matter most, and the easy steps should not hide them |
| **Sure and wrong, too low** | 0 of 53 | 0 | 16 | The plan says "never sure when it is wrong". Too low is the dangerous side |
| **Sure and wrong, too high** | 0 of 53 | 0 | 8 | The same promise |
| **Says "not known" where that is honest** | 4 of 6 | 6 | 0 | Two may be named by luck |
| **The right grade** | 36 of 53 | 0 | 23 | 68%. "Roughly how heavy" has to be clearly better than always one grade |
| A sure and wrong grade | at most 8 of 53 | 0 | 30 | 15%. Without running, the time for a row is a guess |
| Two grades off or more | 0 | 0 | 2 | An extreme step must not look medium, nor a heavy one light |
| **Only loads a package: light** | 4 of 4 | 0 | 0 | Promised, because step 2 missed it |
| **After the first run: the measured grade** | 40 of 42 | 0 | 22 | 95%. Learned grades reached 14 of 15 before |
| After it, only loads a package: light | 4 of 4 | 0 | 0 | The same promise |
| Slowest answer for one project | 5 s | | | As in tests 2.2 and 2.2b |
| Runs anything | never | | | Preflight runs nothing. One step would leave a file behind |

"Always O(n²), medium" names 12 of 47, and all 12 that are O(n²), but is sure and too high for 36. Only an answer that looks at the code can reach all targets, and "not known" everywhere fails three of the first eight.

## Running it

`reading.py` no longer matches `SHA256SUMS`: one pattern in it was repaired before the first question, see the report. The scripts need the packages of the exam: `uv run --isolated --frozen --project packages python exam.py ...`.

1. Check that the owner agreed to the targets and write the commit here. `exam.py` refuses to start if a step, an answer or a target changed since `SHA256SUMS` was written. The targets that count are in `targets.json`. A change in `reading.py` is allowed and mentioned.
2. `python exam.py before WORK "PROGRAM"` asks about each step in a project of its own. It uses fresh folders for approvals and learned grades.
3. `python exam.py after WORK "PROGRAM"` puts the 42 short steps into one project. The owner approves it in a terminal, and the same command then runs each step once and asks again.
4. Every screen is kept in `WORK/said`. If the layout changed, repair [`reading.py`](reading.py) and use `python exam.py again WORK`.

The script was tried with a stand-in program that knows the answers, and every project passes `cakrawala check`. While setting the exam, five of the steps were shown once to `preflight` as it was on 25 December 2026, before step 2.5b, to learn the layout of its screen. It said "not known" for all five.

## Weak spots

- The computer was busy while measuring, so single times are off by up to about twice. The distance to the limits allows for that.
- For steps with several inputs or groups, the code alone does not say that all of them grow. The rule above decides it.
- Nothing here uses the network, a graphics card, `for_each`, files of text or folders as input, or a package outside the list.
- After one run Cakrawala cannot know the growth (D26), so part two looks only at grades.
