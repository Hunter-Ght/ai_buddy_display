#!/usr/bin/env bash
# Measures the speaker app on a connected LX04 (adb): CPU share, frame times and memory.
#
#   scripts/lx04_perf.sh idle  [seconds]        # nobody touches the screen
#   scripts/lx04_perf.sh taps  [seconds]        # scripted taps on the focus card every ~1.2 s
#   scripts/lx04_perf.sh swipe [seconds]        # page swipes back and forth
#
# The screen is 800×480, the same as the pages' design space, so tap coordinates below are
# page coordinates. Output is one block of numbers; compare runs before and after a change.
set -euo pipefail
export PATH="$PATH:${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}/platform-tools"
PKG=com.lx04.aicompanion
MODE="${1:-idle}"
SECS="${2:-20}"

pid="$(adb shell pidof "$PKG" | tr -d '\r')"
[[ -n "$pid" ]] || { echo "app not running" >&2; exit 1; }

ticks() { adb shell cat "/proc/$pid/stat" | tr -d '\r' | awk '{print $14 + $15}'; }

adb shell dumpsys gfxinfo "$PKG" reset >/dev/null
t0="$(ticks)"
s0="$(python3 -c 'import time;print(time.time())')"

case "$MODE" in
idle)
    sleep "$SECS"
    ;;
taps)
    # Default: the buddy only (taps that nothing handles open the control dock, whose buttons
    # include "返回小爱"). TAPS="x y;x y;..." overrides, e.g. rings and side rows once they
    # handle taps.
    IFS=';' read -r -a pts <<< "${TAPS:-380 230;400 200;360 260}"
    end=$(( $(date +%s) + SECS ))
    i=0
    while (( $(date +%s) < end )); do
        adb shell input tap ${pts[$((i % ${#pts[@]}))]}
        i=$((i + 1))
        sleep 1.2
    done
    ;;
swipe)
    end=$(( $(date +%s) + SECS ))
    while (( $(date +%s) < end )); do
        adb shell input swipe 650 240 150 240 180
        sleep 1.5
        adb shell input swipe 150 240 650 240 180
        sleep 1.5
    done
    ;;
*)
    echo "mode: idle | taps | swipe" >&2
    exit 2
    ;;
esac

t1="$(ticks)"
s1="$(python3 -c 'import time;print(time.time())')"
gfx="$(adb shell dumpsys gfxinfo "$PKG" | tr -d '\r')"
pss="$(adb shell dumpsys meminfo "$PKG" | tr -d '\r' | awk '/TOTAL/ {print $2; exit}')"

python3 - "$t0" "$t1" "$s0" "$s1" "$pss" "$MODE" "$gfx" <<'PY'
import re, sys
t0, t1, s0, s1, pss, mode, gfx = sys.argv[1:8]
wall = float(s1) - float(s0)
cpu = (int(t1) - int(t0)) / 100.0 / wall * 100.0  # one core = 100 %


def g(label):
    m = re.search(re.escape(label) + r":\s*([\d.]+)", gfx)
    return m.group(1) if m else "?"


total = g("Total frames rendered")
fps = int(total) / wall if total != "?" else 0.0
print(f"mode={mode}  seconds={wall:.1f}")
print(f"cpu(app, % of one core)={cpu:.1f}")
print(f"frames={total}  fps={fps:.1f}  janky={g('Janky frames')}")
print(f"p50={g('50th percentile')}ms  p90={g('90th percentile')}ms  "
      f"p95={g('95th percentile')}ms  p99={g('99th percentile')}ms")
print(f"slowUI={g('Number Slow UI thread')}  slowDraw={g('Number Slow issue draw commands')}")
print(f"pss={int(pss) // 1024 if pss.isdigit() else pss} MB")
PY
