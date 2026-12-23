# List the available tasks.
default:
    @just --list

# Turn on the commit name check. Run once per clone.
setup:
    git config core.hooksPath .githooks

# Check that the tools Cakrawala needs are installed.
doctor:
    cargo run -q -p cakrawala -- doctor

fmt:
    cargo fmt --all

lint:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings

test:
    cargo nextest run --workspace

# Everything CI runs, except the other operating systems.
check: lint test
    cargo deny check licenses bans sources

# Compare DuckDB's byte counter with bytes a local server really sent.
smoke-bytes:
    python3 spikes/00-bytes-smoke/run.py
