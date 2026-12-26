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

# Everything that has to pass before a push.
check: lint check-page test
    cargo deny check licenses bans sources

# Build the page of the board again, after a change to its source. Needs Node 24.
page: page-tools
    cd crates/cli/page && npm run --silent build

# Test the page without a browser, and that the built page belongs to its source.
check-page: page-tools
    #!/usr/bin/env bash
    set -euo pipefail
    cd crates/cli/page
    npm run --silent check
    npm run --silent test
    fresh=$(mktemp -d)
    trap 'rm -rf "$fresh"' EXIT
    npx vite build --outDir "$fresh" --emptyOutDir --logLevel error
    if ! diff -rq dist "$fresh"; then
        echo "the built page is older than its source. Run \`just page\` and commit what changes" >&2
        exit 1
    fi

# Test the page with a real mouse and keyboard in Chrome, and in Firefox if FIREFOX names it.
check-browsers: page-tools
    cd crates/cli/page && npm run --silent test:browser

[private]
page-tools:
    #!/usr/bin/env bash
    set -euo pipefail
    cd crates/cli/page
    # Only when the list of packages changed.
    if ! cmp -s package-lock.json node_modules/.installed; then
        npm ci --silent
        cp package-lock.json node_modules/.installed
    fi

# Run all tests on Windows, from WSL. Needs a folder `cakra-win` with Rust in the local app data.
check-windows:
    #!/usr/bin/env bash
    set -euo pipefail
    data=$(cd /mnt/c && powershell.exe -NoProfile -Command '$env:LOCALAPPDATA' | tr -d '\r')
    place=$(wslpath "$data")/cakra-win
    if [ ! -x "$place/cargo/bin/cargo-nextest.exe" ]; then
        echo "there is no Rust with cargo-nextest in $place" >&2
        exit 1
    fi
    # A copy, because Windows is slow with files inside WSL.
    mkdir -p "$place/src"
    rsync -rc --delete --exclude /target --exclude /.git ./ "$place/src/"
    cd "$place/src"
    powershell.exe -NoProfile -Command '
        $place = "$env:LOCALAPPDATA\cakra-win"
        $env:RUSTUP_HOME = "$place\rustup"
        $env:CARGO_HOME = "$place\cargo"
        $env:PATH = "$place\cargo\bin;$env:PATH"
        cargo nextest run --workspace --no-fail-fast
        exit $LASTEXITCODE'

# Start all tests on a Mac of GitHub, for a branch that is there. Free while the repository is public.
check-mac branch="main":
    gh workflow run ci.yml --ref "{{ branch }}"
    @echo "Look at it with: gh run list --workflow ci.yml"

# Compare DuckDB's byte counter with bytes a local server really sent.
smoke-bytes:
    python3 spikes/00-bytes-smoke/run.py
