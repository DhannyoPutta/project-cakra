#!/usr/bin/env bash
# bash app/tool/speed/windows.sh [ROUNDS] : builds the speed test on Windows, from WSL, and runs it where nobody sees it.
# Nothing else should be busy then, and no game open. It needs Flutter as `just app-windows` does, and changes nothing of that app.
set -euo pipefail
app=$(cd "$(dirname "$0")/../.." && pwd)
rounds=${1:-3}
[[ $rounds =~ ^[1-9]$ ]] || { echo "how many rounds, from 1 to 9" >&2; exit 1; }
data=$(cd /mnt/c && powershell.exe -NoProfile -Command '$env:LOCALAPPDATA' | tr -d '\r')
windows=$(wslpath "$data")/cakra-win
wanted=$(sed -n 's/^  flutter: \([0-9.]*\)$/\1/p' "$app/pubspec.yaml")
found=$(sed -n 's/.*"frameworkVersion": "\([^"]*\)".*/\1/p' "$windows/flutter-app/flutter/bin/cache/flutter.version.json" 2>/dev/null || true)
if [ "$found" != "$wanted" ]; then
    echo "it needs Flutter $wanted in $windows/flutter-app/flutter, and there is ${found:-none}" >&2
    exit 1
fi

# A copy with a build of its own, so that the finished app stays as it is.
place=$windows/flutter-speed
mkdir -p "$place/app" "$place/out"
rsync -rc --delete --exclude /build --exclude .dart_tool --exclude ephemeral --exclude 'generated_plugin*' "$app/" "$place/app/"
cp "$app/test/cafe.json" "$place/out/"
rm -f "$place/out/speed.json" "$place/out/speed.part"
cd "$place"
# These few are compiled each time, as in `just app-windows`: the tools of Windows overlook a changed header here.
rm -rf app/build/windows/x64/runner/cakrawala-app.dir app/build/windows/x64/viewer/viewer.dir
powershell.exe -NoProfile -Command '
    [Diagnostics.Process]::GetCurrentProcess().PriorityClass = "BelowNormal"
    $place = "$env:LOCALAPPDATA\cakra-win"
    $env:PUB_CACHE = "$place\flutter-app\pub"
    $env:PATH = "$place\flutter-app\flutter\bin;$env:PATH"
    $env:FLUTTER_SUPPRESS_ANALYTICS = "true"
    $env:DART_SUPPRESS_ANALYTICS = "true"
    cd "$place\flutter-speed\app"
    flutter pub get --enforce-lockfile | Out-Null
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    flutter build windows --release --no-pub -t tool/speed/main.dart
    exit $LASTEXITCODE'

# With the priority of any other program. It ends by itself, also if something hangs.
echo "it runs now, for about $rounds minutes"
powershell.exe -NoProfile -Command '
    $place = "$env:LOCALAPPDATA\cakra-win\flutter-speed"
    $env:APP_AWAY = "1"
    $words = "`"$place\out`" '"$rounds"'"
    $app = Start-Process -FilePath "$place\app\build\windows\x64\runner\Release\cakrawala-app.exe" -ArgumentList $words -PassThru
    if (-not $app.WaitForExit(60000 * ('"$rounds"' + 3))) { $app.Kill() }'
if [ ! -f "$place/out/speed.json" ]; then
    echo "it ended without a result" >&2
    exit 1
fi
python3 -I "$app/tool/speed/say.py" "$place/out/speed.json"
echo "all of it is in $place/out/speed.json"
