# bash app.sh build [app|whole] | bash app.sh try [-Kill] : the app of `app.dart` on the Windows side of this computer.
A=$(cd "$(dirname "$0")/../.." && pwd); W=/mnt/c/Users/Xerostra/AppData/Local/cakra-win/flutter-viewer
if [ "$1" = build ]; then
  mkdir -p $W/whole; rsync -r --delete --exclude /build --exclude .dart_tool --exclude ephemeral "$A/" $W/whole/
  cd /mnt/c; powershell.exe -NoProfile -Command "[Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'Idle'; \$w=\"\$env:LOCALAPPDATA\cakra-win\"; \$env:PUB_CACHE=\"\$w\flutter-viewer\pub\"; \$env:FLUTTER_SUPPRESS_ANALYTICS='true'; \$env:DART_SUPPRESS_ANALYTICS='true'; \$env:CI='true'; \$env:PATH=\"\$w\flutter-trial\flutter\bin;\$env:PATH\"; cd \"\$w\flutter-viewer\whole\"; flutter build windows --release -t viewer/try/${2:-app}.dart 2>&1 | Select-Object -Last 25" | tr -d '\r' | cut -c1-240
else
  cp "$A"/viewer/try/*.{ps1,mjs} $W/viewer/try/ 2>/dev/null; cd /mnt/c; timeout 100 powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "& \"\$env:LOCALAPPDATA\\cakra-win\\flutter-viewer\\viewer\\try\\window.ps1\" $2" | tr -d '\r'
fi
