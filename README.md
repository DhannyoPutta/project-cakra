# Cakrawala

**Know before you run.** A local-first data science workspace that shows how heavy your work is, and which parts make it heavy, before anything runs.

**Think of Linux pipes, but with a UI.** Small steps that each do one job, connected so that the output of one feeds the next. It is meant to be more than a step-by-step notebook or a canvas for simple analytics.

Early work. Today it runs projects from the command line, with steps in SQL, in Python or as any other program, whatever language it is written in. SQL steps can also run in your own database. A step can also answer yes or no and decide which steps come next. Before anything runs, it grades how heavy the SQL steps are and how their work grows with the data. It learns how heavy Python and other programs are from their last run. `cakrawala board` shows a project in your browser and runs it there. You can write the code there or in your own editor.

**This is not a release.** The project file and the commands can still change, and the security tests are not finished. Do not run projects from people you do not trust.

- [Blueprint](docs/BLUEPRINT.md): the vision
- [Plan](docs/PLAN.md): changes to the blueprint, stack, order of work
- [Decisions](docs/DECISIONS.md): what is open and what is settled
- [Contributing](CONTRIBUTING.md): how changes are made

## Set up

Install [rustup](https://rustup.rs), [uv](https://docs.astral.sh/uv/), [just](https://just.systems), [cargo-nextest](https://nexte.st) and [cargo-deny](https://embarkstudios.github.io/cargo-deny/), then:

```sh
just setup    # turn on the commit name check
just doctor   # are the tools present?
just check    # format, lint, tests, licences
```

Start the program with `just` or `cargo run`. A development binary does not find DuckDB when run directly.

## Try it

```sh
cargo run -p cakrawala -- preflight examples/taxi     # how heavy is it? Runs nothing
cargo run -p cakrawala -- run examples/cafe           # the first time it asks about the programs it runs
cargo run -p cakrawala -- run examples/cafe           # nothing changed, so nothing runs
cargo run -p cakrawala -- why chart examples/cafe     # what changed since the last run
cargo run -p cakrawala -- log chart examples/cafe     # everything the step printed
```

While a step runs, a line such as `60/200` or `30%` that it prints becomes a progress bar. This works in any language, and tqdm does it already.

Before an extreme step starts, `run` asks you. In a script nobody can answer, so there the step is left out and the run fails, unless you wrote `--allow extreme`. A step can also have a limit, which stops it and keeps everything else:

```sh
cakrawala run --limit time=10min --limit memory=4GB
```

What should hold for every project is in the settings of the app, behind the gear. The app keeps it in `settings.toml`, which you can also write yourself, in your own folder. That is `~/.local/share/cakrawala` on Linux, `~/Library/Application Support/cakrawala` on macOS and `%LOCALAPPDATA%\cakrawala` on Windows:

```toml
ask_from = "heavy"      # or light, medium, extreme, never
limits = { time = "2 h", memory = "8 GB", disk = "none" }
```

Without it there is no limit for the time. A program is stopped at 80% of your computer's memory, and any step is stopped when less than 5 GB of the disk is free, or half of what was free at the start if that is less.

A project can set limits for one step in `cakrawala.toml`. Of these and yours, the lower one holds:

```toml
[nodes.match]
code = "match.py"
limits = { time = "10 min", memory = "4 GB" }
```

The time counts from when the step starts. Getting Python packages before that is not part of it. For a step in a database, the limits of its login hold too.

Before the first run of a project, `run` lists what it wants to do on your computer. On Linux, a program sees only the files that its step names, and has no internet. A step asks for more with a line in the project file, and you see that before you say yes:

```toml
[nodes.weather]
code = "weather.py"
uses = ["places.txt"]     # a file that it opens by itself
allow = ["network"]       # or "gpu", a folder such as "~/models", or "everything"
```

You are asked again if the project later wants more than that. Windows and macOS have no such sandbox yet, and the question says so.

The code of a program does not tell how heavy it is. After its first run its grade is learned from that. To know before, let it try a piece of its data. It really runs, on 1,000 rows and then on more, but no result is kept:

```sh
cakrawala try match
```

A step can answer yes or no, and other steps wait for that answer. In SQL it gives one row with one column that is true or false, and a function in Python returns `True` or `False`:

```toml
[nodes.low_stock]
code = "low_stock.sql"
inputs = ["stock"]
gives = "choice"

[nodes.order_list]
code = "order_list.py"
inputs = ["stock"]
after = ["low_stock.yes"]     # runs only if the answer is yes
```

[examples/restock](examples/restock/cakrawala.toml) has both ways, and a step that goes on with the one that ran.

A project also works as one part of a pipe. `--in` hands it data and `--out` prints a result:

```sh
cat may.csv | cakrawala run --in trips --out by_zone | sort
```

A step can also run in a ClickHouse or PostgreSQL that you already have, in its own SQL. Only the result comes back, and a step without `connection` joins it with files on your computer. [examples/targets](examples/targets/cakrawala.toml) shows how a project says that. Your address and password stay in your own folder:

```sh
cakrawala connect shop    # asks for the address, user and password, once
cakrawala run
```

`cakrawala help` lists the other commands.

## The board

```sh
cakrawala board examples/cafe
```

This opens the project in your browser. Each step is a card with its grade, and a wire goes from a step to the ones that need its result. Click a card to see its result, code, output and why it would run. The button at the top right runs everything that is out of date.

Result, Code, Setup and the other tabs can stand where you want them. Drag a tab to the edge of an area to put it there, for example the code next to the result, or into another row of tabs. The lines between the areas make them larger or smaller. The button with three dots does the same without dragging, and puts everything back. The P key hides all of them. The board remembers this for all your projects.

You can build and change a project here too. Pull a wire from the edge of a card to an empty place for a new step, or to another card to connect the two. "+ Data" adds a file of the project. The Code tab changes the code of a step and saves it automatically. The Setup tab changes its name, inputs, results, settings and what it may do, and shows the lines in `cakrawala.toml` that this makes. They are the same as if you had written them yourself.

Values that a step takes are on its card, so you can try others without touching the code. The line that says how many settings there are opens them. If the function of a Python step begins like this, its card has a number with arrows, a menu and a box to tick:

```python
from typing import Literal

def run(sales, days: int = 7, average: Literal["mean", "median"] = "mean", holidays: bool = False):
```

So give `run` a parameter for everything that somebody may want to change, with the value that is right most of the time. What you change goes into `cakrawala.toml`, and the code stays as it is. The options of a script with `argparse` work too, and so do those in the command line of any other program.

To try something first, open the Scratchpad tab. Write a few lines of SQL or Python there and use any result by the name of its step. Light SQL answers while you type, Python runs when you click. Nothing in the project changes, and what you typed stays on your computer. If you want to keep it, "Make it a step" writes the file and connects it.

The Views tab is a page that explains your results, with charts, single values, pictures, tables and text. "+ Card" adds one, and you see it while you choose. Nothing runs again when you change a view. Each one is a small file in `views/`, which you or an AI can also write by hand.

A chart can also stand on the board, beside its step. Pull the wire of a result to an empty place and let go, or press "+ Chart", and pick one from the pictures. It draws itself again when its step has run, and one result can feed as many charts as you like. A chart is no step: it is a small file in `charts/`, and changing it runs nothing. One thing is different while a chart draws light SQL that would otherwise run inside the next step: it then runs by itself, so that there is a result to draw.

The Story tab of a step is for explaining it. Write as in any text editor: headings, lists, links and pictures look as they will while you type. "Value" and "Chart" put in a result, which stays up to date automatically. The button "Stories" on the board shows how each story begins, below its card. A story is an ordinary Markdown file in `stories/`, and writing one runs nothing.

The History tab lists every run, with what you changed before it and how the results moved. Click one to see the whole board as it was then, compare it with the project now, or bring it back. Nothing runs for that. Old results may take 5 GB in each project, and then those go first that are quick to make again. A star keeps a run for good. In a terminal, `cakrawala history` does the same.

If an agent proposes a change, a yellow line at the top says so. The Proposals tab shows what it would do to the weight, the results and your files. You tick the steps that you want and take them, or refuse. [More about agents](#work-with-an-ai-agent) is below.

You can also keep using your own editor. After you save a file, the board shows the change automatically. Light SQL on files of your computer runs again right away, without a click. Python, programs, databases and all that is heavier wait for one. The switch "Run light SQL automatically" turns that off, and is remembered for each project.

Cards can be moved. Where you put them is kept in `layout/` in the project, and "Tidy up" forgets it again. The same holds for charts.

Several projects can be open in one window, each as a tab. While the board is open, type `cakrawala board FOLDER` in another terminal to add one. The + has the projects that you opened before. Closing one of these tabs stops nothing: what runs goes on, and the + opens it again. Drag a project's tab to the left or right half of the window to see two projects side by side.

With `cakrawala board --terminal`, there is also a terminal for each project: your own shell, in its folder. It is off otherwise, because it can do everything that you can, and so could anyone who gets the address of the board. F6 leaves it with the keyboard.

The board listens on this computer only, and its address has a secret key that is new each time. Closing the window stops nothing either. To end the board, press Ctrl-C in the terminal.

## Work with an AI agent

An agent can make a project lighter for you. It works in a copy, may run only as much as you allow, and changes nothing of yours until you say yes. Open a wallet for the project, then tell your agent program to start `cakrawala mcp` with the folder of the project. It speaks the Model Context Protocol (MCP).

```sh
cakrawala wallet --data 20GB --time 30min    # how much its steps may read, and how long they may run
cakrawala wallet                             # what it did with that. --close ends it
```

When the agent is done, it proposes its version. You find it on the board, or in a terminal:

```sh
cakrawala proposal                           # all of them
cakrawala proposal faster                    # one: the grade before and after, which results differ, the code
```

An agent can also write views, charts for the board and stories, which you take or leave like a step. You take all of it, some of its steps or nothing. With `--refuse "the zones are missing"`, the proposal is gone for good, and the agent reads your reason. The versions of your files from before are kept in `.cakrawala/before/`.

The agent sees up to 20 rows of a result at a time, and the company behind it receives them. With `cakrawala mcp --no-rows` it sees none. A step that reads a hidden file such as `.env` runs for an agent only as you approved it, and what it prints stays with you, but the agent can see the rows of its result and of the steps after it. If it wants to start a new program, or read a web address or file that you have not allowed, it has to wait for `cakrawala approve --branch NAME`. An agent that can also use a terminal can go around all of this, so take that away from it if you want the limits to hold.
