// Port of the speaker app's Motion.java: easing, a damped spring and colour helpers.

export const clamp = (v: number, lo: number, hi: number) => (v < lo ? lo : v > hi ? hi : v);
export const lerp = (a: number, b: number, t: number) => a + (b - a) * t;

export const progress = (now: number, start: number, delay: number, duration: number) =>
  clamp((now - start - delay) / duration, 0, 1);

export const easeOutCubic = (t: number) => 1 - (1 - t) ** 3;
export const easeOutQuint = (t: number) => 1 - (1 - t) ** 5;
export const easeInOutSine = (t: number) => -(Math.cos(Math.PI * t) - 1) / 2;
export const easeOutBack = (t: number) => {
  const c1 = 1.70158;
  const c3 = c1 + 1;
  const u = t - 1;
  return 1 + c3 * u * u * u + c1 * u * u;
};

export type RGBA = [number, number, number, number];

export function parseColor(hex: string | undefined, fallback: RGBA): RGBA {
  if (!hex) return fallback;
  const m = /^#?([0-9a-f]{6})([0-9a-f]{2})?$/i.exec(hex.trim());
  if (!m) return fallback;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255, m[2] ? parseInt(m[2], 16) / 255 : 1];
}

export const rgba = (c: RGBA, alpha = 1) =>
  `rgba(${c[0]},${c[1]},${c[2]},${clamp(c[3] * alpha, 0, 1).toFixed(3)})`;

export const isLight = (c: RGBA) => 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2] > 140;

/** Damped spring integrated in small fixed steps (same constants as the device). */
export class Spring {
  value: number;
  velocity = 0;
  target: number;
  constructor(value: number, public stiffness: number, public damping: number) {
    this.value = value;
    this.target = value;
  }
  step(dt: number): boolean {
    let remaining = Math.min(dt, 0.064);
    while (remaining > 0) {
      const h = Math.min(remaining, 0.004);
      const force = -this.stiffness * (this.value - this.target) - this.damping * this.velocity;
      this.velocity += force * h;
      this.value += this.velocity * h;
      remaining -= h;
    }
    if (Math.abs(this.velocity) < 0.0005 && Math.abs(this.value - this.target) < 0.0005) {
      this.value = this.target;
      this.velocity = 0;
      return false;
    }
    return true;
  }
  atRest() {
    return this.velocity === 0 && this.value === this.target;
  }
  snap(v: number) {
    this.value = v;
    this.target = v;
    this.velocity = 0;
  }
}

// ---- shared tap feel (same numbers as Motion.java) ----------------------------------------
export const PRESS_DEPTH = 0.05;
export const pressSpring = () => new Spring(0, 900, 40);
export function pressDown(s: Spring) {
  s.stiffness = 900;
  s.damping = 40;
  s.target = 1;
}
/** Release with a little bounce past rest. */
export function pressUp(s: Spring) {
  s.stiffness = 520;
  s.damping = 15;
  s.target = 0;
}
export const pressScale = (v: number) => 1 - PRESS_DEPTH * v;

/** Two quick beats then a rest, 0..1 (things that need attention without a constant wobble). */
export function heartbeat(now: number, periodMs: number) {
  const t = (now % periodMs) / periodMs;
  const beat = (at: number, w: number) => {
    const d = (t - at) / w;
    return d < 0 || d > 1 ? 0 : Math.sin(Math.PI * d);
  };
  return Math.max(beat(0, 0.07), beat(0.16, 0.07) * 0.7);
}

/** Paper bits thrown up from a point, tumbling down (port of Confetti.java). */
export class Confetti {
  private bits: { x: number; y: number; vx: number; vy: number; rot: number; vr: number; w: number; life: number; color: string }[] = [];
  private last = 0;
  private floor = 480;
  burst(cx: number, cy: number, n: number, spread: number, colors: string[], floorY: number) {
    this.floor = floorY;
    for (let k = 0; k < n && this.bits.length < 28; k++) {
      const a = ((-90 + (Math.random() - 0.5) * 110) * Math.PI) / 180;
      const sp = 260 + Math.random() * 320;
      this.bits.push({
        x: cx + (Math.random() - 0.5) * spread,
        y: cy,
        vx: Math.cos(a) * sp,
        vy: Math.sin(a) * sp,
        rot: Math.random() * 360,
        vr: (Math.random() - 0.5) * 900,
        w: 5 + Math.random() * 5,
        life: 1.1 + Math.random() * 0.5,
        color: colors[Math.floor(Math.random() * colors.length)],
      });
    }
    this.last = 0;
  }
  active() {
    return this.bits.length > 0;
  }
  draw(ctx: CanvasRenderingContext2D, now: number) {
    if (!this.bits.length) return false;
    const dt = this.last ? Math.min(0.05, (now - this.last) / 1000) : 0.016;
    this.last = now;
    this.bits = this.bits.filter((b) => {
      b.life -= dt;
      b.vy += 900 * dt;
      b.vx *= 1 - 1.6 * dt;
      b.x += b.vx * dt;
      b.y += b.vy * dt;
      b.rot += b.vr * dt;
      if (b.life <= 0 || b.y > this.floor) return false;
      const h = b.w * 0.55 * Math.abs(Math.cos((b.rot * 1.7 * Math.PI) / 180));
      ctx.save();
      ctx.globalAlpha = Math.min(1, b.life / 0.35);
      ctx.translate(b.x, b.y);
      ctx.rotate((b.rot * Math.PI) / 180);
      ctx.fillStyle = b.color;
      ctx.fillRect(-b.w / 2, -h / 2 - 0.5, b.w, h + 1);
      ctx.restore();
      return true;
    });
    if (!this.bits.length) this.last = 0;
    return this.bits.length > 0;
  }
}
