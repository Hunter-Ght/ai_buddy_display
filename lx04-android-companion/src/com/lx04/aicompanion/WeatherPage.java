package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.Typeface;

import java.util.ArrayList;
import java.util.List;

/**
 * 天气: the whole desk as a weather report, readable from across the room.
 *
 * <ul>
 *   <li>Sky: clear when nothing runs, cloudy while agents work (one cloud per running job, its
 *       name and progress under it), a storm cloud with lightning when one failed; night skies
 *       with a moon and stars.</li>
 *   <li>The big "temperature" is how many jobs are running (or, when none, how many were done
 *       today); the condition line says who is at work.</li>
 *   <li>Anything waiting for you hangs a yellow 预警 banner, with 允许 / 拒绝 for a request.</li>
 *   <li>Along the bottom: today's activity as an hourly forecast, and quotas like air quality.</li>
 * </ul>
 * Tap a cloud or the banner for details, the strip for the quota page.
 */
final class WeatherPage extends DeckPage {
    private static final Typeface THIN = Typeface.create("sans-serif-thin", Typeface.NORMAL);
    private static final Typeface LIGHT = Typeface.create("sans-serif-light", Typeface.NORMAL);
    private static final RectF FULL = new RectF(0f, 0f, W, H);
    private static final RectF STRIP = new RectF(24f, 352f, 776f, 466f);
    private static final RectF BANNER = new RectF(424f, 24f, 776f, 214f);
    private static final int ID_BACK = 1;
    private static final int ALERT = 0xFFFFC53D;

    private static final int CLEAR = 0;
    private static final int CLOUDY = 1;
    private static final int STORM = 2;

    private final Sprite back;
    private int sky = CLEAR;
    private boolean night;
    private Item alert;
    private Item storm;
    private final List<Item> clouds = new ArrayList<>();
    private final RectF[] cloudBox = {new RectF(), new RectF(), new RectF()};
    private final Motion.Spring bannerIn = new Motion.Spring(0f, 200f, 16f);
    private final Motion.Spring bannerPress = Motion.pressSpring();
    private boolean bannerDown;
    private final Path bolt = new Path();
    private final Path cloud = new Path();
    private final float[] buckets = new float[12];

    WeatherPage(Context context, AssetStore store) {
        super(context, store);
        back = new Sprite(this, "weather-back", ID_BACK, 0);
    }

    @Override
    void skinChanged() {
        back.invalidate();
    }

    // ---- data -------------------------------------------------------------------------------

    @Override
    void layout(boolean animate) {
        alert = null;
        storm = null;
        clouds.clear();
        for (Item it : items) {
            if (alert == null && needsYou(it)) {
                alert = it;
            } else if (storm == null && "fail".equals(it.lane)) {
                storm = it;
            } else if ("run".equals(it.lane) && clouds.size() < 3) {
                clouds.add(it);
            }
        }
        sky = storm != null ? STORM : clouds.isEmpty() ? CLEAR : CLOUDY;
        night = scene != null && scene.isNight(android.os.SystemClock.elapsedRealtime());
        bannerIn.target = alert != null ? 1f : 0f;
        if (!animate) {
            bannerIn.snap(bannerIn.target);
        }
        fillBuckets();
    }

    @Override
    void entered() {
        bannerIn.snap(0f);
        bannerIn.target = alert != null ? 1f : 0f;
    }

    /** Minutes of work in each two-hour slot of today. */
    private void fillBuckets() {
        java.util.Arrays.fill(buckets, 0f);
        if (scene == null) {
            return;
        }
        long day = scene.today.dayStart;
        for (Scene.Segment s : scene.today.segments) {
            for (int b = 0; b < 12; b++) {
                long b0 = day + b * 7200L, b1 = b0 + 7200L;
                long o = Math.min(s.end, b1) - Math.max(s.start, b0);
                if (o > 0) {
                    buckets[b] += o / 60f;
                }
            }
        }
    }

    private String condition() {
        if (scene != null && scene.offline) {
            return "信号中断 · " + scene.offlineNote;
        }
        if (sky == STORM) {
            return "雷阵雨 · " + agentOf(storm) + " 出错了";
        }
        if (sky == CLOUDY) {
            StringBuilder b = new StringBuilder("多云 · ");
            List<String> names = new ArrayList<>();
            for (Item it : clouds) {
                String a = agentOf(it);
                if (!names.contains(a)) {
                    names.add(a);
                }
            }
            for (int i = 0; i < names.size(); i++) {
                b.append(i == 0 ? "" : i == names.size() - 1 ? " 和 " : "、").append(names.get(i));
            }
            return b.append(" 在工作").toString();
        }
        return night ? "晴朗的夜 · 都歇着了" : "晴 · 没有任务在跑";
    }

    // ---- look -------------------------------------------------------------------------------

    private int[] skyColors() {
        if (night) {
            return sky == STORM ? new int[]{0xFF141B2B, 0xFF2B3346} : new int[]{0xFF0C1630, 0xFF22365F};
        }
        switch (sky) {
            case STORM:
                return new int[]{0xFF3C475F, 0xFF6F7C96};
            case CLOUDY:
                return new int[]{0xFF5F88BF, 0xFFB7CCE6};
            default:
                return new int[]{0xFF3F95F2, 0xFFA6D4FF};
        }
    }

    @Override
    int backgroundColor() {
        return skyColors()[0];
    }

    @Override
    boolean drawPage(Canvas c, long now) {
        if (!beginFrame(now)) {
            return false;
        }
        back.draw(c, FULL, backKey(), 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
        boolean fast = bannerIn.step(dt) | bannerPress.step(dt);
        float shift = 150f * Motion.clamp(bannerIn.value, 0f, 1f);
        if (sky == CLEAR) {
            drawSun(c, now, shift);
        }
        if (storm != null) {
            fast |= drawCloud(c, now, storm, 0, shift, true);
        }
        int slot = storm != null ? 1 : 0;
        for (Item it : clouds) {
            if (slot > 2) {
                break;
            }
            drawCloud(c, now, it, slot++, shift, false);
        }
        if (bannerIn.value > 0.01f && alert != null) {
            fast |= drawBanner(c, now);
        } else {
            buttonsLive = false;
        }
        fast |= confetti.draw(c, now);
        fast |= sheet.draw(c, now);
        return fast;
    }

    private void drawSun(Canvas c, long now, float shift) {
        float cx = 640f, cy = 140f + shift * 0.6f, r0 = 44f;
        if (night) {
            fill.setColor(0x33FFFFFF);
            c.drawCircle(cx, cy, r0 + 18f, fill);
            fill.setColor(0xFFF4F1E4);
            c.drawCircle(cx, cy, r0, fill);
            fill.setColor(skyColors()[0]);
            c.drawCircle(cx + 20f, cy - 12f, r0 - 4f, fill); // the crescent
            return;
        }
        float glow = 0.5f + 0.5f * (float) Math.sin(now / 1000.0 * 2 * Math.PI / 6.0);
        fill.setColor(Motion.withAlpha(0xFFFFE9A8, 0.25f + 0.12f * glow));
        c.drawCircle(cx, cy, r0 + 30f + 6f * glow, fill);
        stroke.setStrokeWidth(4f);
        stroke.setColor(0xCCFFE28A);
        float rot = (now % 60000L) / 60000f * 360f;
        c.save();
        c.rotate(rot, cx, cy);
        for (int i = 0; i < 12; i++) {
            c.rotate(30f, cx, cy);
            c.drawLine(cx, cy - r0 - 12f, cx, cy - r0 - 24f, stroke);
        }
        c.restore();
        fill.setColor(0xFFFFD45C);
        c.drawCircle(cx, cy, r0, fill);
    }

    /** One cloud: a job. Returns true while its lightning flashes. */
    private boolean drawCloud(Canvas c, long now, Item it, int slot, float shift, boolean dark) {
        // Three places in the sky; under the 预警 banner they form a lower row.
        float[][] at = {{600f, 92f}, {700f, 196f}, {520f, 214f}};
        float[][] low = {{510f, 256f}, {650f, 262f}, {780f, 256f}};
        float k = Motion.clamp(shift / 150f, 0f, 1f);
        float scale = 1f - 0.28f * k;
        float drift = 12f * (float) Math.sin(now / 1000.0 * 2 * Math.PI / (15.0 + slot * 4.0) + slot);
        float cx = Motion.lerp(at[slot][0], low[slot][0], k) + drift;
        float cy = Motion.lerp(at[slot][1], low[slot][1], k);
        float w = 150f * scale, h = 62f * scale;
        cloudShape(cx, cy, w, h);
        boolean flash = false;
        if (dark) {
            long ph = now % 4200L;
            flash = ph < 120L || (ph > 220L && ph < 300L);
            fill.setColor(flash ? 0xFF9AA4C0 : 0xFF5C6886);
        } else {
            fill.setColor(night ? 0xCCB9C6DE : 0xF2FFFFFF);
        }
        c.drawPath(cloud, fill);
        if (dark && flash) {
            bolt.reset();
            bolt.moveTo(cx - 4f, cy + h * 0.45f);
            bolt.lineTo(cx - 14f, cy + h * 0.45f + 30f);
            bolt.lineTo(cx - 2f, cy + h * 0.45f + 28f);
            bolt.lineTo(cx - 10f, cy + h * 0.45f + 56f);
            bolt.lineTo(cx + 10f, cy + h * 0.45f + 20f);
            bolt.lineTo(cx - 1f, cy + h * 0.45f + 22f);
            bolt.close();
            fill.setColor(0xFFFFE066);
            c.drawPath(bolt, fill);
        }
        // Its label: who, what, how far.
        // The label stays on screen, whatever the cloud's drift.
        float labelW = w + 24f;
        float lx = Math.min(cx - w * 0.48f, W - 20f - labelW), ly = cy + h * 0.5f + 22f;
        cloudBox[Math.min(slot, 2)].set(cx - w / 2f, cy - h / 2f, cx + w / 2f, ly + 30f);
        if (it.job != null) {
            boolean lightInk = night || sky == STORM || dark;
            int ink = lightInk ? 0xFFFFFFFF : 0xFF1E3350;
            setText(13f * Math.max(scale, 0.85f), BOLD, ink);
            c.drawText(fit((dark ? "出错 · " : "") + agentOf(it), labelW), lx, ly, text);
            setText(12f * Math.max(scale, 0.85f), MEDIUM, Motion.withAlpha(ink, 0.8f));
            String line = dark ? headline(it) : doing(it).isEmpty() ? headline(it) : doing(it);
            c.drawText(fit(line, labelW), lx, ly + 17f, text);
            float p = progress(it);
            if (p >= 0f && !dark) {
                fill.setColor(Motion.withAlpha(ink, 0.25f));
                c.drawRoundRect(lx, ly + 25f, lx + w, ly + 28f, 1.5f, 1.5f, fill);
                fill.setColor(ink);
                c.drawRoundRect(lx, ly + 25f, lx + Math.max(4f, w * p), ly + 28f, 1.5f, 1.5f, fill);
            }
        }
        return dark;
    }

    private void cloudShape(float cx, float cy, float w, float h) {
        cloud.reset();
        float b = cy + h / 2f;
        r.set(cx - w / 2f, b - h * 0.55f, cx + w / 2f, b);
        cloud.addRoundRect(r, h * 0.27f, h * 0.27f, Path.Direction.CW);
        cloud.addCircle(cx - w * 0.18f, b - h * 0.55f, h * 0.36f, Path.Direction.CW);
        cloud.addCircle(cx + w * 0.12f, b - h * 0.62f, h * 0.48f, Path.Direction.CW);
    }

    /** The yellow 预警 banner: what waits for you, with 允许 / 拒绝 for a request. */
    private boolean drawBanner(Canvas c, long now) {
        float k = Motion.clamp(bannerIn.value, 0f, 1.2f);
        float s = Motion.pressScale(bannerPress.value);
        int save = c.save();
        c.translate(0f, -30f * (1f - k));
        c.scale(s, s, BANNER.centerX(), BANNER.centerY());
        float a = Motion.clamp(k, 0f, 1f);
        boolean ask = alert.isAsk();
        RectF b = r;
        b.set(BANNER);
        if (!ask) {
            b.bottom = BANNER.top + 128f;
        }
        fill.setColor(Motion.withAlpha(0xFF000000, 0.18f * a));
        c.drawRoundRect(b.left, b.top + 4f, b.right, b.bottom + 6f, 18f, 18f, fill);
        fill.setColor(Motion.withAlpha(0xFFFFF6D6, a));
        c.drawRoundRect(b, 18f, 18f, fill);
        float bottom = b.bottom;
        fill.setColor(Motion.withAlpha(ALERT, a));
        c.drawRoundRect(b.left + 8f, b.top + 16f, b.left + 13f, b.bottom - 16f, 2.5f, 2.5f, fill);
        // The warning triangle breathes.
        float p = 0.5f + 0.5f * (float) Math.sin(now / 320.0);
        float tx = b.left + 34f, ty = b.top + 34f;
        bolt.reset();
        bolt.moveTo(tx, ty - 13f);
        bolt.lineTo(tx + 14f, ty + 11f);
        bolt.lineTo(tx - 14f, ty + 11f);
        bolt.close();
        fill.setColor(Motion.withAlpha(0xFFF0A300, a * (0.75f + 0.25f * p)));
        c.drawPath(bolt, fill);
        setText(15f, BOLD, Motion.withAlpha(0xFF3A2A00, a));
        c.drawText("!", tx - 2.5f, ty + 8f, text);
        setText(15f, BOLD, Motion.withAlpha(0xFF8A5A00, a));
        c.drawText(fit("黄色预警 · " + who(alert), b.width() - 80f), b.left + 58f, b.top + 32f, text);
        setText(12f, MEDIUM, Motion.withAlpha(0xFF8A6A2A, a));
        c.drawText(fit(meta(alert), b.width() - 80f), b.left + 58f, b.top + 50f, text);
        setText(20f, BOLD, Motion.withAlpha(0xFF2B2205, a));
        lines.clear();
        wrapWords(text, headline(alert), b.width() - 44f, 2, lines);
        float y = b.top + 84f;
        for (String l : lines) {
            c.drawText(l, b.left + 22f, y, text);
            y += 26f;
        }
        c.restoreToCount(save);
        if (ask) {
            placeButtons(BANNER.left + 22f, BANNER.right - 22f, bottom - 16f, 46f);
            float yOff = -30f * (1f - k);
            c.save();
            c.translate(0f, yOff);
            boolean moving = drawButtons(c, alert, a, now);
            c.restore();
            return moving || k < 0.99f;
        }
        buttonsLive = false;
        return k < 0.99f;
    }

    // ---- static: sky, readout, hourly strip, quotas -----------------------------------------

    private long backKey() {
        long h = Sprite.mix(97L, (float) lastMinute);
        h = Sprite.mix(h, (float) sky);
        h = Sprite.mix(h, night ? 1f : 0f);
        h = Sprite.mix(h, (float) clouds.size());
        h = Sprite.mix(h, condition());
        h = Sprite.mix(h, (float) countLane("wait") + countLane("ask"));
        h = Sprite.mix(h, (float) countLane("fail"));
        h = Sprite.mix(h, scene == null ? 0f : scene.today.done);
        for (float v : buckets) {
            h = Sprite.mix(h, v);
        }
        return quotaKey(h);
    }

    @Override
    void paintOther(Canvas c, int id) {
        if (id == ID_BACK) {
            paintBack(c);
        }
    }

    private void paintBack(Canvas c) {
        int[] sk = skyColors();
        fill.setShader(new LinearGradient(0f, 0f, 0f, H, sk[0], sk[1], Shader.TileMode.CLAMP));
        c.drawRect(FULL, fill);
        fill.setShader(null);
        if (night) {
            java.util.Random rnd = new java.util.Random(11);
            for (int i = 0; i < 46; i++) {
                float x = rnd.nextFloat() * W, y = rnd.nextFloat() * 320f;
                fill.setColor(Motion.withAlpha(0xFFFFFFFF, 0.25f + rnd.nextFloat() * 0.5f));
                c.drawCircle(x, y, 0.8f + rnd.nextFloat() * 1.2f, fill);
            }
        }
        if (scene == null) {
            return;
        }
        long now = nowSec();
        int white = 0xFFFFFFFF;
        java.util.Calendar cal = java.util.Calendar.getInstance();
        cal.setTimeInMillis(now * 1000L);
        String[] wk = {"周日", "周一", "周二", "周三", "周四", "周五", "周六"};
        setText(16f, MEDIUM, Motion.withAlpha(white, 0.85f));
        c.drawText("AI 天气 · " + (cal.get(java.util.Calendar.MONTH) + 1) + "月" + cal.get(java.util.Calendar.DAY_OF_MONTH)
                + "日 " + wk[cal.get(java.util.Calendar.DAY_OF_WEEK) - 1] + " · " + hhmm(now), 40f, 52f, text);
        // The "temperature".
        int running = countLane("run");
        String big = String.valueOf(running > 0 ? running : scene.today.done);
        setText(132f, THIN, white);
        c.drawText(big, 32f, 186f, text);
        float bw = text.measureText(big);
        setText(20f, LIGHT, Motion.withAlpha(white, 0.9f));
        c.drawText(running > 0 ? "个任务在跑" : "件今日完成", 40f + bw, 96f, text);
        setText(24f, MEDIUM, white);
        c.drawText(fit(condition(), 380f), 40f, 232f, text);
        setText(16f, MEDIUM, Motion.withAlpha(white, 0.78f));
        int waits = countLane("wait") + countLane("ask");
        c.drawText("等你 " + waits + " · 出错 " + countLane("fail") + " · 今日完成 " + scene.today.done, 40f, 262f, text);

        // Hourly forecast and air quality, on frosted glass.
        fill.setColor(night || sky == STORM ? 0x33FFFFFF : 0x3DFFFFFF);
        c.drawRoundRect(STRIP, 18f, 18f, fill);
        setText(12f, MEDIUM, Motion.withAlpha(white, 0.8f));
        c.drawText("今日逐时", STRIP.left + 18f, STRIP.top + 24f, text);
        float x0 = STRIP.left + 18f, colW = 38f;
        float max = 30f;
        for (float v : buckets) {
            max = Math.max(max, v);
        }
        int nowSlot = (int) Math.max(0, Math.min(11, (now - scene.today.dayStart) / 7200L));
        for (int b = 0; b < 12; b++) {
            float cx = x0 + colW * b + colW / 2f;
            float v = buckets[b] / max;
            float bar = 6f + 38f * v;
            boolean cur = b == nowSlot;
            fill.setColor(Motion.withAlpha(white, b > nowSlot ? 0.18f : cur ? 1f : 0.35f + 0.5f * v));
            c.drawRoundRect(cx - 5f, STRIP.top + 80f - bar, cx + 5f, STRIP.top + 80f, 5f, 5f, fill);
            if (b % 3 == 0 || cur) {
                setText(11f, cur ? BOLD : MEDIUM, Motion.withAlpha(white, cur ? 1f : 0.7f));
                drawTextCentered(c, cur ? "现在" : (b * 2) + "时", cx, STRIP.top + 100f, colW + 10f);
            }
        }
        float qx = x0 + colW * 12 + 26f, qw = STRIP.right - 18f - qx;
        fill.setColor(0x40FFFFFF);
        c.drawRect(qx - 14f, STRIP.top + 16f, qx - 13f, STRIP.bottom - 16f, fill);
        List<Q> qs = quotaList(3);
        if (qs.isEmpty()) {
            setText(13f, MEDIUM, Motion.withAlpha(white, 0.7f));
            c.drawText(scene.offline ? "连上电脑后显示额度" : "暂无额度数据", qx, STRIP.centerY() + 5f, text);
            return;
        }
        float qy = STRIP.top + 30f;
        for (Q q : qs) {
            setText(12f, MEDIUM, Motion.withAlpha(white, 0.85f));
            c.drawText(fit(q.name, qw - 60f), qx, qy, text);
            setText(13f, BOLD, q.pct <= 20f ? 0xFFFFB4A8 : white);
            drawTextRight(c, Math.round(q.pct) + "%", qx + qw, qy, 56f);
            fill.setColor(0x40FFFFFF);
            c.drawRoundRect(qx, qy + 6f, qx + qw, qy + 9f, 1.5f, 1.5f, fill);
            fill.setColor(q.pct <= 20f ? 0xFFFF8A7A : white);
            c.drawRoundRect(qx, qy + 6f, qx + Math.max(3f, qw * Math.min(1f, q.pct / 100f)), qy + 9f, 1.5f, 1.5f, fill);
            qy += 32f;
        }
    }

    @Override
    void paintContent(Canvas c, Item it, int v, float w, float h) {
        // No tiles on this page: clouds and the banner draw live.
    }

    // ---- touch ------------------------------------------------------------------------------

    private boolean onBanner(float vx, float vy) {
        return alert != null && bannerIn.value > 0.5f && BANNER.contains(vx, vy);
    }

    @Override
    void onPress(float vx, float vy) {
        if (sheet.press(vx, vy) || buttonsPress(vx, vy)) {
            invalidate();
            return;
        }
        if (onBanner(vx, vy)) {
            bannerDown = true;
            Motion.pressDown(bannerPress);
        }
        invalidate();
    }

    @Override
    void pressEnded() {
        if (bannerDown) {
            bannerDown = false;
            Motion.pressUp(bannerPress);
        }
    }

    @Override
    boolean onTap(float vx, float vy) {
        if (sheet.tap(vx, vy)) {
            invalidate();
            return true;
        }
        if (buttonsTap(vx, vy)) {
            return true;
        }
        if (onBanner(vx, vy)) {
            if (!openSheet(alert)) {
                sfx(Sfx.BOOP, 1f);
            }
            return true;
        }
        int slot = storm != null ? 1 : 0;
        if (storm != null && cloudBox[0].contains(vx, vy)) {
            if ("fail".equals(storm.lane)) {
                ack(storm, cloudBox[0].centerX(), cloudBox[0].centerY());
            }
            return true;
        }
        for (Item it : clouds) {
            if (slot > 2) {
                break;
            }
            if (cloudBox[slot].contains(vx, vy)) {
                if (!openSheet(it)) {
                    sfx(Sfx.BOOP, 1f);
                }
                return true;
            }
            slot++;
        }
        if (STRIP.contains(vx, vy) && host != null) {
            sfx(Sfx.BOOP, 1f);
            host.sendAction("local:page:quota");
            return true;
        }
        return false;
    }
}
