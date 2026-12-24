# Decisions

## Open

### O1. When to make the repository public
Private for now. Before switching: a trademark search for "Cakrawala" (DJKI in Indonesia, WIPO elsewhere).

### O2. Contributor sign-off
**Proposed:** require a signed-off commit (DCO) from outside contributors. A sign-off keeps their work under Apache-2.0 only. If the company should ever get different terms, contributors would have to agree to that separately, so settle this before accepting the first outside contribution.

## Made

### D1. DuckDB is linked in development and compiled in for releases
Compiling DuckDB is slow, so development downloads the library. Consequence: a development binary only starts through `cargo` or `just`.

Checked 22 December 2026 on Linux x64: `--features bundled` gives a binary that runs on its own with no DuckDB library. The build took 15 minutes on 6 cores, so it belongs in a release job and not in every CI run. The debug binary is 910 MB. The size of an optimised build, and reading Parquet from the bundled build, are not checked yet.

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

Known limits: approving a project with commands or Python means trusting it fully, because those run as the user until there is a sandbox (step 2.8). Changes that arrive later, for example through `git pull`, are not asked about again.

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
- A command gets a fixed list of environment variables, such as `PATH` and `HOME`. Other variables, such as access tokens, do not reach it, and there is no way yet to ask for one. A password inside a proxy address does, because downloads need it.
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
| `cakrawala clear` | Deletes results and packages the project does not use any more, after asking. With `--caches`, also what its steps keep for their next run (D28) |

**`--in` and `--out` make a project work in a pipe:** `cat may.csv | cakrawala run --in trips --out by_zone | sort`.

- `--in trips` puts what arrives in the place of a data node. `--in trips=may.csv` does the same with a file.
- `--out by_zone` prints a result, and `--out by_zone=zones.csv` writes it to a file. Only the steps it needs run. With several results, `--out forecast.cups` says which.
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
