// Same little synthesized UI sounds as the speaker's Sfx.java, via Web Audio (no audio files).
let ac: AudioContext | null = null;
const lastPlayed = new Map<string, number>();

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
  try {
    ac ??= new AudioContext();
    const g0 = (Math.min(100, volume) / 100) ** 2;
    (SOUNDS[kind] ?? SOUNDS.tick).forEach(([ms, f0, f1, gain, decay, tremHz, trem], i) => {
      const start = ac!.currentTime + i * 0.07;
      const dur = ms / 1000;
      const osc = ac!.createOscillator();
      const amp = ac!.createGain();
      osc.frequency.setValueAtTime(f0 * pitch, start);
      osc.frequency.linearRampToValueAtTime(f1 * pitch, start + dur);
      amp.gain.setValueAtTime(0, start);
      amp.gain.linearRampToValueAtTime(gain * g0, start + 0.004);
      amp.gain.exponentialRampToValueAtTime(Math.max(0.0001, gain * g0 * Math.exp(-decay)), start + dur);
      osc.connect(amp);
      if (tremHz && trem) {
        const lfo = ac!.createOscillator();
        const depth = ac!.createGain();
        lfo.frequency.value = tremHz;
        depth.gain.value = trem * gain * g0 * 0.5;
        lfo.connect(depth).connect(amp.gain);
        lfo.start(start);
        lfo.stop(start + dur);
      }
      amp.connect(ac!.destination);
      osc.start(start);
      osc.stop(start + dur + 0.02);
    });
  } catch {
    // Sound is a nicety.
  }
}
