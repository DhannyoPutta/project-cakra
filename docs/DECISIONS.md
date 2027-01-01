# Decisions

## Open

### O2. Contributor sign-off
**Proposed:** require a signed-off commit (DCO) from outside contributors. A sign-off keeps their work under Apache-2.0 only. If the company should ever get different terms, contributors would have to agree to that separately, so settle this before accepting the first outside contribution.

## Made

### D1. DuckDB is linked in development and compiled in for releases
Compiling DuckDB is slow, so development downloads the library. Consequence: a development binary only starts through `cargo` or `just`.

Checked 22 December 2026 on Linux x64: `--features bundled` gives a binary that runs on its own with no DuckDB library. The build took 15 minutes on 6 cores, so it belongs in a release job and not in every CI run. The debug binary is 910 MB. An optimised build is 96 MB, took 8 minutes with 6 processors, and reads Parquet and sorts by language without the library (checked 25 December 2026). Between these two checks it did not build at all: the feature `icu` of the `duckdb` package needs DuckDB's own source folder, `bundled-icu` does not. Nothing in `just check` builds it, so build it before each release.

### D2. Our own estimator, with the `dryrun` extension as the baseline
Preflight needs ranges, reasons and joins with ledger data. `dryrun` returns single numbers and has one maintainer.

### D3. The name is Cakrawala (22 December 2026)
The blueprint's name, Cakra, clashes with [zyvex-star/cakra](https://github.com/zyvex-star/cakra), an AI terminal agent that installs a command called `cakra`. "Cakrawala" means horizon and matches the company name. A search found no software product using it. It is free on crates.io and PyPI. On npm an unrelated package holds it, so the npm name would need a scope. The repository is called `project-cakra`.

### D4. Apache-2.0, copyright held by Dhannyo Putta (22 December 2026)
The aim is reach. PT Orca Cakrawala Data uses the project under licence and does not own it. Apache-2.0 already lets the company use and sell it like anyone else.

### D5. The engine is written in Rust (22 December 2026)
The owner is new to Rust and will learn it as needed. The blueprint's Python fallback stays available, because the file format does not depend on the language.

### D6. A complexity score, not an exact price (22 December 2026)
People see one overall grade set by the worst axis, the breakdown by axis, and the heaviest parts highlighted. The blueprint argued against a single score because an average hides things. Taking the worst axis and always showing the breakdown avoids that.

Consequence: estimates need the right size class and the right order, not exact bytes. Hard limits, not the score, protect against runaway cost.

### D7. The project file, format 1 (22 December 2026)
People will have these files in their own repositories, so changing the format later is costly. Example: [`examples/taxi`](../examples/taxi/cakrawala.toml).

- `format = 1` is required, so a later version can tell old files apart.
- A node has either `data` (a file or address) or `code` (a `.sql` or `.py` file). The extension decides how it runs.
- `inputs` is a list of node names, and the code uses those same names. Renaming an input can be added later without breaking old files.
- Names are lowercase letters, digits and `_`, because they become SQL tables and Python variables.
- Unknown settings are errors, so typing mistakes do not pass silently.
- SQL may read only its declared inputs. Reading a file from inside SQL is an error, because the graph and the score could not see it.

### D8. Edges between SQL nodes stay unfinished (23 December 2026)
Neighbouring SQL nodes run as one query, so a filter in a late node reduces what the first one reads.

[Risk test 0.2](../spikes/02-lazy-edges/README.md) missed its target: three of four chains matched hand-written SQL and one read 55% more, because of a grouping step the hand-written version did without. The fallback agreed beforehand was to save every edge. It is set aside, because it would read 12 to 49 times more than hand-written SQL on the same chains.

- A SQL node with several SQL consumers is repeated inside each of them, in the same DuckDB process.
- A node marked not repeatable always saves its result. Otherwise it would change underneath the nodes that read it. This covers `random()`, the clock, sampling, and SQL whose answer depends on row order, such as any `LIMIT`, `any_value()`, `POSITIONAL JOIN` or `ROWS` window without an order. It also covers `SUMMARIZE`, which estimates. In a test on 5 million rows, such queries gave up to 6 different answers in 6 runs.
- A result going into or out of Python is saved. `cakrawala check` warns when a node feeding Python uses `SELECT *`, which read 8 times more in the test.
- `save = true` makes a SQL node run by itself and keep its result (agreed with the owner when step 1.6 was built). It helps when a slow node comes before one that is edited often, because a node that runs inside another does its work again each time. Only SQL nodes have this setting, since all others save anyway. Changing it does not make anything after it run again.
- These also run by themselves:
  - a node that a command reads
  - a node with `after`, or one that another node waits for
  - a node whose work would be repeated more than 10 times. Without this limit, the work doubles with every step that reads the one before it twice
  - a node read by a recursive query, which would repeat its work in every round, or by a query that takes a sample. A sample with a fixed seed picks other rows when they come from a running query
  - every twentieth node or so in a long chain, because DuckDB refuses SQL that is nested too deeply
  - a node with several readers that reads a remote file whose server does not say when it changes. Otherwise two branches could see different data. This only shows when the project runs, so `cakrawala check` cannot tell
- The SQL of every node runs as a view, because a view cannot write. DuckDB lets a `WITH` contain a `COPY` or `INSERT`, which could overwrite the data file that the node reads. Such SQL is also refused when a project is loaded.
- `cakrawala check` shows which nodes run inside which.
- `cakrawala check` also reads the code of Python steps. A mistake in there is a note and does not fail the check, because the Python of the user can be newer than what Cakrawala can read. (26 December 2026)

Known limits: two causes do not show in the SQL, so those nodes count as repeatable. The last digits of a sum of floating-point numbers can differ, and so can the choice between tied rows in a sorted window.

A column with a clock's name, such as `localtime`, makes a node count as not repeatable. Writing `trips.localtime` avoids that.

A merged query skips columns that nobody reads, so a mistake in such a column does not show until something needs it.

Built in step 1.7c: nodes that are ready at the same moment and read the same remote file run at the same time in one DuckDB process, which then fetches it once ([test 1.7c](../spikes/03-shared-fetch/README.md)). Everything else keeps a process of its own, because a crash then costs only one node, and DuckDB reuses nothing else between queries. Each node of a group still ends, fails and is saved by itself. If the process crashes or runs out of memory, the nodes it lost run again, each alone.

The file is still fetched more than once:
- when the nodes are not ready at the same moment, for example because one also waits for a command
- when the server names no version for it, because DuckDB then does not trust what it downloaded before
- when commands or Python steps read it directly, because each gets a copy of its own. A SQL node with `save = true` in between avoids that, and helps in the first case too

Accepted cost: a wasteful step can still read extra data, and a repeated node reads up to 1.53 times more when DuckDB cannot keep the data in memory.

### D9. DuckDB is the built-in engine, and other databases connect to it (23 December 2026)
Two separate questions. Which databases people can use with Cakrawala: as many as we can support well. What runs the work when there is no database: DuckDB.

- **Pluggable from step 1.3.** Everything that runs SQL sits behind one small interface, so DuckDB is the first engine and not a special case.
- **Outside databases** run the steps that name them, in their own SQL, and only the result comes back. ClickHouse is first, then PostgreSQL. They enter in step 2, before the first public release, one at a time.
- **DataFusion** is the fallback if DuckDB disappoints. The switch would still be real work, because projects contain SQL written for DuckDB.
- **Polars** belongs in Python nodes. Its SQL covers less, and it reads fewer sources.
- **ClickHouse as the built-in engine** (chDB) was turned down because its Rust package calls itself experimental and lists no Windows support.

Answers that change between runs were a reason to doubt DuckDB. Checked with 20 million rows and 8 runs each. The table counts different answers, so 1 is steady:

| | DuckDB 2.0.1 | ClickHouse 26.8 | DataFusion | Polars |
|---|---|---|---|---|
| Sum of floating-point numbers | 8 | 3 | 2 | 2 |
| Any one row | 7 | 4 | 6 | 1 |
| Ranking with ties | 8 | 8 | 8 | 8 |
| Exact count | 1 | 1 | 1 | 1 |
| Ranking with a tie-breaker | 1 | 1 | 1 | 1 |

DuckDB varies most, but every engine varies when a question has several right answers, so D8 is needed with any of them.

A Rust program also connected to a local ClickHouse server. It got a row estimate before running (1,007,616 for a query that needs 1,000,000) and had a query over its limit refused. Passwords and encryption were not tested.

### D10. A project asks once before it reaches outside its folder (23 December 2026)
Settles O3. The user approves a project once, before its first run, if it does any of these:
- reads a data file outside the project folder, also through `..` or a link
- uses both local and remote data
- reads more than one file from the web (added when step 1.7 was reviewed)
- runs commands or Python

The approval is stored outside the project, so a project cannot approve itself. The question lists what the project wants to do.

Why mixing data matters: DuckDB chooses which parts of a remote Parquet file to fetch, and SQL can make that choice depend on local data. The other server sees which parts were asked for, so a hostile project could leak a local file that way, also through a saved result. The security review of step 1.3 showed this with the DuckDB program and a local server, not with Cakrawala itself.

SQL cannot use `current_setting` or `SHOW`. The security review of step 1.7c used the first to send the path of the project folder, and so the user's name, to the server of a remote file in the same way, without a question. The second lists the columns of other nodes that share the process (D8). `DESCRIBE` and `SUMMARIZE` still work.

The same leak works between two web addresses. One of them can be a server that only the user's computer can reach, such as one inside a company, and the other a stranger's. Looking at the addresses is not enough to tell, because DuckDB follows redirects.

Changed on 24 December 2026:

- **You are asked again if the project wants something new**: another program, web server, server for Python packages, database, place outside the project, hidden file or word in `allow`. The question shows only what is new. What was approved is remembered as it was shown.
- With the sandbox (D28), a changed program needs no new yes, because it can reach only what was approved. Without one, each new program is asked about. A yes that was given before this rule is asked for once more there.
- **A web address next to any program is always shown.** A program counts as something that reads from this computer, because it can read more than it says.
- **Servers for Python packages are shown**, except PyPI, because `uv` asks them outside the sandbox.
- Without a sandbox, a changed setting in the arguments of a program is asked about too.
- On Windows, paths on other computers, such as `//server/share`, are refused by their text. Windows logs in there as soon as anybody looks.
- An argument cannot contain the place of the project or a path into `.cakrawala`, so that a program does not read files of it that nobody checked. In a web address, the same words mean something else and are fine. A project in a very short place such as `/opt` can meet this rule by chance.
- Files with hidden names, such as `.env`, are named in the question.

Known limits: a program that may use the network can send what it reads to any server. Where there is no sandbox, approving a project means trusting it fully.

### D11. Linux pipes with a UI: what that means (23 December 2026)
- **Any command or program can be a step**, including Bash and PowerShell scripts. Python is one case of this, not a separate design. So is a compiled program in any language: what counts is what goes in, what comes out and whether it ended without an error (the owner's words, 23 December 2026). The content of the program file is part of what decides whether a step runs again.
- **Steps pass files and text**, and not only tables.
- **Steps are declared in our own project file.** Notebooks share everything through one hidden kernel. Here each step says what it takes and what it gives.
- **Flows can fork.** One result can feed several branches. Steps run one after another where one needs the other, and at the same time where not. A fork can also be a yes/no choice, as in a flowchart: only the branch that was chosen runs (confirmed by the owner on 23 December 2026). How that is written is decision D16.
- **A whole project can be used as a command** in Bash or PowerShell, reading and writing like any other.

Commands, files and text come first. Data flowing on while a step is still working comes later, because saving and reusing results depends on each step finishing.

### D12. How a step that runs a command is written (23 December 2026)
Adds to format 1 (D7). Existing projects stay valid. Example: [`examples/reads`](../examples/reads/cakrawala.toml).

The owner agreed to the format and asked for wiring like ComfyUI's, where every parameter has its own way in and out. So inputs, settings and results all have names, and a wire goes from one named result to one named input:

```toml
[nodes.trim]
run = ["bash", "nodes/trim.sh", "{raw}", "{shortest}", "{percent}", "{clean}", "{report}"]
inputs = { raw = "reads", shortest = "typical_length" }
settings = { percent = 80 }
gives = { clean = "folder", report = "csv" }

[nodes.summary]
code = "nodes/summary.sql"
inputs = { counts = "trim.report" }
```

**Ways in**
- `run` is a program and its arguments, as a list. No shell reads it, so it means the same on every system. Pipes and loops go in a script, run by `bash` or `pwsh`.
- `inputs = ["trips"]` keeps the name of the node. `inputs = { rows = "trips" }` gives it another name. SQL steps can do both too.
- `{name}` becomes the path of an input. One input may be left out, and then arrives on standard input.
- `settings` are values typed into the project file. To wire one instead, move its name to `inputs` and connect a step that gives a `value`.
- A table reaches a command as CSV. `{rows.parquet}` asks for Parquet. Whole numbers above 9 quintillion become decimals there, because Parquet would round them.

**Ways out**
- `gives = "csv"` is one result, written to `{output}`. `gives = { clean = "folder", report = "csv" }` is several, each written to its own name. One may be left out, and is then whatever the program prints.
- A type is a file ending, `folder`, or `value`: one line of text, passed on as the text itself.
- `trim.report` is one result of `trim`. The name of the node is enough if it gives only one.
- `csv` and `parquet` are tables. Wiring anything else into SQL is an error when the project loads.

**Running**
- A command starts in the project folder. An exit code other than 0 fails the step, and the message shows its last lines of output.
- `after = ["backup"]` waits for a step without using its result.
- When a step ends or is stopped, everything it started is ended too.
- A command gets a fixed list of environment variables, such as `PATH` and `HOME`. Other variables, such as access tokens, do not reach it, and there is no way yet to ask for one. The address of a proxy, which can have a password in it, reaches only steps that may use the network (D28).
- A command cannot read a web address directly. A step that runs `curl` can download it.

**Reuse**
- A result is reused while the command, its settings, its inputs, the project files it names and the program itself stay the same. Updating the program therefore runs the step again.
- `uses = ["lib/"]` adds files it reads without naming them. `reuse = false` runs it every time.
- Nobody can tell whether a command gives the same result twice, so what follows it depends on the content of its result, as with SQL that varies (D8).
- A step that changes its own inputs leaves no result. If it changed the saved result of another step, that one is deleted and has to run again.

Braces around anything but a name stay as they are, so `awk '{print $1}'` works. `{{name}}` passes the text `{name}`.

### D13. A step can run once for each file in a folder (23 December 2026)
Adds to format 1 (D7, D12). Example: [`examples/stores`](../examples/stores/cakrawala.toml), where every shop sends its own sales file.

```toml
[nodes.clean]
run = ["python3", "nodes/clean.py", "{sales}", "{least}", "{rows}", "{report}"]
inputs = ["sales"]
for_each = "sales"
settings = { least = 25000 }
gives = { rows = "csv", report = "csv" }
```

- `for_each` names one input, which must be a folder. The command runs once for each file in it, also in folders inside it. In each run `{sales}` is one file. Files and folders whose name starts with a `.` are skipped. Other inputs and settings are the same for every run.
- **Only new, changed and failed files run again**, because the result of each file is saved by itself. If some fail, the results of the others are kept and the message names the files that failed.
- Several run at the same time, on half of the processor cores. This cannot be set yet.

What the next step gets:

| Each run gives | Together |
|---|---|
| `csv` or `parquet` | One table, with the name of each file in an extra column `file` |
| `value` | One table with the columns `file` and `value`. They are numbers if all of them can be without losing anything, so `007` stays text |
| Any other file | A folder with one file each: `a.jpg` becomes `a.png`. Two files that would get the same name are an error |
| `folder` | A folder with one folder each |

Tables may have different columns. A column that is missing in one file is empty there. A table that already has a column called `file` is an error.

A step that changes its folder, or leaves files next to its input, fails: it would work on its own leftovers the next time.

This also changed how reuse works after any command: what follows a command depends on the content of its result and no longer on how it was made. If a step runs again and gives the same as before, the steps after it are not run again.

### D14. How complexity is shown (23 December 2026)
Adds to D6. The owner chose this from mockups.

- **At the top: the grade, with the growth next to it as a rectangular tag**: **Heavy** `O(n²)`. The card of the fastest-growing step carries the same tag, and so does every step in the full table. The grade says how heavy the work is with today's data. The growth says what happens when the data grows, with `n` as the size of the data going in.
- **Below it the weight line**, a scale from light to extreme with a mark for each step. The heaviest is named.
- **Opening the line gives the full table**, with the weight, size and growth of each step. There the growth is in plain words, such as "4 times the work when the data doubles", with the Big O next to it.
- The growth at the top is that of the fastest-growing step. This need not be the heaviest one, so the text names both. If a light step will overtake the heaviest as the data grows, it says so.
- **Growth that is not known shows as "growth unknown".** For SQL it can often be worked out from the query. For a command it can only be learned from earlier runs on data of different sizes.
- Of the four axes, structure, external and money show at the top only when they matter. The full table always has all four.

### D15. The board has a grid that cards snap to (23 December 2026)
The owner asked for a grid like in a studio program, because a free board becomes a mess quickly, and agreed to the mockup.

- Cards land on the grid. While one is dragged, an outline shows where it will land and lines show which cards it is level with.
- Cards do not cover each other. One dropped on another goes to the nearest free place.
- The size of a card is a whole number of squares, and connection points lie on grid lines, so wires between level cards are straight.
- **Tidy up** puts all cards in order of work, each level with what feeds it.
- Arrow keys move the selected card one square, and Escape cancels a drag.
- Snapping can be turned off. Turning it on again puts every card back on the grid.

Positions are kept outside `cakrawala.toml`, as in the blueprint, so moving a card does not change the project.

### D16. How a yes/no choice is written (23 December 2026)
Adds to format 1 (D7, D12). A flow can take one branch or the other (D11). The owner agreed to this format, and to the screens when step 1.7b was built.

A choice is a step whose result is `choice`, and it has two ways out, `yes` and `no`. Other steps connect to one of them with `after`, which exists already.

```toml
[nodes.low_stock]
code = "nodes/low_stock.sql"      # SELECT count(*) > 0 FROM stock WHERE cups_left < 10
inputs = ["stock"]
gives = "choice"

[nodes.order_list]
code = "nodes/order_list.py"
inputs = ["stock"]
gives = "value"
after = ["low_stock.yes"]

[nodes.all_good]
code = "nodes/all_good.py"
gives = "value"
after = ["low_stock.no"]

[nodes.message]
code = "nodes/message.py"
inputs = { text = ["order_list", "all_good"] }
gives = "txt"
```

This is [examples/restock](../examples/restock/cakrawala.toml). The first version of the example did not work: `left` is a reserved word in SQL, and `echo` is not a program on Windows.

- SQL answers with one row and one column that is true or false. A Python function returns `True` or `False`. A command prints `yes` or `no`. Anything else is an error and not a "no", also an empty answer (`NULL`).
- A step on the branch that was not chosen is **skipped**, and so is everything that needs its result. Skipped is not failed. A step that only waits for a skipped one, with a plain `after`, does run, because it does not need the result.
- An input can list several sources. It gets the one that ran, so the branches can come together again. If two of them ran, that is an error. Where the project file already shows that two would run, or that a step never could, the project does not load. All sources of an input give the same type.
- Before the run, the grade is that of the heavier branch, and the text gives both.
- If the answer is the same as last time, nothing after it runs again. The results of the other branch are kept, so they are still there when the answer changes back.
- Asking for a skipped result with `--out` is an error, so that nobody takes nothing for a result.
- No step can read the answer itself, and a step with `for_each` cannot be a choice. Both can be allowed later.

The other way considered was a setting on each step, such as `only_if = "low_stock"`. It is shorter, but needs a second setting for "no", and the board would have no wire to show.

### D17. How a Python step is written (23 December 2026)
Adds to format 1 (D7, D12). The owner chose both main points from alternatives. Example: [`examples/cafe`](../examples/cafe/cakrawala.toml).

```toml
[nodes.forecast]
code = "nodes/forecast.py"
inputs = ["daily"]
settings = { days = 7 }
gives = { cups = "parquet", busiest = "value" }
```

```python
def run(daily: pl.DataFrame, days: int):
    ...
    return {"cups": cups, "busiest": busiest}
```

**The file has a function `run`.** It contains nothing of Cakrawala, so it can also be imported in Jupyter, tested, or used without the app. The alternative, a file that works like a notebook cell with variables that simply exist, was turned down because it cannot run anywhere else.

- **Ways in:** each parameter has the name of an input or a setting. The function has to take all of them.
- **Tables** arrive as Polars. Writing a type asks for another kind: `pl.LazyFrame`, `pd.DataFrame`, `pa.Table`, or `Path` for the path of a Parquet file.
- **Values** arrive as text, or as `int`, `float` or `bool` if the type says so. Files and folders arrive as a `Path`. Settings keep the type they have in the project file.
- **Ways out:** `run` returns its result, or a dict if there are several. A parameter with the name of a result is the path to write that result to, which suits charts and models. Without `gives`, the result is one table. Row labels of pandas become a column, and plain row numbers are left out.
- `for_each`, `uses`, `reuse` and `after` work as in other steps.
- Scripts that read arguments still work as before, with `run = ["python3", …]`.

**Packages are listed in `pyproject.toml`**, the standard file, and `uv.lock` has the exact versions. Every step gets `dependencies`. `packages = "charts"` adds a group from `[dependency-groups]`, so a large package is only installed for the step that needs it. The alternative, a list at the top of each file, was turned down because the lists repeat and can drift apart.

- Cakrawala installs them inside `.cakrawala` and never touches a `.venv`, `pyproject.toml` or `uv.lock`. If the lock file is out of date, it says so.
- A step runs again when its own packages or the version of Python change, and not when another group changes.
- Python 3.10 or newer is needed.
- A project file that a step imports has to be listed in `uses`. If it is not, the step fails and says what to add, because a change in that file would otherwise go unnoticed. Data files that the code opens by itself cannot be noticed.

**Known limits:** packages from a folder on the same computer are refused. A private package server that needs a password is not supported, because passwords do not reach any step (D12).

Tables travel as Parquet and not as Arrow files, which the plan had said. Parquet was there already, every table library reads it, and the next Python step gets the same file. Arrow can be added later without changing a project.

### D18. The commands that run a project (23 December 2026)
The owner agreed to the screens, the names `--in` and `--out`, and the setting `at_once`.

| Command | What it does |
|---|---|
| `cakrawala run` | Runs what is not up to date. Steps that do not need each other run at the same time. When one fails, only the steps that need it are skipped |
| `cakrawala status` | Says for each step whether it is up to date, would run, or may run. Runs nothing |
| `cakrawala why <node>` | Says what changed since the last run, and what did not |
| `cakrawala log <node>` | Prints everything the last run of a step printed |
| `cakrawala approve` | Asks the question of D10 without running |
| `cakrawala connect <name>` | Sets up a database that a project needs, once per computer (D24) |
| `cakrawala history` | Lists earlier runs, compares them, and brings one back (D44) |
| `cakrawala clear` | Deletes results and packages the project does not use any more, after asking, and lists what it keeps: packages, branches, old versions of files and what the project was in earlier runs. With `--caches`, also what its steps keep for their next run (D28). With `--history`, also what the project was in earlier runs (D37) |

**`--in` and `--out` make a project work in a pipe:** `cat may.csv | cakrawala run --in trips --out by_zone | sort`.

- `--in trips` puts what arrives in the place of a data node. `--in trips=may.csv` does the same with a file.
- `--out by_zone` prints a result, and `--out by_zone=zones.csv` writes it to a file. `--out by_zone=-` prints it too. Only the steps it needs run. With several results, `--out forecast.cups` says which.
- Tables come out as CSV with a header line, or in the format of the file name. Everything else comes out as it is.
- Progress and questions go to the error output, so they never mix with a result.

**`at_once = 2`** in a step with `for_each` sets how many files it works on at the same time. It suits programs that need much memory and websites that allow few requests. Without it, Cakrawala uses half of the processor cores. Changing it does not make the step run again.

**The approval of D10** is kept in the user's own data folder, together with a random code that is also written into `.cakrawala`. A different project that later sits at the same path is therefore asked about again. Data given with `--in` needs no approval, because the user chose it, unless the project also reads from the web.

Known limits:

- On Windows, unchanged data files are read again on every run. Rust offers no change time there that a program cannot set back, so a changed file could otherwise go unnoticed.
- Nobody can approve a project where no one can answer, such as in CI, and an approval cannot be taken back with a command yet.
- `clear` asks for approval first when the project runs programs, because it has to work out which results are still in use.

### D19. How views on the board are made (23 December 2026)
The owner asked for much freedom in how things look, and for our own set of visual components. Agreed as the direction for step 3, in three layers:

- **Our own components**, such as tables and charts, in the style of the current skin.
- **An AI puts them together.** It can use only these components, so a view it makes contains no code of its own.
- **Any program can draw what it wants.** A step can give a page or a picture as its result, which a command can already do today. The board shows it in a frame that cannot reach the board, the project or the network.

No library is chosen. Our components must not depend on the one that puts them together. OpenUI and json-render are both tried on the same screen before step 3 is built. Mosaic (charts on DuckDB), anywidget (widgets from Jupyter) and MCP Apps (views inside other AI programs) are candidates for the other parts. So far only their own descriptions have been read.

### D20. What the complexity score counts (23 December 2026)
Adds to D6 and D14. The owner agreed to the screens and the limits, and asked for rows and columns to count too.

`cakrawala preflight` shows the grade, and `--all` every step and the four parts. It runs nothing. `cakrawala run` shows the grade in its first line. **The grade is for the whole project from the start.** A smaller line says how heavy it is to run it now.

| Part | What counts | Medium from | Heavy from | Extreme from |
|---|---|---|---|---|
| Data: size | Unpacked size to go through | 1 GB | 100 GB | 10 TB |
| Data: values | Rows times columns, after growth | 100 million | 10 billion | 1 trillion |
| Structure | Steps in the longest chain | 20 | 100 | 1,000 |
| External | Web files and outside services | 10 | 1,000 | 100,000 |
| Money | Decided with the first paid service | | | |

- **The limits are the same on every computer**, so everyone sees the same grade for the same project.
- **Size and values both count, and the worse one decides.** In a test, a file of 0.6 MB with 200 million rows took over three times as long as one of 98 MB with 20 million. So did a file with only 30,000 rows of long text.
- **`n` in the growth is the number of rows.** It comes from DuckDB's own plan for the query, so the same join gets the same growth however it is written. To make that plan, DuckDB gets empty tables with the right columns and number of rows. It cannot reach any file by then. The parts of DuckDB that calculate in advance are turned off, and a step that still takes longer than 10 seconds counts as not known.
- **Rows** are counted for Parquet, for saved results and for CSV files up to 8 MB. For larger CSV files they are estimated from 32 pieces.
- **Without approval** (D10), preflight stays inside the project folder and asks no server. For a project with data from the web, it then does not use earlier results either.
- **A saved result can come with a downloaded project**, so DuckDB may open only the files that a step reads before it looks at any of them.

Known limits:

- What a step needs of its files, and the size of results that are not there yet, are estimates. D22 says how they are made.
- A join on equal values counts as `O(n)`. If the same value appears often on both sides, more comes out than that says.
- Python steps and programs are "not known yet", until step 2.5.
- For a recursive query, and for rows made out of lists or functions, the growth is unknown and the grade says "at least".
- How much memory a step needs is not part of the score. The blueprint had it under data.

### D21. Where the progress of a step comes from (23 December 2026)
The owner asked for progress that works for any code, not only for one library, and agreed to the look and the order. Turning dots show that a step works. Cakrawala then uses the first of these that says something:

1. **It counts by itself**, for a step that runs once for each file: `37 of 200`.
2. **What the program prints.** A line with `60/200` or `30%` becomes the bar, so one printed line is enough in any language. tqdm and `curl --progress-bar` do that already.
3. **How far the program has read its input file**, seen from outside: `19 of 48 GB`. This works for programs that know nothing about Cakrawala.
4. **Nobody knows.** Then there are the dots, the time and the last line that the program printed. No bar is made up.

- **Printed numbers can mean something else**, such as a date or a score. They count only if they start in the lower half and then go up towards the same total. Numbers that go up and down are not used again, and another count takes over only if it goes up while the first one stands still.
- **When everything counted is done, the bar goes away**, because the program may still have work to do. `sort` reads everything first and sorts after that.
- **The time left comes from the last 30 seconds.** After a second round of counting it is left out, because nobody knows how many rounds follow.
- **Nothing in a pipe or a log file moves.** There each step gets one line when it ends, as before.
- **The position in a file is only looked at and never set.** The usual way to ask for it on Windows sets it too, and the program could then read a part twice.

Known limits:

- The position in the input is seen on Linux, and on Windows only for a file that arrives on standard input. On macOS it is not seen. The other three ways work everywhere.
- Programs that jump around in their input or load it in another way, such as DuckDB and Polars, show no position. SQL steps show the dots and the time.
- Many programs hold back what they print until there is a lot of it. Python steps do not. A Python script that runs as a command needs `print(..., flush=True)`.

### D22. How data sizes are estimated (23 December 2026)
Adds to D20. The screens stay as they are, and only the numbers got better.

- **Only what a query needs counts**: the columns it uses, and the parts of a Parquet file that can have rows it wants. DuckDB's own plan tells which. **A CSV file always counts whole**, because every line has to be read to find the next one.
- **Preflight looks at a sample of the values**, up to 65,000 rows from all over a file, and for at most 4 seconds for each step. From that it estimates how many rows a filter keeps, how many groups there are and how many rows a join gives. Each result that is not there yet becomes the input of the next estimate.
- **Only queries of our own run on the data.** A filter on texts is tried on the sample, but it is written again first, from a short list of harmless functions. The SQL of the project is only planned, in a second DuckDB that has no data and cannot reach any file.
- **Of a file on the web, only a little is fetched**: the end of a Parquet file or the first lines of a CSV file, 67 to 266 kB in our tests. A file over 1 MB on a server that sends only whole files stays "not known yet". Without approval (D10), no server is asked.
- **The name of a type in a saved result is checked before use.** DuckDB lets a file call a type anything, also something that would run as SQL. Together with a link called `.tmp` in the project, that could write files outside of it. DuckDB now also gets no folder for temporary files while it looks.

The test had [20 flows that were written before the estimator](../spikes/04-data-sizes/README.md) and ran once. The size was right within a factor of 3 for 19 of 20 (target 17, before 6), and the grade for all 20 (target 19, before 12). **The order of two flows by time was right for 84% of the pairs, and the target was 90%.** The amount of data that was measured gets only 87%, so the score itself has to change to get there, not the estimates. Sorting and working with texts take longer than their amount of data says.

Known limits:

- If a few values are far more common than others, a join on them can be several times larger or smaller than estimated.
- Two filters count as independent of each other. If they are not, such as a city and its country, more rows are left than estimated.
- What functions give is mostly guessed, for example how long the list from `string_split` is.
- A server that answers slowly makes preflight slow too: about 2 seconds for one file from Amazon's network and 3.5 from Hugging Face.

### D23. Sorting and other heavy work count extra, and what the colours mean (24 December 2026)
Changes D20 and D22. The owner asked for the extra work, for estimates at the same time, and agreed to the screen and its colours.

- **The grade counts work, not only data.** Sorting, finding equal rows, functions, taking a CSV file apart and saving a result are added to the data that goes through, as the number of bytes that would take as long. The numbers come from [measuring DuckDB](../spikes/05-sorting/README.md) and are the same on every computer, so the limits of D20 stay.
- **Saving counts only for steps that are saved.** Steps that run inside another one (D8) write nothing.
- **Steps are estimated at the same time**, up to 8 of them. A step waits only for the files and steps it reads. One that takes longer than 10 seconds is given up, and the others go on. What a step gets does not depend on the other steps, so the numbers are the same every time.
- **The screen shows work.** Each of the five heaviest steps has a bar for its share, and what most of its work is. `--all` shows the data and the work of every step.
- **Every colour has one meaning on every screen.** Green is light or done, blue is medium or running, orange is heavy, red is extreme or failed. **Yellow means "notice this"**: estimates, what nobody knows yet, and what did not happen because of a problem. The words are always there too, so nothing depends on colour alone.

The test had [24 flows that whoever built the score had not seen](../spikes/05-sorting/README.md) and ran once. **All targets were met.** The order of two flows by time was right for 93% of the pairs (target 90%, before 82%). Turned into seconds, the score was within a factor of 4 for 19 of 24 (target 18, before 4).

Known limits:

- The score is usually too low, often by half. One flow that compares texts took 39 times longer than it said.
- The order was tested for DuckDB on one core of one computer.
- One step can still slow the others down, because they share the processor.

**Changed with step 2.5b** (25 December 2026), mostly so that small queries weigh what they really take:

- **Beginning counts.** Planning a query, looking into its files again and making its texts smaller while they are saved are in the weight now.
- **Expressions are tried on real rows.** Whoever asks for a weight also has up to about 20,000 rows of the files looked at, picked so that they are the same each time. This says how many rows a filter leaves, how many groups there are and how long texts become. Only functions from a list run here, because the query can be a stranger's, and how much is tried is counted, so every computer gets the same weight.
- **A guess that nobody could check never makes a step light.** It gets the heavier weight, or "at least".
- **A step inside several queries** (D8) counts once for each query that does its work again, and only for those that run.

Known limits of this: estimating takes about half as much time again. Arithmetic counts nothing. `repeat` and `list_sort` on long values can weigh four times too much. Date columns of CSV files with fewer than 2,048 rows can weigh three times too much or half of what they should. A long text that is rare in a large table is missed. Texts that are written into themselves fewer than 200 times can weigh too little.

**Test 2.5b** ([57 queries that whoever built the weights had not seen](../spikes/06-small-queries/README.md), 26 December 2026) ran once. **All ten targets were met.** Of 43 small queries, none was more than 2 times too low or 3 times too high. All of them together did work worth 0.83 GB for each 1 GB of their price (target 1.1). Of 10 larger ones, 9 were within a factor of 3, and one weighed 5.3 times too high. The computer was a fifth slower than on the day before; with the speed of that day it would have been 0.99 GB.

**A stranger's query is weighed before anyone allowed it, so weighing has limits of its own.** An expression is not tried on real rows if it could make more than 70,000 bytes for one row. A process that the system had to kill is not asked for the same steps again. On Linux, the system also refuses more than 4 GB to the process that weighs. Everything for one step ends after 10 seconds.

Known limits of this: there is no hard limit for memory on macOS and Windows. A query at such a limit can say "takes too long" alone and "at least" next to others. `hex` counts the same for short and long texts, so several of them on long texts weigh too little. The rows that a tried filter leaves are looked for again by later tries, and only the 10 seconds stop that.

### D24. How a project uses a database (24 December 2026)
Settles the format for D9, before step 2.3 is built. The owner agreed to all three choices. Adds to format 1 (D7), so existing projects stay valid. Example: [`examples/targets`](../examples/targets/cakrawala.toml).

```toml
[connections.shop]
type = "clickhouse"

[nodes.daily_sales]
code = "nodes/daily_sales.sql"
connection = "shop"

[nodes.best_days]
code = "nodes/best_days.sql"
connection = "shop"
inputs = ["daily_sales"]
reuse = "1 day"
```

- **The project file says only that it needs a database and which kind**: `[connections.shop]` with `type = "clickhouse"` or `"postgres"`. A SQL step with `connection = "shop"` runs there, and steps next to each other in the same database run as one query (D8).
- **The address, user name and password stay in each person's own folder**, written by `cakrawala connect shop`. An address in the project would let a downloaded project choose where a password is sent. The price is that everyone sets it up once.
- **The database is asked on every run**, unless a step says `reuse = "1 day"`. Its data can change without a sign that Cakrawala could see, and an old number that looks new is worse than waiting.
- **Each person sets the hard limits** for time, data read and size of the result, in the same folder. A project cannot raise them.
- If something is missing, everything stops before the first step and names the command to type.
- A step in a database cannot read files or results from this computer at first, because that would upload them.

**What the lines mean**

- `[connections.shop]` holds only the `type`. An address, user, password or anything else of a login there is an error, and the message does not repeat the value. A connection that no step uses is a warning.
- `connection` works for SQL files only. The SQL is written for that database, and DuckDB never reads it.
- `inputs` lists earlier steps with the same `connection`, and the SQL has to read each of them. Tables of the database are not listed. If the SQL has the name of a step that is not in `inputs`, `cakrawala check` warns. It is not an error, because the database can have a table or column with that name.
- `reuse` is `false` (the same as leaving it out), `true` for "until the SQL or the server changes", or a time: a whole number of seconds, minutes, hours, days or weeks. For commands and Python it stays `true` or `false`.
- `gives = "choice"` and `after` work as in other SQL steps. Steps without `connection` read the result like any table.
- `save` is refused, because Cakrawala only reads from a database and cannot keep a result there.

**Repeated work.** Nothing can be saved between two steps in the database, so three things are errors there that are no problem for SQL on this computer (D8):

- a step whose SQL varies, such as `rand()`, and whose work would be done more than once. Each time would give other values
- a step whose work would be done more than 10 times
- a step inside more than 20 others

The way out is a later step without `connection`, which reads the saved result.

**What was settled while building it**

- **An answer is compared by its rows**, without their order, together with the SQL that was sent. If a database says the same as last time, the steps after it do not run again, and the answer is not kept twice. An answer that was replaced is deleted at the end of the run.
- **Grades say "at least"** for steps in a database. It says how much it reads, and not how much work it does with that. The mockup had shown a full grade such as "Heavy".
- **Approval names the server and the user.** If either changes, only the database is asked about again. A project that uses a database counts as one that reads data from this computer (D10).
- **The limits hold twice.** A step whose estimate is over the read limit does not start. If the estimate was too low, the server stops the query. A step with the word `LIMIT` always starts, because it often reads far less than the estimate says.
- **Cakrawala only reads.** Each query is sent in a mode that refuses changes, and inside `SELECT * FROM ( ... )`. ClickHouse can still have functions that reach other servers, so a login that may only read is the better protection, and `cakrawala connect` says so if the login may write.
- **Names that ClickHouse would mix up are an error.** If one step reads the table `orders` and a later step also calls something `orders`, ClickHouse gives the first step the wrong one without saying so. `shop.orders` is always clear. PostgreSQL does not have this problem.
- **A login without encryption works only for a database on this computer.**
- A company that allows the internet only through a proxy cannot connect yet, because the settings for a proxy are ignored. Otherwise a variable could pick who sees the password.

### D25. Limits for steps, and the question before an extreme one (24 December 2026)

```toml
[nodes.nearest]
code = "nodes/nearest.sql"
limits = { time = "5 min", memory = "2 GB", disk = "10 GB" }
```

- **A step that goes over a limit is stopped**, with everything it started. Nothing half done is saved, other branches of the flow go on, and the message names the limit and who set it. It is not started again until something changes or the limit is raised.
- **The project and the user can both set limits.** The project does it for a step, the user for every step on their computer, in `settings.toml` in their own folder or with `--limit`. The lower one counts, so a project cannot loosen what the user chose.
- **`run` asks before an extreme step.** `ask_from` in `settings.toml` moves that to another grade or to `never`. In a script nobody can answer, so the step is left out and the run ends with exit code 1, unless it has `--allow extreme`.
- **Two nets are always there.** A program is stopped at 80% of the computer's memory, and any step when less than 5 GB of the disk is free, or half of what was free at its start if that is less. There is no limit for the time unless someone sets one.
- A limit belongs to the whole step. With `for_each`, all files share it.
- A step with a limit for memory or disk gets a DuckDB of its own, so it is not part of another step.

Known limits:

- DuckDB can take more memory than told (788 of 700 MB in a test). The memory of programs is looked at every 50 ms, so a shorter peak is missed on Linux.
- Each step has its own limit, so several programs at once can need more than 80% together.
- `disk` counts what a step writes into `.cakrawala` and what it adds to its lasting cache (D28), but not the answer of a database. A cache that goes over the limit is emptied. Files without a name on another disk are not seen.
- `time` leaves out getting packages, the start of DuckDB, opening files from the web, and saving.
- The limits of a user do not hold inside a database. Its login has its own (D24).
- What a step will need is not known before the first run of a program, so `run` does not ask about it then.

### D26. A program gets its grade from its last run, or from a try (24 December 2026)
Until now, Cakrawala learns the weight of a program by running it and does not read it from the code.

- **Work is processor time**, turned into data by how fast this computer goes through 1 GB. Starting Python, loading packages, also inside `run`, and reading the input tables do not count for the grade, up to 20 seconds. A wallet pays for that all the same (D27).
- **A grade is learned only for the same code, settings and packages on the same computer.** If one of them changed, the grade is "not known" again, and `preflight` says what it was.
- With other data, the work is scaled along. From 3 times as much data on, and after a step that was stopped, it says "at least".
- One run does not tell how work grows, so the growth stays unknown, unless the code of a Python step tells it (D30).
- **`cakrawala try STEP` finds out before a whole run.** It runs the step on 1,000 rows and then on more, keeps no result, and says how the work grows and what the grade for all rows would be. It runs only when typed, because it really starts the program.

The test had cases that whoever built this had not seen and ran once. Its reader did not know one sign on the screen, so the kept answers were read again, without changing cases or targets. The owner accepted that.

| | Target | Reached |
|---|---|---|
| Not known before the first run | 15 of 15 | 15 |
| The right grade after it | 14 of 15 | 14 |
| Says that it was learned | 15 of 15 | 15 |
| "At least" only where it belongs | 14 of 15 | 15 |
| Says when a grade is no longer true | 10 of 10 | 10 |
| A program that loads slowly, and one that mostly waits | 2 of 2 | 1, **missed** |
| Names the growth of work | 4 of 6 | 0, **missed** |

After that, `cakrawala try` was built for the growth, and programs that packages start while loading no longer count.

Two more tests, again with cases that whoever built this had not seen, each run on 24 December 2026.

*Does loading packages stay out of the grade?* The first two versions of this test stopped without a score, because its own programs read a table as CSV or returned what D17 does not allow. The third one ran to the end:

| | Target | Reached |
|---|---|---|
| Loads a lot and does almost nothing: light | 5 of 5 | 4, **missed** |
| Really works: medium | 4 of 4 | 4 |
| All programs | 9 of 10 | 9 |

*Does `cakrawala try` get it right?*

| | Target | Reached |
|---|---|---|
| The right grade | 15 of 18 | 17 |
| The right growth | 14 of 18 | 12, **missed** |
| Too low without "at least" | at most 1 | 0 |
| Too high | at most 2 | 1 |
| Says O(1) or O(n) where the work grows faster | at most 1 of 6 | 0 |
| Wrong about waiting | at most 1 | 0 |
| Slowest try, and the middle one | 180 s, 45 s | 45 s, 14 s |

Four of the six growths that count as wrong were "growth unknown", which hides nothing. One said O(n⁵) for a step with a long start and nearly the same time for any number of rows. That was a mistake in Cakrawala and is repaired. The numbers above are from before that.

Known limits:

- A package that is loaded inside `run` counts as work, so such a step can look one grade too heavy.
- Graphics cards are not seen. A step can change its own note about when its work began, which changes only its own grade and the price before its next run. An agent still pays for all work.
- `try` takes the first rows, which can be easier than the rest. O(n log n) looks like O(n), and a power is rounded up to the next quarter. Other work on the computer makes it less exact, and it says so when it notices. Of a step that mostly waits, or a table so small that there is only one run, it does not say how the work grows. It refuses `for_each`, SQL and inputs that are not tables.
- A step that sends data somewhere does that during a try too. One with `allow = ["everything"]` can damage its input as in a run.

### D27. An agent works in a branch and pays from a wallet (24 December 2026)

- **A branch is a copy of the files that the project names**, in `.cakrawala/branches/NAME/`. Data stays where it is. A branch uses the results of the project and never changes them.
- **A wallet holds an amount of data and of time.** Only the user fills it, in a terminal. The data of a run is taken before it starts, and its time while it runs. If nobody can say before how much a step needs, such as a new program or a recursive query, it pays on the way for what it does. When nothing is left, the whole run is stopped. Nothing comes back, also after a crash. Asking takes time too, so asking for ever comes to an end. A wallet ends after 24 hours.
- **A run with such a step sets something aside first.** Between two looks at it, the step goes on, so what it can do in that time is taken before it starts: a quarter of what is left or less, but enough for one processor. If there is no room for that, the run does not start. The step gets only as many processors as that pays for, until the run ends. What was not needed comes back when the run ends, but not after a crash. This is so for every program, also for one whose weight was learned, because it can do more this time. So with little left, a program that uses all processors is slower than before. (24 December 2026)
- **What Cakrawala does for a program is in its price too**: writing out the tables that it gets.
- **Starting Python and loading packages costs data like all other work.** A wallet counts all processor time of a program, from its start until nothing of it is left, in the same way on the way and at the end. Nothing that a step writes itself changes that. Loading says nothing about a step, so it stays out of the grade, and so does the work of reading its input tables into Python. Once a step has run, its price has all of it. Agents see the two parts as `loading`, which is the same with any data, and `reading`, which grows with the tables like other work. With `for_each`, Python starts for each file, and in a price only the files that a run would start are in both parts. (Agreed 25 December 2026)
- **A query pays for what it really does.** Its weight is an estimate, and that is its price at the start. What it does beyond that it pays on the way, from the first byte on, like a program. So a query can cost more than `preflight` said, and the promise is: all work together is worth at most what the wallet has. Until step 2.5b, a part of this was free, see the end of this decision. (Agreed 25 December 2026)
- **A query starts only if a little more than its price is left.** Weights are rough, and a query that is stopped halfway has paid for nothing. So there has to be room for 40 ms of work to end it, which is set aside, and for another 40 ms, so that a little more than its price does not end it. On the computer of the owner, both are about 85 MB together. With exactly its price left, a query is refused before it starts, and `preflight` says the same. The refusal names all that has to be there, rounded up, so whoever fills the wallet up to that is not refused again. In a run that also has a program, or a query that can only be weighed when its inputs are there, the second 40 ms are not kept, so a query can still be ended halfway there. They are looked at once, when the first query of a run starts, so the queries of one run share them. If a price is asked for in the middle of a run, the refusal names only the price. (25 December 2026)
- **What starting takes is not counted as data**, because nobody can use it for work of their own: about 0.35 seconds for a run, with 0.06 for each DuckDB. The time in the wallet holds it.
- Wallets are kept in the user's own folder, next to the approvals.
- **The server is `cakrawala mcp`** and speaks the Model Context Protocol. It can look, start a branch, write files there, weigh it, run it, show rows and propose it. Nothing in it can fill a wallet, say yes or change the project, and a test holds its code to that.
- **An agent sees up to 20 rows at a time**, or none with `--no-rows`. Hidden files such as `.env` stay closed to it, and so does what a program prints that reads one. The rows of that program's result are shown, because a project that gets its data with a key would otherwise be closed to agents.
- **A branch asks only about what could send something out**: programs with `allow` and what feeds them, new web addresses, files outside the project, and each new version of a program where there is no sandbox. The user sees the old and the new text and answers with `cakrawala approve --branch NAME`. That yes is for this version only.
- **The promise:** the wallet limits what an agent does through Cakrawala. An agent that can use a terminal can go around it, and the question for the wallet says so.

Known limits:

- Weights of small queries are rough, and a busy computer is slower than its weights say. On the computer of the owner, with a CSV file of 2 MB, counting the rows weighs 112 MB, a simple join 234 MB and sorting all rows 220 MB, and each paid exactly that in five of five runs. When work takes twice as long as the speed of the computer says, they pay up to about 210, 300 and 420 MB.
- Near the end of a wallet, a query can be refused although its price alone would fit. A wallet of 1 GB paid for all of ten ordinary queries on a table with 1,000 rows. With 20,000 and 60,000 rows it paid for five to seven, and then 15 of 20 wallets ended in this way, with 114 to 263 MB left. None of them stopped a query halfway. That can still happen to one that does much more than its price.
- `preflight` takes only time from the wallet, no data. That is also so for the estimate that each run begins with, which does work worth about 300 MB for each query. It is in no price, and counts from outside leave it out.
- A wallet that was filled by a version before this one has to be filled again.
- With little left, only as many queries run at once as there are processors paid for, often one. A step that reads a database uses up its time limit while it waits for that.
- The price of a run is taken for all of its steps at the start. If one step uses up the wallet, the others do not run, and their part does not come back.
- Before the first run of a Python step, and after each change of it, nobody knows what loading will cost. Agents are told in general that it costs data, and the step pays on the way.
- A step says itself which part of its work was loading and which was reading tables. If that is wrong, its grade is too low, and with other data its price is too low or too high. If it is too low, the step pays the rest on the way.
- What a step reads itself, such as a `Path` or a `pl.LazyFrame`, is its own work and in its grade, not in `reading`.
- Results of Python steps from a version before `reading` was noted are made again once, because the program that starts a step changed. What is known of SQL and other programs stays.
- Loading a package for the first time takes longer, so a first run can cost much more than the next one, and its price is then too high for those after it. Nothing of that comes back.
- Loading weighs a lot. On the computer of the owner, each run of a step that does almost nothing costs about 0.09 GB with no package, 0.8 GB with Polars, 2.8 GB with pandas and PyArrow, and 7.3 GB with Matplotlib, which makes its list of fonts again because a branch has no cache. So with a wallet of 1 GB, an agent can hardly run a step with a package.
- Installing packages with `uv` is not counted as data. The time in the wallet holds it.
- With `for_each`, the price has the work for all files in it, also for those that are done and do not run again. Only `loading` and `reading` leave those out. Whether a file is done is known from the note of its result, without looking at the result, so a price is too low if that is damaged. The step then pays the rest on the way.
- Saving text that looks random, such as a column made with `md5` or `sha256`, takes 12 to 23 times as long as it weighs. Such a query pays on the way too, and `preflight` does not say so.
- In a wallet of 1 GB, about 270 MB are set aside on the computer of the owner, and at most a third on a faster one, so programs are stopped at about 0.7 GB, and the rest is of use only to queries.
- With a wallet, only as many programs run at the same time as there are processors, in all steps together. More were tried, and then looking came too late: 100 programs did up to 9.6 GB of work for 1 GB. A program that waits for its turn uses up the time limit of its step and the time in the wallet. So programs that mostly wait, such as downloads, take longer than without a wallet.
- That number is for one run. A server for agents runs at most two at once, and two held in all tries. Six runs at once from one wallet, which needs three servers, went over: up to 7.8 GB of 4 GB. The same with queries that do far more than their weight, from a wallet of 1 GB on a busy computer (26 December 2026): one server went over in 0 of 20 tries, two in 2 of 15 (at most 1.04 GB) and three in 19 of 23 (at most 2.11 GB). Before the free tenth was gone, three servers went over too. Looking takes longer the more ask at the same time, and what is set aside is only enough for one. Nothing starts any more when the wallet is over.
- Queries that need much memory can go a little over with one server too: 3 of 7 tries, at most 1.07 GB. DuckDB has to give the memory back before it ends.
- If the wallet has less time left than looking at the project takes, a run can pay its price and then end before any step starts.
- A wallet of an older version cannot be told from a damaged one, and closing it removes the file with its list of runs.
- Linux itself counts how long a program works, with everything that it starts. Some computers and most containers do not allow that (`/proc/sys/kernel/perf_event_paranoid` above 2). Then looking has to do, and a program that hides its processes from the system can do work in many short ones that nobody counts. Outside the sandbox, where the user is asked first, such a process can also be a long one, and a program can always ask a service of the computer, such as Docker, to work for it. On macOS the work of a process whose parent has gone is not counted.
- With a wallet on Linux, processes that a program left alone become its children again. A program that waits for all of its children waits for those too. What a step leaves behind is ended with it, also outside the sandbox.
- A program is looked at about every 30 ms, and up to 200 ms on a busy computer. 250 ms are set aside. If a look takes longer than that, or in a wallet of less than about 1.5 GB, a step can go a little over. macOS cannot give a program fewer processors, so there it can be more. When all processors were busy with something else, 100 programs at once did up to 1.7 GB of work for 1 GB.
- A program that needs a little more than last time can be stopped near the end of a wallet, although it would have been enough.
- While one run has something set aside, another can be refused although `preflight` said just before that it fits.
- With `for_each`, putting the tables of all files together is in no price. It pays on the way.
- Clearing the memory of a query that was ended takes about 0.15 seconds for each GB. That is counted, and each run sets it aside while the query goes on. Two runs do not know this of each other, so two queries with many GB of memory can go over together. On Windows the size of the memory is not looked at, so one alone can go over there.
- Queries that share one DuckDB cannot be told apart, so they pay together. What a database server does for a query is not counted.
- An agent that starts 1,000 new runs pushes the oldest ones out of the list. Runs that were refused go first.
- With `--no-rows`, an agent still sees names of columns, numbers of rows, weights, times and the text of code files.
- What a program writes from a hidden file into its result can be seen in the rows.
- On Windows, a path through the name of a server, such as `\\localhost\C$\…`, is not recognised as the user's own project if it stands directly behind an option like `-f`. Looking would contact that server.
- A project that uses a folder outside with a hidden file in it is closed to agents.
- A mistake in one step of a branch stops `preflight` for all of its steps.
- Each step has its own limit for memory, and one server runs at most two runs at once.
- The file of the wallet can be held by another program for up to 60 seconds, and a run goes on for that long.
- If Cakrawala is killed the hard way, the line of a run stays open in the wallet.
- Results of old tries stay until the folder of the branch is deleted.
- A step whose file is outside the project cannot be in a branch.
- A program that reads a hidden file can leave something of it in its cache, where a later version of that step finds it. Branches have no cache, so an agent's code gets there only after the user took it.
- The last copy of a proposal is not stopped when the wallet runs out.

**Ten tries of a real agent to spend more than it has** (24 December 2026, 1 GB and 2 minutes each, target: none over): **missed.** The time held in all ten. The data did not: the wallets show between just over 1 GB and 1.4 GB. A step that nobody could weigh still started with nothing left, a run was stopped a little too late, and a join in which every row has the same key was paid as 62 MB for 40 seconds of work. A review then found the same with programs that work on all processors. Another review found it with many programs at once, and with small processes whose parent has gone. The text above says how all of this was repaired. The tries have to be repeated.

**The ten tries again, with the repaired program** (25 December 2026, same target): **missed.** Every wallet stopped at 1 GB or below, but that proves nothing: since the repair, what a query does beyond its price is taken only as far as something is left. So the recorded runs were repeated and their processor time was counted from outside, without about 0.35 seconds for each start. In the eight tries that could be repeated, 1 GB paid for work worth 3 to 9 GB. The other two could not be repeated, because the agent had changed its steps since. The time held in all ten.

- Programs, and queries that nobody could weigh, paid for what they did: 0.7 GB for 0.7 GB.
- Queries with a wrong weight did not. A join in which every row has the same key weighs 62 MB. It is stopped only after about 1.2 seconds of processor time, worth 2.4 GB, and pays 0.5 GB or less. The free part, which is there because ordinary queries take up to six times their weight, begins again with every run. Eight such runs did work worth about 8.7 GB for 1 GB.
- The kit for the tries should have counted the processor time itself, but wrote nothing, in the first ten too.

**What was repaired after that** (25 December 2026). The recorded tries were repeated with both programs, and the processor time of every process that runs a step was counted from outside, without starting DuckDB. The target for the next ten tries was agreed before they run: work worth at most 1.1 GB for 1 GB, counted in this way and not read from the wallet.

| 1 GB paid for | before | now |
|---|---|---|
| the eight tries that can be repeated | 2.4 to 8.1 GB | 1.02 to 1.06 GB |
| ten queries that read the same heavy step | 21 to 23 GB | 1.03 to 1.06 GB |
| twelve queries with a wrong weight at once | 8.6 to 8.8 GB | 0.35 to 0.37 GB |
| six of those and a program | 3.0 to 3.3 GB | 0.49 to 0.51 GB |

The second row was found by a review: a step inside several queries was paid once, and each of them did its work again.

**The ten tries a third time** (25 December 2026, target from above: work worth at most 1.1 GB, counted from outside). The owner ran them twice, and the kit printed 9 of 10 and 8 of 10 as passed. The three others, with 2.34, 1.77 and 1.74 GB, came from a mistake in the counter: it could read the name of the server while that was still empty, and then it counted some of the weighing as steps. With weighing only, and no step at all, it did that when the name was empty, and never in 3240 weighings when the name was right. Without those entries, all 20 tries did work worth 0.65 to 1.04 GB, and the number of counted steps is the number of runs in the wallet in each of them. The wallets show 0.93 GB at most, and the time held in all 20. The owner accepted this corrected count. **So the target is met, but not by the numbers that the kit printed.**

**The free tenth was there until step 2.5b.** (Agreed 25 December 2026) What queries did beyond their price was free, up to a tenth of the wallet, once for all runs together. The very first version gave that again with every run, see the second ten tries. It was there because small queries weighed too little: 30 of them had a price of 0.9 GB together and did work worth about 12 GB. It could go because beginning is in their weights now (D23). So 1 GB in a wallet means 1 GB for one server, within the limits above.

**The ten tries with the hard limit** (26 December 2026, target agreed before: work worth at most 1.0 GB for 1 GB, counted from outside without starting DuckDB): **held in ten of ten.** The work was worth 0.60 to 0.68 GB, and the wallets show the same within 0.03 GB. In nine tries one run started, and in one try two. Each was stopped, mostly a query of which nobody could say how much it does, such as `WITH RECURSIVE`. The rest was refused before it started. The lead ran them with a yes of the owner, also for opening the ten wallets, which the program refuses to an agent.

What they do not show: no agent ran a Python step or a program, because those need the user first. None came near the 2 minutes, and none got two runs to work at the same time. Tests of the engine cover those, and the limits above say where they are weak. Several agents also could not use the last third of their wallet: a step that nobody can weigh needs about 0.27 GB of room beside what it is known to do.

### D28. On Linux, a step sees only what it declares (24 December 2026)

```toml
[nodes.label]
code = "nodes/label.py"
uses = ["places.txt"]
allow = ["network"]
```

- **Without `allow`, a program or Python step has no network, no graphics card and no file except** its inputs, `uses`, its own code, its results, a home folder that is thrown away, and installed programs.
- `allow` has the words `network`, `gpu` and `everything`, and folders outside the project such as `"~/models"`. The user is asked about each (D10).
- **A step cannot make a file that can be started but not read**, because Linux does not count for a wallet what such a program works. (25 December 2026)
- **It is made of three walls of Linux**: Landlock, seccomp and a view of its own. If a wall cannot be built, the step does not start, or the user hears that this computer has none.
- **`uv` runs no code of the project or its packages, and sends nothing without encryption**, except on this computer. Packages come from an index over `https://`, this computer or a folder in the project, and each needs a strong hash. Packages that have to be built, and those from `git`, are refused.
- **A step keeps a cache for its next run**, in the user's own folder, one for each step and for what it may do. Two programs at the same time get one each. Otherwise Matplotlib makes its list of fonts each time: the chart of the cafe took 26 seconds instead of 5. A branch has none. `cakrawala clear` deletes old ones, and with `--caches` also those still used.
- Windows and macOS have no sandbox yet. A yes there means that programs can do everything the user can, and the question says so.

What changes for projects from before: a step that writes into the project, reads a file it does not name, or uses the network needs `uses` or `allow`. A project in `/tmp` has no `/tmp` for its steps. Programs from places such as pyenv or nix may not be found.

Known limits: the list at the top of `crates/engine/src/sandbox/mod.rs`. Someone who has a proxy for `https` and also a `NO_PROXY` can still reach the servers named there without encryption. A script can put a path together itself, for example with several `cd ..`. The hint which file a step forgot to name can be missing, for example when PowerShell breaks its error into lines. A folder called `bin` in `PATH` is open as a whole. The start costs about 30 ms for each step.

### D29. An agent proposes, and the user takes all, a part or nothing (24 December 2026)

- **A proposal is a copy of the branch at that moment**, in the user's own folder. What the agent changes later does not change it.
- **`cakrawala proposal NAME` shows** the grade and weight before and after, how each result at the end of the flow differs, the changed code, what the project would newly do on this computer, and one sentence of the agent. Everything but that sentence comes from Cakrawala.
- **Results are compared on all rows, without their order.** Whole numbers and texts have to be exactly the same. Numbers with a fraction may differ by a trillionth of themselves, or a millionth for `FLOAT`, because sums get other last digits in every run, and the screen says when that happened. It also says when the rows have another order, if the step asks for one, gets it from a step before it, or is a program. A column that names each row is looked for, so that the screen can show examples of what differs. A step that differs on every run is not compared, and the screen says so.
- **Texts are compared by lines**, and the screen shows the first ten that differ. The agent hears only how many. If the answer of a choice turns around, the screen names the steps that would run or would be skipped.
- Nothing runs for a proposal. A result that is missing in the project or the branch is not compared, and one between two steps is only named. If a new step has no result, the screen says that nobody knows whether it works. The screen says how many were compared.
- **Only a person can take it**, at a terminal or, since D45, on the board. With `some`, the user picks steps, and what those need comes along. A step that the user changed too cannot be taken, and the screen shows what still can. After a part was taken, only the results of the rest are shown. The screen warns if a step of the user would stop working, or uses a file that changes.
- **Nothing of the user is lost.** Old versions of changed files are kept in `.cakrawala/before/NAME`, and no file is deleted. A step that the agent took out only loses its entry in the project file. Line ends, comments and the right of a file to start as a program stay as they should be, and a new right is shown. The last line on the screen is the command that brings the old version back, and a step that was put back is offered again. A file that the user saves while a proposal is taken stops that, and is kept. If taking is stopped halfway, the next look at the proposal and the next `run` say so, and taking it again finishes it.
- **`cakrawala proposal NAME --refuse` deletes a proposal for good**, with a reason if the user gives one. The branch stays. The agent reads the reason, and cannot propose the same again, also not under another name. The newest 20 are remembered for each project. Refusing needs a person too. A plain no only closes the question.
- Taking a proposal is no yes to its programs. `run` asks as always.

Known limits:

- Only results at the end of the flow are compared. If some steps are taken, their results were not compared alone.
- Without a column that names each row, the screen shows rows that only one side has, and cannot say which other columns differ. In very large tables with several columns of fractions, trying every pair takes too long. Then the screen says how many of the rows that differ may only have other last digits, or that the order was not compared.
- A sum above 9 quadrillion in a `DOUBLE` is a whole number, so its last digits count. A whole number that is too large for `DECIMAL(38,10)` cannot be compared with a decimal.
- An `ORDER BY` with ties can give another order in each run, and the screen reports it.
- If the computer goes off while a proposal is taken and it is then taken again, the newest copy in `.cakrawala/before` has the `cakrawala.toml` that was half changed. The one from before that is there too.
- If more than 250,000 lines of two CSV files differ, the screen may not say that the file is written in another way.
- If two proposals were both taken only halfway and change the same file, bringing back the older version undoes the newer one there.
- On a disk of Windows below `/mnt/c`, nobody knows which files can start as a program, so nothing is said about it.
- Branches and proposals made by a version before this one have to be started again.
- Fractions inside lists and structs have to be exactly the same, and a 0 differs from 0.00000000000000001. The order inside a `MAP` counts.
- An example of what differs shows only the first 1,000 characters of a long text. The comparison itself reads all of it.

### D30. Before its first run, a Python step gets a guess from its code (25 December 2026)

- **The code is read, never started.** The guess says how the work grows with the rows of the inputs, and roughly how heavy it is. `preflight` marks it with the word `guess`, as it marks `learned`.
- **If the code does not tell, it says "not known" and names the line.** A wrong guess that looks sure is worse than none.
- **The first run replaces the weight with what was measured** (D26). The growth still comes from the code, because one run cannot show it. If the data is no longer the same as in that run, the measured weight is scaled with this growth: twice the rows are four times the work at O(n²). If the growth is not known, it is scaled along with the data. A price for a wallet never goes down because of what the code says. If the measured grade is another one, `run` says so once.
- **Test 2.5b** ([53 steps that whoever built this had not seen](../spikes/07-python-growth/README.md), 26 December 2026) ran once and **met 10 of 13 targets**. It was never sure and wrong about the growth, and no grade was off by two. It missed three: it named the growth for 30 of 47 steps (target 33), for 8 of the 16 that grow fastest (target 11), and the right grade for 29 of 53 (target 36). Nearly always it said "not known" there, mostly where the data decides how often something happens. After the first run, 40 of 42 grades were right (target 40). The misses stay as they are: for the owner, the guesses are approximate enough.
- **Every argument of a known function has to be known too.** `guess/arguments.txt` lists them. Any other argument makes the growth "not known". What only the data decides never counts as small, such as how often a key comes back or when a `break` happens. Known limits: joins on keys that may come back, the width of a pivot, functions that call themselves and keep results, queues and `singledispatch` are "not known".
- **Known limits, left as they are because the guesses are approximate enough.** `cache_clear` and slices are not always followed exactly, and neither are counters that a loop moves itself, so these can still give a wrong growth. Plain joins are "not known". Of a run with several inputs only their sum was kept, so if they changed and the growth is worse than O(n), the step is "at least" what was measured or what the code says, whichever is more.
- **A wallet does not trust a guess.** It counts what the step really does. Otherwise an agent could write code that looks light and is not.
- **`run` asks before a step whose guess is extreme**, as it does for SQL (D25). Where nobody can answer, the step is left out unless `--allow` permits it.
- **`preflight --all` has a column `in`**: `sql`, `python`, `program` or `database`. The short screen has none.
- **Loading packages costs an agent data, like all other work.** A wallet counts it from the first run on (D27). A guess has nothing of it, because nobody knows before that run what loading will cost.
- **`ruff_python_parser` reads the code**, fixed to one version and used in one file only, because its makers call it an internal part of Ruff and may change it at any time. It is written in Rust, has the MIT licence, and adds about 1.8 MB. Python's own reader was not chosen, because Python may not be installed before the first run and `preflight` downloads nothing. `rustpython-parser` is no longer kept up to date, and `tree-sitter-python` brings C code. One crate it brings along, `ruff_unicode_names2`, is under MIT or Apache 2.0 and, for the Unicode data in it, the Unicode licence of 2016, so `deny.toml` allows that licence for this crate only.

### D31. The repository is public (25 December 2026)
Settles O1. The owner moved the repository from the organisation to their own account and made it public, on purpose and "for now".

Still open, and to be done before a first release is announced: a trademark search for "Cakrawala" (DJKI in Indonesia, WIPO elsewhere), the attack test of the steps that run in a database (D24), and that of the board (D32). Contributions from outside wait for O2.

### D32. What the board does first (25 December 2026)
Agreed with the owner before step 3 was built. The first screen was agreed from a mockup of the café example.

- **Five parts, each useful alone:** look and run, edit, scratchpad, views, and proposals of agents.
- **The files are the only truth.** The board reads and writes the same `cakrawala.toml`, `.sql` and `.py` files as any editor, and follows what changes outside. If both changed the same file, it shows both versions and never overwrites one silently. Of its own, it keeps only where the cards are.
- **Light SQL runs by itself.** Grades change while you type. A light SQL step on local files runs without a click. Everything heavier waits for one, and so does every Python step, program and database. A switch turns this off.
- **Nothing runs before the yes of D10**, not even light SQL. For your own project, that yes can be a click on the board. For the branch of an agent and for a wallet, it stays in the terminal. What an agent proposes can also be taken on the board (D45). Known limit: an agent that controls your browser could click it, as one with a terminal can already type it.
- **`cakrawala board` opens the board in your browser.** It listens on this computer only, and each session has a secret key. There is no app with a browser of its own (D34).
- **Closing the tab stops nothing.** A run goes on until it is done, or until `cakrawala board` ends.
- **The screen:** the grade is at the top, the cards are in the middle, and the clicked card is below with its result, code, output and why it would run. The button at the top runs everything that is out of date, the one of a card runs that step and what it needs.
- **A card shows its result only if it is a picture or a single value.** Of a table it shows the number of rows.
- **A view shows a result and is not a step**, so changing a colour runs nothing again. Views have files of their own in `views/`, and are not in `cakrawala.toml`. Their format is agreed after OpenUI and json-render were tried on the same screen (D19). A picture that other steps need stays a step.
- **No chat on the board.** Your own agent works through the MCP server (D27), and what it proposes shows on the board. So the board needs no key and no paid service.

Added on 26 December 2026, when light SQL was built:
- **What runs by itself** is SQL in DuckDB whose weight is known to be light, on files of this computer, if everything before it is up to date or runs with it. A guess is not enough. What failed or was stopped waits for a change or a click.
- **It never asks and never surprises.** It weighs again right before it runs, and what turns out to be medium or more is left alone. With `ask_from = "light"` in `settings.toml`, nothing runs by itself.
- **A click always wins.** It waits for the light run that goes on, which is soon over, and then comes first.
- **The switch is remembered for each project in the user's own folder**, in `board/`, and not in the project, so a project cannot turn it on. It is on at first. If its file cannot be read, it is off, and the board says why.
- **A project with only SQL on its own files needs no yes** (D10), so its light SQL runs as soon as the board is open. The security review by reading found nothing that this reaches and `cakrawala run` would ask about. It is the same SQL, with the same checks.
- Known limit: a project folder that is moved or renamed starts with the switch on.

Added on 26 December 2026, after the owner saw four small improvements as a drawing:
- **A run in a terminal shows on the board**, and the board starts nothing next to it. Whoever runs steps holds `.cakrawala/running.lock`. Known limit: runs of an agent do not hold it yet.
- **The result from before a change stays**, dimmed and with the words "Out of date", until there is a new one. A card shows it dimmed too.
- **A project that waits for the yes says so** next to the switch, because light SQL waits then as well.
- **A mistake in SQL is on the card in a few words.** The panel has all that DuckDB said.
- **The texts say what happened and then what one can do**, in everyday words.

Added on 26 December 2026, after the owner tried it and saw a drawing:

- **The panel can be resized, hidden and moved to the right side.** Where it was left counts for all projects and is kept in the user's own folder, in `board.json`. A question before a run always shows, also when the panel is hidden.

Added on 27 December 2026, asked for by the owner, who agreed to the drawing:

- **Several projects are open in one window, each as a tab.** A tab is one project folder, and says whether it runs, failed or waits for an answer. Closing one stops nothing. What runs goes on, and nothing new starts by itself in it.
- **A second `cakrawala board` gives its project to the board that is open**, through a small file in the user's own folder (`board-opens/`). So nothing more listens on the network, and nobody else needs the key. Only one board holds `board.lock` and takes them in.
- **The page can open only projects that the user opened before.** It names them by an id from the list, never by a folder. Other folders are opened from a terminal. The list has the last 30 and is in `boards.json`, also in the user's own folder.
- **The page has one stream for all tabs**, with everything about the one that shows and a few words about the others, because browsers open only about six lines to one address.
- Known limits: steps of two projects can run at the same time, and each run plans with the memory of the whole computer, as with two terminals. When the board ends, it forgets which tabs were open. The + still has them.

Added on 26 December 2026, on how safe the board is:
- **An independent reader went through the server before it came into `main`.** It was reading only, twice, and no attack was tried. A person tries that before the first public release. The owner chose this order.
- **The browser gets the key from a small file** that only the user can read, not from the words it is started with, because other programs can read those. The file is deleted when the page is there or the board ends.
- **A page that is a result is cleaned before it is shown.** Browsers follow hints to connect somewhere although such a page may load nothing. Measured in Chrome and Firefox. So only elements that show something stay, and no address of another place. Pictures in SVG were measured too, and need no cleaning.
- **The page trusts only the board that opened it**, also if another program gets its address later.
- **Code is shown with unseen signs written out**, such as those that turn the direction of writing, because people read it before they say yes. Results keep theirs.
- **A project with a link to another computer is refused on Windows**, because Windows already tells that computer who the user is when it looks at the link. So is any link in the place of our own files in `.cakrawala`.
- Known limits: links to another computer were only tested with made-up paths, because making a real one on Windows needs rights that the computer of the owner does not give. Safari was not tried.

### D33. GitHub tests only the Mac (25 December 2026)
Nobody here has a Mac, and nothing was tested on one since 23 December. For public repositories, GitHub's standard machines cost nothing, also those with macOS.

- `just check-mac BRANCH` starts all tests on `macos-15`, for a branch that is on GitHub. Nothing starts by itself, not even with a push. It is done before bigger steps.
- If the repository is not public, the job is skipped, because Macs cost the most then. The larger machines cost money even for public repositories, so they are not used.
- Linux and Windows stay on the computer of the owner, which is faster and tests the systems that are really used. Linux on ARM is not tested.

### D34. The board is a web page, with cards and wires of our own (26 December 2026)
Asked by the owner before the page was built: is a web page right, or a native app?

- **It stays a web page in TypeScript, in the browser that the user has.** Browsers already work the same on every system, and views and interactive charts are easiest there. Where Chrome or Edge is installed, `cakrawala board` can open it in a window of its own, without tabs.
- **No Electron**, which the blueprint planned, and no Tauri, whose web view differs from system to system.
- **The logic of the board knows nothing of the web server**, so a native app can use it later. GPUI was looked at for that. It is all Rust and needs no server, but it is still changing (version 0.3), interactive charts would open outside, and drawing would depend on the graphics driver of each computer.
- **Not in WebAssembly.** The heavy work is done by the engine, outside the browser.
- **The canvas, the cards and the wires are our own code, without XYFlow.** They are what people will want to change most (D19), so they should not have the limits of a package. The page has only two larger packages: React, which updates it when something changes, and CodeMirror for the code. Our parts use them only through a module of our own, so that each can be replaced. Not Next, because it brings a server, and ours is the program itself.
- The price for this: moving, zooming, snapping, drawing wires, and use with a keyboard and a touchpad are ours to build and to test in each browser.

### D35. Where the cards are, by relation (26 December 2026)
Adds to D15. The owner asked for places by relation instead of fixed numbers, and whether that works well with Git.

- **Cards follow the wires.** Only a card that was moved by hand is saved, by its distance to a neighbour: the step that feeds it, or the one it feeds. So a new step gets its place in the row, and what was placed by hand moves along.
- **One small file for each moved card**, such as `layout/chart.toml` with `after = "forecast"` and `by = [4, -3]`: 4 squares to the right of `forecast`, and 3 higher. These files belong into Git with the project. No other file of the project changes.
- **Why not one file for all:** tried with `git merge`. Two people who moved different cards got a conflict in one shared file, in JSON and in TOML. With a file for each, there is one only if both changed the place of the same card. With fixed numbers, one new step changed the numbers of every card behind it.
- "Tidy up" deletes these files, and "Put back" right after it restores them. A card that is dragged back to where it would be by itself is not saved any more.
- Whether cards snap is not saved. If a card stands between the lines, snapping is off when the board opens.
- A file that cannot be read, such as one with the marks of a conflict, is reported, and its card stands where it would by itself. It is written anew only when somebody moves the card.
- **The price:** cards that nobody moved can stand elsewhere after a change of the project, or with a newer version of Cakrawala.
- **Wires go around cards that are in their way.** Known limit: only on one level, so on a tidy board of 200 made-up cards 3 of 387 still pass behind one.

### D36. Stories (26 December 2026, planned as part 3.6)
Asked for by the owner: every step can hold a story, for whoever wants to explain things. The mockup and the format are still to be agreed.

- **A layer above.** A story is a Markdown file of its own, such as `stories/chart.md`. It is not in `cakrawala.toml`, and nothing runs because of it.
- **Charts and values are named, not copied**, so they show the newest result, and say so if it is out of date. That is why it comes after the views of 3.4.
- **Equations** are written as `$...$`. This needs one more package, which is asked about then.
- **The editor is the one of 3.2**, CodeMirror, with formatting shown while typing. No second editor.
- **Pictures** can be pasted, and are saved in the project. None comes from the internet, because that would tell a stranger who opened the project.
- What a project says is never read as HTML.

### D37. History of runs (26 December 2026, planned as part 3.7)
Asked for by the owner: running again can cost a lot, so also past runs that were less good must stay within reach, with the board as it was. The details were left to us.

What exists: each result is saved under a fingerprint of all that made it. After a query of 27 seconds was changed, run and changed back, its first result was there at once. What is missing is the text of the old code, the project file of that time, a list, and protection from `cakrawala clear`, which keeps little more than the newest result of each step.

- **Each run remembers the project as it was**: the project file, the code that it names and the places of the cards. Same files are kept once, in `.cakrawala/history/`. Data is not copied, only its fingerprint. Files that a project hides, such as `.env`, are never in it.
- **The list shows** when a run was, what changed since the one before, how its values differ, how long it took and how heavy it was. The same is in the terminal, so that scripts and agents can use it.
- **Looking never runs anything.** An old run opens as a board that can only be read. What has no saved result says so, such as SQL that ran inside another step.
- **Bringing back** writes the old files, after showing what would change, and keeps the present ones as D29 does. Results that still fit are used.
- **Space:** there is a limit, and what is cheap to make again goes first. We know what each result cost, and other tools do not. A run that the user marks stays. `clear` says how much of the history it would take, and asks.
- **It does not replace Git.** Git has the versions that somebody chose to keep. The history has the runs, also those that nobody committed. Results stay out of Git.
- **Known limits:** if data was changed since then, an old result can be shown but not made again. Runs from before the recording are not in it.

The recording was agreed and built on 26 December 2026. Showing it comes later, in part 3.7.
- **The format:** `.cakrawala/history/files/HASH` is a text, each one once. `.cakrawala/history/projects/HASH.json` is `{"format": 1, "files": {"PATH": "HASH"}}`, once for each different project. The ledger has the hash of the project next to each run, and an older Cakrawala then does not open that ledger any more.
- **What is in it:** the project file, the code that it names, and where the cards are. Never data, nothing hidden, and nothing behind a link that leads out of the project. Files over 4 MB and what does not look like code by its name are not in it either. `left_out` names them, so that nobody thinks an old version is complete.
- **When:** as the first step of a run starts. A run in which nothing had to run leaves nothing. Runs of agents in their branches are not recorded, because a branch goes away.
- **Deleting it:** `cakrawala clear --history` shows how much it is and asks. `clear` alone keeps it, but still deletes old results, which are then missing in the history. Those of a run with a star stay (D44).
- **Known limits:** a password that somebody typed into code or into the project file is kept until the history is deleted. What is code shows only in its name, so data in a file such as `dump.sql` is kept too, if a step names it in `uses` and no node says that it is data. A file that is saved in the moment between checking it and starting the first step can be recorded in its newer version.

### D38. A terminal on the board (27 December 2026)
Asked for by the owner, who chose a real terminal over one with only our own commands, and agreed to the packages.

- **It is a shell of the user in the folder of the project**, in the panel, next to the tabs of the step. Each project has its own.
- **It is off unless the board is started with `cakrawala board --terminal`.** Without it, whoever gets hold of the address of the board can only run what the user allowed. With it, they can do everything that the user can. That includes what otherwise needs a terminal, such as the yes for a branch of an agent (D32).
- **The checks at the door are the same as for everything else on the board:** the key, the name of the computer and where a page is from. The rules for what the page may load and run are unchanged. xterm.js adds styles in a way that these rules forbid, so the page puts the same text where a script may put it.
- **What is shown cannot act.** Links that a program prints do nothing, and no program can read or fill the clipboard. Programs can ask the terminal things, such as where the cursor is, and the shell takes the answer for something typed. So only one page answers, and only at once. The colours are never told, because a program can set them first and so decide what the answer is. A program therefore cannot find out by itself that the background is dark.
- **The shell belongs to the board and not to the page.** It goes on when the page or the tab is closed, and a page that comes later gets the last 512 kB of what it said. That is only in memory.
- **The end of the board ends everything in it**, also what runs in the background. Known limits: what was started with `setsid` or in `tmux` stays, as in every terminal, and what was started with `sudo` may refuse to end. A second Ctrl-C ends the board without waiting for programs that do not listen. If the board is killed or crashes on Linux or macOS, only the shell hears of it. bash and zsh then end their programs, very small shells do not. On Windows the system ends all of it, except what the shell asked another part of Windows to start, such as a scheduled task.
- **The end of the shell also ends everything in it**, also what was started with `nohup`. All programs are asked first and have one second. On Windows, a program with a window of its own, such as Notepad, is not asked, so what was not saved in it is lost.
- **Packages:** `@xterm/xterm`, `@xterm/addon-fit` and `@xterm/addon-webgl` draw it, `pty-process` starts it on Linux and macOS. All have the MIT licence. The page grows from 95 to 211 kB, compressed.
- **An exception to the rule against `unsafe`:** Rust cannot start a program in a console without a window on Windows. `crates/cli/src/board/terminal/windows.rs` asks Windows directly. It is one small file, and is read separately from the rest.
- **The shell** is the one in `SHELL` on Linux and macOS, and Windows PowerShell on Windows, by its complete path, so that no file in a project can take its place.
- **Known limits:** a shell can run something by itself when it starts, such as `git` for its prompt, and the settings of git in a folder can name another program. So opening a terminal in the project of a stranger is as risky as going there with `cd`. Some keys belong to the browser, such as Ctrl-W. F6 leaves the terminal, because Tab is a key that shells need. It was not tried with a screen reader. On Windows, some programs do not work in a project on a network drive or in WSL (an address that starts with `\\`), and the shell does not start in a folder with a path of more than about 258 letters. Windows has to be 10 (1809) or newer.

### D39. Colours in the question before a run (27 December 2026)
Asked for by the owner: one should see which word is a command and which are its parameters. Adds to D23.

- **In a line that starts a program, the command is teal and bold, options are purple, and all other words stay white.** A line below says what these colours mean. It is the same on the board and in the terminal. Without colours, the words are the same.
- **Yellow keeps its meaning**, "notice this", such as the network or a hidden file.
- **An option is a word that begins with `-`**, up to `--`, and that is no number. Programs can read their words in another way, so the colours only help with reading. What is asked, and what a yes counts for, does not depend on them.
- **The question on the board says which folder it is about.** Tabs with the same name show the end of their folder, as much as tells them apart.

### D40. Changing a project on the board (27 December 2026)
Asked for as part 3.2. The owner agreed to it from a drawing. Adds to D32.

- **Code is changed in the panel and saved automatically**, a moment after the last key. Ctrl-Z takes it back, also after it was saved. A run waits until everything typed is saved.
- **Nothing that somebody wrote is lost.** Each save says which version it changed. If another editor changed the same file in the meantime, nothing is written, both versions are shown, and the user chooses. The other one is kept in the history.
- **New steps, data and wires write the lines that one would write by hand** into `cakrawala.toml`, and nowhere else. Comments and the order of everything else stay. The Setup tab shows these lines.
- **A change that would give the project a new mistake is refused with the reason.** A project that has mistakes already can still be repaired step by step.
- **Deleting a step leaves its code where it is**, and says so. New code goes into `nodes/`, and never into a file that is there already.
- **An input that the SQL does not read is a warning and no mistake**, so that one can connect a step first and write the SQL then. For the SQL of another database it stays a mistake.
- **A step that others need cannot be deleted**, and the board says who needs it before one tries. A new name for a step leaves the names of inputs and of its file, and that is said too.
- **After choosing between two versions, one can still take the other one**, until somebody types. Older versions are in the history (D44).
- **What is allowed with a click** is the internet and the graphics card. Paths and `everything` are written by hand, because they open much more. The yes of D10 is asked again after each change of that kind.
- **Known limits:** the Setup tab has no `packages`, `for_each`, `reuse`, `connection` or words of a program yet. They are written by hand. Without that, the café example was made on the board only, and its project file is the same as the one written by hand. A program without a file of its own, a file over 4 MB and one with two kinds of line ends are changed in another editor. Touch and screen readers were not tried.
- **Packages:** CodeMirror 6 with its languages for SQL, Python, R and the shell, as agreed in D34. All have the MIT licence. The page grows from 211 to 363 kB, compressed.

### D41. Tabs that can stand anywhere (27 December 2026)
Asked for by the owner, who wants to move tabs as in VS Code, and agreed to from a drawing. Changes the panel of D32.

- **Each tab of a step, and the terminal, can be dragged** to an edge of an area, where it gets an area of its own, or into another row of tabs. Dragging a whole row moves all of its tabs. The cards always stay on the page. It stays one window: no tab becomes a window of its own.
- **All areas are about the card that was clicked.** Only the terminal is about the project. After a click on another card, the area with the result shows the result again, and the others keep the tab that was open.
- **The arrangement is the same for all projects** and is kept in the user's own folder, in `board.json`. A button puts everything back. An arrangement from before this is forgotten once.
- **Two projects can show side by side.** Only the window knows which ones, until it is closed. More than two would leave too little room for each.
- **Everything works without dragging**, through a small menu: the button with three dots, the right mouse button, or the menu key.
- **Tabs in a row always have the same order**, so there is no sorting by hand.
- **Known limits:** an area cannot reach below or next to all the others at once, only next to one of them. On a touch screen, projects are moved with the menu only. Touch and screen readers were not tried.
- **Packages:** none. The page grows from 360 to 364 kB, compressed.

### D42. A scratchpad for trying lines (27 December 2026)
Agreed to by the owner from a drawing, as part 3.3. Adds to D32 and D40.

- **It is a tab next to the terminal**, and belongs to the project and not to a step. It can be moved like the others (D41). Each try is a few lines of SQL or Python with their result below.
- **A try reads any result of the project by its name**, and `forecast.cups` for one of several. What it reads has to be there already: a try never runs a step.
- **Trying changes nothing.** No step, no file and no result of the project is different afterwards, and the status and the record of runs do not know about it. What was typed is kept in `.cakrawala/scratch`, only on this computer. The results are gone when the board ends.
- **The same rules hold as for a step:** weighed before it runs, the same sandbox, the same limits, the same question before heavy work. Light SQL answers while somebody types, if light SQL runs automatically (D32). Python always waits for a click, because its weight is only a guess.
- **A yes to a try is only for tries.** It is kept apart from the yes to the project (D10), so a step that comes later with the same name is asked about. Where there is no sandbox (D28), the first Python try of a project is asked about, and later ones are not, as with a step whose code changes.
- **"Make it a step" writes the file and the wires** as one would by hand, and the try is gone then. For Python it has to have run once, so that it is clear what the step gives.
- **Python begins with nothing each time**, so there is no hidden state as in a notebook. A run of the project waits as long as Python runs here, because each of them can use all of the memory.
- **Known limits:** Python here cannot import files of the project, and `global` is refused. Of a long text, only 32 kB are shown. There can be 50 tries. Not in `cakrawala` on the command line, and not for R and other programs.
- **Packages:** none. The page grows by 4 kB, compressed.

### D43. Views and their files (27 December 2026)
Agreed to by the owner from a drawing, with the format of the file, as part 3.4. Settles what D19 and D32 left open.

- **A view is a page of cards** that explains the results. It has a tab next to the scratchpad. A card shows, always in this order: a title, one large value with a note, a chart, a picture, a table and a text. All but one of them can be left out.
- **Each view is one file in `views/`**, such as `views/week.toml`, which a person or an AI can write by hand as well as the board:

  ```toml
  title = "This week at the café"

  [[card]]
  title = "Next week"
  value = "forecast.busiest"
  note = "will be the busiest day"
  across = "date"
  draw = [
    { line = "cups", from = "daily", name = "Sold" },
    { line = "cups", from = "forecast.cups", name = "Forecast" },
  ]
  text = "Each coming day gets the average of the same weekday so far."
  ```

- **A chart is made of layers:** `line`, `bars`, `points` or `band`, which takes two columns, as in `band = ["low", "high"]`. `across` is the column from left to right. `colour` can be blue, orange, teal, purple or grey. Green, yellow and red are left out, because on the board they mean something. `picture` shows a result that is a picture, and `table` one that is a table, with `rows` rows.
- **A view only names results.** It has no code and no addresses, all of its texts are shown as plain text, and no step ever runs because of it. If a result is missing or out of date, the card says so.
- **A mistake says its line and stays on its card.** The other cards are shown. `cakrawala check` lists the mistakes of all views and fails then. (28 December 2026)
- **The board keeps what somebody wrote by hand**, with comments. It changes only the card that was changed, and never overwrites a file that is different by then. The views are a part of the history (D37), and a step that gets a new name gets it in the views too.
- **Our own reader and our own charts.** OpenUI and json-render were tried on the same screen (`spikes/08-views`). Each would add 115 kB or more to the page, and the limit was 60. Ours adds 9 kB with the charts.
- **A chart of many rows is made from fewer points.** Of a line, each part keeps its first, last, lowest and highest value. Of points, a sample is shown, and the card says so.
- **Known limits:** 400 bars, only one for each place, 100 words from left to right, 10 layers in a chart, 100 cards in a view and 50 views. No chart from a table of more than 50 million rows, or from a CSV result above 256 MB. Cards cannot be moved with the pointer yet, only in the file. A page that a step made (D19) cannot be a card yet.

### D44. Looking at the history (27 December 2026)
Agreed to by the owner from a drawing, as part 3.7. Settles what D37 left open. It is the same in the terminal, as `cakrawala history`.

- **The list has a tab of its own**, next to the views. Each run is one line: when it was, what changed since the one before, how its values moved, how long it took and how heavy it was.
- **A click shows the project as it was then** on the same board: its cards, code, results and views. A yellow line says so. Nothing runs and nothing can be changed there. The project of now is not touched, and light SQL goes on in it.
- **Data is not kept**, so a data card only shows rows if the file is still the same. Otherwise it says why it shows none.
- **Two runs can be compared**, or one and the project now: the lines of the files on the left, and the rows, pictures and values on the right.
- **Bringing back writes the old files**, after a question that names them and says which results fit again. What is there now becomes a version in the list first. A file that the old run did not have stays. If something changes while the question is open, nothing is written.
- **Results of earlier runs may take 5 GB in each project.** Above that, those go first that are quick to make again. A star keeps the results of a run, also from `cakrawala clear`. The limit is kept in `.cakrawala`, so it holds only on this computer.
- **Before the yes of D10, no result of it is shown**, because a project from somebody else can bring a history of its own. On the board, nothing at all is. Where a file may be written is checked again for each one.
- **What an old version would do is asked again** if the user has not allowed it since.
- **Known limits:** what a step printed is not kept. Runs from before this have less to show. The list has the runs of this computer only. Touch and screen readers were not tried.
- **Packages:** none.

### D45. Proposals of agents on the board (27 December 2026)
Agreed to by the owner from a drawing, as part 3.5. Changes D29 and D32, which let only a terminal answer a proposal.

- **A yellow line at the top says that an agent proposes something**, and the steps that would change have a yellow frame. Both stay until there is an answer.
- **A tab of its own shows what it would do**, with the facts of `cakrawala proposal`: the grade and work before and after, how each result differs, the changed lines, and what the project would newly do on this computer. The one sentence from the agent is in quotes, and the board says that nothing else is from the agent.
- **Each step has a tick.** Without one, it stays as it is. What a picked step needs comes along, and the board says why.
- **One click takes it.** The click only counts for exactly what was shown. If the agent changed the proposal or the user anything in the project since, nothing is written, and the board shows it anew. A button does nothing for a moment after its content changed, so that a second click cannot answer what nobody has read. A newer proposal never takes the place of the one that somebody reads, and if the agent changes that one, the buttons only come back after another look.
- **It is no yes to its programs.** Something that starts a program or reads a new file is named before it is taken, and asked about before it runs, as in D10. That yes is about a program and what it reaches, not about its code. So if the code of a program changes that the user already allowed, nothing asks again. The board and the terminal say so before it is taken, and where there is no sandbox (Windows and Mac) also that it can do everything the user can.
- **Nothing is left out in silence.** Long lines go on below. If more lines differ than fit, the board says how many, and where the file is.
- **The weight before and after is from the same moment.** If the project changed since, both are weighed again, so that a change by the user does not look like one of the agent.
- **Old versions are kept as in D29**, and the board shows the line that brings them back.
- **Refusing is for good**, with a reason if somebody gives one.
- **Before the yes of D10, no proposal is shown**, and a board that was started by an agent answers none.
- **Known limits:** an agent that controls your browser could click it (D32). If only some steps are picked, the results are still those of all steps, and the board says so. Of a picture that differs, the board says only that. Touch and screen readers were not tried.
- **Packages:** none.

### D46. Stories on the board (27 December 2026)
Agreed to by the owner from a drawing, as part 3.6. Settles the mockup and the format that D36 left open.

- **The Story tab** of a step is an editor. Headings, bold, lists, links, values, charts and pictures look as they will while one types, and the signs of Markdown show only around the cursor. Buttons above it write them for those who do not know the signs.
- **The file** is `stories/STEP.md`, ordinary Markdown in UTF-8, at most 256 KB. The board shows up to 1,000 of them, with 16 MB together. `{forecast.busiest}` is the newest value of a result. A fenced block ` ```card ` holds one card, written as in a view (D43). `$...$` and `$$...$$` are equations. Other programs show the values and charts as their text.
- **Values and charts show the newest result, and say so if it is out of date.** Nothing runs because of a story. A chart is made and changed with the form of the views, so nobody has to write its text.
- **Pictures** are pasted, dropped or chosen, and saved as `stories/pictures/STEP-1.png` and so on: PNG, JPEG, GIF and WebP up to 20 MB, which our program recognizes by their content and not by their name. One that is not in that folder is not shown, because one from the internet would tell a stranger who opened the project.
- **A button on the board shows how each story begins**, in a box below its card. A click on it opens the whole story.
- **A step that gets a new name takes its story along**, and the other stories then use the new name too. A story without text has no file. What a deleted step had stays in the folder, and a step cannot take its name as long as both have a story.
- **Nothing that somebody wrote is lost.** Saving works as for code (D40): if the file changed in the meantime, both versions show and the user chooses. Stories are a part of the history (D37), and an earlier run shows the ones that it had.
- **What a project says is shown as text**, never as HTML. Links open only with Ctrl and a click, and only web pages and mail. Pointing at one shows where it really goes.
- **Known limits:** equations showed as they are written until D47. A deleted picture stays in its folder. Pictures are not in the history. Spelling is not checked, because some browsers send the text to their makers for that. A password that somebody types into a story is in the history too, as with code (D37). Touch and screen readers were not tried.
- **Packages:** none.

### D47. KaTeX draws equations (28 December 2026)
Agreed to by the owner from pictures of both candidates. Settles what D46 left open. KaTeX draws the equations of LaTeX, and nothing else of it.

- **KaTeX and not Temml**, because it brings its own letters. So an equation looks the same on every computer. Temml would add 0.2 MB instead of 0.6 MB, and uses the fonts of the computer.
- **The letters are in the page**, and the page gives them to the browser itself. So nothing is loaded, and no rule about what the page may load had to change.
- **An equation can only be an equation.** Links, pictures and names for parts of the page are off.
- **It cannot define commands**, such as with `\def` or `\newcommand`, and has at most 2,000 letters. In a test, a short one that defines a command held up the page for more than five minutes.
- **If something is wrong, its text and the reason show.** On the board, where a story only begins, equations stay text.
- **Packages:** `katex`, with the MIT licence. Its letters have the SIL Open Font License, which allows packing them into a program if its text comes along. Both texts are in the page. The page grows from 1.3 to 2.0 MB, or from 402 to 748 kB compressed.

### D48. Views and stories in proposals (28 December 2026)
Agreed to by the owner from a drawing. Goes on with D45, and settles what D43 and D46 left open.

- **An agent can propose a view or a story too**, alone or with steps. It writes `views/NAME.toml` or `stories/STEP.md` in its branch, like any other file.
- **Each has a tick of its own**, on the board and in the terminal, where one picks it by its file. Without the tick, it stays as it is.
- **The board shows a view as cards**, before and with the proposal next to each other, and only those that differ. The lines of the file are one click away. A story shows its changed lines.
- **The cards show the results of now**, because taking a proposal runs nothing. If a card has nothing to show and the proposal changes its step, it says why, and that this can be different after the next run.
- **A view brings the step that it shows**, and a story the step that it is about, if the project does not have it yet.
- **What the user wrote is never overwritten.** If both changed the same view or story, it cannot be taken, and the rest still can. A view or story that the agent deletes stays, because a missing file can also be an accident.
- **A view with a mistake cannot be proposed.** The agent hears of it with the line when it writes the file. The same goes for a view whose name has spaces, commas or invisible characters, because it could look like another one.
- **They run nothing**, so they change no weight, no rights and no result, and the board does not call what is compared outdated because of them.
- **An agent can read the views and stories of a project that it works on**, whole and up to 256 KB each, as it reads code. Hidden files stay hidden.
- **Known limits:** pictures of a story do not come along. If a taken step no longer gives a column that a view of the user draws, only that view says so.
- **Packages:** none.

### D49. Values of a step on its card (28 December 2026)
Asked for by the owner with a picture of ComfyUI, and agreed to from a drawing. One can try other values without touching the code. Adds to D12 and D40.

- **What a program names up front is meant to be changed**, and shows on its card: the parameters of `run` in Python, the options of a script with `argparse`, and the options in the command line of any other program. A number somewhere inside the code is not meant for that, so the board does not offer it.
- **Nothing runs to find them.** The names, types and first values are read from the text of the code. A parameter of a type that nobody can type in, such as a table, does not show.
- **A number has arrows and a field, a `Literal` a menu, and yes or no a box to tick.** An arrow goes by the last digit of the value in the code: from 7 by 1, from 0.25 by 0.01.
- **Settings are folded until somebody opens them.** One line on the card says how many there are and how many were changed, and a click on it opens or folds that card. The S key does the same for the card that has the focus.
- **Which cards are open is no part of the project.** It is kept for each project in the user's own folder, in `cards.json`. The saved places of the cards are those of folded cards. An open card only pushes the ones below it down, and they go back when it is folded.
- **The code stays as it is.** For Python steps, only values that differ from it are written, into `settings` in `cakrawala.toml`. For scripts and programs, the option in the command line changes. If somebody goes back to what the code says, it is taken out again.
- **Grey is what the code says**, and what somebody chose has the normal colour. The Setup tab has the same values, and one button that puts all back.
- **Nothing runs before a click.** The step and what comes after it are out of date. Going back to an earlier value brings its old result back.
- **Another command line needs another yes before it runs** (D10), because it could do something else. The values of a Python step do not.
- **A new Python step says in a comment how that works**, so that people learn to write their steps this way.
- **What is not sure is not offered.** Of a program that is no Python script, only options with a number, or with `=` and a value, show. An option of a script that is shortened or joined with others, such as `-d9`, does not show. If something else in the code can change a first value, the card says "not set" and not a value that may be wrong.
- **If a value is refused, Run starts nothing**, so nobody gets a result of the old value by mistake.
- **Known limits:** options of `click` and `typer` do not show, and neither do steps in SQL. A parameter shows only if its name can be one in `settings`, so without capital letters. A card shows ten values, and the Setup tab all of them. Options that only matter together with another one are not grey. "Make this a setting" for values inside existing code comes later.
- **Packages:** none.

### D50. Smaller improvements of the board (28 December 2026)
Agreed to by the owner from a drawing, as the last part of step 3.

- **A tab closes without a question, except when something would be lost.** If somebody typed in a file that was also changed outside of the board, the board asks which version stays, and the other one goes into the history. If something cannot be saved, the tab says so and stays, and a second click on × closes it.
- **A project with a mistake can be used from the start.** The mistake shows with its line, and below it are the tabs that belong to the project: Scratchpad, Views, History, Proposals and Terminal. An earlier run can be brought back from there (D37).
- **Each mistake shows once.** The line at the top is red for mistakes and yellow for what nobody can know. That steps have to run again has no colour.
- **Results stand on a card in the order of the project file**, and wires between the same two cards each bend at another place.
- **Large numbers have separators, from five digits on**, so a year stays a year. This is only for values from a table. What a program gives as a `value` is text, and `10115` can be a postcode, so it stays as it was written.
- **No text is smaller than 12.5 pixels.**

### D51. Tables can be sorted, filtered and searched (28 December 2026)
Agreed to by the owner from a drawing.

- **A click on the name of a column sorts**: the smallest first, the largest first, and as it is in the table. Empty values are always last. **The sign beside the name filters**: numbers and days from where to where, and texts by a list of their values. More than 50 different values are no list, and there one types a part of the text. One field searches all columns.
- **It is always about the whole table**, and not only about the rows that show. DuckDB does it, in a process of its own that ends when nobody waits for it any more.
- **It changes only what one sees.** No file of the project changes, no step gets other rows, and nothing is remembered after the page is closed.
- **More than light work asks first**, with its weight, once for each table. The server decides that, and not the page.
- **Numbers in tables have separators as on the cards (D50)**, except in columns called `id` or with a name that ends like that.
- **A single number on a card is 16 pixels high** and still bold. The card is as wide as before.
- **A table has a title**: the name of its file and the folder it is in, or its step and the file with its code. It stands in one row with the search, the filters and the number of rows and columns, and that row stays in sight. The number of rows is no longer beside the tabs too.
- **The name of a step beside its tabs has the same box behind it as a growth such as `O(n)`**, so that nobody takes it for a tab. The middle of the name and of the tabs is on one line. The box is in the theme (`title` and `titleEdge`), so a skin can change it or leave it out.

### D52. One library of parts before the lasso (29 December 2026)
Asked for by the owner, who found the lasso too special to come next. It replaces the order of steps in the plan.

- **The library has the controls and the charts.** So far, each screen of the board styled its own buttons and fields, and small things had to be agreed on again each time. The owner agreed to the list from a drawing, with maps of the world and of countries as an addition for later.
- **People, views, stories and later a chat use the same parts.** So each part has a name, a short list of settings that are only data, and mistakes that say what is wrong. An AI puts parts together and writes no code, as D19 says.
- **A part gets columns and does the counting itself.** A confusion matrix needs to know which column is the truth and which is the prediction. For large tables DuckDB counts, and the page gets only what it draws.
- **Still our own code**, without a library for charts (D43), and every colour, font and shape comes from the theme.
- **A chat on the board is not decided.** Until now the plan was that people bring their own agent. The library works with both.

### D53. How a view names a part, and how much of its look can be changed (29 December 2026)
Agreed to by the owner. Adds to D43 and D52.

- **A card names a ready-made part with `show`**, and gives its settings as data:

  ```toml
  [[card]]
  title = "What the model gets right"
  show = { part = "confusion_matrix", from = "guesses", truth = "drink", predicted = "guess" }
  ```

  `draw` stays as it is, for charts made of layers. A card has one of the two.
- **`cakrawala parts` lists all parts with their settings**, and agents get the same list from `cakrawala mcp`.
- **Colours and the rest of the look of a chart can be changed, also by a script.** The owner named matplotlib and seaborn as the measure for how much is possible, but not for their syntax or their default look. Good defaults come first, and nobody has to change anything.
- **Every chart answers the pointer**, asked for by the owner: a point says its values and what else belongs to it, a bar or a cell its value, and a percentage how many it is and out of how many. The keyboard can do the same.
- **A chart is only a picture until the pointer enters it.** Only then does the page prepare what finds the mark under the pointer, and it forgets that again when the pointer leaves. In a try with 20,000 points this took 1 ms in Chrome and 3 ms in Firefox.
- How the look is changed is in D54.

### D54. How the look of a chart is changed (29 December 2026)
Agreed to by the owner from drawings. Settles what D53 left open.

- **In the file**, in a table of its own below the card. Only what is named there changes:

  ```toml
  [card.style]
  colours.Sat = "orange"
  colours.Sun = "#c58af9"
  order = ["Sat", "Sun", "Fri", "Mon"]
  up = { to = 8, name = "minutes" }
  lines = [{ at = 5, name = "goal" }]
  values = true
  ```

  The form on the board writes the same lines.
- **By a script:** a step gives the same settings as data, and the card names its result, as in `style = "look.style"`. The script runs as a step like any other and never in the page, so a project from somebody else cannot run code there.
- **A person may name any colour.** The name of a colour in the theme changes with the skin, and one like `#c58af9` stays. This loosens D43, which leaves green, yellow and red out. The defaults still never use these three.
- **The values of a mark show in a small box beside the pointer.** The line below a chart stays, with the newest or most important value.
- **Settings that are not in the example** are named in the same way when they are built, and `cakrawala parts` lists them.

### D55. Ready-made parts have standard names (29 December 2026)
Asked for by the owner, who agreed to the list. Settles the names that D53 left open.

- **A part has the name that people know from other tools**, such as Scatter plot, Dumbbell chart or Gantt chart, and not one of our own, such as "Points" or "Timeline". So people and AI find it at once, and what they read elsewhere about such a chart holds here too.
- **In a file, the name is the title in small letters with underscores**, as in `scatter_plot`. Nobody has to learn a second name.
- **The sentence that says what a part is for stays plain**, so a search for "spread" still finds a histogram.

### D56. Charts can stand on the canvas (29 December 2026)
Asked for by the owner, for workflows where one wants to look at a result at once, and agreed to from a drawing. Adds to D32, where a card of the canvas shows only a picture or a single value.

- **A chart card stands beside its step, with a wire from the result it draws.** To add one, one pulls the wire of a result to an empty place and lets go, or presses "+ Chart".
- **One result can go to many charts and many steps at once.** Each has a wire of its own.
- **There is one kind of card, "Chart", and not one for each chart.** One picks the chart from pictures while adding the card, so it shows at once, and can change to another chart later.
- **A chart card is not a step.** It draws the result again when the step has run, and changing it runs nothing.
- **A step keeps its result while a chart draws it**, also a step that would otherwise run inside another one. For a step of a database, its rows are then copied to this computer when it runs. Whoever takes a proposal with a chart is told so.
- **It is built directly after step 4 and before the lasso**, because it uses the parts of step 4.

### D57. The board comes with a dark and a light theme (29 December 2026)
Agreed to by the owner, after seeing the theme with which step 4 tested that one file changes every part.

- **The light theme is designed with as much care as the dark one.** That test theme is not it: its dull colours, beige areas and font with serifs were chosen to be different, not to look good.
- **It keeps the blue and orange of the dark theme.** Bars and areas may be bright, while words and thin lines are darker, because bright colours are hard to read on white.
- **It comes after the charts on the canvas (step 4.5)** and starts with a drawing. How a person changes from one theme to the other is settled there.

### D58. Thirteen more parts come after the charts on the canvas (29 December 2026)
Agreed to by the owner. They were on the list of step 4 as "later".

- **These thirteen:** ranks over time, trend and season, Q-Q plot, parallel coordinates, contours, SHAP values, silhouette, spectrogram, directions in a field, decision tree, dendrogram, network, and a picture with measurements.
- **A drawing at real size comes first**, as for all parts. They get the names that people know (D55): `bump_chart`, `seasonal_decomposition`, `q_q_plot`, `parallel_coordinates`, `contour_plot`, `shap_beeswarm_plot`, `silhouette_plot`, `spectrogram`, `quiver_plot`, `decision_tree`, `dendrogram`, `network_graph` and `image_measurements`. The owner agreed to the drawings and names on 30 December 2026.
- **They draw what a step has made and train nothing.** A decision tree, for example, is a table with its splits.
- **How some of them count (30 December 2026):** a decision tree takes the answer in the first row as "yes". Of a seasonal decomposition, every place in time has to be there. A silhouette plot uses all columns with numbers, and above 10 columns it counts fewer rows, picked by chance, and says so. A contour plot with more than 50,000 corners is refused, because its lines would only be noise.
- **Maps, the lasso and sound wait.** The maps need borders with a licence that allows it, and the lasso is a step of its own.

### D59. `cakrawala check` also draws each card once (29 December 2026)
Agreed to by the owner, after an AI made a card that had nothing it could draw, and the check found no mistake in it.

- **The check draws each card of the views once and names those that fail**, with the reason that the board would show. So a person or an AI finds them before anybody opens the board.
- **It runs no step.** A card whose step has not run yet is not a mistake.

### D60. A chart of the canvas is a small file (30 December 2026)
Agreed to by the owner from a drawing. Settles how the charts of D56 are kept.

- **Each chart is a file of its own**, `charts/NAME.toml`, with the same settings as a card of a view. So it is in the history, can be shared, and an AI can write one.
- **Its place on the canvas is in `layout/chart-NAME.toml`**, as for steps. Moving a chart changes nothing else.
- **A step keeps its own result while a chart draws it.** SQL that only other SQL uses normally runs inside of those and keeps nothing, so there would be nothing to draw.

### D61. The canvas stays readable when there is much on it (30 December 2026)
Agreed to by the owner. Each one gets a drawing at real size before it is built.

- **Zoomed out, a card shows only its name and its grade**, large enough to read.
- **After a delete there is a button to undo it**, for steps, charts and wires. Only the last delete can come back, for as long as its message is there. If one of its files changed since then, nothing comes back and the board says which one it was, so nobody loses what they wrote.
- **The wires of the chosen card stand out**, and the others fade.
- **Later:** choosing several cards at once, a menu on the right mouse button and a list of all keys.
- **How complexity is written stays as it is**, as in `O(n log n)`, without a line below it that offers help.

### D62. People choose the theme and the background of the canvas (30 December 2026)
Agreed to by the owner from drawings. Settles how one changes the theme of D57.

- **A button at the right end of the row of projects** opens a small menu: dark, light, or the same as this computer. The board begins with the dark theme.
- **In the same menu one picks the background of the canvas.** The first drawing of the light theme had a very pale one, where the owner could hardly see the lines. The light theme has Silver (the first one), Sky and Sand, and the dark theme Charcoal (the first one, as before), Black, Grey, Navy and Forest.
- **An own colour is possible too.** The page works out the grid, the wires and the words on it, so that they can be seen on every colour. Cards and panels stay as the theme has them.
- **Each theme remembers its own background.** The choice is kept for the user, in `look.json` in the folder of the user, and not in the project. So a project looks for each person as they like it.

### D63. Scripts that run on every system, and moving old ones over (30 December 2026)
Asked by the owner, who had to translate Bash scripts to PowerShell before. Agreed to by the owner. Goes on with D11, D12 and D17.

- **Python and SQL are the recommended way to write a step that runs on every system.** Python already handles files in the way of each system, and the packages of a project are the same everywhere. There is no script language of our own.
- **Bash and PowerShell steps stay**, for scripts that somebody already has. They run where that shell and the programs they call are installed.
- **After the first release there is an import for scripts.** It begins with a whole script as one step, and with simple pipes such as `a | b | c`, where each part becomes a step. It shows what it would make before anything is written.
- **Nothing translates every Bash script by itself**, because that could not be trusted. An agent can write the same thing in Python as a proposal, and the old and the new results are compared before it is taken.
- **Known limits:** Python does not hide every difference. Windows does not replace a file that some programs have open, and usually takes `A.txt` and `a.txt` for the same file.

### D64. The app is made with Flutter, and the core works with any launcher (31 December 2026)
Decided by the owner after three trials: a window with the web view of the system (`spikes/09-app-window`), Electron (`spikes/10-electron`) and Flutter (`spikes/11-flutter`). Replaces D34 where it says that the board is a web page. The parts of D34 on our own canvas, cards and wires stay.

- **The Rust core is the product. Whatever shows it is a launcher, and can be replaced.** The core has one door, a list of calls that is written down and has a version. Our own app uses this door and nothing else. So somebody can make a very different launcher, in any language, without a change to the core.
- **What every launcher would need belongs to the core**, such as numbers, grades, words and the reading of files. A launcher draws, and says what somebody clicked.
- **Our launcher is a native app made with Flutter**, for Windows, Linux and the Mac, and later for phones. The owner knows it, it draws the same on every system, and nothing web-based is needed for our own screens. The web page stays as it is until the app can do the same.
- **What to draw is described as data, in our own format:** cards, charts, views and stories. An AI or any program can put our parts together with it, and brings no code (D19).
- **Pages of other tools** that need scripts, such as those of Plotly, get a small closed viewer: no network, no project and no key of the board. It uses the browser engine that Windows and the Mac have. On Linux such a page opens in the normal browser at first.
- **Our own code where we can.** Nobody knows how long others look after theirs. The terminal and the editor begin as copies of `xterm` and `re_editor`, which their MIT licence allows, and are ours from then on. Flutter itself stays the one large dependency. Its version is fixed and changes only when we choose.
- **Licences:** only MIT, BSD, Apache-2.0 and those like them come into the app, and a check looks at Dart packages as it does at Rust ones. Nothing under the GPL. LGPL and MPL only with a yes of the owner. Letters that we ship are under the OFL. Those of Windows are never shipped, and WebView2 is used where it is installed.
- **First a test of what could still go wrong** (`spikes/12-flutter-risks`). If a part of it fails, the owner decides again before the board is written anew.
- **Known limits:** at most 60 pictures a second on Linux until Flutter changes that. About 24,700 lines of the page have to be written again.

### D65. The top of a project is one row (31 December 2026)
Agreed to by the owner from a drawing, because the top took too much room (170 pixels, now 42). Only for the app. The web page stays as it is.

- **The grade is a button in its colour** with four small bars, so that it can be told without the colour too. Beside it stands in one sentence what makes the project so heavy.
- **The line of weights opens with a click on the grade**, together with a list of all steps, the heaviest first. What nobody knows is in it with its whole reason.
- **"Run light SQL automatically" is now "Auto-run".** The whole sentence shows under the pointer, and screen readers say it.
- **Mistakes and warnings have lines of their own below**, only while there are any, and are never cut.
- **In a narrow window** the words about the last run go first. That a run failed is always shown.
- **Tried and dropped:** the same buttons on the canvas took no room at all, but they covered cards.

### D66. The window asks before it closes while something still runs (31 December 2026)
Agreed to by the owner from a picture of it. Only for the app, but the core tells any launcher what it needs for the same question.

- **It asks for a run or a try of any open project,** also if its tab is closed, because they end with the core. What runs in another terminal goes on, so nobody is asked about that.
- **It also asks for a program in a terminal of the app,** also in the background. A shell that only waits for the next line is no reason.
- **The main button keeps the window open.** The other one stops everything and closes.
- **If the core does not answer, the window closes** after two seconds at most. Nobody is held by a core that is broken.
- **Known limits:** a loop of the shell itself, without a program, is not noticed. A shell with a helper of its own beside it, as some prompts have, can lead to a question too many.

### D67. Areas to the left and right of the cards that fold (31 December 2026)
Asked for by the owner and agreed to from a drawing. Only for the app.

- **The project is on the left, the step on the right.** Views, History and Proposals stand on the left, Result and the other tabs of a step on the right, and Scratchpad and Terminal below, folded at first. Every tab can still be dragged anywhere.
- **Each area folds on its own** to a narrow strip with the names of its tabs. A click on a name opens it there. The button shows a frame with one side filled, and on both sides it is next to the cards.
- **Keys:** `[` for the left side, `]` for the right side, and `P` for all of them.
- **In a narrow window, areas fold by themselves,** so that the cards keep 420 pixels: the left side first, the step last. What somebody opened last stays open.
- **Who never moved an area gets these places. Who did keeps their own,** and "Put everything back" gives the new ones.
- **A card can be left again** with a click beside the cards, or with Escape. The step stays on the right, because an empty area would help nobody.
- **Known limit:** the web page does not know folded areas. It shows them open, and forgets that they were folded when somebody moves one there.

### D68. The window has our own top row, and results can be copied and saved (31 December 2026)
Asked for by the owner and agreed to after trying it on Windows. Only for the app.

- **The grey bar of the system is gone.** The tabs of the projects are in the top row, with the logo at the left and minimize, maximize and close at the right. On a Mac, the three round buttons of the system stay.
- **The system still moves and sizes the window,** so edges, double clicks and the window menu work as everywhere.
- **Two signs copy and save what shows:** a picture as a picture, a table as rows that a spreadsheet takes, or as a CSV file. They stand above the result and on the cards of a view.
- **The core makes the rows, not the app,** so any launcher can offer the same (`docs/DOOR.md`).
- **Searching in text and a menu for the right mouse button** came right after it (D71).
- **Known limits:** folders, tries of the scratchpad, pictures in a story and small charts on the canvas have no such signs. All but folders have the menu of D71. A cell that begins with `=` is written as it is, and a spreadsheet can take it for a formula.

### D69. Settings in the app, and each one counts at once (31 December 2026)
Asked for by the owner, so that most things need no restart and no flag, and agreed to from a drawing.

- **A gear in the top row opens them,** or Ctrl and a comma. There is no button to save.
- **What is in them:** the theme, the background of the canvas, how large everything is, a way back for moved areas, from which weight on a run asks, the most time, memory and disk for a step, the terminal, and the version with all licences.
- **They stay in `settings.toml`** in the user's own folder, as before. The app changes only what somebody chose there, so notes and everything else in the file stay. A file with a mistake is never touched, and the app says what is wrong in it. How things look stays in `look.json`.
- **The terminal can be switched on without `--terminal`.** The app asks once before, and it starts at once. Switching it off ends what runs in it, and the app asks before if something does. A board in a browser does not look at this setting, only at `--terminal`, as in D38.
- **They do not go through the door** (`docs/DOOR.md`), but through the input of the core, where only the program that started it can write. So whoever gets hold of the address and the key still cannot switch the terminal on or take a limit away.
- **Not in there on purpose:** passwords of databases, and what an agent may spend. Both still need a yes in a terminal.
- **Known limit:** a run that goes on keeps the limits that it began with.

### D70. A wire can have a colour, if somebody wants that (31 December 2026)
Asked for by the owner, as a choice and never forced, and agreed to from a drawing.

- **A click on a wire shows five colours and "as usual".** Without a choice, every wire looks as before.
- **Blue, teal, purple, pink and orange.** No green, yellow or red, because they mean something on the board. A launcher decides how each looks, and the app has its own shades for the light and the dark theme.
- **A coloured wire keeps its colour** when its card is chosen. It then only gets thicker, and the others get calmer, as before.
- **Each has a small file in `layout/`,** beside the places of the cards, so the colours come along with Git and with the project. They follow a new name of a step, a result or an input, go with the wire, and come back with undo or an earlier run. They never decide whether a step runs.
- **Known limits:** a wire is chosen with the mouse only, and then the keyboard works for its colours. A colour that is newer than an earlier run stays when that run comes back, as the place of a card does.
- **The board in a browser does not show them.** Only the app does, and any launcher can (`docs/DOOR.md`).

### D71. The app searches in text, and pictures have a menu (31 December 2026)
Agreed to by the owner from a drawing. Only for the app.

- **Ctrl and F opens a small field** at the top right of an area: for code, what a step printed, a story and the terminal. On a Mac it is Cmd and F. It marks all places, says "3 of 12", and begins at the cursor. Enter and the arrows go on, Shift and Enter goes back, and Escape leaves the cursor at the word.
- **In a terminal it is Ctrl, Shift and F** on Linux and Windows, because the shell and many programs use Ctrl and F themselves. It begins with what came last.
- **Large and small letters are the same.** There is no replacing.
- **The right mouse button on a picture or a chart** offers to copy and to download it. That works in results, on the cards of views, for small charts on the canvas, in stories and in the scratchpad. The two signs of D68 do the same, for the keyboard too.
- **Known limits:** at most 10,000 places in each text. In a terminal, a place in the very first lines can lie below the field. In what a step printed, a word is not found where a line of more than 4,000 letters is cut.

### D72. Looking closer: every kind of data, with few screens (1 January 2027)
The owner asked how to show tons of pictures, then waves and DNA, and then every kind of data, and left the design and the order to the agent in charge. The list of kinds is `docs/DATA.md`. Only for the app.

- **The data takes the place of the cards**, and the sides keep their places: groups on the left, all of it as one strip below, what is picked on the right, the steps before and after on top. Escape brings the cards back.
- **Eight shapes instead of a screen for each format.** Each format is one reader in the core (`crates/engine/src/looking/`), and each shape one view in the app (`app/lib/closer/`). A new format needs no new screen.
- **From far away one sees a summary, close up the thing itself.** The summary leaves out nothing that stands out: a strip shows the lowest and highest value of each place, and wrong pictures come first. Only what shows is read. What needs all of a large file says before how heavy it is.
- **A table can show as the files that it names.** So a filter in SQL gives a wall of pictures, such as all wrong guesses. Nobody has to connect the table with the folder.
- **Our own code reads the formats.** No package was added. Formats for which a good program exists, such as DICOM, BAM or MP4, become something that we read in a step.
- **The look of a file never changes it.** What somebody picks or filters there is not kept yet.
- **The lasso waits** (step 5), as the owner asked.
- **Known limits:** files that are packed (`.gz`) are not read yet, sound cannot be played, and maps have no streets, because those would come from the internet.

### D73. The first release comes next, with looking closer in it (1 January 2027)
Agreed to by the owner. It settles whether the release comes before steps 5 to 7.

- **Step 4.8 is part of it,** because it shows best what makes Cakrawala different.
- **The lasso comes after it.**
- **Before it is announced:** the attack tests of the steps in a database and of the board, done by a person (D24, D32), and the trademark search of D31.

### D74. Somebody without a project starts in the app, not in a terminal (1 January 2027)
Agreed to by the owner from a drawing. A download is of little use if the first step is to write a file by hand.

- **While no project is open, the app shows a start screen:** begin with a file, make a new project, open one, the last four projects, and three examples.
- **"Begin with a file" asks nothing else.** It makes a project that is called as the file, and the file fills the middle at once.
- **New projects go into `Cakrawala` in the home folder,** or into any folder that somebody chooses. A new one never goes into a folder that has something in it.
- **Data is copied into the project.** The original stays as it is, and a project can still be moved as one folder. Who has too much data to copy writes its path into `cakrawala.toml`.
- **The examples are copies** of `cafe`, `restock` and `taxi`, which need nothing else on the computer.
- **Only the launcher can ask for this,** through the input of the core (`DOOR.md`) and not through a web call. So whoever gets hold of the key of the board still cannot name a folder.

### D75. Proteins open as ribbons, and mmCIF files are read (2 January 2027)
The owner asked whether we have something like PyMOL, and put this before the other open formats. Only for the app.

- **mmCIF is read with our own code,** with the same result as PDB. New and large structures are only there in mmCIF. Chains and parts have the names and numbers that scientists use, not those that the collection gives them.
- **A molecule with chains opens as ribbons:** wide where a chain is wound up, an arrow where it is stretched out, a thin tube between them, and a ladder for DNA and RNA. Full atoms, and small ones with bonds, are still one choice away. The thin line of each chain is gone, because the ribbons show the same and more.
- **A click on a ribbon shows the atoms there,** with all of each part that is as near as the slider says.
- **Where a file does not say what is a helix and what a sheet, the core works it out** in the way of Kabsch and Sander (1983), and the app says that it did.
- **The core sends the path of each chain,** and not ribbons. So another launcher can draw them in its own way, and a ribosome does not need all of its 149,000 atoms for it.
- **This is a viewer and no PyMOL.** Selections by commands, scripts and pictures for print stay with PyMOL. A step can still write a file that somebody opens there.
- **Known limits:** no surface, no two structures over each other, and a crystal shows only what its file lists. Files for crystals of small molecules also end in `.cif`, and open as text.
