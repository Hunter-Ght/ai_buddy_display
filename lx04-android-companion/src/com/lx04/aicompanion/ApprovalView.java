package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.os.SystemClock;
import android.view.MotionEvent;
import android.view.View;

import java.util.ArrayList;
import java.util.List;

/**
 * 在音箱上批准: Claude Code wants to run a command (or edit a file…) while you are away from the
 * Mac. A card rises over whatever the speaker shows, says who wants to do what, and offers two
 * big buttons: 拒绝 and 允许. The answer goes to the Mac, which hands it to Claude Code.
 *
 * <p>Nothing is ever decided without a deliberate tap on a button: tapping elsewhere does
 * nothing, and a request the Mac withdraws (you went back to the computer, or it timed out)
 * simply slides away.
 */
final class ApprovalView extends View {
    interface Host {
        void onApprovalAnswer(String id, boolean allow);
    }

    private static final float W = 800f;
    private static final float H = 480f;
    private static final int CARD = 0xFFFFFFFF;
    private static final int INK = 0xFF18202C;
    private static final int MUTED = 0xFF7C8596;
    private static final int CODE_BG = 0xFF161B24;
    private static final int CODE_INK = 0xFFE6EDF5;
    private static final int GREEN = 0xFF22B463;
    private static final int RED = 0xFFE5484D;
    private static final int AMBER = 0xFFF5A524;
    private static final Typeface BOLD = Typeface.create("sans-serif", Typeface.BOLD);
    private static final Typeface MEDIUM = Typeface.create("sans-serif-medium", Typeface.NORMAL);
    private static final Typeface MONO = Typeface.MONOSPACE;

    private final Host host;
    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint stroke = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint text = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.SUBPIXEL_TEXT_FLAG);
    private final RectF card = new RectF(70f, 40f, 730f, 440f);
    private final RectF deny = new RectF(102f, 338f, 390f, 414f);
    private final RectF allow = new RectF(410f, 338f, 698f, 414f);
    private final RectF code = new RectF(102f, 160f, 698f, 300f);
    private final RectF r = new RectF();
    private final List<String> lines = new ArrayList<>();

    private final Motion.Spring rise = new Motion.Spring(0f, 220f, 22f);
    private final Motion.Spring pressDeny = Motion.pressSpring();
    private final Motion.Spring pressAllow = Motion.pressSpring();
    private Scene.Approval shown;
    private Scene scene;
    /** 1 = allowed, -1 = denied, 0 = still open. */
    private int answered;
    private long answeredAt;
    private long last;
    private boolean downDeny;
    private boolean downAllow;

    ApprovalView(Context context, Host host) {
        super(context);
        this.host = host;
        stroke.setStyle(Paint.Style.STROKE);
        setVisibility(GONE);
    }

    /** The current page shows requests itself: stay hidden (still chimes). */
    private boolean deferred;

    void setDeferred(boolean d) {
        if (deferred == d) {
            return;
        }
        deferred = d;
        if (d) {
            setVisibility(GONE);
        } else if (shown != null) {
            setVisibility(VISIBLE);
            invalidate();
        }
    }

    /** Answered on a page: forget it here. */
    void answeredElsewhere(String id) {
        if (shown != null && shown.id.equals(id)) {
            shown = null;
            last = 0L;
            setVisibility(GONE);
        }
    }

    boolean isShowing() {
        return shown != null;
    }

    /** New scene: show, keep, or withdraw the request. */
    void bind(Scene s) {
        scene = s;
        Scene.Approval a = s.approval;
        if (a != null && (shown == null || !shown.id.equals(a.id))) {
            shown = a;
            answered = 0;
            rise.snap(0f);
            rise.target = 1f;
            setVisibility(deferred ? GONE : VISIBLE);
            play(Sfx.WAKE, 1f);
            invalidate();
        } else if (a == null && shown != null && deferred) {
            shown = null;
            last = 0L;
            setVisibility(GONE);
        } else if (a == null && shown != null && answered == 0) {
            // Withdrawn by the Mac (back at the computer, or timed out).
            rise.target = 0f;
            invalidate();
        } else if (a != null) {
            shown = a; // same request, fresher "等了…"
            invalidate();
        }
    }

    private void play(String kind, float pitch) {
        if (scene == null) {
            return;
        }
        int vol = Math.round(scene.uiVolume(SystemClock.elapsedRealtime()) * 0.8f);
        if (vol > 0) {
            Sfx.get().play(kind, pitch, vol);
        }
    }

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        if (shown == null) {
            return false;
        }
        float s = scale();
        float x = (e.getX() - offX(s)) / s;
        float y = (e.getY() - offY(s)) / s;
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                ScenePage.lastTouchAt = SystemClock.uptimeMillis();
                if (answered != 0) {
                    break;
                }
                downDeny = hit(deny, x, y);
                downAllow = hit(allow, x, y);
                if (downDeny) {
                    Motion.pressDown(pressDeny);
                }
                if (downAllow) {
                    Motion.pressDown(pressAllow);
                }
                invalidate();
                break;
            case MotionEvent.ACTION_UP:
                if (answered == 0) {
                    if (downDeny && hit(deny, x, y)) {
                        answer(false);
                    } else if (downAllow && hit(allow, x, y)) {
                        answer(true);
                    }
                }
                release();
                break;
            case MotionEvent.ACTION_CANCEL:
                release();
                break;
            default:
                break;
        }
        return true; // modal: nothing underneath reacts
    }

    private static boolean hit(RectF b, float x, float y) {
        return x >= b.left - 8f && x <= b.right + 8f && y >= b.top - 10f && y <= b.bottom + 10f;
    }

    private void release() {
        downDeny = false;
        downAllow = false;
        Motion.pressUp(pressDeny);
        Motion.pressUp(pressAllow);
        invalidate();
    }

    private void answer(boolean yes) {
        answered = yes ? 1 : -1;
        answeredAt = SystemClock.uptimeMillis();
        play(yes ? Sfx.SPARKLE : Sfx.BOOP, yes ? 1.1f : 0.8f);
        host.onApprovalAnswer(shown.id, yes);
        invalidate();
    }

    private float scale() {
        return Math.min(getWidth() / W, getHeight() / H);
    }

    private float offX(float s) {
        return (getWidth() - W * s) / 2f;
    }

    private float offY(float s) {
        return (getHeight() - H * s) / 2f;
    }

    @Override
    protected void onDraw(Canvas c) {
        if (shown == null) {
            return;
        }
        long now = SystemClock.uptimeMillis();
        float dt = last == 0L ? 0.016f : Math.min(0.05f, (now - last) / 1000f);
        last = now;
        boolean moving = rise.step(dt) | pressDeny.step(dt) | pressAllow.step(dt);
        // After an answer: hold the result a moment, then slide away.
        if (answered != 0 && now - answeredAt > 650L && rise.target > 0f) {
            rise.target = 0f;
            moving = true;
        }
        float k = Motion.clamp(rise.value, 0f, 1.2f);
        if (rise.target == 0f && rise.value < 0.02f) {
            shown = null;
            last = 0L;
            setVisibility(GONE);
            return;
        }

        float s = scale();
        c.save();
        c.translate(offX(s), offY(s));
        c.scale(s, s);
        c.drawColor(Motion.withAlpha(0xFF05070B, 0.62f * Math.min(1f, k)));

        c.save();
        float dy = (1f - k) * 120f;
        if (answered < 0) {
            // A quick "no" shake.
            float t = (now - answeredAt) / 1000f;
            c.translate((float) Math.sin(t * 40f) * 10f * Math.max(0f, 1f - t * 2.5f), 0f);
        }
        c.translate(0f, dy);
        float cs = 0.94f + 0.06f * Math.min(1f, k);
        c.scale(cs, cs, W / 2f, H / 2f);

        // Attention ring: a soft amber pulse until answered.
        if (answered == 0) {
            float p = (now % 1800L) / 1800f;
            stroke.setStrokeWidth(3f);
            stroke.setColor(Motion.withAlpha(AMBER, 0.55f * (1f - p)));
            r.set(card);
            r.inset(-10f * p, -10f * p);
            c.drawRoundRect(r, 30f + 6f * p, 30f + 6f * p, stroke);
        }
        fill.setColor(CARD);
        c.drawRoundRect(card, 28f, 28f, fill);

        // Who + how long it has waited.
        fill.setColor(ScenePage.agentColor(shown.agent, new Scene.Palette()));
        c.drawCircle(112f, 80f, 7f, fill);
        setText(17f, MEDIUM, MUTED);
        String who = shown.ws == null || shown.ws.isEmpty() ? shown.agent : shown.agent + " · " + shown.ws;
        c.drawText(who, 128f, 86f, text);
        long nowSec = scene == null ? 0L : scene.nowSec(SystemClock.elapsedRealtime());
        String waited = shown.since > 0 && nowSec > shown.since ? "等了 " + FocusPage.mins(nowSec - shown.since) : "刚刚";
        if (shown.more > 0) {
            waited = "还有 " + shown.more + " 个 · " + waited;
        }
        setText(15f, MEDIUM, AMBER);
        text.setTextAlign(Paint.Align.RIGHT);
        c.drawText(waited, 698f, 86f, text);
        text.setTextAlign(Paint.Align.LEFT);

        setText(32f, BOLD, INK);
        c.drawText(shown.title == null || shown.title.isEmpty() ? "想执行一个操作" : shown.title, 102f, 138f, text);

        // What exactly, in a code box.
        fill.setColor(CODE_BG);
        c.drawRoundRect(code, 16f, 16f, fill);
        String sum = shown.summary == null || shown.summary.isEmpty() ? "（没有更多细节，回电脑上看）" : shown.summary;
        setText(20f, MONO, CODE_INK);
        lines.clear();
        ScenePage.wrapWords(text, sum.replace('\n', ' '), code.width() - 40f, 4, lines);
        float ly = code.top + 38f + (4 - lines.size()) * 13f;
        for (String l : lines) {
            c.drawText(l, code.left + 20f, ly, text);
            ly += 28f;
        }
        setText(13f, MEDIUM, MUTED);
        c.drawText("回到电脑前碰一下键盘鼠标，就会改在电脑上问你", 102f, 324f, text);

        drawButton(c, deny, "拒绝", RED, false, pressDeny.value, answered < 0);
        drawButton(c, allow, "允许", GREEN, true, pressAllow.value, answered > 0);
        c.restore();
        c.restore();

        // Full speed while something moves, ~15 fps for the pulse (and the result's hold).
        if (moving) {
            postInvalidateOnAnimation();
        } else {
            postInvalidateDelayed(66L);
        }
    }

    private void drawButton(Canvas c, RectF b, String label, int color, boolean solid, float press, boolean chosen) {
        c.save();
        float s = Motion.pressScale(press);
        c.scale(s, s, b.centerX(), b.centerY());
        if (solid || chosen) {
            fill.setColor(chosen ? Motion.mix(color, 0xFF000000, 0.08f) : color);
            c.drawRoundRect(b, 22f, 22f, fill);
        } else {
            fill.setColor(Motion.withAlpha(color, 0.08f));
            c.drawRoundRect(b, 22f, 22f, fill);
            stroke.setStrokeWidth(2.5f);
            stroke.setColor(color);
            c.drawRoundRect(b, 22f, 22f, stroke);
        }
        int ink = solid || chosen ? 0xFFFFFFFF : color;
        setText(28f, BOLD, ink);
        text.setTextAlign(Paint.Align.CENTER);
        String l = chosen ? (solid ? "已允许 ✓" : "已拒绝") : label;
        c.drawText(l, b.centerX(), b.centerY() + 10f, text);
        text.setTextAlign(Paint.Align.LEFT);
        c.restore();
    }

    private void setText(float size, Typeface face, int color) {
        text.setTextSize(size);
        text.setTypeface(face);
        text.setColor(color);
    }
}
