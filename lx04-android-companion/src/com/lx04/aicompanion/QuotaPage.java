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
    /** Hold a ring to "peek": it zooms to the left and a detail card slides in. */
    private final Motion.Spring peek = new Motion.Spring(0f, 240f, 26f);
    private int peekIdx = -1;
    private int pressIdx = -1;

    private static final class Ring {
        String id;
        float from;
        float to;
        float fromSec = -1f;
        float toSec = -1f;
        long changedAt;
        boolean showSecondary;
        final Motion.Spring pop = new Motion.Spring(0f, 300f, 12f);
        final Motion.Spring press = new Motion.Spring(0f, 700f, 26f);
        float cx, cy, radius;
        float shown;
        float flipFrom;
        long flipAt = -1L;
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
        // Low rings glow; otherwise only the reset countdown ticks.
        return anyLow ? 50L : 1000L;
    }

    private boolean anyLow;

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
        c.drawText(rings.isEmpty() ? "" : "轻点切换周期 · 按住看详情", 140f, 84f - 10f * (1f - h0), text);
        drawTextRight(c, scene.offline ? "截至 " + scene.syncedLabel(SystemClock.elapsedRealtime()) : hhmm(nowSec),
                W - 48f, 84f, 220f);

        int n = rings.size();
        anyLow = false;
        fast |= peek.step(0.016f);
        float pk = Motion.clamp(peek.value, 0f, 1.2f);
        if (peekIdx >= n) {
            peekIdx = -1;
        }
        if (n == 0) {
            float p = stagger(now, 1, 0L, 600L);
            setText(28f, BOLD, Motion.withAlpha(pal.ink, p));
            drawTextCentered(c, "还没有检测到 AI 额度", W / 2f, 240f, 700f);
            setText(19f, REGULAR, Motion.withAlpha(pal.muted, p));
            drawTextCentered(c, "在 Mac 上登录 Codex、Claude Code、Antigravity 或 WorkBuddy 后会自动出现", W / 2f, 278f, 720f);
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
            fast |= ring.press.step(0.016f);
            boolean focused = i == peekIdx;
            float others = peekIdx >= 0 && !focused ? Motion.clamp(1f - pk, 0f, 1f) : 1f;
            if (others <= 0.01f) {
                continue;
            }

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
            float flip = ring.flipAt < 0L ? 1f : Motion.progress(now, ring.flipAt, 0L, 460L);
            if (flip < 1f) {
                shown = Motion.lerp(ring.flipFrom, shown, Motion.easeOutCubic(flip));
                fast = true;
            }
            ring.shown = shown;
            Scene.Window win = sec ? q.secondary : q.primary;
            int color = levelColor(shown);

            float scale = (1f + ring.pop.value - ring.press.value) * (0.9f + 0.1f * others);
            float px = ring.cx, py = ring.cy;
            if (focused) {
                float k = Motion.clamp(pk, 0f, 1f);
                px = Motion.lerp(ring.cx, 200f, pk);
                py = Motion.lerp(ring.cy, 238f, pk);
                scale *= Motion.lerp(1f, 118f / radius, k);
            }
            c.save();
            c.translate(px, py);
            c.scale(scale, scale);
            if (others < 1f) {
                c.saveLayerAlpha(-radius - 20f, -radius - 20f, radius + 20f, radius + 20f, Math.round(255 * others));
            }
            if (shown <= 15f && enter > 0.9f) {
                anyLow = true;
                if (!lowFx) {
                    float pulse = 0.5f + 0.5f * (float) Math.sin(now / 1000f * 2 * Math.PI / 1.8f);
                    stroke.setStrokeWidth(stroke1 + 12f + 6f * pulse);
                    stroke.setColor(Motion.withAlpha(pal.error, 0.10f + 0.14f * pulse));
                    r.set(-radius, -radius, radius, radius);
                    c.drawArc(r, -90f, Math.max(8f, 360f * shown / 100f), false, stroke);
                }
            }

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

            // Number in the middle rolls like an odometer with the arc.
            float numSize = n >= 4 ? 40f : 54f;
            setText(numSize, BOLD, pal.ink);
            float nw = drawOdometer(c, shown * enter, -6f, numSize * 0.36f, Math.max(enter, 0.01f));
            setText(numSize * 0.42f, BOLD, Motion.withAlpha(pal.muted, enter));
            c.drawText("%", nw / 2f, numSize * 0.36f, text);
            setText(16f, MEDIUM, Motion.withAlpha(pal.muted, enter));
            text.setTextAlign(Paint.Align.CENTER);
            String wl = win != null && !win.label.isEmpty() ? win.label : "剩余";
            c.drawText(fit(wl, radius * 1.3f), 0f, numSize * 0.36f + 26f, text);
            text.setTextAlign(Paint.Align.LEFT);
            if (others < 1f) {
                c.restore();
            }
            c.restore();
            // Labels under the ring
            labelIn *= focused ? 1f - Motion.clamp(pk, 0f, 1f) : others;
            if (labelIn <= 0.01f) {
                continue;
            }
            float ly = cy + radius + 46f + 10f * (1f - labelIn);
            float colW = W / n - 24f;
            String title = q.name + (q.plan == null || q.plan.isEmpty() ? "" : " · " + q.plan);
            setText(n >= 4 ? 19f : 22f, BOLD, Motion.withAlpha(pal.ink, labelIn));
            drawTextCentered(c, title, ring.cx, ly, colW);
            setText(n >= 4 ? 15f : 17f, REGULAR, Motion.withAlpha(pal.muted, labelIn));
            drawTextCentered(c, resetText(win, nowSec), ring.cx, ly + 28f, colW);
        }
        if (peekIdx >= 0 && pk > 0.01f) {
            drawPeekCard(c, scene.quotas.get(peekIdx), nowSec, Motion.clamp(pk, 0f, 1f));
        }
        return fast;
    }

    /** Detail card for the held ring: both windows as bars with their reset times. */
    private void drawPeekCard(Canvas c, Scene.Quota q, long nowSec, float k) {
        float x = 380f + 60f * (1f - k);
        float a = k;
        setText(30f, BOLD, Motion.withAlpha(pal.ink, a));
        drawText(c, q.name, x, 148f, 380f);
        if (q.plan != null && !q.plan.isEmpty()) {
            setText(18f, MEDIUM, Motion.withAlpha(pal.muted, a));
            drawText(c, q.plan, x, 176f, 380f);
        }
        Scene.Window[] wins = {q.primary, q.secondary};
        float y = 222f;
        for (int w = 0; w < 2; w++) {
            Scene.Window win = wins[w];
            if (win == null) {
                continue;
            }
            float row = Motion.easeOutCubic(Motion.clamp(k * 1.4f - w * 0.25f, 0f, 1f));
            float rx = x + 30f * (1f - row);
            setText(20f, BOLD, Motion.withAlpha(pal.ink, a * row));
            drawText(c, win.label.isEmpty() ? (w == 0 ? "当前周期" : "长周期") : win.label, rx, y, 220f);
            setText(20f, BOLD, Motion.withAlpha(levelColor(win.pct), a * row));
            drawTextRight(c, Math.round(win.pct) + "%", rx + 370f, y, 100f);
            fill.setColor(Motion.withAlpha(pal.track, a * row));
            r.set(rx, y + 14f, rx + 370f, y + 28f);
            c.drawRoundRect(r, 7f, 7f, fill);
            fill.setColor(Motion.withAlpha(levelColor(win.pct), a * row));
            r.set(rx, y + 14f, rx + Math.max(14f, 370f * Motion.clamp(win.pct / 100f, 0f, 1f) * row), y + 28f);
            c.drawRoundRect(r, 7f, 7f, fill);
            setText(17f, REGULAR, Motion.withAlpha(pal.muted, a * row));
            drawText(c, resetText(win, nowSec), rx, y + 54f, 370f);
            y += 104f;
        }
        setText(16f, REGULAR, Motion.withAlpha(pal.muted, a * 0.8f));
        drawText(c, "松手返回", x, 430f, 300f);
    }

    private int ringAt(float vx, float vy) {
        for (int i = 0; i < rings.size(); i++) {
            Ring ring = rings.get(i);
            float dx = vx - ring.cx, dy = vy - ring.cy;
            if (dx * dx + dy * dy <= (ring.radius + 24f) * (ring.radius + 24f)) {
                return i;
            }
        }
        return -1;
    }

    @Override
    void onPress(float vx, float vy) {
        pressIdx = ringAt(vx, vy);
        if (pressIdx >= 0) {
            rings.get(pressIdx).press.target = 0.05f;
            invalidate();
        }
    }

    @Override
    void onPressEnd() {
        if (pressIdx >= 0 && pressIdx < rings.size()) {
            rings.get(pressIdx).press.target = 0f;
        }
        pressIdx = -1;
        invalidate();
    }

    @Override
    boolean onHold(float vx, float vy) {
        int i = ringAt(vx, vy);
        if (i < 0) {
            return false;
        }
        peekIdx = i;
        peek.target = 1f;
        rings.get(i).press.target = 0f;
        sfx(Sfx.TICK, 0.8f);
        invalidate();
        return true;
    }

    @Override
    void onOwnedEnd(float vx, float vy, float velX, float velY) {
        peek.target = 0f;
        sfx(Sfx.TICK, 0.6f);
        postDelayed(new Runnable() {
            @Override
            public void run() {
                if (peek.target == 0f && peek.value < 0.02f) {
                    peekIdx = -1;
                }
            }
        }, 700L);
        invalidate();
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
                    ring.flipFrom = ring.shown;
                    ring.flipAt = SystemClock.uptimeMillis();
                    ring.showSecondary = !ring.showSecondary;
                }
                ring.pop.velocity = 1.6f;
                sfx(Sfx.POP, ring.showSecondary ? 1.2f : 0.95f);
                invalidate();
                return true;
            }
        }
        return false;
    }
}
