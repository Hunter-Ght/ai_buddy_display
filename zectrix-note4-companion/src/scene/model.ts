// Scene data (same JSON the speaker receives from /lx04/scene) and a character-art cache.
import { invoke } from "@tauri-apps/api/core";
import { parseColor, RGBA } from "./motion";

export interface Palette {
  bg: RGBA;
  surface: RGBA;
  halo: RGBA;
  ink: RGBA;
  muted: RGBA;
  line: RGBA;
  accent: RGBA;
  ok: RGBA;
  alert: RGBA;
  error: RGBA;
  track: RGBA;
}

const DEFAULT_PALETTE: Palette = {
  bg: [247, 245, 240, 1],
  surface: [255, 255, 255, 1],
  halo: [241, 230, 214, 1],
  ink: [26, 26, 24, 1],
  muted: [119, 115, 108, 1],
  line: [222, 218, 210, 1],
  accent: [227, 110, 30, 1],
  ok: [46, 132, 88, 1],
  alert: [217, 72, 15, 1],
  error: [201, 59, 59, 1],
  track: [236, 232, 224, 1],
};

export function parsePalette(raw: Record<string, string> | undefined, fallback = DEFAULT_PALETTE): Palette {
  if (!raw) return fallback;
  const out = { ...DEFAULT_PALETTE };
  (Object.keys(DEFAULT_PALETTE) as (keyof Palette)[]).forEach((k) => {
    out[k] = parseColor(raw[k], DEFAULT_PALETTE[k]);
  });
  return out;
}

export function stateColor(p: Palette, state: string): RGBA {
  switch (state) {
    case "done":
      return p.ok;
    case "waiting":
      return p.alert;
    case "error":
      return p.error;
    case "working":
      return p.accent;
    default:
      return p.muted;
  }
}

export interface BlinkPatch {
  file: string;
  x: number;
  y: number;
}

export interface CharacterDef {
  id: string;
  name: string;
  sprites: Record<string, string>;
  blink: Record<string, BlinkPatch[]>;
  lines: Record<string, string[]>;
  rect: [number, number, number, number]; // x, y, w, h in 800×480
  palette: Palette;
}

export const spriteFor = (d: CharacterDef, state: string) => d.sprites[state] ?? d.sprites.idle;
export const linesFor = (d: CharacterDef, state: string) =>
  d.lines[state]?.length ? d.lines[state] : [""];

export interface Window {
  label: string;
  pct: number;
  reset: number | null;
}

export interface Quota {
  id: string;
  name: string;
  short: string;
  plan: string | null;
  primary: Window | null;
  secondary: Window | null;
}

export interface Job {
  id: string;
  agent: string;
  ws: string;
  title: string;
  detail: string;
  /** Latest sentence worth reading (question / error / what it last said). */
  say: string;
  /** What it is doing right now ("运行 cargo test"). */
  act: string;
  /** Its own checklist, null when it has none. */
  steps: { done: number; total: number; cur: string } | null;
  state: string;
  /** wait, fail, fresh, run or seen. */
  lane: string;
  start: number;
  upd: number;
  end: number | null;
}

export const jobWho = (j: Job) => (j.ws ? `${j.agent} · ${j.ws}` : j.agent);

/** The line to show first: what it said, else the legacy detail, else the title. */
export const jobHeadline = (j: Job) => j.say?.trim() || j.detail?.trim() || j.title.trim();

export interface Scene {
  now: number;
  receivedAt: number; // performance.now() when parsed
  theme: string;
  palette: Palette;
  pages: string[];
  status: { state: string; agent?: string; title?: string; detail?: string; since?: number; active: number };
  character: { id: string; state: string; sprite: string; line: string } | null;
  companion: string;
  /** The buddy every layout uses. */
  buddy: string;
  /** "focus" = the speaker draws the 焦点卡 itself instead of the hero picture. */
  heroKind: string;
  jobs: Job[];
  dense: boolean;
  characters: Record<string, CharacterDef>;
  today: {
    day_start: number;
    done: number;
    count: number;
    work_secs: number;
    longest_secs: number;
    segments: { agent: string; state: string; start: number; end: number }[];
    recent: { agent: string; title: string; state: string; ts: number }[];
  };
  quotas: Quota[];
  prefs: {
    sound: boolean;
    volume: number;
    dnd: [number, number] | null;
    night: [number, number] | null;
    tz: number;
    scheme: string;
  };
  heroB64: string | null;
  galleryB64: string | null;
  /** Shown from the copy the speaker keeps while no computer is connected. */
  offline?: boolean;
  /** Mac time the kept data is from (offline only). */
  syncedAt?: number;
  /** Offline on a sealed gift: only the buddy. */
  giftOffline?: boolean;
  /** "没连上电脑" / "电脑睡着了". */
  offlineNote?: string;
}

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export function parseScene(payload: any): Scene {
  const s = payload.scene;
  const palette = parsePalette(s.palette);
  const characters: Record<string, CharacterDef> = {};
  for (const [id, c] of Object.entries<any>(s.characters ?? {})) {
    characters[id] = {
      id,
      name: c.name ?? id,
      sprites: c.sprites ?? {},
      blink: c.blink ?? {},
      lines: c.lines ?? {},
      rect: c.rect ?? [16, 70, 342, 410],
      palette: parsePalette(c.palette, palette),
    };
  }
  return {
    now: s.now,
    receivedAt: performance.now(),
    theme: s.theme,
    palette,
    pages: s.pages?.length ? s.pages : ["hero"],
    status: { active: 0, ...s.status },
    character: s.character ?? null,
    companion: s.companion ?? "lulu",
    buddy: s.buddy ?? s.companion ?? "lulu",
    heroKind: s.hero_kind ?? "picture",
    jobs: (s.jobs ?? []).map((j: any) => ({ ...j, ws: j.ws ?? "", detail: j.detail ?? "", say: j.say ?? "", act: j.act ?? "", steps: j.steps ?? null, end: j.end ?? null })),
    dense: !!s.dense,
    characters,
    today: s.today,
    quotas: s.quotas ?? [],
    prefs: {
      sound: s.prefs?.sound ?? true,
      volume: s.prefs?.volume ?? 60,
      dnd: s.prefs?.dnd ?? null,
      night: s.prefs?.night ?? null,
      tz: s.prefs?.tz ?? -new Date().getTimezoneOffset() * 60,
      scheme: s.prefs?.scheme ?? "auto",
    },
    heroB64: payload.layers?.hero ?? null,
    galleryB64: payload.layers?.gallery ?? null,
  };
}

/**
 * The offline scene the speaker shows when no computer is connected (same rules as
 * Scene.goOffline on the speaker): jobs and their status go, pictures from the Mac go, Today /
 * Quota stay as "data as of" pages, a sealed gift keeps only the buddy.
 */
export function goOffline(s: Scene, gift = false, note = "没连上电脑"): Scene {
  const keep = s.pages.filter(
    (k, i, all) => all.indexOf(k) === i && (k === "hero" || k === "companion" || (!gift && (k === "today" || k === "quota"))),
  );
  if (!keep.includes("hero")) keep.unshift("hero");
  return {
    ...s,
    offline: true,
    giftOffline: gift,
    offlineNote: note,
    syncedAt: s.now,
    heroKind: "focus",
    character: null,
    heroB64: null,
    galleryB64: null,
    jobs: [],
    dense: false,
    status: { state: "idle", active: 0 },
    pages: keep,
    quotas: gift ? [] : s.quotas,
    today: gift ? { day_start: 0, done: 0, count: 0, work_secs: 0, longest_secs: 0, segments: [], recent: [] } : s.today,
  };
}

/** "14:20", or "12/3 14:20" when the kept data is from another day (same clock as the rest). */
export function syncedLabel(s: Scene): string {
  const a = new Date((s.syncedAt ?? s.now) * 1000);
  const b = new Date(sceneNowSec(s) * 1000);
  const hm = `${String(a.getHours()).padStart(2, "0")}:${String(a.getMinutes()).padStart(2, "0")}`;
  return a.toDateString() === b.toDateString() ? hm : `${a.getMonth() + 1}/${a.getDate()} ${hm}`;
}

export const sceneNowSec = (s: Scene) => s.now + Math.floor((performance.now() - s.receivedAt) / 1000);

const inWindow = (w: [number, number] | null, hour: number) =>
  !!w && w[0] !== w[1] && (w[0] < w[1] ? hour >= w[0] && hour < w[1] : hour >= w[0] || hour < w[1]);

/** Hour of day on the Mac's clock (same rule as the speaker). */
export const sceneHour = (s: Scene) => Math.floor(((((sceneNowSec(s) + s.prefs.tz) % 86400) + 86400) % 86400) / 3600);
export const sceneIsNight = (s: Scene) => inWindow(s.prefs.night, sceneHour(s));
/** Volume 0–100 for UI sounds; 0 while muted or in do-not-disturb. */
export const sceneUiVolume = (s: Scene) =>
  !s.prefs.sound || inWindow(s.prefs.dnd, sceneHour(s)) ? 0 : s.prefs.volume;

/** Character art loaded on demand from the Mac app (same files the speaker downloads). */
class AssetCache {
  private images = new Map<string, HTMLImageElement>();
  private pending = new Set<string>();

  get(name: string | undefined): HTMLImageElement | null {
    if (!name) return null;
    const img = this.images.get(name);
    if (img && img.complete && img.naturalWidth > 0) return img;
    if (!img && !this.pending.has(name)) {
      this.pending.add(name);
      invoke<string>("get_scene_asset", { name })
        .then((b64) => {
          const el = new Image();
          el.src = `data:image/png;base64,${b64}`;
          this.images.set(name, el);
        })
        .catch(() => undefined)
        .finally(() => this.pending.delete(name));
    }
    return null;
  }
}

export const assets = new AssetCache();

export function imageFromB64(b64: string | null): HTMLImageElement | null {
  if (!b64) return null;
  const el = new Image();
  el.src = `data:image/png;base64,${b64}`;
  return el;
}
