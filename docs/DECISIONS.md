# Decisions

## Open

### O1. When to make the repository public
Private for now. Before switching: a trademark search for "Cakrawala" (DJKI in Indonesia, WIPO elsewhere).

### O2. Contributor sign-off
**Proposed:** require a signed-off commit (DCO) from outside contributors. A sign-off keeps their work under Apache-2.0 only. If the company should ever get different terms, contributors would have to agree to that separately, so settle this before accepting the first outside contribution.

### O3. Leave edges between SQL nodes unfinished, although risk test 0.2 missed its target
[The test](../spikes/02-lazy-edges/README.md) required all four chains to read within 10% of hand-written SQL. Three matched it exactly and one read 55% more, because of a grouping step the hand-written version did without. The fallback agreed beforehand, saving every edge, would read 12 to 49 times more than hand-written SQL on the same chains.

**Proposed:** set the fallback aside and keep edges lazy.
- Neighbouring SQL nodes run as one query.
- A SQL node with several SQL consumers is repeated inside each of them, in the same DuckDB process. Its result is saved instead if it is marked not repeatable.
- A result going into or out of Python is saved. `cakrawala check` warns when a node feeding Python uses `SELECT *`, which read 8 times more in the test.

Settle this before step 1.5.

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
