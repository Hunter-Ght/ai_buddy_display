package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Typeface;
import android.os.SystemClock;
import android.text.TextUtils;
import android.view.View;

/**
 * Base for the device-drawn scene pages. Pages draw in a fixed 800×480 design space that is
 * scaled to the real view, so layouts are density-independent. Frame pacing: while something
 * fast is moving the page redraws every vsync; otherwise it falls back to
 * {@link #idleFrameMs()} (or stops entirely when 0), which keeps a 24/7 screen cool.
 */
abstract class ScenePage extends View {
    static final float W = 800f;
    static final float H = 480f;

    static final Typeface BOLD = Typeface.create("sans-serif", Typeface.BOLD);
    static final Typeface MEDIUM = Typeface.create("sans-serif-medium", Typeface.NORMAL);
    static final Typeface REGULAR = Typeface.create("sans-serif", Typeface.NORMAL);

    /** Uptime of the last finger-down anywhere on the scene (idle and night behaviour). */
    static long lastTouchAt = SystemClock.uptimeMillis();
    /**
     * Set when the speaker can't keep up (frames slower than ~24 ms during animation): pages
     * and characters then draw fewer particles and skip optional glow.
     */
    static boolean lowFx;
    /**
     * Effects tier from the same watchdog: 2 = everything, 1 = fewer particles and no optional
     * glow (= {@link #lowFx}), 0 = motion only (no particles at all). Smoothness first.
     */
    static int fxLevel = 2;
    private static float frameEma = 16f;
    private static long lastFastDrawAt;

    private static long greetedDay = -1L;

    /** "早上好！" on the first touch of a morning (Mac's clock), otherwise null. */
    protected String morningGreeting() {
        if (scene == null) {
            return null;
        }
        long el = android.os.SystemClock.elapsedRealtime();
        long day = (scene.nowSec(el) + scene.prefs.tzOffsetSec) / 86400L;
        int hour = scene.localHour(el);
        if (day == greetedDay || hour < 5 || hour > 10) {
            return null;
        }
        greetedDay = day;
        return "早上好！";
    }

    /** What a page can ask of its host. */
    interface Host {
        void requestRefresh();

        void sendAction(String action);
    }

    protected Host host;
    protected final AssetStore store;
    protected Scene scene;
    protected Scene.Palette pal = new Scene.Palette();
    protected long enterAt = SystemClock.uptimeMillis();
    protected final Paint text = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.SUBPIXEL_TEXT_FLAG);
    protected final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
    protected final Paint stroke = new Paint(Paint.ANTI_ALIAS_FLAG);

    private float scale = 1f;
    private float offX;
    private float offY;
    private float dim;
    private boolean active;

    ScenePage(Context context, AssetStore store) {
        super(context);
        this.store = store;
        stroke.setStyle(Paint.Style.STROKE);
        stroke.setStrokeCap(Paint.Cap.ROUND);
        fill.setStyle(Paint.Style.FILL);
        text.setFontFeatureSettings("tnum");
    }

    /** New data. {@code animate} is false for the very first bind. */
    final void bind(Scene s, boolean animate) {
        scene = s;
        pal = s.palette;
        onBind(s, animate);
        staticMaybeAnimating();
        invalidate();
    }

    // ---- Layered drawing -------------------------------------------------------------------
    // A page that supports it draws in two passes: PASS_STATIC (card, text, lists: recorded once
    // into a GPU layer) and PASS_DYNAMIC (buddy, glints, bubbles: every frame, on top). PASS_ALL
    // is the classic single pass, used whenever a static part is animating (a card sliding in,
    // rows appearing, rings filling), so every animation looks exactly as before.

    static final int PASS_ALL = 0;
    static final int PASS_STATIC = 1;
    static final int PASS_DYNAMIC = 2;
    /** Which pass {@link #drawPage} is drawing. */
    protected int pass = PASS_ALL;
    /** Set by the page in PASS_ALL / PASS_STATIC: some static part is animating right now. */
    protected boolean staticBusy = true;
    private int staticVersion = 1;
    private int recordedVersion;
    private StaticLayer layer;

    /** Whether this page draws in two passes (it overrides {@link #drawPage} accordingly). */
    boolean layered() {
        return false;
    }

    /** Static content changed (a label, a minute ticked): re-record, no animation implied. */
    protected final void staticDirty() {
        staticVersion++;
    }

    /** Something may have started animating (new data, a touch): draw one full frame to see. */
    final void staticMaybeAnimating() {
        staticVersion++;
        staticBusy = true;
    }

    private void recordStatic(int w, int h, long now) {
        Canvas rc = layer.begin(w, h);
        if (rc == null) {
            return;
        }
        int save = rc.save();
        rc.translate(offX, offY);
        rc.scale(scale, scale);
        pass = PASS_STATIC;
        try {
            drawPage(rc, now);
        } finally {
            pass = PASS_ALL;
            rc.restoreToCount(save);
            layer.finish(rc);
        }
        recordedVersion = staticVersion;
    }

    /**
     * Draws the page, through the static layer when it can. Returns the page's "fast" flag.
     * Falls back to one full pass whenever layers are unavailable or a static part animates.
     */
    private boolean drawLayered(Canvas c, long now, int w, int h) {
        boolean can = layered() && !staticBusy && StaticLayer.available() && c.isHardwareAccelerated();
        if (can) {
            if (layer == null) {
                layer = new StaticLayer(this);
            }
            if (recordedVersion != staticVersion || !layer.ready(w, h)) {
                recordStatic(w, h, now);
            }
            if (!staticBusy && layer.ready(w, h) && layer.draw(c)) {
                int save = c.save();
                c.translate(offX, offY);
                c.scale(scale, scale);
                pass = PASS_DYNAMIC;
                boolean fast;
                try {
                    fast = drawPage(c, now);
                } finally {
                    pass = PASS_ALL;
                    c.restoreToCount(save);
                }
                // Timers in the dynamic pass may have changed static content: record it now, in
                // the same frame (the layer is composited after this frame's recording ends).
                if (recordedVersion != staticVersion) {
                    recordStatic(w, h, now);
                }
                return fast;
            }
        }
        recordedVersion = 0;
        int save = c.save();
        c.translate(offX, offY);
        c.scale(scale, scale);
        boolean fast;
        try {
            fast = drawPage(c, now);
        } finally {
            c.restoreToCount(save);
        }
        return fast;
    }

    abstract void onBind(Scene s, boolean animate);

    /** Called when the page settles on screen: replay its entrance. */
    void onEnter() {
        enterAt = SystemClock.uptimeMillis();
        staticMaybeAnimating(); // entrance animations move static parts
        invalidate();
    }

    void setActive(boolean on) {
        if (active != on) {
            active = on;
            if (on) {
                invalidate();
            }
        }
    }

    boolean isActivePage() {
        return active;
    }

    void setDim(float d) {
        if (Math.abs(d - dim) > 0.002f) {
            dim = d;
            invalidate();
        }
    }

    /** Redraw period when nothing fast is moving; 0 = only redraw on demand. */
    long idleFrameMs() {
        return 0L;
    }

    /** Draws in design space; returns true while a fast animation is running. */
    abstract boolean drawPage(Canvas c, long now);

    boolean onTap(float vx, float vy) {
        return false;
    }

    boolean onLongPress(float vx, float vy) {
        return false;
    }

    /** Finger down (immediate press feedback). Always followed by {@link #onPressEnd()}. */
    void onPress(float vx, float vy) {
    }

    void onPressEnd() {
    }

    /**
     * The finger started moving before the pager decided on a swipe. Return true to own the
     * rest of the gesture (e.g. picking up a character).
     */
    boolean onDragStart(float vx, float vy, float dx, float dy) {
        return false;
    }

    /** The finger rested ~0.26 s without moving. Return true to own the rest of the gesture. */
    boolean onHold(float vx, float vy) {
        return false;
    }

    /** Moves of a gesture owned by the page (virtual coordinates). */
    void onOwnedMove(float vx, float vy) {
    }

    /** End of an owned gesture; velocities in virtual px/s. */
    void onOwnedEnd(float vx, float vy, float velX, float velY) {
    }

    void setHost(Host h) {
        host = h;
    }

    final float virtualScale() {
        return scale;
    }

    /** Plays a UI sound at the Mac's chime volume (silent when muted or in do-not-disturb). */
    protected void sfx(String kind, float pitch) {
        if (scene == null) {
            return;
        }
        // UI sounds sit well under the task chimes.
        int vol = Math.round(scene.uiVolume(SystemClock.elapsedRealtime()) * 0.55f);
        if (vol > 0) {
            Sfx.get().play(kind, pitch, vol);
        }
    }

    /** Night window and nobody has touched the screen for a while. */
    protected boolean drowsy(long now) {
        return scene != null && now - lastTouchAt > 60000L
                && scene.isNight(android.os.SystemClock.elapsedRealtime());
    }

    /**
     * Odometer number: each digit rolls like a mechanical counter while {@code value} glides
     * between integers. Drawn centred on {@code cx} with the current text paint.
     */
    protected float drawOdometer(Canvas c, float value, float cx, float baseline, float alpha) {
        int target = Math.max(0, Math.round(value));
        int digits = Math.max(1, String.valueOf(Math.max(target, (int) Math.ceil(value))).length());
        float dw = text.measureText("0");
        float total = dw * digits;
        float x = cx - total / 2f;
        float size = text.getTextSize();
        float top = baseline - size * 0.92f;
        float bottom = baseline + size * 0.2f;
        int color = text.getColor();
        Paint.Align old = text.getTextAlign();
        text.setTextAlign(Paint.Align.CENTER);
        int save = c.save();
        c.clipRect(x - 2f, top, x + total + 2f, bottom);
        float v = Math.max(0f, value);
        for (int i = 0; i < digits; i++) {
            float place = (float) Math.pow(10, digits - 1 - i);
            float colValue = v / place;
            int d = (int) Math.floor(colValue) % 10;
            // Only the fractional part of the lower digit carries this column over.
            float frac = 0f;
            float below = v % place;
            if (place == 1f) {
                frac = colValue - (float) Math.floor(colValue);
            } else if (below > place - 1f) {
                frac = below - (place - 1f);
            }
            frac = Motion.easeInOutSine(frac);
            float dx = x + dw * (i + 0.5f);
            float shift = frac * size;
            boolean leading = i < digits - 1 && v < place;
            if (!leading) {
                text.setColor(Motion.withAlpha(color, alpha * (1f - frac)));
                c.drawText(String.valueOf(d), dx, baseline - shift, text);
            }
            if (frac > 0.01f) {
                text.setColor(Motion.withAlpha(color, alpha * frac));
                c.drawText(String.valueOf((d + 1) % 10), dx, baseline + size - shift, text);
            }
        }
        c.restoreToCount(save);
        text.setColor(color);
        text.setTextAlign(old);
        return total;
    }

    /** How the buddy should work: from the action of the first running job (see CharacterActor). */
    protected final String runningActivity() {
        if (scene != null) {
            for (Scene.Job j : scene.jobs) {
                if ("run".equals(j.lane)) {
                    return CharacterActor.activityOf(j.act);
                }
            }
        }
        return CharacterActor.ACT_TYPE;
    }

    final float toVirtualX(float x) {
        return (x - offX) / scale;
    }

    final float toVirtualY(float y) {
        return (y - offY) / scale;
    }

    int backgroundColor() {
        return pal.bg;
    }

    @Override
    protected final void onDraw(Canvas c) {
        int w = getWidth(), h = getHeight();
        if (w == 0 || h == 0) {
            return;
        }
        scale = Math.min(w / W, h / H);
        offX = (w - W * scale) / 2f;
        offY = (h - H * scale) / 2f;
        c.drawColor(backgroundColor());
        if (scene == null) {
            return;
        }
        long now = Motion.frameNow();
        boolean fast = drawLayered(c, now, w, h);
        trackFrame(now, fast);
        if (dim > 0.001f) {
            c.drawColor(Motion.withAlpha(0xFF000000, dim));
        }
        if (!active) {
            return;
        }
        if (fast) {
            postInvalidateOnAnimation();
        } else {
            long idle = idleFrameMs();
            if (idle > 0L) {
                // At night with nobody around, half the idle frame rate. Scheduled on the
                // display's frame clock (not a plain timer) so idle frames land evenly on vsync.
                removeCallbacks(idleFrame);
                if (drowsy(now)) {
                    // Slow pages halve again; a breathing buddy keeps its half-pixel steps.
                    idle = idle >= 125L ? idle * 2L : Math.min(idle * 2L, 125L);
                }
                postOnAnimationDelayed(idleFrame, Math.max(0L, idle - 8L));
            }
        }
    }

    /** Frame-time watchdog: sustained slow frames switch on {@link #lowFx}, with hysteresis. */
    private static void trackFrame(long now, boolean fast) {
        if (lastFastDrawAt != 0L) {
            long gap = now - lastFastDrawAt;
            if (gap > 0L && gap < 200L) {
                frameEma = frameEma * 0.95f + gap * 0.05f;
                if (fxLevel > 0 && frameEma > (fxLevel == 2 ? 24f : 34f)) {
                    fxLevel--;
                } else if (fxLevel < 2 && frameEma < (fxLevel == 0 ? 24f : 18f)) {
                    fxLevel++;
                }
                lowFx = fxLevel < 2;
            }
        }
        lastFastDrawAt = fast ? now : 0L;
    }

    private final Runnable idleFrame = new Runnable() {
        @Override
        public void run() {
            invalidate();
        }
    };

    // ---- text helpers -------------------------------------------------------------------

    protected void setText(float size, Typeface face, int color) {
        text.setTextSize(size);
        text.setTypeface(face);
        text.setColor(color);
        text.setTextAlign(Paint.Align.LEFT);
    }

    /**
     * Text cut to fit, remembered: the same headline is drawn up to 20 times a second, and
     * measuring / ellipsizing long Chinese lines every frame was a large share of a frame.
     */
    private final java.util.HashMap<String, String> fitCache = new java.util.HashMap<>();

    protected String fit(String s, float maxWidth) {
        if (s == null) {
            return "";
        }
        String key = s + '\u0001' + maxWidth + '\u0001' + text.getTextSize() + '\u0001'
                + System.identityHashCode(text.getTypeface()) + '\u0001' + text.getLetterSpacing();
        String hit = fitCache.get(key);
        if (hit != null) {
            return hit;
        }
        String out = text.measureText(s) <= maxWidth ? s
                : TextUtils.ellipsize(s, new android.text.TextPaint(text), maxWidth,
                        TextUtils.TruncateAt.END).toString();
        if (fitCache.size() > 96) {
            fitCache.clear();
        }
        fitCache.put(key, out);
        return out;
    }

    protected void drawText(Canvas c, String s, float x, float y, float maxWidth) {
        c.drawText(fit(s, maxWidth), x, y, text);
    }

    protected void drawTextCentered(Canvas c, String s, float cx, float y, float maxWidth) {
        Paint.Align old = text.getTextAlign();
        text.setTextAlign(Paint.Align.CENTER);
        c.drawText(fit(s, maxWidth), cx, y, text);
        text.setTextAlign(old);
    }

    protected void drawTextRight(Canvas c, String s, float right, float y, float maxWidth) {
        Paint.Align old = text.getTextAlign();
        text.setTextAlign(Paint.Align.RIGHT);
        c.drawText(fit(s, maxWidth), right, y, text);
        text.setTextAlign(old);
    }

    /**
     * Line breaks that keep Latin words whole (CJK breaks anywhere); the last line is cut with
     * an ellipsis when the text doesn't fit in {@code maxLines}.
     */
    static void wrapWords(Paint p, String s, float maxW, int maxLines, java.util.List<String> out) {
        String rest = s == null ? "" : s.trim();
        while (!rest.isEmpty() && out.size() < maxLines) {
            int n = p.breakText(rest, true, maxW, null);
            if (n <= 0) {
                break;
            }
            if (n >= rest.length()) {
                out.add(rest);
                break;
            }
            if (out.size() == maxLines - 1) {
                out.add(TextUtils.ellipsize(rest, new android.text.TextPaint(p), maxW,
                        TextUtils.TruncateAt.END).toString());
                break;
            }
            boolean midWord = isWordChar(rest.charAt(n - 1)) && isWordChar(rest.charAt(n));
            int sp = rest.lastIndexOf(' ', n);
            int cut = midWord && sp >= 2 ? sp : n;
            out.add(rest.substring(0, cut));
            rest = rest.substring(cut).trim();
        }
    }

    private static boolean isWordChar(char c) {
        return c < 128 && (Character.isLetterOrDigit(c) || c == '_' || c == '.' || c == '-' || c == '/');
    }

    /** Entrance helper: fade+rise for element {@code index} of a staggered group. */
    protected float stagger(long now, int index, long step, long duration) {
        return Motion.easeOutCubic(Motion.progress(now, enterAt, 60L + index * step, duration));
    }

    static String duration(long secs) {
        if (secs < 60) {
            return secs <= 0 ? "0 分" : "1 分";
        }
        long m = secs / 60;
        if (m < 60) {
            return m + " 分";
        }
        long h = m / 60;
        m = m % 60;
        return m == 0 ? h + " 小时" : h + " 小时 " + m + " 分";
    }

    static String hhmm(long unixSec) {
        java.util.Calendar cal = java.util.Calendar.getInstance();
        cal.setTimeInMillis(unixSec * 1000L);
        return String.format(java.util.Locale.US, "%02d:%02d",
                cal.get(java.util.Calendar.HOUR_OF_DAY), cal.get(java.util.Calendar.MINUTE));
    }

    static String stateVerb(String state) {
        if ("working".equals(state)) {
            return "正在工作";
        } else if ("waiting".equals(state)) {
            return "等你确认";
        } else if ("done".equals(state)) {
            return "完成了";
        } else if ("error".equals(state)) {
            return "遇到问题";
        }
        return "休息中";
    }

    /** Stable per-agent colour, brand-ish where known. */
    static int agentColor(String agent, Scene.Palette p) {
        String a = agent == null ? "" : agent.toLowerCase(java.util.Locale.US);
        if (a.contains("claude")) {
            return 0xFFD97757;
        } else if (a.contains("codex")) {
            return 0xFF3E7BF6;
        } else if (a.contains("antigravity") || a.contains("gemini")) {
            return 0xFF1FA67A;
        } else if (a.contains("cindy")) {
            return 0xFF8B5CF6;
        }
        int[] fallback = {p.accent, p.ok, p.alert, 0xFF7C6FD9};
        return fallback[Math.abs(a.hashCode()) % fallback.length];
    }
}
