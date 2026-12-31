#!/usr/bin/env bash
# Types into each place of the app, faster than it can work, and compares what arrives. On Linux only, where
# Flutter does not wait with a key until the letters before it are there (`linux/runner/order.cc`). Needs
# Xvfb, openbox and xdotool, and shows nothing on the real screen.
#
#   flutter build linux --release -t tool/typed/main.dart && tool/typed/run.sh
set -uo pipefail
app=${APP:-$(cd "$(dirname "$0")/../.." && pwd)/build/linux/x64/release/bundle/cakrawala-app}
here=$(mktemp -d) rounds=${ROUNDS:-8} wrong=0
export DISPLAY=:${SCREEN:-83} SAID=$here/said LC_ALL=C.UTF-8 XDG_DATA_HOME=$here
unset WAYLAND_DISPLAY
Xvfb "$DISPLAY" -screen 0 1600x1000x24 -noreset > /dev/null 2>&1 & screen=$!
for _ in $(seq 100); do setxkbmap -layout us -variant intl 2> /dev/null && break; sleep 0.1; done
openbox > /dev/null 2>&1 & desk=$!
trap 'kill $desk $screen 2> /dev/null; rm -r "$here"' EXIT
sleep 0.5

# All that should have arrived, as Dart writes it. The terminal gives it piece by piece, and the
# others the whole text so far.
wanted() {
  local place=$1 round=$2 so_far=''
  for _ in $(seq "$rounds"); do
    case $place in
      terminal) printf %s "$round" ;;
      field | name) so_far+=$round; printf '"%s"\n' "$so_far" ;;
      *) so_far+=$round; printf '"%s"\n' "$so_far"; so_far+='\n' ;;
    esac
  done
}

# The place, the keys of one round, and what each round should give.
try() {
  [[ "$1 $2" == *"${ONLY:-}"* ]] || return 0
  local place=$1 keys=$2 round=$3 all='' got want
  want=$(wanted "$place" "$round")
  : > "$SAID"
  PLACE=$place SLOW=$slow "$app" > /dev/null 2>&1 & local program=$!
  for _ in $(seq 100); do xdotool search --onlyvisible --name Cakrawala > /dev/null 2>&1 && break; sleep 0.1; done
  sleep 1.5
  for _ in $(seq "$rounds"); do all+=" $keys"; done
  # shellcheck disable=SC2086
  xdotool key --delay "$pause" $all
  # All of it is there soon, or never.
  for _ in $(seq 80); do
    if [ "$place" = terminal ]; then got=$(tr -d '"\n' < "$SAID"); else got=$(cat "$SAID"); fi
    [ ${#got} -ge ${#want} ] && break
    sleep 0.2
  done
  kill $program; wait $program 2> /dev/null
  if [ "$got" = "$want" ]; then
    echo "right  $place, $pause ms a key, $slow ms of work: $keys"
  else
    echo "WRONG  $place, $pause ms a key, $slow ms of work: $keys"
    head -c 260 <<< "$got" | cat -v; echo
    wrong=1
  fi
}

# What it says by itself, after these keys. The desktop makes a close of alt+F4.
say() {
  [[ "$1 $2" == *"${ONLY:-}"* ]] || return 0
  local place=$1 keys=$2 want=$3 got=''
  : > "$SAID"
  PLACE=$place SLOW=$slow "$app" > /dev/null 2>&1 & local program=$!
  for _ in $(seq 100); do xdotool search --onlyvisible --name Cakrawala > /dev/null 2>&1 && break; sleep 0.1; done
  sleep 1.5
  # shellcheck disable=SC2086
  [ -z "$keys" ] || xdotool key --delay "$pause" $keys
  for _ in $(seq 120); do got=$(cat "$SAID"); [ -n "$got" ] && break; sleep 0.2; done
  kill $program 2> /dev/null; wait $program 2> /dev/null
  if [ "$got" = "\"$want\"" ]; then
    echo "right  $place, $pause ms a key, $slow ms of work: $keys"
  else
    echo "WRONG  $place, $pause ms a key, $slow ms of work: $keys"$'\n'"$got"
    wrong=1
  fi
}

# 48 is the key right of the semicolon. By its name, xdotool would put it on another key for a moment.
for speed in ${SPEEDS:-12,0 60,0 12,30 60,100}; do
  read -r pause slow <<< "${speed/,/ }"
  try terminal 'a b c BackSpace d Return' $'abc\x7fd\\r'
  try terminal 'w Tab x Left y ctrl+c' 'w\tx\u001b[Dy\u0003'
  try terminal 'a 48 e Return' 'aé\r'
  try field 'a b c BackSpace d Return' 'abd'
  try field 'a c Left b 48 e End Return' 'abéc'
  try name 'A shift+b space C 1 Return' 'ab_c1'
  try code 'a b c BackSpace d ctrl+s Return' 'abd'
  try code 'a c Left b 48 e ctrl+s End Return' 'abéc'
  try story 'a b c BackSpace d ctrl+s Return' 'abd'
  try story 'a c Left b 48 e ctrl+s End Return' 'abéc'
  try story 'a b End c ctrl+s Return' 'abc'
  say closing 'a b c d e f g h i j k l alt+F4' 'abcdefghijkl'
done
# A close waits for the letters, and not for ever.
say silent 'a alt+F4' 'a'
say started '' ''
IBUS_ENABLE_SYNC_MODE=0 say started '' 'IBUS_ENABLE_SYNC_MODE=0'
exit $wrong
