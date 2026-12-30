# bash run.sh NAME WALLS "PAGES" [MORE SWITCHES] : see run.ps1
cd /mnt/c && timeout 70 powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "& \"\$env:LOCALAPPDATA\\cakra-win\\flutter-viewer\\app\\try\\run.ps1\" '$1' '$2' '$3' '$4'" | tr -d '\r'
