<div align="center">

# 小爱 LX04 AI 桌搭伴侣

**把你的 AI 编程助手状态、多平台剩余额度、全彩架构图展墙与开箱贺卡，优雅地点亮在 4.0 英寸小爱触屏音箱 LX04 上。**

<p>
  <img src="https://img.shields.io/badge/macOS-Apple%20Silicon-111111?style=flat-square&logo=apple&logoColor=white" alt="macOS Apple Silicon" />
  <img src="https://img.shields.io/badge/Hardware-小爱触屏音箱%20LX04-0A84FF?style=flat-square" alt="Xiaomi LX04" />
  <img src="https://img.shields.io/badge/Display-4.0%22%20800%C3%97480%20IPS%20全彩触屏-34D399?style=flat-square" alt="800x480 IPS" />
  <img src="https://img.shields.io/badge/Android%20APK-105KB%20纯原生%20Java-F59E0B?style=flat-square" alt="105KB Native APK" />
  <img src="https://img.shields.io/badge/Design-34%20精致彩屏版式%20%C2%B7%2014%20贺卡-666666?style=flat-square" alt="34 Themes 14 Gift Cards" />
</p>

<br />

<table>
  <tr>
    <td align="center" width="50%">
      <img src="preview_gallery/lx04_lulu_working.png" width="400" alt="噜噜" /><br />
      <sub><b>噜噜</b> · 800×480 暖纸原色全彩 5 态萌宠 + 气泡播报</sub>
    </td>
    <td align="center" width="50%">
      <img src="preview_gallery/lx04_doujie_done.png" width="400" alt="豆姐" /><br />
      <sub><b>豆姐</b> · 全彩 5 态灵动表情 + 气泡播报</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="preview_gallery/lx04_swiss_working.png" width="400" alt="瑞士极简杂志" /><br />
      <sub><b>瑞士极简杂志</b> · 暖纸底色 + 瑞士朱红印章 + 精密刻度条</sub>
    </td>
    <td align="center" width="50%">
      <img src="preview_gallery/lx04_braun_done.png" width="400" alt="博朗工业仪表" /><br />
      <sub><b>博朗工业仪表</b> · 迪特·拉姆斯美学 + 博朗信号橙离散刻度</sub>
    </td>
  </tr>
</table>

</div>

> **硬件适配**：专为 **初代 4 英寸小爱触屏音箱 `LX04`**（已刷官改系统、开启 USB 调试；Android 8.1、联发科 MT8167 四核 Cortex-A35、PowerVR GE8300、1GB 内存、4GB 存储、800×480 彩屏）深度打造。  
> **极轻、不卡、不断小爱同学语音**：音箱端伴侣 APK 仅 **约 91 KB**（纯原生 Java、零 WebView/零第三方大库，实测 Java 堆仅 ~2 MB），完整保留原厂「小爱同学」语音助手。

---

## 全场景无缝体验（一台音箱，四种用法全打通）

| 场景 | 零折腾体验 |
| :--- | :--- |
| **① 闲鱼到手首装** | Mac 安装包已**内置便携版 `adb` 与约 105KB 伴侣 APK**。插上支持数据传输的线 → 音箱点「始终允许 USB 调试」→ 在 Mac 软件「音箱工具箱」点一次**「一键装机并点亮屏幕」**，5 秒自动装好、开启充电常亮、关闭全屏蓝框提示并点亮 800×480 彩屏。 |
| **② 家里纯无线用** | 小爱插墙上原装 5V/2A 电源、连家里 Wi-Fi。Mac 与小爱通过 **UDP 47892 局域网自动发现** 2 秒互认秒连，一根数据线都不用接 Mac；路由器重启或 DHCP 改 IP 也能自动重连。 |
| **③ 公司免 Wi-Fi 用** | 彻底绕开公司 802.1X 企业 Wi-Fi 认证！工位插上数据线，Mac 自动维护 **`adb reverse tcp:47891`** USB 极速专线并自动唤醒画面；回家拔线插墙充又自动无缝切回 Wi-Fi。 |
| **④ 装好送朋友当礼物** | 送出前在 Mac「画廊与送礼 → 送礼工坊」挑一款 800×480 贺卡点**「封存开箱礼物并准备送出」**：贺卡永久存入音箱本地存储并自动解绑你的 Mac。朋友回家插电开机，**还没连 Wi-Fi 第一眼就能看见你的定制贺卡与开箱琴音**；轻触屏幕连上家里 Wi-Fi、打开 Mac 安装包即自动配对，**朋友全程不需要数据线和 ADB**！ |

---

## 核心能力一览

- **🤖 多 Agent 实时伴随**：本地 Hook (`127.0.0.1:47890`) + 自动只读跟随，实时捕捉 **Codex / Antigravity / Cindy / Claude Code** 的「正在写代码 / 等你确认 / 已完成 / 异常中断 / 安静待机」。
- **📊 剩余额度「自动藏拙」**：未安装或未登录的平台自动隐藏，剩余额度环/进度条自动填满布局；支持 5h/7d 重置倒计时与过期自动归满。
- **🎨 38 套高审美版式**：4 套 LX04 原生 800×480 全彩旗舰 + 34 套经典高审美版式（锁屏、实时活动、便签、噜噜、豆姐、奶牛猫团子、佛系水豚、像素宠物机、终端、地铁线路、购物小票、春联、MAISON、NOIR 等），全支持「总览 / 任务记录 / 额度详情」三页。
- **🀄 纸墨并行看板（4 套新版式）**：同时开着 Cindy、Antigravity、Claude Code、好几个 Codex 会话时，一眼看出哪个在等你、哪个出错、哪个做完可以回去看、哪个还在跑。排序永远是 等你 → 出错 → 可回看 → 进行中 → 已看过；每条都带 Agent · 工作区（区分同一个 Agent 的多个会话）、最新一步和关键时间：
  - **三栏看板**：需要你 / 进行中 / 已完成，任务少时卡片自动变高多显示细节；
  - **泳道卷轴**：每个任务一条泳道铺在近 3 小时的时间轴上，谁和谁在同时跑一目了然；
  - **印章名册**：顶部四个大数字，下面印章清单，底部一行额度，信息最密；
  - **方格茶席**：六个大方格，隔着桌子也看得清。
- **✨ 音箱本地动画（v2.2 伴侣 APK）**：Mac 只把主页画成背景、把会动的东西（角色、额度、今天的工作）作为数据发给音箱，滑动和动画全部在音箱上完成，不等网络：
  - 左右滑动跟手，带景深、惯性和弹性回弹，页码圆点随滑动变形；
  - 新的「今天」「额度」「陪伴」页：数字滚动、24 小时工作时间带逐段长出、额度圆环转入并实时倒计时（点圆环切换 5 小时 / 7 天）；
  - 噜噜、豆姐、团子、水豚会呼吸、摇摆、眨眼（团子不眨眼），状态变化时跳一下或抖一下；点它会冒爱心，长按「陪伴」页切换角色；
  - 不在动的时候自动降帧或停帧，适合 24 小时常亮。旧版 APK 仍走整图推送，互不影响。
- **🫳 能玩的交互（v2.3 伴侣 APK，安装包只多约 16KB，不加任何图片和音频文件）**：
  - 角色：按下就会被轻轻压扁；点头顶眯眼笑、点身体弹起来；连点 3 下转圈、连点 8 下晕到眼冒金星；按住是摸摸（闭眼冒爱心，来回划会呼噜）；往上拖能把它拎起来晃，松手掉下来还会弹一下；
  - 角色闲着会伸懒腰、东张西望；到了 Mac 设置的夜间时段没人碰就睡着冒「Z」，点一下醒来；早上第一次碰它会说早上好；
  - 总览：任务状态一变，顶部滑下一条提示；Agent 等你确认时角色脚下出现「等你确认 · 点这里」，点一下就确认；
  - 今天：按住时间条左右拖，放大镜告诉你那一刻在做什么；点数字重新滚一遍；
  - 额度：数字像里程表一样滚动；按住圆环放大看两个周期的详情；低于 15% 时圆环泛红提醒；
  - 小音效（嗒、啵、呼噜、落地）全部实时合成，音量跟随 Mac 的提示音设置，免打扰时段自动静音；
  - 音箱跟不上时自动少画粒子特效，优先保证跟手；夜里没人时帧率减半。Mac 端预览里同样可以试玩这些交互。
- **👆 触屏手势 + 亮度护眼 + 喇叭提示音**：
  - 左右滑切页、上下滑换皮肤、轻触呼出快捷栏、双击刷新标已读；
  - Mac 端与触屏端双向调节背光亮度，支持 **23:00–07:00 夜间自动压暗护眼** 与 **Mac 休眠自动切入极简暗夜时钟**；
  - 内置 16 kHz PCM 轻柔三和弦（完成 / 待确认 / 异常 / 开箱琴音），支持夜间免打扰。
- **🖼️ 全彩 `⌘V` 极速画廊 & 14 款开箱贺卡**：支持 800×480 全彩原图、文档锐化、银盐黑白胶片、美术馆白边、拍立得装裱、定时相框轮播与 Agent 活跃自动让路。

---

## 目录结构

- `lx04-android-companion/` — 小爱 LX04 纯原生 Java 安卓伴侣工程（`com.lx04.aicompanion`，`./build_apk.sh` 零 Gradle 一键编译签名 ~105KB APK）
- `zectrix-note4-companion/` — macOS Tauri v2 (Rust + React) 桌面伴侣主程序（`./scripts/build_dmg.sh` 一键打包内置 APK + ADB 的 `.dmg`）
- `scripts/setup_lx04.sh` — 终端备用一键装机与诊断脚本
- `GIFT_UNBOXING_GUIDE.md` — 可直接发给朋友或打印放进礼盒的《朋友开箱 3 步上手卡片》

---

## 本地一键构建与打包

```bash
# 1. 单独编译签名 LX04 安卓伴侣 APK（输出 ~105KB，自动同步到 Mac 资源目录）
bash lx04-android-companion/build_apk.sh

# 2. 一键构建 APK + 内置便携 adb + Mac .app + .dmg 安装包
bash zectrix-note4-companion/scripts/build_dmg.sh
```

> 买线避坑提示：LX04 原装白线只有供电没有数据芯，首次装机或在公司走 USB 专线时，请配一根大牌（绿联 / Anker / 毕亚兹）**支持数据传输的 Type-C 转 Micro-USB 数据线**（直插 MacBook C 口或带独立电源的扩展坞）。
