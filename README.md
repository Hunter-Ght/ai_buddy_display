<div align="center">

# NOTE4 AI 桌搭伴侣

**把你的 AI 编程助手状态、多平台剩余额度、架构图贴纸与开箱贺卡，安静地画在 4.2 英寸电子墨水屏上。**

<p>
  <img src="https://img.shields.io/badge/macOS-Apple%20Silicon-111111?style=flat-square&logo=apple&logoColor=white" alt="macOS Apple Silicon" />
  <img src="https://img.shields.io/badge/Tauri%20v2-Rust%20%2B%20React-242424?style=flat-square&logo=tauri&logoColor=white" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/Display-4.2%22%20E--Ink%20400%C3%97300-444444?style=flat-square" alt="400x300 E-Ink" />
  <img src="https://img.shields.io/badge/Design-14%20版式%20%C2%B7%2012%20贺卡-666666?style=flat-square" alt="14 Themes 12 Gift Cards" />
  <img src="https://img.shields.io/badge/License-Apache%202.0-888888?style=flat-square" alt="Apache-2.0" />
</p>

<p>
  <a href="#-核心亮点">核心亮点</a> •
  <a href="#-墨水屏版式画廊精选-8-套--更多">墨水屏版式画廊</a> •
  <a href="#-图片库--v-极速贴图画廊">⌘V 极速贴图画廊</a> •
  <a href="#-送礼彩蛋12-款开箱电子墨水贺卡">12 款开箱贺卡</a> •
  <a href="#-物理按键与生命周期">物理按键</a> •
  <a href="#-工作原理">系统架构</a> •
  <a href="#-本地构建与打包">构建打包</a>
</p>

<br />

<table>
  <tr>
    <td align="center" width="50%">
      <img src="preview_gallery/theme_maison_a_working_2q.png" width="380" alt="MAISON 香氛海报 · 工作中" /><br />
      <sub><b>MAISON</b> · 香氛海报（工作中 · 2 平台）</sub>
    </td>
    <td align="center" width="50%">
      <img src="preview_gallery/theme_noir_a_working_2q.png" width="380" alt="NOIR 黑幕 · 工作中" /><br />
      <sub><b>NOIR</b> · 黑幕大片（高对比深色模式）</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="preview_gallery/theme_cover_b_done_3q.png" width="380" alt="COVER 杂志封面 · 已完成" /><br />
      <sub><b>COVER</b> · 时装刊头（任务完成 · 3 平台）</sub>
    </td>
    <td align="center" width="50%">
      <img src="preview_gallery/theme_studio_b_done_3q.png" width="380" alt="STUDIO 极简科技 · 已完成" /><br />
      <sub><b>STUDIO</b> · 极简科技（超细巨型数字）</sub>
    </td>
  </tr>
</table>

</div>

> **硬件适配**：专为黑白高刷版 **ZECTRIX NOTE4（极趣 AI 便利贴，`zectrix-s3-epaper-4.2`，原厂中文固件 3.7.5）** 打造。  
> **零刷机、不侵入原厂系统**——平时静默驻留 macOS 顶部菜单栏，通过局域网实时渲染推屏；退出或合盖休眠时自动优雅释放，小屏体面切回原厂时钟。

---

## ✨ 核心亮点

| 能力 | 体验细节 |
| :--- | :--- |
| **🤖 多 Agent 状态实时伴随** | 本地 Hook 服务（`127.0.0.1:47890`）+ 本机自动跟随，实时捕捉 **Codex / Antigravity / Cindy / Claude Code** 的「运行中 / 等你确认 / 已完成 / 异常 / 待机」、子任务进度与 **Cindy 最新消息摘要**，抬头一眼掌握全局。 |
| **📊 剩余额度「自动藏拙」** | Codex 读取本地会话遥测、Cindy 零配置只读同步实时 OAuth 额度快照与今日花费、Claude Code 无损旁路 `statusLine`、Antigravity 内置 2 步免命令行 `agy` 引导。**未安装或未登录的平台自动隐藏**，剩余卡片自动拉伸填满；过期重置窗口自动归满。 |
| **🖼️ 图片库 & `⌘V` 极速贴图** | 看到一张架构图、截图或喜欢的照片？直接 **`⌘V`** 贴入画廊即刻在左侧 400×300 预览并推屏；支持 **文档锐化**、**美术馆 / 拍立得装裱**、**定时轮播**，以及 **Agent 活跃自动让路**。 |
| **🎨 精选 12 套 + 更多墨水屏版式** | 经典三套、iPhone 式「锁屏」「杂志锁屏」「便签」「实时活动」，以及噜噜、豆姐、奶牛猫、水豚、像素宠物机等角色版式在前，其余收进「展示更多」；每套均覆盖「总览 / 任务记事 / 额度详情」全部页面与 0–3 家额度自适应布局。 |
| **🎁 12 款开箱电子墨水贺卡** | 利用电子墨水屏**断电常显**的浪漫特性，送出前写好祝福或贴上照片推到小屏上，朋友拆箱第一眼就能看见你的心意。 |
| **🔔 轻柔提示音 & 优雅生命周期** | 任务完成 / 等待审批时播放 16 kHz PCM 轻柔三和弦（支持 Mac 端直接试听与夜间免打扰）；一键安全配置自动生成 `.bak` 备份；合盖休眠前自动 `close()`，开盖唤醒自动重连。 |

---

## 🎨 墨水屏版式画廊（精选 12 套 + 更多）

所有版式均针对 4.2 英寸反射式电子墨水屏的 **16 级灰阶（Gray16）** 与 **≥1px 笔画光学尺寸** 专门排版，在 Mac 软件端、顶部菜单栏或 **长按 NOTE4 侧边键** 三端实时联动切换。

### 精选 · 锁屏 / 实时活动（默认）
> 照着每天看几十次的 iPhone 来设计，一秒看懂：「锁屏」是大时间 + 额度圆环（圆里写数字、下面写名字）+ 一条通知；「实时活动」像外卖进度卡：一个大动词、四步进度条、额度画成电池（「2 小时后回满」）。状态一律是「图标 + 中文动词」，「等你确认」永远反白最醒目。

<table>
  <tr>
    <td align="center" width="50%">
      <img src="preview_gallery/theme_lock_screen_b_done_3q.png" alt="锁屏" /><br />
      <sub><b>锁屏</b> · Lock Screen</sub>
    </td>
    <td align="center" width="50%">
      <img src="preview_gallery/theme_live_activity_a_working_2q.png" alt="实时活动" /><br />
      <sub><b>实时活动</b> · Live Activity</sub>
    </td>
  </tr>
</table>

### 精选 · 杂志锁屏 / 便签
> 「杂志锁屏」和锁屏是同一套骨架，只把时间换成高反差的 Didone 衬线体、圆环变细、通知改成居中的杂志图注，看懂零成本，气质更高一档。「便签」是 AI 给你留的一张手写纸条：一句完整的中文说明进度（「优化渲染」做好了，有空来看看），左下角是状态，右下角是落款；需要确认时整张纸反白成黑底。称呼取自贺卡里填的名字。

<table>
  <tr>
    <td align="center" width="50%">
      <img src="preview_gallery/theme_editorial_lock_b_done_3q.png" alt="杂志锁屏" /><br />
      <sub><b>杂志锁屏</b> · Editorial Lock</sub>
    </td>
    <td align="center" width="50%">
      <img src="preview_gallery/theme_note_a_working_2q.png" alt="便签" /><br />
      <sub><b>便签</b> · Note</sub>
    </td>
  </tr>
</table>

### 精选 · 噜噜 / 豆姐
> 角色陪你写代码：左边是角色贴纸（精细抠图、灰阶处理、粗描边），右上的对话气泡用角色的口吻说出进度（噜噜：「搞定啦～」；豆姐：「辛苦啦，干杯～」），右下是状态和额度条；「等你确认」时气泡反白。

<table>
  <tr>
    <td align="center" width="50%">
      <img src="preview_gallery/theme_lulu_b_done_3q.png" alt="噜噜" /><br />
      <sub><b>噜噜</b> · Lulu</sub>
    </td>
    <td align="center" width="50%">
      <img src="preview_gallery/theme_doujie_c_waiting_1q.png" alt="豆姐" /><br />
      <sub><b>豆姐</b> · Doujie</sub>
    </td>
  </tr>
</table>

### 节奏 / 构成
> 让数据本身成为图形：「节奏」把三家额度画成同心弧（致敬 Müller-Brockmann 的音乐厅海报），「构成」用模块网格造出巨型数字（致敬 Wim Crouwel）。画廊精选顺序：瑞士极简 → 博朗仪表 → 和风纸墨 → 锁屏 → 杂志锁屏 → 便签 → 实时活动 → 噜噜 → 豆姐 → 奶牛猫团子 → 佛系水豚 → 像素宠物机，「节奏」「构成」「STUDIO」等其余版式在「展示更多」中。

<table>
  <tr>
    <td align="center" width="50%">
      <img src="preview_gallery/theme_rhythm_b_done_3q.png" alt="节奏" /><br />
      <sub><b>节奏</b> · Rhythm</sub>
    </td>
    <td align="center" width="50%">
      <img src="preview_gallery/theme_grid_a_working_2q.png" alt="构成" /><br />
      <sub><b>构成</b> · Grid</sub>
    </td>
  </tr>
</table>

### 1. 时装屋系列
> 欧洲奢侈品与科技品牌海报语言：宽字距字标、Didone 巨型数字、高对比黑幕与时装刊头。每套都支持「总览 / 任务记事 / 额度详情」三页切换：

<table>
  <tr>
    <td align="center" width="33.3%">
      <img src="preview_gallery/theme_maison_a_working_2q.png" alt="总览页" /><br />
      <sub><b>① 综合总览</b>（MAISON）</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/theme_maison_h_timeline.png" alt="任务记事页" /><br />
      <sub><b>② 任务记事</b>（JOURNAL）</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/theme_maison_i_detail.png" alt="额度余量页" /><br />
      <sub><b>③ 额度详情</b>（ALLOWANCE）</sub>
    </td>
  </tr>
</table>

### 2. 文艺系列 · 展签 / 诗页 / 月令
> 把 AI 额度与工作状态翻译成展签小红点、二十四节气古诗与老黄历式的「宜 / 忌」。

<table>
  <tr>
    <td align="center" width="33.3%">
      <img src="preview_gallery/theme_gallery_label_b_done_3q.png" alt="展签" /><br />
      <sub><b>展签</b> · Gallery Label</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/theme_poetry_page_b_done_3q.png" alt="诗页" /><br />
      <sub><b>诗页</b> · Poetry Page</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/theme_almanac_a_working_2q.png" alt="月令" /><br />
      <sub><b>月令</b> · Almanac</sub>
    </td>
  </tr>
</table>

### 3. 设计系列 · 极客调音台 / 像素点阵 / 晨报头版

<table>
  <tr>
    <td align="center" width="33.3%">
      <img src="preview_gallery/theme_lab_panel_a_working_2q.png" alt="极客调音台" /><br />
      <sub><b>极客调音台</b> · Lab Panel</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/theme_dot_matrix_a_working_2q.png" alt="像素点阵" /><br />
      <sub><b>像素点阵</b> · Dot Matrix</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/theme_broadsheet_b_done_3q.png" alt="晨报头版" /><br />
      <sub><b>晨报头版</b> · Broadsheet</sub>
    </td>
  </tr>
</table>

<details>
<summary><b>展开查看经典系列 3 套版式（瑞士极简杂志 · 博朗工业仪表 · 和风纸墨治愈）</b></summary>
<br />
<table>
  <tr>
    <td align="center" width="33.3%">
      <img src="preview_gallery/01_swiss_working_2quotas.png" alt="瑞士极简杂志" /><br />
      <sub><b>瑞士极简杂志</b> · Editorial Swiss</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/03_braun_working_1quota.png" alt="博朗工业仪表" /><br />
      <sub><b>博朗工业仪表</b> · Braun Hardware</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/04_zen_idle_0quotas_clock.png" alt="和风纸墨治愈" /><br />
      <sub><b>和风纸墨治愈</b> · Paper Zen（无额度纯时钟）</sub>
    </td>
  </tr>
</table>
</details>

> 全部 140+ 张多状态离线渲染图都收录在 [`preview_gallery/`](preview_gallery/) 目录中（`theme_*` 为版式、`gallery_*` 为画廊、`gift_*` 为贺卡）。

---

## 🖼️ 图片库 & `⌘V` 极速贴图画廊

不必写代码、不必调用 API，也不与 NOTE4 原厂自带的番茄钟/便签重复——打开顶部 **「画廊与贺卡」**，直接按 **`⌘V`** 粘贴截图或拖入照片即可拥有桌边电子相框与架构图白板：

<table>
  <tr>
    <td align="center" width="33.3%">
      <img src="preview_gallery/gallery_01_diagram_doc.png" alt="架构图文档锐化" /><br />
      <sub><b>文档 / 架构图锐化</b><br /><code>⌘V</code> 粘贴自动完整适配不裁切，提亮纸底、加深线条</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/gallery_02_photo_mat.png" alt="美术馆白边装裱" /><br />
      <sub><b>美术馆白边装裱</b><br />16 灰阶胶片纸感 + 衬线展签注脚</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/gallery_03_photo_polaroid.png" alt="拍立得相框" /><br />
      <sub><b>拍立得相框</b><br />复古相纸阴影 + 霞鹜文楷手写题字</sub>
    </td>
  </tr>
</table>

- **智能让路（默认开启）**：展示照片墙期间，只要本机 AI Agent 开始工作或完成任务，屏幕会自动切回 AI 状态总览提醒你，绝不漏掉进度。
- **电子相框低频轮播**：可选每 **5 / 15 / 30 / 60 分钟** 自动换图，也可直接按 NOTE4 **正面圆键** 手动切下一张。

---

## 🎁 送礼彩蛋：12 款开箱电子墨水贺卡

在 **「画廊与贺卡 → 开箱贺卡」** 中挑选款式、写下祝福（可选附带一张 16 灰阶照片），左侧 NOTE4 实体框**所见即所得实时预览**，一键推送后即便断电也能在朋友拆箱第一眼静静呈现：

<table>
  <tr>
    <td align="center" width="33.3%">
      <img src="preview_gallery/gift_maison_card_1.png" alt="MAISON 香氛卡" /><br />
      <sub><b>MAISON 香氛卡</b></sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/gift_noir_card_1.png" alt="NOIR 黑卡" /><br />
      <sub><b>NOIR 黑卡</b></sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/gift_exhibition_1_photo.png" alt="个展请柬" /><br />
      <sub><b>个展请柬</b>（支持附照片）</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="33.3%">
      <img src="preview_gallery/gift_boarding_pass_1_photo.png" alt="心意登机牌" /><br />
      <sub><b>心意登机牌</b>（支持附照片）</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/gift_wax_seal_1.png" alt="火漆封缄" /><br />
      <sub><b>火漆封缄</b></sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/gift_night_sky_1.png" alt="星夜晚安" /><br />
      <sub><b>星夜晚安</b></sub>
    </td>
  </tr>
</table>

<details>
<summary><b>展开查看其余 6 款贺卡（竖排信笺 · 缎带礼盒 · 瑞士大字海报 · 技术蓝图 · 水墨花笺 · 极简邮票）</b></summary>
<br />
<table>
  <tr>
    <td align="center" width="33.3%">
      <img src="preview_gallery/gift_vertical_letter_1.png" alt="竖排信笺" /><br />
      <sub><b>竖排信笺</b></sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/gift_ribbon_box_1_photo.png" alt="缎带礼盒" /><br />
      <sub><b>缎带礼盒</b></sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/gift_poster_bold_1.png" alt="瑞士大字海报" /><br />
      <sub><b>瑞士大字海报</b></sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="33.3%">
      <img src="preview_gallery/gift_tech_blueprint_1.png" alt="技术蓝图" /><br />
      <sub><b>技术蓝图</b></sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/gift_botanical_ink_1.png" alt="水墨花笺" /><br />
      <sub><b>水墨花笺</b></sub>
    </td>
    <td align="center" width="33.3%">
      <img src="preview_gallery/gift_minimal_stamp_1.png" alt="极简邮票" /><br />
      <sub><b>极简邮票</b></sub>
    </td>
  </tr>
</table>
</details>

---

## 🕹️ 物理按键与生命周期

| 硬件操作 | 触发效果 |
| :--- | :--- |
| **侧边上 / 下键 · 短按** | 循环切换页面：**① 综合总览 → ② 任务时间线 → ③ 额度详情**（图片库有图时自动加入 **④ 照片画廊**） |
| **侧边上 / 下键 · 长按** | 直接在硬件上循环切换 **12 套精选墨水屏版式**，Mac 软件端同步更新 |
| **正面圆形确认键 · 短按** | 在 AI 看板页立即刷新额度并将「已完成」标记已读；**在照片画廊页按一下切换下一张图片** |
| **顶部菜单栏小图标** | 左键直接唤出快捷菜单（打开主界面 / 换肤 / 翻页 / 刷新 / 断开 / 彻底退出 `⌘Q`） |
| **合盖休眠 / 退出伴侣** | 优雅调用 `close()` 释放设备，NOTE4 立刻体面退回原厂时钟；开盖唤醒后自动重连 |

---

## ⚙️ 工作原理

```mermaid
flowchart LR
    subgraph Sources["本机 AI 信号源（零侵入）"]
        A1["Codex<br/>会话遥测 + Hooks"]
        A2["Antigravity (Gemini)<br/>agy CLI /usage + Hooks"]
        A3["Cindy<br/>只读状态 · 额度 · 最新消息"]
        A4["Claude Code<br/>无损 statusLine + Hooks"]
        A5["图片库 & ⌘V 剪贴板<br/>架构图 / 照片 / 贺卡"]
    end

    subgraph App["NOTE4 AI 桌搭伴侣（Tauri v2 · macOS 菜单栏）"]
        B1["本地 Hook 服务 & 监听器<br/>127.0.0.1:47890"]
        B2["状态机与智能让路<br/>防抖 · 去重 · 定时轮播"]
        B3["Rust E-Ink 渲染引擎<br/>SVG + resvg + 锐化/纸感<br/>400×300 Gray16 PNG"]
        B4["16 kHz PCM 提示音合成"]
    end

    subgraph Hardware["ZECTRIX NOTE4 硬件"]
        C1["4.2&quot; 黑白高刷墨水屏<br/>主动连接 / 被动省电 UDP 32343"]
        C2["物理按键回传<br/>翻页 · 换肤 · 确认切图"]
    end

    A1 & A2 & A3 & A4 --> B1 --> B2
    A5 --> B2
    B2 --> B3 -->|"zectrix-sdk (LAN)"| C1
    B2 --> B4 -.->|"完成 / 待确认三和弦"| C1
    C2 -.->|"按键事件回调"| B2
```

<details>
<summary><b>展开查看项目目录结构</b></summary>

```text
ai_display/
├── zectrix-note4-companion/          # 本项目：Tauri v2 macOS 菜单栏应用
│   ├── src/                          # React + TypeScript 设置界面（引导 / 版式画廊 / 画廊与贺卡）
│   ├── scripts/build_dmg.sh          # 一键测试并构建 Apple Silicon .app + .dmg
│   └── src-tauri/
│       ├── assets/fonts/             # 内嵌开源中英文字体（详见 FONTS_LICENSE.md）
│       └── src/
│           ├── lib.rs                # 应用状态、IPC 命令、托盘菜单、轮播与后台任务
│           ├── device.rs             # NOTE4 连接（主动 / 被动）、推图去重与退避重连
│           ├── hooks.rs              # Hook 一键安装 / 还原（JSON + TOML 无损合并）
│           ├── quota.rs              # Codex / Antigravity / Cindy / Claude Code 额度探测
│           ├── codex_watcher.rs      # ~/.codex/sessions 零配置自动跟随
│           ├── cindy_watcher.rs      # Cindy 只读状态、子任务与最新消息跟随
│           ├── events_server.rs      # 本地 Hook HTTP 服务（127.0.0.1:47890）
│           ├── gallery.rs            # 本地图片库持久化、缩略图与轮播步进
│           ├── sound.rs              # 16 kHz PCM 提示音与 Mac 本地 WAV 试听
│           ├── sleep_monitor.rs      # macOS 休眠优雅断连与唤醒重连
│           ├── renderer.rs           # 渲染入口 + 经典版式
│           ├── renderer/             # 时装屋(maison) / 文艺(artsy) / 设计(themes) / 贺卡(gifts) / 画廊(gallery)
│           └── bin/preview_gen.rs    # 离线导出全部版式、贺卡与画廊预览图
├── preview_gallery/                  # 140+ 张离线渲染实景图
├── GIFT_UNBOXING_GUIDE.md            # 送给朋友的「3 步上手」礼盒卡片文案
└── LICENSE                           # Apache License 2.0
```

</details>

---

## 🚀 本地构建与打包

**环境要求**：macOS（Apple Silicon）、Rust stable、Node.js 18+、Xcode Command Line Tools、CMake。

```bash
# 1. 克隆官方局域网 SDK 到仓库根目录（Cargo 通过 path 依赖引用）
git clone https://github.com/itopinion/zectrix-local-push-sdk.git

# 2. 安装前端依赖
cd zectrix-note4-companion
npm install

# 3. 开发模式运行（CMake 4+ 编译 Opus 需要设置此环境变量）
export CMAKE_POLICY_VERSION_MINIMUM=3.5
npm run tauri dev

# 4. 运行全部 Rust 单元测试
(cd src-tauri && cargo test)

# 5. 一键打包 Apple Silicon .app + .dmg
#    产物路径：src-tauri/target/aarch64-apple-darwin/release/bundle/dmg/
bash scripts/build_dmg.sh
```

### 无真机离线生成全套预览图

```bash
cd zectrix-note4-companion/src-tauri
CMAKE_POLICY_VERSION_MINIMUM=3.5 cargo run --features preview --bin preview_gen -- ../../preview_gallery
```

---

## 💝 送礼 4 步上手

1. 双击生成的 `.dmg`，把 **「NOTE4 AI 伴侣」** 拖入 `Applications（应用程序）`；
2. 打开主界面 **「上手与连接」**，填入 NOTE4（`设置 → 网络同步`）显示的局域网 IP 并握手；
3. 点 **「一键安全配置」** 自动接入本机已安装的 AI 助手（写入前自动 `.bak` 备份，随时可还原）；
4. 切到 **「画廊与贺卡 → 开箱贺卡」** 写好祝福或贴上照片推到小屏；平时也可以随时在画廊子页 **`⌘V`** 贴上架构图或照片。

> 📄 可直接打印放进礼盒或微信发给朋友的零术语上手卡片，见 [**`GIFT_UNBOXING_GUIDE.md`**](GIFT_UNBOXING_GUIDE.md)。

---

## 📌 已知限制 & 开源许可

- **未签名应用首次打开**：由于未使用 Apple Developer 证书公证，首次在朋友电脑上打开时如遇提示，请在「系统设置 → 隐私与安全性」中点击「仍要打开」。
- **待真机进一步验证**：退出/休眠调用 `close()` 后贺卡在断开状态下的留屏表现，以及部分上游 CLI Hook 字段在不同版本下的行为，欢迎提 Issue 反馈。
- **代码许可**：[Apache License 2.0](LICENSE)
- **内嵌字体**：全部采用 SIL Open Font License 1.1，详见 [`FONTS_LICENSE.md`](zectrix-note4-companion/src-tauri/assets/fonts/FONTS_LICENSE.md)
- **官方 SDK**：`zectrix-sdk` 为 MIT 许可，不随本仓库分发，请按上方构建步骤自行克隆。
