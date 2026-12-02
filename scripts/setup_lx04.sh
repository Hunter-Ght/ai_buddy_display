#!/usr/bin/env bash
# 小爱触屏音箱 LX04 独立命令行装机/诊断辅助脚本（Mac GUI 里已内置一键装机，此脚本作备用）
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
APK_PATH="$ROOT_DIR/zectrix-note4-companion/src-tauri/assets/apk/lx04-companion.apk"
if [[ ! -f "$APK_PATH" ]]; then
  APK_PATH="$ROOT_DIR/lx04-android-companion/build/lx04-companion.apk"
fi

ADB_BIN=""
for cand in \
  "$ROOT_DIR/zectrix-note4-companion/src-tauri/assets/bin/adb" \
  "$HOME/Library/Android/sdk/platform-tools/adb" \
  "/opt/homebrew/bin/adb" \
  "/usr/local/bin/adb" \
  "$(command -v adb 2>/dev/null || true)"; do
  if [[ -n "$cand" && -x "$cand" ]]; then
    ADB_BIN="$cand"
    break
  fi
done

if [[ -z "$ADB_BIN" ]]; then
  echo "❌ 未找到 adb 工具。请运行：brew install android-platform-tools"
  exit 1
fi

if [[ ! -f "$APK_PATH" ]]; then
  echo "❌ 未找到伴侣 APK，正在尝试编译..."
  bash "$ROOT_DIR/lx04-android-companion/build_apk.sh"
  APK_PATH="$ROOT_DIR/lx04-android-companion/build/lx04-companion.apk"
fi

echo "==> 使用 ADB: $ADB_BIN"
echo "==> 检查已连接的小爱触屏音箱 LX04..."
DEVICES="$("$ADB_BIN" devices -l)"
echo "$DEVICES"

if echo "$DEVICES" | grep -q "unauthorized"; then
  echo ""
  echo "⚠️  检测到音箱但尚未授权！请看小爱屏幕："
  echo "   勾选「一律允许使用这台计算机进行调试」并点击「确定」，然后重新运行本脚本。"
  exit 1
fi

SERIAL="$(echo "$DEVICES" | awk 'NR>1 && $2=="device" {print $1; exit}')"
if [[ -z "$SERIAL" ]]; then
  echo ""
  echo "❌ 未检测到 USB 调试设备！"
  echo "   请确认："
  echo "   1. 用的是支持传输数据的数据线（LX04 原装白线只有供电，无数据芯）"
  echo "   2. 音箱已开启「开发者选项 → USB 调试」"
  exit 1
fi

echo ""
echo "==> 1/4 安装小爱 AI 伴侣 APK 到 $SERIAL..."
"$ADB_BIN" -s "$SERIAL" install -r -d "$APK_PATH" || "$ADB_BIN" -s "$SERIAL" install -r "$APK_PATH"

echo "==> 2/4 开启充电常亮、全屏免弹窗与后台保活白名单..."
"$ADB_BIN" -s "$SERIAL" shell settings put global stay_on_while_plugged_in 3 || true
"$ADB_BIN" -s "$SERIAL" shell settings put secure immersive_mode_confirmations confirmed || true
"$ADB_BIN" -s "$SERIAL" shell dumpsys deviceidle whitelist +com.lx04.aicompanion || true

echo "==> 3/4 打通 USB 极速专线 (adb reverse tcp:47891)..."
"$ADB_BIN" -s "$SERIAL" reverse tcp:47891 tcp:47891

echo "==> 4/4 唤醒屏幕并启动小爱 AI 伴侣..."
"$ADB_BIN" -s "$SERIAL" shell input keyevent KEYCODE_WAKEUP || true
"$ADB_BIN" -s "$SERIAL" shell am start -n com.lx04.aicompanion/.MainActivity

echo ""
echo "✅ 装机完成！现在打开 Mac 上的「小爱 LX04 AI 伴侣」即可实时同步 800×480 彩屏。"
