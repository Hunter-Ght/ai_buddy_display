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

    TodayPage(Context context, AssetStore store) {
        super(context, store);
    }

    @Override
    void onBind(Scene s, boolean animate) {
    }

    @Override
    long idleFrameMs() {
        // The "now" marker breathes and the ribbon end of a running task creeps forward.
        return 50L;
    }

    @Override
    boolean drawPage(Canvas c, long now) {
        Scene.Today td = scene.today;
        long elapsed = SystemClock.elapsedRealtime();
        long nowSec = scene.nowSec(elapsed);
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
        drawTextRight(c, hhmm(nowSec), W - 48f, 84f, 200f);

        // Headline numbers
        String[] labels = {"完成任务", "累计工作", "最长一次"};
        float[] cols = {48f, 300f, 552f};
        for (int i = 0; i < 3; i++) {
            float p = stagger(now, i + 1, 90L, 900L);
            float x = cols[i];
            float y = 190f + 14f * (1f - p);
            String big;
            String unit;
            if (i == 0) {
                big = String.valueOf(Math.round(td.done * p));
                unit = "个";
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
        float rx0 = 48f, rx1 = W - 48f, ry = 284f, rh = 30f;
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
        float pulse = 0.5f + 0.5f * (float) Math.sin(now / 1000f * Math.PI);
        fill.setColor(Motion.withAlpha(pal.ink, rp));
        c.drawRect(nx - 1.2f, ry - 10f, nx + 1.2f, ry + rh + 2f, fill);
        fill.setColor(Motion.withAlpha(pal.accent, rp * (0.18f + 0.18f * pulse)));
        c.drawCircle(nx, ry - 12f, 9f + 5f * pulse, fill);
        fill.setColor(Motion.withAlpha(pal.accent, rp));
        c.drawCircle(nx, ry - 12f, 6f, fill);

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
        return fast;
    }
}
