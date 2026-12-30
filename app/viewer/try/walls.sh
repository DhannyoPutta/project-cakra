# bash walls.sh NAME WALLS [still|scripted|greedy|keys|click|probe|speed] : see walls.mjs. One at a time, because of the ports.
W=/mnt/c/Users/Xerostra/AppData/Local/cakra-win/flutter-viewer; cp "$(dirname "$0")"/*.mjs $W/viewer/try/
cd /mnt/c && timeout 300 powershell.exe -NoProfile -Command "\$w = \"\$env:LOCALAPPDATA\\cakra-win\\flutter-viewer\"; \$env:NEAR = '${NEAR:-127.0.0.1}'; node \"\$w\\viewer\\try\\walls.mjs\" \$w '$1' '$2' '${3:-still}'" | stdbuf -o0 tr -d '\r'
