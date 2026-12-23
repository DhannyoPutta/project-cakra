# Decisions

## Open

### O1. When to make the repository public
Private for now. Before switching: a trademark search for "Cakrawala" (DJKI in Indonesia, WIPO elsewhere).

### O2. Contributor sign-off
**Proposed:** require a signed-off commit (DCO) from outside contributors. A sign-off keeps their work under Apache-2.0 only. If the company should ever get different terms, contributors would have to agree to that separately, so settle this before accepting the first outside contribution.

### O4. How a step that runs a command is written in the project file
People will keep these files, so this is agreed before it is built. It adds to format 1 (D7), and existing projects stay valid.

**Proposed:**

```toml
[nodes.photos]
data = "photos/"                      # any file or folder, not only tables

[nodes.sizes]
run = ["exiftool", "-csv", "-r", "{photos}"]
inputs = ["photos"]
gives = "csv"                         # a table, so SQL can read it

[nodes.large]
code = "nodes/large.sql"
inputs = ["sizes"]

[nodes.sheet]
run = ["bash", "nodes/sheet.sh", "{photos}", "{large}", "{output}"]
inputs = ["photos", "large"]
gives = "png"

[nodes.upload]
run = ["pwsh", "nodes/upload.ps1", "{sheet}"]
inputs = ["sheet"]
gives = "txt"
```

- `run` is a program and its arguments, as a list. No shell reads it, so it means the same on every system. Pipes and loops go in a script, run by `bash` or `pwsh`.
- `{name}` becomes the path of that input. An input that is not mentioned arrives on standard input, and only one may do so.
- `{output}` becomes the path to write to. Without it, whatever the program prints is the result.
- A table reaches a command as CSV. `{large.parquet}` asks for Parquet instead.
- `gives` is the type of the result: a file ending such as `csv`, `txt` or `png`, or `folder`. `csv` and `parquet` are tables. Giving a SQL step anything else is an error when the project loads.
- Steps that do not wait for each other run at the same time. `after = ["backup"]` waits for a step without using its result.
- A command starts in the project folder. An exit code other than 0 fails the step, and error output becomes its log.
- The result is reused while the command, its inputs and the project files it names stay the same. `uses = ["lib/"]` adds files it reads without naming them. `reuse = false` runs it every time, for example for a download.
- `{print}` in an argument is an error when nothing has that name. `{{print}}` passes the text `{print}`.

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
- A node marked not repeatable always saves its result. Otherwise it would change underneath the nodes that read it. This covers `random()`, the clock, sampling, and SQL whose answer depends on row order, such as any `LIMIT` or `any_value()`. In a test on 5 million rows, such queries gave up to 6 different answers in 6 runs.
- A result going into or out of Python is saved. `cakrawala check` warns when a node feeding Python uses `SELECT *`, which read 8 times more in the test.

Known limits: two causes do not show in the SQL, so those nodes count as repeatable. The last digits of a sum of floating-point numbers can differ, and so can the choice between tied rows in a sorted window.

A column with a clock's name, such as `localtime`, makes a node count as not repeatable. Writing `trips.localtime` avoids that.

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
- runs commands or Python

The approval is stored outside the project, so a project cannot approve itself. The question lists what the project wants to do.

Why mixing data matters: DuckDB chooses which parts of a remote Parquet file to fetch, and SQL can make that choice depend on local data. The other server sees which parts were asked for, so a hostile project could leak a local file that way, also through a saved result. The security review of step 1.3 showed this with the DuckDB program and a local server, not with Cakrawala itself.

Known limits: approving a project with commands or Python means trusting it fully, because those run as the user until there is a sandbox (step 2.8). Changes that arrive later, for example through `git pull`, are not asked about again.

### D11. Linux pipes with a UI: what that means (23 December 2026)
- **Any command or program can be a step**, including Bash and PowerShell scripts. Python is one case of this, not a separate design.
- **Steps pass files and text**, and not only tables.
- **Steps are declared in our own project file.** Notebooks share everything through one hidden kernel. Here each step says what it takes and what it gives.
- **Flows can fork.** One result can feed several branches. Steps run one after another where one needs the other, and at the same time where not.
- **A whole project can be used as a command** in Bash or PowerShell, reading and writing like any other.

Commands, files and text come first. Data flowing on while a step is still working comes later, because saving and reusing results depends on each step finishing.
