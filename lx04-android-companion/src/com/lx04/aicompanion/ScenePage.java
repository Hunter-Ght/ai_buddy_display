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
        invalidate();
    }

    abstract void onBind(Scene s, boolean animate);

    /** Called when the page settles on screen: replay its entrance. */
    void onEnter() {
        enterAt = SystemClock.uptimeMillis();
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
        long now = SystemClock.uptimeMillis();
        int save = c.save();
        c.translate(offX, offY);
        c.scale(scale, scale);
        boolean fast = drawPage(c, now);
        c.restoreToCount(save);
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
                postInvalidateDelayed(idle);
            }
        }
    }

    // ---- text helpers -------------------------------------------------------------------

    protected void setText(float size, Typeface face, int color) {
        text.setTextSize(size);
        text.setTypeface(face);
        text.setColor(color);
        text.setTextAlign(Paint.Align.LEFT);
    }

    protected String fit(String s, float maxWidth) {
        if (s == null) {
            return "";
        }
        if (text.measureText(s) <= maxWidth) {
            return s;
        }
        return TextUtils.ellipsize(s, new android.text.TextPaint(text), maxWidth,
                TextUtils.TruncateAt.END).toString();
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
