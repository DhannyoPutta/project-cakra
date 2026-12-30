# bash build.sh WEBVIEW2-KIT PLOTLY.JS : builds on Windows, in a folder of its own.
set -e; S=$(cd "$(dirname "$0")/.." && pwd); W=/mnt/c/Users/Xerostra/AppData/Local/cakra-win/flutter-viewer; mkdir -p $W/app $W/pages
(cd "$S" && PATH=/tmp/s31/flutter/sdk/flutter/bin:$PATH bash prepare.sh "$1")
rsync -r --delete --exclude build --exclude .dart_tool --exclude ephemeral "$S/" $W/app/; node "$S/try/pages.mjs" $W/pages "$2"
cd /mnt/c; powershell.exe -NoProfile -Command "\$w=\"\$env:LOCALAPPDATA\cakra-win\"; \$env:PUB_CACHE=\"\$w\flutter-viewer\pub\"; \$env:FLUTTER_SUPPRESS_ANALYTICS='true'; \$env:DART_SUPPRESS_ANALYTICS='true'; \$env:CI='true'; \$env:PATH=\"\$w\flutter-trial\flutter\bin;\$env:PATH\"; cd \"\$w\flutter-viewer\app\"; flutter build windows --release 2>&1 | Select-Object -Last 25" | tr -d '\r'
