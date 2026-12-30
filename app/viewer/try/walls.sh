# bash walls.sh NAME WALLS [still|scripted|greedy|keys|click|probe|speed] : see walls.mjs. One at a time, because of the ports.
W=/mnt/c/Users/Xerostra/AppData/Local/cakra-win/flutter-viewer; cp "$(dirname "$0")"/*.{mjs,ps1} $W/viewer/try/
cd /mnt/c && set -o pipefail; timeout 300 powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "\$w = \"\$env:LOCALAPPDATA\\cakra-win\\flutter-viewer\"; \$env:NEAR = '${NEAR:-127.0.0.1}'; \$since = Get-Date; node \"\$w\\viewer\\try\\walls.mjs\" \$w '$1' '$2' '${3:-still}'; . \"\$w\\viewer\\try\\look.ps1\"; Judge \$since" | stdbuf -o0 tr -d '\r'
