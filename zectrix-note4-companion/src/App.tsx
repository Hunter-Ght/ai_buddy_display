import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Battery,
  Bluetooth,
  BookOpen,
  Check,
  ChevronDown,
  ChevronUp,
  Copy,
  Cpu,
  Download,
  Gift,
  ImagePlus,
  Images,
  Palette,
  Power,
  RefreshCw,
  RotateCcw,
  Sparkles,
  Terminal,
  Trash2,
  Usb,
  Volume2,
  Wifi,
  Wrench,
  Zap,
} from "lucide-react";
import { FirmwareToolbox } from "./FirmwareToolbox";
import type {
  AppSnapshot,
  ConnectionMode,
  DirectDiscoveredDevice,
  EInkImageFormat,
  EInkTheme,
  GalleryFit,
  GalleryFrame,
  GalleryItemView,
  GalleryTone,
  GiftCardConfig,
  GiftCardFrame,
  HookStatusReport,
  PageKind,
  Settings,
} from "./types";

type MainTab = "guide" | "appearance" | "gift" | "firmware" | "help";
type StudioSubTab = "gallery" | "gift";

const THEME_OPTIONS: { id: EInkTheme; title: string; en: string; sub: string }[] = [
  {
    id: "editorial_swiss",
    title: "瑞士极简杂志",
    en: "Editorial Swiss",
    sub: "黑白反差印章 + 刻度条",
  },
  {
    id: "braun_hardware",
    title: "博朗工业仪表",
    en: "Braun Hardware",
    sub: "离散块状仪表 + 定位角标",
  },
  {
    id: "paper_zen",
    title: "和风纸墨治愈",
    en: "Paper Zen",
    sub: "文楷标题 + 双线信笺 + 柔润胶囊",
  },
  {
    id: "lock_screen",
    title: "锁屏",
    en: "Lock Screen",
    sub: "像 iPhone 锁屏 · 额度圆环 + 一条通知",
  },
  {
    id: "editorial_lock",
    title: "杂志锁屏",
    en: "Editorial Lock",
    sub: "锁屏骨架 + Didone 衬线时间 · 细圆环与杂志图注",
  },
  {
    id: "note",
    title: "便签",
    en: "Note",
    sub: "AI 给你留一张手写纸条 · 一句话说清进度",
  },
  {
    id: "live_activity",
    title: "实时活动",
    en: "Live Activity",
    sub: "像外卖进度卡 · 四步进度 + 额度电池",
  },
  {
    id: "lulu",
    title: "噜噜",
    en: "Lulu",
    sub: "5 态萌系表情 + 气泡台词陪你写代码",
  },
  {
    id: "doujie",
    title: "豆姐",
    en: "Doujie",
    sub: "5 态灵动表情 · 盯屏确认样样稳",
  },
  {
    id: "mochi_cat",
    title: "奶牛猫团子",
    en: "Mochi Cat",
    sub: "手帐粗线稿小猫 · 5 态萌表情 + 霞鹜文楷气泡",
  },
  {
    id: "capybara",
    title: "佛系水豚",
    en: "Capybara",
    sub: "3D 黏土顶橘子水豚 · 戴眼镜干活 · 治愈电量条",
  },
  {
    id: "tamagotchi",
    title: "像素宠物机",
    en: "Pocket Pet",
    sub: "复古电子宠物掌机 · 像素爱心值 + 5 态萌宠",
  },
  {
    id: "rhythm",
    title: "节奏",
    en: "Rhythm",
    sub: "致敬 Müller-Brockmann · 额度化作同心弧",
  },
  {
    id: "grid",
    title: "构成",
    en: "Grid",
    sub: "致敬 Wim Crouwel · 网格构造的巨型数字",
  },
  {
    id: "studio",
    title: "STUDIO",
    en: "极简科技",
    sub: "双色标题 · 超细巨型数字",
  },
  {
    id: "gallery_label",
    title: "展签",
    en: "Gallery Label",
    sub: "美术馆作品说明牌 · 完成即打上小红点",
  },
  {
    id: "maison",
    title: "MAISON",
    en: "香氛海报",
    sub: "居中的 Didone 巨型数字 · 宽字距字标",
  },
  {
    id: "noir",
    title: "NOIR",
    en: "黑幕",
    sub: "黑色大片 · Agent 名即品牌字标",
  },
  {
    id: "cover",
    title: "COVER",
    en: "杂志封面",
    sub: "时装杂志刊头 · 额度写成封面标题",
  },
  {
    id: "poetry_page",
    title: "诗页",
    en: "Poetry Page",
    sub: "随二十四节气换一句古诗 · 状态作页脚",
  },
  {
    id: "almanac",
    title: "月令",
    en: "Almanac",
    sub: "大字日历 · 随 Agent 状态变化的宜与忌",
  },
  {
    id: "lab_panel",
    title: "极客调音台",
    en: "Lab Panel",
    sub: "巨型状态字 + 表盘计时 + 推子通道",
  },
  {
    id: "dot_matrix",
    title: "像素点阵",
    en: "Dot Matrix",
    sub: "1-bit 像素机器人 + LED 点阵数字",
  },
  {
    id: "broadsheet",
    title: "晨报头版",
    en: "Broadsheet",
    sub: "宋体报头 + 头条号外 + 额度行情栏",
  },
];

/** The curated set shown by default; must match `EInkTheme::FEATURED_COUNT` on the Rust side. */
const FEATURED_THEME_COUNT = 12;

const FRAME_OPTIONS: { id: GiftCardFrame; title: string; sub: string; photo: boolean }[] = [
  { id: "maison_card", title: "MAISON 香氛卡", sub: "pour 挚友 · 双线框 · 罗马数字日期", photo: false },
  { id: "noir_card", title: "NOIR 黑卡", sub: "黑底大字 · 照片可做右侧大片", photo: true },
  { id: "exhibition", title: "个展请柬", sub: "「挚友 个展」· 开幕日即拆箱日", photo: true },
  { id: "boarding_pass", title: "心意登机牌", sub: "我 → 你 · 撕线票根 + 条形码", photo: true },
  { id: "wax_seal", title: "火漆封缄", sub: "信封封舌 + 署名首字火漆印", photo: false },
  { id: "night_sky", title: "星夜晚安", sub: "满天星 + 月牙（照片可做满月）", photo: true },
  { id: "poster_bold", title: "瑞士大字海报", sub: "标题首字巨型反白 + 编辑栏", photo: true },
  { id: "ribbon_box", title: "缎带礼盒", sub: "十字缎带 + 蝴蝶结 + 吊牌", photo: true },
  { id: "vertical_letter", title: "竖排信笺", sub: "从右往左竖排 + 名章", photo: false },
  { id: "minimal_stamp", title: "极简邮票信笺", sub: "双线框 + 复古 N4 邮票", photo: true },
  { id: "botanical_ink", title: "和风墨枝留白", sub: "手绘墨色枝叶 + 留白", photo: true },
  { id: "tech_blueprint", title: "博朗工业蓝图", sub: "设备铭牌 + 规格坐标", photo: true },
];

/** Downscale + re-encode a picked photo so settings.json / IPC never carry multi-MB images. */
const shrinkPhoto = (file: File): Promise<string> =>
  new Promise((resolve, reject) => {
    const url = URL.createObjectURL(file);
    const img = new Image();
    img.onload = () => {
      const max = 640;
      const scale = Math.min(1, max / Math.max(img.width, img.height));
      const canvas = document.createElement("canvas");
      canvas.width = Math.max(1, Math.round(img.width * scale));
      canvas.height = Math.max(1, Math.round(img.height * scale));
      const ctx = canvas.getContext("2d");
      if (!ctx) {
        URL.revokeObjectURL(url);
        reject(new Error("canvas unavailable"));
        return;
      }
      ctx.fillStyle = "#ffffff";
      ctx.fillRect(0, 0, canvas.width, canvas.height);
      ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
      URL.revokeObjectURL(url);
      resolve(canvas.toDataURL("image/jpeg", 0.86));
    };
    img.onerror = () => {
      URL.revokeObjectURL(url);
      reject(new Error("无法读取这张图片（HEIC 等格式请先导出为 JPG/PNG）"));
    };
    img.src = url;
  });

const GIFT_PRESETS: { label: string; title: string; message: string; signature: string }[] = [
  {
    label: "致挚友",
    title: "致 挚友",
    message: "愿这块安静的小屏，像一面只属于你的展墙：\n挂上灵感，也替你守望每一件作品完成的时刻。",
    signature: "你的朋友",
  },
  {
    label: "送极客朋友",
    title: "致最棒的创造者",
    message: "愿这方安静的电子墨水小屏，\n陪你写下灵感，也替你守望每一个 Agent 完成的瞬间。",
    signature: "From Your Friend · 2026",
  },
  {
    label: "新年 / 生日",
    title: "桌搭新伙伴已就位",
    message: "代码跑得飞快，\n灵感永不枯竭。\n每次抬头看它，都是刚刚好的节奏。",
    signature: "祝你每天顺心 · 2026",
  },
  {
    label: "极简效率",
    title: "Stay Focused",
    message: "少一点弹窗打扰，\n多一点安静心流。\n任务完成时，它会轻声叫你回来。",
    signature: "ZECTRIX NOTE4",
  },
];

export default function App() {
  const [snap, setSnap] = useState<AppSnapshot | null>(null);
  const [hooks, setHooks] = useState<HookStatusReport | null>(null);
  const [themeThumbs, setThemeThumbs] = useState<Record<string, string>>({});
  const [tab, setTab] = useState<MainTab>("guide");
  const [studioSubTab, setStudioSubTab] = useState<StudioSubTab>("gallery");
  const [galleryItems, setGalleryItems] = useState<GalleryItemView[]>([]);
  const [selectedGalleryId, setSelectedGalleryId] = useState<string | null>(null);
  const [galleryFit, setGalleryFit] = useState<GalleryFit>("contain");
  const [galleryTone, setGalleryTone] = useState<GalleryTone>("document");
  const [galleryFrame, setGalleryFrame] = useState<GalleryFrame>("borderless");
  const [galleryCaption, setGalleryCaption] = useState("");
  const [galleryPreviewError, setGalleryPreviewError] = useState(false);
  const [galleryPreviewB64, setGalleryPreviewB64] = useState<string | null>(null);
  const [isDraggingFile, setIsDraggingFile] = useState(false);
  const [ipDraft, setIpDraft] = useState("");
  const [bleIdDraft, setBleIdDraft] = useState("");
  const [blePinDraft, setBlePinDraft] = useState("");
  const [usbPortDraft, setUsbPortDraft] = useState("");
  const [discoveredDirect, setDiscoveredDirect] = useState<DirectDiscoveredDevice[]>([]);
  const [scanningDirect, setScanningDirect] = useState(false);
  const [modeDraft, setModeDraft] = useState<ConnectionMode>("active");
  const [giftDraft, setGiftDraft] = useState<GiftCardConfig>({
    title: "致 挚友",
    message: "愿这块安静的小屏，像一面只属于你的展墙：\n挂上灵感，也替你守望每一件作品完成的时刻。",
    signature: "你的朋友",
    frame: "exhibition",
    photo_base64: null,
  });
  const [demoSelected, setDemoSelected] = useState("live");
  const [giftPreviewError, setGiftPreviewError] = useState(false);
  const [giftPreviewB64, setGiftPreviewB64] = useState<string | null>(null);
  const [giftThumbs, setGiftThumbs] = useState<Record<string, string>>({});
  const [showMoreThemes, setShowMoreThemes] = useState(false);
  const [installingAgy, setInstallingAgy] = useState(false);
  const [agyError, setAgyError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [savingImageFormat, setSavingImageFormat] = useState(false);
  const [toast, setToast] = useState<string | null>(null);

  const showToast = (msg: string) => {
    setToast(msg);
    window.setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), 2800);
  };

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    (async () => {
      try {
        const [s, h, thumbs, gal] = await Promise.all([
          invoke<AppSnapshot>("get_snapshot"),
          invoke<HookStatusReport>("inspect_hooks_cmd"),
          invoke<Record<string, string>>("get_theme_thumbnails"),
          invoke<GalleryItemView[]>("list_gallery_cmd"),
        ]);
        setSnap(s);
        setIpDraft(s.settings.device_ip);
        setBleIdDraft(s.settings.ble_device_id ?? "");
        setBlePinDraft(s.settings.ble_pairing_pin ?? "");
        setUsbPortDraft(s.settings.usb_port ?? "");
        setModeDraft(s.settings.connection_mode);
        setGiftDraft(s.settings.gift_card);
        setHooks(h);
        setThemeThumbs(thumbs);
        setGalleryItems(gal);
        const initialId = s.settings.gallery?.active_item_id ?? gal[0]?.id ?? null;
        if (initialId) {
          const found = gal.find((it) => it.id === initialId) ?? gal[0];
          if (found) {
            setSelectedGalleryId(found.id);
            setGalleryFit(found.fit);
            setGalleryTone(found.tone);
            setGalleryFrame(found.frame);
            setGalleryCaption(found.caption);
          }
        }
      } catch (e) {
        console.error(e);
      }
      unlisten = await listen<AppSnapshot>("state-updated", (event) => {
        setSnap(event.payload);
      });
    })();

    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "q") {
        e.preventDefault();
        void invoke("quit_app");
      }
    };
    window.addEventListener("keydown", onKeyDown);

    return () => {
      window.removeEventListener("keydown", onKeyDown);
      if (unlisten) unlisten();
    };
  }, []);

  const imageFormat = snap?.settings.image_format;

  // Live 400x300 preview on the left NOTE4 bezel whenever user is editing the Gift Card sub-tab!
  useEffect(() => {
    setGiftPreviewError(false);
    setGiftPreviewB64(null);
    if (tab !== "gift" || studioSubTab !== "gift") {
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      try {
        const b64 = await invoke<string>("preview_gift_card", { giftCard: giftDraft });
        if (!cancelled) setGiftPreviewB64(b64);
      } catch (e) {
        if (!cancelled) setGiftPreviewError(true);
        console.error("Gift card live preview failed:", e);
      }
    }, 140);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [tab, studioSubTab, giftDraft, imageFormat]);

  // Live 400x300 preview for the selected Gallery photo/diagram!
  useEffect(() => {
    setGalleryPreviewError(false);
    setGalleryPreviewB64(null);
    if (tab !== "gift" || studioSubTab !== "gallery" || !selectedGalleryId) {
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      try {
        const b64 = await invoke<string>("preview_gallery_item_cmd", {
          id: selectedGalleryId,
          fit: galleryFit,
          tone: galleryTone,
          frame: galleryFrame,
          caption: galleryCaption,
        });
        if (!cancelled) setGalleryPreviewB64(b64);
      } catch (e) {
        if (!cancelled) setGalleryPreviewError(true);
        console.error("Gallery live preview failed:", e);
      }
    }, 120);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [tab, studioSubTab, selectedGalleryId, galleryFit, galleryTone, galleryFrame, galleryCaption, imageFormat]);

  // Global Cmd+V clipboard image paste whenever user is in Gallery sub-tab
  useEffect(() => {
    if (tab !== "gift" || studioSubTab !== "gallery") return;
    const onPaste = async (e: ClipboardEvent) => {
      const items = e.clipboardData?.items;
      if (!items) return;
      for (const item of Array.from(items)) {
        if (item.type.startsWith("image/")) {
          const file = item.getAsFile();
          if (file) {
            e.preventDefault();
            await ingestGalleryFiles([file], true);
            return;
          }
        }
      }
    };
    window.addEventListener("paste", onPaste);
    return () => window.removeEventListener("paste", onPaste);
  }, [tab, studioSubTab, galleryFit, galleryTone, galleryFrame]);

  // Real rendered thumbnails for every gift-card design, using the current wording/photo.
  useEffect(() => {
    if (tab !== "gift" || studioSubTab !== "gift") return;
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      try {
        const thumbs = await invoke<Record<string, string>>("get_gift_card_thumbnails", {
          giftCard: giftDraft,
        });
        if (!cancelled) setGiftThumbs(thumbs);
      } catch (e) {
        console.error("Gift card thumbnails failed:", e);
      }
    }, 600);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [
    tab,
    studioSubTab,
    giftDraft.title,
    giftDraft.message,
    giftDraft.signature,
    giftDraft.photo_base64,
  ]);

  const updateSettings = async (patch: Partial<Settings>, msg?: string) => {
    if (!snap) return;
    const next: Settings = { ...snap.settings, ...patch };
    try {
      const updated = await invoke<AppSnapshot>("save_settings", { settings: next });
      setSnap(updated);
      if (msg) showToast(msg);
    } catch (e) {
      showToast(`保存失败：${String(e)}`);
    }
  };

  const handleConnect = async () => {
    setBusy(true);
    try {
      const updated = await invoke<AppSnapshot>("connect_device", {
        ip: ipDraft,
        mode: modeDraft,
      });
      setSnap(updated);
      showToast(
        modeDraft === "passive"
          ? "已开启 UDP 32343 省电监听，请在 NOTE4 上点击「连接管理端」"
          : "已发起握手连接，请观察 NOTE4 画面变化"
      );
    } catch (e) {
      showToast(`连接失败：${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleScanDirect = async () => {
    setScanningDirect(true);
    try {
      const list = await invoke<DirectDiscoveredDevice[]>("scan_direct_devices", {
        durationMs: 2800,
      });
      setDiscoveredDirect(list);
      if (list.length === 0) {
        showToast("未扫描到 NOTE4-Link 设备，请确认已刷入自研固件并开机或插上 USB-C 线");
      } else {
        showToast(`发现 ${list.length} 个直连设备，点击下方卡片快速选中`);
      }
    } catch (e) {
      showToast(`扫描失败：${String(e)}`);
    } finally {
      setScanningDirect(false);
    }
  };

  const handleConnectDirect = async (targetMode: ConnectionMode) => {
    setBusy(true);
    try {
      const updated = await invoke<AppSnapshot>("connect_direct_device", {
        mode: targetMode,
        bleDeviceId: bleIdDraft || null,
        blePairingPin: blePinDraft || null,
        usbPort: usbPortDraft || null,
      });
      setSnap(updated);
      showToast(
        targetMode === "usb_direct"
          ? "正在通过 USB-C 极速直连 NOTE4-Link…"
          : targetMode === "ble_direct"
            ? "正在通过蓝牙 5.0 连接 NOTE4-Link…"
            : "已启动智能直连（优先 USB-C，拔线自动回落蓝牙 5.0）"
      );
    } catch (e) {
      showToast(`直连失败：${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleSwitchOtaSlot = async () => {
    setBusy(true);
    try {
      const updated = await invoke<AppSnapshot>("switch_device_ota_slot");
      setSnap(updated);
      showToast("已下发双系统切换指令，NOTE4 正在重启切回原厂 3.7.5 系统");
    } catch (e) {
      showToast(`切回原厂失败：${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleDisconnect = async () => {
    setBusy(true);
    try {
      const updated = await invoke<AppSnapshot>("disconnect_device");
      setSnap(updated);
      showToast("已优雅断开，NOTE4 已体面退回原厂界面");
    } finally {
      setBusy(false);
    }
  };

  const handleInstallHooks = async () => {
    setBusy(true);
    try {
      const report = await invoke<HookStatusReport>("install_hooks_cmd");
      setHooks(report);
      showToast("已自动生成 .bak 备份并安全接入本机 AI 工具");
    } catch (e) {
      showToast(`配置失败：${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleUninstallHooks = async () => {
    setBusy(true);
    try {
      const report = await invoke<HookStatusReport>("uninstall_hooks_cmd");
      setHooks(report);
      showToast("已清理伴侣 Hooks 并完整还原原有配置");
    } catch (e) {
      showToast(`清理失败：${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleInstallAgyCli = async () => {
    setInstallingAgy(true);
    setAgyError(null);
    try {
      const report = await invoke<HookStatusReport>("install_antigravity_cli");
      setHooks(report);
      showToast("官方 agy CLI 安装成功！现在点「打开登录窗口」即可点亮 Gemini 额度");
    } catch (e) {
      const msg = String(e);
      setAgyError(msg);
      showToast("安装未完成，请查看下方提示或复制命令手动安装");
    } finally {
      setInstallingAgy(false);
    }
  };

  const handleLaunchAgyLogin = async () => {
    setAgyError(null);
    try {
      await invoke("launch_antigravity_login");
      showToast("已弹出登录窗口，登录完成后输入 /exit 退出，再回来点「刷新检测」");
    } catch (e) {
      setAgyError(String(e));
    }
  };

  const handleTestChime = async (kind: "done" | "waiting") => {
    try {
      const res = await invoke<{ played_on_device: boolean; wav_base64: string }>("test_chime", {
        kind,
      });
      // Always play on Mac speakers when NOTE4 is not connected (and give clear feedback either way)
      if (!res.played_on_device && res.wav_base64) {
        const audio = new Audio(`data:audio/wav;base64,${res.wav_base64}`);
        audio.volume = Math.max(0.05, Math.min(1, (snap?.settings.sound_volume ?? 75) / 100));
        await audio.play();
        showToast(
          kind === "done"
            ? "已通过 Mac 扬声器试听「完成三和弦」（连接 NOTE4 后将由小屏喇叭播报）"
            : "已通过 Mac 扬声器试听「待确认双音」（连接 NOTE4 后将由小屏喇叭播报）"
        );
      } else {
        showToast(
          kind === "done"
            ? "已发送「完成三和弦」至 NOTE4 内置喇叭播放"
            : "已发送「待确认双音」至 NOTE4 内置喇叭播放"
        );
      }
    } catch (e) {
      showToast(`试听失败：${String(e)}`);
    }
  };

  const handleRefreshAndCheckGemini = async () => {
    setBusy(true);
    setAgyError(null);
    try {
      const [updated, h] = await Promise.all([
        invoke<AppSnapshot>("refresh_now"),
        invoke<HookStatusReport>("inspect_hooks_cmd"),
      ]);
      setSnap(updated);
      setHooks(h);
      const agyQ = updated.quotas.find((q) => q.id === "antigravity");
      if (agyQ?.active && agyQ.primary) {
        showToast(`太棒了！已成功读取 Gemini 剩余额度 ${Math.round(agyQ.primary.remaining_percent)}%`);
      } else {
        showToast("暂未读到 Gemini 额度：请确认已在 agy 窗口中完成 Google 账号登录");
      }
    } finally {
      setBusy(false);
    }
  };

  const handleSetDemo = async (scenario: string) => {
    setDemoSelected(scenario);
    try {
      const updated = await invoke<AppSnapshot>("set_demo_scenario", { scenario });
      setSnap(updated);
    } catch (e) {
      showToast(String(e));
    }
  };

  const handleSetPage = async (page: PageKind) => {
    const updated = await invoke<AppSnapshot>("set_page", { page });
    setSnap(updated);
  };

  const handleCyclePage = async (direction: number) => {
    const updated = await invoke<AppSnapshot>("cycle_page", { direction });
    setSnap(updated);
  };

  const handleCycleTheme = async (direction: number) => {
    const updated = await invoke<AppSnapshot>("cycle_theme", { direction });
    setSnap(updated);
    const label =
      THEME_OPTIONS.find((t) => t.id === updated.settings.theme)?.title ?? updated.settings.theme;
    showToast(`已切换墨水屏风格：${label}`);
  };

  const handleConfirmKey = async () => {
    const updated = await invoke<AppSnapshot>("press_confirm");
    setSnap(updated);
    if (updated.current_page === "gallery") {
      const activeId = updated.settings.gallery?.active_item_id;
      const found = galleryItems.find((it) => it.id === activeId);
      if (found) selectGalleryItem(found);
      showToast("正面确认键：已切换到下一张画廊图片");
    } else {
      showToast("正面确认键：已刷新额度并标记已完成为已读");
    }
  };

  const handleStepGallery = async (direction: number) => {
    setBusy(true);
    try {
      const updated = await invoke<AppSnapshot>("step_gallery_item_cmd", { direction });
      setSnap(updated);
      const activeId = updated.settings.gallery?.active_item_id;
      const found = galleryItems.find((it) => it.id === activeId);
      if (found) selectGalleryItem(found);
      showToast(direction > 0 ? "已切换并推送下一张图片" : "已切换并推送上一张图片");
    } catch (e) {
      showToast(`切图失败：${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const selectGalleryItem = (item: GalleryItemView) => {
    setSelectedGalleryId(item.id);
    setGalleryFit(item.fit);
    setGalleryTone(item.tone);
    setGalleryFrame(item.frame);
    setGalleryCaption(item.caption);
  };

  const ingestGalleryFiles = async (files: File[], isPaste = false) => {
    const valid = files.filter((f) => f.type.startsWith("image/"));
    if (valid.length === 0) {
      showToast("请拖入或粘贴 PNG / JPG / WebP 图片");
      return;
    }
    setBusy(true);
    try {
      let lastRes: { item: GalleryItemView; items: GalleryItemView[]; snapshot: AppSnapshot } | null =
        null;
      for (const file of valid) {
        const dataUrl = await shrinkPhoto(file);
        const cleanTitle = isPaste
          ? "剪贴板贴图"
          : file.name.replace(/\.[^/.]+$/, "").slice(0, 24);
        // Pasted screenshots default to Contain + Document sharpening; uploaded photos keep current settings
        const fitToUse: GalleryFit = isPaste ? "contain" : galleryFit;
        const toneToUse: GalleryTone = isPaste ? "document" : galleryTone;
        lastRes = await invoke<{
          item: GalleryItemView;
          items: GalleryItemView[];
          snapshot: AppSnapshot;
        }>("add_gallery_item_cmd", {
          imageBase64: dataUrl,
          title: cleanTitle || null,
          caption: null,
          fit: fitToUse,
          tone: toneToUse,
          frame: galleryFrame,
          pushNow: false,
        });
      }
      if (lastRes) {
        setGalleryItems(lastRes.items);
        setSnap(lastRes.snapshot);
        selectGalleryItem(lastRes.item);
        showToast(
          isPaste
            ? "已从剪贴板粘贴入库！左侧实时预览，满意可一键推上 NOTE4"
            : `已添加 ${valid.length} 张图片到画廊`
        );
      }
    } catch (e) {
      showToast(`添加图片失败：${String(e instanceof Error ? e.message : e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handlePushGalleryItem = async () => {
    if (!selectedGalleryId) return;
    setBusy(true);
    try {
      const updated = await invoke<AppSnapshot>("push_gallery_item_cmd", {
        id: selectedGalleryId,
        title: null,
        caption: galleryCaption,
        fit: galleryFit,
        tone: galleryTone,
        frame: galleryFrame,
      });
      setSnap(updated);
      const refreshed = await invoke<GalleryItemView[]>("list_gallery_cmd");
      setGalleryItems(refreshed);
      showToast("已将当前图片推到 NOTE4 小屏！");
    } catch (e) {
      showToast(`推屏失败：${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleDeleteGalleryItem = async (id: string, e: React.MouseEvent) => {
    e.stopPropagation();
    try {
      const res = await invoke<{ items: GalleryItemView[]; snapshot: AppSnapshot }>(
        "delete_gallery_item_cmd",
        { id }
      );
      setGalleryItems(res.items);
      setSnap(res.snapshot);
      if (selectedGalleryId === id) {
        if (res.items[0]) {
          selectGalleryItem(res.items[0]);
        } else {
          setSelectedGalleryId(null);
          setGalleryPreviewB64(null);
        }
      }
      showToast("已从图片库移除");
    } catch (err) {
      showToast(`删除失败：${String(err)}`);
    }
  };

  const handlePushGiftCard = async () => {
    setBusy(true);
    try {
      const updated = await invoke<AppSnapshot>("push_gift_card", { giftCard: giftDraft });
      setSnap(updated);
      showToast("开箱贺卡已渲染并推送！NOTE4 断电后画面依然保留");
    } catch (e) {
      showToast(`推送失败：${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handlePhotoUpload = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const input = e.target;
    const file = input.files?.[0];
    input.value = ""; // allow re-picking the same file
    if (!file) return;
    try {
      const dataUrl = await shrinkPhoto(file);
      setGiftDraft((prev) => ({ ...prev, photo_base64: dataUrl }));
    } catch (err) {
      showToast(String(err instanceof Error ? err.message : err));
    }
  };

  const statusText = (s: string) => {
    switch (s) {
      case "connected":
        return "已连接 NOTE4";
      case "listening":
        return "省电监听中 (UDP 32343)";
      case "connecting":
        return "正在握手连接…";
      case "reconnecting":
        return "自动重连等待中…";
      case "error":
        return "连接异常";
      default:
        return "尚未连接设备";
    }
  };

  if (!snap) {
    return (
      <div className="app-shell" style={{ alignItems: "center", justifyContent: "center" }}>
        <span style={{ color: "var(--ink-muted)" }}>正在唤醒 NOTE4 墨水屏渲染引擎…</span>
      </div>
    );
  }

  const step1Done =
    snap.device.status === "connected" || snap.device.status === "listening";
  const step2Done = Boolean(
    hooks &&
      (hooks.codex_hook_configured ||
        hooks.antigravity_hook_configured ||
        hooks.claude_hook_configured ||
        snap.settings.codex_auto_follow)
  );
  const step3Done = snap.settings.onboarding_completed;
  const completedSteps = [step1Done, step2Done, step3Done].filter(Boolean).length;
  const agyQuota = snap.quotas.find((q) => q.id === "antigravity");
  const showAgyAssistant = Boolean(!agyQuota?.active);

  const renderAgyAssistant = () => {
    if (!hooks || !showAgyAssistant) return null;
    return (
      <div className="agy-assistant">
        <div className="agy-assistant-header">
          <span className="agy-assistant-title">
            <Sparkles size={13} color="var(--accent)" />
            点亮 Gemini / Antigravity 剩余额度（2 步免敲命令）
          </span>
          <button
            className="btn btn-ghost"
            style={{ padding: "3px 8px", fontSize: 11 }}
            onClick={() => {
              navigator.clipboard?.writeText(
                "curl -fsSL https://antigravity.google/cli/install.sh | bash && agy"
              );
              showToast("已复制安装与登录命令到剪贴板");
            }}
          >
            <Copy size={11} />
            复制命令
          </button>
        </div>
        <p className="agy-assistant-desc">
          Antigravity 桌面端把额度加密在内部，无法直接读取。安装一下 Google 官方小工具（
          <strong>agy CLI</strong>）并登录同一个账号，即可零 Token 消耗实时读取{" "}
          <strong>Gemini</strong> 与 <strong>Claude/GPT</strong> 剩余额度。
        </p>

        <div className="agy-steps">
          <div className="agy-step-row">
            <div className="agy-step-info">
              <span className="agy-step-name">第 1 步 · 安装 Google 官方 agy CLI</span>
              <span className="agy-step-sub">
                {hooks.antigravity_cli_installed
                  ? `已就绪 (${hooks.antigravity_cli_path})`
                  : "一键自动下载安装，无需手动打开终端"}
              </span>
            </div>
            <div className="agy-step-actions">
              {hooks.antigravity_cli_installed ? (
                <span className="badge badge-ok">✓ 已安装</span>
              ) : (
                <button
                  className="btn btn-accent"
                  onClick={handleInstallAgyCli}
                  disabled={installingAgy}
                >
                  <Download size={12} />
                  {installingAgy ? "正在安装…" : "一键安装 agy"}
                </button>
              )}
            </div>
          </div>

          <div className="agy-step-row">
            <div className="agy-step-info">
              <span className="agy-step-name">第 2 步 · 登录同一个 Google 账号并刷新</span>
              <span className="agy-step-sub">
                在弹出的窗口完成授权后输入 /exit 关闭，再点右侧「刷新检测」
              </span>
            </div>
            <div className="agy-step-actions">
              <button
                className="btn"
                onClick={handleLaunchAgyLogin}
                disabled={!hooks.antigravity_cli_installed || installingAgy}
              >
                <Terminal size={12} />
                打开登录窗口
              </button>
              <button
                className="btn btn-primary"
                onClick={handleRefreshAndCheckGemini}
                disabled={busy || !hooks.antigravity_cli_installed}
              >
                <RefreshCw size={12} />
                刷新检测
              </button>
            </div>
          </div>
        </div>

        {agyError && <div className="error-banner">{agyError}</div>}
      </div>
    );
  };

  const renderThemeCard = (opt: (typeof THEME_OPTIONS)[number]) => {
    const isActive = snap.settings.theme === opt.id;
    const thumb = themeThumbs[opt.id];
    return (
      <button
        key={opt.id}
        className={`theme-card ${isActive ? "active" : ""}`}
        onClick={() => updateSettings({ theme: opt.id }, `已切换为「${opt.title}」`)}
      >
        <div className="theme-thumb">
          {thumb && <img src={`data:image/png;base64,${thumb}`} alt={opt.title} />}
        </div>
        <div className="theme-meta">
          <div className="theme-name-row">
            <span className="theme-name">{opt.title}</span>
            {isActive && <span className="theme-active-tag">使用中</span>}
          </div>
          <span className="theme-desc">{opt.sub}</span>
        </div>
      </button>
    );
  };

  const renderThemeGallery = () => {
    const featured = THEME_OPTIONS.slice(0, FEATURED_THEME_COUNT);
    const more = THEME_OPTIONS.slice(FEATURED_THEME_COUNT);
    // Keep the active theme visible even when it lives in the "more" section.
    const activeInMore = more.some((t) => t.id === snap.settings.theme);
    const expanded = showMoreThemes || activeInMore;
    return (
      <>
        <div className="theme-gallery">{featured.map(renderThemeCard)}</div>
        {expanded && <div className="theme-gallery">{more.map(renderThemeCard)}</div>}
        {more.length > 0 && !activeInMore && (
          <button className="btn btn-ghost theme-more-btn" onClick={() => setShowMoreThemes((v) => !v)}>
            {showMoreThemes ? "收起" : `展示更多（${more.length} 套）`}
          </button>
        )}
      </>
    );
  };

  const isDirectEdition = snap.edition === "direct";
  const isDirectModeSelected =
    modeDraft === "auto_direct" || modeDraft === "ble_direct" || modeDraft === "usb_direct";

  return (
    <div className="app-shell">
      {/* Top macOS Titlebar */}
      <header className="titlebar">
        <div className="titlebar-brand">
          <span className={`brand-dot ${snap.device.status}`} />
          <span className="titlebar-title">
            {isDirectEdition ? "NOTE4 AI 伴侣 Direct" : "NOTE4 AI 桌搭伴侣"}
          </span>
          <span className="titlebar-pill">400×300</span>
          {isDirectEdition && (
            <span className="titlebar-pill titlebar-pill-direct">BLE · USB · 双系统</span>
          )}
        </div>

        <div className="titlebar-right">
          <nav className="titlebar-tabs">
            <button
              className={`tab-btn ${tab === "guide" ? "active" : ""}`}
              onClick={() => setTab("guide")}
            >
              <Wrench size={13} />
              上手与连接
            </button>
            <button
              className={`tab-btn ${tab === "appearance" ? "active" : ""}`}
              onClick={() => setTab("appearance")}
            >
              <Palette size={13} />
              风格与偏好
            </button>
            <button
              className={`tab-btn ${tab === "gift" ? "active" : ""}`}
              onClick={() => setTab("gift")}
            >
              <Images size={13} />
              画廊与贺卡
            </button>
            {isDirectEdition && (
              <button
                className={`tab-btn ${tab === "firmware" ? "active" : ""}`}
                onClick={() => setTab("firmware")}
              >
                <Cpu size={13} />
                固件与刷机
              </button>
            )}
            <button
              className={`tab-btn ${tab === "help" ? "active" : ""}`}
              onClick={() => setTab("help")}
            >
              <BookOpen size={13} />
              使用贴士
            </button>
          </nav>

          <button
            className="icon-btn"
            title="彻底退出 NOTE4 AI 伴侣 (⌘Q)"
            onClick={() => invoke("quit_app")}
          >
            <Power size={12} />
            退出
          </button>
        </div>
      </header>

      <main className="workspace">
        {/* LEFT COLUMN: Realistic Physical NOTE4 Mockup + Interactive Key Teaching */}
        <aside className="hardware-stage">
          <div className="device-wrapper">
            <div className="note4-body">
              <div className="note4-bezel">
                <div className="note4-screen">
                  {(() => {
                    const editingGift = tab === "gift" && studioSubTab === "gift";
                    const editingGallery = tab === "gift" && studioSubTab === "gallery" && selectedGalleryId;
                    const activePreview = editingGift
                      ? giftPreviewB64
                      : editingGallery
                        ? galleryPreviewB64
                        : snap.preview_png_base64;
                    const previewFailed = editingGift ? giftPreviewError : editingGallery && galleryPreviewError;
                    if (previewFailed) return <span role="status">无法生成预览</span>;
                    if (!activePreview && (editingGift || editingGallery)) {
                      return <span role="status">正在生成预览…</span>;
                    }
                    return activePreview ? (
                      <img
                        src={`data:image/png;base64,${activePreview}`}
                        alt="NOTE4 400x300 实时墨水屏预览"
                      />
                    ) : null;
                  })()}
                </div>
              </div>

              <div className="note4-chin">
                <span className="note4-speaker" aria-hidden="true" />
                <span className="note4-led" aria-hidden="true" />
                <button
                  className="note4-confirm-btn"
                  title="正面圆键：短按刷新额度并标记已读"
                  aria-label="正面圆键"
                  onClick={handleConfirmKey}
                />
              </div>
              <span className="note4-usb" aria-hidden="true" />

              {/* Physical side keys on the right edge, lower half (as on the real device) */}
              <div className="side-keys">
                <button
                  className="side-key-btn"
                  title="侧边上键：短按上一页 / 长按切换风格"
                  aria-label="侧边上键"
                  onClick={() => handleCyclePage(-1)}
                >
                  <ChevronUp size={10} />
                </button>
                <button
                  className="side-key-btn"
                  title="侧边下键：短按下一页 / 长按切换风格"
                  aria-label="侧边下键"
                  onClick={() => handleCyclePage(1)}
                >
                  <ChevronDown size={10} />
                </button>
              </div>
            </div>
          </div>

          {/* Quick Page & Style Controls */}
          <div className="stage-toolbar">
            <div className="page-pills">
              {(
                [
                  ["overview", "总览"],
                  ["timeline", "记录"],
                  ["quota_detail", "额度"],
                  ...(snap.gallery_count > 0 ? ([["gallery", "画廊"]] as [PageKind, string][]) : []),
                ] as [PageKind, string][]
              ).map(([p, label]) => (
                <button
                  key={p}
                  className={`pill-btn ${snap.current_page === p ? "active" : ""}`}
                  onClick={() => handleSetPage(p)}
                >
                  {label}
                </button>
              ))}
            </div>
            <button
              className="icon-btn"
              title="立即刷新额度与画面"
              onClick={async () => {
                const updated = await invoke<AppSnapshot>("refresh_now");
                setSnap(updated);
                showToast("已刷新最新额度与屏幕");
              }}
            >
              <RefreshCw size={12} />
              刷新
            </button>
          </div>

          {/* Interactive Hardware Button Cheat Strip */}
          <div className="key-guide-strip">
            <button
              className="key-guide-cell"
              onClick={() => handleCyclePage(1)}
              title="点击体验：相当于短按 NOTE4 侧边键"
            >
              <span className="key-guide-k">侧键 · 短按</span>
              <span className="key-guide-v">
                {snap.gallery_count > 0 ? "切换 4 个页面" : "切换 3 个页面"}
              </span>
            </button>
            <button
              className="key-guide-cell"
              onClick={() => handleCycleTheme(1)}
              title="点击体验：相当于长按 NOTE4 侧边键"
            >
              <span className="key-guide-k">侧键 · 长按</span>
              <span className="key-guide-v">切换 12 套精选风格</span>
            </button>
            <button
              className="key-guide-cell"
              onClick={handleConfirmKey}
              title="点击体验：相当于短按 NOTE4 正面圆键"
            >
              <span className="key-guide-k">正面 · 圆键</span>
              <span className="key-guide-v">
                {snap.current_page === "gallery" ? "画廊下一张" : "刷新 / 标已读"}
              </span>
            </button>
          </div>

          {/* Live Telemetry */}
          <div className="telemetry-strip">
            <div className="telemetry-row">
              <span style={{ fontWeight: 600 }}>{statusText(snap.device.status)}</span>
              <span className="telemetry-mono">
                {snap.device.address ?? (snap.settings.device_ip || "未填写 IP")}
              </span>
            </div>
            <div className="telemetry-row" style={{ color: "var(--ink-muted)" }}>
              <span style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
                <Battery size={12} />
                {snap.device.battery_percent != null
                  ? `${snap.device.battery_percent}%${snap.device.charging ? " 充电中" : ""}`
                  : "电量待同步"}
              </span>
              <span style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
                {snap.device.transport === "ble" ? (
                  <Bluetooth size={12} />
                ) : snap.device.transport === "usb" ? (
                  <Usb size={12} />
                ) : (
                  <Wifi size={12} />
                )}
                {snap.device.transport === "usb"
                  ? "USB-C 直连"
                  : snap.device.transport === "ble"
                    ? snap.device.wifi_rssi_dbm != null
                      ? `BLE ${snap.device.wifi_rssi_dbm} dBm`
                      : "BLE 5.0"
                    : snap.device.wifi_rssi_dbm != null
                      ? `${snap.device.wifi_rssi_dbm} dBm`
                      : "-- dBm"}
              </span>
              <span className="telemetry-mono">Hook :{snap.hook_port}</span>
            </div>
            {snap.device.last_error && (
              <div className="error-banner">{snap.device.last_error}</div>
            )}
          </div>

          {/* Interactive Demo Previewer */}
          <div className="demo-box">
            <div className="demo-title">
              <span style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
                <Sparkles size={12} />
                无真机效果预览器（所见即所得 400×300）
              </span>
            </div>
            <div className="demo-chips">
              {[
                ["live", "真实数据"],
                ["working_2", "工作中 · 2平台"],
                ["done_3", "已完成 · 3平台"],
                ["waiting_1", "待确认 · 1平台"],
                ["zen_0", "无额度 · 纯时钟"],
                ["multi_working", "双 Agent 并行"],
              ].map(([id, label]) => (
                <button
                  key={id}
                  className={`chip ${demoSelected === id ? "active" : ""}`}
                  onClick={() => handleSetDemo(id)}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>
        </aside>

        {/* RIGHT COLUMN: 4 Curated Tabs */}
        <section className="panel-scroll">
          {tab === "guide" && (
            <>
              {/* Friendly Unboxing Welcome Banner */}
              <div className="welcome-banner">
                <div className="welcome-copy">
                  <span className="welcome-kicker">WELCOME TO NOTE4 DESK COMPANION</span>
                  <div className="welcome-title">3 步点亮你的专属 AI 桌搭小屏</div>
                  <div className="welcome-sub">
                    {isDirectEdition
                      ? "完整包含原厂 Wi-Fi 模式，额外支持自研固件 BLE 5.0 蓝牙 / USB-C 直连（免公司 802.1X Wi-Fi 认证）与双系统一键切换。"
                      : "零命令行、不改原厂固件。平时静默驻留顶部菜单栏，写代码抬头一眼看清 Agent 进度与 AI 剩余额度。"}
                  </div>
                </div>
                <div className="progress-ring-box">
                  <div className="progress-num">{completedSteps}/3</div>
                  <div className="progress-lbl">已完成步骤</div>
                </div>
              </div>

              {/* Step 1: Device Pairing */}
              <div className="card">
                <div className="card-header">
                  <div className="card-title">
                    <span className={`step-badge ${step1Done ? "done" : ""}`}>
                      {step1Done ? "✓ STEP 1" : "STEP 1"}
                    </span>
                    连上你的 ZECTRIX NOTE4
                  </div>
                  <div style={{ display: "flex", gap: 6 }}>
                    {isDirectEdition &&
                      snap.device.status === "connected" &&
                      snap.device.dual_boot_available && (
                        <button className="btn" onClick={handleSwitchOtaSlot} disabled={busy}>
                          <RotateCcw size={12} />
                          切回原厂 3.7.5
                        </button>
                      )}
                    {(snap.device.status === "connected" ||
                      snap.device.status === "listening") && (
                      <button className="btn" onClick={handleDisconnect} disabled={busy}>
                        断开连接
                      </button>
                    )}
                  </div>
                </div>

                {isDirectEdition && (
                  <div className="segmented" style={{ marginBottom: 10 }}>
                    <button
                      className={`option-tile ${isDirectModeSelected ? "active" : ""}`}
                      onClick={() => {
                        if (!isDirectModeSelected) setModeDraft("auto_direct");
                      }}
                    >
                      <span className="option-tile-title">
                        <Bluetooth size={12} style={{ verticalAlign: "-2px", marginRight: 4 }} />
                        蓝牙 5.0 / USB-C 直连（公司免 Wi-Fi）
                      </span>
                      <span className="option-tile-sub">搭配自研 note4-link 固件，绕开企业证书准入</span>
                    </button>
                    <button
                      className={`option-tile ${!isDirectModeSelected ? "active" : ""}`}
                      onClick={() => {
                        if (isDirectModeSelected) setModeDraft("active");
                      }}
                    >
                      <span className="option-tile-title">
                        <Wifi size={12} style={{ verticalAlign: "-2px", marginRight: 4 }} />
                        原厂 Wi-Fi 局域网（兼容原厂 3.7.5）
                      </span>
                      <span className="option-tile-sub">回家或原厂系统下照常使用局域网直推</span>
                    </button>
                  </div>
                )}

                {isDirectEdition && isDirectModeSelected ? (
                  <>
                    <div className="callout-tip">
                      <strong>公司桌面推荐：</strong> 先在顶部{" "}
                      <button
                        className="inline-link-btn"
                        onClick={() => setTab("firmware")}
                      >
                        「固件与刷机」
                      </button>{" "}
                      备份原厂 16 MB 固件并写入 <code>note4-link</code>（支持双系统共存）。开机后查看屏幕上的 6 位配对码即可秒连。
                    </div>

                    <div className="demo-chips" style={{ marginBottom: 10 }}>
                      {(
                        [
                          ["auto_direct", "智能直连（优先 USB-C，拔线切蓝牙）"],
                          ["ble_direct", "仅蓝牙 BLE 5.0"],
                          ["usb_direct", "仅 USB-C 有线"],
                        ] as [ConnectionMode, string][]
                      ).map(([id, label]) => (
                        <button
                          key={id}
                          className={`chip ${modeDraft === id ? "active" : ""}`}
                          onClick={() => setModeDraft(id)}
                        >
                          {label}
                        </button>
                      ))}
                      <button
                        className="btn btn-ghost"
                        style={{ padding: "3px 9px", fontSize: 11 }}
                        onClick={handleScanDirect}
                        disabled={scanningDirect || busy}
                      >
                        <RefreshCw size={11} />
                        {scanningDirect ? "扫描中…" : "扫描附近设备"}
                      </button>
                    </div>

                    {discoveredDirect.length > 0 && (
                      <div className="demo-chips" style={{ marginBottom: 10 }}>
                        {discoveredDirect.map((d) => (
                          <button
                            key={`${d.transport}-${d.id}`}
                            className={`chip ${
                              (d.transport === "ble" && bleIdDraft === d.id) ||
                              (d.transport === "usb" && usbPortDraft === d.address)
                                ? "active"
                                : ""
                            }`}
                            onClick={() => {
                              if (d.transport === "ble") {
                                setBleIdDraft(d.id);
                                if (modeDraft === "usb_direct") setModeDraft("ble_direct");
                              } else {
                                setUsbPortDraft(d.address);
                                if (modeDraft === "ble_direct") setModeDraft("usb_direct");
                              }
                            }}
                          >
                            {d.transport === "usb" ? "USB-C" : "BLE"} · {d.name}
                            {d.rssi != null ? ` (${d.rssi} dBm)` : ""}
                          </button>
                        ))}
                      </div>
                    )}

                    <div className="field-row">
                      {modeDraft !== "usb_direct" && (
                        <input
                          className="input"
                          style={{ maxWidth: 160 }}
                          placeholder="6 位屏幕配对码"
                          maxLength={6}
                          value={blePinDraft}
                          onChange={(e) => setBlePinDraft(e.target.value)}
                        />
                      )}
                      <input
                        className="input"
                        placeholder={
                          modeDraft === "usb_direct"
                            ? "USB-C 串口（留空自动识别 /dev/cu.usbmodem*）"
                            : "蓝牙设备名或 UUID（留空自动发现 NOTE4-Link）"
                        }
                        value={modeDraft === "usb_direct" ? usbPortDraft : bleIdDraft}
                        onChange={(e) =>
                          modeDraft === "usb_direct"
                            ? setUsbPortDraft(e.target.value)
                            : setBleIdDraft(e.target.value)
                        }
                      />
                      <button
                        className="btn btn-accent"
                        onClick={() => handleConnectDirect(modeDraft)}
                        disabled={busy}
                      >
                        <Zap size={13} />
                        连接 NOTE4-Link
                      </button>
                    </div>
                  </>
                ) : (
                  <>
                    <div className="callout-tip">
                      <strong>怎么找设备 IP？</strong> 让 NOTE4 和 Mac 连同一个 Wi-Fi，在 NOTE4 上进入{" "}
                      <strong>「设置 → 网络同步」</strong>，右上角即可看到局域网 IP（插电桌搭建议顺手打开「联网保持」）。
                    </div>

                    <div className="segmented">
                      <button
                        className={`option-tile ${modeDraft === "active" ? "active" : ""}`}
                        onClick={() => setModeDraft("active")}
                      >
                        <span className="option-tile-title">插电常驻 · 主动连接（推荐首次）</span>
                        <span className="option-tile-sub">握手一次后设备自动记住这台 Mac</span>
                      </button>
                      <button
                        className={`option-tile ${modeDraft === "passive" ? "active" : ""}`}
                        onClick={() => setModeDraft("passive")}
                      >
                        <span className="option-tile-title">无线省电 · 被动监听</span>
                        <span className="option-tile-sub">需要时在 NOTE4 点「连接管理端」秒连</span>
                      </button>
                    </div>

                    <div className="field-row">
                      <input
                        className="input"
                        placeholder="输入 NOTE4 局域网 IP（例如 192.168.1.108）"
                        value={ipDraft}
                        onChange={(e) => setIpDraft(e.target.value)}
                        disabled={modeDraft === "passive"}
                      />
                      <button
                        className="btn btn-accent"
                        onClick={handleConnect}
                        disabled={busy || (modeDraft === "active" && !ipDraft.trim())}
                      >
                        <Zap size={13} />
                        {modeDraft === "passive" ? "开启省电监听" : "测试连接并握手"}
                      </button>
                    </div>
                  </>
                )}
              </div>

              {/* Step 2: One-Click Hooks */}
              <div className="card">
                <div className="card-header">
                  <div className="card-title">
                    <span className={`step-badge ${step2Done ? "done" : ""}`}>
                      {step2Done ? "✓ STEP 2" : "STEP 2"}
                    </span>
                    一键接通本机 AI 助手
                  </div>
                  <div style={{ display: "flex", gap: 6 }}>
                    <button
                      className="btn btn-ghost"
                      onClick={handleUninstallHooks}
                      disabled={busy}
                    >
                      <RotateCcw size={12} />
                      一键还原
                    </button>
                    <button
                      className="btn btn-primary"
                      onClick={handleInstallHooks}
                      disabled={busy}
                    >
                      一键安全配置
                    </button>
                  </div>
                </div>
                <p className="card-desc">
                  写入前会自动生成 <code>.bak</code> 原始备份，无损合并且绝不破坏原有配置。<strong>没安装或未登录的平台会自动在墨水屏上隐藏</strong>，让画面永远干净饱满。
                </p>

                {hooks && (
                  <div className="status-list">
                    <div className="status-item">
                      <div className="status-meta">
                        <span className="status-name">Codex</span>
                        <span className="status-reason">
                          {hooks.codex_installed
                            ? "已检测到本机环境（支持零配置会话自动跟随 + Hooks）"
                            : "本机未安装，墨水屏自动隐藏"}
                        </span>
                      </div>
                      <span
                        className={`badge ${
                          hooks.codex_hook_configured || snap.settings.codex_auto_follow
                            ? "badge-ok"
                            : "badge-muted"
                        }`}
                      >
                        {hooks.codex_hook_configured
                          ? "Hook 已接入"
                          : hooks.codex_installed && snap.settings.codex_auto_follow
                          ? "自动跟随中"
                          : "未安装"}
                      </span>
                    </div>

                    <div className="status-item">
                      <div className="status-meta">
                        <span className="status-name">Antigravity (Gemini)</span>
                        <span className="status-reason">
                          {agyQuota?.active && agyQuota.primary
                            ? `已接通 Gemini 实时额度（剩余 ${Math.round(agyQuota.primary.remaining_percent)}%）`
                            : hooks.antigravity_installed
                            ? "已检测到桌面端，完成下方 2 步引导即可自动显示 Gemini 额度"
                            : "本机未安装，墨水屏自动隐藏"}
                        </span>
                      </div>
                      <span
                        className={`badge ${
                          agyQuota?.active
                            ? "badge-ok"
                            : hooks.antigravity_hook_configured
                            ? "badge-ok"
                            : "badge-muted"
                        }`}
                      >
                        {agyQuota?.active && agyQuota.primary
                          ? `Gemini 剩 ${Math.round(agyQuota.primary.remaining_percent)}%`
                          : hooks.antigravity_hook_configured
                          ? "状态已接入"
                          : hooks.antigravity_installed
                          ? "待点亮额度"
                          : "未安装"}
                      </span>
                    </div>

                    {renderAgyAssistant()}

                    <div className="status-item">
                      <div className="status-meta">
                        <span className="status-name">Cindy</span>
                        <span className="status-reason">
                          {hooks.cindy_installed
                            ? "已检测到本机 Cindy（零配置只读跟随工作状态、最新消息与实时额度）"
                            : "本机未安装，墨水屏自动隐藏"}
                        </span>
                      </div>
                      <span
                        className={`badge ${
                          hooks.cindy_installed && snap.settings.cindy_auto_follow
                            ? "badge-ok"
                            : "badge-muted"
                        }`}
                      >
                        {(() => {
                          const cindyQ = snap.quotas.find((q) => q.id === "cindy");
                          if (cindyQ?.active && cindyQ.primary) {
                            return `实时跟随 · 剩 ${Math.round(cindyQ.primary.remaining_percent)}%`;
                          }
                          return hooks.cindy_installed && snap.settings.cindy_auto_follow
                            ? "自动跟随中"
                            : "未安装";
                        })()}
                      </span>
                    </div>

                    <div className="status-item">
                      <div className="status-meta">
                        <span className="status-name">Claude Code</span>
                        <span className="status-reason">
                          {hooks.claude_installed
                            ? "已检测到 ~/.claude/settings.json（保留原有 statusLine）"
                            : "本机未安装，墨水屏自动隐藏"}
                        </span>
                      </div>
                      <span
                        className={`badge ${
                          hooks.claude_hook_configured && hooks.claude_statusline_configured
                            ? "badge-ok"
                            : "badge-muted"
                        }`}
                      >
                        {hooks.claude_hook_configured
                          ? "Hook + 额度已接入"
                          : hooks.claude_installed
                          ? "点右上角一键接入"
                          : "未安装"}
                      </span>
                    </div>
                  </div>
                )}
              </div>

              {/* Step 3: Pick Visual Style Right in Onboarding */}
              <div className="card">
                <div className="card-header">
                  <div className="card-title">
                    <span className={`step-badge ${step3Done ? "done" : ""}`}>
                      {step3Done ? "✓ STEP 3" : "STEP 3"}
                    </span>
                    挑一套最顺眼的墨水屏风格
                  </div>
                  {!step3Done && (
                    <button
                      className="btn btn-primary"
                      onClick={() =>
                        updateSettings(
                          { onboarding_completed: true },
                          "引导完成！随时可在顶部菜单栏或启动台唤起主界面"
                        )
                      }
                    >
                      <Check size={13} />
                      完成上手
                    </button>
                  )}
                </div>
                <p className="card-desc">
                  点击下方任意卡片立刻切换——以后也可以直接<strong>长按 NOTE4 侧边键</strong>，或在<strong>顶部菜单栏</strong>随手换皮肤！
                </p>
                {renderThemeGallery()}
              </div>
            </>
          )}

          {tab === "appearance" && (
            <>
              <div className="card">
                <div className="card-header">
                  <div className="card-title">墨水屏审美画廊（实时同步硬件）</div>
                  <button className="btn" onClick={() => handleCycleTheme(1)}>
                    轮换下一套
                  </button>
                </div>
                <p className="card-desc">
                  所有风格均针对 4.2 英寸反射式电子墨水屏的对比度与线性灰阶精心排版。软件点选、顶部菜单栏、NOTE4 侧边键长按三端实时联动。
                </p>
                {renderThemeGallery()}

                <div className="toggle-row" style={{ marginTop: 4 }}>
                  <div className="toggle-label">
                    <span className="toggle-title">电子墨水灰阶深度</span>
                    <span className="toggle-sub">
                      推荐 Gray16（层次最细腻，固件 3.7.5 默认快刷）
                    </span>
                  </div>
                  <div className="page-pills">
                    {(["gray16", "gray4", "mono"] as EInkImageFormat[]).map((fmt) => (
                      <button
                        key={fmt}
                        className={`pill-btn ${
                          snap.settings.image_format === fmt ? "active" : ""
                        }`}
                        disabled={savingImageFormat}
                        onClick={async () => {
                          if (fmt === imageFormat) return;
                          setSavingImageFormat(true);
                          try {
                            await updateSettings({ image_format: fmt });
                          } finally {
                            setSavingImageFormat(false);
                          }
                        }}
                      >
                        {fmt.toUpperCase()}
                      </button>
                    ))}
                  </div>
                </div>
              </div>

              <div className="card">
                <div className="card-header">
                  <div className="card-title">微动效与后台习惯</div>
                </div>

                <div className="toggle-row">
                  <div className="toggle-label">
                    <span className="toggle-title">Working 低频微动效（2.8 秒节奏）</span>
                    <span className="toggle-sub">
                      仅在 Agent 干活时驱动小机器人敲键盘与轨道脉动；待机零刷新省电
                    </span>
                  </div>
                  <button
                    className={`switch ${snap.settings.animation_enabled ? "on" : ""}`}
                    onClick={() =>
                      updateSettings({ animation_enabled: !snap.settings.animation_enabled })
                    }
                  />
                </div>

                <div className="toggle-row">
                  <div className="toggle-label">
                    <span className="toggle-title">本机 Codex 自动跟随</span>
                    <span className="toggle-sub">
                      无需额外配置，自动感知 Codex 任务开始、等你确认与完成时刻
                    </span>
                  </div>
                  <button
                    className={`switch ${snap.settings.codex_auto_follow ? "on" : ""}`}
                    onClick={() =>
                      updateSettings({ codex_auto_follow: !snap.settings.codex_auto_follow })
                    }
                  />
                </div>

                <div className="toggle-row">
                  <div className="toggle-label">
                    <span className="toggle-title">本机 Cindy 自动跟随（状态 + 最新消息）</span>
                    <span className="toggle-sub">
                      只读同步 Cindy 活跃任务状态、子任务进度与最新回复摘要到小屏
                    </span>
                  </div>
                  <button
                    className={`switch ${snap.settings.cindy_auto_follow ? "on" : ""}`}
                    onClick={() =>
                      updateSettings({ cindy_auto_follow: !snap.settings.cindy_auto_follow })
                    }
                  />
                </div>

                <div className="toggle-row">
                  <div className="toggle-label">
                    <span className="toggle-title">macOS 开机自动启动</span>
                    <span className="toggle-sub">开机后安静驻留顶部菜单栏，不打扰桌面</span>
                  </div>
                  <button
                    className={`switch ${snap.settings.launch_at_login ? "on" : ""}`}
                    onClick={() =>
                      updateSettings({ launch_at_login: !snap.settings.launch_at_login })
                    }
                  />
                </div>
              </div>

              <div className="card">
                <div className="card-header">
                  <div className="card-title">
                    <Volume2 size={14} />
                    任务完成轻柔提示音
                  </div>
                  <div style={{ display: "flex", gap: 6 }}>
                    <button className="btn" onClick={() => handleTestChime("done")}>
                      试听完成三和弦
                    </button>
                    <button className="btn" onClick={() => handleTestChime("waiting")}>
                      试听待确认双音
                    </button>
                  </div>
                </div>

                <div className="toggle-row">
                  <div className="toggle-label">
                    <span className="toggle-title">启用 NOTE4 内置喇叭提示音</span>
                    <span className="toggle-sub">任务完成或等你审批时轻声提醒抬头</span>
                  </div>
                  <button
                    className={`switch ${snap.settings.sound_enabled ? "on" : ""}`}
                    onClick={() => updateSettings({ sound_enabled: !snap.settings.sound_enabled })}
                  />
                </div>

                <div className="slider-row">
                  <span style={{ fontSize: 11.5, color: "var(--ink-soft)", width: 64 }}>
                    提示音量
                  </span>
                  <input
                    className="range-slider"
                    type="range"
                    min={10}
                    max={100}
                    value={snap.settings.sound_volume}
                    onChange={(e) =>
                      updateSettings({ sound_volume: Number(e.target.value) })
                    }
                  />
                  <span className="telemetry-mono" style={{ width: 34, textAlign: "right" }}>
                    {snap.settings.sound_volume}%
                  </span>
                </div>

                <div className="toggle-row">
                  <div className="toggle-label">
                    <span className="toggle-title">
                      夜间免打扰（{snap.settings.dnd_start_hour}:00 – {snap.settings.dnd_end_hour}
                      :00）
                    </span>
                    <span className="toggle-sub">免打扰时段只静默刷新屏幕，不播放声音</span>
                  </div>
                  <button
                    className={`switch ${snap.settings.dnd_enabled ? "on" : ""}`}
                    onClick={() => updateSettings({ dnd_enabled: !snap.settings.dnd_enabled })}
                  />
                </div>
              </div>

              <div className="card">
                <div className="card-header">
                  <div className="card-title">
                    AI 平台额度实时状态（当前显示 {snap.active_quota_count} 项）
                  </div>
                </div>
                <div className="status-list">
                  {snap.quotas.map((q) => {
                    const key = q.id as keyof Settings["provider_visibility"];
                    const enabled = snap.settings.provider_visibility[key] ?? true;
                    return (
                      <React.Fragment key={q.id}>
                        <div className="status-item">
                          <div className="status-meta">
                            <span className="status-name">
                              {q.name} {q.plan ? `· ${q.plan}` : ""}
                            </span>
                            <span className="status-reason">{q.status_reason}</span>
                          </div>
                          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                            <span className={`badge ${q.active ? "badge-ok" : "badge-muted"}`}>
                              {q.active && q.primary
                                ? `剩 ${Math.round(q.primary.remaining_percent)}%`
                                : "自动隐藏"}
                            </span>
                            <button
                              className={`switch ${enabled ? "on" : ""}`}
                              title="手动开关该平台显示"
                              onClick={() =>
                                updateSettings({
                                  provider_visibility: {
                                    ...snap.settings.provider_visibility,
                                    [key]: !enabled,
                                  },
                                })
                              }
                            />
                          </div>
                        </div>
                        {q.id === "antigravity" && !q.active && renderAgyAssistant()}
                      </React.Fragment>
                    );
                  })}
                </div>
              </div>
            </>
          )}

          {tab === "gift" && (
            <>
              <div className="subtab-bar">
                <button
                  className={`subtab-btn ${studioSubTab === "gallery" ? "active" : ""}`}
                  onClick={() => setStudioSubTab("gallery")}
                >
                  <Images size={13} />
                  图片库 &amp; ⌘V 极速贴图
                  {galleryItems.length > 0 && (
                    <span className="badge badge-muted" style={{ padding: "1px 6px", fontSize: 10 }}>
                      {galleryItems.length}
                    </span>
                  )}
                </button>
                <button
                  className={`subtab-btn ${studioSubTab === "gift" ? "active" : ""}`}
                  onClick={() => setStudioSubTab("gift")}
                >
                  <Gift size={13} />
                  开箱贺卡（12 款）
                </button>
              </div>

              {studioSubTab === "gallery" && (
                <>
                  {/* Card 1: Drag & Drop + Cmd+V Instant Paste */}
                  <div className="card">
                    <div className="card-header">
                      <div className="card-title">
                        <ImagePlus size={15} />
                        极速贴图 &amp; 照片画廊
                      </div>
                      <label className="btn btn-primary" style={{ cursor: "pointer" }}>
                        <ImagePlus size={12} />
                        批量添加图片
                        <input
                          type="file"
                          multiple
                          accept="image/png,image/jpeg,image/webp"
                          style={{ display: "none" }}
                          onChange={async (e) => {
                            const files = Array.from(e.target.files ?? []);
                            e.target.value = "";
                            if (files.length > 0) await ingestGalleryFiles(files, false);
                          }}
                        />
                      </label>
                    </div>

                    <div
                      className={`paste-dropzone ${isDraggingFile ? "dragging" : ""}`}
                      onDragOver={(e) => {
                        e.preventDefault();
                        setIsDraggingFile(true);
                      }}
                      onDragLeave={() => setIsDraggingFile(false)}
                      onDrop={async (e) => {
                        e.preventDefault();
                        setIsDraggingFile(false);
                        const files = Array.from(e.dataTransfer.files ?? []);
                        if (files.length > 0) await ingestGalleryFiles(files, false);
                      }}
                    >
                      <span className="paste-dropzone-title">
                        <Sparkles size={14} color="var(--accent)" />
                        直接按 <span className="kbd">⌘V</span> 粘贴截图 / 架构图，或拖拽图片到这里
                      </span>
                      <span className="paste-dropzone-sub">
                        系统截图、Mermaid 架构图、备忘清单、摄影照片皆可入库。粘贴截图自动启用「完整不裁切 + 文档锐化」，左侧即刻 400×300 墨水屏实时预览。
                      </span>
                    </div>
                  </div>

                  {/* Card 2: Selected Image E-Ink Studio Controls */}
                  {selectedGalleryId && (
                    <div className="card">
                      <div className="card-header">
                        <div className="card-title">单图墨水屏精修与推屏</div>
                        <div style={{ display: "flex", gap: 6 }}>
                          {galleryItems.length > 1 && (
                            <>
                              <button
                                className="btn"
                                onClick={() => handleStepGallery(-1)}
                                disabled={busy}
                                title="上一张并推屏"
                              >
                                上一张
                              </button>
                              <button
                                className="btn"
                                onClick={() => handleStepGallery(1)}
                                disabled={busy}
                                title="下一张并推屏"
                              >
                                下一张
                              </button>
                            </>
                          )}
                          <button
                            className="btn btn-accent"
                            onClick={handlePushGalleryItem}
                            disabled={busy}
                          >
                            <Zap size={13} />
                            推到 NOTE4 小屏
                          </button>
                        </div>
                      </div>

                      <div className="segmented">
                        <button
                          className={`option-tile ${galleryFit === "contain" ? "active" : ""}`}
                          onClick={() => setGalleryFit("contain")}
                        >
                          <span className="option-tile-title">完整适配 · 不裁切</span>
                          <span className="option-tile-sub">适合架构图、代码截图与白板笔记</span>
                        </button>
                        <button
                          className={`option-tile ${galleryFit === "cover" ? "active" : ""}`}
                          onClick={() => setGalleryFit("cover")}
                        >
                          <span className="option-tile-title">铺满画框 · 居中裁切</span>
                          <span className="option-tile-sub">适合人像、风景与海报摄影照片</span>
                        </button>
                      </div>

                      <div className="segmented">
                        <button
                          className={`option-tile ${galleryTone === "document" ? "active" : ""}`}
                          onClick={() => setGalleryTone("document")}
                        >
                          <span className="option-tile-title">文档 / 架构图锐化</span>
                          <span className="option-tile-sub">提亮纸底、加深线条与文字对比度</span>
                        </button>
                        <button
                          className={`option-tile ${galleryTone === "photo" ? "active" : ""}`}
                          onClick={() => setGalleryTone("photo")}
                        >
                          <span className="option-tile-title">照片 16 灰阶纸感</span>
                          <span className="option-tile-sub">柔和胶片 S 曲线，保留细腻暗部层次</span>
                        </button>
                      </div>

                      <div className="segmented-3">
                        {(
                          [
                            ["borderless", "无边框满屏", "最大化展示面积"],
                            ["gallery_mat", "美术馆白边", "画廊留白 + 衬线展签"],
                            ["polaroid", "拍立得相框", "复古相纸 + 手写注脚"],
                          ] as [GalleryFrame, string, string][]
                        ).map(([fId, fTitle, fSub]) => (
                          <button
                            key={fId}
                            className={`option-tile ${galleryFrame === fId ? "active" : ""}`}
                            onClick={() => setGalleryFrame(fId)}
                          >
                            <span className="option-tile-title">{fTitle}</span>
                            <span className="option-tile-sub">{fSub}</span>
                          </button>
                        ))}
                      </div>

                      {galleryFrame !== "borderless" && (
                        <div className="field-row">
                          <input
                            className="input"
                            placeholder="可选：在相框底部留一句短注脚（如「微服务拓扑 v2 · 2026」）"
                            value={galleryCaption}
                            onChange={(e) => setGalleryCaption(e.target.value)}
                          />
                        </div>
                      )}
                    </div>
                  )}

                  {/* Card 3: Local Photo Wall Grid */}
                  <div className="card">
                    <div className="card-header">
                      <div className="card-title">
                        我的图片库（{galleryItems.length} 张）
                      </div>
                      {galleryItems.length > 0 && (
                        <span style={{ fontSize: 11, color: "var(--ink-muted)" }}>
                          点选预览 · NOTE4 处于画廊页时按正面圆键切下一张
                        </span>
                      )}
                    </div>

                    {galleryItems.length === 0 ? (
                      <p className="card-desc">
                        画廊还是空的——现在复制任意一张架构图或喜欢的照片，在这里按{" "}
                        <span className="kbd">⌘V</span> 试试看！
                      </p>
                    ) : (
                      <div className="gallery-grid">
                        {galleryItems.map((item) => {
                          const isSelected = selectedGalleryId === item.id;
                          const isLiveOnDevice =
                            snap.current_page === "gallery" &&
                            snap.settings.gallery?.active_item_id === item.id;
                          return (
                            <div
                              key={item.id}
                              role="button"
                              tabIndex={0}
                              className={`gallery-tile ${isSelected ? "selected" : ""}`}
                              onClick={() => selectGalleryItem(item)}
                              onKeyDown={(e) => {
                                if (e.key === "Enter" || e.key === " ") {
                                  e.preventDefault();
                                  selectGalleryItem(item);
                                }
                              }}
                            >
                              {isLiveOnDevice && (
                                <span className="gallery-live-pill">屏幕上</span>
                              )}
                              <div className="gallery-tile-thumb">
                                <img
                                  src={`data:image/jpeg;base64,${item.thumb_base64}`}
                                  alt={item.title}
                                />
                              </div>
                              <div className="gallery-tile-footer">
                                <span className="gallery-tile-name" title={item.title}>
                                  {item.title}
                                </span>
                                <button
                                  className="gallery-tile-del"
                                  title="从图片库移除"
                                  onClick={(e) => handleDeleteGalleryItem(item.id, e)}
                                >
                                  <Trash2 size={12} />
                                </button>
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    )}
                  </div>

                  {/* Card 4: Slideshow & Smart Agent Yield */}
                  <div className="card">
                    <div className="card-header">
                      <div className="card-title">电子相框轮播 &amp; 智能让路</div>
                    </div>

                    <div className="toggle-row">
                      <div className="toggle-label">
                        <span className="toggle-title">Agent 工作时自动切回状态页（智能让路）</span>
                        <span className="toggle-sub">
                          画廊展示期间，一旦 Codex / Antigravity / Claude 开始干活或完成任务，自动切回 AI 看板提醒你
                        </span>
                      </div>
                      <button
                        className={`switch ${snap.settings.gallery?.yield_to_agent ? "on" : ""}`}
                        onClick={() =>
                          updateSettings({
                            gallery: {
                              ...snap.settings.gallery,
                              yield_to_agent: !snap.settings.gallery?.yield_to_agent,
                            },
                          })
                        }
                      />
                    </div>

                    <div className="toggle-row">
                      <div className="toggle-label">
                        <span className="toggle-title">停留在画廊页时定时自动换图</span>
                        <span className="toggle-sub">
                          低频静态刷新保护墨水屏与电池，把 NOTE4 变成桌边艺术相框
                        </span>
                      </div>
                      <button
                        className={`switch ${snap.settings.gallery?.slideshow_enabled ? "on" : ""}`}
                        onClick={() =>
                          updateSettings({
                            gallery: {
                              ...snap.settings.gallery,
                              slideshow_enabled: !snap.settings.gallery?.slideshow_enabled,
                            },
                          })
                        }
                      />
                    </div>

                    {snap.settings.gallery?.slideshow_enabled && (
                      <div className="toggle-row">
                        <span style={{ fontSize: 12, color: "var(--ink-soft)" }}>自动轮播间隔</span>
                        <div className="page-pills">
                          {[5, 15, 30, 60].map((mins) => (
                            <button
                              key={mins}
                              className={`pill-btn ${
                                snap.settings.gallery?.slideshow_interval_mins === mins
                                  ? "active"
                                  : ""
                              }`}
                              onClick={() =>
                                updateSettings({
                                  gallery: {
                                    ...snap.settings.gallery,
                                    slideshow_interval_mins: mins,
                                  },
                                })
                              }
                            >
                              {mins} 分钟
                            </button>
                          ))}
                        </div>
                      </div>
                    )}
                  </div>
                </>
              )}

              {studioSubTab === "gift" && (
                <div className="card">
                  <div className="card-header">
                    <div className="card-title">
                      <Gift size={15} />
                      送礼彩蛋 · 定制开箱电子墨水贺卡
                    </div>
                    <button className="btn btn-accent" onClick={handlePushGiftCard} disabled={busy}>
                      <Sparkles size={13} />
                      生成并推到 NOTE4
                    </button>
                  </div>
                  <p className="card-desc">
                    利用电子墨水屏「断电依然常显」的浪漫特性：送出前写好祝福或贴一张照片推到小屏上，朋友拆箱第一眼就能看到你的心意。
                  </p>

                  <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                    <span style={{ fontSize: 11.5, color: "var(--ink-muted)" }}>一键灵感文案：</span>
                    {GIFT_PRESETS.map((p) => (
                      <button
                        key={p.label}
                        className="chip"
                        onClick={() =>
                          setGiftDraft((prev) => ({
                            ...prev,
                            title: p.title,
                            message: p.message,
                            signature: p.signature,
                          }))
                        }
                      >
                        {p.label}
                      </button>
                    ))}
                  </div>

                  <div className="gift-frame-grid">
                    {FRAME_OPTIONS.map((f) => (
                      <button
                        key={f.id}
                        className={`gift-frame-card ${giftDraft.frame === f.id ? "active" : ""}`}
                        onClick={() => setGiftDraft((prev) => ({ ...prev, frame: f.id }))}
                      >
                        <div className="gift-frame-thumb">
                          {giftThumbs[f.id] && (
                            <img src={`data:image/png;base64,${giftThumbs[f.id]}`} alt={f.title} />
                          )}
                        </div>
                        <span className="option-tile-title">{f.title}</span>
                        <span className="option-tile-sub">{f.sub}</span>
                      </button>
                    ))}
                  </div>

                  <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                    <label style={{ fontSize: 11.5, fontWeight: 600 }}>祝福标题</label>
                    <input
                      className="input"
                      value={giftDraft.title}
                      onChange={(e) => setGiftDraft((p) => ({ ...p, title: e.target.value }))}
                    />

                    <label style={{ fontSize: 11.5, fontWeight: 600 }}>祝福正文（支持换行）</label>
                    <textarea
                      className="textarea"
                      value={giftDraft.message}
                      onChange={(e) => setGiftDraft((p) => ({ ...p, message: e.target.value }))}
                    />

                    <label style={{ fontSize: 11.5, fontWeight: 600 }}>落款署名</label>
                    <input
                      className="input"
                      value={giftDraft.signature}
                      onChange={(e) => setGiftDraft((p) => ({ ...p, signature: e.target.value }))}
                    />

                    <div className="toggle-row" style={{ marginTop: 4 }}>
                      <div className="toggle-label">
                        <span className="toggle-title">可选：附带一张拍立得风格照片</span>
                        <span className="toggle-sub">
                          {FRAME_OPTIONS.find((f) => f.id === giftDraft.frame)?.photo === false
                            ? "当前款式不显示照片，换一款即可"
                            : "自动压缩并转为 16 灰阶细腻纸感渲染"}
                        </span>
                      </div>
                      <div style={{ display: "flex", gap: 6 }}>
                        <label className="btn" style={{ cursor: "pointer" }}>
                          选择图片
                          <input
                            type="file"
                            accept="image/png,image/jpeg,image/webp"
                            style={{ display: "none" }}
                            onChange={handlePhotoUpload}
                          />
                        </label>
                        {giftDraft.photo_base64 && (
                          <button
                            className="btn btn-ghost"
                            onClick={() => setGiftDraft((p) => ({ ...p, photo_base64: null }))}
                          >
                            移除照片
                          </button>
                        )}
                      </div>
                    </div>
                  </div>
                </div>
              )}
            </>
          )}

          {tab === "help" && (
            <>
              <div className="card">
                <div className="card-header">
                  <div className="card-title">NOTE4 实体按键速查</div>
                </div>
                <div className="faq-grid">
                  <div className="faq-item">
                    <span className="faq-q">侧边上 / 下键 · 短按</span>
                    <span className="faq-a">
                      循环切换主要页面：<strong>① 综合总览</strong> → <strong>② Agent 任务时间线</strong> →{" "}
                      <strong>③ 额度重置详情</strong>（图片库有图时自动加入 <strong>④ 照片画廊</strong>）。
                    </span>
                  </div>
                  <div className="faq-item">
                    <span className="faq-q">侧边上 / 下键 · 长按</span>
                    <span className="faq-a">
                      直接在硬件上循环切换 12 套精选墨水屏风格：<strong>瑞士极简</strong> → <strong>博朗仪表</strong> → <strong>和风纸墨</strong> → <strong>锁屏</strong> → <strong>杂志锁屏</strong> → <strong>便签</strong> → <strong>实时活动</strong> → <strong>噜噜</strong> → <strong>豆姐</strong> → <strong>奶牛猫团子</strong> → <strong>佛系水豚</strong> → <strong>像素宠物机</strong>，Mac 软件端同步更新。
                    </span>
                  </div>
                  <div className="faq-item">
                    <span className="faq-q">正面圆形确认键 · 短按</span>
                    <span className="faq-a">
                      在 AI 看板页立即拉取最新额度并标记「已完成」为已读；<strong>处于照片画廊页时，按一下直接切换下一张图片</strong>。
                    </span>
                  </div>
                  <div className="faq-item">
                    <span className="faq-q">合盖休眠 / 退出伴侣</span>
                    <span className="faq-a">
                      软件会自动优雅释放连接，NOTE4 立刻体面切回原厂时钟和待办界面，绝不卡死。
                    </span>
                  </div>
                </div>
              </div>

              <div className="card">
                <div className="card-header">
                  <div className="card-title">朋友上手常见问题</div>
                </div>
                <div className="faq-grid">
                  <div className="faq-item">
                    <span className="faq-q">窗口关掉后去哪找？怎么退出？</span>
                    <span className="faq-a">
                      平时它隐藏在<strong>顶部菜单栏的小图标</strong>里（不占底部 Dock）。点击顶部小图标、或从<strong>启动台 / Spotlight</strong>再点一次应用就能打开主界面；点顶部菜单栏或右上角「退出」/ 按 <code>⌘Q</code> 即可彻底退出。
                    </span>
                  </div>
                  <div className="faq-item">
                    <span className="faq-q">为什么只显示了 1 个 AI 平台？</span>
                    <span className="faq-a">
                      这是刻意设计的「自动藏拙」机制：未安装、未登录或暂无有效额度数据的平台会自动隐藏，剩下的卡片自动拉伸填满，绝不出现空白报错框。
                    </span>
                  </div>
                  <div className="faq-item">
                    <span className="faq-q">不插电无线使用怎么最省电？</span>
                    <span className="faq-a">
                      先用「主动连接」握手一次让 NOTE4 记住 Mac，然后切换为「被动省电监听」并在 NOTE4 上关闭「联网保持」。以后工作前在 NOTE4 点一次「连接管理端」即可秒连。
                    </span>
                  </div>
                  <div className="faq-item">
                    <span className="faq-q">如何显示 Gemini / Antigravity 额度？</span>
                    <span className="faq-a">
                      在 <strong>「上手与连接 → STEP 2」</strong> 中，应用会自动弹出专属 2 步引导卡片：点「一键安装 agy」再点「打开登录窗口」完成 Google 授权，刷新即可同时显示 Gemini 与 Claude/GPT 组额度。
                    </span>
                  </div>
                  <div className="faq-item">
                    <span className="faq-q">如何把架构图或照片快速贴到小屏？</span>
                    <span className="faq-a">
                      切到顶部 <strong>「画廊与贺卡」</strong>，直接按 <code>⌘V</code> 粘贴截图或拖入照片即可入库并实时预览；支持「文档锐化」和「美术馆 / 拍立得」相框，开启「智能让路」后，Agent 一干活会自动切回提醒你。
                    </span>
                  </div>
                  <div className="faq-item">
                    <span className="faq-q">会不会弄乱我电脑上的 AI 配置？</span>
                    <span className="faq-a">
                      不会。每次「一键安全配置」都会先生成 <code>.bak</code> 原始备份，采用无损合并写入；随时点击「一键还原」即可清理干净。
                    </span>
                  </div>
                </div>
              </div>
            </>
          )}
          {isDirectEdition && tab === "firmware" && (
            <FirmwareToolbox onToast={showToast} />
          )}
        </section>
      </main>

      {/* Subtle Bottom Shortcut Strip */}
      <footer className="footer-bar">
        <span>
          <span className="kbd">⌘W</span> 收回顶部菜单栏 &nbsp;·&nbsp;{" "}
          <span className="kbd">⌘Q</span> 彻底退出 &nbsp;·&nbsp; 长按 NOTE4 侧键可直接换皮肤
        </span>
        <span>顶部菜单栏小图标 / 启动台随时唤起主界面</span>
      </footer>

      {toast && <div className="toast">{toast}</div>}
    </div>
  );
}
