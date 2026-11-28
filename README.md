# NOTE4 AI 桌搭伴侣

一款常驻 macOS 菜单栏的小应用：通过局域网把 **AI 编程助手的工作状态和剩余额度** 实时画到 **ZECTRIX NOTE4（极趣 AI 便利贴，4.2 英寸 400×300 墨水屏）** 上。

- Codex / Claude Code / Antigravity 正在干活、等你审批、刚刚完成，抬头看一眼小屏就知道；
- 三家平台的剩余额度和重置时间；未安装或未登录的平台自动隐藏；
- 多套墨水屏版式可选，用设备侧键就能切换；
- 送礼彩蛋：送出前把一张定制「开箱贺卡」推到屏幕上。

> 只适配黑白高刷版 NOTE4（`zectrix-s3-epaper-4.2`，原厂固件 3.7.5），不刷机、不覆盖原厂系统。

---

## 功能

| 模块 | 说明 |
| --- | --- |
| Agent 状态 | 本地 Hook 服务（`127.0.0.1:47890`）接收 Codex / Claude Code / Antigravity 事件，追踪 运行中 / 等你确认 / 已完成 / 异常 / 待机；同时自动跟随 `~/.codex/sessions` 中的 Codex 会话 |
| AI 额度 | Codex 读本地会话遥测；Claude Code 通过无损包装的 statusLine 旁路采集；Antigravity 通过官方 `agy` CLI（带超时与节流）。过了重置时间的旧快照会自动视为已恢复 |
| 一键配置 | 自动检测本机工具，先生成 `.bak` 备份再无损合并 Hook；支持一键还原 |
| 墨水屏渲染 | Rust 生成 SVG，resvg 栅格化成 400×300 PNG，内容去重 + 防抖推送，由 SDK 按 mono / gray4 / gray16 抖色 |
| 物理按键 | 上 / 下短按翻页（总览 → 任务记录 → 额度详情），长按切换版式；确认键刷新并把「已完成」标为已读 |
| 生命周期 | 合盖休眠前优雅 `close()`，唤醒后自动重连；退出时等设备释放完成；手动断开后不会自动连回 |
| 提示音 | 任务完成 / 待确认时由 NOTE4 喇叭播放 16 kHz PCM 提示音，支持静音与免打扰时段 |

## 墨水屏版式与开箱贺卡

所有版式和贺卡的离线渲染图都在 [`preview_gallery/`](preview_gallery/) 里：`theme_*` 是版式，`gift_*` 是贺卡。

## 目录结构

```
ai_display/
├── zectrix-note4-companion/      # 本项目：Tauri v2 菜单栏应用
│   ├── src/                      # React 设置界面（引导、版式画廊、开箱贺卡）
│   ├── scripts/build_dmg.sh      # 一键构建 .app + .dmg
│   └── src-tauri/
│       ├── assets/fonts/         # 内嵌开源字体（见 FONTS_LICENSE.md）
│       └── src/
│           ├── lib.rs            # 应用状态、IPC 命令、托盘菜单、后台任务
│           ├── device.rs         # NOTE4 连接（主动 / 被动）、推图、退避重连
│           ├── hooks.rs          # Hook 安装 / 还原（JSON + TOML 无损合并）
│           ├── quota.rs          # 各平台额度探测
│           ├── codex_watcher.rs  # Codex 会话自动跟随
│           ├── events_server.rs  # 本地 Hook HTTP 服务
│           ├── renderer.rs       # 渲染入口 + 经典版式
│           ├── renderer/         # 新版式（artsy / themes）、贺卡（gifts）、排版工具（kit）
│           └── bin/preview_gen.rs# 离线导出所有版式 / 贺卡预览图
├── preview_gallery/              # 预览图
├── GIFT_UNBOXING_GUIDE.md        # 送给朋友的「3 步上手」卡片文案
└── gemini-code-*.md              # 原始需求与技术方案
```

## 构建

环境要求：macOS（Apple Silicon）、Rust stable、Node.js 18+、Xcode Command Line Tools、CMake。

```bash
# 1. 官方 SDK 需要克隆到仓库根目录（应用通过 path 依赖引用它）
git clone https://github.com/itopinion/zectrix-local-push-sdk.git
# 可选：官方 Agent 桌面应用参考实现
git clone https://github.com/itopinion/zectrix-agent-pet.git zectrix-agent-pet-ref

# 2. 安装前端依赖
cd zectrix-note4-companion
npm install

# 3. 开发模式
export CMAKE_POLICY_VERSION_MINIMUM=3.5   # 新版 CMake 编译 Opus 时需要
npm run tauri dev

# 4. 测试
(cd src-tauri && cargo test)

# 5. 打包 .app + .dmg
bash scripts/build_dmg.sh
```

### 离线预览（不需要真机）

```bash
cd zectrix-note4-companion/src-tauri
cargo run --bin preview_gen -- ../../preview_gallery
```

## 送礼使用

1. 打开 DMG，把应用拖进「应用程序」；
2. 在主界面「上手与连接」里填 NOTE4 的局域网 IP 并握手；
3. 点「一键安全配置」接入本机 AI 工具；
4. 在「开箱贺卡」里写好祝福，推到屏幕上。

更详细的朋友版说明见 [`GIFT_UNBOXING_GUIDE.md`](GIFT_UNBOXING_GUIDE.md)。

## 已知限制 / 待真机验证

- **贺卡是否在断开后保留**：退出或休眠时，应用会按 SDK 规范调用 `close()`。SDK 文档没有说明设备释放后是否保留最后一帧画面，需要在真机上验证。
- Codex `hooks.json` 中 `PermissionRequest` / `Interrupt` 事件名，以及 `agy -p /usage --output-format json` 的输出格式，未在真实环境中验证。
- 应用未签名，首次打开需在「系统设置 → 隐私与安全性」中允许。

## 许可

- 本项目代码：[Apache License 2.0](LICENSE)
- 内嵌字体：均为 SIL Open Font License 1.1，详见 [`FONTS_LICENSE.md`](zectrix-note4-companion/src-tauri/assets/fonts/FONTS_LICENSE.md)
- `zectrix-sdk` 为官方 MIT 许可 SDK，不随本仓库分发
