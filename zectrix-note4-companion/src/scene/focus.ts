// Port of the speaker app's FocusPage (焦点卡): one big card for whatever matters most, the
// buddy living on it, other jobs on the side and quota rings below. Same rules and timings as
// FocusPage.java so the Mac preview behaves like the speaker.
import { CharacterActor, voice } from "./actor";
import { assets, CharacterDef, Job, jobHeadline, jobWho, Scene, sceneIsNight, sceneNowSec, spriteFor, syncedLabel, Window, Quota } from "./model";
import { clamp, easeInOutSine, easeOutBack, easeOutCubic, lerp, progress, RGBA, rgba, Spring } from "./motion";
import { Ctx, fit, font, H, hhmm, odometer, Page, roundRect, text, W } from "./pages";

export const BUDDIES = ["lulu", "doujie", "mochi", "capy", "clawd"];

const LOW_QUOTA = 10;
/** Text column left of the buddy. */
const JOB_W = 220;

/** Fills the job layout: what it said (big), a status line, its checklist, the source title. */
function jobLines(j: Job, statusLine: string): Partial<Card> {
  const head = jobHeadline(j);
  const title = j.title.trim();
  const out: Partial<Card> = { head, actLine: statusLine, source: title === head ? "" : title };
  const st = j.steps;
  if (st && st.total >= 2) {
    const done = Math.min(st.done, st.total);
    const cur = st.cur?.trim() ?? "";
    out.stepLine = done >= st.total || !cur
      ? `清单 ${done}/${st.total}${done >= st.total ? " 全部完成" : ""}`
      : `第 ${Math.min(done + 1, st.total)}/${st.total} 步 · ${cur}`;
    out.stepFrac = done / st.total;
  }
  return out;
}

const DONE_SHOW_MS = 45000;
const ACK_TIMEOUT_MS = 5000;
const WAIT_ROTATE_MS = 8000;
const FLIP_OUT_MS = 180;
const FLIP_IN_MS = 300;
const SAY_MS = 2300;
const THROW_MS = 320;
const DROP_MS = 560;
const CARD = { x: 18, y: 18, w: 470, h: 330 };
const SIDE_X = 504;
const SIDE_R = 782;
const ACTOR = { x: 262, y: 104, w: 230, h: 280 };

const hex = (n: number): RGBA => [(n >> 16) & 255, (n >> 8) & 255, n & 255, 1];
const WHITE: RGBA = [255, 255, 255, 1];

interface Skin {
  bg: RGBA;
  surface: RGBA;
  ink: RGBA;
  muted: RGBA;
  line: RGBA;
  track: RGBA;
  run: RGBA;
  err: RGBA;
  done: RGBA;
  warn: RGBA;
}

const LIGHT: Skin = {
  bg: hex(0xf2f4f8),
  surface: hex(0xffffff),
  ink: hex(0x18202c),
  muted: hex(0x8a95a6),
  line: hex(0xd5dbe5),
  track: hex(0xeef1f6),
  run: hex(0x3a9bf0),
  err: hex(0xf0475a),
  done: hex(0x22c07e),
  warn: hex(0xff9f3a),
};

const DARK: Skin = {
  bg: hex(0x0c0f16),
  surface: hex(0x161b26),
  ink: hex(0xdce3ee),
  muted: hex(0x7d889a),
  line: hex(0x263042),
  track: hex(0x232b3a),
  run: hex(0x4fb0ff),
  err: hex(0xff5d6c),
  done: hex(0x34d399),
  warn: hex(0xffb057),
};

interface Card {
  scene: string;
  jobId: string;
  c1: RGBA;
  c2: RGBA;
  fg: RGBA;
  chip: RGBA;
  btnColor: RGBA;
  tag: string;
  title: string;
  huge: boolean;
  unit: string | null;
  body: string;
  /** Job scenes: latest sentence (big), status line, checklist line + bar, source title. */
  head?: string;
  actLine?: string;
  stepLine?: string;
  stepFrac?: number;
  source?: string;
  button: string | null;
  action?: string;
  progress: number;
  dots: number;
  dot: number;
  actorState: string;
  spriteState: string;
  outlined: boolean;
}

interface Ring {
  name: string;
  label: string;
  sub: string;
  pct: number;
  shown: Spring;
}

function mins(secs: number) {
  let m = Math.floor(Math.max(0, secs + 30) / 60);
  if (m < 1) return "不到 1 分钟";
  if (m < 60) return `${m} 分钟`;
  const h = Math.floor(m / 60);
  m %= 60;
  return m === 0 ? `${h} 小时` : `${h} 小时 ${m} 分`;
}

function shortDur(secs: number) {
  const m = Math.floor(Math.max(0, secs) / 60);
  if (m < 60) return `${Math.max(1, m)}m`;
  if (m < 48 * 60) return m % 60 === 0 ? `${m / 60}h` : `${Math.floor(m / 60)}h${m % 60}m`;
  return `${Math.floor(m / 1440)}d`;
}

const WEEK = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];
const join = (a: string, b: string) => (a?.trim() ? `${a.trim()}\n${b}` : b);

export class FocusPage extends Page {
  private actor = new CharacterActor();
  private k: Skin = LIGHT;
  private dark = false;
  private card: Card | null = null;
  private oldCard: Card | null = null;
  private flipAt = -1;
  private slideAt = -1;
  private shakeAt = -1;
  private freshSeenAt = new Map<string, number>();
  private pendingAck: { action: string; deadline: number } | null = null;
  private retryAck: string | null = null;
  private drawnButton: string | null = null;
  private pressedButton: string | null = null;
  private quotaDismissed: string | null = null;
  private waitIndex = 0;
  private waitShownAt = 0;
  private firstBind = true;
  private rowAppearAt = new Map<string, number>();
  private side: Job[] = [];
  private rings: Ring[] = [];
  private low: { q: Quota; w: Window } | null = null;
  private btn = { x: 0, y: 0, w: 0, h: 0 };
  private btnPressed = false;
  private wheelOpen = false;
  private wheelAt = 0;
  private wheelHover = -1;
  private holdPending = false;
  private holdAt = 0;
  private holdX = 0;
  private holdY = 0;
  private throwAt = -1;
  private throwVx = 0;
  private throwVy = 0;
  private dropAt = -1;
  private pendingBuddy: string | null = null;
  private localBuddy: string | null = null;
  private localBuddyAt = 0;
  private saying: string | null = null;
  private sayAt = -1;
  private lastTick = 0;
  private lastCheck = 0;
  private active = false;

  constructor() {
    super();
    this.actor.setBounds(ACTOR.x, ACTOR.y, ACTOR.w, ACTOR.h);
    this.actor.listener = {
      sound: (kind) => this.sfx(kind, voice(this.actor.currentId())),
      say: (l) => this.say(l),
    };
  }

  setActive(on: boolean) {
    this.active = on;
  }

  private say(l: string) {
    if (!l) return;
    this.saying = this.morningGreeting() ?? l;
    this.sayAt = performance.now();
  }

  private wantDark() {
    const s = this.scene.prefs.scheme;
    return s === "dark" || (s !== "light" && sceneIsNight(this.scene));
  }

  private buddyDef(): CharacterDef | null {
    const id = this.localBuddy ?? this.scene.buddy;
    return this.scene.characters[id] ?? this.scene.characters.lulu ?? null;
  }

  private accent(): RGBA {
    return this.buddyDef()?.palette.accent ?? hex(0xe36e1e);
  }

  private accentDeep(): RGBA {
    return this.buddyDef()?.palette.alert ?? hex(0xd95b16);
  }

  background() {
    return this.k.bg;
  }

  protected onBind(s: Scene, animate: boolean) {
    const now = performance.now();
    if (this.localBuddy && (this.localBuddy === s.buddy || now - this.localBuddyAt > 10000)) this.localBuddy = null;
    const fresh = new Set<string>();
    const unacknowledged = new Set<string>();
    for (const j of s.jobs) {
      if (j.lane !== "fresh" && j.lane !== "fail") continue;
      const action = FocusPage.ackAction(j);
      unacknowledged.add(action);
      if (j.lane === "fresh") {
        fresh.add(action);
        if (!this.freshSeenAt.has(action)) {
          this.freshSeenAt.set(action, this.firstBind || !animate ? now - DONE_SHOW_MS : now);
        }
      }
    }
    for (const action of this.freshSeenAt.keys()) {
      if (!fresh.has(action)) this.freshSeenAt.delete(action);
    }
    if (this.pendingAck && !unacknowledged.has(this.pendingAck.action)) this.pendingAck = null;
    if (this.retryAck && !unacknowledged.has(this.retryAck)) this.retryAck = null;
    this.firstBind = false;
    this.rebuildRings(s);
    this.refresh(animate && this.active);
  }

  private static ackAction(j: Job) {
    return `ack:${j.state}:${j.upd}:${j.id}`;
  }

  private lane(l: string) {
    return this.scene.jobs.filter((j) => j.lane === l);
  }

  private findLow() {
    this.low = null;
    for (const q of this.scene.quotas)
      for (const w of [q.primary, q.secondary])
        if (w && w.pct <= LOW_QUOTA && (!this.low || w.pct < this.low.w.pct)) this.low = { q, w };
  }

  private refresh(animate: boolean) {
    const d = this.wantDark();
    if (d !== this.dark) {
      this.dark = d;
      this.k = d ? DARK : LIGHT;
    }
    const now = performance.now();
    const next = this.compute(now);
    const key = (c: Card) => `${c.scene}|${c.jobId}`;
    if (!this.card || key(this.card) !== key(next)) this.waitShownAt = now;
    if (!this.card || !animate) {
      this.card = next;
      this.oldCard = null;
      this.flipAt = -1;
    } else if (this.card.scene !== next.scene) {
      this.oldCard = this.card;
      this.card = next;
      this.flipAt = now;
      this.sfx("tick", 1);
      if (next.scene === "fail") this.shakeAt = now + FLIP_OUT_MS + FLIP_IN_MS;
    } else if (this.card.jobId !== next.jobId) {
      this.card = next;
      this.slideAt = now;
      this.sfx("tick", 1.2);
    } else {
      this.card = next;
    }
    const def = this.buddyDef();
    if (def) {
      this.actor.setColors(def.palette.accent, this.dark ? [0, 0, 0, 1] : def.palette.ink);
      this.actor.setCharacter(def, this.card.actorState, animate, this.card.spriteState);
    } else {
      this.actor.setCharacter(null, "idle", false);
    }
    this.actor.setNight(this.card.scene === "night");
    this.rebuildSide(now);
  }

  private compute(now: number): Card {
    const s = this.scene;
    const nowSec = sceneNowSec(s);
    const c: Card = {
      scene: "idle",
      jobId: "",
      c1: WHITE,
      c2: WHITE,
      fg: WHITE,
      chip: WHITE,
      btnColor: WHITE,
      tag: "",
      title: "",
      huge: false,
      unit: null,
      body: "",
      button: null,
      progress: -1,
      dots: 0,
      dot: 0,
      actorState: "idle",
      spriteState: "idle",
      outlined: false,
    };
    const waits = this.lane("wait");
    const fails = this.lane("fail");
    const runs = this.lane("run");
    this.findLow();
    const qk = this.low ? `${this.low.q.id}|${this.low.w.label}|${Math.round(this.low.w.pct)}` : null;
    if (!qk) this.quotaDismissed = null;
    const fresh = this.lane("fresh").find((j) => {
      const action = FocusPage.ackAction(j);
      return action === this.pendingAck?.action || action === this.retryAck ||
        now - (this.freshSeenAt.get(action) ?? -1e12) < DONE_SHOW_MS;
    });
    const night = sceneIsNight(s);
    const up = (j: Job) => jobWho(j).toUpperCase();

    if (s.offline) {
      // No computer: the buddy stays, the card says so plainly and offers to connect.
      const name = this.buddyDef()?.name ?? "噜噜";
      const week = WEEK[new Date(nowSec * 1000).getDay()];
      Object.assign(c, {
        scene: night ? "night" : "offline",
        c1: night ? hex(0x1d2438) : hex(0x8c9ab4),
        c2: night ? hex(0x121725) : hex(0x5f6e8c),
        tag: s.offlineNote ?? "没连上电脑",
        title: hhmm(nowSec),
        huge: true,
        body: night
          ? `夜深了，${name}先睡啦。`
          : s.giftOffline
            ? `${week}\n${name}陪着你～\n连上电脑，我就能帮你盯着 AI 干活。`
            : `${week}\n${name}先陪着你，连上后接着看 AI 任务。`,
        button: "连接电脑",
        action: "local:connect",
        spriteState: night ? "idle" : "waiting",
      });
      if (night) Object.assign(c, { fg: hex(0xc9d3ea), chip: hex(0xc9d3ea) });
      c.btnColor = c.c2;
      return c;
    }

    if (waits.length) {
      if (this.waitIndex >= waits.length) this.waitIndex = 0;
      const j = waits[this.waitIndex];
      Object.assign(c, {
        scene: "wait",
        jobId: j.id,
        c1: this.accent(),
        c2: this.accentDeep(),
        tag: `${up(j)} 在等你`,
        ...jobLines(j, `已等 ${mins(nowSec - j.upd)}`),
        dots: waits.length,
        dot: this.waitIndex,
        actorState: "waiting",
        spriteState: "waiting",
      });
    } else if (fails.length) {
      const j = fails[0];
      Object.assign(c, {
        scene: "fail",
        jobId: j.id,
        c1: hex(0xff7b88),
        c2: hex(0xe8435a),
        tag: `${up(j)} · 出错了`,
        ...jobLines(j, `${hhmm(j.end ?? j.upd)} 出错`),
        stepLine: undefined,
        button: "知道了",
        action: FocusPage.ackAction(j),
        actorState: "error",
        spriteState: "error",
      });
    } else if (qk && qk !== this.quotaDismissed && this.low) {
      const { q, w } = this.low;
      Object.assign(c, {
        scene: "quota",
        jobId: qk,
        c1: hex(0x2b3550),
        c2: hex(0x1b2133),
        btnColor: hex(0xff5d6c),
        tag: "额度告急",
        title: `${q.name} ${w.label}\n只剩 ${Math.round(w.pct)}%`,
        body: w.reset && w.reset > nowSec ? `${mins(w.reset - nowSec)}后恢复，先省着点用。` : "先省着点用。",
        button: "知道了",
        actorState: "error",
        spriteState: "error",
      });
    } else if (fresh) {
      const end = fresh.end ?? fresh.upd;
      Object.assign(c, {
        scene: "done",
        jobId: fresh.id,
        c1: hex(0x4fe3a4),
        c2: hex(0x1fb877),
        tag: `${up(fresh)} · 刚完成`,
        ...jobLines(fresh, `用了 ${mins(end - fresh.start)}`),
        button: "收下",
        action: FocusPage.ackAction(fresh),
        actorState: "done",
        spriteState: "done",
      });
    } else if (night) {
      const name = this.buddyDef()?.name ?? "噜噜";
      Object.assign(c, {
        scene: "night",
        c1: hex(0x1d2438),
        c2: hex(0x121725),
        fg: hex(0xc9d3ea),
        chip: hex(0xc9d3ea),
        tag: "夜深了",
        title: hhmm(nowSec),
        huge: true,
        body: runs.length
          ? `${runs.length} 个任务还在跑，\n${name}替你守着。`
          : `今天完成了 ${s.today?.done ?? 0} 件事，\n${name}先睡啦。`,
      });
    } else if (runs.length) {
      const j = runs[0];
      const secs = Math.max(0, nowSec - j.start);
      Object.assign(c, {
        scene: "run",
        jobId: j.id,
        c1: hex(0x6cc2ff),
        c2: hex(0x3a8bf0),
        tag: `${up(j)} · ${mins(secs)}`,
        ...jobLines(j, `▶ ${j.act?.trim() || "思考中…"}`),
        actorState: "working",
        spriteState: "working",
      });
    } else {
      Object.assign(c, {
        scene: "idle",
        c1: this.k.surface,
        c2: this.dark ? this.k.surface : hex(0xf7f9fc),
        fg: this.k.ink,
        chip: this.k.ink,
        outlined: true,
        tag: "一切安静",
        title: hhmm(nowSec),
        huge: true,
        body: `${WEEK[new Date(nowSec * 1000).getDay()]} · 今天完成了 ${s.today?.done ?? 0} 件事`,
        spriteState: "waiting", // awake: the idle stickers have their eyes closed
      });
    }
    if (c.btnColor === WHITE) c.btnColor = c.c2;
    return c;
  }

  private rebuildSide(now: number) {
    const focus = this.card?.jobId ?? "";
    this.side = this.scene.jobs.filter((j) => j.id !== focus).slice(0, 3);
    for (const j of this.side) if (!this.rowAppearAt.has(j.id)) this.rowAppearAt.set(j.id, now);
    const keep = new Set(this.side.map((j) => j.id));
    for (const id of [...this.rowAppearAt.keys()]) if (!keep.has(id)) this.rowAppearAt.delete(id);
  }

  private rebuildRings(s: Scene) {
    const nowSec = sceneNowSec(s);
    const next: Ring[] = [];
    for (const q of s.quotas)
      for (const w of [q.primary, q.secondary]) {
        if (!w || next.length >= 4) continue;
        const old = this.rings.find((r) => r.name === q.name && r.label === w.label);
        const ring: Ring = old ?? { name: q.name, label: w.label, sub: "", pct: 0, shown: new Spring(0, 70, 14) };
        ring.pct = clamp(w.pct, 0, 100);
        ring.sub = s.offline
          ? `${w.label} · 截至 ${syncedLabel(s)}`
          : `${w.label} · ${w.reset && w.reset > nowSec ? `${shortDur(w.reset - nowSec)}后重置` : "剩余"}`;
        ring.shown.target = ring.pct;
        next.push(ring);
      }
    this.rings = next;
  }

  onEnter() {
    super.onEnter();
    this.actor.entrance();
    this.rings.forEach((r) => {
      r.shown.snap(0);
      r.shown.target = r.pct;
    });
  }

  // ---- drawing -------------------------------------------------------------------------------

  layered() {
    return true;
  }

  // Live effects inside the (cached) card, drawn on top in pass 2 from the last static draw.
  private fx = {
    bar: null as null | { x: number; y: number; w: number; color: string },
    step: null as null | { x: number; y: number; w: number; color: string },
    countdown: null as null | string,
  };

  private drawCardFx(ctx: Ctx, now: number) {
    for (const [g, r] of [
      [this.fx.bar, 4],
      [this.fx.step, 3.5],
    ] as const) {
      if (!g) continue;
      const gx = ((now % 2200) / 2200) * (g.w + 60) - 30;
      if (gx > 0 && gx < g.w) {
        ctx.fillStyle = g.color;
        ctx.beginPath();
        ctx.arc(g.x + gx, g.y, r, 0, Math.PI * 2);
        ctx.fill();
      }
    }
    if (this.fx.countdown) {
      const seen = this.freshSeenAt.get(this.fx.countdown);
      if (seen !== undefined) {
        const left = 1 - clamp((now - seen) / DONE_SHOW_MS, 0, 1);
        ctx.fillStyle = rgba(WHITE, 0.6);
        ctx.fillRect(CARD.x + 22, CARD.y + CARD.h - 4, (CARD.w - 44) * left, 4);
      }
    }
  }

  draw(ctx: Ctx, now: number) {
    if (!this.card) return;
    if (this.pendingAck && now >= this.pendingAck.deadline) {
      this.retryAck = this.pendingAck.action;
      this.pendingAck = null;
    }
    const dt = this.lastTick ? Math.min(0.064, (now - this.lastTick) / 1000) : 0.016;
    this.lastTick = now;
    if (now - this.lastCheck > 1000) {
      this.lastCheck = now;
      if (this.card.scene === "wait" && this.card.dots > 1 && now - this.waitShownAt > WAIT_ROTATE_MS && !this.wheelOpen) {
        this.waitIndex = (this.waitIndex + 1) % this.card.dots;
        this.waitShownAt = now;
      }
      this.refresh(this.active);
      this.staticDirty();
    }
    const card = this.card;
    let sx = 1;
    let tx = 0;
    let alpha = 1;
    let face = card;
    if (this.flipAt >= 0) {
      const t = now - this.flipAt;
      if (t < FLIP_OUT_MS && this.oldCard) {
        face = this.oldCard;
        sx = 1 - easeInOutSine(t / FLIP_OUT_MS);
      } else if (t < FLIP_OUT_MS + FLIP_IN_MS) {
        sx = easeOutBack((t - FLIP_OUT_MS) / FLIP_IN_MS);
      } else {
        this.flipAt = -1;
        this.oldCard = null;
      }
    }
    if (this.slideAt >= 0) {
      const p = progress(now, this.slideAt, 0, 320);
      tx = 60 * (1 - easeOutCubic(p));
      alpha = 0.2 + 0.8 * p;
      if (p >= 1) this.slideAt = -1;
    }
    if (this.shakeAt >= 0 && now >= this.shakeAt) {
      const p = (now - this.shakeAt) / 450;
      if (p >= 1) this.shakeAt = -1;
      else tx += 9 * (1 - p) * Math.sin(p * 28);
    }
    const cardMoving = this.flipAt >= 0 || this.slideAt >= 0 || this.shakeAt >= 0;
    if (this.pass === 2 && (cardMoving || this.btnPressed)) this.staticBusy = true;
    if (this.pass !== 2 && card.scene === "wait" && card.dots > 1 && this.flipAt < 0) {
      for (let i = Math.min(2, card.dots - 1); i >= 1; i--) {
        ctx.fillStyle = rgba(face.c2, i === 1 ? 0.45 : 0.22);
        const o = 8 * i;
        roundRect(ctx, CARD.x + o, CARD.y + o, CARD.w - o * 0.5, CARD.h, 22);
        ctx.fill();
      }
    }
    ctx.save();
    ctx.translate(tx + CARD.x + CARD.w / 2, 0);
    ctx.scale(Math.max(0.001, sx), 1);
    ctx.translate(-(CARD.x + CARD.w / 2), 0);
    if (this.pass === 2) this.drawCardFx(ctx, now);
    else this.drawCard(ctx, face, alpha, now);
    this.drawnButton = this.flipAt < 0 && this.slideAt < 0 && this.shakeAt < 0
      ? this.buttonKey(face)
      : null;
    if (this.pass !== 1) {
      ctx.save();
      roundRect(ctx, CARD.x, CARD.y, CARD.w, CARD.h, 22);
      ctx.clip();
      this.drawActor(ctx, now);
      ctx.restore();
    }
    ctx.restore();
    // Side list and rings sit beside / below the card, clear of the buddy.
    if (this.pass !== 2) {
      this.drawSide(ctx, now);
      this.drawRings(ctx, now, dt);
      const rowsMoving = this.side.some((j, i) => {
        const at = this.rowAppearAt.get(j.id);
        return at !== undefined && now - at < i * 60 + 380;
      });
      const ringsMoving = this.rings.some((r) => !r.shown.atRest());
      this.staticBusy = cardMoving || rowsMoving || ringsMoving || this.btnPressed;
    } else {
      this.drawRingsFx(ctx, now);
    }
    if (this.pass !== 1) {
      this.drawSaying(ctx, now);
      if (this.wheelOpen || this.holdPending) this.drawWheel(ctx, now);
    }
  }

  private wrapCache = new Map<string, string[]>();

  /** Line breaks are remembered per font / width / text (measured char by char otherwise). */
  private wrap(ctx: Ctx, s: string, max: number, lines: number) {
    const key = `${ctx.font}\u0001${max}\u0001${lines}\u0001${s ?? ""}`;
    const hit = this.wrapCache.get(key);
    if (hit) return hit;
    const out = this.wrapUncached(ctx, s, max, lines);
    if (this.wrapCache.size > 64) this.wrapCache.clear();
    this.wrapCache.set(key, out);
    return out;
  }

  private wrapUncached(ctx: Ctx, s: string, max: number, lines: number) {
    const out: string[] = [];
    let rest = (s ?? "").trim();
    while (rest && out.length < lines) {
      if (ctx.measureText(rest).width <= max) {
        out.push(rest);
        break;
      }
      if (out.length === lines - 1) {
        out.push(fit(ctx, rest, max));
        break;
      }
      let n = 1;
      while (n < rest.length && ctx.measureText(rest.slice(0, n + 1)).width <= max) n++;
      // Back off to a space only when the break would split a Latin word.
      const latin = (c: string | undefined) => !!c && /[A-Za-z0-9_.\/\-]/.test(c);
      const midWord = latin(rest[n - 1]) && latin(rest[n]);
      const sp = rest.lastIndexOf(" ", n);
      const cut = midWord && sp >= 2 ? sp : n;
      out.push(rest.slice(0, cut));
      rest = rest.slice(cut).trim();
    }
    return out;
  }

  private drawCard(ctx: Ctx, k: Card, alpha: number, now: number) {
    this.fx = { bar: null, step: null, countdown: null };
    const g = ctx.createLinearGradient(CARD.x, CARD.y, CARD.x + CARD.w, CARD.y + CARD.h);
    g.addColorStop(0, rgba(k.c1, alpha));
    g.addColorStop(1, rgba(k.c2, alpha));
    ctx.fillStyle = g;
    roundRect(ctx, CARD.x, CARD.y, CARD.w, CARD.h, 22);
    ctx.fill();
    if (k.outlined) {
      ctx.strokeStyle = rgba(this.k.line);
      ctx.lineWidth = 1.5;
      ctx.stroke();
    }
    const x = CARD.x + 24;
    const bottom = CARD.y + CARD.h;
    font(ctx, 13, 700, rgba(k.fg, alpha));
    ctx.letterSpacing = "1px";
    const tag = fit(ctx, k.tag, 250);
    const tw = ctx.measureText(tag).width;
    ctx.fillStyle = rgba(k.chip, 0.2 * alpha);
    roundRect(ctx, x, CARD.y + 20, tw + 22, 26, 13);
    ctx.fill();
    ctx.fillStyle = rgba(k.fg, alpha);
    ctx.fillText(tag, x + 11, CARD.y + 38);
    ctx.letterSpacing = "0px";

    let y: number;
    if (k.head !== undefined) {
      this.drawJobLines(ctx, k, x, alpha, now);
      y = 0;
    } else if (k.huge) {
      font(ctx, 64, 700, rgba(k.fg, alpha));
      ctx.fillText(k.title, x - 2, CARD.y + 132);
      if (k.unit) {
        const w = ctx.measureText(k.title).width;
        font(ctx, 20, 700, rgba(k.fg, alpha));
        ctx.fillText(k.unit, x + w + 8, CARD.y + 130);
      }
      y = CARD.y + 172;
    } else {
      font(ctx, 30, 700, rgba(k.fg, alpha));
      y = CARD.y + 94;
      let lines = 0;
      for (const para of k.title.split("\n")) {
        for (const l of this.wrap(ctx, para, 250, 2 - lines)) {
          ctx.fillText(l, x, y);
          y += 38;
          lines++;
        }
        if (lines >= 2) break;
      }
      y = Math.max(y + 10, CARD.y + 176);
    }
    font(ctx, 15, 400, rgba(k.fg, 0.88 * alpha));
    let lines = 0;
    for (const para of k.body.split("\n")) {
      for (const l of this.wrap(ctx, para, 232, 3 - lines)) {
        ctx.fillText(l, x, y);
        y += 23;
        lines++;
      }
      if (lines >= 3) break;
    }

    this.btn = { x: 0, y: 0, w: 0, h: 0 };
    if (k.progress >= 0) {
      ctx.fillStyle = rgba(WHITE, 0.35 * alpha);
      roundRect(ctx, x, bottom - 34, 240, 10, 5);
      ctx.fill();
      const w = 240 * k.progress;
      ctx.fillStyle = rgba(WHITE, alpha);
      roundRect(ctx, x, bottom - 34, w, 10, 5);
      ctx.fill();
      this.fx.bar = { x, y: bottom - 29, w, color: rgba(k.c1, 0.55 * alpha) };
      const gx = ((now % 2200) / 2200) * (w + 60) - 30;
      if (this.pass === 0 && gx > 0 && gx < w) {
        ctx.fillStyle = rgba(k.c1, 0.55 * alpha);
        ctx.beginPath();
        ctx.arc(x + gx, bottom - 29, 4, 0, Math.PI * 2);
        ctx.fill();
      }
    } else if (k.button) {
      font(ctx, 17, 700, rgba(k.btnColor, alpha));
      const label = !k.action ? k.button
        : k.action === this.pendingAck?.action ? "正在同步…"
        : k.action === this.retryAck ? "重试" : k.button;
      const bw = ctx.measureText(label).width + 44;
      this.btn = { x, y: bottom - 64, w: bw, h: 42 };
      const press = this.btnPressed ? 0.94 : 1;
      ctx.save();
      ctx.translate(x + bw / 2, bottom - 43);
      ctx.scale(press, press);
      ctx.translate(-(x + bw / 2), -(bottom - 43));
      ctx.fillStyle = rgba(WHITE, alpha);
      roundRect(ctx, x, bottom - 64, bw, 42, 21);
      ctx.fill();
      ctx.fillStyle = rgba(k.btnColor, alpha);
      text(ctx, label, x + bw / 2, bottom - 37, 200, "center");
      ctx.restore();
    }
    if (k.dots > 1) {
      let dx = k.button ? this.btn.x + this.btn.w + 18 : x;
      for (let i = 0; i < k.dots && i < 6; i++) {
        const on = i === k.dot;
        ctx.fillStyle = rgba(WHITE, (on ? 1 : 0.45) * alpha);
        roundRect(ctx, dx, bottom - 38, on ? 20 : 8, 8, 4);
        ctx.fill();
        dx += (on ? 20 : 8) + 6;
      }
    }
    if (k.scene === "done" && k === this.card && k.action) {
      const seen = this.freshSeenAt.get(k.action);
      if (seen !== undefined) {
        this.fx.countdown = k.action;
        if (this.pass === 0) {
          const left = 1 - clamp((now - seen) / DONE_SHOW_MS, 0, 1);
          ctx.fillStyle = rgba(WHITE, 0.6 * alpha);
          ctx.fillRect(CARD.x + 22, bottom - 4, (CARD.w - 44) * left, 4);
        }
      }
    }
  }

  private drawActor(ctx: Ctx, now: number) {
    ctx.save();
    if (this.throwAt >= 0) {
      const t = (now - this.throwAt) / 1000;
      ctx.translate(this.throwVx * t, this.throwVy * t + 900 * t * t);
      const cx = ACTOR.x + ACTOR.w / 2;
      const cy = ACTOR.y + ACTOR.h / 2;
      ctx.translate(cx, cy);
      ctx.rotate(((this.throwVx * t * 0.4) * Math.PI) / 180);
      ctx.translate(-cx, -cy);
      if (now - this.throwAt >= THROW_MS) {
        this.throwAt = -1;
        this.swapTo(this.pendingBuddy);
      }
    } else if (this.dropAt >= 0) {
      const p = progress(now, this.dropAt, 0, DROP_MS);
      ctx.translate(0, 320 * (1 - easeOutBack(p)));
      if (p >= 1) this.dropAt = -1;
    }
    this.actor.draw(ctx, now);
    ctx.restore();
  }

  /** Mirrors FocusPage.drawJobLines on the speaker. */
  private drawJobLines(ctx: Ctx, k: Card, x: number, alpha: number, now: number) {
    const bottom = CARD.y + CARD.h;
    const hasButton = !!k.button;
    const maxLines = k.stepLine || hasButton ? 3 : 4;
    const limit = hasButton ? bottom - 76 : bottom - 18;
    font(ctx, 22, 700, rgba(k.fg, alpha));
    let y = CARD.y + 84;
    for (const l of this.wrap(ctx, k.head ?? "", JOB_W, maxLines)) {
      ctx.fillText(l, x, y);
      y += 30;
    }
    if (k.actLine) {
      y += 2;
      font(ctx, 14, 500, rgba(k.fg, 0.92 * alpha));
      ctx.fillText(fit(ctx, k.actLine, JOB_W), x, y);
      y += 26;
    }
    if (k.stepLine && y + 16 < limit) {
      font(ctx, 13, 500, rgba(k.fg, 0.86 * alpha));
      ctx.fillText(fit(ctx, k.stepLine, JOB_W), x, y);
      y += 9;
      ctx.fillStyle = rgba(WHITE, 0.32 * alpha);
      roundRect(ctx, x, y, JOB_W, 6, 3);
      ctx.fill();
      const w = JOB_W * clamp(k.stepFrac ?? 0, 0, 1);
      if (w > 0) {
        ctx.fillStyle = rgba(WHITE, alpha);
        roundRect(ctx, x, y, Math.max(6, w), 6, 3);
        ctx.fill();
        if (k.scene === "run") {
          this.fx.step = { x, y: y + 3, w, color: rgba(k.c1, 0.6 * alpha) };
          const gx = ((now % 2200) / 2200) * (w + 60) - 30;
          if (this.pass === 0 && gx > 0 && gx < w) {
            ctx.fillStyle = rgba(k.c1, 0.6 * alpha);
            ctx.beginPath();
            ctx.arc(x + gx, y + 3, 3.5, 0, Math.PI * 2);
            ctx.fill();
          }
        }
      }
      y += 28;
    }
    if (k.source && y < limit) {
      font(ctx, 12, 400, rgba(k.fg, 0.7 * alpha));
      ctx.fillText(fit(ctx, k.source, JOB_W), x, y);
    }
  }

  private drawSide(ctx: Ctx, now: number) {
    const k = this.k;
    const h = (CARD.h - 16) / 3;
    const nowSec = sceneNowSec(this.scene);
    for (let i = 0; i < 3; i++) {
      const y = CARD.y + i * (h + 8);
      if (i >= this.side.length) {
        ctx.strokeStyle = rgba(k.line);
        ctx.lineWidth = 2;
        ctx.setLineDash([7, 6]);
        roundRect(ctx, SIDE_X + 1, y + 1, SIDE_R - SIDE_X - 2, h - 2, 16);
        ctx.stroke();
        ctx.setLineDash([]);
        if (i === 0) {
          font(ctx, 14, 500, rgba(k.muted));
          text(ctx, this.scene?.offline ? "连上电脑后显示任务" : "没有别的任务", (SIDE_X + SIDE_R) / 2, y + h / 2 + 5, 240, "center");
        }
        continue;
      }
      const j = this.side[i];
      const at = this.rowAppearAt.get(j.id);
      const p = at === undefined ? 1 : easeOutCubic(progress(now, at, i * 60, 380));
      ctx.save();
      ctx.translate(40 * (1 - p), 0);
      ctx.fillStyle = rgba(k.surface, p);
      roundRect(ctx, SIDE_X, y, SIDE_R - SIDE_X, h, 16);
      ctx.fill();
      let col: RGBA;
      let label: string;
      if (j.lane === "wait") [col, label] = [this.accent(), "等你"];
      else if (j.lane === "fail") [col, label] = [k.err, "出错"];
      else if (j.lane === "fresh") [col, label] = [k.done, "完成 ✓"];
      else if (j.lane === "run") [col, label] = [k.run, mins(nowSec - j.start)];
      else [col, label] = [k.muted, j.state === "error" ? "已看过" : "已完成"];
      font(ctx, 12, 700, rgba(col, p));
      const lw = ctx.measureText(label).width;
      text(ctx, label, SIDE_R - 14, y + 30, 120, "right");
      font(ctx, 12, 500, rgba(k.muted, p));
      text(ctx, jobWho(j).toUpperCase(), SIDE_X + 14, y + 30, SIDE_R - SIDE_X - 40 - lw);
      // Second line: what it last said; third: what it's doing (running) or where it's from.
      const bw = SIDE_R - SIDE_X - 28;
      const head = jobHeadline(j);
      font(ctx, 16, 700, rgba(k.ink, p));
      text(ctx, head, SIDE_X + 14, y + 58, bw);
      const running = j.lane === "run";
      const st = j.steps && j.steps.total >= 2 ? j.steps : null;
      const third = running ? (j.act ? `▶ ${j.act}` : "思考中…") : j.title.trim() !== head ? j.title.trim() : "";
      if (third) {
        font(ctx, 12, 500, rgba(k.muted, p));
        text(ctx, third, SIDE_X + 14, running && st ? y + 96 : y + 84, bw);
      }
      if (running && st) {
        ctx.fillStyle = rgba(k.track, p);
        roundRect(ctx, SIDE_X + 14, y + 70, bw, 5, 2.5);
        ctx.fill();
        ctx.fillStyle = rgba(col, p);
        roundRect(ctx, SIDE_X + 14, y + 70, bw * Math.max(0.04, Math.min(st.done, st.total) / st.total), 5, 2.5);
        ctx.fill();
      }
      ctx.restore();
    }
  }

  /** The low-quota glow around a ring (outside its panel, so drawing it on top looks the same). */
  private drawRingsFx(ctx: Ctx, now: number) {
    const n = this.rings.length;
    if (!n) return;
    const top = 364;
    const cw = (764 - 10 * (n - 1)) / n;
    const pulse = 0.5 + 0.5 * Math.sin((now / 1600) * 2 * Math.PI);
    this.rings.forEach((ring, i) => {
      if (ring.pct > LOW_QUOTA) return;
      const x = 18 + i * (cw + 10);
      ctx.strokeStyle = rgba(this.k.err, 0.35 * pulse);
      ctx.lineWidth = 4;
      roundRect(ctx, x - 2, top - 2, cw + 4, 104, 18);
      ctx.stroke();
    });
  }

  private drawRings(ctx: Ctx, now: number, dt: number) {
    const k = this.k;
    const top = 364;
    if (!this.rings.length) {
      ctx.fillStyle = rgba(k.surface);
      roundRect(ctx, 18, top, 764, 100, 16);
      ctx.fill();
      font(ctx, 14, 500, rgba(k.muted));
      text(ctx, this.scene?.offline ? "连上电脑后显示额度" : "还没有额度数据", 400, top + 56, 400, "center");
      return;
    }
    const n = this.rings.length;
    const cw = (764 - 10 * (n - 1)) / n;
    this.rings.forEach((ring, i) => {
      ring.shown.step(dt);
      const x = 18 + i * (cw + 10);
      const low = ring.pct <= LOW_QUOTA;
      if (low && this.pass === 0) {
        const pulse = 0.5 + 0.5 * Math.sin((now / 1600) * 2 * Math.PI);
        ctx.strokeStyle = rgba(k.err, 0.35 * pulse);
        ctx.lineWidth = 4;
        roundRect(ctx, x - 2, top - 2, cw + 4, 104, 18);
        ctx.stroke();
      }
      ctx.fillStyle = rgba(k.surface);
      roundRect(ctx, x, top, cw, 100, 16);
      ctx.fill();
      const cx = x + 44;
      const cy = top + 50;
      ctx.lineWidth = 7;
      ctx.lineCap = "round";
      ctx.strokeStyle = rgba(k.track);
      ctx.beginPath();
      ctx.arc(cx, cy, 25, 0, Math.PI * 2);
      ctx.stroke();
      const col = low ? k.err : ring.pct <= 30 ? k.warn : i % 2 === 1 ? k.run : k.done;
      const v = clamp(ring.shown.value, 0, 100);
      if (v > 0.3) {
        ctx.strokeStyle = rgba(col);
        ctx.beginPath();
        ctx.arc(cx, cy, 25, -Math.PI / 2, -Math.PI / 2 + (Math.PI * 2 * v) / 100);
        ctx.stroke();
      }
      ctx.lineCap = "butt";
      font(ctx, 15, 700, rgba(low ? k.err : k.ink));
      odometer(ctx, v, cx, cy + 5.5, 15, low ? k.err : k.ink, 1);
      font(ctx, 14, 700, rgba(k.ink));
      text(ctx, ring.name, x + 82, top + 46, cw - 92);
      font(ctx, 12, 400, rgba(k.muted));
      text(ctx, ring.sub, x + 82, top + 66, cw - 92);
    });
  }

  private drawSaying(ctx: Ctx, now: number) {
    if (!this.saying || this.sayAt < 0) return;
    const age = now - this.sayAt;
    if (age > SAY_MS) {
      this.saying = null;
      return;
    }
    const s = easeOutBack(progress(now, this.sayAt, 0, 300)) * (1 - progress(now, this.sayAt, SAY_MS - 240, 240));
    if (s <= 0.01) return;
    const sr = this.actor.spriteRect();
    font(ctx, 17, 700, "#18202C");
    const tw = Math.min(ctx.measureText(this.saying).width, 220);
    const bw = tw + 30;
    const bh = 38;
    const right = Math.min(sr.x + sr.w * 0.32, CARD.x + CARD.w - 8);
    const left = Math.max(CARD.x + 8, right - bw);
    const top = Math.max(CARD.y + 52, sr.y + sr.h * 0.08);
    ctx.save();
    ctx.translate(left + bw, top + bh);
    ctx.scale(s, s);
    ctx.translate(-(left + bw), -(top + bh));
    ctx.fillStyle = "#FFFFFF";
    roundRect(ctx, left, top, bw, bh, 14);
    ctx.fill();
    ctx.beginPath();
    ctx.moveTo(left + bw - 18, top + bh - 2);
    ctx.lineTo(left + bw + 6, top + bh + 8);
    ctx.lineTo(left + bw - 4, top + bh - 12);
    ctx.closePath();
    ctx.fill();
    ctx.fillStyle = "#18202C";
    text(ctx, this.saying, left + bw / 2, top + 25, 220, "center");
    ctx.restore();
  }

  // ---- buddy wheel -----------------------------------------------------------------------------

  private wheelPos(i: number) {
    const a = ((180 + i * 40) * Math.PI) / 180;
    return { x: ACTOR.x + ACTOR.w / 2 + Math.cos(a) * 175, y: ACTOR.y + ACTOR.h / 2 + 6 + Math.sin(a) * 175 };
  }

  private openWheel() {
    this.holdPending = false;
    this.wheelOpen = true;
    this.wheelAt = performance.now();
    this.wheelHover = -1;
    this.actor.touchPressEnd();
    for (const id of BUDDIES) {
      const d = this.scene.characters[id];
      if (d) assets.get(spriteFor(d, "waiting"));
    }
    this.sfx("boop", 1);
  }

  private drawWheel(ctx: Ctx, now: number) {
    if (!this.wheelOpen) {
      const p = progress(now, this.holdAt, 0, 320);
      if (p >= 1) this.openWheel();
      else {
        ctx.strokeStyle = "rgba(255,255,255,0.8)";
        ctx.lineWidth = 5;
        ctx.beginPath();
        ctx.arc(this.holdX, this.holdY, 34, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * p);
        ctx.stroke();
        return;
      }
    }
    const p = easeOutCubic(progress(now, this.wheelAt, 0, 220));
    ctx.fillStyle = `rgba(0,0,0,${0.4 * p})`;
    ctx.fillRect(0, 0, W, H);
    const cur = this.localBuddy ?? this.scene.buddy;
    const cx0 = ACTOR.x + ACTOR.w / 2;
    const cy0 = ACTOR.y + ACTOR.h / 2;
    BUDDIES.forEach((id, i) => {
      const d = this.scene.characters[id];
      if (!d) return;
      const k = easeOutBack(progress(now, this.wheelAt, i * 40, 300));
      const pos = this.wheelPos(i);
      const x = lerp(cx0, pos.x, k);
      const y = lerp(cy0, pos.y, k);
      const rad = (i === this.wheelHover ? 42 : 36) * Math.max(0.2, k);
      ctx.fillStyle = "#FFFFFF";
      ctx.beginPath();
      ctx.arc(x, y, rad, 0, Math.PI * 2);
      ctx.fill();
      const img = assets.get(spriteFor(d, "waiting"));
      if (img) {
        ctx.save();
        ctx.beginPath();
        ctx.arc(x, y, rad - 3, 0, Math.PI * 2);
        ctx.clip();
        const bw = rad * 2.3;
        const bh = (bw * img.naturalHeight) / img.naturalWidth;
        ctx.drawImage(img, x - bw / 2, y - rad * 1.05, bw, bh);
        ctx.restore();
      }
      ctx.strokeStyle = id === cur ? "#FFFFFF" : rgba(d.palette.accent);
      ctx.lineWidth = id === cur ? 6 : 4;
      ctx.beginPath();
      ctx.arc(x, y, rad, 0, Math.PI * 2);
      ctx.stroke();
      font(ctx, 14, 700, `rgba(255,255,255,${clamp(k, 0, 1)})`);
      text(ctx, d.name, x, y + rad + 20, 100, "center");
    });
  }

  private wheelHit(x: number, y: number) {
    for (let i = 0; i < BUDDIES.length; i++) {
      const p = this.wheelPos(i);
      if ((x - p.x) ** 2 + (y - p.y) ** 2 < 52 * 52 && this.scene.characters[BUDDIES[i]]) return i;
    }
    return -1;
  }

  private pickBuddy(id: string | null) {
    this.wheelOpen = false;
    const cur = this.localBuddy ?? this.scene.buddy;
    if (!id || id === cur) return;
    this.pendingBuddy = id;
    this.throwAt = performance.now();
    this.throwVx = 0;
    this.throwVy = -900;
    this.sfx("wake", 1);
  }

  private swapTo(id: string | null) {
    if (!id || !this.scene.characters[id]) return;
    this.localBuddy = id;
    this.localBuddyAt = performance.now();
    this.actor.resetPose();
    this.refresh(false);
    this.actor.entrance();
    this.dropAt = performance.now();
    this.sfx("land", voice(id));
    this.say(`${this.scene.characters[id].name}来啦！`);
    this.host?.action(`buddy:${id}`);
  }

  private nextBuddy() {
    const cur = this.localBuddy ?? this.scene.buddy;
    const idx = Math.max(0, BUDDIES.indexOf(cur));
    for (let k = 1; k <= BUDDIES.length; k++) {
      const n = BUDDIES[(idx + k) % BUDDIES.length];
      if (this.scene.characters[n]) return n;
    }
    return cur;
  }

  // ---- touch ---------------------------------------------------------------------------------

  private inCard(x: number, y: number) {
    return x >= CARD.x && x <= CARD.x + CARD.w && y >= CARD.y && y <= CARD.y + CARD.h;
  }

  private buttonKey(card: Card) {
    return card.button ? (card.action ?? `quota:${card.jobId}`) : null;
  }

  private onButton(x: number, y: number) {
    const b = this.btn;
    return b.w > 0 && x >= b.x - 12 && x <= b.x + b.w + 12 && y >= b.y - 12 && y <= b.y + b.h + 12;
  }

  private busy() {
    return this.throwAt >= 0 || this.dropAt >= 0;
  }

  onPress(x: number, y: number) {
    this.pressedButton = null;
    if (this.wheelOpen) return;
    if (this.onButton(x, y)) {
      if (this.card && this.drawnButton === this.buttonKey(this.card) &&
          this.flipAt < 0 && this.slideAt < 0 && this.shakeAt < 0) {
        this.pressedButton = this.drawnButton;
        this.btnPressed = this.pressedButton !== null;
      }
    } else if (!this.busy() && this.inCard(x, y)) this.actor.touchPress(x, y);
  }

  onPressEnd() {
    this.btnPressed = false;
    this.pressedButton = null;
    if (!this.holdPending) this.actor.touchPressEnd();
  }

  onTap(x: number, y: number) {
    if (this.wheelOpen) {
      const i = this.wheelHit(x, y);
      this.pickBuddy(i >= 0 ? BUDDIES[i] : null);
      return true;
    }
    const card = this.card;
    if (!card) return false;
    if (this.onButton(x, y) || this.pressedButton !== null) {
      if (!this.onButton(x, y) || !this.pressedButton || this.pressedButton !== this.drawnButton ||
          this.pressedButton !== this.buttonKey(card) ||
          this.flipAt >= 0 || this.slideAt >= 0 || this.shakeAt >= 0) return true;
      if (card.action?.startsWith("local:")) {
        this.host?.action(card.action);
      } else if (card.action) {
        if (this.pendingAck?.action === card.action) return true;
        this.retryAck = null;
        this.pendingAck = { action: card.action, deadline: performance.now() + ACK_TIMEOUT_MS };
        this.host?.action(card.action);
      } else {
        this.quotaDismissed = card.jobId;
        this.refresh(true);
      }
      this.sfx("pop", 1);
      return true;
    }
    if (!this.busy() && this.inCard(x, y) && this.actor.touchTap(x, y)) return true;
    if (this.inCard(x, y) && card.scene === "wait" && card.dots > 1) {
      this.waitIndex = (this.waitIndex + 1) % card.dots;
      this.refresh(true);
      return true;
    }
    return false;
  }

  onHold(x: number, y: number) {
    if (this.wheelOpen || this.busy() || !this.inCard(x, y) || !this.actor.hitTest(x, y)) return false;
    this.holdPending = true;
    this.holdAt = performance.now();
    this.holdX = x;
    this.holdY = y;
    return true;
  }

  onDragStart(x: number, y: number, dx: number, dy: number) {
    if (this.wheelOpen) return true;
    if (this.busy() || !this.inCard(x, y)) return false;
    return this.actor.touchDragStart(x, y, dx, dy);
  }

  onOwnedMove(x: number, y: number) {
    if (this.wheelOpen) this.wheelHover = this.wheelHit(x, y);
    else if (this.holdPending) {
      if (Math.abs(x - this.holdX) + Math.abs(y - this.holdY) > 14) {
        this.holdPending = false;
        this.actor.touchHold(this.holdX, this.holdY);
        this.actor.touchMove(x, y);
      }
    } else this.actor.touchMove(x, y);
  }

  onOwnedEnd(x: number, y: number, vx: number, vy: number) {
    if (this.wheelOpen) {
      const i = this.wheelHit(x, y);
      if (i >= 0) this.pickBuddy(BUDDIES[i]);
      this.wheelHover = -1;
      return;
    }
    if (this.holdPending) {
      this.holdPending = false;
      this.actor.touchPressEnd();
      return;
    }
    const sr = this.actor.spriteRect();
    const outside = !this.inCard(sr.x + sr.w / 2, sr.y + sr.h / 2);
    if (this.actor.isCarrying() && (Math.hypot(vx, vy) > 1500 || outside)) {
      this.throwVx = clamp(vx, -2500, 2500);
      this.throwVy = clamp(vy, -2500, 2500);
      if (Math.hypot(this.throwVx, this.throwVy) < 800) this.throwVy = -1200;
      this.pendingBuddy = this.nextBuddy();
      this.throwAt = performance.now();
      this.actor.touchPressEnd();
      this.sfx("wake", 1);
    } else {
      this.actor.touchEnd(vy);
    }
  }
}
