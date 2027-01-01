# Cakrawala

**Know before you run.** Cakrawala shows how heavy your data work is, and which step makes it heavy, before anything starts.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/pictures/heavy-dark.png">
  <img src="docs/pictures/heavy-light.png" alt="A project with four steps in the app. Two are marked as extreme, with 334 TB of work, and the code of the one that grows with the square of the data is open. Neither has run.">
</picture>

*1.5 million taxi rides, each compared with all others. That would be about 334 TB of work, and the app says so before it runs.*

It is a data science workspace on your own computer. Think of Linux pipes, but with a UI: small steps that each do one job, and the output of one feeds the next.

- **A grade for every step:** light, medium, heavy or extreme, and how the work grows with the data, such as `O(n²)`.
- **SQL, Python or any other program,** together in one project. SQL can also run in your own ClickHouse or PostgreSQL.
- **Only what changed runs again,** and you can see why.
- **Charts, views and stories** beside the steps, always with the newest result.
- **AI agents with a budget:** an agent works in a copy, may use only as much as you allow, and changes nothing until you say yes.
- **Plain files:** a project is a folder with your code and one `cakrawala.toml`. It works with Git and any editor, and without the app.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/pictures/cafe-dark.png">
  <img src="docs/pictures/cafe-light.png" alt="The café example in the app: sales go through SQL and Python steps to a chart of the cups sold and predicted.">
</picture>

*[examples/cafe](examples/cafe/cakrawala.toml): SQL adds up the days, Python predicts the next week and draws it. The line chart was added on the canvas.*

## Where it stands

**This is an early preview.** The project file and the commands can still change, and the security tests are not finished. Do not run projects from people you do not trust.

| | |
| --- | --- |
| Works today | The engine, the command line, the app, the board in a browser, and agents through MCP |
| Tested on | Linux and Windows. On a Mac, only by automatic tests |
| Comes next | Selecting points on a map of the data, then using several computers |

## How good are the grades?

Each was tested once, on cases and with a target that were fixed before.

| | Result | Target |
| --- | --- | --- |
| Size of the data between SQL steps, right within a factor of 3 | 19 of 20 | 17 |
| Which of two SQL flows takes longer | 93% | 90% |
| How Python code grows, read without starting it | 30 of 47 named | **33, missed** |

For Python it says "not known" rather than guess, and it was never sure and wrong. The first run then replaces the guess with what was measured. All tests and their limits are in [DECISIONS.md](docs/DECISIONS.md).

## Try it

[Install it](docs/INSTALL.md) on Windows, a Mac or Linux. You unpack one folder, and everything is in it. Then begin with a file of yours, or with an example.

### Build it yourself

You need [rustup](https://rustup.rs) and [uv](https://docs.astral.sh/uv/). The first build takes a while, because it compiles everything.

```sh
git clone https://github.com/DhannyoPutta/project-cakra
cd project-cakra
cargo run -p cakrawala -- preflight examples/taxi    # how heavy is it? Runs nothing
cargo run -p cakrawala -- board examples/cafe        # opens a project in your browser
```

With [just](https://just.systems) and the Flutter version that stands in [app/pubspec.yaml](app/pubspec.yaml), `just app examples/cafe` builds the app and opens the same project there.

[How to use it](docs/GUIDE.md) explains everything else.

## How it is built

- **The core is written in Rust.** It reads projects, grades and runs them, and runs SQL with DuckDB.
- **The app is made with Flutter** and uses no other package. It talks to the core through [one documented door](docs/DOOR.md), so anybody can make a different one.
- **AI agents write much of the code.** Dhannyo Putta decides what is built and how it has to work, and every change has to pass the tests.
- **Every choice that is hard to undo is written down** with its reason in [DECISIONS.md](docs/DECISIONS.md), also what failed.

[Plan](docs/PLAN.md) · [Vision](docs/BLUEPRINT.md) · [Contributing](CONTRIBUTING.md)

To work on it, also install [cargo-nextest](https://nexte.st) and [cargo-deny](https://embarkstudios.github.io/cargo-deny/). Then `just setup` turns on the check of commit names, `just doctor` looks for missing tools, and `just check` runs everything that has to pass.

## Licence

[Apache-2.0](LICENSE)
