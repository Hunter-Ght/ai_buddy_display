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
