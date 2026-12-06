package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Shader;
import android.os.SystemClock;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * 任务花园: every job is a plant in a pot.
 *
 * <ul>
 *   <li>running — it grows: one leaf per finished checklist step (or slowly with time);</li>
 *   <li>waiting for you — the bud droops and asks for water (an amber drop); tap it;</li>
 *   <li>failed — the leaves wilt brown;</li>
 *   <li>just finished — it blooms in the agent's colour and a butterfly visits; tap the flower
 *       and its petals fly (that is 收下);</li>
 *   <li>already seen today — a small flower stays, so by evening you see how much bloomed.</li>
 * </ul>
 *
 * <p>Quotas are watering cans. Now and then a breeze sways everything. Still plants are one
 * GPU sprite; only gusts, growth, the butterfly and fireflies at night are drawn live.
 */
final class GardenPage extends ScenePage implements Sprite.Painter, JobSheet.Host {
    private static final int MAX = 6;
    private static final float GROUND = 392f;
    private static final float POT_H = 44f;
    private static final int AMBER = 0xFFF5A524;
    private static final int RED = 0xFFE5484D;
    private static final int GREEN = 0xFF3FAE5C;
    private static final int LEAF = 0xFF55B86E;
    private static final int LEAF_DARK = 0xFF3C9455;
    private static final int WILT = 0xFFB08A5A;
    private static final int POT = 0xFFD9785A;
    private static final int POT_RIM = 0xFFE68C6E;
    private static final long GUST_EVERY = 18000L;
    private static final long GUST_MS = 2600L;

    /** Day / night: sky top, sky bottom, ground, ground edge, text. */
    private static final int[] DAY = {0xFFDDF3E8, 0xFFFFF7E6, 0xFF9C6B4A, 0xFF7BB86A, 0xFF2F3B33};
    private static final int[] NIGHT = {0xFF0F1A2E, 0xFF1F2E44, 0xFF4A3628, 0xFF2F5A3A, 0xFFE4ECF2};

    /** One plant, following its job. */
    private static final class Plant {
        Scene.Job job;
        float x;
        final Motion.Spring grow = new Motion.Spring(0f, 60f, 14f);
        final Motion.Spring bounce = new Motion.Spring(0f, 300f, 9f);
        long burstAt = -1L;
    }

    private final Map<String, Plant> plants = new HashMap<>();
    private final List<Plant> row = new ArrayList<>();
    private final Sprite garden;
    /** Sky, hills, soil, header and cans: changes only with data or the minute. */
    private final Sprite back;
    private final JobSheet sheet;
    private final Confetti confetti = new Confetti();
    private final RectF r = new RectF();
    private final Path path = new Path();
    private int[] k = DAY;
    private boolean night;
    private int bloomed;
    private long lastMinute = -1L;
    private long lastStep;
    private long gustAt;
    private Plant pressed;
    /** Ids acknowledged here (petals flew), drawn as seen until the Mac confirms. */
    private final Map<String, Long> acked = new HashMap<>();
    private final RectF cansBox = new RectF(560f, 14f, 790f, 80f);

    GardenPage(Context context, AssetStore store) {
        super(context, store);
        garden = new Sprite(this, "garden-plants", 1, 0);
        back = new Sprite(this, "garden-back", 2, 0);
        sheet = new JobSheet(this, this);
        sheet.setColors(0xFF18202C, 0xFF8A95A6, 0xFFFFFFFF, 0xFFEEF1F6, AMBER);
        gustAt = SystemClock.uptimeMillis();
    }

    @Override
    int backgroundColor() {
        return k[1];
    }

    private String lane(Scene.Job j) {
        Long t = acked.get(j.id);
        return t != null && t == j.upd && "fresh".equals(j.lane) ? "seen" : j.lane;
    }

    /** How tall the plant is, 0..1. */
    private float height(Scene.Job j, long nowSec) {
        switch (lane(j)) {
            case "fresh":
            case "seen":
                return 1f;
            default:
                if (j.stepTotal > 0) {
                    return 0.25f + 0.65f * Math.min(1f, j.stepDone / (float) j.stepTotal);
                }
                // No checklist: grow with time, most of the way within half an hour.
                float m = Math.max(0f, (nowSec - j.start) / 60f);
                return 0.25f + 0.6f * (1f - (float) Math.exp(-m / 12f));
        }
    }

    @Override
    void onBind(Scene s, boolean animate) {
        night = s.isNight(SystemClock.elapsedRealtime()) || s.localHour(SystemClock.elapsedRealtime()) >= 19
                || s.localHour(SystemClock.elapsedRealtime()) < 6;
        k = night ? NIGHT : DAY;
        boolean live = animate && isActivePage();
        long nowSec = s.nowSec(SystemClock.elapsedRealtime());
        // Order: what needs you first, then running, then flowers (fresh before seen).
        List<Scene.Job> ordered = FlapPage.ordered(s.jobs);
        row.clear();
        bloomed = s.today.done;
        for (Scene.Job j : ordered) {
            if (row.size() >= MAX) {
                break;
            }
            Plant p = plants.get(j.id);
            String before = p == null || p.job == null ? null : lane(p.job);
            if (p == null) {
                p = new Plant();
                plants.put(j.id, p);
                p.grow.snap(live ? 0f : height(j, nowSec));
            }
            p.job = j;
            p.grow.target = height(j, nowSec);
            if (!live) {
                p.grow.snap(p.grow.target);
            }
            if (live && before != null && !before.equals(lane(j))) {
                p.bounce.velocity = 6f;
                if ("fresh".equals(lane(j))) {
                    sfx(Sfx.SPARKLE, 1.2f);
                }
            }
            row.add(p);
        }
        // Spread the pots evenly along the bed.
        int n = row.size();
        float span = 700f;
        for (int i = 0; i < n; i++) {
            row.get(i).x = n == 1 ? 400f : 50f + span * (i + 0.5f) / n;
        }
        plants.values().retainAll(row);
        java.util.Iterator<Map.Entry<String, Long>> it = acked.entrySet().iterator();
        while (it.hasNext()) {
            Map.Entry<String, Long> e = it.next();
            boolean still = false;
            for (Scene.Job j : s.jobs) {
                still |= j.id.equals(e.getKey()) && j.upd == e.getValue() && "fresh".equals(j.lane);
            }
            if (!still) {
                it.remove();
            }
        }
        sheet.rebind(s);
        invalidate();
    }

    @Override
    void onEnter() {
        super.onEnter();
        // Everything sprouts again when you arrive.
        for (Plant p : row) {
            p.grow.value = 0.15f;
        }
        invalidate();
    }

    // ---- drawing ----------------------------------------------------------------------------

    @Override
    long idleFrameMs() {
        if (anyLane("fresh") || night) {
            return 84L; // the butterfly / fireflies
        }
        return anyLane("wait") ? 100L : 1000L;
    }

    private boolean anyLane(String l) {
        for (Plant p : row) {
            if (l.equals(lane(p.job))) {
                return true;
            }
        }
        return false;
    }

    @Override
    boolean drawPage(Canvas c, long now) {
        if (scene == null) {
            return false;
        }
        long minute = scene.nowSec(SystemClock.elapsedRealtime()) / 60L;
        if (minute != lastMinute) {
            boolean first = lastMinute < 0L;
            lastMinute = minute;
            if (!first) {
                onBind(scene, true); // growth with time, night
            }
        }
        float dt = lastStep == 0L ? 0.016f : Math.min(0.05f, (now - lastStep) / 1000f);
        lastStep = now;
        boolean moving = false;
        for (Plant p : row) {
            moving |= p.grow.step(dt);
            moving |= p.bounce.step(dt);
        }
        // A breeze every so often (only when someone could see it).
        float gust = 0f;
        long g = now - gustAt;
        if (g > GUST_EVERY) {
            gustAt = now;
            g = 0L;
        }
        if (g < GUST_MS && ScenePage.fxLevel > 0) {
            float t = g / (float) GUST_MS;
            gust = (float) Math.sin(t * Math.PI * 3) * (1f - t) * 9f;
        }
        boolean burst = false;
        for (Plant p : row) {
            burst |= p.burstAt >= 0L && now - p.burstAt < 900L;
        }
        boolean livePlants = moving || Math.abs(gust) > 0.05f || pressed != null || burst;
        back.draw(c, FULL, backKey(), 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
        if (livePlants) {
            paintPlants(c, now, gust);
        } else {
            garden.draw(c, FULL, gardenKey(), 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
        }
        drawLive(c, now);
        boolean fast = moving || Math.abs(gust) > 0.05f || burst;
        fast |= confetti.draw(c, now);
        fast |= sheet.draw(c, now);
        // During a gust run at ~30 fps, not full speed.
        if (!moving && !burst && Math.abs(gust) > 0.05f && !confetti.active() && !sheet.isOpen()) {
            postInvalidateDelayed(33L);
            return false;
        }
        return fast;
    }

    private static final RectF FULL = new RectF(0f, 0f, W, H);

    private long gardenKey() {
        long h = Sprite.mix(night ? 9L : 4L, (float) row.size());
        for (Plant p : row) {
            h = Sprite.mix(h, p.job.id + lane(p.job) + p.job.agent + p.job.ws);
            h = Sprite.mix(h, Math.round(p.grow.value * 100f));
            h = Sprite.mix(h, p.x);
        }
        return h;
    }

    private long backKey() {
        long h = Sprite.mix(night ? 13L : 6L, (float) bloomed);
        for (Plant p : row) {
            h = Sprite.mix(h, p.job.id + lane(p.job) + p.job.agent + p.job.ws);
            h = Sprite.mix(h, p.x);
        }
        h = Sprite.mix(h, scene.offline ? 1f : 0f);
        for (Scene.Quota q : scene.quotas) {
            Scene.Window w = q.primary != null ? q.primary : q.secondary;
            h = Sprite.mix(h, q.name);
            h = Sprite.mix(h, w == null ? -1f : Math.round(w.pct));
        }
        h = Sprite.mix(h, scene.nowSec(SystemClock.elapsedRealtime()) / 60L);
        return h;
    }

    @Override
    public void paint(Canvas c, int id) {
        if (id == 2) {
            paintBack(c);
            paintPotsAndLabels(c);
        } else {
            paintPlants(c, SystemClock.uptimeMillis(), 0f);
        }
    }

    private void paintBack(Canvas c) {
        c.drawColor(k[1]);
        fill.setShader(new LinearGradient(0f, 0f, 0f, GROUND, k[0], k[1], Shader.TileMode.CLAMP));
        c.drawRect(0f, 0f, W, GROUND, fill);
        fill.setShader(null);
        // Hills far away
        fill.setColor(night ? 0xFF22364A : 0xFFCDE9CF);
        c.drawCircle(160f, GROUND + 160f, 260f, fill);
        fill.setColor(night ? 0xFF1C2F40 : 0xFFBFE2C3);
        c.drawCircle(640f, GROUND + 200f, 300f, fill);
        if (night) {
            fill.setColor(0xFFF4F1DE);
            c.drawCircle(700f, 120f, 20f, fill);
            fill.setColor(k[0]);
            c.drawCircle(709f, 113f, 17f, fill);
        } else {
            fill.setColor(0x55FFE17A);
            c.drawCircle(700f, 120f, 40f, fill);
            fill.setColor(0xFFFFE17A);
            c.drawCircle(700f, 120f, 24f, fill);
        }
        // Soil bed with a grass edge
        fill.setColor(k[2]);
        c.drawRect(0f, GROUND, W, H, fill);
        fill.setColor(k[3]);
        c.drawRect(0f, GROUND - 6f, W, GROUND + 6f, fill);
        for (int i = 0; i < 40; i++) {
            float x = i * 20f + (i % 3) * 4f;
            path.reset();
            path.moveTo(x, GROUND);
            path.lineTo(x + 4f, GROUND - 12f - (i % 4) * 3f);
            path.lineTo(x + 8f, GROUND);
            path.close();
            c.drawPath(path, fill);
        }
        // Header: blooms today, clock.
        setText(22f, BOLD, k[4]);
        c.drawText("任务花园", 22f, 40f, text);
        setText(14f, MEDIUM, Motion.withAlpha(k[4], 0.7f));
        String sub = scene.offline ? "没连上电脑 · 花园先自己晒太阳"
                : bloomed > 0 ? "今天开了 " + bloomed + " 朵花" : "今天还没开花，种子在土里";
        c.drawText(sub, 22f, 64f, text);
        paintCans(c);
    }

    /** Watering cans: one per quota, water level = what is left. */
    private void paintCans(Canvas c) {
        int n = Math.min(3, scene.quotas.size());
        for (int i = 0; i < n; i++) {
            Scene.Quota q = scene.quotas.get(i);
            Scene.Window w = q.primary != null ? q.primary : q.secondary;
            float pct = w == null ? 0f : Math.max(0f, Math.min(100f, w.pct));
            float x = 790f - (n - i) * 76f;
            int col = pct <= 10f ? RED : pct <= 30f ? AMBER : 0xFF5BB8E8;
            r.set(x, 22f, x + 44f, 60f);
            fill.setColor(night ? 0xFF8C9BB0 : 0xFF9FB4C7);
            c.drawRoundRect(r, 8f, 8f, fill);
            c.save();
            c.clipRect(r.left + 3f, r.bottom - 3f - (r.height() - 6f) * pct / 100f, r.right - 3f, r.bottom - 3f);
            fill.setColor(col);
            c.drawRoundRect(r.left + 3f, r.top + 3f, r.right - 3f, r.bottom - 3f, 6f, 6f, fill);
            c.restore();
            // Spout and handle
            stroke.setStrokeWidth(4f);
            stroke.setColor(night ? 0xFF8C9BB0 : 0xFF9FB4C7);
            c.drawLine(r.right, r.top + 14f, r.right + 16f, r.top + 2f, stroke);
            r.set(x + 8f, 12f, x + 36f, 34f);
            c.drawArc(r, 180f, 180f, false, stroke);
            setText(11f, BOLD, k[4]);
            drawTextCentered(c, Math.round(pct) + "%", x + 22f, 46f, 44f);
            setText(10f, MEDIUM, Motion.withAlpha(k[4], 0.7f));
            drawTextCentered(c, q.name, x + 22f, 76f, 70f);
        }
    }

    private void paintPlants(Canvas c, long now, float gust) {
        for (int i = 0; i < row.size(); i++) {
            Plant p = row.get(i);
            float pressS = p == pressed ? 0.06f : 0f;
            drawPlant(c, p, now, gust * (0.7f + 0.1f * (i % 4)) + p.bounce.value * 8f, pressS);
        }
    }

    private void drawPot(Canvas c, float x, int labelColor) {
        float top = GROUND - POT_H + 8f;
        fill.setColor(POT);
        path.reset();
        path.moveTo(x - 30f, top);
        path.lineTo(x + 30f, top);
        path.lineTo(x + 23f, GROUND + 10f);
        path.lineTo(x - 23f, GROUND + 10f);
        path.close();
        c.drawPath(path, fill);
        fill.setColor(POT_RIM);
        r.set(x - 34f, top - 8f, x + 34f, top + 4f);
        c.drawRoundRect(r, 4f, 4f, fill);
        fill.setColor(labelColor);
        c.drawCircle(x, top + 20f, 5f, fill);
    }

    private void drawPlant(Canvas c, Plant p, long now, float sway, float press) {
        Scene.Job j = p.job;
        String ln = lane(j);
        int agent = agentColor(j.agent, pal);
        float x = p.x;
        float base = GROUND - POT_H;
        float hgt = 40f + 190f * Math.max(0.05f, p.grow.value);
        if ("seen".equals(ln)) {
            hgt *= 0.62f;
        }
        boolean wilt = "fail".equals(ln);
        boolean droop = "wait".equals(ln);
        float lean = sway + (droop ? 26f : 0f) + (wilt ? -14f : 0f);
        float tipX = x + lean;
        float tipY = base - hgt + (droop ? 18f : 0f);
        // Stem
        path.reset();
        path.moveTo(x, base);
        path.quadTo(x + lean * 0.2f, base - hgt * 0.55f, tipX, tipY);
        stroke.setStrokeWidth(5f);
        stroke.setColor(wilt ? WILT : LEAF_DARK);
        c.drawPath(path, stroke);
        // Leaves along the stem: one pair per step done (or by height)
        int pairs = j.stepTotal > 0 ? Math.max(1, Math.min(6, j.stepDone)) : Math.max(1, Math.round(hgt / 48f));
        if ("fresh".equals(ln) || "seen".equals(ln)) {
            pairs = Math.max(pairs, 2);
        }
        for (int i = 0; i < pairs; i++) {
            float t = (i + 1f) / (pairs + 1.5f);
            float lx = x + lean * 0.2f * t * 2f * (1f - t) + (tipX - x) * t * t;
            float ly = base - (base - tipY) * t;
            float side = i % 2 == 0 ? 1f : -1f;
            c.save();
            c.translate(lx, ly);
            c.rotate(side * (wilt ? 70f : 48f) + sway * 0.8f);
            fill.setColor(wilt ? WILT : i % 2 == 0 ? LEAF : LEAF_DARK);
            r.set(0f, -7f, 30f * (wilt ? 0.8f : 1f), 7f);
            c.drawOval(r, fill);
            c.restore();
        }
        // Head
        if ("fresh".equals(ln) || "seen".equals(ln)) {
            float size = "fresh".equals(ln) ? 22f : 14f;
            float open = p.burstAt >= 0L ? Math.max(0f, 1f - (now - p.burstAt) / 300f) : 1f;
            float sc = (1f + press + Math.max(0f, p.bounce.value) * 0.2f) * (0.3f + 0.7f * open);
            fill.setColor(Motion.mix(agent, 0xFFFFFFFF, 0.25f));
            for (int i = 0; i < 6; i++) {
                double a = Math.PI * 2 * i / 6 + sway * 0.02;
                c.drawCircle(tipX + (float) Math.cos(a) * size * 0.8f * sc, tipY + (float) Math.sin(a) * size * 0.8f * sc, size * 0.62f * sc, fill);
            }
            fill.setColor(0xFFFFD166);
            c.drawCircle(tipX, tipY, size * 0.5f * sc, fill);
        } else if (wilt) {
            fill.setColor(0xFF8A6A4A);
            c.drawCircle(tipX, tipY + 4f, 9f, fill);
        } else {
            // Bud
            fill.setColor(droop ? Motion.mix(agent, 0xFF7A8A6A, 0.4f) : Motion.mix(agent, LEAF, 0.5f));
            r.set(tipX - 9f, tipY - 16f, tipX + 9f, tipY + 6f);
            c.drawOval(r, fill);
            fill.setColor(LEAF_DARK);
            r.set(tipX - 10f, tipY - 2f, tipX + 10f, tipY + 8f);
            c.drawOval(r, fill);
        }
    }

    /** Pots, name stakes and state words: they never sway, so they live in the still layer. */
    private void paintPotsAndLabels(Canvas c) {
        if (row.isEmpty()) {
            setText(17f, MEDIUM, Motion.withAlpha(k[4], 0.6f));
            drawTextCentered(c, "空花盆在等新任务发芽", 400f, GROUND - 30f, 400f);
            drawPot(c, 400f, 0xFF9AA3B2);
            return;
        }
        for (Plant p : row) {
            Scene.Job j = p.job;
            String ln = lane(j);
            float x = p.x;
            drawPot(c, x, agentColor(j.agent, pal));
            setText(12f, BOLD, k[4]);
            String name = j.agent == null ? "" : j.agent;
            drawTextCentered(c, name.length() > 9 ? name.substring(0, 9) : name, x, GROUND + 34f, 110f);
            setText(11f, MEDIUM, Motion.withAlpha(k[4], 0.65f));
            drawTextCentered(c, fit(j.ws == null ? "" : j.ws, 110f), x, GROUND + 52f, 110f);
            if ("fail".equals(ln)) {
                setText(11f, BOLD, RED);
                drawTextCentered(c, "枯萎了 · 点我", x, GROUND + 70f, 110f);
            } else if ("wait".equals(ln)) {
                setText(11f, BOLD, 0xFFB06A00);
                drawTextCentered(c, "口渴 · 等你确认", x, GROUND + 70f, 110f);
            } else if ("fresh".equals(ln)) {
                setText(11f, BOLD, GREEN);
                drawTextCentered(c, "开花了 · 点花收下", x, GROUND + 70f, 110f);
            }
        }
    }

    /** Water drops over thirsty plants, a butterfly on a new bloom, fireflies at night. */
    private void drawLive(Canvas c, long now) {
        for (Plant p : row) {
            String ln = lane(p.job);
            float hgt = 40f + 190f * Math.max(0.05f, p.grow.value);
            float tipY = GROUND - POT_H - hgt;
            if ("wait".equals(ln)) {
                float b = (float) Math.sin(now / 300.0) * 4f;
                float dx = p.x + 30f, dy = tipY - 4f + b;
                fill.setColor(AMBER);
                path.reset();
                path.moveTo(dx, dy - 16f);
                path.quadTo(dx + 10f, dy - 2f, dx + 8f, dy + 4f);
                path.quadTo(dx, dy + 12f, dx - 8f, dy + 4f);
                path.quadTo(dx - 10f, dy - 2f, dx, dy - 16f);
                c.drawPath(path, fill);
                setText(12f, BOLD, 0xFFFFFFFF);
                drawTextCentered(c, "!", dx, dy + 5f, 12f);
            } else if ("fresh".equals(ln)) {
                // A butterfly circling the bloom.
                double a = now / 900.0 + p.x;
                float bx = p.x + (float) Math.cos(a) * 46f;
                float by = tipY + (float) Math.sin(a * 1.6) * 22f - 10f;
                float flap = Math.abs((float) Math.sin(now / 90.0));
                fill.setColor(0xFFFF8FB1);
                r.set(bx - 12f * flap, by - 9f, bx, by + 3f);
                c.drawOval(r, fill);
                r.set(bx, by - 9f, bx + 12f * flap, by + 3f);
                c.drawOval(r, fill);
                fill.setColor(0xFF3A2E3E);
                c.drawRect(bx - 1.2f, by - 8f, bx + 1.2f, by + 5f, fill);
            }
        }
        if (night) {
            for (int i = 0; i < 7; i++) {
                double a = now / (1400.0 + i * 170) + i * 1.7;
                float fx = 60f + i * 105f + (float) Math.cos(a) * 30f;
                float fy = 200f + (i % 3) * 50f + (float) Math.sin(a * 1.3) * 24f;
                float glow = 0.5f + 0.5f * (float) Math.sin(now / 400.0 + i);
                fill.setColor(Motion.withAlpha(0xFFE8FF8A, 0.25f * glow));
                c.drawCircle(fx, fy, 7f, fill);
                fill.setColor(Motion.withAlpha(0xFFF4FFB0, 0.9f * glow));
                c.drawCircle(fx, fy, 2.2f, fill);
            }
        }
    }

    // ---- touch ------------------------------------------------------------------------------

    private Plant plantAt(float vx, float vy) {
        Plant best = null;
        float bd = 70f;
        for (Plant p : row) {
            float d = Math.abs(vx - p.x);
            if (d < bd && vy > 90f && vy < GROUND + 80f) {
                bd = d;
                best = p;
            }
        }
        return best;
    }

    @Override
    void onPress(float vx, float vy) {
        if (sheet.press(vx, vy)) {
            invalidate();
            return;
        }
        pressed = plantAt(vx, vy);
        invalidate();
    }

    @Override
    void onPressEnd() {
        sheet.pressEnd();
        if (pressed != null) {
            pressed.bounce.velocity = 4f;
        }
        pressed = null;
        invalidate();
    }

    @Override
    boolean onTap(float vx, float vy) {
        if (sheet.tap(vx, vy)) {
            invalidate();
            return true;
        }
        Plant p = plantAt(vx, vy);
        if (p != null) {
            Scene.Job j = p.job;
            if ("fresh".equals(lane(j)) && host != null) {
                // Petals fly: 收下.
                float hgt = 40f + 190f * p.grow.value;
                int col = Motion.mix(agentColor(j.agent, pal), 0xFFFFFFFF, 0.25f);
                confetti.burst(p.x, GROUND - POT_H - hgt, 22, 40f, new int[]{col, 0xFFFFD166, col, 0xFFFF8FB1}, GROUND);
                p.burstAt = SystemClock.uptimeMillis();
                sfx(Sfx.SPARKLE, 1.15f);
                host.sendAction("ack:" + j.state + ":" + j.upd + ":" + j.id);
                acked.put(j.id, j.upd);
                invalidate();
                return true;
            }
            sheet.show(scene, j.id);
            return true;
        }
        if (cansBox.contains(vx, vy) && host != null) {
            sfx(Sfx.BOOP, 1f);
            host.sendAction("local:page:quota");
            return true;
        }
        // A breeze on demand (the tap still opens the control dock as everywhere).
        gustAt = SystemClock.uptimeMillis();
        invalidate();
        return false;
    }

    @Override
    boolean onHold(float vx, float vy) {
        return sheet.isOpen();
    }

    @Override
    boolean onDragStart(float vx, float vy, float dx, float dy) {
        return sheet.isOpen();
    }

    @Override
    public void sheetAction(String action) {
        if (action != null && action.startsWith("ack:")) {
            String[] parts = action.split(":", 4);
            if (parts.length == 4) {
                try {
                    acked.put(parts[3], Long.parseLong(parts[2]));
                } catch (NumberFormatException ignored) {
                    // keep it
                }
            }
        }
        if (host != null) {
            host.sendAction(action);
        }
        invalidate();
    }

    @Override
    public void sheetSound(String kind, float pitch) {
        sfx(kind, pitch);
    }

    @Override
    public void sheetInvalidate() {
        invalidate();
    }
}
