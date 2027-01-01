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

# Make the download for the Mac on a Mac of GitHub, from a branch that is there, and try it there.
download-mac branch="main":
    gh workflow run ci.yml --ref "{{ branch }}" --field what=download
    @echo "Look at it with: gh run list --workflow ci.yml"

# Build the app and start it, with the core of this folder: `just app examples/cafe`.
[positional-arguments]
app *folder: app-build
    #!/usr/bin/env bash
    set -euo pipefail
    place="$PWD/app/build/linux/x64/release/bundle"
    if [ "$(uname)" = Darwin ]; then place="$PWD/app/build/macos/Build/Products/Release/cakrawala-app.app/Contents/MacOS"; fi
    cd "{{ invocation_directory() }}"
    exec "$place/cakrawala-app" "$@"

# Look for mistakes in the app, test it, and check the licence of everything in it.
app-check: app-tools
    #!/usr/bin/env bash
    set -euo pipefail
    cd app
    flutter pub get --enforce-lockfile > /dev/null
    dart analyze --fatal-infos lib test tool
    dart run tool/licences.dart
    flutter test --no-pub

# The finished folder: the app, and next to it the core and its DuckDB.
[private]
app-build: app-tools
    #!/usr/bin/env bash
    set -euo pipefail
    case "$(uname)" in
        Darwin) system=macos place=app/build/macos/Build/Products/Release/cakrawala-app.app/Contents/MacOS library=libduckdb.dylib here=@loader_path ;;
        *) system=linux place=app/build/linux/x64/release/bundle library=libduckdb.so here='$ORIGIN' ;;
    esac
    # Only here, the core also looks next to itself for DuckDB.
    said=$(cargo rustc -p cakrawala --bin cakrawala --message-format json-render-diagnostics -- -C link-arg=-Wl,-rpath,"$here")
    core=$(sed -n 's/.*"executable":"\([^"]*\)".*/\1/p' <<< "$said" | tail -1)
    duckdb=$(sed -n 's/.*"build-script-executed".*#libduckdb-sys@.*"out_dir":"\([^"]*\)".*/\1/p' <<< "$said" | tail -1)
    (cd app && flutter pub get --enforce-lockfile > /dev/null && flutter build $system --release --no-pub)
    cp "$core" "$duckdb/$library" "$place/"
    if [ "$system" = macos ]; then codesign --force --deep --sign - "${place%/Contents/MacOS}"; fi
    echo "the finished app is in $place"

# The same Flutter for everybody. The version is in app/pubspec.yaml and nowhere else.
[private]
app-tools:
    #!/usr/bin/env bash
    set -euo pipefail
    wanted=$(sed -n 's/^  flutter: \([0-9.]*\)$/\1/p' app/pubspec.yaml)
    place=$(dirname "$(readlink -f "$(command -v flutter || echo /none/flutter)")")
    # It is read and not asked, because in WSL it can be the one of Windows, which would change its own files.
    found=$(sed -n 's/.*"frameworkVersion": "\([^"]*\)".*/\1/p' "$place/cache/flutter.version.json" 2>/dev/null || true)
    if [ "$found" != "$wanted" ] || [[ "$place" == /mnt/* ]]; then
        echo "the app needs Flutter $wanted for this system, and in PATH there is ${found:-none}${found:+ in $place}" >&2
        exit 1
    fi

# Build the app on Windows, from WSL. Needs Rust as `check-windows` does, and Flutter in `cakra-win\flutter-app\flutter`.
app-windows core="quick":
    #!/usr/bin/env bash
    set -euo pipefail
    data=$(cd /mnt/c && powershell.exe -NoProfile -Command '$env:LOCALAPPDATA' | tr -d '\r')
    place=$(wslpath "$data")/cakra-win/flutter-app
    wanted=$(sed -n 's/^  flutter: \([0-9.]*\)$/\1/p' app/pubspec.yaml)
    found=$(sed -n 's/.*"frameworkVersion": "\([^"]*\)".*/\1/p' "$place/flutter/bin/cache/flutter.version.json" 2>/dev/null || true)
    if [ "$found" != "$wanted" ]; then
        echo "the app needs Flutter $wanted in $place/flutter, and there is ${found:-none}" >&2
        exit 1
    fi
    # A copy, because Windows is slow with files inside WSL.
    mkdir -p "$place/src"
    rsync -rc --delete --exclude /target --exclude /.git --exclude /spikes --exclude node_modules \
        --exclude /app/build --exclude .dart_tool --exclude ephemeral --exclude 'generated_plugin*' ./ "$place/src/"
    cd "$place/src"
    export CORE="{{ core }}" WSLENV="${WSLENV:+$WSLENV:}CORE"
    # These few are compiled each time. The tools of Windows overlook a changed header when it lies in this folder.
    rm -rf app/build/windows/x64/runner/cakrawala-app.dir app/build/windows/x64/viewer/viewer.dir
    # Whatever lies there would come along, also what an older build left.
    finished=app/build/windows/x64/runner/Release
    rm -rf "$finished"
    powershell.exe -NoProfile -Command '
        # Everything that it starts gets this too, so that the computer stays usable.
        [Diagnostics.Process]::GetCurrentProcess().PriorityClass = "BelowNormal"
        $place = "$env:LOCALAPPDATA\cakra-win"
        $env:RUSTUP_HOME = "$place\rustup"
        $env:CARGO_HOME = "$place\cargo"
        $env:PUB_CACHE = "$place\flutter-app\pub"
        $env:PATH = "$place\cargo\bin;$place\flutter-app\flutter\bin;$env:PATH"
        if ($env:CORE -eq "whole") {
            # DuckDB and the library of the compiler are in it, so it needs nothing else.
            $env:RUSTFLAGS = "-C target-feature=+crt-static"
            cargo build --locked --release -p cakrawala --features bundled --target-dir target\whole
        } else {
            cargo build -p cakrawala --bin cakrawala
        }
        if ($LASTEXITCODE) { exit $LASTEXITCODE }
        cd app
        flutter pub get --enforce-lockfile | Out-Null
        if ($LASTEXITCODE) { exit $LASTEXITCODE }
        flutter build windows --release --no-pub
        exit $LASTEXITCODE'
    if [ "{{ core }}" = whole ]; then
        cp target/whole/release/cakrawala.exe "$finished/"
    else
        duckdb=$(find target/debug/build -name duckdb.dll -printf '%T@ %p\n' | sort -n | tail -1 | cut -d' ' -f2-)
        cp target/debug/cakrawala.exe "$duckdb" "$finished/"
    fi
    echo "the finished app is in $data\\cakra-win\\flutter-app\\src\\app\\build\\windows\\x64\\runner\\Release"

# Python steps need `uv`, so a download has it. Exactly this one, because all tests ran with it.
uv := "0.13.4"
uv_sums := """
2b428396f12572d4429cf210ca234dd599a33b3af0958a4d5ed569d63e3f344f  uv-x86_64-unknown-linux-gnu.tar.gz
ccec7508a07d9933d7cb1261880633efcf1f30d6e6eddab21823f1dae6f23225  uv-x86_64-pc-windows-msvc.zip
e0b1d4743ce64c55d9f0f4a444afa6b81125680070ee04e853fcd0f6c1ebf8f1  uv-aarch64-apple-darwin.tar.gz
e1d874361b540ca2f1bc625d2a97b05bd38270437c935b1d6f01dff99c728b74  source.tar.gz
"""

# Puts `uv` for a system, and its source, which says all its licences, into `FOLDER/uv`.
[private]
with-uv file folder:
    #!/usr/bin/env bash
    set -euo pipefail
    mkdir -p "{{ folder }}/uv"
    cd "{{ folder }}/uv"
    for one in "uv-{{ file }}" source.tar.gz; do
        grep "  $one\$" > "$one.sum" <<< '{{ uv_sums }}'
        shasum -a 256 --check --status "$one.sum" 2> /dev/null || curl -fsSL -o "$one" "https://github.com/astral-sh/uv/releases/download/{{ uv }}/$one"
        shasum -a 256 --check --status "$one.sum"
    done
    rm -rf source
    mkdir source
    tar -xzf source.tar.gz -C source --strip-components 1
    # It names another Rust, which is not needed to read what is in it.
    rm -f source/rust-toolchain.toml
    case "{{ file }}" in
        *.zip) python3 -m zipfile -e "uv-{{ file }}" . ;;
        *) tar -xzf "uv-{{ file }}" --strip-components 1 ;;
    esac

# The download for Linux, in `target/release-linux`. Needs Docker. The first time takes a while, because it compiles DuckDB.
release-linux: app-tools
    #!/usr/bin/env bash
    set -euo pipefail
    version=$(just version)
    rust=$(rustc --print sysroot)
    flutter=$(dirname "$(dirname "$(readlink -f "$(command -v flutter)")")")
    packages=${PUB_CACHE:-$HOME/.pub-cache}
    finished="$PWD/target/release-linux"
    cargo="$finished/home/.cargo"
    mkdir -p "$finished/build" "$cargo/registry"
    cargo fetch --locked
    (cd app && flutter pub get --enforce-lockfile > /dev/null)
    docker build --quiet --tag cakrawala-release app/linux/release > /dev/null
    # Only these folders, and as the same user, so that nothing belongs to root afterwards.
    inside() {
        docker run --rm --init --user "$(id -u):$(id -g)" --cpus "${CPUS:-$(nproc)}" \
            --env HOME="$finished/home" --env CARGO_HOME="$cargo" --env PUB_CACHE="$packages" \
            --env CARGO_TARGET_DIR="$finished/build" --env FLUTTER_SUPPRESS_ANALYTICS=true --env DART_SUPPRESS_ANALYTICS=true \
            --env PATH="$rust/bin:$flutter/bin:/usr/bin:/bin" \
            --volume "$PWD:$PWD" --volume "$rust:$rust:ro" --volume "$flutter:$flutter" --volume "$packages:$packages" \
            --volume "${CARGO_HOME:-$HOME/.cargo}/registry:$cargo/registry" \
            --workdir "$PWD/${at:-}" cakrawala-release "$@"
    }
    inside cargo build --offline --locked --release -p cakrawala --features bundled
    at=app inside flutter build linux --release --no-pub
    name="cakrawala-$version-linux-x64"
    rm -rf "${finished:?}/$name"
    cp -R app/build/linux/x64/release/bundle "$finished/$name"
    rm -f "$finished/$name/libduckdb.so"
    cp "$finished/build/release/cakrawala" LICENSE NOTICE "$finished/$name/"
    strip "$finished/$name/cakrawala"
    just with-uv x86_64-unknown-linux-gnu.tar.gz "$finished"
    cp "$finished/uv/uv" "$finished/$name/"
    python3 licences/collect.py "$finished/$name/LICENCES.txt" "$finished/uv/source"
    tar -C "$finished" --owner 0 --group 0 --sort name -czf "$finished/$name.tar.gz" "$name"
    (cd "$finished" && shasum -a 256 "$name.tar.gz" | tee "$name.tar.gz.sha256")

# The download for Windows, in `target/release-windows`. Needs the same as `app-windows`.
release-windows: version (app-windows "whole")
    #!/usr/bin/env bash
    set -euo pipefail
    data=$(cd /mnt/c && powershell.exe -NoProfile -Command '$env:LOCALAPPDATA' | tr -d '\r')
    finished="$PWD/target/release-windows"
    name="cakrawala-$(just version)-windows-x64"
    rm -rf "${finished:?}/$name" "$finished/$name.zip"
    mkdir -p "$finished"
    cp -R "$(wslpath "$data")/cakra-win/flutter-app/src/app/build/windows/x64/runner/Release" "$finished/$name"
    just with-uv x86_64-pc-windows-msvc.zip "$finished"
    cp "$finished/uv/uv.exe" LICENSE NOTICE "$finished/$name/"
    python3 licences/collect.py "$finished/$name/LICENCES.txt" "$finished/uv/source"
    cd "$finished"
    python3 -m zipfile -c "$name.zip" "$name"
    shasum -a 256 "$name.zip" | tee "$name.zip.sha256"

# The download for a Mac with an Apple processor, in `target/release-mac`. Only on a Mac.
release-mac: app-tools
    #!/usr/bin/env bash
    set -euo pipefail
    finished="$PWD/target/release-mac"
    name="cakrawala-$(just version)-mac-arm64"
    # The same oldest system as the app.
    export MACOSX_DEPLOYMENT_TARGET=12.0
    cargo build --locked --release -p cakrawala --features bundled --target-dir "$finished/build"
    (cd app && flutter pub get --enforce-lockfile > /dev/null && flutter build macos --release --no-pub)
    just with-uv aarch64-apple-darwin.tar.gz "$finished"
    app="$finished/$name/Cakrawala.app"
    rm -rf "${finished:?}/$name" "$finished/$name.zip"
    mkdir -p "$finished/$name"
    cp -R app/build/macos/Build/Products/Release/cakrawala-app.app "$app"
    rm -f "$app/Contents/MacOS/libduckdb.dylib"
    cp "$finished/build/release/cakrawala" "$finished/uv/uv" "$app/Contents/MacOS/"
    strip -x "$app/Contents/MacOS/cakrawala"
    # Next to a program, a Mac wants only programs.
    python3 licences/collect.py "$app/Contents/Resources/LICENCES.txt" "$finished/uv/source"
    cp LICENSE NOTICE "$app/Contents/Resources/"
    # Each program inside first. It names nobody, and without it nothing would start.
    for one in uv cakrawala; do codesign --force --sign - "$app/Contents/MacOS/$one"; done
    codesign --force --sign - "$app"
    codesign --verify --deep --strict "$app"
    ditto -c -k --keepParent "$app" "$finished/$name.zip"
    cd "$finished"
    shasum -a 256 "$name.zip" | tee "$name.zip.sha256"

# The version of a download. The core and the app have to have the same.
[private]
version:
    #!/usr/bin/env bash
    set -euo pipefail
    version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
    shown=$(sed -n 's/^version: //p' app/pubspec.yaml)
    if [ "$version" != "$shown" ]; then echo "the core is $version and the app is $shown" >&2; exit 1; fi
    echo "$version"

# Compare DuckDB's byte counter with bytes a local server really sent.
smoke-bytes:
    python3 spikes/00-bytes-smoke/run.py
