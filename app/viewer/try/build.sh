# bash build.sh : builds the viewer on the Windows side of this computer, in a folder of its own.
set -e
S=$(cd "$(dirname "$0")/.." && pwd); W=/mnt/c/Users/Xerostra/AppData/Local/cakra-win/flutter-viewer; mkdir -p $W/viewer
rsync -r --delete "$S/" $W/viewer/
cd /mnt/c; powershell.exe -NoProfile -Command "[Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'Idle'; cd \"\$env:LOCALAPPDATA\\cakra-win\\flutter-viewer\"; \$c = Get-ChildItem 'C:\\Program Files\\Microsoft Visual Studio','C:\\Program Files (x86)\\Microsoft Visual Studio' -Recurse -Filter cmake.exe -ErrorAction SilentlyContinue | Select-Object -First 1; & \$c.FullName -S viewer -B viewer-build -DVIEWER_TRY=ON | Select-Object -Last 3; & \$c.FullName --build viewer-build --config Release 2>&1 | Select-String 'error|warning|\\.exe'" | tr -d '\r' | cut -c1-240 | sed 's#C:.Users.*flutter-viewer.##' | head -40
