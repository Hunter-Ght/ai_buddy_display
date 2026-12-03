package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.os.SystemClock;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * Page 3 "额度": one ring per provider. Rings sweep in on entrance and glide to new values on
 * updates; the number in the middle counts along; the reset countdown ticks every second.
 * Tapping a ring springs it and flips it to the provider's second window (e.g. 7-day).
 */
final class QuotaPage extends ScenePage {
    private static final long TWEEN_MS = 700L;

    private final RectF r = new RectF();
    private final List<Ring> rings = new ArrayList<>();

    private static final class Ring {
        String id;
        float from;
        float to;
        float fromSec = -1f;
        float toSec = -1f;
        long changedAt;
        boolean showSecondary;
        final Motion.Spring pop = new Motion.Spring(0f, 300f, 12f);
        float cx, cy, radius;
    }

    QuotaPage(Context context, AssetStore store) {
        super(context, store);
    }

    @Override
    void onBind(Scene s, boolean animate) {
        long now = SystemClock.uptimeMillis();
        List<Ring> next = new ArrayList<>();
        int n = Math.min(4, s.quotas.size());
        for (int i = 0; i < n; i++) {
            Scene.Quota q = s.quotas.get(i);
            Ring ring = find(q.id);
            float target = q.primary != null ? q.primary.pct : 0f;
            float targetSec = q.secondary != null ? q.secondary.pct : -1f;
            if (ring == null) {
                ring = new Ring();
                ring.id = q.id;
                ring.from = ring.to = target;
                ring.fromSec = ring.toSec = targetSec;
            } else if (Math.abs(ring.to - target) > 0.05f || Math.abs(ring.toSec - targetSec) > 0.05f) {
                ring.from = current(ring, now, false);
                ring.fromSec = current(ring, now, true);
                ring.to = target;
                ring.toSec = targetSec;
                ring.changedAt = now;
            }
            next.add(ring);
        }
        rings.clear();
        rings.addAll(next);
    }

    private Ring find(String id) {
        for (Ring r : rings) {
            if (r.id.equals(id)) {
                return r;
            }
        }
        return null;
    }

    private static float current(Ring ring, long now, boolean secondary) {
        float p = Motion.easeOutCubic(Motion.progress(now, ring.changedAt, 0L, TWEEN_MS));
        return secondary ? Motion.lerp(ring.fromSec, ring.toSec, p) : Motion.lerp(ring.from, ring.to, p);
    }

    @Override
    long idleFrameMs() {
        return 1000L;
    }

    private int levelColor(float pct) {
        if (pct <= 15f) {
            return pal.error;
        } else if (pct <= 40f) {
            return pal.alert;
        }
        return pal.accent;
    }

    @Override
    boolean drawPage(Canvas c, long now) {
        long nowSec = scene.nowSec(SystemClock.elapsedRealtime());
        boolean fast = now - enterAt < 1700L;

        float h0 = stagger(now, 0, 0L, 520L);
        setText(40f, BOLD, Motion.withAlpha(pal.ink, h0));
        c.drawText("额度", 48f, 86f - 10f * (1f - h0), text);
        setText(20f, MEDIUM, Motion.withAlpha(pal.muted, h0));
        c.drawText(rings.isEmpty() ? "" : "轻点圆环看另一个周期", 140f, 84f - 10f * (1f - h0), text);
        drawTextRight(c, hhmm(nowSec), W - 48f, 84f, 200f);

        int n = rings.size();
        if (n == 0) {
            float p = stagger(now, 1, 0L, 600L);
            setText(28f, BOLD, Motion.withAlpha(pal.ink, p));
            drawTextCentered(c, "还没有检测到 AI 额度", W / 2f, 240f, 700f);
            setText(19f, REGULAR, Motion.withAlpha(pal.muted, p));
            drawTextCentered(c, "在 Mac 上登录 Codex、Claude Code 或 Antigravity 后会自动出现", W / 2f, 278f, 720f);
            return fast;
        }

        float radius = n <= 2 ? 104f : (n == 3 ? 90f : 70f);
        float stroke1 = n <= 3 ? 18f : 14f;
        float cy = 236f;
        for (int i = 0; i < n; i++) {
            Ring ring = rings.get(i);
            Scene.Quota q = scene.quotas.get(i);
            ring.cx = W * (i + 0.5f) / n;
            ring.cy = cy;
            ring.radius = radius;
            fast |= ring.pop.step(0.016f);

            float enter = Motion.easeOutCubic(Motion.progress(now, enterAt, 120L + i * 130L, 1100L));
            float labelIn = stagger(now, 2 + i, 130L, 600L);
            boolean sec = ring.showSecondary && q.secondary != null;
            float tween = Motion.progress(now, ring.changedAt, 0L, TWEEN_MS);
            if (tween < 1f) {
                fast = true;
            }
            float pctPrimary = current(ring, now, false);
            float pctSecondary = q.secondary != null ? current(ring, now, true) : -1f;
            float shown = sec ? pctSecondary : pctPrimary;
            Scene.Window win = sec ? q.secondary : q.primary;
            int color = levelColor(shown);

            float scale = 1f + ring.pop.value;
            c.save();
            c.translate(ring.cx, ring.cy);
            c.scale(scale, scale);

            // Track + main arc
            stroke.setStrokeWidth(stroke1);
            stroke.setColor(Motion.withAlpha(pal.track, enter));
            r.set(-radius, -radius, radius, radius);
            c.drawArc(r, 0f, 360f, false, stroke);
            stroke.setColor(color);
            float sweep = 360f * Motion.clamp(shown / 100f, 0f, 1f) * enter;
            if (sweep > 0.5f) {
                c.drawArc(r, -90f, sweep, false, stroke);
            }
            // Thin inner arc for the other window
            float other = sec ? pctPrimary : pctSecondary;
            if (other >= 0f) {
                float ir = radius - stroke1 - 9f;
                r.set(-ir, -ir, ir, ir);
                stroke.setStrokeWidth(6f);
                stroke.setColor(Motion.withAlpha(pal.track, enter));
                c.drawArc(r, 0f, 360f, false, stroke);
                stroke.setColor(Motion.withAlpha(levelColor(other), 0.75f));
                float s2 = 360f * Motion.clamp(other / 100f, 0f, 1f) * enter;
                if (s2 > 0.5f) {
                    c.drawArc(r, -90f, s2, false, stroke);
                }
            }

            // Number in the middle counts with the arc.
            int value = Math.round(shown * enter);
            String num = String.valueOf(value);
            float numSize = n >= 4 ? 40f : 54f;
            setText(numSize, BOLD, Motion.withAlpha(pal.ink, Math.max(enter, 0.01f)));
            text.setTextAlign(Paint.Align.CENTER);
            float nw = text.measureText(num);
            c.drawText(num, -6f, numSize * 0.36f, text);
            setText(numSize * 0.42f, BOLD, Motion.withAlpha(pal.muted, enter));
            c.drawText("%", nw / 2f + 6f, numSize * 0.36f, text);
            setText(16f, MEDIUM, Motion.withAlpha(pal.muted, enter));
            text.setTextAlign(Paint.Align.CENTER);
            String wl = win != null && !win.label.isEmpty() ? win.label : "剩余";
            c.drawText(fit(wl, radius * 1.3f), 0f, numSize * 0.36f + 26f, text);
            text.setTextAlign(Paint.Align.LEFT);
            c.restore();

            // Labels under the ring
            float ly = cy + radius + 46f + 10f * (1f - labelIn);
            float colW = W / n - 24f;
            String title = q.name + (q.plan == null || q.plan.isEmpty() ? "" : " · " + q.plan);
            setText(n >= 4 ? 19f : 22f, BOLD, Motion.withAlpha(pal.ink, labelIn));
            drawTextCentered(c, title, ring.cx, ly, colW);
            setText(n >= 4 ? 15f : 17f, REGULAR, Motion.withAlpha(pal.muted, labelIn));
            drawTextCentered(c, resetText(win, nowSec), ring.cx, ly + 28f, colW);
        }
        return fast;
    }

    private static String resetText(Scene.Window w, long nowSec) {
        if (w == null || w.reset <= 0L) {
            return "重置时间未知";
        }
        long left = w.reset - nowSec;
        if (left <= 0L) {
            return "已重置";
        }
        long d = left / 86400L;
        long h = (left % 86400L) / 3600L;
        long m = (left % 3600L) / 60L;
        long s = left % 60L;
        if (d > 0) {
            return String.format(Locale.CHINA, "%d天%d小时后重置", d, h);
        } else if (h > 0) {
            return String.format(Locale.CHINA, "%d小时%02d分后重置", h, m);
        }
        return String.format(Locale.CHINA, "%d分%02d秒后重置", m, s);
    }

    @Override
    boolean onTap(float vx, float vy) {
        for (int i = 0; i < rings.size(); i++) {
            Ring ring = rings.get(i);
            float dx = vx - ring.cx, dy = vy - ring.cy;
            if (dx * dx + dy * dy <= (ring.radius + 24f) * (ring.radius + 24f)) {
                Scene.Quota q = i < scene.quotas.size() ? scene.quotas.get(i) : null;
                if (q != null && q.secondary != null) {
                    ring.showSecondary = !ring.showSecondary;
                }
                ring.pop.velocity = 1.6f;
                invalidate();
                return true;
            }
        }
        return false;
    }
}
