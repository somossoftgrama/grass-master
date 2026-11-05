#!/bin/bash
# usage: shot.sh out.png wait_seconds [VAR=value ...]
# Runs the Grass Master standalone in a private virtual X display and captures one frame.
# Kills only the exact PIDs it started (never pkill -f: it would match its own shell).
. "${GM_WORK:-$HOME/gm-work}/sysroot/env.sh"
# Display :99 belongs to the Alfred remote desktop (systemd units). Use a private number.
[ -e /tmp/.X11-unix/X97 ] && { echo "display :97 already in use, aborting"; exit 1; }
OUT=${1:-${GM_WORK:-$HOME/gm-work}/shot.png}
WAIT=${2:-6}
shift 2
Xvfb :97 -screen 0 1280x720x24 +extension GLX +render -noreset >/dev/null 2>&1 &
XPID=$!
sleep 1.5
export DISPLAY=:97 LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe
env "$@" "${GM_REPO:-$HOME/grass-master}/target/release/grass-master-standalone" --backend dummy \
  > "${GM_WORK:-$HOME/gm-work}/standalone.log" 2>&1 &
PID=$!
sleep "$WAIT"
ffmpeg -loglevel error -y -f x11grab -draw_mouse 0 -video_size 1280x720 -i :97 -frames:v 1 "$OUT"
echo "app alive: $(kill -0 $PID 2>/dev/null && echo yes || echo no)"
kill $PID 2>/dev/null
sleep 0.5
kill $XPID 2>/dev/null
wait 2>/dev/null
tail -5 "${GM_WORK:-$HOME/gm-work}/standalone.log"
