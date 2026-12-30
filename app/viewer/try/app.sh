# bash app.sh build [app|whole] | bash app.sh try [-Kill] | bash app.sh copy FOLDER | bash app.sh page [-Hand] [-One] : the app of `app.dart` on the Windows side of this computer.
# `copy FOLDER` takes a copy of a finished app, because other people build into their own. `page` tries the page of the project
# `paged` in the real app: the one of `whole.dart` (-Hand, first), or that copy.
A=$(cd "$(dirname "$0")/../.." && pwd); W=/mnt/c/Users/Xerostra/AppData/Local/cakra-win/flutter-viewer
if [ "$1" = build ]; then
  mkdir -p $W/whole; rsync -r --delete --exclude /build --exclude .dart_tool --exclude ephemeral "$A/" $W/whole/
  cd /mnt/c; powershell.exe -NoProfile -Command "[Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'Idle'; \$w=\"\$env:LOCALAPPDATA\cakra-win\"; \$env:PUB_CACHE=\"\$w\flutter-viewer\pub\"; \$env:FLUTTER_SUPPRESS_ANALYTICS='true'; \$env:DART_SUPPRESS_ANALYTICS='true'; \$env:CI='true'; \$env:PATH=\"\$w\flutter-trial\flutter\bin;\$env:PATH\"; cd \"\$w\flutter-viewer\whole\"; flutter build windows --release -t viewer/try/${2:-app}.dart 2>&1 | Select-Object -Last 25" | tr -d '\r' | cut -c1-240
elif [ "$1" = copy ]; then
  mkdir -p $W/real; rsync -r --delete "$2/" $W/real/; ls -la --time-style=long-iso $W/real/*.exe; sha256sum $W/real/data/app.so | cut -c1-16
elif [ "$1" = page ]; then
  cp "$A"/viewer/try/*.ps1 $W/viewer/try/; F=real; [ "$2" = -Hand ] && F='whole\build\windows\x64\runner\Release'
  cd /mnt/c; set -o pipefail; timeout 170 powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "\$h=\"\$env:LOCALAPPDATA\\cakra-win\\flutter-viewer\"; \$env:CAKRAWALA=\"\$h\\real\\cakrawala.exe\"; & \"\$h\\viewer\\try\\whole.ps1\" \"\$h\\$F\" \"\$h\\paged\" $2 $3" < /dev/null | tr -d '\r'
else
  cp "$A"/viewer/try/*.{ps1,mjs} $W/viewer/try/ 2>/dev/null; cd /mnt/c; timeout 100 powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "& \"\$env:LOCALAPPDATA\\cakra-win\\flutter-viewer\\viewer\\try\\window.ps1\" $2" | tr -d '\r'
fi
