#!/bin/sh
# Records the catalog preview, asciiverse/curlicue.cast: 100x30,
# `curlicue --demo --seed 7` (six computer players, power-ups on) for
# about 44 s, then a key back to the title, which draws its spiral, and q.
# Runs asciinema in a detached tmux pane, so nothing from this terminal
# gets in; a throwaway HOME and state folder keep the log out of the way.
#
#   cargo build --release && asciiverse/record-preview.sh
set -eu
cd "$(dirname "$0")/.."
out=asciiverse/curlicue.cast
tmp=$(mktemp -d)
trap 'tmux -L curlicue-rec kill-server 2>/dev/null || true; rm -rf "$tmp"' EXIT
rm -f "$out"
tmux -L curlicue-rec new-session -d -s rec -x 100 -y 30 \
  "env -i PATH=$PWD/target/release:/usr/bin:/bin:/snap/bin HOME=$tmp XDG_STATE_HOME=$tmp/state USER=player LOGNAME=player \
     TERM=xterm-256color COLORTERM=truecolor LANG=C.UTF-8 \
   asciinema rec --window-size 100x30 --idle-time-limit 2 \
     --capture-env TERM,COLORTERM,LANG --title 'Curlicue' \
     --command 'curlicue --demo --seed 7 --mute' $PWD/$out"
sleep 44
tmux -L curlicue-rec send-keys -t rec x
sleep 4
tmux -L curlicue-rec send-keys -t rec q
sleep 2
ls -la "$out"
