#!/bin/bash
# usage: drive.sh out_prefix  -- runs the standalone with the test tone and drives it with drive.py
. "${GM_WORK:-$HOME/gm-work}/sysroot/env.sh"
# Display :99 belongs to the Alfred remote desktop (systemd units). Use a private number.
[ -e /tmp/.X11-unix/X97 ] && { echo "display :97 already in use, aborting"; exit 1; }
OUT=${1:-${GM_WORK:-$HOME/gm-work}/drv}
Xvfb :97 -screen 0 1280x720x24 +extension GLX +render -noreset >/dev/null 2>&1 &
XPID=$!
sleep 1.5
export DISPLAY=:97 LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe
GRASS_TEST_TONE=1 "${GM_REPO:-$HOME/grass-master}/target/release/grass-master-standalone" --backend dummy \
  > "${GM_WORK:-$HOME/gm-work}/standalone.log" 2>&1 &
PID=$!
sleep 7
python3 "${GM_WORK:-$HOME/gm-work}/drive.py" "$OUT"
echo "app alive: $(kill -0 $PID 2>/dev/null && echo yes || echo no)"
kill $PID 2>/dev/null
sleep 0.5
kill $XPID 2>/dev/null
wait 2>/dev/null
