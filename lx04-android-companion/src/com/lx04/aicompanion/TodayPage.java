package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.RectF;
import android.os.SystemClock;

import java.util.Calendar;
import java.util.Locale;

/**
 * Page 2 "今天": three headline numbers that count up, a 0–24 h ribbon whose work blocks grow in
 * one after another, a breathing "now" marker, and the latest tasks sliding in.
 */
final class TodayPage extends ScenePage {
    private static final String[] WEEK = {"星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"};
    private final RectF r = new RectF();
    private final android.graphics.Path ribbonClip = new android.graphics.Path();
    /** Hold the ribbon and slide: a cursor shows what was happening at that time. */
    private final Motion.Spring scrub = new Motion.Spring(0f, 320f, 28f);
    private boolean scrubbing;
    private float scrubX;
    private int scrubSeg = -2;
    private int scrubHour = -1;
    private long numbersAt = SystemClock.uptimeMillis();
    private static final float RX0 = 48f, RX1 = W - 48f, RY = 284f, RH = 30f;

    TodayPage(Context context, AssetStore store) {
        super(context, store);
    }

    @Override
    void onBind(Scene s, boolean animate) {
    }

    @Override
    void onEnter() {
        super.onEnter();
        numbersAt = enterAt;
    }

    @Override
    boolean layered() {
        // Numbers, ribbon, ticks and rows are a GPU layer re-recorded once a minute (the clock and
        // a running task's ribbon end move by less than a pixel a minute); only the halo of the
        // "now" marker breathes live.
        return true;
    }

    @Override
    long idleFrameMs() {
        // The halo's radius moves at most ~8 px/s: a frame every 66 ms keeps it to half a pixel.
        return 66L;
    }

    private long recordedMinute = -1L;

    @Override
    boolean drawPage(Canvas c, long now) {
        Scene.Today td = scene.today;
        long elapsed = SystemClock.elapsedRealtime();
        long nowSec = scene.nowSec(elapsed);
        if (pass == PASS_DYNAMIC) {
            if (nowSec / 60L != recordedMinute) {
                staticDirty(); // the clock and the ribbon end: re-recorded this frame
            }
            drawHalo(c, now, td, nowSec, RY, 1f);
            return false;
        }
        recordedMinute = nowSec / 60L;
        boolean fast = now - enterAt < 1800L;

        // Header
        float h0 = stagger(now, 0, 70L, 520L);
        setText(40f, BOLD, Motion.withAlpha(pal.ink, h0));
        c.drawText("今天", 48f, 86f - 10f * (1f - h0), text);
        Calendar cal = Calendar.getInstance();
        cal.setTimeInMillis(nowSec * 1000L);
        String date = String.format(Locale.CHINA, "%d月%d日  %s",
                cal.get(Calendar.MONTH) + 1, cal.get(Calendar.DAY_OF_MONTH),
                WEEK[cal.get(Calendar.DAY_OF_WEEK) - 1]);
        setText(20f, MEDIUM, Motion.withAlpha(pal.muted, h0));
        c.drawText(date, 140f, 84f - 10f * (1f - h0), text);
        setText(20f, MEDIUM, Motion.withAlpha(pal.muted, h0));
        drawTextRight(c, scene.offline ? "截至 " + scene.syncedLabel(elapsed) : hhmm(nowSec), W - 48f, 84f, 220f);

        // Headline numbers
        String[] labels = {"完成任务", "累计工作", "最长一次"};
        float[] cols = {48f, 300f, 552f};
        if (now - numbersAt < 1400L) {
            fast = true;
        }
        for (int i = 0; i < 3; i++) {
            float p = Motion.easeOutCubic(Motion.progress(now, numbersAt, 60L + (i + 1) * 90L, 900L));
            float x = cols[i];
            float y = 190f + 14f * (1f - p);
            String big;
            String unit;
            if (i == 0) {
                // Rolls like an odometer.
                setText(70f, BOLD, pal.ink);
                int digits = String.valueOf(td.done).length();
                float total = text.measureText("0") * digits;
                drawOdometer(c, td.done * p, x + total / 2f, y, p);
                setText(22f, MEDIUM, Motion.withAlpha(pal.muted, p));
                c.drawText("个", x + total + 8f, y, text);
                setText(19f, MEDIUM, Motion.withAlpha(pal.muted, p));
                c.drawText(labels[i], x, y + 34f, text);
                fill.setColor(Motion.withAlpha(pal.line, p));
                c.drawRect(x + 228f, 132f, x + 229.5f, 228f, fill);
                continue;
            } else {
                long secs = Math.round((i == 1 ? td.workSecs : td.longestSecs) * p);
                if (secs >= 3600) {
                    big = String.format(Locale.US, "%.1f", secs / 3600f);
                    unit = "小时";
                } else {
                    big = String.valueOf(secs / 60);
                    unit = "分钟";
                }
            }
            setText(70f, BOLD, Motion.withAlpha(pal.ink, p));
            c.drawText(big, x, y, text);
            float bw = text.measureText(big);
            setText(22f, MEDIUM, Motion.withAlpha(pal.muted, p));
            c.drawText(unit, x + bw + 8f, y, text);
            setText(19f, MEDIUM, Motion.withAlpha(pal.muted, p));
            c.drawText(labels[i], x, y + 34f, text);
            if (i < 2) {
                fill.setColor(Motion.withAlpha(pal.line, p));
                c.drawRect(x + 228f, 132f, x + 229.5f, 228f, fill);
            }
        }

        // 0–24 h ribbon
        fast |= scrub.step(0.016f);
        float sk = Motion.clamp(scrub.value, 0f, 1.2f);
        float rx0 = RX0, rx1 = RX1, ry = RY - 6f * sk, rh = RH + 12f * sk;
        float rp = stagger(now, 4, 0L, 500L);
        fill.setColor(Motion.withAlpha(pal.track, rp));
        r.set(rx0, ry, rx1, ry + rh);
        c.drawRoundRect(r, rh / 2f, rh / 2f, fill);
        float span = rx1 - rx0;
        long day = 86400L;
        int n = td.segments.size();
        ribbonClip.reset();
        r.set(rx0, ry, rx1, ry + rh);
        ribbonClip.addRoundRect(r, rh / 2f, rh / 2f, android.graphics.Path.Direction.CW);
        for (int i = 0; i < n; i++) {
            Scene.Segment g = td.segments.get(i);
            long end = "working".equals(g.state) || "waiting".equals(g.state) ? Math.max(g.end, nowSec) : g.end;
            float a = Motion.clamp((g.start - td.dayStart) / (float) day, 0f, 1f);
            float b = Motion.clamp((end - td.dayStart) / (float) day, 0f, 1f);
            float grow = Motion.easeOutQuint(Motion.progress(now, enterAt, 420L + i * 70L, 700L));
            if (grow <= 0f) {
                continue;
            }
            float x0 = rx0 + a * span;
            float x1 = Math.max(x0 + 6f, rx0 + (a + (b - a) * grow) * span);
            fill.setColor(agentColor(g.agent, pal));
            c.save();
            c.clipPath(ribbonClip);
            r.set(x0, ry, x1, ry + rh);
            c.drawRect(r, fill);
            c.restore();
        }
        // Hour ticks
        setText(15f, MEDIUM, Motion.withAlpha(pal.muted, rp));
        for (int hr = 0; hr <= 24; hr += 6) {
            float x = rx0 + span * hr / 24f;
            String lbl = hr + ":00";
            if (hr == 0) {
                c.drawText(lbl, x, ry + rh + 24f, text);
            } else if (hr == 24) {
                drawTextRight(c, lbl, x, ry + rh + 24f, 80f);
            } else {
                drawTextCentered(c, lbl, x, ry + rh + 24f, 80f);
            }
        }
        // Now marker: breathing dot.
        float nowFrac = Motion.clamp((nowSec - td.dayStart) / (float) day, 0f, 1f);
        float nx = rx0 + span * nowFrac;
        fill.setColor(Motion.withAlpha(pal.ink, rp));
        c.drawRect(nx - 1.2f, ry - 10f, nx + 1.2f, ry + rh + 2f, fill);
        if (pass == PASS_ALL) {
            drawHalo(c, now, td, nowSec, ry, rp);
        }
        fill.setColor(Motion.withAlpha(pal.accent, rp));
        c.drawCircle(nx, ry - 12f, 6f, fill);

        if (sk > 0.01f) {
            drawScrubCursor(c, td, nowSec, Motion.clamp(sk, 0f, 1f), ry, rh);
        }

        // Latest tasks
        float ly = 372f;
        if (td.recent.isEmpty()) {
            float p = stagger(now, 6, 0L, 500L);
            setText(22f, MEDIUM, Motion.withAlpha(pal.muted, p));
            c.drawText("今天还没有任务，开始写点什么吧", rx0, ly + 26f, text);
        }
        int rows = Math.min(3, td.recent.size());
        for (int i = 0; i < rows; i++) {
            Scene.Recent rc = td.recent.get(i);
            float p = stagger(now, 6 + i, 80L, 560L);
            float y = ly + i * 36f;
            float dx = 24f * (1f - p);
            fill.setColor(Motion.withAlpha(pal.forState(rc.state), p));
            c.drawCircle(rx0 + 7f + dx, y + 19f, 6f, fill);
            setText(21f, MEDIUM, Motion.withAlpha(pal.ink, p));
            drawText(c, rc.title, rx0 + 26f + dx, y + 26f, 470f);
            setText(18f, REGULAR, Motion.withAlpha(pal.muted, p));
            drawTextRight(c, rc.agent + " · " + stateVerb(rc.state) + " · " + hhmm(rc.ts), rx1 + dx, y + 26f, 240f);
        }
        // Entrances, the odometer and the scrub cursor animate the static part: draw in one pass.
        staticBusy = fast || sk > 0.01f;
        return fast;
    }

    /** The breathing halo around the "now" dot (under the dot in one pass, over it when layered). */
    private void drawHalo(Canvas c, long now, Scene.Today td, long nowSec, float ry, float rp) {
        float nowFrac = Motion.clamp((nowSec - td.dayStart) / 86400f, 0f, 1f);
        float nx = RX0 + (RX1 - RX0) * nowFrac;
        float pulse = 0.5f + 0.5f * (float) Math.sin(now / 1000f * Math.PI);
        fill.setColor(Motion.withAlpha(pal.accent, rp * (0.18f + 0.18f * pulse)));
        c.drawCircle(nx, ry - 12f, 9f + 5f * pulse, fill);
    }

    private int segmentAt(Scene.Today td, long t, long nowSec) {
        for (int i = 0; i < td.segments.size(); i++) {
            Scene.Segment g = td.segments.get(i);
            long end = "working".equals(g.state) || "waiting".equals(g.state) ? Math.max(g.end, nowSec) : g.end;
            if (t >= g.start && t < end) {
                return i;
            }
        }
        return -1;
    }

    private long timeAt(Scene.Today td, float x) {
        float f = Motion.clamp((x - RX0) / (RX1 - RX0), 0f, 1f);
        return td.dayStart + Math.round(f * 86400f);
    }

    private void drawScrubCursor(Canvas c, Scene.Today td, long nowSec, float k, float ry, float rh) {
        float x = Motion.clamp(scrubX, RX0, RX1);
        long t = timeAt(td, x);
        int seg = segmentAt(td, t, nowSec);
        fill.setColor(Motion.withAlpha(pal.ink, k));
        c.drawRect(x - 1.5f, ry - 14f, x + 1.5f, ry + rh + 6f, fill);
        fill.setColor(Motion.withAlpha(pal.surface, k));
        c.drawCircle(x, ry + rh / 2f, 9f, fill);
        stroke.setStrokeWidth(3f);
        stroke.setColor(Motion.withAlpha(pal.ink, k));
        c.drawCircle(x, ry + rh / 2f, 9f, stroke);

        String head = hhmm(t);
        String body;
        int dot;
        if (seg >= 0) {
            Scene.Segment g = td.segments.get(seg);
            long end = "working".equals(g.state) || "waiting".equals(g.state) ? Math.max(g.end, nowSec) : g.end;
            body = g.agent + " · " + stateVerb(g.state) + " · " + duration(end - g.start);
            dot = agentColor(g.agent, pal);
        } else {
            body = t > nowSec ? "还没到呢" : "空闲";
            dot = pal.muted;
        }
        setText(20f, BOLD, pal.ink);
        float hw = text.measureText(head);
        setText(18f, MEDIUM, pal.muted);
        float bw = Math.min(text.measureText(body), 360f);
        float w = hw + bw + 64f, h = 44f;
        float cx = Motion.clamp(x, RX0 + w / 2f, RX1 - w / 2f);
        float top = ry - 22f - h - 8f * (1f - k);
        r.set(cx - w / 2f, top, cx + w / 2f, top + h);
        fill.setColor(Motion.withAlpha(0xFF000000, 0.10f * k));
        c.drawRoundRect(r.left, r.top + 3f, r.right, r.bottom + 3f, h / 2f, h / 2f, fill);
        fill.setColor(Motion.withAlpha(pal.surface, k));
        c.drawRoundRect(r, h / 2f, h / 2f, fill);
        stroke.setStrokeWidth(2f);
        stroke.setColor(Motion.withAlpha(pal.ink, 0.15f * k));
        c.drawRoundRect(r, h / 2f, h / 2f, stroke);
        fill.setColor(Motion.withAlpha(dot, k));
        c.drawCircle(r.left + 22f, r.centerY(), 6f, fill);
        setText(20f, BOLD, Motion.withAlpha(pal.ink, k));
        c.drawText(head, r.left + 36f, r.centerY() + 7f, text);
        setText(18f, MEDIUM, Motion.withAlpha(pal.muted, k));
        drawText(c, body, r.left + 36f + hw + 12f, r.centerY() + 7f, bw);
    }

    private void updateScrub(float vx) {
        scrubX = vx;
        Scene.Today td = scene.today;
        long nowSec = scene.nowSec(SystemClock.elapsedRealtime());
        long t = timeAt(td, Motion.clamp(vx, RX0, RX1));
        int seg = segmentAt(td, t, nowSec);
        int hour = (int) ((t - td.dayStart) / 3600L);
        if (seg != scrubSeg) {
            if (scrubSeg != -2) {
                sfx(Sfx.TICK, seg >= 0 ? 1.15f : 0.85f);
            }
            scrubSeg = seg;
        } else if (hour != scrubHour && scrubHour >= 0) {
            sfx(Sfx.TICK, 0.7f);
        }
        scrubHour = hour;
        invalidate();
    }

    @Override
    boolean onHold(float vx, float vy) {
        if (scene == null || vy < RY - 30f || vy > RY + RH + 40f || vx < RX0 - 16f || vx > RX1 + 16f) {
            return false;
        }
        scrubbing = true;
        scrub.target = 1f;
        scrubSeg = -2;
        scrubHour = -1;
        updateScrub(vx);
        sfx(Sfx.TICK, 1f);
        return true;
    }

    @Override
    void onOwnedMove(float vx, float vy) {
        if (scrubbing) {
            updateScrub(vx);
        }
    }

    @Override
    void onOwnedEnd(float vx, float vy, float velX, float velY) {
        scrubbing = false;
        scrub.target = 0f;
        invalidate();
    }

    @Override
    boolean onTap(float vx, float vy) {
        if (vy > 110f && vy < 240f) {
            numbersAt = SystemClock.uptimeMillis();
            sfx(Sfx.POP, 1.1f);
            invalidate();
            return true;
        }
        return false;
    }
}
