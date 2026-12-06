#!/usr/bin/env bash
# Read-only full backup of an LX04 whose adb shell is root (e.g. the userdebug "MOD ROM" builds).
# Nothing is written to the speaker: every partition is streamed over USB straight to the Mac.
#
#   scripts/lx04_backup.sh [out_dir]          # default: ~/LX04-backup/<mi device id>
#   WITH_USERDATA=1 scripts/lx04_backup.sh    # also copy userdata (~2.3 GB, personal data)
#
# Never publish the output: it is Xiaomi's firmware, and the per-unit partitions (proinfo, nvram,
# persist, protect1/2, seccfg, frp) hold this speaker's serial, MAC addresses and calibration.
set -euo pipefail

ADB="${ADB:-$HOME/Library/Android/sdk/platform-tools/adb}"
command -v "$ADB" >/dev/null 2>&1 || ADB="$(command -v adb)"

[ "$("$ADB" shell id -u | tr -d '\r')" = "0" ] || { echo "adb shell is not root on this speaker"; exit 1; }

ID="$("$ADB" shell getprop ro.mi.device.id | tr -d '\r' | tr '/' '_')"
OUT="${1:-$HOME/LX04-backup/${ID:-unknown}}"
mkdir -p "$OUT"
echo "==> backing up to $OUT"

"$ADB" shell getprop > "$OUT/getprop.txt"
BYNAME="/dev/block/platform/bootdevice/by-name"

# name -> block device, with sizes
"$ADB" shell "for p in /sys/block/mmcblk0/mmcblk0p*; do n=\$(grep PARTNAME \$p/uevent | cut -d= -f2); echo \"\$(basename \$p) \$n \$(cat \$p/start) \$(cat \$p/size)\"; done" \
  | tr -d '\r' > "$OUT/partitions.tsv"
DISK_SECTORS="$("$ADB" shell cat /sys/block/mmcblk0/size | tr -d '\r')"

dump() { # dump <device> <file> <expected_bytes>
  local dev="$1" file="$2" want="$3"
  if [ -f "$OUT/$file" ] && [ "$(stat -f%z "$OUT/$file")" = "$want" ]; then
    printf "   %-16s %6d MB  already complete, kept\n" "$file" $(( want / 1048576 )); return 0
  fi
  "$ADB" exec-out "dd if=$dev bs=1048576 2>/dev/null" > "$OUT/$file"
  local got; got="$(stat -f%z "$OUT/$file")"
  if [ "$got" != "$want" ]; then echo "   !! $file: got $got bytes, expected $want"; return 1; fi
  printf "   %-16s %6d MB  ok\n" "$file" $(( got / 1048576 ))
}

# Partition table: primary GPT (first 34 sectors) and backup GPT (last 33 sectors).
"$ADB" exec-out "dd if=/dev/block/mmcblk0 bs=512 count=34 2>/dev/null" > "$OUT/gpt_primary.bin"
# (this Android's dd cannot seek past 2 GB, so read the end of the disk with tail instead)
"$ADB" exec-out "tail -c $((33 * 512)) /dev/block/mmcblk0" > "$OUT/gpt_backup.bin"
[ "$(stat -f%z "$OUT/gpt_backup.bin")" = "$((33 * 512))" ] || { echo "   !! gpt_backup.bin has the wrong size"; exit 1; }
echo "   gpt              primary + backup  ok"

# Preloaders live in the eMMC boot areas.
for b in boot0 boot1; do
  s="$("$ADB" shell cat /sys/block/mmcblk0$b/size | tr -d '\r')"
  dump "/dev/block/mmcblk0$b" "preloader_${b}.bin" $(( s * 512 ))
done

while read -r dev name start sectors; do
  [ -z "$name" ] && continue
  if [ "$name" = "userdata" ] && [ "${WITH_USERDATA:-0}" != "1" ]; then
    echo "   userdata         skipped (set WITH_USERDATA=1 to include)"; continue
  fi
  dump "$BYNAME/$name" "$name.img" $(( sectors * 512 ))
done < "$OUT/partitions.tsv"

( cd "$OUT" && shasum -a 256 ./*.bin ./*.img > SHA256SUMS )
echo "==> done: $(du -sh "$OUT" | cut -f1) in $OUT"
