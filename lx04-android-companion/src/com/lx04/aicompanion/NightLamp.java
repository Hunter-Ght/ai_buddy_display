package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.os.SystemClock;
import android.view.MotionEvent;
import android.view.View;

import java.util.List;

/**
 * 床头夜灯: during the night window, after a couple of quiet minutes, the speaker turns into a
 * dim bedside clock whatever the theme. A soft light under the clock breathes in the colour of
 * what the agents are doing — amber when one waits for you, red when one failed, a slow blue
 * while they work, nothing when all is quiet — with one short line saying who. The backlight
 * goes to its lowest. One touch anywhere brings the theme back.
 *
 * <p>Costs almost nothing: a black screen with a clock, redrawn once a minute when idle and at
 * ~12 fps only while the light breathes.
 */
final class NightLamp extends View {
    interface Host {
        /** The lamp was touched away. */
        void onLampDismissed();
    }

    private static final float W = 800f;
    private static final float H = 480f;
    private static final int CLOCK = 0xFF6B7180;
    private static final int DIM = 0xFF3E434E;
    private static final int AMBER = 0xFFF5A524;
    private static final int RED = 0xFFF0524F;
    private static final int BLUE = 0xFF3A8DFF;

    private static final Typeface THIN = Typeface.create("sans-serif-light", Typeface.NORMAL);
    private static final Typeface LIGHT = Typeface.create("sans-serif-light", Typeface.NORMAL);

    private final Host host;
    private final Paint text = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.SUBPIXEL_TEXT_FLAG);
    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final RectF r = new RectF();
    private final Paint glow = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final android.graphics.Matrix gm = new android.graphics.Matrix();
    private int glowColor;

    private Scene scene;
    private int color;
    private String line = "";
    private boolean breathe;
    private long shownAt;
    private boolean showing;

    NightLamp(Context context, Host host) {
        super(context);
        this.host = host;
        text.setTextAlign(Paint.Align.CENTER);
        setVisibility(GONE);
    }

    boolean isShowing() {
        return showing;
    }

    /** Shown and fully faded in: nothing underneath can be seen. */
    boolean isCovering() {
        return showing && SystemClock.uptimeMillis() - shownAt >= 1650L;
    }

    void bind(Scene s) {
        scene = s;
        Scene.Job top = s.jobs.isEmpty() ? null : FlapPage.ordered(s.jobs).get(0);
        String lane = top == null ? "seen" : top.lane;
        breathe = true;
        switch (lane) {
            case "wait":
                color = AMBER;
                line = top.agent + " 在等你确认";
                break;
            case "fail":
                color = RED;
                line = top.agent + " 遇到了问题";
                break;
            case "run":
                color = BLUE;
                line = countRunning(s.jobs) > 1 ? countRunning(s.jobs) + " 个任务还在跑" : top.agent + " 还在干活";
                break;
            default:
                color = 0;
                breathe = false;
                line = s.today.done > 0 ? "今天完成了 " + s.today.done + " 件事 · 晚安" : "晚安";
        }
        if (showing) {
            invalidate();
        }
    }

    private static int countRunning(List<Scene.Job> jobs) {
        int n = 0;
        for (Scene.Job j : jobs) {
            if ("run".equals(j.lane)) {
                n++;
            }
        }
        return n;
    }

    void show() {
        if (showing) {
            return;
        }
        showing = true;
        shownAt = SystemClock.uptimeMillis();
        setAlpha(0f);
        setVisibility(VISIBLE);
        animate().alpha(1f).setDuration(1600L).start();
        invalidate();
    }

    void hide() {
        if (!showing) {
            return;
        }
        showing = false;
        animate().cancel();
        animate().alpha(0f).setDuration(220L).withEndAction(new Runnable() {
            @Override
            public void run() {
                if (!showing) {
                    setVisibility(GONE);
                }
            }
        }).start();
    }

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        if (!showing) {
            return false;
        }
        if (e.getActionMasked() == MotionEvent.ACTION_DOWN) {
            ScenePage.lastTouchAt = SystemClock.uptimeMillis();
            hide();
            host.onLampDismissed();
        }
        return true;
    }

    @Override
    protected void onDraw(Canvas c) {
        c.drawColor(0xFF000000);
        if (scene == null) {
            return;
        }
        float s = Math.min(getWidth() / W, getHeight() / H);
        c.save();
        c.translate((getWidth() - W * s) / 2f, (getHeight() - H * s) / 2f);
        c.scale(s, s);
        long now = SystemClock.uptimeMillis();
        long sec = scene.nowSec(SystemClock.elapsedRealtime());
        // Drift a few pixels every minute so nothing sits in one place all night.
        long minute = sec / 60L;
        float dx = (float) Math.sin(minute * 0.37) * 14f;
        float dy = (float) Math.cos(minute * 0.23) * 8f;

        text.setTypeface(THIN);
        text.setTextSize(168f);
        text.setColor(CLOCK);
        c.drawText(ScenePage.hhmm(sec), 400f + dx, 268f + dy, text);

        float a = 0f;
        if (color != 0) {
            // A slow breath: about four seconds in and out, faster when someone waits.
            long period = color == BLUE ? 5200L : 3200L;
            float t = (now % period) / (float) period;
            a = breathe ? 0.5f - 0.5f * (float) Math.cos(t * Math.PI * 2) : 1f;
            float base = color == BLUE ? 0.35f : 0.55f;
            float k = base + (1f - base) * a;
            float y = 318f + dy;
            // A soft elliptical glow: a radial gradient squashed flat (no blur filters needed).
            if (glowColor != color) {
                glowColor = color;
                glow.setShader(new android.graphics.RadialGradient(0f, 0f, 1f,
                        new int[]{Motion.withAlpha(color, 0.55f), Motion.withAlpha(color, 0.18f), 0},
                        new float[]{0f, 0.45f, 1f}, android.graphics.Shader.TileMode.CLAMP));
            }
            gm.setScale(190f, 34f);
            gm.postTranslate(400f + dx, y + 2.5f);
            glow.getShader().setLocalMatrix(gm);
            glow.setAlpha(Math.round(255 * k));
            r.set(400f + dx - 190f, y - 32f, 400f + dx + 190f, y + 37f);
            c.drawRect(r, glow);
            fill.setColor(Motion.withAlpha(color, 0.75f * k));
            r.set(400f + dx - 60f, y, 400f + dx + 60f, y + 5f);
            c.drawRoundRect(r, 2.5f, 2.5f, fill);
        }
        text.setTypeface(LIGHT);
        text.setTextSize(20f);
        text.setColor(color == 0 ? DIM : Motion.mix(DIM, color, 0.55f));
        c.drawText(line, 400f + dx, 372f + dy, text);
        c.restore();

        if (breathe && showing) {
            postInvalidateDelayed(100L);
        } else if (showing) {
            // The next minute.
            long ms = 60000L - (System.currentTimeMillis() % 60000L) + 50L;
            postInvalidateDelayed(ms);
        }
    }
}
