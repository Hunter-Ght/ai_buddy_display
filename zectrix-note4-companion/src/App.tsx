import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  BookOpen,
  Check,
  Copy,
  Cpu,
  Download,
  Gift,
  ImagePlus,
  Images,
  Moon,
  Music,
  Palette,
  Play,
  Power,
  RefreshCw,
  RotateCcw,
  Sparkles,
  Square,
  Sun,
  Terminal,
  Trash2,
  Upload,
  Usb,
  Volume2,
  VolumeX,
  Wifi,
  WifiOff,
  Wrench,
  Zap,
} from "lucide-react";
import { Lx04Toolbox } from "./Lx04Toolbox";
import { PAGE_LABELS, ScenePreview, ScenePreviewHandle } from "./scene/ScenePreview";
import { BUDDY_OPTIONS, BuddyPicker } from "./BuddyPicker";
import type {
  AppSnapshot,
  Buddy,
  ConnectionMode,
  DisplayColorMode,
  EInkTheme,
  GalleryFit,
  GalleryFrame,
  GalleryItemView,
  GalleryTone,
  GiftCardConfig,
  GiftCardFrame,
  GiftMusicTrackInfo,
  HookStatusReport,
  Lx04UsbProbeReport,
  PageKind,
  PreparedCustomAudio,
  Settings,
} from "./types";

type MainTab = "guide" | "appearance" | "gift" | "toolbox" | "help";
type StudioSubTab = "gallery" | "gift";

const THEME_OPTIONS: { id: EInkTheme; title: string; en: string; sub: string; color?: boolean }[] = [
  {
    id: "focus_card",
    title: "焦点卡",
    en: "Focus Card",
    sub: "一张大卡讲清最要紧的事 · 伙伴住在卡上 · 等你/出错/完成都有专属动画",
    color: true,
  },
  {
    id: "lulu",
    title: "伙伴舞台",
    en: "Buddy Stage",
    sub: "伙伴全彩大图 + 气泡 + 额度条 · 上面选谁就是谁",
    color: true,
  },
  {
    id: "editorial_swiss",
    title: "瑞士极简杂志",
    en: "Editorial Swiss",
    sub: "800×480 满屏暖纸 · 瑞士朱红印章 + 精密刻度条",
    color: true,
  },
  {
    id: "braun_hardware",
    title: "博朗工业仪表",
    en: "Braun Hardware",
    sub: "800×480 迪特·拉姆斯美学 · 博朗橙 + 离散块状仪表",
    color: true,
  },
  {
    id: "paper_zen",
    title: "和风纸墨治愈",
    en: "Paper Zen",
    sub: "800×480 宣纸信笺 · 文楷标题 + 抹茶绿与朱砂印",
    color: true,
  },
  {
    id: "console_lanes",
    title: "控制台·泳道",
    en: "Console Lanes",
    sub: "深色终端风 · 每个任务一条泳道，谁在跑、谁在等你一眼看清",
    color: true,
  },
  {
    id: "console_roster",
    title: "控制台·名册",
    en: "Console Roster",
    sub: "深色终端风 · 四个 KPI + 任务清单 + 一行额度",
    color: true,
  },
  {
    id: "clean_lanes",
    title: "极简·泳道",
    en: "Clean Lanes",
    sub: "浅色产品风 · 白卡片轻阴影，时间轴看并行进度",
    color: true,
  },
  {
    id: "clean_roster",
    title: "极简·名册",
    en: "Clean Roster",
    sub: "浅色产品风 · KPI 卡片 + 状态标签清单",
    color: true,
  },
  {
    id: "tamagotchi",
    title: "像素宠物机",
    en: "Pocket Pet",
    sub: "奶油机身 + 复古橄榄绿掌机屏 · 像素红心 5 态萌宠",
    color: true,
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
    id: "terminal",
    title: "终端",
    en: "Terminal",
    sub: "htop 进程表 + [  OK  ] 启动日志 · 额度画成 [|||| ]",
  },
  {
    id: "receipt",
    title: "购物小票",
    en: "Receipt",
    sub: "任务是商品、额度是余额 · 完成盖章，确认要签字",
  },
  {
    id: "flap_board",
    title: "翻牌屏",
    en: "Flap Board",
    sub: "机场出发大屏 · 登机中 / 请确认 / 已到达 / 延误",
  },
  {
    id: "metro",
    title: "地铁线路",
    en: "Metro",
    sub: "出发 → 写代码 → 等你确认 → 完成 · 额度是换乘线",
  },
  {
    id: "weather",
    title: "天气预报",
    en: "Weather",
    sub: "完成是晴、出错是雷暴 · 额度做成天气预报卡",
  },
  {
    id: "glance",
    title: "远看",
    en: "Glance",
    sub: "两米外也看得清 · 一个大字 + 一个数字",
  },
  {
    id: "multi_session",
    title: "多会话",
    en: "Multi Session",
    sub: "多个 Agent 并行时 · 2–4 格控制室一屏看全",
  },
  {
    id: "daily_recap",
    title: "日终总结",
    en: "Daily Recap",
    sub: "今天完成几件、忙了多久 · 24 小时活跃热力图",
  },
  {
    id: "workbook",
    title: "作业本",
    en: "Workbook",
    sub: "田字格写状态 · 老师打勾、画叉、写评语",
  },
  {
    id: "ink_kanban",
    title: "纸墨·三栏看板",
    en: "Ink Kanban",
    sub: "并行任务分三栏：需要你 / 进行中 / 已完成，一眼知道该回去看哪个",
    color: true,
  },
  {
    id: "ink_lanes",
    title: "纸墨·泳道卷轴",
    en: "Ink Lanes",
    sub: "每个任务一条泳道，近 3 小时时间轴，谁和谁在同时跑一目了然",
    color: true,
  },
  {
    id: "ink_roster",
    title: "纸墨·印章名册",
    en: "Ink Roster",
    sub: "顶部四个大数字 + 印章清单 + 一行额度，信息最密",
    color: true,
  },
  {
    id: "ink_tiles",
    title: "纸墨·方格茶席",
    en: "Ink Tiles",
    sub: "六个大方格，隔着桌子也看得清哪个好了、哪个卡住",
    color: true,
  },
  {
    id: "couplet",
    title: "春联",
    en: "Couplet",
    sub: "随状态换对联与横批 · 完成时福字倒贴「福到了」",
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

/** Must match `EInkTheme::FEATURED_COUNT` on the Rust side (14 curated flagship themes). */
const FEATURED_THEME_COUNT = 14;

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
  { id: "red_envelope", title: "新春红包", sub: "红包封舌 + 福字封印 · 适合春节", photo: false },
  { id: "christmas", title: "圣诞树礼卡", sub: "满屏雪景彩灯松树 + 红丝带蝴蝶结署名吊牌（四季通用）", photo: true },
  { id: "minimal_stamp", title: "极简邮票信笺", sub: "双线框 + 复古邮票", photo: true },
  { id: "botanical_ink", title: "和风墨枝留白", sub: "手绘墨色枝叶 + 留白", photo: true },
  { id: "tech_blueprint", title: "博朗工业蓝图", sub: "设备铭牌 + 规格坐标", photo: true },
];

const shrinkPhoto = (file: File): Promise<string> =>
  new Promise((resolve, reject) => {
    const url = URL.createObjectURL(file);
    const img = new Image();
    img.onload = () => {
      const max = 960;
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
      resolve(canvas.toDataURL("image/jpeg", 0.88));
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
    message: "愿这块安静的小屏，像一扇只属于你的桌面之窗：\n挂上灵感，也替你守望每一件作品完成的时刻。",
    signature: "你的朋友",
  },
  {
    label: "送极客朋友",
    title: "致最棒的创造者",
    message: "插上电、连上家里 Wi-Fi，\n它就会安静守在桌边，替你盯着每一个 AI Agent 的进度。",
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
    signature: "XiaoAi LX04 Desk",
  },
  {
    label: "新春祝福",
    title: "新春快乐",
    message: "愿新的一年，代码一次跑通，\n需求不再反复，\n每次抬头，都是好消息。",
    signature: "给你拜年啦 · 2027",
  },
  {
    label: "圣诞快乐",
    title: "圣诞快乐",
    message: "今晚的小屏只亮一件事：\n祝你平安喜乐，\n新的一年灵感常在。",
    signature: "Merry Christmas · 2026",
  },
];

export default function App() {
  const [snap, setSnap] = useState<AppSnapshot | null>(null);
  const scenePreviewRef = useRef<ScenePreviewHandle>(null);
  /** The page the speaker and the preview share (last turned on either side). */
  const scenePageRef = useRef<string>("hero");
  const [scenePages, setScenePages] = useState<{ keys: string[]; current: string }>({
    keys: [],
    current: "hero",
  });
  const [previewOffline, setPreviewOffline] = useState(false);
  const [hooks, setHooks] = useState<HookStatusReport | null>(null);
  const [usbProbe, setUsbProbe] = useState<Lx04UsbProbeReport | null>(null);
  const [themeThumbs, setThemeThumbs] = useState<Record<string, string>>({});
  const [tab, setTab] = useState<MainTab>("guide");
  const [studioSubTab, setStudioSubTab] = useState<StudioSubTab>("gallery");
  const [galleryItems, setGalleryItems] = useState<GalleryItemView[]>([]);
  const [selectedGalleryId, setSelectedGalleryId] = useState<string | null>(null);
  const [galleryFit, setGalleryFit] = useState<GalleryFit>("contain");
  const [galleryTone, setGalleryTone] = useState<GalleryTone>("color");
  const [galleryFrame, setGalleryFrame] = useState<GalleryFrame>("borderless");
  const [galleryCaption, setGalleryCaption] = useState("");
  const [galleryPreviewError, setGalleryPreviewError] = useState(false);
  const [galleryPreviewB64, setGalleryPreviewB64] = useState<string | null>(null);
  const [isDraggingFile, setIsDraggingFile] = useState(false);
  const [hostNameDraft, setHostNameDraft] = useState("");
  const [modeDraft, setModeDraft] = useState<ConnectionMode>("auto");
  const [giftDraft, setGiftDraft] = useState<GiftCardConfig>({
    title: "致 挚友",
    message: "愿这块安静的小屏，像一扇只属于你的桌面之窗：\n挂上灵感，也替你守望每一件作品完成的时刻。",
    signature: "你的朋友",
    frame: "exhibition",
    photo_base64: null,
    music_id: "nebula_15s",
    music_volume: 55,
    custom_audio_name: null,
    custom_audio_base64: null,
  });
  const [giftMusicList, setGiftMusicList] = useState<GiftMusicTrackInfo[]>([]);
  const [playingMusicId, setPlayingMusicId] = useState<string | null>(null);
  const [trimCustomTo15s, setTrimCustomTo15s] = useState(true);
  const [importingAudio, setImportingAudio] = useState(false);
  const audioPreviewRef = useRef<HTMLAudioElement | null>(null);
  const audioDataCacheRef = useRef<Record<string, string>>({});
  const [demoSelected, setDemoSelected] = useState("live");
  const [giftPreviewError, setGiftPreviewError] = useState(false);
  const [giftPreviewB64, setGiftPreviewB64] = useState<string | null>(null);
  const [giftThumbs, setGiftThumbs] = useState<Record<string, string>>({});
  const [showMoreThemes, setShowMoreThemes] = useState(false);
  const [installingAgy, setInstallingAgy] = useState(false);
  const [agyError, setAgyError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [toast, setToast] = useState<string | null>(null);

  const showToast = (msg: string) => {
    setToast(msg);
    window.setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), 3200);
  };

  const refreshUsbQuick = async () => {
    try {
      const rep = await invoke<Lx04UsbProbeReport>("probe_lx04_usb");
      setUsbProbe(rep);
    } catch {
      // silent
    }
  };

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let unlistenPage: (() => void) | undefined;
    (async () => {
      try {
        const [s, h, thumbs, gal, probe, musicList] = await Promise.all([
          invoke<AppSnapshot>("get_snapshot"),
          invoke<HookStatusReport>("inspect_hooks_cmd"),
          invoke<Record<string, string>>("get_theme_thumbnails"),
          invoke<GalleryItemView[]>("list_gallery_cmd"),
          invoke<Lx04UsbProbeReport>("probe_lx04_usb").catch(() => null),
          invoke<GiftMusicTrackInfo[]>("list_gift_music_cmd").catch(() => []),
        ]);
        setSnap(s);
        if (s.scene_page) scenePageRef.current = s.scene_page;
        setHostNameDraft(s.settings.host_name ?? "");
        setModeDraft(s.settings.connection_mode);
        setGiftDraft({
          ...s.settings.gift_card,
          music_id: s.settings.gift_card.music_id || "nebula_15s",
          music_volume: s.settings.gift_card.music_volume ?? 55,
          custom_audio_name: s.settings.gift_card.custom_audio_name ?? null,
          custom_audio_base64: s.settings.gift_card.custom_audio_base64 ?? null,
        });
        setGiftMusicList(musicList);
        setHooks(h);
        setThemeThumbs(thumbs);
        setGalleryItems(gal);
        if (probe) setUsbProbe(probe);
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
      // The speaker was turned to a page: the preview follows (without echoing it back).
      unlistenPage = await listen<string>("lx04-page", (event) => {
        scenePageRef.current = event.payload;
        scenePreviewRef.current?.goTo(event.payload);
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
      if (audioPreviewRef.current) {
        audioPreviewRef.current.pause();
        audioPreviewRef.current = null;
      }
      if (unlisten) unlisten();
      if (unlistenPage) unlistenPage();
    };
  }, []);

  const displayColorMode = snap?.settings.display_color_mode;

  // Live 800x480 preview on left LX04 bezel when editing Gift Card (visual fields only)
  useEffect(() => {
    setGiftPreviewError(false);
    setGiftPreviewB64(null);
    if (tab !== "gift" || studioSubTab !== "gift") return;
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
  }, [
    tab,
    studioSubTab,
    giftDraft.title,
    giftDraft.message,
    giftDraft.signature,
    giftDraft.frame,
    giftDraft.photo_base64,
    displayColorMode,
  ]);

  // Live 800x480 preview for selected Gallery photo/diagram
  useEffect(() => {
    setGalleryPreviewError(false);
    setGalleryPreviewB64(null);
    if (tab !== "gift" || studioSubTab !== "gallery" || !selectedGalleryId) return;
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
  }, [
    tab,
    studioSubTab,
    selectedGalleryId,
    galleryFit,
    galleryTone,
    galleryFrame,
    galleryCaption,
    displayColorMode,
  ]);

  // Global Cmd+V clipboard image paste in Gallery sub-tab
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

  // Gift card thumbnails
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
    }, 500);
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

  const currentBuddy = snap?.settings.buddy;
  useEffect(() => {
    // Thumbnails of buddy layouts follow the buddy (also when it was changed on the speaker).
    if (!currentBuddy) return;
    invoke<Record<string, string>>("get_theme_thumbnails")
      .then(setThemeThumbs)
      .catch(() => undefined);
  }, [currentBuddy]);

  const handleBuddy = async (buddy: Buddy, quiet = false) => {
    try {
      const updated = await invoke<AppSnapshot>("set_buddy", { buddy });
      setSnap(updated);
      if (!quiet) showToast(`伙伴换成「${BUDDY_OPTIONS.find((b) => b.id === buddy)?.name ?? buddy}」，所有版式一起换`);
    } catch (e) {
      showToast(`切换伙伴失败：${String(e)}`);
    }
  };

  const [sceneRefreshRevision, setSceneRefreshRevision] = useState(0);

  const handlePreviewAction = (action: string) => {
    if (action === "local:connect") {
      showToast("音箱上会打开「连接与设置」，可以选 Wi-Fi 里的 Mac 或输入 IP");
      return;
    }
    if (action.startsWith("buddy:")) {
      void handleBuddy(action.slice(6) as Buddy, true);
    } else if (action.startsWith("ack:")) {
      const [, state, timestamp, ...idParts] = action.split(":");
      invoke<AppSnapshot>("acknowledge_task", {
        id: idParts.join(":"),
        state,
        updatedAt: Number(timestamp),
      })
        .then((updated) => {
          setSnap(updated);
          setSceneRefreshRevision((revision) => revision + 1);
        })
        .catch(() => showToast("标记已读失败，请重试"));
    }
  };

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

  const handleSelectMode = async (mode: ConnectionMode) => {
    setModeDraft(mode);
    await updateSettings(
      { connection_mode: mode },
      mode === "auto"
        ? "已切换为「智能自动」：公司插线走 USB 专线，回家拔线自动连 Wi-Fi"
        : mode === "usb_adb"
          ? "已切换为「公司 USB 专线」：免公司 Wi-Fi，插数据线自动直连"
          : "已切换为「家里 Wi-Fi 无线」：局域网自动发现秒连"
    );
  };

  const handleQuickProvision = async () => {
    setBusy(true);
    try {
      const res = await invoke<{
        serial: string;
        probe: Lx04UsbProbeReport;
        snapshot: AppSnapshot;
      }>("provision_lx04_usb", { serial: null });
      setUsbProbe(res.probe);
      setSnap(res.snapshot);
      showToast("装机成功！小爱触屏音箱 LX04 正在自动握手点亮 800×480 彩屏。");
    } catch (e) {
      showToast(`装机未完成：${String(e)}`);
      setTab("toolbox");
    } finally {
      setBusy(false);
    }
  };

  const handleBrightness = async (val: number) => {
    try {
      const updated = await invoke<AppSnapshot>("set_lx04_brightness", { brightness: val });
      setSnap(updated);
    } catch (e) {
      showToast(String(e));
    }
  };

  const handleDisconnect = async () => {
    setBusy(true);
    try {
      const updated = await invoke<AppSnapshot>("disconnect_device");
      setSnap(updated);
      showToast("已通知小爱进入极简待机时钟");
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
      setAgyError(String(e));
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

  const handleTestChime = async (kind: "done" | "waiting" | "gift") => {
    try {
      const res = await invoke<{ played_on_device: boolean; wav_base64: string }>("test_chime", {
        kind,
      });
      if (!res.played_on_device && res.wav_base64) {
        const audio = new Audio(`data:audio/wav;base64,${res.wav_base64}`);
        audio.volume = Math.max(0.05, Math.min(1, (snap?.settings.sound_volume ?? 75) / 100));
        await audio.play();
        showToast("已通过 Mac 扬声器试听（连接小爱后将由音箱喇叭播报）");
      } else {
        showToast("已发送轻柔提示音至小爱 LX04 喇叭播放");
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

  /** Keeps the Mac's page (used by older speaker apps and the tray) in step with the preview. */
  // Page sync with the speaker: whoever turned the page last wins, the other side follows.
  // Only pages the user turned here are sent; pages turned because the speaker did are not
  // echoed back. The offline preview is just a look at the Mac, so it never moves the speaker.
  const handleScenePageChange = (key: string, keys: string[], byUser: boolean) => {
    const firstKeys = scenePages.keys.length === 0 && keys.length > 0;
    setScenePages({ keys, current: key });
    if (firstKeys && scenePageRef.current !== key && keys.includes(scenePageRef.current)) {
      // The preview was just built: start on the page the speaker shows.
      scenePreviewRef.current?.goTo(scenePageRef.current, false);
      return;
    }
    if (!byUser || previewOffline) return;
    scenePageRef.current = key;
    invoke("set_scene_page", { key }).catch(() => undefined);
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
    showToast(`已切换彩屏风格：${label}`);
  };

  const handleConfirmKey = async () => {
    const updated = await invoke<AppSnapshot>("press_confirm");
    setSnap(updated);
    if (updated.current_page === "gallery") {
      const activeId = updated.settings.gallery?.active_item_id;
      const found = galleryItems.find((it) => it.id === activeId);
      if (found) selectGalleryItem(found);
      showToast("已切换到下一张画廊图片");
    } else {
      showToast("已刷新最新额度并将已完成任务标记已读");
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
        const fitToUse: GalleryFit = isPaste ? "contain" : galleryFit;
        const toneToUse: GalleryTone = "color";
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
            ? "已从剪贴板原彩入库！左侧实时预览，点按钮即可推上小爱 LX04"
            : `已添加 ${valid.length} 张图片到全彩画廊`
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
      showToast("已将当前 800×480 全彩图片推到小爱 LX04！");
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
      showToast(String(err));
    }
  };

  const handlePhotoUpload = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    try {
      const dataUrl = await shrinkPhoto(file);
      setGiftDraft((prev) => ({ ...prev, photo_base64: dataUrl }));
      showToast("彩色照片已加载，左侧小爱屏幕已实时更新预览");
    } catch (err) {
      showToast(String(err instanceof Error ? err.message : err));
    }
  };

  const handlePushGiftCard = async () => {
    setBusy(true);
    try {
      const updated = await invoke<AppSnapshot>("push_gift_card", { giftCard: giftDraft });
      setSnap(updated);
      showToast("已将开箱贺卡临时推上小爱屏幕预览");
    } catch (e) {
      showToast(String(e));
    } finally {
      setBusy(false);
    }
  };

  const stopGiftAudioPreview = () => {
    if (audioPreviewRef.current) {
      audioPreviewRef.current.pause();
      audioPreviewRef.current.currentTime = 0;
      audioPreviewRef.current = null;
    }
    setPlayingMusicId(null);
  };

  const togglePlayGiftMusic = async (musicId: string) => {
    if (playingMusicId === musicId) {
      stopGiftAudioPreview();
      return;
    }
    stopGiftAudioPreview();
    if (musicId === "none") return;

    try {
      let dataUrl: string | undefined;
      if (musicId === "custom") {
        // Saved custom audio is kept on the Mac side and only fetched when previewing.
        dataUrl = giftDraft.custom_audio_base64 ?? undefined;
        if (!dataUrl && giftDraft.custom_audio_name) {
          dataUrl = await invoke<string>("get_gift_music_preview_cmd", { musicId: "custom" });
        }
        if (!dataUrl) {
          showToast("请先导入一首本地音频文件");
          return;
        }
      } else {
        dataUrl = audioDataCacheRef.current[musicId];
        if (!dataUrl) {
          dataUrl = await invoke<string>("get_gift_music_preview_cmd", { musicId });
          audioDataCacheRef.current[musicId] = dataUrl;
        }
      }
      const audio = new Audio(dataUrl);
      audio.volume = Math.max(0.05, Math.min(1, (giftDraft.music_volume ?? 55) / 100));
      audio.onended = () => {
        if (audioPreviewRef.current === audio) {
          audioPreviewRef.current = null;
          setPlayingMusicId(null);
        }
      };
      audio.onerror = () => {
        if (audioPreviewRef.current === audio) {
          audioPreviewRef.current = null;
          setPlayingMusicId(null);
        }
        showToast("音频试听播放失败，请检查音频格式");
      };
      audioPreviewRef.current = audio;
      setPlayingMusicId(musicId);
      await audio.play();
    } catch (err) {
      stopGiftAudioPreview();
      showToast(`试听失败：${String(err)}`);
    }
  };

  const handleCustomAudioUpload = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    if (file.size > 18 * 1024 * 1024) {
      showToast("音频文件超过 18 MB，请换一首更短的音频");
      return;
    }
    setImportingAudio(true);
    stopGiftAudioPreview();
    try {
      const dataUrl = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result || ""));
        reader.onerror = () => reject(new Error("读取本地音频失败"));
        reader.readAsDataURL(file);
      });
      const prepared = await invoke<PreparedCustomAudio>("import_custom_gift_audio_cmd", {
        filename: file.name,
        dataBase64: dataUrl,
        trimTo15s: trimCustomTo15s,
      });
      setGiftDraft((prev) => ({
        ...prev,
        music_id: "custom",
        custom_audio_name: prepared.name,
        custom_audio_base64: prepared.data_url,
      }));
      const kb = Math.max(1, Math.round(prepared.size_bytes / 1024));
      showToast(
        prepared.trimmed_to_15s
          ? `已导入「${prepared.name}」并自动裁成 15s 渐入渐出（${kb} KB）`
          : `已导入「${prepared.name}」（${kb} KB），点击即可试听`
      );
    } catch (err) {
      showToast(`音频导入失败：${String(err)}`);
    } finally {
      setImportingAudio(false);
    }
  };

  const handleRehearseGiftOnLx04 = async () => {
    stopGiftAudioPreview();
    setBusy(true);
    try {
      const updated = await invoke<AppSnapshot>("rehearse_gift_on_lx04", {
        giftCard: giftDraft,
      });
      setSnap(updated);
      showToast(
        giftDraft.music_id === "none" || giftDraft.music_volume <= 0
          ? "已在小爱屏幕启动开箱试演（静音模式）"
          : `已在小爱真机启动开箱试演（亮屏 0.8s 后以 ${giftDraft.music_volume}% 音量响起，不会解绑 Mac）`
      );
    } catch (e) {
      showToast(`真机试演失败：${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleSealGiftForFriend = async () => {
    stopGiftAudioPreview();
    setBusy(true);
    try {
      const updated = await invoke<AppSnapshot>("seal_gift_card_to_lx04", {
        giftCard: giftDraft,
      });
      setSnap(updated);
      const hasAudio = giftDraft.music_id !== "none" && giftDraft.music_volume > 0;
      showToast(
        hasAudio
          ? "🎁 贺卡与所选 15s 开箱音乐已离线封存进小爱，并已解绑你的 Mac！拔电装盒送出即可。"
          : "🎁 开箱贺卡已永久封存进小爱本地存储，并已解绑你的 Mac！现在可拔电装盒送给朋友。"
      );
    } catch (e) {
      showToast(`封存失败：${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleClearGiftSeal = async () => {
    setBusy(true);
    try {
      const updated = await invoke<AppSnapshot>("clear_gift_card_on_lx04");
      setSnap(updated);
      showToast("已解除开箱贺卡封存，恢复实时 AI 看板");
    } catch (e) {
      showToast(String(e));
    } finally {
      setBusy(false);
    }
  };

  const copyCommand = async (cmd: string, label: string) => {
    try {
      await navigator.clipboard.writeText(cmd);
      showToast(`已复制 ${label}`);
    } catch {
      showToast(cmd);
    }
  };

  if (!snap) {
    return (
      <div
        className="app-shell"
        style={{ alignItems: "center", justifyContent: "center", color: "var(--ink-muted)" }}
      >
        正在初始化小爱 LX04 AI 桌搭伴侣…
      </div>
    );
  }

  const step1Done = snap.device.status === "connected";
  const step2Done = Boolean(
    hooks &&
      (hooks.codex_hook_configured ||
        hooks.antigravity_hook_configured ||
        hooks.claude_hook_configured ||
        hooks.cindy_installed ||
        snap.active_quota_count > 0)
  );
  const step3Done = snap.settings.onboarding_completed;
  const completedSteps = [step1Done, step2Done, step3Done].filter(Boolean).length;

  const statusText = (s: AppSnapshot["device"]["status"]) => {
    switch (s) {
      case "connected":
        return snap.device.transport === "usb"
          ? "USB 专线已连接"
          : snap.device.transport === "ble"
            ? "蓝牙已连接"
            : "Wi-Fi 无线已连接";
      case "connecting":
        return "正在握手…";
      case "listening":
        return "等待小爱连接 (端口 47891)";
      case "reconnecting":
        return "正在自动重连…";
      case "error":
        return "服务异常";
      default:
        return "未连接";
    }
  };

  const agyQuota = snap.quotas.find((q) => q.id === "antigravity");
  const showAgyAssistant = Boolean(
    hooks &&
      (hooks.antigravity_installed || hooks.antigravity_cli_installed) &&
      !(agyQuota?.active && agyQuota.primary)
  );

  const readyUsbDevice = usbProbe?.devices.find((d) => d.auth_state === "ready");
  const unauthUsbDevice = usbProbe?.devices.find((d) => d.auth_state === "unauthorized");

  const renderAgyAssistant = () => {
    if (!showAgyAssistant || !hooks) return null;
    const cliReady = hooks.antigravity_cli_installed;
    return (
      <div className="agy-assistant">
        <div className="agy-assistant-head">
          <span className="agy-assistant-title">
            <Sparkles size={13} color="var(--accent)" />
            点亮 Antigravity（Gemini）剩余额度 · 仅需 2 步免记命令
          </span>
          <span className="badge badge-muted">{cliReady ? "已完成 1/2" : "0/2"}</span>
        </div>
        <p className="agy-assistant-desc">
          读取 Google Antigravity 官方实时额度需要官方 <code>agy</code> CLI 完成一次账号授权。
        </p>

        <div className="agy-steps">
          <div className="agy-step-row">
            <div className="agy-step-info">
              <span className={`agy-step-num ${cliReady ? "done" : ""}`}>
                {cliReady ? "✓" : "1"}
              </span>
              <div>
                <div className="agy-step-name">安装官方 agy CLI</div>
                <div className="agy-step-sub">
                  {cliReady
                    ? `已就绪（${hooks.antigravity_cli_path ?? "agy"}）`
                    : "点击右侧按钮自动安装，无需手动敲终端"}
                </div>
              </div>
            </div>
            <div style={{ display: "flex", gap: 6 }}>
              {!cliReady && (
                <>
                  <button
                    className="btn btn-primary"
                    onClick={handleInstallAgyCli}
                    disabled={installingAgy}
                  >
                    <Download size={12} />
                    {installingAgy ? "正在安装…" : "一键安装 agy"}
                  </button>
                  <button
                    className="btn btn-ghost"
                    title="复制官方安装命令"
                    onClick={() =>
                      copyCommand(
                        "curl -fsSL https://antigravity.google/cli/install.sh | bash",
                        "官方安装命令"
                      )
                    }
                  >
                    <Copy size={12} />
                  </button>
                </>
              )}
              {cliReady && <span className="badge badge-ok">已安装</span>}
            </div>
          </div>

          <div className="agy-step-row">
            <div className="agy-step-info">
              <span className="agy-step-num">2</span>
              <div>
                <div className="agy-step-name">登录一次 Google 账号</div>
                <div className="agy-step-sub">
                  点「打开登录窗口」完成浏览器授权后输入 <code>/exit</code> 退出，再点「我已登录」
                </div>
              </div>
            </div>
            <div style={{ display: "flex", gap: 6 }}>
              <button
                className={`btn ${cliReady ? "btn-accent" : ""}`}
                onClick={handleLaunchAgyLogin}
                disabled={!cliReady || installingAgy}
              >
                <Terminal size={12} />
                打开登录窗口
              </button>
              <button
                className="btn"
                onClick={handleRefreshAndCheckGemini}
                disabled={!cliReady || busy}
              >
                <RefreshCw size={12} />
                我已登录，刷新检测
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
            {opt.color && !isActive && <span className="mini-badge badge-ok">全彩原生</span>}
            {isActive && <span className="theme-active-tag">使用中</span>}
          </div>
          <span className="theme-desc">{opt.sub}</span>
        </div>
      </button>
    );
  };

  const renderBuddyPicker = () => (
    <>
      <div className="card-subtitle-row">
        <span className="toggle-title">伙伴与配色</span>
        <span className="toggle-sub">伙伴和版式分开选：任何带角色的版式都会换成你选的伙伴；在音箱上长按伙伴也能换</span>
      </div>
      <BuddyPicker
        buddy={snap.settings.buddy ?? "lulu"}
        scheme={snap.settings.color_scheme ?? "auto"}
        onBuddy={(b) => void handleBuddy(b)}
        onScheme={(sc) =>
          updateSettings(
            { color_scheme: sc },
            sc === "auto" ? "配色：白天浅色，夜里自动变深" : sc === "light" ? "配色：一直浅色" : "配色：一直深色",
          )
        }
      />
    </>
  );

  const renderThemeGallery = () => {
    const featured = THEME_OPTIONS.slice(0, FEATURED_THEME_COUNT);
    const more = THEME_OPTIONS.slice(FEATURED_THEME_COUNT);
    const activeInMore = more.some((t) => t.id === snap.settings.theme);
    const expanded = showMoreThemes || activeInMore;
    return (
      <>
        <div className="theme-gallery">{featured.map(renderThemeCard)}</div>
        {expanded && <div className="theme-gallery">{more.map(renderThemeCard)}</div>}
        {more.length > 0 && !activeInMore && (
          <button
            className="btn btn-ghost theme-more-btn"
            onClick={() => setShowMoreThemes((v) => !v)}
          >
            {showMoreThemes ? "收起" : `展示更多经典版式（${more.length} 套）`}
          </button>
        )}
      </>
    );
  };

  return (
    <div className="app-shell">
      {/* Top macOS Titlebar */}
      <header className="titlebar">
        <div className="titlebar-brand">
          <span className={`brand-dot ${snap.device.status}`} />
          <span className="titlebar-title">小爱 LX04 AI 伴侣</span>
          <span className="titlebar-pill">800×480 IPS</span>
          <span className="titlebar-pill titlebar-pill-direct">USB · Wi-Fi</span>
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
              风格与显示
            </button>
            <button
              className={`tab-btn ${tab === "gift" ? "active" : ""}`}
              onClick={() => setTab("gift")}
            >
              <Images size={13} />
              画廊与送礼
            </button>
            <button
              className={`tab-btn ${tab === "toolbox" ? "active" : ""}`}
              onClick={() => setTab("toolbox")}
            >
              <Cpu size={13} />
              音箱工具箱
            </button>
            <button
              className={`tab-btn ${tab === "help" ? "active" : ""}`}
              onClick={() => setTab("help")}
            >
              <BookOpen size={13} />
              使用说明
            </button>
          </nav>

          <button
            className="icon-btn"
            title="彻底退出小爱 LX04 AI 伴侣 (⌘Q)"
            onClick={() => invoke("quit_app")}
          >
            <Power size={12} />
            退出
          </button>
        </div>
      </header>

      <main className="workspace">
        {/* LEFT COLUMN: Realistic Xiaomi XiaoAi LX04 Hardware Preview */}
        <aside className="hardware-stage">
          <div className="device-wrapper">
            <div className="lx04-body">
              <div className="lx04-top-mics" aria-hidden="true">
                <span className="lx04-mic-dot" />
                <span className="lx04-mic-pill" />
                <span className="lx04-mic-dot" />
              </div>
              <div className="lx04-shell">
                <div className="lx04-bezel">
                  <div className="lx04-screen">
                    {(() => {
                      const editingGift = tab === "gift" && studioSubTab === "gift";
                      const editingGallery =
                        tab === "gift" && studioSubTab === "gallery" && selectedGalleryId;
                      const activePreview = editingGift
                        ? giftPreviewB64
                        : editingGallery
                          ? galleryPreviewB64
                          : snap.preview_png_base64;
                      const previewFailed = editingGift
                        ? giftPreviewError
                        : editingGallery && galleryPreviewError;
                      if (previewFailed) return <span role="status">无法生成预览</span>;
                      if (!activePreview && (editingGift || editingGallery)) {
                        return <span role="status">正在渲染 800×480 预览…</span>;
                      }
                      if (!editingGift && !editingGallery) {
                        // Same scene, pages and animation the speaker app draws.
                        return (
                          <ScenePreview
                            ref={scenePreviewRef}
                            refreshKey={`${snap.last_updated}|${snap.settings.theme}|${snap.settings.buddy}|${snap.settings.color_scheme}|${snap.gallery_count}|${snap.demo_active}|${sceneRefreshRevision}|${previewOffline}`}
                            offline={previewOffline}
                            onDoubleTap={handleConfirmKey}
                            onVerticalSwipe={(dir) => handleCycleTheme(dir)}
                            onPageChange={handleScenePageChange}
                            onAction={handlePreviewAction}
                          />
                        );
                      }
                      return activePreview ? (
                        <img
                          src={`data:image/png;base64,${activePreview}`}
                          alt="小爱 LX04 800x480 实时彩屏预览"
                        />
                      ) : null;
                    })()}
                  </div>
                </div>
                <div className="lx04-chin-bar">
                  <span>XIAOAI LX04</span>
                  <span className="lx04-speaker-mesh" aria-hidden="true" />
                  <span>4.0&quot; IPS</span>
                </div>
              </div>
              <div className="lx04-stand" aria-hidden="true" />
            </div>
          </div>

          {/* Quick Page & Refresh Toolbar */}
          <div className="stage-toolbar">
            <div className="page-pills">
              {scenePages.keys.map((k) => (
                <button
                  key={k}
                  className={`pill-btn ${scenePages.current === k ? "active" : ""}`}
                  onClick={() => scenePreviewRef.current?.goTo(k)}
                >
                  {PAGE_LABELS[k] ?? k}
                </button>
              ))}
            </div>
            <button
              className={`icon-btn ${previewOffline ? "active" : ""}`}
              title="看看音箱没连上电脑时显示什么（伙伴照常能玩，数据标注截至时间）"
              onClick={() => setPreviewOffline((v) => !v)}
            >
              {previewOffline ? <Wifi size={12} /> : <WifiOff size={12} />}
              {previewOffline ? "回到联机" : "断开时"}
            </button>
            <button
              className="icon-btn"
              title="立即刷新额度与画面"
              onClick={async () => {
                const updated = await invoke<AppSnapshot>("refresh_now");
                setSnap(updated);
                showToast("已刷新最新额度与 800×480 画面");
              }}
            >
              <RefreshCw size={12} />
              刷新
            </button>
          </div>

          {/* Instant LX04 Screen Brightness Slider */}
          <div className="brightness-bar">
            <Sun size={14} color="var(--ink-soft)" />
            <span style={{ fontSize: 11.5, color: "var(--ink-soft)", whiteSpace: "nowrap" }}>
              背光亮度
            </span>
            <input
              className="range-slider"
              type="range"
              min={5}
              max={100}
              value={snap.settings.lx04_brightness}
              onChange={(e) => handleBrightness(Number(e.target.value))}
            />
            <span className="telemetry-mono" style={{ width: 34, textAlign: "right" }}>
              {snap.settings.lx04_brightness}%
            </span>
          </div>

          {/* Interactive Touchscreen Gesture Guide */}
          <div className="key-guide-strip">
            <button
              className="key-guide-cell"
              onClick={() => scenePreviewRef.current?.step(1)}
              title="点击模拟：在 LX04 屏幕上左右滑动（也可以直接在预览上拖动）"
            >
              <span className="key-guide-k">左右滑动</span>
              <span className="key-guide-v">
                切换 {scenePages.keys.length || 4} 个页面
              </span>
            </button>
            <button
              className="key-guide-cell"
              onClick={() => handleCycleTheme(1)}
              title="点击模拟：在 LX04 屏幕上上下滑动"
            >
              <span className="key-guide-k">上下滑动</span>
              <span className="key-guide-v">切换 16 套精选皮肤</span>
            </button>
            <button
              className="key-guide-cell"
              onClick={handleConfirmKey}
              title="点击模拟：双击 LX04 屏幕"
            >
              <span className="key-guide-k">双击屏幕</span>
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
                {snap.device.address ??
                  (snap.lan_ips[0] ? `本机 ${snap.lan_ips[0]}:${snap.sync_port}` : `:${snap.sync_port}`)}
              </span>
            </div>
            <div className="telemetry-row" style={{ color: "var(--ink-muted)" }}>
              <span style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
                {snap.device.transport === "usb" ? <Usb size={12} /> : <Wifi size={12} />}
                {snap.device.status === "connected"
                  ? snap.device.transport === "usb"
                    ? "USB ADB 专线"
                    : snap.device.transport === "ble"
                      ? "蓝牙（只传文字）"
                    : snap.device.wifi_rssi_dbm != null
                      ? `Wi-Fi ${snap.device.wifi_rssi_dbm} dBm`
                      : "Wi-Fi 无线"
                  : "自动监听 USB + Wi-Fi"}
              </span>
              <span className="telemetry-mono">
                {snap.device.free_ram_mb != null ? `RAM ${snap.device.free_ram_mb}MB` : "512MB 优化"}
              </span>
              <span className="telemetry-mono">Hook :{snap.hook_port}</span>
            </div>
            {snap.device.gift_sealed && (
              <div className="callout callout-warn" style={{ marginTop: 4, marginBottom: 0 }}>
                <Gift size={14} />
                <span>音箱当前处于「开箱礼物封存状态」，朋友插电开机第一眼即见贺卡。</span>
              </div>
            )}
            {snap.device.last_error && (
              <div className="error-banner">{snap.device.last_error}</div>
            )}
          </div>

          {/* Interactive Demo Previewer */}
          <div className="demo-box">
            <div className="demo-title">
              <span style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
                <Sparkles size={12} />
                无真机效果预览器（所见即所得 800×480 全彩）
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

        {/* RIGHT COLUMN */}
        <section className="panel-scroll">
          {tab === "guide" && (
            <>
              {/* Welcome Banner */}
              <div className="welcome-banner">
                <div className="welcome-copy">
                  <span className="welcome-kicker">XIAOAI LX04 · 800×480 COLOR AI DESK</span>
                  <div className="welcome-title">3 步把小爱触屏音箱变成专属全彩 AI 桌搭</div>
                  <div className="welcome-sub">
                    到手一键装机（内置 ADB + 60KB 纯原生 APK），公司插线自动绕过企业 Wi-Fi，回家插电零配置 Wi-Fi 秒连，送朋友更有「开机即见贺卡」礼盒模式。
                  </div>
                </div>
                <div className="progress-ring-box">
                  <div className="progress-num">{completedSteps}/3</div>
                  <div className="progress-lbl">已完成步骤</div>
                </div>
              </div>

              {/* STEP 1: Connect & Provision LX04 */}
              <div className="card">
                <div className="card-header">
                  <div className="card-title">
                    <span className={`step-badge ${step1Done ? "done" : ""}`}>
                      {step1Done ? "✓ STEP 1" : "STEP 1"}
                    </span>
                    连接你的小爱触屏音箱 LX04
                  </div>
                  <div style={{ display: "flex", gap: 6 }}>
                    <button
                      className="btn btn-ghost"
                      onClick={refreshUsbQuick}
                      disabled={busy}
                    >
                      <RefreshCw size={12} />
                      检测 USB
                    </button>
                    {snap.device.status === "connected" && (
                      <button className="btn" onClick={handleDisconnect} disabled={busy}>
                        进入待机时钟
                      </button>
                    )}
                  </div>
                </div>

                {/* Scenario Mode Selector */}
                <div className="segmented-3" style={{ marginBottom: 10 }}>
                  {(
                    [
                      [
                        "auto",
                        "智能自动（推荐）",
                        "公司插线走 USB · 回家无线连 Wi-Fi",
                      ],
                      ["usb_adb", "公司 USB 专线", "免连公司 802.1X Wi-Fi，插线即亮"],
                      ["wifi_lan", "家里 Wi-Fi 无线", "同局域网零配置自动发现秒连"],
                    ] as [ConnectionMode, string, string][]
                  ).map(([mId, mTitle, mSub]) => (
                    <button
                      key={mId}
                      className={`option-tile ${modeDraft === mId ? "active" : ""}`}
                      onClick={() => handleSelectMode(mId)}
                    >
                      <span className="option-tile-title">{mTitle}</span>
                      <span className="option-tile-sub">{mSub}</span>
                    </button>
                  ))}
                </div>

                {/* First-time Xianyu Unboxing / USB Quick Action Callout */}
                {readyUsbDevice && !readyUsbDevice.app_installed ? (
                  <div className="callout callout-ok" style={{ justifyContent: "space-between", alignItems: "center" }}>
                    <span>
                      <strong>已检测到 USB 小爱音箱（{readyUsbDevice.model ?? readyUsbDevice.serial}）！</strong>
                      尚未安装伴侣软件，点右侧按钮 5 秒自动装好并点亮屏幕。
                    </span>
                    <button
                      className="btn btn-primary"
                      onClick={handleQuickProvision}
                      disabled={busy}
                      style={{ flexShrink: 0 }}
                    >
                      <Download size={13} />
                      一键装机并点亮
                    </button>
                  </div>
                ) : unauthUsbDevice ? (
                  <div className="callout callout-warn">
                    <span>
                      <strong>检测到未授权的 USB 音箱：</strong>
                      请看小爱屏幕弹窗，勾选「一律允许使用这台计算机进行调试」并点击「确定」，然后点右上角「检测 USB」。
                    </span>
                  </div>
                ) : snap.device.status !== "connected" ? (
                  <div className="callout-tip">
                    <strong>首次拿到二手/新音箱？</strong> 用<strong>带数据传输功能</strong>的数据线把 LX04 接到 Mac，前往{" "}
                    <button className="inline-link-btn" onClick={() => setTab("toolbox")}>
                      「音箱工具箱」
                    </button>{" "}
                    一键安装 60KB 伴侣 APK。<strong>如果朋友已帮你装好软件</strong>：只需让小爱与这台 Mac 连同一个 Wi-Fi，双方会在 2 秒内自动发现并连接！
                  </div>
                ) : (
                  <div className="callout callout-ok">
                    <span>
                      <strong>已实时联机！</strong>{" "}
                      {snap.device.device_name ?? "小爱触屏音箱 LX04"} ·{" "}
                      {snap.device.transport === "usb"
                        ? "USB 极速专线"
                        : snap.device.transport === "ble"
                          ? "蓝牙"
                          : `Wi-Fi (${snap.device.address ?? ""})`}
                      {snap.device.app_version ? ` · 伴侣 v${snap.device.app_version}` : ""}
                    </span>
                  </div>
                )}

                {/* Bluetooth link */}
                <div className="toggle-row" style={{ marginTop: 8 }}>
                  <div className="toggle-label">
                    <span className="toggle-title">蓝牙连接</span>
                    <span className="toggle-sub">
                      不方便插 USB、也连不上同一个 Wi-Fi 时用：蓝牙只传任务文字和额度数字，音箱自己画任务卡，大图不传。
                      有 USB 或 Wi-Fi 时会自动换回去。只连用 USB 或 Wi-Fi 连过的音箱，不会连到同事的音箱；音箱插到别的电脑上后，蓝牙会改绑那台电脑。
                      {snap.settings.lx04_bluetooth && snap.ble_status ? ` 当前：${snap.ble_status}` : ""}
                      {(snap.settings.lx04_ble_speakers?.length ?? 0) > 0 && (
                        <>
                          {` · 已配对 ${snap.settings.lx04_ble_speakers?.length} 台音箱 `}
                          <button
                            className="btn"
                            style={{ fontSize: 11, padding: "1px 8px", marginLeft: 4 }}
                            onClick={() =>
                              invoke<AppSnapshot>("forget_ble_speakers")
                                .then((s) => {
                                  setSnap(s);
                                  showToast("已清除蓝牙配对：音箱下次用 USB 或 Wi-Fi 连上时会重新配对");
                                })
                                .catch((e) => showToast(`清除失败：${String(e)}`))
                            }
                          >
                            清除配对
                          </button>
                        </>
                      )}
                    </span>
                  </div>
                  <button
                    className={`switch ${snap.settings.lx04_bluetooth ? "on" : ""}`}
                    onClick={() =>
                      updateSettings(
                        { lx04_bluetooth: !snap.settings.lx04_bluetooth },
                        snap.settings.lx04_bluetooth ? "已关闭蓝牙连接" : "已打开蓝牙连接，正在寻找音箱",
                      )
                    }
                  />
                </div>

                {/* Mac Host Name & LAN Info */}
                <div className="field-row" style={{ marginTop: 8 }}>
                  <input
                    className="input"
                    placeholder="这台 Mac 在小爱音箱上显示的名称（如：我的 MacBook）"
                    value={hostNameDraft}
                    onChange={(e) => setHostNameDraft(e.target.value)}
                  />
                  <button
                    className="btn"
                    onClick={() =>
                      updateSettings({ host_name: hostNameDraft.trim() || "我的 Mac" }, "已更新设备显示名称")
                    }
                  >
                    保存名称
                  </button>
                </div>

                {snap.lan_ips.length > 0 && (
                  <div style={{ marginTop: 8, fontSize: 11.5, color: "var(--ink-muted)", display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                    <span>本机 Wi-Fi 广播地址：</span>
                    {snap.lan_ips.map((ip) => (
                      <code key={ip} style={{ cursor: "pointer" }} onClick={() => copyCommand(ip, "Mac IP")}>
                        {ip}:{snap.sync_port}
                      </code>
                    ))}
                    {snap.discovered_lan.length > 0 && (
                      <span className="badge badge-ok">
                        局域网发现 {snap.discovered_lan.length} 台小爱
                      </span>
                    )}
                  </div>
                )}
              </div>

              {/* STEP 2: One-Click AI Hooks */}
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
                  写入前自动生成 <code>.bak</code> 原始备份，无损合并且绝不破坏原有配置。<strong>没安装或未登录的平台会自动在小爱屏幕上隐藏</strong>，画面永远干净饱满。
                </p>

                {hooks && (
                  <div className="status-list">
                    <div className="status-item">
                      <div className="status-meta">
                        <span className="status-name">Codex</span>
                        <span className="status-reason">
                          {hooks.codex_installed
                            ? "已检测到本机环境（支持零配置会话自动跟随 + Hooks）"
                            : "本机未安装，屏幕自动隐藏"}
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
                              : "本机未安装，屏幕自动隐藏"}
                        </span>
                      </div>
                      <span
                        className={`badge ${
                          agyQuota?.active || hooks.antigravity_hook_configured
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
                            : "本机未安装，屏幕自动隐藏"}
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
                            : "本机未安装，屏幕自动隐藏"}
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

              {/* STEP 3: Pick Theme */}
              <div className="card">
                <div className="card-header">
                  <div className="card-title">
                    <span className={`step-badge ${step3Done ? "done" : ""}`}>
                      {step3Done ? "✓ STEP 3" : "STEP 3"}
                    </span>
                    挑一套最顺眼的 800×480 彩屏皮肤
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
                  前 2 套为小爱 LX04 专属打造的 <strong>800×480 原生全彩版式</strong>（焦点卡由音箱本地绘制动画），后面完整保留 38 套高审美经典版式。也可以直接<strong>在音箱屏幕上上下滑动</strong>随手换皮肤！
                </p>
                {renderBuddyPicker()}
                {renderThemeGallery()}
              </div>
            </>
          )}

          {tab === "appearance" && (
            <>
              <div className="card">
                <div className="card-header">
                  <div className="card-title">LX04 彩屏审美画廊（40 套实时联动）</div>
                  <button className="btn" onClick={() => handleCycleTheme(1)}>
                    轮换下一套
                  </button>
                </div>
                <p className="card-desc">
                  焦点卡、伙伴舞台 2 套 LX04 原生全彩版式 + 38 套经典高审美版式。Mac 软件、顶部菜单栏、小爱触屏上下滑动三端实时同步。
                </p>
                {renderBuddyPicker()}
                {renderThemeGallery()}

                <div className="toggle-row" style={{ marginTop: 8 }}>
                  <div className="toggle-label">
                    <span className="toggle-title">屏幕色彩滤镜</span>
                    <span className="toggle-sub">
                      推荐「全彩原生」释放 IPS 彩屏魅力；也可切换「暖纸护眼」或「经典墨水」
                    </span>
                  </div>
                  <div className="page-pills">
                    {(
                      [
                        ["vivid_color", "全彩原生"],
                        ["warm_paper", "暖纸护眼"],
                        ["e_ink_mono", "经典墨水"],
                      ] as [DisplayColorMode, string][]
                    ).map(([id, label]) => (
                      <button
                        key={id}
                        className={`pill-btn ${
                          snap.settings.display_color_mode === id ? "active" : ""
                        }`}
                        onClick={() => updateSettings({ display_color_mode: id })}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                </div>
              </div>

              {/* Brightness, Night Dim & Standby Card */}
              <div className="card">
                <div className="card-header">
                  <div className="card-title">
                    <Moon size={14} />
                    屏幕亮度、夜间护眼与待机行为
                  </div>
                </div>

                <div className="slider-row">
                  <span style={{ fontSize: 11.5, color: "var(--ink-soft)", width: 72 }}>
                    日间亮度
                  </span>
                  <input
                    className="range-slider"
                    type="range"
                    min={10}
                    max={100}
                    value={snap.settings.lx04_brightness}
                    onChange={(e) => handleBrightness(Number(e.target.value))}
                  />
                  <span className="telemetry-mono" style={{ width: 36, textAlign: "right" }}>
                    {snap.settings.lx04_brightness}%
                  </span>
                </div>

                <div className="toggle-row">
                  <div className="toggle-label">
                    <span className="toggle-title">
                      夜间自动压暗背光（{snap.settings.night_dim_start_hour}:00 –{" "}
                      {snap.settings.night_dim_end_hour}:00 降至 {snap.settings.night_dim_brightness}%）
                    </span>
                    <span className="toggle-sub">
                      避免 LCD 屏幕在晚上过亮刺眼，兼顾床头/桌面夜间阅读舒适度
                    </span>
                  </div>
                  <button
                    className={`switch ${snap.settings.night_dim_enabled ? "on" : ""}`}
                    onClick={() =>
                      updateSettings({ night_dim_enabled: !snap.settings.night_dim_enabled })
                    }
                  />
                </div>

                <div className="toggle-row">
                  <div className="toggle-label">
                    <span className="toggle-title">Mac 休眠或离开工位时的小爱画面</span>
                    <span className="toggle-sub">优雅切换而不显示丑陋断网报错</span>
                  </div>
                  <div className="page-pills">
                    {(
                      [
                        ["clock", "极简暗夜时钟"],
                        ["dim", "微光屏保"],
                      ] as [string, string][]
                    ).map(([id, label]) => (
                      <button
                        key={id}
                        className={`pill-btn ${snap.settings.standby_mode === id ? "active" : ""}`}
                        onClick={() => updateSettings({ standby_mode: id })}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                </div>
              </div>

              {/* Animation & Background Habits */}
              <div className="card">
                <div className="card-header">
                  <div className="card-title">流畅微动效与后台习惯</div>
                </div>

                <div className="toggle-row">
                  <div className="toggle-label">
                    <span className="toggle-title">Working 流畅微动效（0.95 秒节奏 + 淡入淡出）</span>
                    <span className="toggle-sub">
                      Agent 干活时驱动极光轨道、动态波形与敲键盘动效；待机静默零刷新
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
                    <span className="toggle-title">插上公司 USB 线自动唤醒并拉起伴侣屏幕</span>
                    <span className="toggle-sub">
                      带音箱到工位插上数据线后自动建立 adb reverse 并切到 AI 看板
                    </span>
                  </div>
                  <button
                    className={`switch ${snap.settings.usb_auto_launch ? "on" : ""}`}
                    onClick={() =>
                      updateSettings({ usb_auto_launch: !snap.settings.usb_auto_launch })
                    }
                  />
                </div>

                <div className="toggle-row">
                  <div className="toggle-label">
                    <span className="toggle-title">本机 Codex 自动跟随</span>
                    <span className="toggle-sub">感知 Codex 任务开始、等你确认与完成，并显示它最新说的话、正在跑的命令和计划步骤</span>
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
                      只读同步 Cindy 活跃任务：最新说的话、正在做的动作和任务清单步骤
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
                    <span className="toggle-title">本机 Antigravity 自动跟随</span>
                    <span className="toggle-sub">
                      只读读取 Antigravity 本机对话：最新说的话、正在做的动作和步骤清单，不用装钩子
                    </span>
                  </div>
                  <button
                    className={`switch ${snap.settings.antigravity_auto_follow ? "on" : ""}`}
                    onClick={() =>
                      updateSettings({
                        antigravity_auto_follow: !snap.settings.antigravity_auto_follow,
                      })
                    }
                  />
                </div>

                <div className="toggle-row">
                  <div className="toggle-label">
                    <span className="toggle-title">本机 WorkBuddy 自动跟随</span>
                    <span className="toggle-sub">
                      只读读取 WorkBuddy 本机会话：进行中 / 等你批准 / 已完成、最新说的话、正在做的动作和步骤清单
                    </span>
                  </div>
                  <button
                    className={`switch ${snap.settings.workbuddy_auto_follow ? "on" : ""}`}
                    onClick={() =>
                      updateSettings({
                        workbuddy_auto_follow: !snap.settings.workbuddy_auto_follow,
                      })
                    }
                  />
                </div>

                <div className="toggle-row">
                  <div className="toggle-label">
                    <span className="toggle-title">macOS 开机自动启动</span>
                    <span className="toggle-sub">开机后安静驻留顶部菜单栏，不占 Dock</span>
                  </div>
                  <button
                    className={`switch ${snap.settings.launch_at_login ? "on" : ""}`}
                    onClick={() =>
                      updateSettings({ launch_at_login: !snap.settings.launch_at_login })
                    }
                  />
                </div>
              </div>

              {/* Speaker Chimes */}
              <div className="card">
                <div className="card-header">
                  <div className="card-title">
                    <Volume2 size={14} />
                    小爱内置喇叭轻柔提示音
                  </div>
                  <div style={{ display: "flex", gap: 6 }}>
                    <button className="btn" onClick={() => handleTestChime("done")}>
                      完成三和弦
                    </button>
                    <button className="btn" onClick={() => handleTestChime("waiting")}>
                      待确认双音
                    </button>
                    <button className="btn" onClick={() => handleTestChime("gift")}>
                      开箱琴音
                    </button>
                  </div>
                </div>

                <div className="toggle-row">
                  <div className="toggle-label">
                    <span className="toggle-title">启用小爱音箱喇叭提示音</span>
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
                    onChange={(e) => updateSettings({ sound_volume: Number(e.target.value) })}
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

              {/* AI Quota Visibility */}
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
                        {q.id === "workbuddy" && q.installed && (
                          <div className="field-row" style={{ margin: "4px 0 10px", alignItems: "center" }}>
                            <span style={{ fontSize: 11.5, color: "var(--ink-muted)", whiteSpace: "nowrap" }}>
                              套餐每月积分
                            </span>
                            <input
                              className="input"
                              type="number"
                              min={0}
                              placeholder="在 WorkBuddy 账户页查看，0 = 只显示用量"
                              defaultValue={snap.settings.workbuddy_monthly_credits || ""}
                              onBlur={(e) => {
                                const v = Math.max(0, Math.round(Number(e.target.value) || 0));
                                if (v !== snap.settings.workbuddy_monthly_credits)
                                  updateSettings(
                                    { workbuddy_monthly_credits: v },
                                    v ? "已按每月积分估算 WorkBuddy 剩余额度" : "WorkBuddy 只显示积分用量",
                                  );
                              }}
                            />
                          </div>
                        )}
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
                  全彩图片画廊 &amp; ⌘V 贴图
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
                  送礼工坊 · 开箱贺卡（14 款）
                </button>
              </div>

              {studioSubTab === "gallery" && (
                <>
                  <div className="card">
                    <div className="card-header">
                      <div className="card-title">
                        <ImagePlus size={15} />
                        全彩极速贴图 &amp; 800×480 电子相框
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
                        直接按 <span className="kbd">⌘V</span> 粘贴彩色截图 / 架构图，或拖拽照片到这里
                      </span>
                      <span className="paste-dropzone-sub">
                        原生 800×480 全彩渲染，左侧实时所见即所得；支持美术馆白边、拍立得装裱与定时相框轮播。
                      </span>
                    </div>
                  </div>

                  {selectedGalleryId && (
                    <div className="card">
                      <div className="card-header">
                        <div className="card-title">单图精修与推屏</div>
                        <div style={{ display: "flex", gap: 6 }}>
                          {galleryItems.length > 1 && (
                            <>
                              <button className="btn" onClick={() => handleStepGallery(-1)} disabled={busy}>
                                上一张
                              </button>
                              <button className="btn" onClick={() => handleStepGallery(1)} disabled={busy}>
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
                            推到小爱 LX04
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

                      <div className="segmented-3">
                        {(
                          [
                            ["color", "全彩原图直出", "释放 IPS 彩屏细腻色彩"],
                            ["document", "文档黑白锐化", "提亮纸底、强化架构图文字"],
                            ["photo", "银盐黑白胶片", "文艺 S 曲线灰阶质感"],
                          ] as [GalleryTone, string, string][]
                        ).map(([tId, tTitle, tSub]) => (
                          <button
                            key={tId}
                            className={`option-tile ${galleryTone === tId ? "active" : ""}`}
                            onClick={() => setGalleryTone(tId)}
                          >
                            <span className="option-tile-title">{tTitle}</span>
                            <span className="option-tile-sub">{tSub}</span>
                          </button>
                        ))}
                      </div>

                      <div className="segmented-3">
                        {(
                          [
                            ["borderless", "无边框满屏", "800×480 最大展示面积"],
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

                  <div className="card">
                    <div className="card-header">
                      <div className="card-title">我的图片库（{galleryItems.length} 张）</div>
                      {galleryItems.length > 0 && (
                        <span style={{ fontSize: 11, color: "var(--ink-muted)" }}>
                          处于画廊页时，双击小爱屏幕即可切下一张
                        </span>
                      )}
                    </div>
                    {galleryItems.length === 0 ? (
                      <p className="card-desc">
                        画廊还是空的——现在复制任意一张架构图或彩色照片，在这里按{" "}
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
                            >
                              {isLiveOnDevice && <span className="gallery-live-pill">屏幕上</span>}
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

                  <div className="card">
                    <div className="card-header">
                      <div className="card-title">电子相框轮播 &amp; 智能让路</div>
                    </div>
                    <div className="toggle-row">
                      <div className="toggle-label">
                        <span className="toggle-title">Agent 工作时自动切回状态页（智能让路）</span>
                        <span className="toggle-sub">
                          相框展示期间，一旦 AI Agent 开始干活或完成任务，自动切回看板提醒你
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
                        <span className="toggle-sub">把小爱 LX04 变成桌边全彩艺术相框</span>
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
                      送礼工坊 · 封存开箱彩屏贺卡（断网插电即见！）
                    </div>
                    <div style={{ display: "flex", gap: 6 }}>
                      <button className="btn" onClick={handlePushGiftCard} disabled={busy}>
                        仅预览推屏
                      </button>
                      <button
                        className="btn btn-primary"
                        onClick={handleRehearseGiftOnLx04}
                        disabled={busy || snap.device.status !== "connected"}
                        title="在已连接的小爱真机上完整试演一次开箱画面 + 15s 音乐响度（不锁机、不解绑）"
                      >
                        <Play size={12} />
                        真机试演开箱
                      </button>
                      {snap.device.gift_sealed && (
                        <button className="btn btn-ghost" onClick={handleClearGiftSeal} disabled={busy}>
                          解除封存
                        </button>
                      )}
                    </div>
                  </div>

                  {/* Gift Seal Workflow Callout */}
                  <div className="gift-seal-banner">
                    <div>
                      <div style={{ fontWeight: 700, fontSize: 13.5, marginBottom: 4 }}>
                        准备把这台装好软件的小爱送给朋友？
                      </div>
                      <div style={{ fontSize: 11.5, color: "#cbd5e1", lineHeight: 1.55 }}>
                        点击右侧按钮后：① 将这张 800×480 贺卡与<strong>你选中的这 1 首开箱配乐</strong>永久写入小爱本地存储（其余曲目仅留在 Mac 端，不占音箱空间）；② 自动解绑你的 Mac。朋友回家插电开机，<strong>断网即见贺卡，0.8 秒后配乐缓缓苏醒</strong>，轻触拆封即可连上她的 Mac！
                      </div>
                    </div>
                    <button
                      className="btn btn-accent"
                      onClick={handleSealGiftForFriend}
                      disabled={busy || snap.device.status !== "connected"}
                      style={{ flexShrink: 0 }}
                    >
                      <Gift size={14} />
                      封存开箱礼物并准备送出
                    </button>
                  </div>

                  <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap", marginBottom: 8 }}>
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
                        <span className="toggle-title">可选：附带一张彩色照片</span>
                        <span className="toggle-sub">
                          {FRAME_OPTIONS.find((f) => f.id === giftDraft.frame)?.photo === false
                            ? "当前款式不显示照片，换一款即可"
                            : "800×480 原彩高清嵌入贺卡，支持合影与风景照"}
                        </span>
                      </div>
                      <div style={{ display: "flex", gap: 6 }}>
                        <label className="btn" style={{ cursor: "pointer" }}>
                          选择照片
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

                    {/* Built-in 15s Opening Soundtrack Library & Custom Audio Import */}
                    <div className="gift-music-box">
                      <div className="gift-music-head">
                        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                          <Music size={14} color="var(--accent)" />
                          <span style={{ fontWeight: 700, fontSize: 12.5 }}>
                            开箱苏醒配乐（内置 6 首 15 秒黄金版 · 封存时仅传所选 1 首进音箱）
                          </span>
                        </div>
                        <button
                          className={`btn btn-ghost ${giftDraft.music_id === "none" ? "active" : ""}`}
                          style={{ padding: "3px 9px", fontSize: 11 }}
                          onClick={() => {
                            stopGiftAudioPreview();
                            setGiftDraft((p) => ({ ...p, music_id: "none" }));
                          }}
                        >
                          <VolumeX size={12} />
                          静音开箱
                        </button>
                      </div>

                      <div className="gift-music-grid">
                        {giftMusicList.map((track) => {
                          const selected = giftDraft.music_id === track.id;
                          const playing = playingMusicId === track.id;
                          return (
                            <div
                              key={track.id}
                              role="button"
                              tabIndex={0}
                              className={`gift-music-tile ${selected ? "active" : ""}`}
                              onClick={() => setGiftDraft((p) => ({ ...p, music_id: track.id }))}
                            >
                              <div className="gift-music-tile-top">
                                <span className="gift-music-title">{track.title}</span>
                                <span className="gift-music-tag">{track.tag}</span>
                              </div>
                              <div className="gift-music-sub">{track.subtitle}</div>
                              <div className="gift-music-actions">
                                <span className="gift-music-size">
                                  {Math.round(track.size_bytes / 1024)} KB
                                </span>
                                <button
                                  type="button"
                                  className={`btn ${playing ? "btn-accent" : ""}`}
                                  style={{ padding: "3px 9px", fontSize: 11 }}
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    setGiftDraft((p) => ({ ...p, music_id: track.id }));
                                    void togglePlayGiftMusic(track.id);
                                  }}
                                >
                                  {playing ? <Square size={10} /> : <Play size={10} />}
                                  {playing ? "停止" : "试听"}
                                </button>
                              </div>
                            </div>
                          );
                        })}
                      </div>

                      {/* Custom local audio import row */}
                      <div className={`gift-custom-audio-row ${giftDraft.music_id === "custom" ? "active" : ""}`}>
                        <div className="toggle-label">
                          <span className="toggle-title" style={{ fontSize: 12 }}>
                            {giftDraft.custom_audio_name
                              ? `已导入自定义音频：${giftDraft.custom_audio_name}`
                              : "或导入电脑本地音频（MP3 / M4A / WAV）"}
                          </span>
                          <label className="gift-trim-check">
                            <input
                              type="checkbox"
                              checked={trimCustomTo15s}
                              onChange={(e) => setTrimCustomTo15s(e.target.checked)}
                            />
                            导入时自动裁剪为 15 秒并加渐入渐出
                          </label>
                        </div>
                        <div style={{ display: "flex", gap: 6, alignItems: "center", flexShrink: 0 }}>
                          {(giftDraft.custom_audio_base64 || giftDraft.custom_audio_name) && (
                            <button
                              type="button"
                              className={`btn ${playingMusicId === "custom" ? "btn-accent" : ""}`}
                              style={{ padding: "4px 10px", fontSize: 11.5 }}
                              onClick={() => {
                                setGiftDraft((p) => ({ ...p, music_id: "custom" }));
                                void togglePlayGiftMusic("custom");
                              }}
                            >
                              {playingMusicId === "custom" ? <Square size={11} /> : <Play size={11} />}
                              {playingMusicId === "custom" ? "停止" : "试听"}
                            </button>
                          )}
                          <label className="btn" style={{ cursor: "pointer", padding: "4px 10px", fontSize: 11.5 }}>
                            <Upload size={11} />
                            {importingAudio ? "处理中…" : "导入音频"}
                            <input
                              type="file"
                              accept="audio/mpeg,audio/mp4,audio/x-m4a,audio/aac,audio/wav,audio/ogg,.mp3,.m4a,.wav,.aac,.ogg"
                              style={{ display: "none" }}
                              disabled={importingAudio}
                              onChange={handleCustomAudioUpload}
                            />
                          </label>
                          {(giftDraft.custom_audio_base64 || giftDraft.custom_audio_name) && (
                            <button
                              type="button"
                              className="btn btn-ghost"
                              style={{ padding: "4px 8px", fontSize: 11 }}
                              onClick={() => {
                                if (playingMusicId === "custom") stopGiftAudioPreview();
                                setGiftDraft((p) => ({
                                  ...p,
                                  music_id: p.music_id === "custom" ? "nebula_15s" : p.music_id,
                                  custom_audio_name: null,
                                  custom_audio_base64: null,
                                }));
                              }}
                            >
                              清除
                            </button>
                          )}
                        </div>
                      </div>

                      {/* Unboxing Volume Calibration Slider */}
                      {giftDraft.music_id !== "none" && (
                        <div className="gift-volume-row">
                          <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                            <Volume2 size={13} color="var(--ink-soft)" />
                            <span style={{ fontSize: 12, fontWeight: 600 }}>
                              开箱校准音量：{giftDraft.music_volume}%
                            </span>
                            <span style={{ fontSize: 11, color: "var(--ink-muted)" }}>
                              （通电播放前自动校准音箱媒体音量，防静音或过响）
                            </span>
                          </div>
                          <input
                            type="range"
                            min={10}
                            max={100}
                            step={5}
                            value={giftDraft.music_volume}
                            onChange={(e) => {
                              const v = Number(e.target.value);
                              setGiftDraft((p) => ({ ...p, music_volume: v }));
                              if (audioPreviewRef.current) {
                                audioPreviewRef.current.volume = Math.max(0.05, Math.min(1, v / 100));
                              }
                            }}
                            style={{ width: 150, accentColor: "var(--accent)" }}
                          />
                        </div>
                      )}
                    </div>
                  </div>
                </div>
              )}
            </>
          )}

          {tab === "toolbox" && (
            <Lx04Toolbox snap={snap} onSnapshot={setSnap} showToast={showToast} />
          )}

          {tab === "help" && (
            <>
              <div className="card">
                <div className="card-header">
                  <div className="card-title">小爱 LX04 触屏手势速查 &amp; 语音共存</div>
                </div>
                <div className="faq-grid">
                  <div className="faq-item">
                    <span className="faq-q">左右滑动屏幕</span>
                    <span className="faq-a">
                      在 <strong>① 综合总览</strong> ↔ <strong>② 任务时间线</strong> ↔{" "}
                      <strong>③ 额度重置详情</strong> ↔ <strong>④ 全彩图片画廊</strong> 之间流畅切换。
                    </span>
                  </div>
                  <div className="faq-item">
                    <span className="faq-q">上下滑动屏幕</span>
                    <span className="faq-a">
                      直接在音箱屏幕上切换 16 套精选皮肤（包含 4 套原生 800×480 全彩主题），Mac 端同步更新。
                    </span>
                  </div>
                  <div className="faq-item">
                    <span className="faq-q">轻触 / 双击屏幕</span>
                    <span className="faq-a">
                      <strong>轻触一次</strong>呼出半透明快捷操作栏（切页、亮度、配对 Wi-Fi、返回小爱主页，5 秒自动隐藏）；<strong>双击</strong>立即刷新额度并标已读（画廊页切下一张）。
                    </span>
                  </div>
                  <div className="faq-item">
                    <span className="faq-q">还能正常喊「小爱同学」吗？</span>
                    <span className="faq-a">
                      完全可以！伴侣 APK 仅占约 12MB 内存，不替换原厂语音服务；喊「小爱同学」会正常响应，说完话自动退回你的 AI 桌搭看板。
                    </span>
                  </div>
                </div>
              </div>

              <div className="card">
                <div className="card-header">
                  <div className="card-title">全场景使用指南（到手首装 · 家里 · 公司 · 送朋友）</div>
                </div>
                <div className="faq-grid">
                  <div className="faq-item">
                    <span className="faq-q">① 闲鱼拿到 LX04 后第一步做什么？</span>
                    <span className="faq-a">
                      用一根<strong>支持数据传输</strong>的 Type-C 转 Micro-USB 线把 LX04 接到 Mac → 在音箱弹窗点「始终允许 USB 调试」→ 打开本软件<strong>「音箱工具箱」</strong>点一次<strong>「一键安装伴侣 APK 并点亮屏幕」</strong>即可全部搞定（已内置 ADB，免装命令行）。
                    </span>
                  </div>
                  <div className="faq-item">
                    <span className="faq-q">② 在公司怎么绕开企业 802.1X Wi-Fi？</span>
                    <span className="faq-a">
                      公司工位把数据线插到 Mac（或带电源的扩展坞），本软件每 3 秒自动维持{" "}
                      <code>adb reverse</code> USB 极速通道并自动拉起伴侣画面，<strong>小爱完全不需要连公司 Wi-Fi</strong>！
                    </span>
                  </div>
                  <div className="faq-item">
                    <span className="faq-q">③ 在家里怎么纯无线用？</span>
                    <span className="faq-a">
                      插墙上原装 5V/2A 电源、连上家里 Wi-Fi 即可。Mac 与小爱会通过局域网 UDP 47892 自动找到彼此并秒连，换路由器或 DHCP 改 IP 也能自动重连，一根线都不用接电脑。
                    </span>
                  </div>
                  <div className="faq-item">
                    <span className="faq-q">④ 装好软件当礼物送朋友，朋友怎么上手？</span>
                    <span className="faq-a">
                      送出前：先用你的 Mac 给音箱装好 APK → 去<strong>「画廊与送礼 → 送礼工坊」</strong>写好贺卡点<strong>「封存开箱礼物并准备送出」</strong> → 拔电装盒，顺便把 Mac 安装包 <code>.dmg</code> 和上手卡片发给朋友。朋友回家插电开机，第一眼就会看到你的专属贺卡，轻触屏幕连上家里 Wi-Fi 再打开 Mac 软件就自动连上了，<strong>全程不需要数据线和 ADB</strong>！
                    </span>
                  </div>
                </div>
              </div>
            </>
          )}
        </section>
      </main>

      <footer className="footer-bar">
        <span>
          <span className="kbd">⌘W</span> 收回顶部菜单栏 &nbsp;·&nbsp;{" "}
          <span className="kbd">⌘Q</span> 彻底退出 &nbsp;·&nbsp; 小爱触屏上下滑动直接换皮肤
        </span>
        <span>小爱触屏音箱 LX04 · 800×480 IPS · USB + Wi-Fi 无缝切换</span>
      </footer>

      {toast && <div className="toast">{toast}</div>}
    </div>
  );
}
