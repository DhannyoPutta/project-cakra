# bash guard.sh COMMAND... : runs a test on the Windows side only while nobody plays, and stops it as soon as somebody
# does, or an error window comes up. If BUSY names a file, that file also means no. BESIDE=Astro lets a program with that
# name stay, if its owner said so. Ends with 9 if it did not start or was stopped.
H=$(cd "$(dirname "$0")" && pwd); W=/mnt/c/Users/Xerostra/AppData/Local/cakra-win/flutter-viewer; mkdir -p $W/viewer/try; cp "$H/quiet.ps1" $W/viewer/try/
ask() { (cd /mnt/c && powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "& \"\$env:LOCALAPPDATA\\cakra-win\\flutter-viewer\\viewer\\try\\quiet.ps1\" $1 ${BESIDE:+-Beside $BESIDE}" < /dev/null | tr -d '\r'); }
busy() { [ -n "$BUSY" ] && [ -e "$BUSY" ]; }
if busy; then echo "NOT STARTED: $BUSY"; exit 9; fi
S=$(ask); [ "$S" = quiet ] || { echo "NOT STARTED: ${S:-nobody could say whether a game runs}"; exit 9; }
T=$(mktemp); touch $W/watching; trap 'rm -f $W/watching $T' EXIT
ask "-Until \"\$env:LOCALAPPDATA\\cakra-win\\flutter-viewer\\watching\"" > $T & Q=$!
setsid "$@" & P=$!
while kill -0 $P 2>/dev/null; do
  sleep 1
  # Also if the one that watches is gone, because then nobody would notice.
  if [ -s $T ] || busy || ! kill -0 $Q 2>/dev/null; then echo "STOPPED: $(cat $T) $(busy && echo "$BUSY")"; kill -- -$P 2>/dev/null; bash "$H/tidy.sh"; exit 9; fi
done
wait $P
