# Exam of growth: report

## In short

Cakrawala can now read a Python step and say, before it has ever run, how its work grows when the data grows, and roughly how heavy it is. This exam tried that on 53 steps that whoever built it had not seen. It ran once, on 26 December 2026.

- **What it says about growth can be trusted.** It was never sure and wrong, in 53 steps.
- **It says "not known" too often.** It named the growth of 30 of 47 steps where that is possible, and the target was 33. Of the 16 whose work grows fastest it named 8, and the target was 11.
- **The grade before the first run is there too rarely.** It was right for 29 of 53 steps, and the target was 36. It gave no grade for 22 and a wrong one for 2, each off by one grade.
- **After the first run the grades hold.** 40 of 42 were as measured before, which is exactly the target. One of the other two may well be a mistake of this exam and not of Cakrawala, see the doubts at the end.
- **Steps that only load a large package count as light**, before and after the first run. An earlier version missed that.

**All in all: 10 of 13 targets met, 3 missed.** The exam as a whole is not passed. Its steps are used up now, and the next one needs new steps.

## First half, before any step ran (26 December 2026)

- Version: `/tmp/s25/join`, commit b14712225120e6f57da6dca39020c625c7940309, a build for development, in a home of its own.
- Exam: `SHA256SUMS` e50f2cffb37269cf, agreed on 25 December 2026. Steps, answers and targets were unchanged. It ran once, one step at a time, in 66 seconds.
- **Not all targets were reached: 3 of 11 were missed.**

| | Target | Result | |
|---|---|---|---|
| Names the growth | at least 33 of 47 | **30** | **missed** |
| The same for O(n²) and faster | at least 11 of 16 | **8** | **missed** |
| Sure and wrong growth, too low | 0 of 53 | 0 | met |
| Sure and wrong growth, too high | 0 of 53 | 0 | met |
| Says "not known" where that is honest | at least 4 of 6 | 5 | met |
| Right grade | at least 36 of 53 | **29** | **missed** |
| Sure and wrong grade | at most 8 of 53 | 2 | met |
| Off by two grades or more | 0 | 0 | met |
| Only loads a package: light | 4 of 4 | 4 | met |
| Slowest answer for one project | at most 5 s | 0.94 s | met |
| Runs anything | never | never | met |

Without a target: growth not known for 22 steps (17 of the 47, and 5 of the 6 honest ones), grade not known for the same 22. Nothing was "near", and nothing said "at least".

### Sure and wrong

The growth was right for both.

| Step | Screen | Right |
|---|---|---|
| nearest_stop | medium, ~1.5 GB | light |
| balance_sheet | heavy, ~421 GB | medium |

### Not known, where the exam has an answer

Each line of the screen begins with "Its code does not tell."

| Step | What the screen gives as the reason | Right |
|---|---|---|
| holiday_calendar | how often this loop goes round | light, O(1) |
| file_card | how much `ParquetFile` does | light, O(1) |
| dry_spells | how often this loop goes round | medium, O(n) |
| shop_summary | depends on how many different values there are | light, O(n) |
| busy_hours | how often this loop goes round | medium, O(n) |
| spend_by_city | depends on how many different values there are | light, O(n) |
| night_prices | how large something gets | medium, O(n) |
| bonus_rules | it makes new code while it runs | medium, O(n) |
| fare_tree | how much `hour` does | medium, O(n log n) |
| first_purchases | depends on how many different values there are | heavy, O(n²) |
| customer_letters | depends on how many different values there are | heavy, O(n²) |
| neighbours | depends on how many different values there are | light, O(n²) |
| category_paths | how often this function calls itself | light, O(n²) |
| lonely_stops | how much `nearest` does | heavy, O(n²) |
| quickest_ways | depends on how many different values there are | heavy, O(n³) |
| best_presents | depends on a number in the data | medium, O(2ⁿ) |
| temperature_curve | how much `predict` does | medium, O(n³) |

### The six honest steps

"Not known" for page_rank, typical_day, word_counts, fill_minutes and linked_groups. For demand_curve the screen said light, O(n). That is what was measured, so it counts as neither right nor wrong for the growth, and its grade is right. The growth of page_rank, typical_day, word_counts, fill_minutes and linked_groups costs nothing, but their missing grades count in "right grade".

### What was changed

Only `reading.py`, one line, before the first question of the exam. The screen now has the word "guess" behind the growth, and the reader left such lines out. The pattern for the end of a line went from `\s*$` to `[\w\s]*$`. It was found with the example of the cafe, which is not in the exam.

### Doubts

- The three missed targets are missed by 3, 3 and 7 steps. No single doubtful answer changes that.
- Some answers can be argued about. For bonus_rules, the exam asks for O(n), although the rule is text that becomes code. For the steps with "how many different values", the growth depends on the data as well as the code. Those are first_purchases, customer_letters, neighbours, quickest_ways, shop_summary and spend_by_city.
- The two wrong grades: nearest_stop took 0.10 seconds when it was measured and medium begins at 0.57. balance_sheet took 13 seconds on 4 processors and 25 on one, and heavy begins at 57. Both are far enough from the limit.
- The load of the computer was 5.7 at the start, because the program had just been built again for the version check. Only the times of the answers could suffer from that, and they are far below the limit.
- Before step 2.5b existed, five steps were shown to `preflight` to learn the layout: first_purchases, holiday_calendar, lonely_stops, fare_model and savings_odds. Three of them are "not known" now.
- Every result was compared with the raw screens in `/tmp/s25/exam-growth-run/work/said`.

## Second half, after the first run (26 December 2026)

The same version and home. The coordinator gave the approval for this project, as the owner allowed. Cakrawala asked for no other. 42 steps ran once, one after the other, and all of them ended well. Then `preflight --all` was asked once.

| | Target | Result | |
|---|---|---|---|
| The grade is the measured one | at least 40 of 42 | 40 | met |
| Only loads a package: light | 4 of 4 | 4 | met |

The two that do not count as right:

| Step | Screen | Right, as the exam was set |
|---|---|---|
| balance_sheet | heavy, 228 GB | medium |
| fare_model | at least light, 108 MB | light |

For fare_model the grade itself agrees. "At least" counts as neither right nor wrong. The screen gives the reason: "Most of the time in its last run it did nothing, and its work does not show that."

Growth has no target here. Where the code had told it, the screen still shows it. Where it was not known before, it still is.

### What took how long

- All 42 steps: 10 minutes, from 01:13 to 01:23.
- The first step: 2 minutes and 20 seconds, for one that does almost nothing. That was getting the packages. The folder for packages grew from 0.7 to 1.4 GB, although they could be installed from it without a network before. The network itself was not watched.
- balance_sheet: 3 minutes and 27 seconds. The report of the first half had expected 13 to 25 seconds.
- Each of the others: 3 to 16 seconds, with starting the program.

### Doubts

- **The answer "medium" for balance_sheet is probably not right for a step that runs in Cakrawala.** It took about 14 seconds again when it was repeated outside of it, after the exam. The same code did 6 to 17 times as much work there when each piece of memory was given back at once and asked for again, with 100,000 and 200,000 rows. That would explain the 3 minutes. Whether Cakrawala really runs steps that way was not looked up, because its code is closed to the examiner.
- **The numbers above stay as they are**, because answers are not changed after an exam. With "heavy" as the answer, the first half would have 30 right grades and 1 wrong one, and the second half 41 of 42. No target would change from missed to met or the other way round.
- 40 of 42 is exactly the target, so one more miss would have failed it.
- The load of the computer was between 5 and 7 during the run. The grades come from processor time and most are far from a limit, so this should not matter.
- `exam.py` printed "not all targets reached" at the end of the second half. That line counts both halves together, and the misses are those of the first.
