// Live preview of what the LX04 shows with the v2.2 speaker app: the same scene, pages, swipe
// physics and character animation, drawn on a canvas inside the Mac app's device mockup.
import { forwardRef, useCallback, useEffect, useImperativeHandle, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { goOffline, parseScene, Scene, syncedLabel } from "./model";
import { clamp, isLight, rgba, Spring } from "./motion";
import { CompanionPage, H, HeroPage, ImagePage, Page, QuotaPage, TodayPage, touchState, W } from "./pages";
import { FocusPage } from "./focus";

export const PAGE_LABELS: Record<string, string> = {
  hero: "总览",
  today: "今天",
  quota: "额度",
  companion: "陪伴",
  gallery: "画廊",
};

export interface ScenePreviewHandle {
  goTo(key: string, animate?: boolean): void;
  step(direction: number): void;
}

interface Props {
  /** Changes whenever the Mac state changes, so the scene is re-fetched. */
  refreshKey: string;
  onDoubleTap?: () => void;
  onVerticalSwipe?: (direction: number) => void;
  /** `byUser`: the user turned the page here (not a page-list refresh or a `goTo`). */
  onPageChange?: (key: string, keys: string[], byUser: boolean) => void;
  /** A page asks the Mac to do something ("buddy:<id>", "ack:<state>:<time>:<id>"), like the speaker would. */
  onAction?: (action: string) => void;
  /** Show what the speaker shows when no computer is connected. */
  offline?: boolean;
}

const DOUBLE_TAP_MS = 280;
const LONG_PRESS_MS = 520;
const HOLD_MS = 260;
const WRAP_GLOW_MS = 650;
const DOTS_HOLD_MS = 1600;

export const ScenePreview = forwardRef<ScenePreviewHandle, Props>(function ScenePreview(
  { refreshKey, onDoubleTap, onVerticalSwipe, onPageChange, onAction, offline = false },
  ref,
) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [error, setError] = useState<string | null>(null);
  const [ready, setReady] = useState(false);

  // Everything the animation loop touches lives in a mutable ref (no React re-renders per frame).
  const st = useRef({
    picture: null as HeroPage | null,
    focus: new FocusPage(),
    pages: {
      hero: new HeroPage(),
      today: new TodayPage(),
      quota: new QuotaPage(),
      companion: new CompanionPage(),
      gallery: new ImagePage(),
    } as Record<string, Page>,
    keys: [] as string[],
    scene: null as Scene | null,
    position: 0,
    settled: 0,
    spring: new Spring(0, 230, 28),
    mode: "idle" as "idle" | "pending" | "drag_h" | "drag_v" | "owned",
    /** The current page turn was asked for by `goTo` (e.g. the speaker turned), not the user. */
    programmatic: false,
    downX: 0,
    downY: 0,
    pressV: { x: 0, y: 0 },
    pressed: false,
    /** Last pointer / wheel activity: the preview runs at full frame rate shortly after it. */
    touchedAt: 0,
    lastDraw: 0,
    /** Whether the canvas is on screen (an IntersectionObserver keeps this current). */
    visible: true,
    dragStart: 0,
    samples: [] as { x: number; y: number; t: number }[],
    longPressTimer: 0 as number | ReturnType<typeof setTimeout>,
    holdTimer: 0 as number | ReturnType<typeof setTimeout>,
    wrapGlowAt: -1,
    wrapSide: 1,
    longPressFired: false,
    singleTapAt: -1,
    dotsShownAt: -1,
    lastStep: 0,
    /** Connection pill (offline), in design coordinates; null when not shown. */
    linkRect: null as null | { x: number; y: number; w: number; h: number },
  });
  const offlineRef = useRef(offline);
  offlineRef.current = offline;
  const cbs = useRef({ onDoubleTap, onVerticalSwipe, onPageChange, onAction });
  cbs.current = { onDoubleTap, onVerticalSwipe, onPageChange, onAction };
  useEffect(() => {
    const host = {
      confirm: () => cbs.current.onDoubleTap?.(),
      action: (a: string) => {
        if (a.startsWith("local:page:")) {
          // A page asked to show another (hold a quota ring → the quota page).
          const idx = s.keys.indexOf(a.slice("local:page:".length));
          if (idx >= 0 && idx !== s.settled) {
            const count = Math.max(1, s.keys.length);
            animateTo(idx + Math.round((s.position - idx) / count) * count);
          }
          return;
        }
        cbs.current.onAction?.(a);
      },
    };
    const s = st.current;
    s.picture = s.pages.hero as HeroPage;
    [...Object.values(s.pages), s.focus].forEach((pg) => (pg.host = host));
  }, []);

  const n = () => st.current.keys.length;
  const delta = (i: number) => {
    const count = n();
    let d = i - st.current.position;
    if (count <= 1) return d;
    d = d % count;
    if (d > count / 2) d -= count;
    else if (d <= -count / 2) d += count;
    return d;
  };

  const settle = useCallback(() => {
    const s = st.current;
    const count = n();
    if (!count) return;
    const raw = Math.round(s.position);
    const idx = ((raw % count) + count) % count;
    if (count > 2 && raw !== idx) {
      s.wrapGlowAt = performance.now();
      s.wrapSide = raw >= count ? 1 : -1;
    }
    s.position = idx;
    s.spring.snap(idx);
    const changed = idx !== s.settled;
    s.settled = idx;
    s.dotsShownAt = performance.now();
    const byUser = !s.programmatic;
    s.programmatic = false;
    if (changed) {
      s.pages[s.keys[idx]].sfx("tick", 1);
      s.pages[s.keys[idx]].onEnter();
      cbs.current.onPageChange?.(s.keys[idx], s.keys, byUser);
    }
  }, []);

  const animateTo = useCallback((target: number, velocity = 0) => {
    const s = st.current;
    s.spring.target = target;
    s.spring.velocity = velocity;
    s.lastStep = 0;
    s.dotsShownAt = performance.now();
  }, []);

  useImperativeHandle(ref, () => ({
    goTo(key: string, animate = true) {
      const s = st.current;
      const idx = s.keys.indexOf(key);
      if (idx < 0 || idx === s.settled) return;
      s.programmatic = true;
      if (!animate) {
        s.position = idx;
        s.spring.snap(idx);
        settle();
        return;
      }
      const count = n();
      animateTo(idx + Math.round((s.position - idx) / count) * count);
    },
    step(direction: number) {
      const s = st.current;
      if (n() > 1) animateTo(Math.round(s.position) + (direction >= 0 ? 1 : -1));
    },
  }));

  // Fetch the scene whenever the Mac state changes (at most every 1.5 s: while an agent works
  // the Mac re-renders every second, but the scene only really changes on events).
  const lastFetch = useRef(0);
  useEffect(() => {
    let cancelled = false;
    const wait = Math.max(0, lastFetch.current + 1500 - performance.now());
    const timer = setTimeout(() => {
    lastFetch.current = performance.now();
    invoke<unknown>("get_scene_preview")
      .then((payload) => {
        if (cancelled) return;
        const live = parseScene(payload);
        const scene = offlineRef.current ? goOffline(live) : live;
        const s = st.current;
        const first = !s.scene;
        // The hero slot is the Mac picture, or the focus card the speaker draws itself.
        const heroPage = scene.heroKind === "focus" ? s.focus : (s.picture ?? s.pages.hero);
        if (s.pages.hero !== heroPage) {
          s.pages.hero = heroPage;
          if (s.scene) heroPage.onEnter();
        }
        const keys = scene.pages.filter((k) => s.pages[k]);
        const currentKey = s.keys[s.settled];
        if (keys.join() !== s.keys.join()) {
          s.keys = keys;
          const idx = Math.max(0, currentKey ? keys.indexOf(currentKey) : 0);
          s.settled = idx;
          s.position = idx;
          s.spring.snap(idx);
          cbs.current.onPageChange?.(keys[idx], keys, false);
        }
        keys.forEach((k) => s.pages[k].bind(scene, !first));
        if (first) s.pages[keys[s.settled]]?.onEnter();
        s.scene = scene;
        setError(null);
        setReady(true);
      })
      .catch((e) => !cancelled && setError(String(e)));
    }, wait);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [refreshKey]);

  // Static parts of a layered page, cached at device resolution (see Page.pass).
  const layers = useRef(new Map<string, { c: HTMLCanvasElement; v: number }>());
  const drawLayered = (page: Page, key: string, ctx: CanvasRenderingContext2D, now: number, scale: number) => {
    if (!page.layered() || page.staticBusy) return false;
    const pw = Math.max(1, Math.round(W * scale));
    const ph = Math.max(1, Math.round(H * scale));
    let L = layers.current.get(key);
    if (!L) {
      L = { c: document.createElement("canvas"), v: 0 };
      layers.current.set(key, L);
    }
    const layer = L;
    if (layer.c.width !== pw || layer.c.height !== ph) {
      layer.c.width = pw;
      layer.c.height = ph;
      layer.v = 0;
    }
    const record = () => {
      const o = layer.c.getContext("2d");
      if (!o) return false;
      o.setTransform(1, 0, 0, 1, 0, 0);
      o.clearRect(0, 0, pw, ph);
      o.setTransform(pw / W, 0, 0, ph / H, 0, 0);
      o.fillStyle = rgba(page.background());
      o.fillRect(0, 0, W, H);
      page.pass = 1;
      try {
        page.draw(o, now);
      } finally {
        page.pass = 0;
      }
      layer.v = page.staticVersion;
      return true;
    };
    if (layer.v !== page.staticVersion && !record()) return false;
    if (page.staticBusy) return false;
    ctx.drawImage(layer.c, 0, 0, W, H);
    page.pass = 2;
    try {
      page.draw(ctx, now);
    } finally {
      page.pass = 0;
    }
    // Timers in the live pass may have changed static content: refresh the cache.
    if (layer.v !== page.staticVersion) record();
    return true;
  };

  // Animation loop. Idle animations (breathing, blinking, rings) run at 30 fps, which looks the
  // same and costs half of the display's 60; touches, drags and page turns get the full rate.
  // Nothing is drawn while the window is hidden or the preview is scrolled out of view.
  useEffect(() => {
    let raf = 0;
    const canvasEl = canvasRef.current;
    const io =
      canvasEl && "IntersectionObserver" in window
        ? new IntersectionObserver((entries) => {
            st.current.visible = entries.some((e) => e.isIntersecting);
          })
        : null;
    if (io && canvasEl) io.observe(canvasEl);
    const frame = () => {
      raf = requestAnimationFrame(frame);
      const canvas = canvasRef.current;
      const s = st.current;
      if (!canvas || !s.scene || !s.keys.length) return;
      if (document.hidden || !s.visible) return;
      const t = performance.now();
      const busy = s.pressed || s.mode !== "idle" || !s.spring.atRest() || t - s.touchedAt < 1500;
      if (!busy && t - s.lastDraw < 32) return;
      s.lastDraw = t;
      const dpr = window.devicePixelRatio || 1;
      const cw = canvas.clientWidth;
      const ch = canvas.clientHeight;
      if (canvas.width !== Math.round(cw * dpr) || canvas.height !== Math.round(ch * dpr)) {
        canvas.width = Math.round(cw * dpr);
        canvas.height = Math.round(ch * dpr);
      }
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      const now = performance.now();

      if (s.mode !== "drag_h" && !s.spring.atRest()) {
        const dt = s.lastStep === 0 ? 0.016 : (now - s.lastStep) / 1000;
        s.lastStep = now;
        const moving = s.spring.step(dt);
        s.position = s.spring.value;
        if (!moving) {
          s.lastStep = 0;
          settle();
        }
      }

      const scale = Math.min(canvas.width / W, canvas.height / H);
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.fillStyle = "#000";
      ctx.fillRect(0, 0, canvas.width, canvas.height);
      ctx.setTransform(scale, 0, 0, scale, (canvas.width - W * scale) / 2, (canvas.height - H * scale) / 2);

      // Back page first (sliding away), then the front one on top.
      const order = s.keys
        .map((k, i) => ({ k, d: n() === 1 ? 0 : delta(i) }))
        .filter((e) => Math.abs(e.d) < 0.999)
        .sort((a, b) => a.d - b.d);
      const hero = s.pages.hero as HeroPage | FocusPage;
      const comp = s.pages.companion as CompanionPage;
      hero.setActive(order.some((e) => e.k === "hero"));
      comp.setActive(order.some((e) => e.k === "companion"));
      for (const { k, d } of order) {
        const page = s.pages[k];
        ctx.save();
        if (d >= 0) {
          ctx.translate(d * W, 0);
        } else {
          const a = -d;
          const sc = 1 - 0.06 * a;
          ctx.translate(-a * W * 0.3 + (W * (1 - sc)) / 2, (H * (1 - sc)) / 2);
          ctx.scale(sc, sc);
        }
        ctx.beginPath();
        ctx.rect(0, 0, W, H);
        ctx.clip();
        if (!(d === 0 && drawLayered(page, k, ctx, now, scale))) {
          page.pass = 0;
          ctx.fillStyle = rgba(page.background());
          ctx.fillRect(0, 0, W, H);
          page.draw(ctx, now);
        }
        if (d < 0) {
          ctx.fillStyle = `rgba(0,0,0,${0.3 * -d})`;
          ctx.fillRect(0, 0, W, H);
        }
        ctx.restore();
      }

      // Soft light along the edge the first page came in from after looping around.
      if (s.wrapGlowAt >= 0) {
        const p = (now - s.wrapGlowAt) / WRAP_GLOW_MS;
        if (p >= 1) s.wrapGlowAt = -1;
        else {
          const cur = s.pages[s.keys[s.settled]];
          const a = Math.sin(Math.PI * Math.min(1, p * 1.6)) * (1 - p);
          const band = W * 0.012;
          for (let i = 0; i < 6; i++) {
            ctx.fillStyle = rgba(cur.pal.accent, a * 0.3 * (1 - i / 6));
            const x0 = s.wrapSide > 0 ? W - band * (i + 1) : band * i;
            ctx.fillRect(x0, 0, band, H);
          }
        }
      }

      // Connection pill while offline (the focus card explains it on the first page).
      s.linkRect = null;
      const curKey = s.keys[s.settled];
      if (s.scene.offline && !(curKey === "hero" && Math.abs(s.position - s.settled) < 0.5)) {
        const label = `${s.scene.offlineNote ?? "没连上电脑"} · 数据截至 ${syncedLabel(s.scene)}`;
        ctx.font = "14px -apple-system, 'PingFang SC', sans-serif";
        const tw = ctx.measureText(label).width;
        const w = 24 + 8 + 8 + tw;
        const h = 26;
        const x = (W - w) / 2;
        const y = 8;
        const light = isLight(s.pages[curKey].background());
        ctx.fillStyle = light ? "rgba(26,26,24,0.9)" : "rgba(255,255,255,0.9)";
        ctx.beginPath();
        ctx.roundRect(x, y, w, h, h / 2);
        ctx.fill();
        ctx.fillStyle = "#9AA0A6";
        ctx.beginPath();
        ctx.arc(x + 16, y + h / 2, 4, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = light ? "#fff" : "#1A1A18";
        ctx.textBaseline = "alphabetic";
        ctx.fillText(label, x + 28, y + h / 2 + 5);
        s.linkRect = { x, y, w, h };
      }

      // Page dots
      const count = n();
      if (count > 1 && s.dotsShownAt >= 0) {
        const dragging = s.mode === "drag_h" || !s.spring.atRest();
        const alpha = dragging ? 1 : 1 - clamp((now - s.dotsShownAt - DOTS_HOLD_MS) / 420, 0, 1);
        if (alpha > 0) {
          const cur = s.pages[s.keys[s.settled]];
          const base = isLight(cur.background()) ? "26,26,24" : "255,255,255";
          const r = 4.5;
          const gap = 12;
          const pill = 20;
          const widths = s.keys.map((_, i) => r * 2 + (pill - r * 2) * Math.max(0, 1 - Math.abs(delta(i))));
          let x = (W - widths.reduce((a, b) => a + b, 0) - gap * (count - 1)) / 2;
          widths.forEach((w, i) => {
            const close = Math.max(0, 1 - Math.abs(delta(i)));
            ctx.fillStyle = `rgba(${base},${(alpha * (0.28 + 0.6 * close)).toFixed(3)})`;
            ctx.beginPath();
            ctx.moveTo(x + r, H - 16 - r);
            ctx.arcTo(x + w, H - 16 - r, x + w, H - 16 + r, r);
            ctx.arcTo(x + w, H - 16 + r, x, H - 16 + r, r);
            ctx.arcTo(x, H - 16 + r, x, H - 16 - r, r);
            ctx.arcTo(x, H - 16 - r, x + w, H - 16 - r, r);
            ctx.fill();
            x += w + gap;
          });
        }
      }
    };
    raf = requestAnimationFrame(frame);
    return () => {
      cancelAnimationFrame(raf);
      io?.disconnect();
    };
  }, [settle]);

  // ---- pointer input (same gesture rules as the speaker) ----
  const toVirtual = (e: React.PointerEvent) => {
    const rect = canvasRef.current!.getBoundingClientRect();
    const scale = Math.min(rect.width / W, rect.height / H);
    const ox = (rect.width - W * scale) / 2;
    const oy = (rect.height - H * scale) / 2;
    return { x: (e.clientX - rect.left - ox) / scale, y: (e.clientY - rect.top - oy) / scale, width: W * scale };
  };

  const page = () => st.current.pages[st.current.keys[st.current.settled]];
  const endPress = () => {
    const s = st.current;
    if (s.pressed) {
      s.pressed = false;
      page()?.onPressEnd();
    }
  };
  const clearTimers = () => {
    clearTimeout(st.current.longPressTimer as number);
    clearTimeout(st.current.holdTimer as number);
  };

  const onPointerDown = (e: React.PointerEvent) => {
    st.current.touchedAt = performance.now();
    st.current.pages[st.current.keys[st.current.settled]]?.staticMaybeAnimating();
    const s = st.current;
    if (!s.keys.length) return;
    (e.target as HTMLElement).setPointerCapture(e.pointerId);
    s.downX = e.clientX;
    s.downY = e.clientY;
    s.samples = [{ x: e.clientX, y: e.clientY, t: performance.now() }];
    s.longPressFired = false;
    touchState.lastTouchAt = performance.now();
    const inFlight = !s.spring.atRest();
    s.dragStart = s.position;
    s.spring.snap(s.position);
    if (inFlight) {
      s.mode = "drag_h";
      s.programmatic = false;
    } else {
      s.mode = "pending";
      const v = toVirtual(e);
      s.pressV = { x: v.x, y: v.y };
      s.pressed = true;
      page().onPress(v.x, v.y);
      clearTimers();
      s.holdTimer = setTimeout(() => {
        if (s.mode !== "pending") return;
        if (page().onHold(v.x, v.y)) {
          s.mode = "owned";
          clearTimeout(s.longPressTimer as number);
        }
      }, HOLD_MS);
      s.longPressTimer = setTimeout(() => {
        if (s.mode !== "pending") return;
        if (page().onLongPress(v.x, v.y)) {
          s.longPressFired = true;
          endPress();
        }
      }, LONG_PRESS_MS);
    }
  };

  const onPointerMove = (e: React.PointerEvent) => {
    const s = st.current;
    if (s.mode === "idle") return;
    const dx = e.clientX - s.downX;
    const dy = e.clientY - s.downY;
    const v = toVirtual(e);
    const width = v.width;
    s.samples.push({ x: e.clientX, y: e.clientY, t: performance.now() });
    if (s.samples.length > 6) s.samples.shift();
    if (s.mode === "owned") {
      page().onOwnedMove(v.x, v.y);
      return;
    }
    if (s.mode === "pending" && (Math.abs(dx) > 6 || Math.abs(dy) > 6)) {
      const k = width / W;
      if (page().onDragStart(s.pressV.x, s.pressV.y, dx / k, dy / k)) {
        s.mode = "owned";
        clearTimers();
        page().onOwnedMove(v.x, v.y);
        return;
      }
    }
    if (s.mode === "pending") {
      if (Math.abs(dx) > 6 && Math.abs(dx) > Math.abs(dy) && n() > 1) {
        s.mode = "drag_h";
        s.programmatic = false;
        clearTimers();
        endPress();
        s.downX += Math.sign(dx) * 6;
      } else if (Math.abs(dy) > 12 && Math.abs(dy) > Math.abs(dx)) {
        s.mode = "drag_v";
        clearTimers();
        endPress();
      }
    }
    if (s.mode === "drag_h") {
      const raw = s.dragStart - (e.clientX - s.downX) / width;
      s.position = clamp(raw, s.dragStart - 1, s.dragStart + 1);
      s.spring.snap(s.position);
      s.dotsShownAt = performance.now();
    }
  };

  const onPointerUp = (e: React.PointerEvent) => {
    st.current.touchedAt = performance.now();
    st.current.pages[st.current.keys[st.current.settled]]?.staticMaybeAnimating();
    const s = st.current;
    clearTimers();
    const width = toVirtual(e).width;
    if (s.mode === "owned") {
      const first = s.samples[0];
      const last = s.samples[s.samples.length - 1];
      const dt = last && first && last.t > first.t ? (last.t - first.t) / 1000 : 0;
      const k = width / W;
      const v = toVirtual(e);
      page().onOwnedEnd(
        v.x,
        v.y,
        dt ? (last.x - first.x) / dt / k : 0,
        dt ? (last.y - first.y) / dt / k : 0,
      );
      endPress();
      s.mode = "idle";
      return;
    }
    if (s.mode === "drag_h") {
      const first = s.samples[0];
      const last = s.samples[s.samples.length - 1];
      const vx = last && first && last.t > first.t ? ((last.x - first.x) / (last.t - first.t)) * 1000 : 0;
      const minFling = width * 0.9;
      const base = Math.round(s.dragStart);
      let target = Math.round(s.position);
      if (vx < -minFling) target = Math.floor(s.position) + 1;
      else if (vx > minFling) target = Math.ceil(s.position) - 1;
      target = clamp(target, base - 1, base + 1);
      s.mode = "idle";
      animateTo(target, -vx / width);
      return;
    }
    if (s.mode === "drag_v") {
      const dy = e.clientY - s.downY;
      if (Math.abs(dy) > 40) cbs.current.onVerticalSwipe?.(dy < 0 ? 1 : -1);
    } else if (s.mode === "pending" && !s.longPressFired) {
      const v = toVirtual(e);
      const now = performance.now();
      const lr = s.linkRect;
      if (lr && v.x >= lr.x - 10 && v.x <= lr.x + lr.w + 10 && v.y >= lr.y - 10 && v.y <= lr.y + lr.h + 10) {
        cbs.current.onAction?.("local:connect");
        endPress();
        s.mode = "idle";
        return;
      }
      if (s.pages[s.keys[s.settled]].onTap(v.x, v.y)) {
        s.singleTapAt = -1;
      } else if (s.singleTapAt >= 0 && now - s.singleTapAt < DOUBLE_TAP_MS) {
        s.singleTapAt = -1;
        cbs.current.onDoubleTap?.();
      } else {
        s.singleTapAt = now;
      }
    }
    endPress();
    s.mode = "idle";
  };

  // Trackpad two-finger horizontal swipe flips pages too.
  const wheelLock = useRef(0);
  const onWheel = (e: React.WheelEvent) => {
    st.current.touchedAt = performance.now();
    st.current.pages[st.current.keys[st.current.settled]]?.staticMaybeAnimating();
    if (Math.abs(e.deltaX) < 18 || Math.abs(e.deltaX) < Math.abs(e.deltaY)) return;
    const now = performance.now();
    if (now - wheelLock.current < 450) return;
    wheelLock.current = now;
    st.current.programmatic = false;
    if (n() > 1) animateTo(Math.round(st.current.position) + (e.deltaX > 0 ? 1 : -1));
  };

  return (
    <>
      <canvas
        ref={canvasRef}
        className="scene-canvas"
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        onWheel={onWheel}
        aria-label="小爱 LX04 实时动效预览（可拖动翻页、点角色互动）"
      />
      {!ready && !error && <span role="status">正在生成预览…</span>}
      {error && <span role="status">无法生成预览：{error}</span>}
    </>
  );
});
