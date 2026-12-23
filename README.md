# Cakrawala

**Know before you run.** A local-first data science workspace that shows how heavy your work is, and which parts make it heavy, before anything runs.

Early work. Today it can read a project and check it for mistakes. It cannot run one yet.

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
cargo run -p cakrawala -- check examples/taxi
```

Start the program with `just` or `cargo run`. A development binary does not find DuckDB when run directly.
