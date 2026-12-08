// Port of the speaker app's CharacterActor.java: same rhythm, springs, blink timing and touch
// reactions (head pat, body poke, combo spin, dizzy, petting, pick-up-and-drop, night sleep).
import { assets, CharacterDef, spriteFor } from "./model";
import { clamp, easeInOutSine, easeOutBack, lerp, progress, RGBA, rgba, Spring } from "./motion";

const CROSSFADE_MS = 170;
const BLINK_MS = 120;
const SHAKE_MS = 620;
const CLAWD_ERROR_FACE_MS = 850;
const SPIN_MS = 760;
const DIZZY_MS = 2600;
const COMBO_GAP_MS = 650;
const SLEEP_AFTER_MS = 45000;
const MAX_PARTICLES = 36;

export const REACT_NONE = 0;
export const REACT_HEAD = 1;
export const REACT_BODY = 2;
export const REACT_SPIN = 3;
export const REACT_DIZZY = 4;
export const REACT_WAKE = 5;

const LINES: string[][] = [
  [],
  ["嘿嘿～", "摸摸头～", "好舒服呀", "再摸一下嘛"],
  ["哎呀！", "痒痒的！", "被你发现啦", "戳我干嘛～", "今天也要加油哦"],
  ["转圈圈！", "看我的！", "呜呼～"],
  ["别戳啦～晕了晕了", "眼冒金星…", "慢点慢点～"],
  ["啊…我醒着呢！", "嗯？天亮了吗", "刚刚眯了一下下"],
];
const PET_LINES = ["好舒服～", "呼噜呼噜…", "再摸摸～"];
const CARRY_LINES = ["放我下来～", "飞起来啦！", "好高呀"];
const LAND_LINES = ["哎哟！", "安全着陆！", "再来一次！"];

const pick = (pool: string[]) => (pool.length ? pool[Math.floor(Math.random() * pool.length)] : "");

/** Each character has its own voice for the little sounds. */
export function voice(id: string | null | undefined) {
  if (id === "lulu") return 1.25;
  if (id === "doujie") return 0.85;
  if (id === "capy") return 0.72;
  return 1.08;
}

export interface ActorListener {
  sound(kind: string): void;
  say(line: string): void;
}

interface Particle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  size: number;
  life: number;
  maxLife: number;
  gravity: number;
  kind: 0 | 1 | 2; // heart, star, Z
  color: string;
}

function heartPath(ctx: CanvasRenderingContext2D) {
  ctx.beginPath();
  ctx.moveTo(0, 0.35);
  ctx.bezierCurveTo(-0.55, -0.05, -0.5, -0.55, -0.18, -0.5);
  ctx.bezierCurveTo(-0.05, -0.48, 0, -0.38, 0, -0.3);
  ctx.bezierCurveTo(0, -0.38, 0.05, -0.48, 0.18, -0.5);
  ctx.bezierCurveTo(0.5, -0.55, 0.55, -0.05, 0, 0.35);
  ctx.closePath();
}

function starPath(ctx: CanvasRenderingContext2D) {
  ctx.beginPath();
  for (let i = 0; i < 8; i++) {
    const a = (Math.PI / 4) * i - Math.PI / 2;
    const r = i % 2 === 0 ? 0.5 : 0.14;
    const x = Math.cos(a) * r;
    const y = Math.sin(a) * r;
    if (i === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  }
  ctx.closePath();
}

export class CharacterActor {
  bounds = { x: 0, y: 0, w: 0, h: 0 };
  dst = { x: 0, y: 0, w: 0, h: 0 };
  listener: ActorListener | null = null;
  private def: CharacterDef | null = null;
  private state = "idle";
  private sprite: string | null = null;
  private prevSprite: string | null = null;
  private changedAt = 0;
  private stateSince = 0;
  private groundShadow = true;
  private accent: RGBA = [227, 110, 30, 1];
  private shadow: RGBA = [26, 26, 24, 1];
  private squash = new Spring(0, 420, 11);
  private hop = new Spring(0, 150, 9);
  private press = new Spring(0, 700, 24);
  private lean = new Spring(0, 60, 9);
  private offX = new Spring(0, 340, 24);
  private offY = new Spring(0, 340, 24);
  private dangle = new Spring(0, 120, 7);
  private held = new Spring(0, 260, 30);
  private shakeAt = -1;
  private blinkAt = 0;
  private nextBlinkAt = performance.now() + 1200;
  private doubleBlink = false;
  private lastFrame = 0;
  private nextAttentionHop = performance.now() + 2500;
  private spinAt = -1;
  private spinDir = 1;
  private dizzyUntil = 0;
  private squintUntil = 0;
  private combo = 0;
  private lastPokeAt = 0;
  private petting = false;
  private petTravel = 0;
  private nextPetHeart = 0;
  private carrying = false;
  private falling = false;
  private fallVy = 0;
  private grabDx = 0;
  private grabDy = 0;
  private lastDragX = 0;
  private lastDragAt = 0;
  private night = false;
  private sleeping = false;
  private lastInteraction = performance.now();
  private nextQuirkAt = performance.now() + 20000 + Math.random() * 20000;
  private nextZAt = 0;
  private leanUntil = 0;
  private pressedOn = false;
  private lastOwnedX = 0;
  private particles: Particle[] = [];

  setBounds(x: number, y: number, w: number, h: number) {
    this.bounds = { x, y, w, h };
  }

  setColors(accent: RGBA, ink: RGBA) {
    this.accent = accent;
    this.shadow = ink;
  }

  setNight(on: boolean) {
    this.night = on;
    if (!on) this.sleeping = false;
  }

  isSleeping() {
    return this.sleeping;
  }

  isPetting() {
    return this.petting;
  }

  currentState() {
    return this.state;
  }

  currentId() {
    return this.def?.id ?? null;
  }

  private sound(kind: string) {
    this.listener?.sound(kind);
  }

  private say(line: string) {
    if (line) this.listener?.say(line);
  }

  /** `spriteState` picks the sticker when it should differ from the behaviour state. */
  setCharacter(d: CharacterDef | null, newState: string, animate: boolean, spriteState = newState) {
    if (!d) {
      this.def = null;
      this.sprite = null;
      return;
    }
    const charChanged = !this.def || this.def.id !== d.id;
    const next = spriteFor(d, d.id === "clawd" && newState === "idle" ? "idle" : spriteState);
    const now = performance.now();
    const oldSprite = this.settledErrorFace(now) ? d.sprites.idle : this.sprite;
    if (charChanged || newState !== this.state) this.stateSince = now;
    if (d.id === "clawd" && newState === "error") assets.get(d.sprites.idle);
    this.groundShadow = d.id !== "doujie";
    this.def = d;
    if (next) {
      assets.get(next);
      (d.blink[next] ?? []).forEach((p) => assets.get(p.file));
    }
    if (charChanged || !this.sprite) {
      this.prevSprite = null;
      this.sprite = next;
      this.state = newState;
      if (animate) this.entrance();
      return;
    }
    if (next && next !== this.sprite) {
      this.prevSprite = oldSprite === next ? null : oldSprite;
      this.sprite = next;
      this.changedAt = now;
      if (animate) this.squash.velocity += 1.4;
    }
    if (newState !== this.state) {
      this.state = newState;
      if (newState !== "idle") this.wakeQuietly();
      if (animate) this.react(newState);
    }
  }

  /** Drops any carry / fall / pet in progress (e.g. when the character is swapped). */
  resetPose() {
    this.carrying = false;
    this.falling = false;
    this.petting = false;
    this.fallVy = 0;
    [this.offX, this.offY, this.held, this.dangle, this.press, this.hop, this.squash].forEach((sp) => sp.snap(0));
    this.particles = [];
  }

  isCarrying() {
    return this.carrying;
  }

  entrance() {
    this.squash.value = -0.12;
    this.squash.velocity = 0;
    this.hop.velocity = 260;
  }

  private react(s: string) {
    const now = performance.now();
    if (s === "done") {
      this.hop.velocity = 520;
      this.squash.velocity = 2.2;
      this.burst(10, 1, 0);
    } else if (s === "error") {
      this.shakeAt = now;
      this.squash.velocity = 1.2;
    } else if (s === "waiting") {
      this.hop.velocity = 330;
      this.nextAttentionHop = now + 3200;
    } else {
      this.hop.velocity = 200;
    }
  }

  private touched() {
    this.lastInteraction = performance.now();
    this.nextQuirkAt = this.lastInteraction + 25000 + Math.random() * 30000;
  }

  private wakeQuietly() {
    this.sleeping = false;
    this.touched();
  }

  hitTest(x: number, y: number) {
    const d = this.dst;
    const ix = d.w * 0.08;
    const iy = d.h * 0.05;
    const ox = this.offX.value;
    const oy = this.offY.value;
    return (
      !!this.sprite && x >= d.x + ox + ix && x <= d.x + ox + d.w - ix && y >= d.y + oy + iy && y <= d.y + oy + d.h - iy
    );
  }

  spriteRect() {
    const d = this.dst;
    return { x: d.x + this.offX.value, y: d.y + this.offY.value, w: d.w, h: d.h };
  }

  // ---- touch -------------------------------------------------------------------------------

  poke(x: number, y: number): number {
    const now = performance.now();
    this.press.target = 0;
    this.touched();
    if (this.sleeping) {
      this.sleeping = false;
      this.hop.velocity = 460;
      this.squash.velocity = -1.2;
      this.burst(4, 1, 0);
      this.sound("wake");
      return REACT_WAKE;
    }
    if (now < this.dizzyUntil) {
      this.squash.velocity += 1.2;
      return REACT_NONE;
    }
    this.combo = now - this.lastPokeAt < COMBO_GAP_MS ? this.combo + 1 : 1;
    this.lastPokeAt = now;
    if (this.combo >= 8) {
      this.combo = 0;
      this.dizzyUntil = now + DIZZY_MS;
      this.hop.velocity = 300;
      this.squash.velocity = 2.4;
      this.sound("dizzy");
      return REACT_DIZZY;
    }
    if (this.combo === 3) {
      this.spinAt = now;
      this.spinDir = x < this.dst.x + this.dst.w / 2 + this.offX.value ? -1 : 1;
      this.hop.velocity = 560;
      this.squash.velocity = 1.6;
      this.burst(9, 1, 0);
      this.sound("sparkle");
      return REACT_SPIN;
    }
    if (y < this.dst.y + this.offY.value + this.dst.h * 0.42) {
      this.squintUntil = now + 560;
      this.squash.velocity += 1.8;
      this.hop.velocity += 180;
      this.burst(5, 0, 0);
      this.sound("boop");
      return REACT_HEAD;
    }
    this.squash.velocity += 3.4;
    this.hop.velocity += 380;
    this.burst(6 + Math.floor(Math.random() * 3), 0, 0);
    this.nextBlinkAt = now + 90;
    this.sound("boop");
    return REACT_BODY;
  }

  touchPress(x: number, y: number) {
    if (!this.hitTest(x, y)) return false;
    this.pressedOn = true;
    this.press.target = 0.055;
    this.touched();
    return true;
  }

  /** The user touched something else on the page: lean toward it and give a small hop. */
  glance(x: number, _y: number) {
    if (!this.def || this.carrying || this.falling) return;
    const now = performance.now();
    this.lastInteraction = now;
    this.sleeping = false;
    const r = this.spriteRect();
    const cx = r.w > 0 ? r.x + r.w / 2 : this.bounds.x + this.bounds.w / 2;
    this.lean.target = clamp((x - cx) / 28, -10, 10);
    this.leanUntil = now + 1500;
    if (this.hop.atRest()) this.hop.velocity = 160;
    this.squintUntil = now + 500;
  }

  touchPressEnd() {
    if (this.pressedOn) {
      this.pressedOn = false;
      this.press.target = 0;
    }
  }

  touchTap(x: number, y: number) {
    if (!this.hitTest(x, y)) return false;
    this.say(pick(LINES[this.poke(x, y)] ?? []));
    return true;
  }

  touchHold(x: number, y: number) {
    if (!this.hitTest(x, y)) return false;
    this.petting = true;
    this.petTravel = 0;
    this.press.target = 0.03;
    this.nextPetHeart = performance.now();
    this.sleeping = false;
    this.touched();
    this.sound("purr");
    this.lastOwnedX = x;
    this.say(pick(PET_LINES));
    return true;
  }

  touchDragStart(x: number, y: number, dx: number, dy: number) {
    if (!this.hitTest(x, y) || Math.abs(dy) < Math.abs(dx) * 1.1) return false;
    this.carrying = true;
    this.falling = false;
    this.sleeping = false;
    this.press.target = 0;
    this.grabDx = x - this.offX.value;
    this.grabDy = y - this.offY.value;
    this.lastDragX = x;
    this.lastDragAt = performance.now();
    this.held.target = 1;
    this.squash.velocity -= 1.6;
    this.touched();
    this.sound("boop");
    this.say(pick(CARRY_LINES));
    return true;
  }

  touchMove(x: number, y: number) {
    if (this.carrying) {
      const now = performance.now();
      const dt = Math.max(1, now - this.lastDragAt) / 1000;
      const velX = (x - this.lastDragX) / dt;
      this.lastDragX = x;
      this.lastDragAt = now;
      const d = this.dst;
      this.offX.target = clamp(x - this.grabDx, -d.x - d.w * 0.3, 800 - (d.x + d.w) + d.w * 0.3);
      this.offY.target = clamp(y - this.grabDy, -d.y - d.h * 0.2, 24);
      this.dangle.velocity += clamp(-velX * 0.012, -40, 40);
      this.touched();
    } else if (this.petting) {
      this.petTravel += Math.abs(x - this.lastOwnedX);
      if (this.petTravel > 70) {
        this.petTravel = 0;
        this.squash.velocity += 0.8;
        this.burst(1, 0, 0);
        this.sound("purr");
      }
      this.touched();
    }
    this.lastOwnedX = x;
  }

  touchEnd(velY: number) {
    if (this.carrying) {
      this.carrying = false;
      this.falling = true;
      this.held.target = 0;
      this.offY.snap(this.offY.value);
      this.fallVy = clamp(velY, -900, 1400);
      this.offX.target = 0;
    } else if (this.petting) {
      this.petting = false;
      this.press.target = 0;
      this.squash.velocity += 1.2;
      this.hop.velocity += 160;
    }
    this.touchPressEnd();
  }

  private burst(n: number, kind: 0 | 1, spread: number) {
    const d = this.dst;
    if (d.w <= 0) return;
    const cx = d.x + d.w / 2 + this.offX.value;
    const cy = d.y + this.offY.value + d.h * 0.28;
    for (let i = 0; i < n; i++) {
      const ang = -Math.PI / 2 + (Math.random() - 0.5) * Math.PI * 1.1;
      const sp = 110 + Math.random() * 150;
      const heart = kind === 0;
      const color = heart
        ? i % 3 === 0
          ? "#FF7A9C"
          : rgba(this.accent)
        : i % 2 === 0
          ? rgba(this.accent)
          : "#FFC53D";
      const life = 1 + Math.random() * 0.5;
      this.particles.push({
        x: cx + (Math.random() - 0.5) * d.w * (0.4 + spread),
        y: cy,
        vx: Math.cos(ang) * sp,
        vy: Math.sin(ang) * sp - 60,
        size: heart ? 20 + Math.random() * 14 : 14 + Math.random() * 12,
        life,
        maxLife: life,
        gravity: heart ? -40 : 140,
        kind,
        color,
      });
    }
    if (this.particles.length > MAX_PARTICLES) this.particles.splice(0, this.particles.length - MAX_PARTICLES);
  }

  private floatZ() {
    const d = this.dst;
    this.particles.push({
      x: d.x + d.w * 0.66,
      y: d.y + d.h * 0.18,
      vx: 16 + Math.random() * 10,
      vy: -26,
      size: 22 + Math.random() * 8,
      life: 3,
      maxLife: 3,
      gravity: 0,
      kind: 2,
      color: rgba(this.shadow),
    });
  }

  private fit(img: HTMLImageElement) {
    const b = this.bounds;
    const s = Math.min(b.w / img.naturalWidth, b.h / img.naturalHeight);
    const w = img.naturalWidth * s;
    const h = img.naturalHeight * s;
    this.dst = { x: b.x + b.w / 2 - w / 2, y: b.y + b.h / 2 - h / 2, w, h };
  }

  private updateIdleLife(now: number) {
    const calm = this.state === "idle" || this.state === "done";
    if (
      this.night &&
      calm &&
      !this.sleeping &&
      !this.carrying &&
      !this.petting &&
      now - this.lastInteraction > SLEEP_AFTER_MS
    ) {
      this.sleeping = true;
      this.nextZAt = now + 600;
    }
    if (this.sleeping) {
      if (!this.night || !calm) this.sleeping = false;
      else if (now >= this.nextZAt) {
        this.nextZAt = now + 2400;
        this.floatZ();
      }
      return;
    }
    if (now > this.leanUntil && this.lean.target !== 0) this.lean.target = 0;
    if (!calm || this.carrying || this.falling || this.petting || now < this.nextQuirkAt) return;
    this.nextQuirkAt = now + 30000 + Math.random() * 40000;
    const r = Math.floor(Math.random() * 3);
    if (r === 0) this.squash.velocity -= 1.8;
    else if (r === 1) {
      this.lean.target = Math.random() < 0.5 ? 5 : -5;
      this.leanUntil = now + 1400;
    } else this.hop.velocity = 220;
  }

  private settledErrorFace(now: number) {
    return this.def?.id === "clawd" && this.state === "error" && now - this.stateSince >= CLAWD_ERROR_FACE_MS;
  }

  draw(ctx: CanvasRenderingContext2D, now: number) {
    if (!this.def || !this.sprite) return;
    const dt = this.lastFrame === 0 ? 0.016 : Math.min(0.064, (now - this.lastFrame) / 1000);
    this.lastFrame = now;
    // Clawd and Codex both type on a little laptop, so they share the gentle two-tap bob.
    const laptop = this.def.id === "clawd" || this.def.id === "codex";
    const idle = this.settledErrorFace(now) ? assets.get(this.def.sprites.idle) : null;
    const displayedSprite = idle ? this.def.sprites.idle : this.sprite;
    const bmp = idle ?? assets.get(this.sprite);
    const prev = this.prevSprite ? assets.get(this.prevSprite) : null;
    const fade = this.prevSprite ? progress(now, this.changedAt, 0, CROSSFADE_MS) : 1;
    if (fade >= 1) this.prevSprite = null;
    const layout = bmp ?? prev;
    if (!layout) return;
    this.fit(layout);
    [this.squash, this.hop, this.press, this.lean, this.dangle, this.offX, this.held].forEach((s) => s.step(dt));
    if (this.carrying) {
      this.offY.step(dt);
    } else if (this.falling) {
      this.fallVy += 3200 * dt;
      this.offY.value += this.fallVy * dt;
      if (this.offY.value >= 0) {
        this.offY.value = 0;
        if (this.fallVy > 280) {
          this.squash.velocity += clamp(this.fallVy / 260, 1, 5);
          this.burst(4, 1, 0.3);
          if (this.fallVy > 700) {
            this.sound("land");
            this.say(pick(LAND_LINES));
          }
          this.fallVy = -this.fallVy * 0.3;
        } else {
          this.falling = false;
          this.fallVy = 0;
        }
      }
      this.offY.target = this.offY.value;
    }
    this.updateIdleLife(now);

    const t = now / 1000;
    let breathPeriod = 4.6;
    let breathAmp = 0.012;
    let swayDeg = 1.0;
    let swayPeriod = 6.2;
    let bob = 0;
    let droop = 0;
    if (this.sleeping) {
      breathPeriod = 6;
      breathAmp = 0.02;
      swayDeg = 0.4;
      swayPeriod = 9;
      droop = 2.2;
    } else if (this.petting) {
      breathPeriod = 1.6;
      breathAmp = 0.016;
      swayDeg = 3.2;
      swayPeriod = 1.4;
    } else if (this.state === "working") {
      breathPeriod = 1.25;
      breathAmp = 0.014;
      swayDeg = 0.9;
      swayPeriod = 2.5;
      if (laptop) {
        // Tap twice, then pause. Keep the laptop nearly level.
        const beat = ((now - this.stateSince) % 2000) / 220;
        bob = beat < 2 ? 2.5 * Math.sin(Math.PI * (beat % 1)) : 0;
        swayDeg = 0.35;
      } else {
        bob = Math.abs(Math.sin((t * Math.PI) / 0.62)) * 5;
      }
    } else if (this.state === "waiting") {
      breathPeriod = 2.3;
      breathAmp = 0.014;
      swayDeg = 1.8;
      swayPeriod = 3.0;
      if (now > this.nextAttentionHop && this.hop.atRest() && !this.carrying && !this.falling) {
        this.hop.velocity = 240;
        this.nextAttentionHop = now + 3600;
      }
    } else if (this.state === "done") {
      breathPeriod = 3.0;
      breathAmp = 0.015;
      swayDeg = 1.5;
      swayPeriod = 3.8;
    } else if (this.state === "error") {
      breathPeriod = 5.2;
      breathAmp = 0.009;
      swayDeg = 0.6;
      swayPeriod = 6.5;
      droop = -1.6;
    }
    const breath = Math.sin((t * 2 * Math.PI) / breathPeriod);
    const sq = this.squash.value + this.press.value;
    const k = this.held.value;
    const sy = 1 + breathAmp * breath - sq + 0.05 * k;
    const sx = 1 - breathAmp * 0.55 * breath + sq * 0.7 - 0.03 * k;
    let rot = swayDeg * Math.sin((t * 2 * Math.PI) / swayPeriod) + droop + this.lean.value + this.dangle.value;
    if (this.shakeAt >= 0) {
      const p = (now - this.shakeAt) / SHAKE_MS;
      if (p >= 1) this.shakeAt = -1;
      else rot += 7 * (1 - p) * Math.sin(p * 34);
    }
    let spin = 0;
    if (this.spinAt >= 0) {
      const p = progress(now, this.spinAt, 0, SPIN_MS);
      if (p >= 1) this.spinAt = -1;
      else spin = this.spinDir * 360 * easeInOutSine(p);
    }
    const dizzy = now < this.dizzyUntil;
    if (dizzy) rot += 9 * ((this.dizzyUntil - now) / DIZZY_MS) * Math.sin(t * 2 * Math.PI * 1.3);
    const lift = Math.max(0, this.hop.value) + bob;
    const d = this.dst;
    const ox = this.offX.value;
    const oy = this.offY.value;
    const ax = d.x + d.w / 2 + ox;
    const ay = d.y + d.h;

    if (this.groundShadow) {
      const sk = clamp(1 - (lift - oy) / 160, 0.35, 1);
      ctx.fillStyle = rgba(this.shadow, 0.1 * sk);
      ctx.beginPath();
      ctx.ellipse(ax, ay - 2, d.w * 0.3 * sk * sx, 8, 0, 0, Math.PI * 2);
      ctx.fill();
    }

    // Pivot at the feet normally, at the finger while held, blended so nothing jumps.
    const px = lerp(d.x + d.w / 2, this.grabDx, k);
    const py = lerp(ay, this.grabDy, k);
    ctx.save();
    ctx.translate(ox, oy - lift);
    ctx.translate(px, py);
    ctx.rotate((rot * Math.PI) / 180);
    ctx.scale(sx, sy);
    ctx.translate(-px, -py);
    if (spin) {
      const cx = d.x + d.w / 2;
      const cy = d.y + d.h / 2;
      ctx.translate(cx, cy);
      ctx.rotate((spin * Math.PI) / 180);
      ctx.translate(-cx, -cy);
    }
    if (prev && this.prevSprite) {
      ctx.globalAlpha = 1 - fade;
      ctx.drawImage(prev, d.x, d.y, d.w, d.h);
    }
    if (bmp) {
      ctx.globalAlpha = fade;
      ctx.drawImage(bmp, d.x, d.y, d.w, d.h);
      ctx.globalAlpha = 1;
      const shut = this.sleeping || this.petting || now < this.squintUntil || dizzy;
      this.drawEyes(ctx, now, bmp, displayedSprite, shut);
    }
    ctx.globalAlpha = 1;
    ctx.restore();

    if (dizzy) this.drawDizzyStars(ctx, now, ax, d.y + oy - lift + d.h * 0.08);
    if (this.petting && now >= this.nextPetHeart) {
      this.nextPetHeart = now + 320;
      this.burst(1, 0, 0);
    }
    this.drawParticles(ctx, dt);
  }

  private drawEyes(ctx: CanvasRenderingContext2D, now: number, bmp: HTMLImageElement, sprite: string, shut: boolean) {
    let closed = shut;
    if (!shut) {
      if (now >= this.nextBlinkAt && this.blinkAt === 0) {
        this.blinkAt = now;
        this.doubleBlink = Math.random() < 0.22;
      }
      if (this.blinkAt !== 0) {
        const p = (now - this.blinkAt) / BLINK_MS;
        if (p >= 1) {
          if (this.doubleBlink) {
            this.doubleBlink = false;
            this.blinkAt = now + 70;
          } else {
            this.blinkAt = 0;
            this.nextBlinkAt = now + 2400 + Math.random() * 3400;
          }
        } else if (p >= 0) closed = true;
      }
    }
    if (!closed || !this.def) return;
    const patches = this.def.blink[sprite];
    if (!patches?.length) return;
    const scale = this.dst.w / bmp.naturalWidth;
    for (const patch of patches) {
      const pb = assets.get(patch.file);
      if (!pb) continue;
      ctx.drawImage(
        pb,
        this.dst.x + patch.x * scale,
        this.dst.y + patch.y * scale,
        pb.naturalWidth * scale,
        pb.naturalHeight * scale,
      );
    }
  }

  private drawDizzyStars(ctx: CanvasRenderingContext2D, now: number, cx: number, cy: number) {
    const t = now / 1000;
    const rx = this.dst.w * 0.26;
    for (let i = 0; i < 3; i++) {
      const a = t * 4.2 + (i * 2 * Math.PI) / 3;
      const depth = 0.75 + 0.25 * Math.sin(a);
      ctx.save();
      ctx.fillStyle = i === 1 ? rgba(this.accent) : "#FFC53D";
      ctx.translate(cx + Math.cos(a) * rx, cy + Math.sin(a) * rx * 0.28);
      ctx.scale(22 * depth, 22 * depth);
      starPath(ctx);
      ctx.fill();
      ctx.restore();
    }
  }

  private drawParticles(ctx: CanvasRenderingContext2D, dt: number) {
    for (let i = this.particles.length - 1; i >= 0; i--) {
      const p = this.particles[i];
      p.life -= dt;
      if (p.life <= 0) {
        this.particles.splice(i, 1);
        continue;
      }
      p.vy += p.gravity * dt;
      p.vx *= 0.985;
      p.x += p.vx * dt;
      p.y += p.vy * dt;
      const age = 1 - p.life / p.maxLife;
      const alpha = age < 0.15 ? age / 0.15 : clamp(p.life / (p.maxLife * 0.5), 0, 1);
      ctx.save();
      if (p.kind === 2) {
        ctx.globalAlpha = alpha * 0.55;
        ctx.fillStyle = p.color;
        ctx.font = `700 ${p.size * (0.7 + 0.4 * age)}px -apple-system, sans-serif`;
        ctx.textAlign = "center";
        ctx.fillText("Z", p.x + Math.sin(age * 6) * 6, p.y);
        ctx.restore();
        continue;
      }
      const s = p.size * (age < 0.2 ? easeOutBack(age / 0.2) : 1);
      ctx.globalAlpha = alpha;
      ctx.fillStyle = p.color;
      ctx.translate(p.x, p.y);
      ctx.rotate(((p.kind === 0 ? Math.sin(age * 9) * 12 : age * 220) * Math.PI) / 180);
      ctx.scale(s, s);
      if (p.kind === 0) heartPath(ctx);
      else starPath(ctx);
      ctx.fill();
      ctx.restore();
    }
  }
}
