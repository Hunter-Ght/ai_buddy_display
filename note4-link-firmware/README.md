# note4-link Firmware (ESP32-S3 BLE 5.0 + USB-C Direct + Dual-OTA)

面向 **ZECTRIX NOTE4（4.2" 400×300 黑白 SSD2683，ESP32-S3 N16R8）** 的自研直连固件，专为绕开企业 802.1X Wi-Fi 证书准入、实现 Mac 蓝牙 5.0 无线直连 + USB-C 极速直连 + 双系统 OTA 切换而设计。

> 底层驱动 `components/zectrix_epd`、`components/zectrix_board`、`components/zectrix_canvas` 源自官方 MIT 开源仓库 [`itopinion/zectrix-note4-epd-demo`](https://github.com/itopinion/zectrix-note4-epd-demo)。**仅适用于黑白 NOTE4，切勿刷入 NOTE4C 四色版！**

## 核心特性
- **BLE 5.0 无线直连**：NimBLE 协议栈，2M PHY + ATT MTU 517，16 灰阶图压缩后 ~0.3–0.6s 传完，静止 10s 自动降频省电。
- **USB-C CDC 极速直连**：插线充电同时自动走原生 USB 串口，< 20ms 传图。
- **完整图像能力**：支持全刷黑白（1bpp）、局刷黑白（Partial 1bpp）、以及带白底预清防残影的 **16 级灰阶（4bpp）**。
- **双系统 OTA 切换**：
  - 开机早期**同时按住上键 + 下键 500 ms**，自动切换至另一个 OTA 分区重启（如切回原厂 3.7.5）。
  - 也支持在 Mac `NOTE4 AI 伴侣 Direct` 端一键远程触发切回原厂系统。
- **6 位屏幕配对码**：防止办公室他人蓝牙误连，长按正面确认键可随时重置配对码。

## 编译要求与构建步骤
需要安装 **ESP-IDF v5.4+**（推荐 `v5.4.1`）：

```bash
# 1. 安装 ESP-IDF（仅首次）
mkdir -p ~/esp && cd ~/esp
git clone -b v5.4.1 --recursive https://github.com/espressif/esp-idf.git
cd esp-idf && ./install.sh esp32s3

# 2. 激活环境并编译打包到 Direct 桌面端
source ~/esp/esp-idf/export.sh
cd /Users/me/Documents/略/ai_display/note4-link-firmware
chmod +x scripts/build_firmware.sh
./scripts/build_firmware.sh
```

编译产物会自动复制到 `zectrix-note4-companion/src-tauri/assets/firmware/`：
- `note4-link-app.bin`：纯应用镜像（用于**双系统安全写入副 OTA 槽位**，完全不动原厂 `ota_0` 与 NVS 配网！）
- `note4-link-merged-0x0.bin`：完整 0x0 合并镜像（用于单系统全刷）。
