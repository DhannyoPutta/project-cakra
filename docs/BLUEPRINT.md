# Cakra: a data science workspace that knows the price before it runs

Source: the 13-page Gemini discussion, plus checks made on 22 December 2026 (links at the end).
By Orca Cakrawala Data. *Know before you run.* The command is `cakra`. Trademark and company name searches are still to do.

## 1. The product

A local-first data science workspace. Work is a graph of code, SQL and remote jobs on a spatial board. People and AI agents edit the same graph. Before anything runs, the engine says what it will read, what it will cost, where it can run, and how sure it is.

**The core idea: the price check controls execution.** The discussion treats reactivity, cost estimates, agents and remote workers as four features. They work better as one mechanism, called *preflight* here:

| Preflight says | What happens |
|---|---|
| Cheap, and within your limit | The node re-runs by itself, like a spreadsheet |
| Expensive | The node goes stale, shows its price, and waits for you |
| Too big for this machine | The engine offers other places to run it, each with its own quote |
| An agent asked for it | It runs only inside the budget you gave that agent |
| Unknown | It says "unknown", and runs on a sample first to learn |

### What using it feels like

You open a board on a weak laptop. The data is 400,000 images on a desktop at home. You add an embedding node, and it shows three quotes: *this laptop: does not fit; home desktop: free, about 40 min, based on 3 past runs; cloud spot machine: priced, about 10 min.* You pick the desktop and close the lid. Later you lasso a strange cluster on the map, and every price downstream drops because 400,000 rows became 4,000. You tell your terminal agent "find out what these are". It works on a branch, tests on a sample, and returns a proposal with a before-and-after price. You merge it like any Git change.

(Numbers in that story are illustrative.)

## 2. What the discussion got wrong

Most of it holds up. These points don't, and each one changes the design.

| The discussion says | What I found | Design change |
|---|---|---|
| Use Ray for pooled machines | Ray supports multi-node clusters only on Linux; Windows and macOS are experimental and untested [1] | Build a small pull-based worker. Ray becomes an optional executor for Linux clusters |
| Cap donated hardware with Docker `--cpus --memory --gpus` | Containers on a Mac have no access to the Apple GPU [2] | Workers run natively under OS limits. Containers are optional |
| Embedding Atlas gives you WebGPU/WebGL2 | Version 0.24 dropped WebGL2 [3]. WebGPU on Linux is on by default in Chrome only for some Intel and NVIDIA setups [4] | WebGL is the baseline renderer. WebGPU is an upgrade when present |
| Lasso-to-downstream is novel | Orange has long sent selected points to the next widget [5] | Keep the feature, but don't pitch it as the invention |
| KNIME's AI is only a bolted-on chat | KNIME documents exposing workflows as MCP tools [6] | "Has MCP" is not a differentiator |
| Complexity is static and deterministic | Only graph shape is. Bytes after a filter depend on the data. BigQuery dry runs return 0 for tables with row-level security, and one user reported 8 TB estimated against 420 MB processed [7] | Every number carries a range and a reason (section 5) |
| Add up complexity along the critical path | Money and bytes add up over **all** nodes. Only depth and time follow the longest path. Memory is the peak of what runs at once | Each measure gets its own rule |
| Zero-copy between nodes | True inside one process. Between processes you share memory-mapped files. Filtering still copies rows | Promise "no needless copies", and push filters into the scan |
| Store the lasso as a polygon | The discussion warns against this on page 8, then brings it back on page 9 | Store row keys. Keep the polygon only as a drawing |

### Is there still a gap?

Yes, but it is narrower than the discussion claims. The closest products:

- **Zerve**: graph-based notebooks, cached outputs, agents and MCP. Sold as managed cloud or enterprise self-hosting [8].
- **marimo pair**: agents working inside a live reactive notebook [9].
- **Flowfile**: open-source visual pipelines on Polars, with AI pipeline building [10].

On the pages I read, none of the three mentions a price check before running. That is a sign, not proof. **Your bet is preflight, plus agents that must respect it, plus your own machines as one computer.**

## 3. Feasibility

| Capability | Verdict | Why |
|---|---|---|
| Reactive graph with caching | **Proven** | marimo, ComfyUI and build systems all do it |
| Query remote Parquet without a full download | **Proven** | DuckDB and Polars read only the needed columns and row groups |
| Plain files that work with Git | **Proven** | Code in `.py` and `.sql`, wiring in one manifest |
| Agents through MCP | **Proven** | The official Rust SDK implements the current spec, including long-running tasks [11] |
| 2D lasso over millions of points | **Proven** | regl-scatterplot is WebGL, has a lasso, and claims up to 20 million points [12] |
| Price for SQL, LLM input and file scans | **Buildable** | Dry runs, token counters and file metadata exist. Quality varies by source |
| Pooling your own machines across all three systems | **Buildable** | iroh lists Windows, macOS and Linux support [13]. Scheduling and recovery are yours to write |
| Runtime of arbitrary Python | **Learned only** | Cannot be known up front. Needs a sample run or history |
| Hard limits on donated hardware | **Uneven** | Good on Linux and Windows, weak on macOS, weak for GPU memory everywhere |
| Safely running strangers' code, or trusting their results | **Do not build** | Invite-only machines you trust. A public pool is a different company |
| 3D scene-editor selection | **Later** | You already deferred it. The selection format below leaves room |

## 4. Architecture

```
   Board (web UI)        CLI          Your agent (Claude Code, etc.)
        |                 |                    |  MCP
        +-----------------+--------------------+
                          |
  ================= ENGINE (one Rust binary) =================
   Graph      reads manifest + code, tracks what is stale
   Preflight  estimates every node, compares places to run
   Policy     budgets, permissions, approvals
   Scheduler  runs, cancels, retries, resumes
   Ledger     SQLite: every run, its estimate and its actual
   Artifacts  results stored by content hash
  ============================================================
        |              |               |               |
     DuckDB         Python          Remote          Pool worker
     process        process         job/API         (same binary,
                    (uv env)        (BigQuery,       other machine,
                                    ComfyUI, HTTP)   over iroh)
```

**One binary, three roles.** The same program is the engine on your laptop, the host that holds data, and the worker on a friend's desktop. "Weak laptop plus strong host" is then only a setting: the UI connects to an engine elsewhere.

**User code never runs inside the engine.** A crash or memory blow-up kills one node, not the workspace.

### Decisions that are hard to reverse

1. **Strict graph, no shared kernel.** Nodes see only their declared inputs. To keep the freedom of a notebook, add a *scratchpad* that can read any result but feeds nothing until you promote it to a node.

2. **Edges can be lazy.** If every node saves its output, a filter in node 3 cannot reduce what node 1 reads. So an edge carries either a finished result or an unfinished query. Neighbouring SQL and selection nodes merge into one DuckDB query, and Python nodes force a result. This is what makes "stream without downloading" true across a board.

3. **Results are named by what produced them.** The key is a hash of the code, parameters, inputs, locked environment and executor version. Remote inputs use their version tag. Unchanged work is never redone, and branches cost almost nothing.

4. **Non-repeatable nodes are pinned.** LLM calls and web requests keep their recorded result until you ask for a fresh one. A reactive graph must never quietly re-bill you.

5. **A subboard is a node.** It has typed inputs and outputs, so it can also be a CLI command or an MCP tool without extra work.

### Files on disk

```
my-project/
  cakra.toml           nodes, connections, budgets (the wiring)
  nodes/embed.py       plain Python, runs without the app
  nodes/clean.sql      plain SQL
  selections/odd.toml  row keys (or their hash) + where they came from
  layout/main.json     positions only; safe to ignore in review
  pyproject.toml       with uv.lock, the exact environment
  .cakra/              cache and ledger, not committed
```

Code owns logic and the manifest owns wiring. Neither is generated from the other, so the "two-way sync" problem in the discussion goes away.

### The executor contract

Everything that can run work implements the same four calls:

```rust
trait Executor {
    fn describe(&self, node: &Node) -> Ports;
    async fn preflight(&self, node: &Node, inputs: &[Stats]) -> Estimate;
    async fn run(&self, job: Job) -> RunStream;   // progress, logs, results
    async fn cancel(&self, run: RunId);
}

struct Estimate {
    bytes_read: Range, peak_memory: Range, usd: Range, seconds: Range,
    output: Stats,          // so the next node can be estimated too
    external_calls: Range,
}

struct Range { low: Option<f64>, likely: Option<f64>, high: Option<f64>, basis: Basis }
enum  Basis  { Exact, Bound, Learned { runs: u32 }, Unknown }
```

## 5. Preflight in detail

Your four axes stay. What changes is that each number says how it is known.

| Axis | How it is computed | Combined across the graph by |
|---|---|---|
| Structure | Depth, fan-in and fan-out, nesting | Longest path and counts |
| Data | File metadata, query plans, dry runs | Sum of bytes; peak of memory |
| External | Remote calls and non-repeatable nodes | Count |
| Money | Provider prices x bytes or tokens | Sum, as a range |

**Time comes back as a fifth, optional number.** You replaced it with complexity, which is right for comparing two flows. Choosing between your laptop and a cloud machine still needs time, so show it only when it is learned from real runs.

**Three layers, in order:**

1. **Ask the source.** Parquet metadata, BigQuery dry run, LLM token counting. LLM output is unknown, so show a range up to the output limit.
2. **Learn.** Run on a small sample, compare with the ledger, and extrapolate. Flag operations that grow faster than their input, such as joins.
3. **Enforce.** Pass real caps where they exist (maximum bytes billed, maximum output tokens, timeouts, memory limits). An estimate can be wrong. A cap still holds.

After each run the ledger records estimate against actual and shows the engine's own accuracy. That record is hard for a competitor to copy, and it earns trust.

**No single score.** Show the four axes and let people sort by any one.

## 6. Agents

Agents get a small set of MCP tools:

`inspect_graph` · `read_schema` · `read_sample` · `preflight` · `propose_change` · `run_branch` · `get_run` · `get_selection`

- **Agents work on branches.** A proposal contains the code diff, the four-axis diff and a comparison of results on a sample. You merge it.
- **Agents hold a wallet, not a key.** Each session gets limits on money, bytes and time. Raising them happens in the UI or CLI, never through a tool the agent can call.
- **Data is untrusted.** A row can contain text that tries to instruct the agent. Limits are enforced by the engine, so a fooled agent still cannot overspend or read secrets.
- **Secrets stay in the system keychain.** Nodes refer to them by name.
- **You share a view.** `get_selection` gives the agent the exact points you lassoed, and an agent's selection lights up on your board.

## 7. Selections

```toml
[selection.odd_cluster]
kind    = "keys"            # later: "box3d", "cluster", "predicate"
key     = "image_id"        # a stable column, never a row position
ids     = "sha256:..."      # small sets are committed beside this file
from    = "umap@sha256:..." # the exact map it was drawn on
drawing = [[0.1, 0.4], [0.3, 0.9], [0.5, 0.2]]
```

If the map is recomputed, the row keys still point to the same images. The board marks the drawing as out of date and offers to keep the rows or redraw. The future 3D box writes the same file, so nothing downstream changes.

## 8. Pooled machines

1. The owner invites a machine with a one-time code. Machines identify each other by cryptographic key, with no VPN to set up.
2. Workers **pull** small batches on a timed lease. If a laptop closes, the lease expires and another worker takes the batch.
3. Batch size adapts to each machine's speed.
4. Only results travel back: embeddings, labels, metrics. The host saves each batch once, even if two workers finish it.
5. Cloud data is pulled once to the host. At Google's example rate of $0.12 per GB for the first TB [14], a 1 TB pull costs roughly $120, and it should happen once, not once per worker.

**Your image scenario, end to end.** The host packs the raw images into one Lance dataset instead of loose files. Workers make a single heavy pass that adds embeddings, basic statistics and 128-pixel thumbnails as new columns. The weak laptop loads only map coordinates and thumbnails, and fetches a full image when you click it.

**Same design, three places to run it:**

| Situation | Where the engine runs | Where the heavy work runs |
|---|---|---|
| Weak laptop, no paid Colab | Your desktop, or the laptop | Pooled machines, or a cloud spot machine in the bucket's region |
| Company-hosted | A server inside the company network | Company workers, or an existing Ray cluster. Data never leaves |
| Friends or teammates pooling | One host machine | Everyone's donated share |

**What a contributor's limit really means:**

| | Linux | Windows | macOS |
|---|---|---|---|
| CPU | Hard cap (cgroups) | Hard cap (Job Objects) | Thread count and low priority only |
| Memory | Hard cap | Hard cap | Watchdog stops the job after it goes over |
| GPU memory | No general hard cap | No general hard cap | No general hard cap |

The UI must say "limit" or "best effort" honestly for each machine. GPU jobs are admitted by declared need and stopped if they exceed it.

Embeddings also differ slightly between NVIDIA, Apple and CPU. Record the device for each batch, and offer a "same hardware only" option.

## 9. Stack

| Layer | Choice | Why, and what I rejected |
|---|---|---|
| Engine | **Rust** | One file to install on each system, and it stays clear of the user's Python packages. Python would be faster to start but fights user environments |
| SQL and scans | **DuckDB** | Embedded, reads remote Parquet, works on all three systems |
| Python nodes | **uv**-managed environments, **Polars** encouraged | Fast, locked, no Conda needed. pandas still works through Arrow |
| Data between nodes | **Apache Arrow** files, memory-mapped | Same method on all three systems |
| Tables at rest | **Parquet** | Universal |
| Images and embeddings | **Lance** | Adding a column writes new files without rewriting old ones. DuckDB's extension does **not** list Intel Macs [15], so fall back to Parquet there |
| Ledger | **SQLite** | One file, reliable |
| Machine-to-machine | **iroh** | Encrypted, keyed connections through home routers. Its public relays are for testing only [13], so host your own. Arrow Flight can come later for outside tools |
| Agent interface | **rmcp** (MCP in Rust) | Official SDK |
| UI | **React + TypeScript + XYFlow** | Node canvas already solved |
| Code editing | **CodeMirror 6** in a side drawer | Lighter than Monaco. "Open in my editor" also works, since nodes are files |
| 2D points | **regl-scatterplot** baseline, **Embedding Atlas** when WebGPU exists | Covers every machine. Confirm regl-scatterplot's licence first |
| 3D, later | **Three.js** | Has the camera and box controls you described |
| Desktop app | Browser first, then **Electron** | Tauri is smaller but uses each system's own web view, and its docs list blank windows and crashes on Linux with NVIDIA [16]. A graphics-heavy board needs one predictable renderer |

**Platform promise:** Windows x64, Linux x64/ARM and Apple Silicon are first class. Intel Mac works without Lance. Test all of them on every change from the first commit.

## 10. Build order

Each step is useful alone and has a test that can fail.

| Step | Build | Done when |
|---|---|---|
| **0. Risk tests** | Three throwaway experiments, below | You know whether the bet holds |
| **1. Engine** | Manifest, graph, cache, DuckDB and Python executors, CLI | Editing one node re-runs only what depends on it, on all three systems |
| **2. Preflight and agents** | Estimates, budgets, ledger, MCP | An agent improves a flow, and cannot exceed its wallet when told to |
| **3. Board** | Canvas, code drawer, previews, prices on nodes | You prefer it to Jupyter for your own work |
| **4. Lasso** | 2D map, selections, live price updates | Lasso, close, reopen, run headless: same rows |
| **5. Your machines** | Host mode, workers, leases, quotes for each place | Unplug a worker mid-run and the result is still complete and correct |
| **6. Reach** | Subboards as tools, ComfyUI, cloud executors, 3D | Someone else publishes a node |

### Step 0: the three risk tests

1. **Is preflight honest?** Take 20 real queries over remote Parquet and compare estimate with actual bytes. *Target: actual falls inside the range in at least 18.* If it fails, lead with caps instead of estimates.
2. **Do lazy edges work?** Split one query across four nodes. *Target: bytes read within 10% of the single hand-written query.* If it fails, "stream without downloading" is only true inside one node.
3. **Do two machines cooperate?** Send Arrow batches between Windows and a Mac or Linux machine on different networks, and kill one midway. *Target: no lost or duplicated rows.* If it fails, require a LAN or VPN at first.

The targets are my proposals, so adjust them before testing and not after.

## 11. What to leave out

- A public compute marketplace
- Real-time multiplayer editing (Git branches cover teams at first)
- AutoML and a large library of drag-and-drop cleaning nodes (that is KNIME's ground)
- Your own chat assistant (people bring their agent)
- Your own table format, query engine or point renderer
- Scheduling and enterprise governance

## 12. Biggest risks

1. **Scope.** This is a notebook, an orchestrator and a small distributed system. Steps 1 to 3 must stand alone as a product.
2. **Wrong estimates.** One confident wrong price loses trust. Ranges, reasons and hard caps are the defence.
3. **Rust speed.** If you are new to Rust, step 1 will be slow. The fallback is a Python engine behind the same contract and file format, replaced later. The format matters more than the language.
4. **Strictness.** Data scientists like messy exploration. If the scratchpad feels second-rate, they will go back to Jupyter.

## Sources

1. Ray: [cluster guide](https://docs.ray.io/en/latest/_sources/cluster/getting-started.rst.txt), [installation](https://docs.ray.io/en/latest/ray-overview/installation.html)
2. Docker: [no Metal passthrough in containers](https://www.docker.com/blog/docker-model-runner-vllm-metal-macos/)
3. Embedding Atlas: [release notes](https://github.com/apple/embedding-atlas/releases)
4. WebGPU: [implementation status](https://github.com/gpuweb/gpuweb/wiki/Implementation-Status)
5. Orange: [Scatter Plot widget](https://orange3.readthedocs.io/projects/orange-visual-programming/en/latest/widgets/visualize/scatterplot.html)
6. KNIME: [workflows as an MCP server](https://www.knime.com/blog/knime-as-model-context-protocol-server)
7. BigQuery: [estimating costs](https://docs.cloud.google.com/bigquery/docs/estimate-costs), [user report on clustered tables](https://issuetracker.google.com/issues/176795805)
8. Zerve: [notebook](https://www.zerve.ai/blog/zerve-notebook-introduction), [pricing and deployment](https://www.zerve.ai/pricing)
9. marimo: [marimo pair](https://marimo.io/blog/marimo-pair)
10. Flowfile: [documentation](https://edwardvaneechoud.github.io/Flowfile/)
11. MCP: [2026-07-28 specification](https://blog.modelcontextprotocol.io/posts/2026-07-28/), [Rust SDK](https://github.com/modelcontextprotocol/rust-sdk)
12. [regl-scatterplot](https://github.com/flekschas/regl-scatterplot)
13. iroh: [platform support](https://docs.iroh.computer/compatibility.md), [relays](https://docs.iroh.computer/add-a-relay.md)
14. Google Cloud Storage: [pricing examples](https://cloud.google.com/storage/pricing-examples?hl=en). Check the current rate before relying on it
15. DuckDB: [Lance extension platforms](https://duckdb.org/docs/2.0/core_extensions/lance.html), [Lance write-up](https://duckdb.org/2026/05/21/test-driving-lance)
16. Tauri: [Linux graphics issues](https://v2.tauri.app/develop/debug/linux-graphics/)

Not separately checked, from general knowledge: the operating-system limits table in section 8, and the DuckDB, uv, SQLite, XYFlow, CodeMirror and Three.js rows in section 9.
