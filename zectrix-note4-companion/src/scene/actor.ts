// Port of the speaker app's CharacterActor.java (same rhythm, springs and blink timing).
import { assets, CharacterDef, spriteFor } from "./model";
import { clamp, easeOutBack, progress, RGBA, rgba, Spring } from "./motion";

const CROSSFADE_MS = 170;
const BLINK_MS = 120;
const SHAKE_MS = 620;

interface Particle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  size: number;
  life: number;
  maxLife: number;
  heart: boolean;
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
  private def: CharacterDef | null = null;
  private state = "idle";
  private sprite: string | null = null;
  private prevSprite: string | null = null;
  private changedAt = 0;
  private groundShadow = true;
  private accent: RGBA = [227, 110, 30, 1];
  private shadow: RGBA = [26, 26, 24, 1];
  private squash = new Spring(0, 420, 11);
  private hop = new Spring(0, 150, 9);
  private shakeAt = -1;
  private blinkAt = 0;
  private nextBlinkAt = performance.now() + 1200;
  private doubleBlink = false;
  private lastFrame = 0;
  private nextAttentionHop = performance.now() + 2500;
  private particles: Particle[] = [];

  setBounds(x: number, y: number, w: number, h: number) {
    this.bounds = { x, y, w, h };
  }

  setColors(accent: RGBA, ink: RGBA) {
    this.accent = accent;
    this.shadow = ink;
  }

  currentState() {
    return this.state;
  }

  currentId() {
    return this.def?.id ?? null;
  }

  setCharacter(d: CharacterDef | null, newState: string, animate: boolean) {
    if (!d) {
      this.def = null;
      this.sprite = null;
      return;
    }
    const charChanged = !this.def || this.def.id !== d.id;
    const next = spriteFor(d, newState);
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
      this.prevSprite = this.sprite;
      this.sprite = next;
      this.changedAt = performance.now();
      if (animate) this.squash.velocity += 1.4;
    }
    if (newState !== this.state) {
      this.state = newState;
      if (animate) this.react(newState);
    }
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
      this.burst(10, false);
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

  poke() {
    this.squash.velocity += 3.4;
    this.hop.velocity += 380;
    this.burst(6 + Math.floor(Math.random() * 3), true);
    this.nextBlinkAt = performance.now() + 90;
  }

  hitTest(x: number, y: number) {
    const d = this.dst;
    const ix = d.w * 0.08;
    const iy = d.h * 0.05;
    return !!this.sprite && x >= d.x + ix && x <= d.x + d.w - ix && y >= d.y + iy && y <= d.y + d.h - iy;
  }

  private burst(n: number, hearts: boolean) {
    const d = this.dst;
    if (d.w <= 0) return;
    const cx = d.x + d.w / 2;
    const cy = d.y + d.h * 0.28;
    for (let i = 0; i < n; i++) {
      const ang = -Math.PI / 2 + (Math.random() - 0.5) * Math.PI * 1.1;
      const sp = 110 + Math.random() * 150;
      const color = hearts
        ? i % 3 === 0
          ? "#FF7A9C"
          : rgba(this.accent)
        : i % 2 === 0
          ? rgba(this.accent)
          : "#FFC53D";
      const life = 1 + Math.random() * 0.5;
      this.particles.push({
        x: cx + (Math.random() - 0.5) * d.w * 0.4,
        y: cy,
        vx: Math.cos(ang) * sp,
        vy: Math.sin(ang) * sp - 60,
        size: hearts ? 20 + Math.random() * 14 : 14 + Math.random() * 12,
        life,
        maxLife: life,
        heart: hearts,
        color,
      });
    }
    if (this.particles.length > 40) this.particles.splice(0, this.particles.length - 40);
  }

  private fit(img: HTMLImageElement) {
    const b = this.bounds;
    const s = Math.min(b.w / img.naturalWidth, b.h / img.naturalHeight);
    const w = img.naturalWidth * s;
    const h = img.naturalHeight * s;
    this.dst = { x: b.x + b.w / 2 - w / 2, y: b.y + b.h / 2 - h / 2, w, h };
  }

  draw(ctx: CanvasRenderingContext2D, now: number) {
    if (!this.def || !this.sprite) return;
    const dt = this.lastFrame === 0 ? 0.016 : Math.min(0.064, (now - this.lastFrame) / 1000);
    this.lastFrame = now;
    const bmp = assets.get(this.sprite);
    const prev = this.prevSprite ? assets.get(this.prevSprite) : null;
    const fade = this.prevSprite ? progress(now, this.changedAt, 0, CROSSFADE_MS) : 1;
    if (fade >= 1) this.prevSprite = null;
    const layout = bmp ?? prev;
    if (!layout) return;
    this.fit(layout);
    this.squash.step(dt);
    this.hop.step(dt);

    const t = now / 1000;
    let breathPeriod = 4.6;
    let breathAmp = 0.012;
    let swayDeg = 1.0;
    let swayPeriod = 6.2;
    let bob = 0;
    let droop = 0;
    if (this.state === "working") {
      breathPeriod = 1.25;
      breathAmp = 0.014;
      swayDeg = 0.9;
      swayPeriod = 2.5;
      bob = Math.abs(Math.sin((t * Math.PI) / 0.62)) * 5;
    } else if (this.state === "waiting") {
      breathPeriod = 2.3;
      breathAmp = 0.014;
      swayDeg = 1.8;
      swayPeriod = 3.0;
      if (now > this.nextAttentionHop && this.hop.atRest()) {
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
    const sq = this.squash.value;
    const sy = 1 + breathAmp * breath - sq;
    const sx = 1 - breathAmp * 0.55 * breath + sq * 0.7;
    let rot = swayDeg * Math.sin((t * 2 * Math.PI) / swayPeriod) + droop;
    if (this.shakeAt >= 0) {
      const p = (now - this.shakeAt) / SHAKE_MS;
      if (p >= 1) this.shakeAt = -1;
      else rot += 7 * (1 - p) * Math.sin(p * 34);
    }
    const lift = Math.max(0, this.hop.value) + bob;
    const d = this.dst;
    const ax = d.x + d.w / 2;
    const ay = d.y + d.h;

    if (this.groundShadow) {
      const k = clamp(1 - lift / 140, 0.55, 1);
      ctx.fillStyle = rgba(this.shadow, 0.1 * k);
      const sw = d.w * 0.3 * k * sx;
      ctx.beginPath();
      ctx.ellipse(ax, ay - 2, sw, 8, 0, 0, Math.PI * 2);
      ctx.fill();
    }

    ctx.save();
    ctx.translate(ax, ay - lift);
    ctx.rotate((rot * Math.PI) / 180);
    ctx.scale(sx, sy);
    ctx.translate(-ax, -ay);
    if (prev && this.prevSprite) {
      ctx.globalAlpha = 1 - fade;
      ctx.drawImage(prev, d.x, d.y, d.w, d.h);
    }
    if (bmp) {
      ctx.globalAlpha = fade;
      ctx.drawImage(bmp, d.x, d.y, d.w, d.h);
      ctx.globalAlpha = 1;
      this.drawBlink(ctx, now, bmp);
    }
    ctx.globalAlpha = 1;
    ctx.restore();
    this.drawParticles(ctx, dt);
  }

  private drawBlink(ctx: CanvasRenderingContext2D, now: number, bmp: HTMLImageElement) {
    if (now >= this.nextBlinkAt && this.blinkAt === 0) {
      this.blinkAt = now;
      this.doubleBlink = Math.random() < 0.22;
    }
    if (this.blinkAt === 0) return;
    const p = (now - this.blinkAt) / BLINK_MS;
    if (p >= 1) {
      if (this.doubleBlink) {
        this.doubleBlink = false;
        this.blinkAt = now + 70;
      } else {
        this.blinkAt = 0;
        this.nextBlinkAt = now + 2400 + Math.random() * 3400;
      }
      return;
    }
    if (p < 0 || !this.def || !this.sprite) return;
    const patches = this.def.blink[this.sprite];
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

  private drawParticles(ctx: CanvasRenderingContext2D, dt: number) {
    for (let i = this.particles.length - 1; i >= 0; i--) {
      const p = this.particles[i];
      p.life -= dt;
      if (p.life <= 0) {
        this.particles.splice(i, 1);
        continue;
      }
      p.vy += (p.heart ? -40 : 140) * dt;
      p.vx *= 0.985;
      p.x += p.vx * dt;
      p.y += p.vy * dt;
      const age = 1 - p.life / p.maxLife;
      const alpha = age < 0.15 ? age / 0.15 : clamp(p.life / (p.maxLife * 0.5), 0, 1);
      const s = p.size * (age < 0.2 ? easeOutBack(age / 0.2) : 1);
      ctx.save();
      ctx.globalAlpha = alpha;
      ctx.fillStyle = p.color;
      ctx.translate(p.x, p.y);
      ctx.rotate(((p.heart ? Math.sin(age * 9) * 12 : age * 220) * Math.PI) / 180);
      ctx.scale(s, s);
      if (p.heart) heartPath(ctx);
      else starPath(ctx);
      ctx.fill();
      ctx.restore();
    }
  }
}
