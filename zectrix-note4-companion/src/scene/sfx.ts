// Same little synthesized UI sounds as the speaker's Sfx.java, via Web Audio (no audio files).
let ac: AudioContext | null = null;
const lastPlayed = new Map<string, number>();

// WebKit starts an AudioContext created outside a click as "suspended" and never wakes it by
// itself. Sounds can fire from background updates (a task card flipping), so make the context
// early and resume it on every real user gesture.
function context(): AudioContext | null {
  try {
    ac ??= new AudioContext();
  } catch {
    return null;
  }
  return ac;
}
let gestureAt = -1e9;
function unlock() {
  gestureAt = performance.now();
  const c = context();
  if (c && c.state !== "running") void c.resume().catch(() => undefined);
}
if (typeof window !== "undefined") {
  for (const ev of ["pointerdown", "keydown", "touchstart"]) {
    window.addEventListener(ev, unlock, { capture: true, passive: true });
  }
}

type Tone = [ms: number, f0: number, f1: number, gain: number, decay: number, tremHz?: number, trem?: number];

const SOUNDS: Record<string, Tone[]> = {
  tick: [[22, 2400, 2400, 0.22, 9]],
  pop: [[80, 880, 520, 0.3, 6]],
  boop: [[120, 520, 820, 0.34, 4.5]],
  sparkle: [
    [110, 1568, 1568, 0.22, 5],
    [180, 2093, 2093, 0.22, 4],
  ],
  dizzy: [[460, 700, 300, 0.26, 2.2, 9, 0.08]],
  purr: [[240, 150, 140, 0.36, 1.6, 24, 0.7]],
  land: [[110, 160, 70, 0.5, 5]],
  wake: [[160, 420, 1100, 0.28, 3.5]],
};

export function playSfx(kind: string, pitch: number, volume: number) {
  if (volume <= 0) return;
  const key = `${kind}@${pitch}`;
  const now = performance.now();
  if (now - (lastPlayed.get(key) ?? 0) < 45) return;
  lastPlayed.set(key, now);
  const ctx = context();
  // Still waking up from this very click: schedule it, it plays as soon as resume() lands.
  // Not unlocked and no click: drop it instead of letting it queue up and burst out later.
  if (!ctx || (ctx.state !== "running" && now - gestureAt > 1000)) return;
  try {
    const g0 = (Math.min(100, volume) / 100) ** 2;
    (SOUNDS[kind] ?? SOUNDS.tick).forEach(([ms, f0, f1, gain, decay, tremHz, trem], i) => {
      const start = ctx.currentTime + i * 0.07;
      const dur = ms / 1000;
      const osc = ctx.createOscillator();
      const amp = ctx.createGain();
      osc.frequency.setValueAtTime(f0 * pitch, start);
      osc.frequency.linearRampToValueAtTime(f1 * pitch, start + dur);
      amp.gain.setValueAtTime(0, start);
      amp.gain.linearRampToValueAtTime(gain * g0, start + 0.004);
      amp.gain.exponentialRampToValueAtTime(Math.max(0.0001, gain * g0 * Math.exp(-decay)), start + dur);
      osc.connect(amp);
      if (tremHz && trem) {
        const lfo = ctx.createOscillator();
        const depth = ctx.createGain();
        lfo.frequency.value = tremHz;
        depth.gain.value = trem * gain * g0 * 0.5;
        lfo.connect(depth).connect(amp.gain);
        lfo.start(start);
        lfo.stop(start + dur);
      }
      amp.connect(ctx.destination);
      osc.start(start);
      osc.stop(start + dur + 0.02);
    });
  } catch {
    // Sound is a nicety.
  }
}
