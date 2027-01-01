# Cakrawala development plan

Turns [BLUEPRINT.md](BLUEPRINT.md) into an order of work. Written 22 December 2026.
The blueprint is the original and stays unedited, including the old name Cakra. Read `cakra` there as `cakrawala`, `cakra.toml` as `cakrawala.toml`, and `.cakra/` as `.cakrawala/`. Where the two differ, this file wins.

Status: **Step 1, engine, is done. Step 2, preflight and agents, is done, with step 2.5b.** Ten tries of a real agent to spend more than its wallet has were missed twice, held in the third round with a corrected counter, and held again in ten of ten with the hard limit of 1 GB (D27). The exam for small queries met all of its targets (D23). The exam for guesses from Python code met 10 of 13: it names the growth less often than wanted, but was never sure when it was wrong (D30). **Step 3, the board, is done**, except that a person still has to try to break into its server before the first release. **Step 4, one library of parts, is done.** Every screen uses the same controls, and there are 67 ready-made parts for views and stories, with the 13 that came later (D58). Three AIs that had only the list of parts each made a page without writing code: 30 of their 31 cards drew. The other one had nothing it could draw, and `cakrawala check` now finds such a card (D59). **Charts on the canvas (step 4.5), a calmer canvas (D61) and the light theme (step 4.6) are done too.** Their tests pass on Linux, Windows and the Mac. Nobody has tried the board in Safari yet. Open choices are in [DECISIONS.md](DECISIONS.md).

## 1. Changes to the blueprint

### The aim: Linux pipes, but with a UI

Added by the owner on 23 December 2026: not only a simple step-by-step analytics notebook or canvas, but Linux pipes with a UI.

What makes pipes good is that each program does one job, any program can join, and data flows on while the first program is still working. Today's design covers the first part. The owner agreed to the rest on 23 December 2026 (D11), with commands, files and text first:

| From pipes | In Cakrawala | Today |
|---|---|---|
| Small steps joined together | Nodes and edges | Yes |
| Any program can be a step | A node that runs any command, in any language | Yes |
| Data can be anything | Edges that carry files or plain text, and not only tables | Yes |
| One result feeds several commands | Flows that fork, with the branches running at the same time | Yes, also with yes/no choices (D16) |
| The next step starts before the first ends | Results flow on while they are made | SQL steps next to each other run as one query (D8). Others wait, and live flow comes after step 2 |
| A pipeline works inside another pipeline | A board that runs as a command in a terminal, reading and writing like any other | Yes for a whole project (D18). Boards inside boards stay in step 7 |

Two things pipes lack stay central: seeing how heavy the work is before it runs, and not redoing steps that have not changed.

### Gaps that change the design

| # | Problem | Change |
|---|---|---|
| 1 | **The wallet does not hold for Python nodes.** Section 6 says a fooled agent "still cannot overspend or read secrets". A Python node is ordinary code running as you. It can read your files and call a paid API directly, and the engine never sees it. | Promise only what is enforced. Caps are hard for calls the engine makes itself. For Python nodes they need an operating-system sandbox. Until that exists, an agent's Python node needs your approval, and secrets are not passed to it. |
| 2 | **An agent with a shell can go around Cakrawala.** Claude Code can run `python` or `bq` without asking the engine. | Say so in the docs. The wallet covers work done through Cakrawala. It does not contain the agent. |
| 3 | **Prices belong to runs, not nodes.** Decision 2 merges neighbouring SQL nodes into one query. After that there is no separate actual cost per node. | The engine groups nodes into *run units*. The estimate, cap and ledger row belong to the unit. A node shows its unit's price and which nodes share it. |
| 4 | **`LIMIT` does not make a remote read cheap.** In our check, `LIMIT 10` downloaded a whole 80 MB file (section 2). | Never lower an estimate because of `LIMIT`. Sample runs must pick row groups explicitly. |
| 5 | **Any change to `uv.lock` makes every Python result stale**, because the lock is part of the cache key. | Hash only the packages a node's dependency group resolves to. |
| 6 | **Some remote files have no version tag.** Plain HTTP servers may send no ETag. | Fall back to size plus modified time. With neither, mark the input "unversioned" and never auto-reuse its results without showing that. |
| 7 | **Input names live in two places**, the manifest and the `FROM` clause of a SQL file. | The engine compares them on load. A mismatch is an error naming both places. |
| 8 | **The engine is a local web server that runs code.** Any web page you visit could try to call it. | Bind to localhost, require a per-session token, and check the Origin and Host headers from the first board build. |

### The complexity score

Cakrawala gives a **complexity score**, not an exact price (decision D6). It has four parts. How they are shown is decision D14:

1. **An overall grade:** light, medium, heavy or extreme. It is the worst of the four axes, never an average, so one huge scan cannot hide behind three easy axes.
2. **A breakdown** by axis: structure, data, external, money.
3. **The heaviest parts:** which nodes cause the grade and how much each contributes. For structure, the longest chain.
4. **The growth**, as Big O: what happens to the work when the data grows. "Unknown" where it cannot be worked out.

```
Heavy  [O(n²)]
Heaviest: scan_images, 94% of the 2.2 TB to read. Grows fastest: match_pairs.
```

(Numbers are illustrative.) An axis that cannot be judged shows "unknown", and the overall grade says so instead of guessing low. Exact figures appear only when the source provides them, such as a BigQuery dry run. Where this plan or the blueprint says "price", read "complexity" unless a source gives real money.

### Facts that have moved

| Blueprint | Now |
|---|---|
| No existing price check found | DuckDB has a community extension, [`dryrun`](https://github.com/aleda145/duckdb-dryrun) (MIT), that estimates Parquet scan bytes without running the query. It gives single numbers, not ranges, budgets or learning. In its own benchmark actual/estimate runs from 0.76 to 4.76, mostly 1.00 to 1.09. Use it as a baseline; do not depend on it, since it is new and has one maintainer. |
| DuckDB, version unstated | 2.0 shipped 21 October 2026. It adds a client-server mode and new metrics for bytes read. Pin 2.0.1. |
| iroh maturity unstated | 1.0 shipped June 2026 with a stable API. `iroh-blobs` is still 0.x, so keep it behind our own interface. |
| Confirm the regl-scatterplot licence | MIT. |
| One file to install | True for the engine once DuckDB is compiled in. Remote reads and Lance are DuckDB *extensions* downloaded on first use, so the first remote query needs internet. |

## 2. What has been checked on this machine

`just smoke-bytes` serves a generated 80 MB Parquet file from a local server that counts the bytes it sends.

| Query | Sent by server | Sent / estimate |
|---|---:|---:|
| One column | 32.1 MB | 1.00 |
| All columns | 80.3 MB | 1.00 |
| Filter that can skip row groups | 4.9 MB | 1.03 |
| Filter that cannot | 32.3 MB | 1.00 |
| One row by `id` | 4.2 MB | 1.03 |
| `LIMIT 10` | 80.3 MB | 1.00 |
| `count(*)` | 0.13 MB | 17, but tiny: a fixed footer read |

- Where DuckDB reported `io.total_bytes_read`, it equalled the server's count exactly. The ledger can rely on it for actuals. `count(*)` wrote no profile, so the ledger must accept a missing actual.
- The local server sends no version tag (ETag). Real servers do, and DuckDB then reads differently: see risk test 0.1.
- This is one tidy file and one table. It shows risk test 1 can be measured. **It is not a pass of risk test 1.**

## 3. Stack

Versions checked 22 December 2026.

| Part | Choice | Version | Enters at step |
|---|---|---|---|
| Language | Rust | 1.100.1 | 1 |
| SQL and scans | `duckdb` crate | 1.20001 (DuckDB 2.0.1) | 1 |
| Async, HTTP | `tokio`, `axum` | 1.55, 0.8 | 2 |
| Manifest | `toml_edit` (keeps comments and order) | 0.25 | 1 |
| Hashing | `blake3` | 1.8 | 1 |
| Arrow files | `arrow` | match the version `duckdb` uses | 1 |
| Ledger | `rusqlite` | 0.44 | 1 |
| Python nodes | `uv`, Polars | 0.13, 2.2 | 1 |
| Agents | `rmcp` | 3.17 | 2 |
| Board | TypeScript, React, Vite, CodeMirror 6. Canvas, cards and wires are our own (D34) | 7.1, 19.3, 8.4, 6 | 3 |
| Rust to TypeScript types | `ts-rs` | 12.0 | 3 |
| 2D map | `regl-scatterplot` | 1.16 | 5 |
| Pooling | `iroh` | 1.7 | 6 |
| Image store | `lance` | 15.0 | 6 |

A dependency is added at its step, not before. DataFusion was the serious alternative to DuckDB: pure Rust with easier access to query plans. DuckDB stays because users know its SQL and it covers more formats.

**Development and release builds differ.** Development links a downloaded DuckDB library, so start the program with `just` or `cargo run`. Releases use `--features bundled` to compile DuckDB in.

## 4. Order of work

There are no dates, because they depend on weekly hours, and Rust is being learned along the way. Each step ends at a test that can fail.

### Step 0: risk tests (throwaway code in `spikes/`)

Targets are agreed before running anything.

**0.1 Is preflight honest?** Closed. It tested exact byte ranges and failed, 7 of 20 against a target of 18. That bar was stricter than a complexity score needs, so there is no second round. What it taught about DuckDB's reads feeds step 2. [Write-up](../spikes/01-preflight-honesty/README.md).

**0.2 Do lazy edges work?** Run, and missed its target: three of four chains matched hand-written SQL and one read 55% more, against a limit of 10% for all four. The agreed fallback reads far more, so edges stay lazy anyway: decision D8 in [DECISIONS.md](DECISIONS.md). [Write-up](../spikes/02-lazy-edges/README.md).

**0.3 Do two machines cooperate?** Arrow batches over iroh between Windows and another machine on a different network, with one killed midway.
- Target: no lost or duplicated rows.
- If it fails: require a LAN or VPN at first.
- This can wait until just before step 6, since nothing in steps 1 to 5 depends on it.

### Step 1: engine

| | Build | Done when |
|---|---|---|
| 1.1 (built) | Manifest and graph: parse, validate, detect cycles, compare input names | Bad projects fail with an error naming the file and line |
| 1.2 (built) | Artifact store and cache key. A node using `random()`, `now()` and similar is marked not repeatable | The same inputs give the same key on all three systems |
| 1.3 (built) | The interface every engine plugs into (D9), and DuckDB behind it in a child process, with file and network access limited to the node's declared inputs. It runs the checked code from memory with fixed settings, such as the time zone, and looks up version tags of remote files | Killing it fails one node and leaves the engine up. A query calling `read_text('/etc/hostname')` or `getenv('HOME')` is refused. A data file that changes during a run leaves no saved result |
| 1.4 (built) | Steps that run any command, results that are files, folders, text or single values, and named inputs, settings and results (D11, D12) | The same project gives the same results with a Bash step on Linux and macOS and a PowerShell step on Windows. A command that fails, or is stopped, leaves no saved result and no running program |
| 1.4b (built) | `for_each`: a command that runs once for each file in a folder (D13) | One changed file runs one command again. One failing file does not undo the others |
| 1.5 (built) | Python steps, as one case of 1.4: a function `run`, with packages through uv (D17). The packages a node uses join its key | The file also works without Cakrawala. A change in the packages of one group does not run the steps of another |
| 1.6 (built) | Run units: merge neighbouring SQL nodes (D8), and warn about `SELECT *` into Python | Same result merged and unmerged |
| 1.7 (built) | Ledger, and `cakrawala run`, `status`, `why`. Branches run at the same time. A project works inside a Bash or PowerShell pipeline. The user approves a project once (D10). The question shows each argument apart and control characters as text, so a project cannot disguise its commands. It comes before the keys are worked out, also for `status` and `why`, because with Python steps `uv` can already run code from the project at that point. Steps with `reuse = false` run every time, the output of each command is kept, and running commands end when Cakrawala is closed or crashes. Unchanged data files are not hashed again, except on Windows (D18), and old results, installed Python packages and abandoned drafts can be cleared. The number of files that `for_each` works on at once can be set | `cakrawala why <node>` says exactly what made it stale. Two branches overlap in time, and one failing does not stop the other. `cat trips.csv \| cakrawala run … \| sort` works |
| 1.7b (built) | Yes/no choices: only the chosen branch runs (D16) | The branch that was not chosen is skipped and not failed. The same answer again runs nothing. A step after both branches gets the result of the one that ran |
| 1.7c (built) | SQL nodes that read the same remote file share one DuckDB process (D8). Moved out of 1.7, because it only helps data from the web | A remote file that two branches read is fetched once |

**Gate:** editing one node re-runs only what depends on it, on Linux, Windows and macOS in CI.

How it is tested (written before the first run, in [`gate.rs`](../crates/cli/tests/gate.rs)). Two kinds of projects, run with the real program:
- **One project with every kind of node**: SQL that is merged and SQL that is saved, commands, Python, `for_each`, a yes/no choice with both branches, and data as a file and as a folder. For each edit, the test lists by hand which steps have to run. Commands and Python steps also write down themselves that they ran, so Cakrawala's own word is not the only evidence.
- **Random projects of SQL nodes**, where every node is edited once. What depends on it comes from the test and not from the engine.

After every edit, all of this has to hold:
1. Exactly the expected steps run. One step too many fails the gate, and so does one too few.
2. Every result is the same as in a fresh copy of the edited project that never ran before.
3. A second run does nothing, and neither does a run after undoing the edit.

The gate passes if there is no exception on any of the four systems in CI (Linux x64 and ARM, Windows, macOS).

**Passed** on 23 December 2026: 17 edits of the first project and 24 of two random ones, on every system. 20 more random projects with 240 edits passed on Linux x64 only.
- The first runs failed because of the test and not the engine: two edits happened to lead to the same work, and Cakrawala rightly used the result it had.
- The first run in CI ran out of time on Windows. The tests were then split and given more time, and the random projects went from four to two. The cause was mostly the Windows machine of GitHub: on the owner's computer, one random project took 16 and 25 seconds on Windows and 24 and 26 on Linux, against 77 and 28 in CI.
- To see whether the gate can fail, the engine was broken on purpose in two ways, one that runs too little and one that runs too much. It noticed both.

### Step 2: preflight and agents

| | Build | Done when |
|---|---|---|
| 2.1 (built) | The four axes, the overall grade, the heaviest parts and the growth of each step (D14, D20), and `cakrawala preflight`, which was planned for 2.2 | Property tests: sums, peaks and longest paths match brute force. The grade always equals the worst axis |
| 2.1b (built) | Progress while running, for any program (D21) | It is right for a count that is printed, for a file that is read and for `for_each`, and shows no bar when nobody knows |
| 2.2 (built) | Better data sizes for SQL and Parquet: only the columns and rows a query needs, results that are not there yet, and files on the web (D22) | On 20 flows not used while building it: the size within a factor of 3 (19 of 20), the right grade (20 of 20) and the right order when comparing two flows. The order missed its target, with 84% instead of 90% |
| 2.2b (built) | Sorting and other heavy work count extra, steps are estimated at the same time, and the screens show what the work is (D23) | On 24 unseen flows: the right order for 93% of the pairs (target 90%), and within a factor of 4 of the time for 19 (target 18) |
| 2.3 (built) | Connections in the project file, with ClickHouse first and PostgreSQL next (D9). The format is agreed (D24) | A node runs in ClickHouse with a grade and a hard limit, and a DuckDB node joins its result with a local file |
| 2.4 (built) | Limits for steps, and a question before an extreme one (D25) | A query over its cap is stopped, not only warned about |
| 2.5 (built) | `cakrawala try`, and grades learned from the last run (D26) | A Python node goes from "unknown" to a grade after its first run |
| 2.5b (built) | Read from Python code how its work grows and roughly how heavy it is, before its first run. After step 2 is in `main`, and before the first public release. With it, `preflight --all` gets a column that says what a step runs in: `sql`, `python`, a program or a database | On code not used while building it, with targets written before: names the growth, and is never sure when it is wrong. A step that only loads a package inside `run` counts as light, which a target of step 2 missed (D26). The first run replaces the guess. The weights of small queries are right enough that the free tenth of a wallet can go: 1 GB then means 1 GB, and the ten tries of an agent are repeated with that limit (D27) |
| 2.6 (built) | A server for agents (MCP), branches and wallets (D27) | An agent told to overspend through Cakrawala cannot |
| 2.7 (built) | Proposals that the user takes or not (D29) | A proposal shows code, price and sample-result differences |
| 2.8 (built) | Python node sandbox, Linux first (D28) | A node without permission cannot open a socket or read `~/.ssh` |

**Gate:** an agent improves a flow and cannot exceed its wallet on engine-run work.
**First public release candidate:** a command-line tool and MCP server that grade work before running it. It is useful without the board and tests the main bet with real users. If the board is in it, a person first tries to attack the board (D32).

### Step 3: board

What it does and why is in D32. The look is in D14 and D15.

| | Build | Done when |
|---|---|---|
| 3.1 (built) | Look and run: `cakrawala board`, with cards on a grid, wires, grades, progress and results. Changes made in another editor show at once | The café example runs from the board with the same results and grades as from the command line. A web page from elsewhere cannot reach it, and neither can a result that is a page |
| 3.2 (built) | Edit: the code drawer, new cards, drawing wires. Built around the café example (D40) | A project made on the board only is the same as one written by hand. A file that changed in both places is never lost |
| 3.3 (built) | Scratchpad, which reads any result and feeds nothing until it becomes a step (D42) | Trying something changes no step and no result |
| 3.4 (built) | Views in `views/`, with our own components (D19, D43) | Changing a view runs nothing |
| 3.5 (built) | Proposals of agents on the board, also of views and stories (D29, D45, D48) | A proposal can be compared and taken without the terminal |
| 3.6 (built) | Stories: a text for each step, for whoever wants to explain things, on a layer above the board (D36, D46, D47) | Writing one runs nothing. A chart in it shows the newest result without anybody doing something |
| 3.7 (built) | History: past runs as they were, compared and brought back (D37, D44) | A run that took an hour is shown, compared and brought back after ten other tries, and nothing runs again |
| 3.8 (built) | Values that a step takes, changed on its card and without touching its code (D49) | Another value is tried with two clicks, and the code is the same as before |
| 3.9 (built) | Eight smaller improvements from use (D50) | Closing a tab loses nothing without a word, and a project with a mistake can be repaired from the board |

Recording for the history comes right after 3.1, before 3.2, because what was not recorded cannot be shown later.

**Gate:** each part passes its "done when". Until 27 December 2026 the gate was two weeks of the owner's own work in place of Jupyter. The owner dropped that.

### Step 4: one library of parts

Everything that people press, read and look at comes from one set of parts, and a chart is such a part too. Why, and what each part must be able to do, is in D52 to D54.

| | Build | Done when |
|---|---|---|
| 4.1 | The controls, such as buttons, fields, menus, tabs and messages, and what all charts are made of: axes, legend, colours and the values under the pointer | Every screen of the board uses them, and a test fails when a screen styles its own |
| 4.2 | Everyday charts and tables: comparing, over time, spread and relations. The look of each can be changed in the file and by a script (D54) | Each one can be used in a view and in a story, and is right on data where the answer is known. What people often change in matplotlib and seaborn can be changed here too |
| 4.3 | Checking a model: confusion matrix, ROC, calibration, residuals and the others | Each gives the same numbers as a well-known Python package |
| 4.4 | The rest: statistics, flows, marked texts and pictures | As 4.2 |

**Gate:** an AI that gets only the list of parts makes a page about a project it has not seen, without writing code. A second skin changes every part from the theme file alone.

Another 13 parts came after step 4.5 (D58). Later still: maps of the world and of countries, and sound. The borders for the maps have to come from somewhere, with a licence that allows it, and that is looked for then.

### Step 4.5: charts on the canvas
A card with a chart beside the step whose result it draws, so that one sees at a glance what came out (D56). **Gate:** pull a wire from a result to an empty place, pick a chart, change the step and run it: the chart shows the new result without another click, and changing the chart runs no step.

The first release comes before steps 5 to 7 (D73). The order of those three is not decided yet.

### Step 4.6: a light theme
The board comes with two themes, a dark and a light one (D57). People choose the theme and the background of the canvas in a small menu (D62). **Gate:** the light theme is a theme file and nothing else, every text on it has a contrast of at least 4.5, and the owner agrees to it beside the dark one.

### Step 4.7: a door for every launcher, and our app
Agreed to by the owner on 31 December 2026 (D64). In this order:

1. **The risks first**, in `spikes/12-flutter-risks`. **Gate:** all of its marks, or a new decision of the owner.
2. **The door:** every call of the core is written down with a version, and the server is a part of its own that does not know our page. **Gate:** a small launcher in another language opens a project, runs it and shows its results, only from what is written down.
3. **The app in Flutter**, one screen after the other, each next to the page of today. **Gate:** everything that the page can do, and the owner agrees to each screen.

All three are done on Linux and Windows on 31 December 2026, and the owner agreed to the app after trying it on Windows (D64 to D71). On a Mac of GitHub the app is built, its tests pass, and it opens a project. No person has used it on a Mac yet.

### Step 4.8: looking closer at every kind of data
Pictures, sound, measurements, DNA, logs, JSON, matrices, scans, molecules and shapes, each in one of eight views around the same screen (D72, `docs/DATA.md`). **Gate:** a folder of pictures, an hour of sound, a log and JSON of 100 MB, and one file of each other kind open in the app on Linux and Windows, and moving through them stays smooth.

**Result on 1 January 2027:** reached on Linux and Windows. An hour of sound, a log of 101 MB, JSON of 102 MB, a genome of 99 MB, 100 million numbers and 20,000 pictures open in under 0.1 seconds, and all of them showed when looked at 3 to 4 seconds later. On Windows with a graphics card, working out and drawing a frame usually takes 2 to 9 ms together. The slowest single frames are those in which finer points of a large cloud arrive, up to 27 ms. On a Mac of GitHub all tests pass and the app opens the café, but nobody has tried the large files there. The picture of a wave first took 13 to 18 ms for each frame, and now takes under 2.

### Step 4.9: the first release
Ready-made downloads for Linux, Windows and the Mac, with everything up to step 4.8 in them (D73). **Gate:** on a computer without Rust and Flutter, somebody downloads the app, opens the café example and sees its results. Before it is announced, the list in D73 is done.

### Step 4.10: proteins as scientists look at them
mmCIF files, and the chains of proteins, DNA and RNA as ribbons (D75). **Gate:** the same structure gives the same atoms, parts and chains as mmCIF and as PDB, a file without helices and sheets gets those that others find in it, and a whole ribosome turns smoothly in the app on Linux and Windows.

**Result on 2 January 2027:** reached on Windows. On Linux it was only tried without a graphics card. Crambin, ubiquitin and haemoglobin have the same atoms, parts and chains in both formats. The helices and sheets that the core works out for ubiquitin are those of the published result, and for haemoglobin from AlphaFold they agree in 140 of 142 parts. A ribosome with 149,338 atoms first needed 37 ms of work for each frame on Linux, which was not smooth. Now it turns with fewer faces and rests with all of them: 12.6 ms on Windows, and 14.8 for the slowest 5 in 100, with a target of 16. A Mac has not seen it yet.

### Step 5: lasso
It comes after the first release (D73).

2D map, selection files, live grades. **Gate:** lasso, close, reopen, run headless: same rows.

### Step 6: your machines
Run 0.3 first. Host mode, workers, leases, a quote per place. **Gate:** unplug a worker mid-run and the result is still complete and correct.

### Step 7: reach
Subboards as tools, ComfyUI, more cloud executors, 3D. Plan this once people are using step 3.

### Later, without a step yet
Skins and icon sets: people can change all colours, fonts, shapes and icons of the board (asked for by the owner on 23 December 2026). To make that possible, the board of step 3 takes all of these from one theme file, and nothing is written into the parts themselves. The first skin is dark, after a colour scheme the owner likes: page `#282828`, cards `#181818`, lines `#363636`, blue `#3987e5` for data and the selected step, orange `#d95926` only for the heaviest, and grey for the rest. What a skin may not remove is the meaning: the grade, the type of a connection point and whether a step failed always also show as text or shape.

An import for scripts, after the first release (D63): a whole script as one step, and simple pipes as several steps, shown before anything is written.

A chat that makes pages from the parts of step 4 (asked for by the owner on 29 December 2026). Not decided: whether it is a chat of our own, or the agent that somebody already uses.

A switch for exact repeats: the project runs on one core, so even sums of floating-point numbers and ties come out the same each time. In a small test this took 1.6 to 4 times longer.

## 5. What you need

| Need | For | Status |
|---|---|---|
| Linux x64 with an NVIDIA GPU | Daily work | Have: 12 threads, 23 GB, RTX 4060 8 GB, under WSL2 |
| Windows x64 | Steps 1 to 6 | Have: the WSL2 host. Rust must also be installed on the Windows side |
| A second Windows laptop and a Linux laptop | Test 0.3, step 6 | Have. A phone hotspot serves as the other network |
| A Mac with Apple Silicon | Trying the board and a worker on macOS | Do not have. The tests run on a Mac of GitHub, by hand (D33). Until someone tries the program on a real one, call macOS "tested on GitHub only" |
| Public remote Parquet | Step 2.2 | Free |
| GitHub account of the owner | Code, and tests on a Mac (D33) | Have; free while the repository is public |
| A relay server for iroh | Step 6 release | Later. Public relays are enough for development |
| Apple and Windows code signing | Desktop app | Later, paid, and best held by the company |

Not needed now: cloud accounts, paid APIs, a website, a domain.

## 6. Working rules

See [CONTRIBUTING.md](../CONTRIBUTING.md).
