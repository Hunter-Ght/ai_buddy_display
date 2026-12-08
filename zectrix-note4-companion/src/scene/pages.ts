// Port of the speaker app's scene pages (HeroPage / TodayPage / QuotaPage / CompanionPage /
// ImagePage). Same 800×480 layout, timings and colours, drawn on an HTML canvas.
import { CharacterActor, voice } from "./actor";
import {
  CharacterDef,
  imageFromB64,
  linesFor,
  Palette,
  Scene,
  sceneHour,
  sceneIsNight,
  sceneNowSec,
  sceneUiVolume,
  stateColor,
  syncedLabel,
} from "./model";
import { playSfx } from "./sfx";
import {
  clamp,
  easeInOutSine,
  easeOutBack,
  easeOutCubic,
  easeOutQuint,
  lerp,
  progress,
  RGBA,
  rgba,
  Spring,
} from "./motion";

export const W = 800;
export const H = 480;
export const FONT = `-apple-system, "PingFang SC", "Helvetica Neue", "Noto Sans CJK SC", sans-serif`;

export type Ctx = CanvasRenderingContext2D;

export function font(ctx: Ctx, size: number, weight: 400 | 500 | 700, color: string) {
  ctx.font = `${weight} ${size}px ${FONT}`;
  ctx.fillStyle = color;
  ctx.textAlign = "left";
  ctx.textBaseline = "alphabetic";
}

// Cut text is remembered per font / width: the same headline is drawn 30 times a second, and
// measuring long Chinese lines every frame was most of a frame's cost.
const fitCache = new Map<string, string>();

export function fit(ctx: Ctx, s: string, max: number) {
  if (!s) return "";
  const key = `${ctx.font}\u0001${max}\u0001${s}`;
  const hit = fitCache.get(key);
  if (hit !== undefined) return hit;
  const out = fitUncached(ctx, s, max);
  if (fitCache.size > 256) fitCache.clear();
  fitCache.set(key, out);
  return out;
}

function fitUncached(ctx: Ctx, s: string, max: number) {
  if (ctx.measureText(s).width <= max) return s;
  let lo = 0;
  let hi = s.length;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (ctx.measureText(s.slice(0, mid) + "…").width <= max) lo = mid;
    else hi = mid - 1;
  }
  return s.slice(0, lo) + "…";
}

export function text(ctx: Ctx, s: string, x: number, y: number, max: number, align: CanvasTextAlign = "left") {
  ctx.textAlign = align;
  ctx.fillText(fit(ctx, s, max), x, y);
  ctx.textAlign = "left";
}

export function roundRect(ctx: Ctx, x: number, y: number, w: number, h: number, r: number) {
  const rr = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + rr, y);
  ctx.arcTo(x + w, y, x + w, y + h, rr);
  ctx.arcTo(x + w, y + h, x, y + h, rr);
  ctx.arcTo(x, y + h, x, y, rr);
  ctx.arcTo(x, y, x + w, y, rr);
  ctx.closePath();
}

const pad2 = (n: number) => String(n).padStart(2, "0");
export function hhmm(unix: number) {
  const d = new Date(unix * 1000);
  return `${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}

function stateVerb(state: string) {
  switch (state) {
    case "working":
      return "正在工作";
    case "waiting":
      return "等你确认";
    case "done":
      return "完成了";
    case "error":
      return "遇到问题";
    default:
      return "休息中";
  }
}

function agentColor(agent: string, p: Palette): RGBA {
  const a = (agent ?? "").toLowerCase();
  if (a.includes("claude")) return [217, 119, 87, 1];
  if (a.includes("codex")) return [62, 123, 246, 1];
  if (a.includes("antigravity") || a.includes("gemini")) return [31, 166, 122, 1];
  if (a.includes("cindy")) return [139, 92, 246, 1];
  const fallback = [p.accent, p.ok, p.alert, [124, 111, 217, 1] as RGBA];
  let h = 0;
  for (let i = 0; i < a.length; i++) h = (h * 31 + a.charCodeAt(i)) | 0;
  return fallback[Math.abs(h) % fallback.length];
}

/** Odometer number centred on cx (current ctx.font): digits roll as the value glides. */
export function odometer(ctx: Ctx, value: number, cx: number, baseline: number, size: number, color: RGBA, alpha: number) {
  const v = Math.max(0, value);
  const digits = Math.max(1, String(Math.max(Math.round(v), Math.ceil(v))).length);
  const dw = ctx.measureText("0").width;
  const total = dw * digits;
  const x = cx - total / 2;
  ctx.save();
  ctx.beginPath();
  ctx.rect(x - 2, baseline - size * 0.92, total + 4, size * 1.12);
  ctx.clip();
  ctx.textAlign = "center";
  for (let i = 0; i < digits; i++) {
    const place = 10 ** (digits - 1 - i);
    const col = v / place;
    const d = Math.floor(col) % 10;
    const below = v % place;
    let frac = place === 1 ? col - Math.floor(col) : below > place - 1 ? below - (place - 1) : 0;
    frac = easeInOutSine(frac);
    const dx = x + dw * (i + 0.5);
    const shift = frac * size;
    if (!(i < digits - 1 && v < place)) {
      ctx.fillStyle = rgba(color, alpha * (1 - frac));
      ctx.fillText(String(d), dx, baseline - shift);
    }
    if (frac > 0.01) {
      ctx.fillStyle = rgba(color, alpha * frac);
      ctx.fillText(String((d + 1) % 10), dx, baseline + size - shift);
    }
  }
  ctx.restore();
  return total;
}

/** Last finger-down anywhere on the preview (night frame-rate and sleep rules). */
export const touchState = { lastTouchAt: performance.now() };
let greetedDay = -1;

export abstract class Page {
  scene!: Scene;
  pal!: Palette;
  enterAt = performance.now();
  host: { confirm(): void; action(a: string): void } | null = null;
  onPress(_x: number, _y: number) {}
  onPressEnd() {}
  onHold(_x: number, _y: number) {
    return false;
  }
  onDragStart(_x: number, _y: number, _dx: number, _dy: number) {
    return false;
  }
  onOwnedMove(_x: number, _y: number) {}
  onOwnedEnd(_x: number, _y: number, _vx: number, _vy: number) {}
  sfx(kind: string, pitch: number) {
    if (this.scene) playSfx(kind, pitch, Math.round(sceneUiVolume(this.scene) * 0.55));
  }
  protected morningGreeting() {
    if (!this.scene) return null;
    const day = Math.floor((sceneNowSec(this.scene) + this.scene.prefs.tz) / 86400);
    const hour = sceneHour(this.scene);
    if (day === greetedDay || hour < 5 || hour > 10) return null;
    greetedDay = day;
    return "早上好！";
  }
  bind(s: Scene, animate: boolean) {
    this.scene = s;
    this.pal = s.palette;
    this.onBind(s, animate);
    this.staticMaybeAnimating();
  }

  // Layered drawing (same as the speaker's ScenePage): pages that support it draw their static
  // parts once into a cached canvas (pass 1) and only the live parts every frame (pass 2);
  // pass 0 draws everything, used whenever a static part is animating.
  pass: 0 | 1 | 2 = 0;
  /** Set by the page in pass 0 / 1: a static part is animating right now. */
  staticBusy = true;
  staticVersion = 1;
  layered() {
    return false;
  }
  /** Static content changed (a label, a minute): re-cache, no animation implied. */
  staticDirty() {
    this.staticVersion++;
  }
  /** Something may have started animating (new data, a touch): draw one full frame to see. */
  staticMaybeAnimating() {
    this.staticVersion++;
    this.staticBusy = true;
  }
  protected onBind(_s: Scene, _animate: boolean) {}
  onEnter() {
    this.enterAt = performance.now();
  }
  background(): RGBA {
    return this.pal.bg;
  }
  abstract draw(ctx: Ctx, now: number): void;
  onTap(_x: number, _y: number) {
    return false;
  }
  onLongPress(_x: number, _y: number) {
    return false;
  }
  protected stagger(now: number, i: number, step: number, dur: number) {
    return easeOutCubic(progress(now, this.enterAt, 60 + i * step, dur));
  }
}

// ---------------------------------------------------------------------------------------------

export class HeroPage extends Page {
  private actor = new CharacterActor();
  private lastState: string | null = null;
  private toast: string | null = null;
  private toastColor: RGBA = [0, 0, 0, 1];
  private toastAt = -1;
  private pill = { x: 0, y: 0, w: 0, h: 0 };
  private pillPress = new Spring(0, 600, 22);
  private pillPressed = false;
  private waitingEndedAt = -1;
  private waitingSince = -1;
  private saying: string | null = null;
  private sayAt = -1;

  constructor() {
    super();
    this.actor.listener = {
      sound: (k) => this.sfx(k, voice(this.actor.currentId())),
      say: (l) => {
        this.saying = this.morningGreeting() ?? l;
        this.sayAt = performance.now();
      },
    };
  }
  private hero: HTMLImageElement | null = null;
  private old: HTMLImageElement | null = null;
  private heroAt = 0;
  private heroB64: string | null = null;
  private active = false;

  setActive(on: boolean) {
    this.active = on;
  }

  protected onBind(s: Scene, animate: boolean) {
    if (s.heroB64 && s.heroB64 !== this.heroB64) {
      this.heroB64 = s.heroB64;
      this.old = this.hero;
      this.hero = imageFromB64(s.heroB64);
      this.heroAt = performance.now();
    }
    const hc = s.character;
    const def = hc ? s.characters[hc.id] : undefined;
    if (hc && def) {
      const [x, y, w, h] = def.rect;
      this.actor.setBounds(x, y, w, h);
      this.actor.setColors(def.palette.accent, def.palette.ink);
      this.actor.setCharacter(def, hc.state, animate && this.active);
    } else {
      this.actor.setCharacter(null, "idle", false);
    }
    const st = s.status.state;
    const now = performance.now();
    if (this.lastState !== null && this.lastState !== st && animate && st !== "idle") {
      this.toast = (s.status.agent ? `${s.status.agent} ` : "") + stateVerb(st);
      this.toastColor = stateColor(s.palette, st);
      this.toastAt = now;
    }
    if (st === "waiting") {
      if (this.lastState !== "waiting") {
        this.waitingSince = now;
        this.waitingEndedAt = -1;
        this.pill.w = 0;
      }
    } else if (this.lastState === "waiting") {
      this.waitingEndedAt = now;
    }
    this.lastState = st;
  }

  onEnter() {
    super.onEnter();
    if (this.scene?.character) this.actor.entrance();
  }

  draw(ctx: Ctx, now: number) {
    const f = this.old ? progress(now, this.heroAt, 0, 280) : 1;
    if (this.old && f < 1 && this.old.complete) ctx.drawImage(this.old, 0, 0, W, H);
    else this.old = null;
    if (this.hero?.complete && this.hero.naturalWidth) {
      ctx.globalAlpha = easeInOutSine(f);
      ctx.drawImage(this.hero, 0, 0, W, H);
      ctx.globalAlpha = 1;
    }
    if (this.scene.character) {
      this.actor.setNight(sceneIsNight(this.scene));
      this.actor.draw(ctx, now);
      this.drawSaying(ctx, now);
    }
    this.drawWaitingPill(ctx, now);
    this.drawToast(ctx, now);
  }

  private drawSaying(ctx: Ctx, now: number) {
    if (!this.saying || this.sayAt < 0) return;
    const SAY_MS = 2300;
    if (now - this.sayAt > SAY_MS) {
      this.saying = null;
      return;
    }
    const s = easeOutBack(progress(now, this.sayAt, 0, 320)) * (1 - progress(now, this.sayAt, SAY_MS - 260, 260));
    if (s <= 0.01) return;
    const p = this.pal;
    const sr = this.actor.spriteRect();
    font(ctx, 24, 700, rgba(p.ink));
    const tw = Math.min(ctx.measureText(this.saying).width, 300);
    const bw = tw + 40;
    const bh = 52;
    const cx = clamp(sr.x + sr.w / 2 + sr.w * 0.18, bw / 2 + 12, W - bw / 2 - 12);
    const by = Math.max(14, sr.y + sr.h * 0.04 - bh - 10);
    ctx.save();
    const ox = cx - bw * 0.2;
    const oy = by + bh + 12;
    ctx.translate(ox, oy);
    ctx.scale(s, s);
    ctx.translate(-ox, -oy);
    ctx.fillStyle = rgba(p.surface);
    ctx.strokeStyle = rgba(p.ink);
    ctx.lineWidth = 3;
    ctx.lineJoin = "round";
    ctx.beginPath();
    ctx.moveTo(cx - bw * 0.22, by + bh - 6);
    ctx.lineTo(cx - bw * 0.3, by + bh + 14);
    ctx.lineTo(cx - bw * 0.06, by + bh - 4);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
    roundRect(ctx, cx - bw / 2, by, bw, bh, bh / 2);
    ctx.fill();
    ctx.stroke();
    ctx.fillRect(cx - bw * 0.24, by + bh - 8, bw * 0.2, 6.5);
    font(ctx, 24, 700, rgba(p.ink));
    text(ctx, this.saying, cx, by + 34, 300, "center");
    ctx.restore();
  }

  private drawToast(ctx: Ctx, now: number) {
    const TOAST_MS = 3200;
    if (!this.toast || this.toastAt < 0) return;
    const age = now - this.toastAt;
    if (age > TOAST_MS) {
      this.toast = null;
      return;
    }
    const p = this.pal;
    const inn = easeOutBack(progress(now, this.toastAt, 0, 460));
    const out = easeOutCubic(progress(now, this.toastAt, TOAST_MS - 320, 320));
    const y = -70 + 88 * inn - 88 * out;
    font(ctx, 22, 700, rgba(p.ink));
    const tw = Math.min(ctx.measureText(this.toast).width, 420);
    const w = tw + 70;
    const h = 48;
    const x = W / 2 - w / 2;
    ctx.fillStyle = "rgba(0,0,0,0.10)";
    roundRect(ctx, x, y + 3, w, h, h / 2);
    ctx.fill();
    ctx.fillStyle = rgba(p.surface);
    roundRect(ctx, x, y, w, h, h / 2);
    ctx.fill();
    ctx.strokeStyle = rgba(p.ink, 0.12);
    ctx.lineWidth = 2;
    ctx.stroke();
    const pulse = 0.5 + 0.5 * Math.sin((age / 1000) * 2 * Math.PI * 1.2);
    ctx.fillStyle = rgba(this.toastColor, 0.25 * pulse);
    ctx.beginPath();
    ctx.arc(x + 30, y + h / 2, 10 + 3 * pulse, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = rgba(this.toastColor);
    ctx.beginPath();
    ctx.arc(x + 30, y + h / 2, 7, 0, Math.PI * 2);
    ctx.fill();
    font(ctx, 22, 700, rgba(p.ink));
    text(ctx, this.toast, x + 48, y + h / 2 + 8, tw);
  }

  private drawWaitingPill(ctx: Ctx, now: number) {
    // Job boards already show who is waiting, and the pill would cover their bottom row.
    if (this.waitingSince < 0 || (!this.scene.character && this.scene.dense)) {
      this.pill = { x: 0, y: 0, w: 0, h: 0 };
      return;
    }
    const p = this.pal;
    this.pillPress.step(0.016);
    const inn = easeOutBack(progress(now, this.waitingSince, 250, 480));
    const gone = this.waitingEndedAt < 0 ? 0 : easeOutCubic(progress(now, this.waitingEndedAt, 0, 360));
    if (gone >= 1) {
      this.waitingSince = -1;
      this.pill.w = 0;
      return;
    }
    const a = inn * (1 - gone);
    if (a <= 0.01) return;
    const label = "刷新状态";
    font(ctx, 20, 700, "#fff");
    const w = ctx.measureText(label).width + 52;
    const h = 46;
    if (this.scene.character) {
      const sr = this.actor.spriteRect();
      const cx = clamp(sr.x + sr.w / 2, w / 2 + 16, W - w / 2 - 16);
      const bottom = Math.min(H - 12, sr.y + sr.h + 6);
      this.pill = { x: cx - w / 2, y: bottom - h, w, h };
    } else {
      this.pill = { x: W - 26 - w, y: H - 34 - h, w, h };
    }
    const pl = this.pill;
    const sc = (0.6 + 0.4 * inn) * (1 - this.pillPress.value) * (1 + 0.15 * gone);
    ctx.save();
    ctx.translate(pl.x + w / 2, pl.y + h / 2);
    ctx.scale(sc, sc);
    ctx.translate(-(pl.x + w / 2), -(pl.y + h / 2));
    const t = ((now - this.waitingSince) % 1600) / 1600;
    const grow = 14 * easeOutCubic(t);
    ctx.strokeStyle = rgba(p.alert, a * 0.45 * (1 - t));
    ctx.lineWidth = 3;
    roundRect(ctx, pl.x - grow, pl.y - grow, w + grow * 2, h + grow * 2, h / 2 + grow);
    ctx.stroke();
    ctx.fillStyle = `rgba(0,0,0,${(0.14 * a).toFixed(3)})`;
    roundRect(ctx, pl.x, pl.y + 4, w, h, h / 2);
    ctx.fill();
    ctx.fillStyle = rgba(p.alert, a);
    roundRect(ctx, pl.x, pl.y, w, h, h / 2);
    ctx.fill();
    font(ctx, 20, 700, `rgba(255,255,255,${a.toFixed(3)})`);
    ctx.fillText(label, pl.x + 26, pl.y + h / 2 + 7);
    ctx.restore();
  }

  private onPill(x: number, y: number) {
    const pl = this.pill;
    return (
      this.waitingSince >= 0 &&
      this.waitingEndedAt < 0 &&
      pl.w > 0 &&
      x >= pl.x - 12 &&
      x <= pl.x + pl.w + 12 &&
      y >= pl.y - 12 &&
      y <= pl.y + pl.h + 12
    );
  }

  onPress(x: number, y: number) {
    if (this.onPill(x, y)) {
      this.pillPressed = true;
      this.pillPress.target = 0.06;
    } else if (this.scene?.character) this.actor.touchPress(x, y);
  }

  onPressEnd() {
    if (this.pillPressed) {
      this.pillPressed = false;
      this.pillPress.target = 0;
      this.pillPress.velocity -= 1.5;
    }
    this.actor.touchPressEnd();
  }

  onTap(x: number, y: number) {
    if (this.onPill(x, y)) {
      this.sfx("pop", 1);
      this.host?.confirm();
      return true;
    }
    return !!this.scene.character && this.actor.touchTap(x, y);
  }

  onHold(x: number, y: number) {
    return !!this.scene?.character && this.actor.touchHold(x, y);
  }

  onDragStart(x: number, y: number, dx: number, dy: number) {
    return !!this.scene?.character && this.actor.touchDragStart(x, y, dx, dy);
  }

  onOwnedMove(x: number, y: number) {
    this.actor.touchMove(x, y);
  }

  onOwnedEnd(_x: number, _y: number, _vx: number, vy: number) {
    this.actor.touchEnd(vy);
  }
}

// ---------------------------------------------------------------------------------------------

const WEEK = ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"];

const RX0 = 48;
const RX1 = W - 48;
const RY = 284;
const RH = 30;

export class TodayPage extends Page {
  private scrub = new Spring(0, 320, 28);
  private scrubbing = false;
  private scrubX = 0;
  private scrubSeg = -2;
  private scrubHour = -1;
  private numbersAt = performance.now();

  onEnter() {
    super.onEnter();
    this.numbersAt = this.enterAt;
  }

  private segEnd(g: { state: string; end: number }, nowSec: number) {
    return g.state === "working" || g.state === "waiting" ? Math.max(g.end, nowSec) : g.end;
  }

  private segmentAt(t: number, nowSec: number) {
    return this.scene.today.segments.findIndex((g) => t >= g.start && t < this.segEnd(g, nowSec));
  }

  private timeAt(x: number) {
    return this.scene.today.day_start + Math.round(clamp((x - RX0) / (RX1 - RX0), 0, 1) * 86400);
  }

  draw(ctx: Ctx, now: number) {
    const td = this.scene.today;
    const p = this.pal;
    const nowSec = sceneNowSec(this.scene);

    const h0 = this.stagger(now, 0, 70, 520);
    font(ctx, 40, 700, rgba(p.ink, h0));
    ctx.fillText("今天", 48, 86 - 10 * (1 - h0));
    const d = new Date(nowSec * 1000);
    font(ctx, 20, 500, rgba(p.muted, h0));
    ctx.fillText(`${d.getMonth() + 1}月${d.getDate()}日  ${WEEK[d.getDay()]}`, 140, 84 - 10 * (1 - h0));
    text(ctx, this.scene.offline ? `截至 ${syncedLabel(this.scene)}` : hhmm(nowSec), W - 48, 84, 220, "right");

    const labels = ["完成任务", "累计工作", "最长一次"];
    const cols = [48, 300, 552];
    for (let i = 0; i < 3; i++) {
      const pr = easeOutCubic(progress(now, this.numbersAt, 60 + (i + 1) * 90, 900));
      const x = cols[i];
      const y = 190 + 14 * (1 - pr);
      let big: string;
      let unit: string;
      if (i === 0) {
        font(ctx, 70, 700, rgba(p.ink));
        const total = ctx.measureText("0").width * String(td.done).length;
        odometer(ctx, td.done * pr, x + total / 2, y, 70, p.ink, pr);
        font(ctx, 22, 500, rgba(p.muted, pr));
        ctx.fillText("个", x + total + 8, y);
        font(ctx, 19, 500, rgba(p.muted, pr));
        ctx.fillText(labels[i], x, y + 34);
        ctx.fillStyle = rgba(p.line, pr);
        ctx.fillRect(x + 228, 132, 1.5, 96);
        continue;
      } else {
        const secs = Math.round((i === 1 ? td.work_secs : td.longest_secs) * pr);
        if (secs >= 3600) {
          big = (secs / 3600).toFixed(1);
          unit = "小时";
        } else {
          big = String(Math.floor(secs / 60));
          unit = "分钟";
        }
      }
      font(ctx, 70, 700, rgba(p.ink, pr));
      ctx.fillText(big, x, y);
      const bw = ctx.measureText(big).width;
      font(ctx, 22, 500, rgba(p.muted, pr));
      ctx.fillText(unit, x + bw + 8, y);
      font(ctx, 19, 500, rgba(p.muted, pr));
      ctx.fillText(labels[i], x, y + 34);
      if (i < 2) {
        ctx.fillStyle = rgba(p.line, pr);
        ctx.fillRect(x + 228, 132, 1.5, 96);
      }
    }

    this.scrub.step(0.016);
    const sk = clamp(this.scrub.value, 0, 1.2);
    const rx0 = RX0;
    const rx1 = RX1;
    const ry = RY - 6 * sk;
    const rh = RH + 12 * sk;
    const rp = this.stagger(now, 4, 0, 500);
    ctx.fillStyle = rgba(p.track, rp);
    roundRect(ctx, rx0, ry, rx1 - rx0, rh, rh / 2);
    ctx.fill();
    const span = rx1 - rx0;
    const day = 86400;
    ctx.save();
    roundRect(ctx, rx0, ry, rx1 - rx0, rh, rh / 2);
    ctx.clip();
    td.segments.forEach((g, i) => {
      const end = g.state === "working" || g.state === "waiting" ? Math.max(g.end, nowSec) : g.end;
      const a = clamp((g.start - td.day_start) / day, 0, 1);
      const b = clamp((end - td.day_start) / day, 0, 1);
      const grow = easeOutQuint(progress(now, this.enterAt, 420 + i * 70, 700));
      if (grow <= 0) return;
      const x0 = rx0 + a * span;
      const x1 = Math.max(x0 + 6, rx0 + (a + (b - a) * grow) * span);
      ctx.fillStyle = rgba(agentColor(g.agent, p));
      ctx.fillRect(x0, ry, x1 - x0, rh);
    });
    ctx.restore();

    font(ctx, 15, 500, rgba(p.muted, rp));
    for (let hr = 0; hr <= 24; hr += 6) {
      const x = rx0 + (span * hr) / 24;
      text(ctx, `${hr}:00`, x, ry + rh + 24, 80, hr === 0 ? "left" : hr === 24 ? "right" : "center");
    }
    const nowFrac = clamp((nowSec - td.day_start) / day, 0, 1);
    const nx = rx0 + span * nowFrac;
    const pulse = 0.5 + 0.5 * Math.sin((now / 1000) * Math.PI);
    ctx.fillStyle = rgba(p.ink, rp);
    ctx.fillRect(nx - 1.2, ry - 10, 2.4, rh + 12);
    ctx.fillStyle = rgba(p.accent, rp * (0.18 + 0.18 * pulse));
    ctx.beginPath();
    ctx.arc(nx, ry - 12, 9 + 5 * pulse, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = rgba(p.accent, rp);
    ctx.beginPath();
    ctx.arc(nx, ry - 12, 6, 0, Math.PI * 2);
    ctx.fill();

    if (sk > 0.01) this.drawScrubCursor(ctx, nowSec, clamp(sk, 0, 1), ry, rh);

    const ly = 372;
    if (!td.recent.length) {
      const pr = this.stagger(now, 6, 0, 500);
      font(ctx, 22, 500, rgba(p.muted, pr));
      ctx.fillText("今天还没有任务，开始写点什么吧", rx0, ly + 26);
    }
    td.recent.slice(0, 3).forEach((rc, i) => {
      const pr = this.stagger(now, 6 + i, 80, 560);
      const y = ly + i * 36;
      const dx = 24 * (1 - pr);
      ctx.fillStyle = rgba(stateColor(p, rc.state), pr);
      ctx.beginPath();
      ctx.arc(rx0 + 7 + dx, y + 19, 6, 0, Math.PI * 2);
      ctx.fill();
      font(ctx, 21, 500, rgba(p.ink, pr));
      text(ctx, rc.title, rx0 + 26 + dx, y + 26, 470);
      font(ctx, 18, 400, rgba(p.muted, pr));
      text(ctx, `${rc.agent} · ${stateVerb(rc.state)} · ${hhmm(rc.ts)}`, rx1 + dx, y + 26, 240, "right");
    });
  }

  private drawScrubCursor(ctx: Ctx, nowSec: number, k: number, ry: number, rh: number) {
    const p = this.pal;
    const x = clamp(this.scrubX, RX0, RX1);
    const t = this.timeAt(x);
    const seg = this.segmentAt(t, nowSec);
    ctx.fillStyle = rgba(p.ink, k);
    ctx.fillRect(x - 1.5, ry - 14, 3, rh + 20);
    ctx.fillStyle = rgba(p.surface, k);
    ctx.beginPath();
    ctx.arc(x, ry + rh / 2, 9, 0, Math.PI * 2);
    ctx.fill();
    ctx.strokeStyle = rgba(p.ink, k);
    ctx.lineWidth = 3;
    ctx.stroke();
    const head = hhmm(t);
    let body: string;
    let dot: RGBA;
    if (seg >= 0) {
      const g = this.scene.today.segments[seg];
      body = `${g.agent} · ${stateVerb(g.state)} · ${duration(this.segEnd(g, nowSec) - g.start)}`;
      dot = agentColor(g.agent, p);
    } else {
      body = t > nowSec ? "还没到呢" : "空闲";
      dot = p.muted;
    }
    font(ctx, 20, 700, rgba(p.ink));
    const hw = ctx.measureText(head).width;
    font(ctx, 18, 500, rgba(p.muted));
    const bw = Math.min(ctx.measureText(body).width, 360);
    const w = hw + bw + 64;
    const h = 44;
    const cx = clamp(x, RX0 + w / 2, RX1 - w / 2);
    const top = ry - 22 - h - 8 * (1 - k);
    ctx.fillStyle = rgba([0, 0, 0, 1], 0.1 * k);
    roundRect(ctx, cx - w / 2, top + 3, w, h, h / 2);
    ctx.fill();
    ctx.fillStyle = rgba(p.surface, k);
    roundRect(ctx, cx - w / 2, top, w, h, h / 2);
    ctx.fill();
    ctx.strokeStyle = rgba(p.ink, 0.15 * k);
    ctx.lineWidth = 2;
    ctx.stroke();
    ctx.fillStyle = rgba(dot, k);
    ctx.beginPath();
    ctx.arc(cx - w / 2 + 22, top + h / 2, 6, 0, Math.PI * 2);
    ctx.fill();
    font(ctx, 20, 700, rgba(p.ink, k));
    ctx.fillText(head, cx - w / 2 + 36, top + h / 2 + 7);
    font(ctx, 18, 500, rgba(p.muted, k));
    text(ctx, body, cx - w / 2 + 36 + hw + 12, top + h / 2 + 7, bw);
  }

  private updateScrub(x: number) {
    this.scrubX = x;
    const nowSec = sceneNowSec(this.scene);
    const t = this.timeAt(clamp(x, RX0, RX1));
    const seg = this.segmentAt(t, nowSec);
    const hour = Math.floor((t - this.scene.today.day_start) / 3600);
    if (seg !== this.scrubSeg) {
      if (this.scrubSeg !== -2) this.sfx("tick", seg >= 0 ? 1.15 : 0.85);
      this.scrubSeg = seg;
    } else if (hour !== this.scrubHour && this.scrubHour >= 0) this.sfx("tick", 0.7);
    this.scrubHour = hour;
  }

  onHold(x: number, y: number) {
    if (!this.scene || y < RY - 30 || y > RY + RH + 40 || x < RX0 - 16 || x > RX1 + 16) return false;
    this.scrubbing = true;
    this.scrub.target = 1;
    this.scrubSeg = -2;
    this.scrubHour = -1;
    this.updateScrub(x);
    this.sfx("tick", 1);
    return true;
  }

  onOwnedMove(x: number) {
    if (this.scrubbing) this.updateScrub(x);
  }

  onOwnedEnd() {
    this.scrubbing = false;
    this.scrub.target = 0;
  }

  onTap(_x: number, y: number) {
    if (y > 110 && y < 240) {
      this.numbersAt = performance.now();
      this.sfx("pop", 1.1);
      return true;
    }
    return false;
  }
}

function duration(secs: number) {
  if (secs < 60) return secs <= 0 ? "0 分" : "1 分";
  let m = Math.floor(secs / 60);
  if (m < 60) return `${m} 分`;
  const h = Math.floor(m / 60);
  m %= 60;
  return m === 0 ? `${h} 小时` : `${h} 小时 ${m} 分`;
}

// ---------------------------------------------------------------------------------------------

interface Ring {
  id: string;
  from: number;
  to: number;
  fromSec: number;
  toSec: number;
  changedAt: number;
  showSecondary: boolean;
  pop: Spring;
  press: Spring;
  shown: number;
  flipFrom: number;
  flipAt: number;
  cx: number;
  cy: number;
  r: number;
}

function resetText(w: { reset: number | null } | null, nowSec: number) {
  if (!w || !w.reset || w.reset <= 0) return "重置时间未知";
  const left = w.reset - nowSec;
  if (left <= 0) return "已重置";
  const d = Math.floor(left / 86400);
  const h = Math.floor((left % 86400) / 3600);
  const m = Math.floor((left % 3600) / 60);
  const s = left % 60;
  if (d > 0) return `${d}天${h}小时后重置`;
  if (h > 0) return `${h}小时${pad2(m)}分后重置`;
  return `${m}分${pad2(s)}秒后重置`;
}

export class QuotaPage extends Page {
  private rings: Ring[] = [];
  private peek = new Spring(0, 240, 26);
  private peekIdx = -1;
  private pressIdx = -1;

  protected onBind(s: Scene) {
    const now = performance.now();
    this.rings = s.quotas.slice(0, 4).map((q) => {
      const target = q.primary?.pct ?? 0;
      const targetSec = q.secondary ? q.secondary.pct : -1;
      const ring = this.rings.find((r) => r.id === q.id);
      if (!ring) {
        return {
          id: q.id,
          from: target,
          to: target,
          fromSec: targetSec,
          toSec: targetSec,
          changedAt: 0,
          showSecondary: false,
          pop: new Spring(0, 300, 12),
          press: new Spring(0, 700, 26),
          shown: target,
          flipFrom: 0,
          flipAt: -1,
          cx: 0,
          cy: 0,
          r: 0,
        };
      }
      if (Math.abs(ring.to - target) > 0.05 || Math.abs(ring.toSec - targetSec) > 0.05) {
        ring.from = this.current(ring, now, false);
        ring.fromSec = this.current(ring, now, true);
        ring.to = target;
        ring.toSec = targetSec;
        ring.changedAt = now;
      }
      return ring;
    });
  }

  private current(r: Ring, now: number, sec: boolean) {
    const t = easeOutCubic(progress(now, r.changedAt, 0, 700));
    return sec ? lerp(r.fromSec, r.toSec, t) : lerp(r.from, r.to, t);
  }

  private level(pct: number) {
    return pct <= 15 ? this.pal.error : pct <= 40 ? this.pal.alert : this.pal.accent;
  }

  draw(ctx: Ctx, now: number) {
    const p = this.pal;
    const nowSec = sceneNowSec(this.scene);
    const h0 = this.stagger(now, 0, 0, 520);
    font(ctx, 40, 700, rgba(p.ink, h0));
    ctx.fillText("额度", 48, 86 - 10 * (1 - h0));
    font(ctx, 20, 500, rgba(p.muted, h0));
    ctx.fillText(this.rings.length ? "轻点切换周期 · 按住看详情" : "", 140, 84 - 10 * (1 - h0));
    text(ctx, this.scene.offline ? `截至 ${syncedLabel(this.scene)}` : hhmm(nowSec), W - 48, 84, 220, "right");

    const n = this.rings.length;
    if (!n) {
      const pr = this.stagger(now, 1, 0, 600);
      font(ctx, 28, 700, rgba(p.ink, pr));
      text(ctx, "还没有检测到 AI 额度", W / 2, 240, 700, "center");
      font(ctx, 19, 400, rgba(p.muted, pr));
      text(ctx, "在 Mac 上登录 Codex、Claude Code、Antigravity 或 WorkBuddy 后会自动出现", W / 2, 278, 720, "center");
      return;
    }
    this.peek.step(0.016);
    const pk = clamp(this.peek.value, 0, 1.2);
    if (this.peekIdx >= n) this.peekIdx = -1;
    const radius = n <= 2 ? 104 : n === 3 ? 90 : 70;
    const sw = n <= 3 ? 18 : 14;
    const cy = 236;
    this.rings.forEach((ring, i) => {
      const q = this.scene.quotas[i];
      ring.cx = (W * (i + 0.5)) / n;
      ring.cy = cy;
      ring.r = radius;
      ring.pop.step(0.016);
      ring.press.step(0.016);
      const focused = i === this.peekIdx;
      const others = this.peekIdx >= 0 && !focused ? clamp(1 - pk, 0, 1) : 1;
      if (others <= 0.01) return;
      const enter = easeOutCubic(progress(now, this.enterAt, 120 + i * 130, 1100));
      const labelIn = this.stagger(now, 2 + i, 130, 600);
      const sec = ring.showSecondary && !!q.secondary;
      const pPrim = this.current(ring, now, false);
      const pSec = q.secondary ? this.current(ring, now, true) : -1;
      let shown = sec ? pSec : pPrim;
      const flip = ring.flipAt < 0 ? 1 : progress(now, ring.flipAt, 0, 460);
      if (flip < 1) shown = lerp(ring.flipFrom, shown, easeOutCubic(flip));
      ring.shown = shown;
      const win = sec ? q.secondary : q.primary;

      ctx.save();
      let px = ring.cx;
      let py = ring.cy;
      let sc = (1 + ring.pop.value - ring.press.value) * (0.9 + 0.1 * others);
      if (focused) {
        px = lerp(ring.cx, 200, pk);
        py = lerp(ring.cy, 238, pk);
        sc *= lerp(1, 118 / radius, clamp(pk, 0, 1));
      }
      ctx.translate(px, py);
      ctx.scale(sc, sc);
      ctx.globalAlpha = others;
      if (shown <= 15 && enter > 0.9) {
        const pulse = 0.5 + 0.5 * Math.sin(((now / 1000) * 2 * Math.PI) / 1.8);
        ctx.lineCap = "round";
        ctx.lineWidth = sw + 12 + 6 * pulse;
        ctx.strokeStyle = rgba(p.error, 0.1 + 0.14 * pulse);
        ctx.beginPath();
        ctx.arc(0, 0, radius, -Math.PI / 2, -Math.PI / 2 + Math.max(0.14, (Math.PI * 2 * shown) / 100));
        ctx.stroke();
      }
      ctx.lineCap = "round";
      ctx.lineWidth = sw;
      ctx.strokeStyle = rgba(p.track, enter);
      ctx.beginPath();
      ctx.arc(0, 0, radius, 0, Math.PI * 2);
      ctx.stroke();
      const sweep = Math.PI * 2 * clamp(shown / 100, 0, 1) * enter;
      if (sweep > 0.01) {
        ctx.strokeStyle = rgba(this.level(shown));
        ctx.beginPath();
        ctx.arc(0, 0, radius, -Math.PI / 2, -Math.PI / 2 + sweep);
        ctx.stroke();
      }
      const other = sec ? pPrim : pSec;
      if (other >= 0) {
        const ir = radius - sw - 9;
        ctx.lineWidth = 6;
        ctx.strokeStyle = rgba(p.track, enter);
        ctx.beginPath();
        ctx.arc(0, 0, ir, 0, Math.PI * 2);
        ctx.stroke();
        const s2 = Math.PI * 2 * clamp(other / 100, 0, 1) * enter;
        if (s2 > 0.01) {
          ctx.strokeStyle = rgba(this.level(other), 0.75);
          ctx.beginPath();
          ctx.arc(0, 0, ir, -Math.PI / 2, -Math.PI / 2 + s2);
          ctx.stroke();
        }
      }
      const ns = n >= 4 ? 40 : 54;
      font(ctx, ns, 700, rgba(p.ink));
      const nw = odometer(ctx, shown * enter, -6, ns * 0.36, ns, p.ink, Math.max(enter, 0.01));
      font(ctx, ns * 0.42, 700, rgba(p.muted, enter));
      ctx.textAlign = "left";
      ctx.fillText("%", nw / 2, ns * 0.36);
      font(ctx, 16, 500, rgba(p.muted, enter));
      text(ctx, win?.label || "剩余", 0, ns * 0.36 + 26, radius * 1.3, "center");
      ctx.restore();

      const li = labelIn * (focused ? 1 - clamp(pk, 0, 1) : others);
      if (li <= 0.01) return;
      const ly = cy + radius + 46 + 10 * (1 - li);
      const colW = W / n - 24;
      font(ctx, n >= 4 ? 19 : 22, 700, rgba(p.ink, li));
      text(ctx, q.name + (q.plan ? ` · ${q.plan}` : ""), ring.cx, ly, colW, "center");
      font(ctx, n >= 4 ? 15 : 17, 400, rgba(p.muted, li));
      text(ctx, resetText(win, nowSec), ring.cx, ly + 28, colW, "center");
    });
    if (this.peekIdx >= 0 && pk > 0.01) this.drawPeekCard(ctx, this.peekIdx, nowSec, clamp(pk, 0, 1));
  }

  private drawPeekCard(ctx: Ctx, idx: number, nowSec: number, k: number) {
    const p = this.pal;
    const q = this.scene.quotas[idx];
    if (!q) return;
    const x = 380 + 60 * (1 - k);
    font(ctx, 30, 700, rgba(p.ink, k));
    text(ctx, q.name, x, 148, 380);
    if (q.plan) {
      font(ctx, 18, 500, rgba(p.muted, k));
      text(ctx, q.plan, x, 176, 380);
    }
    let y = 222;
    [q.primary, q.secondary].forEach((win, w) => {
      if (!win) return;
      const row = easeOutCubic(clamp(k * 1.4 - w * 0.25, 0, 1));
      const rx = x + 30 * (1 - row);
      font(ctx, 20, 700, rgba(p.ink, k * row));
      text(ctx, win.label || (w === 0 ? "当前周期" : "长周期"), rx, y, 220);
      font(ctx, 20, 700, rgba(this.level(win.pct), k * row));
      text(ctx, `${Math.round(win.pct)}%`, rx + 370, y, 100, "right");
      ctx.fillStyle = rgba(p.track, k * row);
      roundRect(ctx, rx, y + 14, 370, 14, 7);
      ctx.fill();
      ctx.fillStyle = rgba(this.level(win.pct), k * row);
      roundRect(ctx, rx, y + 14, Math.max(14, 370 * clamp(win.pct / 100, 0, 1) * row), 14, 7);
      ctx.fill();
      font(ctx, 17, 400, rgba(p.muted, k * row));
      text(ctx, resetText(win, nowSec), rx, y + 54, 370);
      y += 104;
    });
    font(ctx, 16, 400, rgba(p.muted, k * 0.8));
    text(ctx, "松手返回", x, 430, 300);
  }

  private ringAt(x: number, y: number) {
    return this.rings.findIndex((r) => (x - r.cx) ** 2 + (y - r.cy) ** 2 <= (r.r + 24) ** 2);
  }

  onPress(x: number, y: number) {
    this.pressIdx = this.ringAt(x, y);
    if (this.pressIdx >= 0) this.rings[this.pressIdx].press.target = 0.05;
  }

  onPressEnd() {
    if (this.pressIdx >= 0 && this.rings[this.pressIdx]) this.rings[this.pressIdx].press.target = 0;
    this.pressIdx = -1;
  }

  onHold(x: number, y: number) {
    const i = this.ringAt(x, y);
    if (i < 0) return false;
    this.peekIdx = i;
    this.peek.target = 1;
    this.rings[i].press.target = 0;
    this.sfx("tick", 0.8);
    return true;
  }

  onOwnedEnd() {
    this.peek.target = 0;
    this.sfx("tick", 0.6);
    setTimeout(() => {
      if (this.peek.target === 0 && this.peek.value < 0.02) this.peekIdx = -1;
    }, 700);
  }

  onTap(x: number, y: number) {
    const i = this.ringAt(x, y);
    if (i < 0) return false;
    const r = this.rings[i];
    if (this.scene.quotas[i]?.secondary) {
      r.flipFrom = r.shown;
      r.flipAt = performance.now();
      r.showSecondary = !r.showSecondary;
    }
    r.pop.velocity = 1.6;
    this.sfx("pop", r.showSecondary ? 1.2 : 0.95);
    return true;
  }
}

// ---------------------------------------------------------------------------------------------

const ORDER = ["lulu", "doujie", "capy", "clawd", "codex"]; // 团子 (mochi) hidden for now

export class CompanionPage extends Page {
  private actor = new CharacterActor();
  private def: CharacterDef | null = null;
  /** Our own pick until the Mac echoes it back as the buddy. */
  private override: string | null = null;
  private overrideAt = 0;
  private line = "";
  private lineAt = 0;
  private nextLineAt = 0;
  private active = false;

  constructor() {
    super();
    this.actor.setBounds(76, 28, 360, 418);
    this.actor.listener = {
      sound: (k) => this.sfx(k, voice(this.actor.currentId())),
      say: (l) => this.say(this.morningGreeting() ?? l),
    };
  }

  setActive(on: boolean) {
    this.active = on;
  }

  private cpal() {
    return this.def?.palette ?? this.pal;
  }

  background() {
    return this.cpal().bg;
  }

  protected onBind(s: Scene, animate: boolean) {
    if (this.override && (this.override === s.buddy || performance.now() - this.overrideAt > 10000)) this.override = null;
    const id = this.override && s.characters[this.override] ? this.override : s.characters[s.buddy] ? s.buddy : s.companion;
    const next = s.characters[id];
    if (!next) {
      this.def = null;
      this.actor.setCharacter(null, "idle", false);
      return;
    }
    const changed = !this.def || this.def.id !== next.id;
    const oldState = this.actor.currentState();
    this.def = next;
    this.actor.setColors(next.palette.accent, next.palette.ink);
    this.actor.setCharacter(next, s.status.state, animate && this.active);
    if (changed || s.status.state !== oldState || !this.line) this.say(this.pick(linesFor(next, s.status.state)));
  }

  onEnter() {
    super.onEnter();
    this.actor.entrance();
    this.lineAt = performance.now() + 180;
  }

  private pick(pool: string[]) {
    for (let i = 0; i < 4; i++) {
      const c = pool[Math.floor(Math.random() * pool.length)];
      if (c !== this.line) return c;
    }
    return pool[0];
  }

  private say(s: string) {
    this.line = s ?? "";
    this.lineAt = performance.now();
    this.nextLineAt = this.lineAt + 14000;
  }

  draw(ctx: Ctx, now: number) {
    const p = this.cpal();
    if (this.def) {
      this.actor.setNight(sceneIsNight(this.scene));
      if (this.actor.isSleeping() && this.line !== "Zzz…") this.say("Zzz…");
    }
    if (this.def && now > this.nextLineAt && !this.actor.isSleeping() && !this.actor.isPetting())
      this.say(this.pick(linesFor(this.def, this.scene.status.state)));
    const breathe = Math.sin(((now / 1000) * 2 * Math.PI) / 4.6);
    const enter = easeOutCubic(progress(now, this.enterAt, 0, 700));
    ctx.fillStyle = rgba(p.halo);
    ctx.beginPath();
    ctx.arc(255, 272, (176 + 4 * breathe) * (0.85 + 0.15 * enter), 0, Math.PI * 2);
    ctx.fill();
    if (this.def) this.actor.draw(ctx, now);

    const pop = progress(now, this.lineAt, 0, 420);
    const s = pop <= 0 ? 0 : easeOutBack(pop);
    if (s > 0.01 && this.line) {
      const bx = 452;
      const by = 70;
      const bw = 312;
      const bh = 128;
      ctx.save();
      ctx.translate(bx + 30, by + bh);
      ctx.scale(s, s);
      ctx.translate(-(bx + 30), -(by + bh));
      ctx.fillStyle = rgba(p.surface);
      ctx.strokeStyle = rgba(p.ink);
      ctx.lineWidth = 3.5;
      ctx.lineJoin = "round";
      ctx.beginPath();
      ctx.moveTo(bx + 34, by + bh - 8);
      ctx.lineTo(bx - 18, by + bh + 30);
      ctx.lineTo(bx + 76, by + bh - 4);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();
      roundRect(ctx, bx, by, bw, bh, 34);
      ctx.fill();
      ctx.stroke();
      ctx.fillRect(bx + 30, by + bh - 10, 44, 8.2);
      font(ctx, 34, 700, rgba(p.ink));
      if (ctx.measureText(this.line).width > bw - 44) font(ctx, 28, 700, rgba(p.ink));
      text(ctx, this.line, bx + bw / 2, by + 66, bw - 36, "center");
      font(ctx, 17, 500, rgba(p.muted));
      text(ctx, this.def?.name ?? "", bx + bw / 2, by + 100, bw - 40, "center");
      ctx.restore();
    }

    const st = this.scene.status;
    const sy = 300;
    const si = this.stagger(now, 2, 0, 500);
    ctx.fillStyle = rgba(stateColor(p, st.state), si);
    ctx.beginPath();
    ctx.arc(470, sy - 7, 8, 0, Math.PI * 2);
    ctx.fill();
    font(ctx, 22, 700, rgba(p.ink, si));
    text(ctx, this.scene.offline ? (this.scene.offlineNote ?? "没连上电脑") : st.agent ? `${st.agent} ${stateVerb(st.state)}` : "没有进行中的任务", 488, sy, 290);
    font(ctx, 18, 400, rgba(p.muted, si));
    text(ctx, this.scene.offline ? "我先陪着你，连上后接着干活～" : st.title || "随时叫我～", 488, sy + 30, 290);
    if (st.active > 1) text(ctx, `${st.active} 个任务在并行`, 488, sy + 58, 290);
    font(ctx, 16, 400, rgba(p.muted, 0.75 * si));
    text(ctx, "轻点戳戳 · 按住摸摸 · 往上拖能拎起来", 470, 420, 310);
    text(ctx, "长按空白处换一个角色", 470, 446, 310);
  }

  onTap(x: number, y: number) {
    return !!this.def && this.actor.touchTap(x, y);
  }

  onPress(x: number, y: number) {
    if (this.def) this.actor.touchPress(x, y);
  }

  onPressEnd() {
    this.actor.touchPressEnd();
  }

  onHold(x: number, y: number) {
    return !!this.def && this.actor.touchHold(x, y);
  }

  onDragStart(x: number, y: number, dx: number, dy: number) {
    return !!this.def && this.actor.touchDragStart(x, y, dx, dy);
  }

  onOwnedMove(x: number, y: number) {
    this.actor.touchMove(x, y);
  }

  onOwnedEnd(_x: number, _y: number, _vx: number, vy: number) {
    this.actor.touchEnd(vy);
  }

  onLongPress(x: number, y: number) {
    if (this.def && this.actor.hitTest(x, y)) return false;
    const cur = this.def?.id ?? this.scene.companion;
    const idx = Math.max(0, ORDER.indexOf(cur));
    for (let k = 1; k <= ORDER.length; k++) {
      const next = ORDER[(idx + k) % ORDER.length];
      if (this.scene.characters[next]) {
        this.override = next;
        this.overrideAt = performance.now();
        this.host?.action(`buddy:${next}`);
        break;
      }
    }
    this.def = null;
    this.onBind(this.scene, true);
    this.actor.entrance();
    this.sfx("sparkle", voice(this.override));
    return true;
  }
}

// ---------------------------------------------------------------------------------------------

export class ImagePage extends Page {
  private img: HTMLImageElement | null = null;
  private b64: string | null = null;

  protected onBind(s: Scene) {
    if (s.galleryB64 && s.galleryB64 !== this.b64) {
      this.b64 = s.galleryB64;
      this.img = imageFromB64(s.galleryB64);
    }
  }

  background(): RGBA {
    return [15, 17, 21, 1];
  }

  draw(ctx: Ctx, now: number) {
    const zoom = easeOutCubic(progress(now, this.enterAt, 0, 900));
    const k = 1.035 - 0.035 * zoom;
    if (this.img?.complete && this.img.naturalWidth) {
      ctx.drawImage(this.img, W / 2 - (W * k) / 2, H / 2 - (H * k) / 2, W * k, H * k);
    }
  }
}
