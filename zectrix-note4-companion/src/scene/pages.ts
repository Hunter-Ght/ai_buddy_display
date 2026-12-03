// Port of the speaker app's scene pages (HeroPage / TodayPage / QuotaPage / CompanionPage /
// ImagePage). Same 800×480 layout, timings and colours, drawn on an HTML canvas.
import { CharacterActor } from "./actor";
import { CharacterDef, imageFromB64, linesFor, Palette, Scene, sceneNowSec, stateColor } from "./model";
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
const FONT = `-apple-system, "PingFang SC", "Helvetica Neue", "Noto Sans CJK SC", sans-serif`;

type Ctx = CanvasRenderingContext2D;

function font(ctx: Ctx, size: number, weight: 400 | 500 | 700, color: string) {
  ctx.font = `${weight} ${size}px ${FONT}`;
  ctx.fillStyle = color;
  ctx.textAlign = "left";
  ctx.textBaseline = "alphabetic";
}

function fit(ctx: Ctx, s: string, max: number) {
  if (!s) return "";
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

function text(ctx: Ctx, s: string, x: number, y: number, max: number, align: CanvasTextAlign = "left") {
  ctx.textAlign = align;
  ctx.fillText(fit(ctx, s, max), x, y);
  ctx.textAlign = "left";
}

function roundRect(ctx: Ctx, x: number, y: number, w: number, h: number, r: number) {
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
function hhmm(unix: number) {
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

export abstract class Page {
  scene!: Scene;
  pal!: Palette;
  enterAt = performance.now();
  bind(s: Scene, animate: boolean) {
    this.scene = s;
    this.pal = s.palette;
    this.onBind(s, animate);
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
    if (this.scene.character) this.actor.draw(ctx, now);
  }

  onTap(x: number, y: number) {
    if (this.scene.character && this.actor.hitTest(x, y)) {
      this.actor.poke();
      return true;
    }
    return false;
  }
}

// ---------------------------------------------------------------------------------------------

const WEEK = ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"];

export class TodayPage extends Page {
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
    text(ctx, hhmm(nowSec), W - 48, 84, 200, "right");

    const labels = ["完成任务", "累计工作", "最长一次"];
    const cols = [48, 300, 552];
    for (let i = 0; i < 3; i++) {
      const pr = this.stagger(now, i + 1, 90, 900);
      const x = cols[i];
      const y = 190 + 14 * (1 - pr);
      let big: string;
      let unit: string;
      if (i === 0) {
        big = String(Math.round(td.done * pr));
        unit = "个";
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

    const rx0 = 48;
    const rx1 = W - 48;
    const ry = 284;
    const rh = 30;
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
    ctx.fillText(this.rings.length ? "轻点圆环看另一个周期" : "", 140, 84 - 10 * (1 - h0));
    text(ctx, hhmm(nowSec), W - 48, 84, 200, "right");

    const n = this.rings.length;
    if (!n) {
      const pr = this.stagger(now, 1, 0, 600);
      font(ctx, 28, 700, rgba(p.ink, pr));
      text(ctx, "还没有检测到 AI 额度", W / 2, 240, 700, "center");
      font(ctx, 19, 400, rgba(p.muted, pr));
      text(ctx, "在 Mac 上登录 Codex、Claude Code 或 Antigravity 后会自动出现", W / 2, 278, 720, "center");
      return;
    }
    const radius = n <= 2 ? 104 : n === 3 ? 90 : 70;
    const sw = n <= 3 ? 18 : 14;
    const cy = 236;
    this.rings.forEach((ring, i) => {
      const q = this.scene.quotas[i];
      ring.cx = (W * (i + 0.5)) / n;
      ring.cy = cy;
      ring.r = radius;
      ring.pop.step(0.016);
      const enter = easeOutCubic(progress(now, this.enterAt, 120 + i * 130, 1100));
      const labelIn = this.stagger(now, 2 + i, 130, 600);
      const sec = ring.showSecondary && !!q.secondary;
      const pPrim = this.current(ring, now, false);
      const pSec = q.secondary ? this.current(ring, now, true) : -1;
      const shown = sec ? pSec : pPrim;
      const win = sec ? q.secondary : q.primary;

      ctx.save();
      ctx.translate(ring.cx, ring.cy);
      const sc = 1 + ring.pop.value;
      ctx.scale(sc, sc);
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
      const num = String(Math.round(shown * enter));
      const ns = n >= 4 ? 40 : 54;
      font(ctx, ns, 700, rgba(p.ink, Math.max(enter, 0.01)));
      ctx.textAlign = "center";
      const nw = ctx.measureText(num).width;
      ctx.fillText(num, -6, ns * 0.36);
      font(ctx, ns * 0.42, 700, rgba(p.muted, enter));
      ctx.textAlign = "center";
      ctx.fillText("%", nw / 2 + 6, ns * 0.36);
      font(ctx, 16, 500, rgba(p.muted, enter));
      text(ctx, win?.label || "剩余", 0, ns * 0.36 + 26, radius * 1.3, "center");
      ctx.restore();

      const ly = cy + radius + 46 + 10 * (1 - labelIn);
      const colW = W / n - 24;
      font(ctx, n >= 4 ? 19 : 22, 700, rgba(p.ink, labelIn));
      text(ctx, q.name + (q.plan ? ` · ${q.plan}` : ""), ring.cx, ly, colW, "center");
      font(ctx, n >= 4 ? 15 : 17, 400, rgba(p.muted, labelIn));
      text(ctx, resetText(win, nowSec), ring.cx, ly + 28, colW, "center");
    });
  }

  onTap(x: number, y: number) {
    for (let i = 0; i < this.rings.length; i++) {
      const r = this.rings[i];
      const dx = x - r.cx;
      const dy = y - r.cy;
      if (dx * dx + dy * dy <= (r.r + 24) ** 2) {
        if (this.scene.quotas[i]?.secondary) r.showSecondary = !r.showSecondary;
        r.pop.velocity = 1.6;
        return true;
      }
    }
    return false;
  }
}

// ---------------------------------------------------------------------------------------------

const ORDER = ["lulu", "doujie", "mochi", "capy"];
const PET_LINES = ["嘿嘿～", "痒痒的！", "再摸一下嘛", "今天也要加油哦", "被你发现啦", "摸摸头，开心！", "陪你一起干活～"];
const COMPANION_KEY = "lx04-preview-companion";

export class CompanionPage extends Page {
  private actor = new CharacterActor();
  private def: CharacterDef | null = null;
  private override = localStorage.getItem(COMPANION_KEY);
  private line = "";
  private lineAt = 0;
  private nextLineAt = 0;
  private active = false;

  constructor() {
    super();
    this.actor.setBounds(76, 28, 360, 418);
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
    const id = this.override && s.characters[this.override] ? this.override : s.companion;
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
    if (this.def && now > this.nextLineAt) this.say(this.pick(linesFor(this.def, this.scene.status.state)));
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
    text(ctx, st.agent ? `${st.agent} ${stateVerb(st.state)}` : "没有进行中的任务", 488, sy, 290);
    font(ctx, 18, 400, rgba(p.muted, si));
    text(ctx, st.title || "随时叫我～", 488, sy + 30, 290);
    if (st.active > 1) text(ctx, `${st.active} 个任务在并行`, 488, sy + 58, 290);
    font(ctx, 16, 400, rgba(p.muted, 0.75 * si));
    text(ctx, "轻点摸摸它 · 长按换角色", 470, 446, 300);
  }

  onTap(x: number, y: number) {
    if (this.def && this.actor.hitTest(x, y)) {
      this.actor.poke();
      this.say(PET_LINES[Math.floor(Math.random() * PET_LINES.length)]);
      return true;
    }
    return false;
  }

  onLongPress() {
    const cur = this.def?.id ?? this.scene.companion;
    const idx = Math.max(0, ORDER.indexOf(cur));
    for (let k = 1; k <= ORDER.length; k++) {
      const next = ORDER[(idx + k) % ORDER.length];
      if (this.scene.characters[next]) {
        this.override = next;
        localStorage.setItem(COMPANION_KEY, next);
        break;
      }
    }
    this.def = null;
    this.onBind(this.scene, true);
    this.actor.entrance();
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
