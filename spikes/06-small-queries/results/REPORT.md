# Exam of small queries, run once on 26 December 2026

Version: `/tmp/s25/join`, commit b14712225120, nothing changed in it. Sealed files unchanged before and after (SHA256SUMS e1559a4462a523a2). All ten targets were met.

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

The one that missed target 8 is "highest reading of each meter", 5.27 times too high.

## All cases

In MB. "Too low" is work divided by price, so above 1 the price was too low. "Too high" is price divided by work.

| Case | Size | Price | Work | Too low | Too high | Work in the 5 runs |
|---|---|---|---|---|---|---|
| first rows of a small list | small | 57 | 45.4 | 0.80 | 1.26 | 43 to 54 |
| first rows of a large csv | small | 457 | 297.8 | 0.65 | 1.53 | 286 to 315 |
| how many orders | small | 162 | 149.2 | 0.92 | 1.09 | 141 to 168 |
| how many rides | small | 19 | 7.8 | 0.41 | 2.43 | 6 to 10 |
| from when to when | small | 27 | 12.5 | 0.46 | 2.16 | 5 to 17 |
| which kinds are there | small | 101 | 170.2 | 1.69 | 0.59 | 144 to 182 |
| what is empty | small | 144 | 132.0 | 0.92 | 1.09 | 129 to 139 |
| last twenty bookings | small | 146 | 126.6 | 0.87 | 1.15 | 125 to 162 |
| spent per category | small | 118 | 69.6 | 0.59 | 1.70 | 51 to 101 |
| pantry soon bad | small | 24 | 10.4 | 0.43 | 2.32 | 7 to 23 |
| rates side by side | small | 76 | 102.2 | 1.34 | 0.74 | 92 to 121 |
| rate change to the day before | small | 81 | 73.5 | 0.91 | 1.10 | 64 to 84 |
| products by price | small | 80 | 52.8 | 0.66 | 1.51 | 48 to 57 |
| titles that look alike | small | 408 | 356.9 | 0.87 | 1.14 | 326 to 361 |
| stock value | small | 67 | 48.1 | 0.72 | 1.39 | 45 to 78 |
| nearest stops | small | 113 | 40.6 | 0.36 | 2.78 | 30 to 50 |
| wettest months | small | 210 | 141.4 | 0.67 | 1.49 | 130 to 144 |
| week around each day | small | 211 | 177.2 | 0.84 | 1.19 | 164 to 187 |
| survey answers by town | small | 857 | 514.0 | 0.60 | 1.67 | 495 to 533 |
| survey one question | small | 858 | 500.0 | 0.58 | 1.72 | 479 to 567 |
| survey as a long list | small | at least 854 | 830.2 | 0.97 | 1.03 | 809 to 878 |
| customers without names | small | 297 | 260.5 | 0.88 | 1.14 | 235 to 262 |
| customers per town | small | 25 | 11.0 | 0.44 | 2.27 | 8 to 24 |
| customers in order | small | 76 | 63.6 | 0.84 | 1.19 | 53 to 74 |
| words in reasons | small | at least 72 | 83.7 | 1.16 | 0.86 | 79 to 93 |
| account balance | small | 174 | 178.3 | 1.02 | 0.98 | 159 to 192 |
| invoice numbers | small | 160 | 144.8 | 0.90 | 1.11 | 133 to 152 |
| app systems | small | 112 | 176.8 | 1.58 | 0.63 | 169 to 206 |
| orders of each month | small | 176 | 159.6 | 0.91 | 1.10 | 152 to 169 |
| orders with town | small | 449 | 453.6 | 1.01 | 0.99 | 422 to 500 |
| sales by kind | small | 477 | 397.0 | 0.83 | 1.20 | 366 to 441 |
| bought together | small | 526 | 431.5 | 0.82 | 1.22 | 397 to 455 |
| customers who never ordered | small | 337 | 263.4 | 0.78 | 1.28 | 260 to 292 |
| all lines by amount | small | 641 | 492.3 | 0.77 | 1.30 | 456 to 495 |
| latest order of each | small | 199 | 217.2 | 1.09 | 0.92 | 209 to 224 |
| receipts made tidy | small | 871 | 619.0 | 0.71 | 1.41 | 617 to 678 |
| one receipt | small | 625 | 485.7 | 0.78 | 1.29 | 469 to 502 |
| reviews about delivery | small | 311 | 244.2 | 0.79 | 1.27 | 239 to 265 |
| length by stars | small | 112 | 67.1 | 0.60 | 1.67 | 61 to 69 |
| reviews cleaned up | small | 845 | 959.5 | 1.14 | 0.88 | 913 to 1005 |
| reviews put together | small | 70 | 77.9 | 1.11 | 0.90 | 75 to 89 |
| words in reviews | small | at least 722 | 307.3 | 0.43 | 2.35 | 290 to 410 |
| who has a book too long | small | 324 | 274.8 | 0.85 | 1.18 | 262 to 279 |
| read by the same member | small | 412 | 277.5 | 0.67 | 1.48 | 271 to 321 |
| baskets from json | small | at least 76 | 113.7 | 1.50 | 0.67 | 100 to 125 |
| events flat | small | 1200 | 1074.6 | 0.90 | 1.12 | 1045 to 1250 |
| good customers in two ways | small | 665 | 614.5 | 0.92 | 1.08 | 601 to 761 |
| songs and listeners | large | 594 | 842.2 | 1.42 | 0.71 | 814 to 889 |
| rides per hour and line | large | 279 | 136.9 | 0.49 | 2.04 | 134 to 142 |
| rides between zones | large | 151 | 76.8 | 0.51 | 1.97 | 64 to 82 |
| rides of a morning | large | 31 | 32.2 | 1.04 | 0.96 | 22 to 43 |
| next ride of a card | large | 3300 | 2676.3 | 0.81 | 1.23 | 2469 to 2724 |
| plays in order | large | 1600 | 1534.4 | 0.96 | 1.04 | 1453 to 1679 |
| listeners per artist | large | 264 | 424.1 | 1.61 | 0.62 | 394 to 475 |
| used per tariff and day | large | 769 | 299.3 | 0.39 | 2.57 | 288 to 322 |
| highest reading of each meter | large | 1300 | 246.9 | 0.19 | 5.27 | 242 to 261 |
| readings with a key | large | 5600 | 5067.3 | 0.90 | 1.11 | 5021 to 5307 |

## State of the computer

- Load (1, 5, 15 minutes) just before: 0.08, 3.08, 7.94. The two older numbers come from builds that ended before. Just after: 2.02, 2.61, 6.52, which is mostly the exam itself.
- The exam stopped in between twice. Other programs kept 0.6, 0.17 and 0.62 processors busy before the three parts.
- Starting a step took 56 ms (51 to 61), and 1 GB 0.60 s (0.58 to 0.64).
- Every run had one process that weighs and one or two that run steps. In no run did the numbers not fit, so weighing is not in the work.

## Doubts

- **1 GB took 0.60 s, and 0.49 to 0.54 s when the exam was written.** The computer was slower by a fifth, and why is not known. With 0.50 s the work would be a fifth larger. The marks would be the same, but 5 would be 0.99 GB instead of 0.83, so a good part of that distance to the limit of 1.1 may be the computer and not the weights.
- **Nothing else turns a mark.** Worked out afterwards, without changing the result: a start 5 ms shorter or longer, the largest or the smallest of the 5 runs, and counting the "at least" cases too all give the same marks. The 20 MB of allowance made no difference either.
- Work below about 20 MB is hardly more than what the measurement can be off by. That is so for "how many rides", "from when to when", "pantry soon bad" and "customers per town".
- cargo built the program again before the exam, because it was started with other settings than in `j.sh`. It is the same commit in the same build folder. `measure.py` does not pass `CARGO_TARGET_DIR` on, so I set that folder in a cargo home of my own, `/tmp/s25/exam-small-run/cargo`. The script itself was not changed.
- The practice queries ran once before, to see that the script can read this version and tell weighing from running.
- The checksums show that nothing was changed, not that nobody has read the cases.
- One computer, in WSL, with the development build.

Weighing is not counted, as decided before the run. For information: all preflights together took 24.8 s of processor time, and one run of all cases 17.5 s including their starts.

All printed lines are in `/tmp/s25/exam-small-run/output.txt`, all numbers in `exam.json`. The cases are used up.
