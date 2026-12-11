package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RadialGradient;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.Typeface;
import android.os.SystemClock;

import java.util.ArrayList;
import java.util.List;

/**
 * 驾驶舱: the speaker as an instrument panel you can operate.
 *
 * <ul>
 *   <li>quotas are analog gauges whose needles swing on springs (they run a self-test sweep
 *       when you arrive; tap one and it twitches);</li>
 *   <li>every agent has an indicator lamp: amber blinking = waits for you, red = failed,
 *       green = running, cyan = just finished; tap a lamp for details;</li>
 *   <li>real controls: a toggle for sound and a knob for volume (both change the Mac's
 *       settings), and a big red 全部收下 button under a flip-up safety cover.</li>
 * </ul>
 *
 * <p>The panel, gauge faces and housings are one GPU sprite; needles, lamps and controls are
 * a handful of live shapes. With nothing blinking the page redraws twice a second.
 */
final class CockpitPage extends ScenePage implements Sprite.Painter, JobSheet.Host {
    private static final int PANEL = 0xFF16191F;
    private static final int PANEL_HI = 0xFF20242C;
    private static final int BEZEL = 0xFF2C313B;
    private static final int FACE = 0xFF0C0E12;
    private static final int TICK = 0xFFC9D1DC;
    private static final int LABEL = 0xFF8A94A6;
    private static final int AMBER = 0xFFFFB020;
    private static final int RED = 0xFFFF4D4F;
    private static final int GREEN = 0xFF3DDC84;
    private static final int CYAN = 0xFF4CC9F0;
    private static final int OFF = 0xFF2A2F38;
    private static final Typeface MONO = Typeface.create(Typeface.MONOSPACE, Typeface.BOLD);

    private static final float GY = 180f;
    private static final float GR = 92f;
    private static final float SWEEP = 270f;
    private static final float START = 135f; // degrees, canvas convention (0 = 3 o'clock)
    private static final int LAMPS = 5;

    private final Sprite panel;
    private final JobSheet sheet;
    private final RectF r = new RectF();
    private final Path path = new Path();
    private final Paint glow = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final java.util.Map<Integer, RadialGradient> glows = new java.util.HashMap<>();

    private final float[] gaugeX = new float[3];
    private int gauges;
    private final Motion.Spring[] needle = {
            new Motion.Spring(0f, 70f, 9f), new Motion.Spring(0f, 70f, 9f), new Motion.Spring(0f, 70f, 9f)};
    private final List<Scene.Job> lamps = new ArrayList<>();
    private final RectF[] lampBox = new RectF[LAMPS];

    // Controls
    private final RectF switchBox = new RectF(500f, 330f, 570f, 450f);
    private final RectF knobBox = new RectF(590f, 334f, 680f, 424f);
    private final RectF buttonBox = new RectF(698f, 336f, 784f, 422f);
    private final Motion.Spring lever = new Motion.Spring(1f, 500f, 22f);
    private final Motion.Spring cover = new Motion.Spring(0f, 260f, 18f);
    private final Motion.Spring push = Motion.pressSpring();
    private final Motion.Spring knob = new Motion.Spring(0.75f, 300f, 26f);
    private boolean soundOn = true;
    private boolean turning;
    private float turnStartAngle;
    private float turnStartValue;
    private long coverOpenedAt;
    private long lastStep;
    private long lastMinute = -1L;
    private long localControlAt;
    private boolean anyBlink;

    CockpitPage(Context context, AssetStore store) {
        super(context, store);
        panel = new Sprite(this, "cockpit", 1, 0);
        sheet = new JobSheet(this, this);
        sheet.setColors(0xFF18202C, 0xFF8A95A6, 0xFFFFFFFF, 0xFFEEF1F6, AMBER);
        for (int i = 0; i < LAMPS; i++) {
            float x = 34f + i * 88f;
            lampBox[i] = new RectF(x, 320f, x + 76f, 456f);
        }
    }

    @Override
    int backgroundColor() {
        return PANEL;
    }

    // ---- data -------------------------------------------------------------------------------

    private static float pct(Scene.Quota q) {
        Scene.Window w = q.primary != null ? q.primary : q.secondary;
        return w == null ? 0f : Math.max(0f, Math.min(100f, w.pct));
    }

    @Override
    void onBind(Scene s, boolean animate) {
        gauges = Math.min(3, s.quotas.size());
        for (int i = 0; i < gauges; i++) {
            gaugeX[i] = gauges == 1 ? 400f : gauges == 2 ? 260f + i * 280f : 140f + i * 260f;
            needle[i].target = pct(s.quotas.get(i)) / 100f;
            if (!animate) {
                needle[i].snap(needle[i].target);
            }
        }
        lamps.clear();
        anyBlink = false;
        for (Scene.Job j : FlapPage.ordered(s.jobs)) {
            if (lamps.size() < LAMPS) {
                lamps.add(j);
                anyBlink |= "wait".equals(j.lane) || "fail".equals(j.lane);
            }
        }
        // Follow the Mac's settings unless we just changed them here.
        if (SystemClock.uptimeMillis() - localControlAt > 4000L) {
            soundOn = s.prefs.sound;
            lever.target = soundOn ? 1f : 0f;
            if (!turning) {
                knob.target = s.prefs.volume / 100f;
            }
            if (!animate) {
                lever.snap(lever.target);
                knob.snap(knob.target);
            }
        }
        sheet.rebind(s);
        invalidate();
    }

    @Override
    void onEnter() {
        super.onEnter();
        // Instrument self-test: needles sweep to the top, then settle on the real value.
        for (int i = 0; i < gauges; i++) {
            needle[i].value = 0f;
            needle[i].velocity = 2.6f + i * 0.25f;
        }
        invalidate();
    }

    // ---- drawing ----------------------------------------------------------------------------

    @Override
    long idleFrameMs() {
        return anyBlink ? 100L : 500L;
    }

    @Override
    boolean drawPage(Canvas c, long now) {
        if (scene == null) {
            return false;
        }
        long minute = scene.nowSec(SystemClock.elapsedRealtime()) / 60L;
        if (minute != lastMinute) {
            lastMinute = minute;
        }
        float dt = lastStep == 0L ? 0.016f : Math.min(0.05f, (now - lastStep) / 1000f);
        lastStep = now;
        boolean moving = false;
        for (int i = 0; i < gauges; i++) {
            moving |= needle[i].step(dt);
        }
        moving |= lever.step(dt) | cover.step(dt) | push.step(dt) | knob.step(dt);
        if (cover.target > 0f && now - coverOpenedAt > 4000L) {
            cover.target = 0f; // the safety cover closes by itself
            sfx(Sfx.TICK, 0.7f);
            moving = true;
        }

        panel.draw(c, FULL, panelKey(minute), 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
        for (int i = 0; i < gauges; i++) {
            drawNeedle(c, i);
        }
        drawLamps(c, now);
        drawSwitch(c);
        drawKnob(c);
        drawButton(c);
        drawClockColon(c, now);
        moving |= sheet.draw(c, now);
        return moving;
    }

    private static final RectF FULL = new RectF(0f, 0f, W, H);

    private long panelKey(long minute) {
        long h = Sprite.mix(17L, (float) minute);
        h = Sprite.mix(h, (float) gauges);
        for (int i = 0; i < gauges; i++) {
            Scene.Quota q = scene.quotas.get(i);
            h = Sprite.mix(h, q.name);
            h = Sprite.mix(h, Math.round(pct(q)));
        }
        for (Scene.Job j : lamps) {
            h = Sprite.mix(h, j.id + j.lane + j.agent);
        }
        h = Sprite.mix(h, (float) scene.today.done);
        return h;
    }

    @Override
    public void paint(Canvas c, int id) {
        // Brushed panel
        fill.setShader(new LinearGradient(0f, 0f, 0f, H, PANEL_HI, PANEL, Shader.TileMode.CLAMP));
        c.drawRect(0f, 0f, W, H, fill);
        fill.setShader(null);
        // Screws
        fill.setColor(BEZEL);
        float[][] screws = {{12, 12}, {788, 12}, {12, 468}, {788, 468}};
        for (float[] sc : screws) {
            c.drawCircle(sc[0], sc[1], 5f, fill);
        }
        // Header
        setText(13f, BOLD, AMBER);
        text.setLetterSpacing(0.25f);
        c.drawText("驾驶舱 · COCKPIT", 26f, 36f, text);
        text.setLetterSpacing(0f);
        setText(13f, MEDIUM, LABEL);
        drawTextRight(c, "今日完成 " + scene.today.done + " 件", 774f, 36f, 200f);
        // Digital clock window
        r.set(340f, 12f, 460f, 50f);
        fill.setColor(FACE);
        c.drawRoundRect(r, 8f, 8f, fill);
        setText(28f, MONO, GREEN);
        String t = hhmm(scene.nowSec(SystemClock.elapsedRealtime()));
        drawTextCentered(c, t.replace(':', ' '), 400f, 42f, 120f);

        // Gauges
        if (gauges == 0) {
            setText(16f, MEDIUM, LABEL);
            drawTextCentered(c, scene.offline ? "没连上电脑 · 仪表待机" : "没有额度数据", 400f, GY + 6f, 400f);
        }
        for (int i = 0; i < gauges; i++) {
            paintGauge(c, i);
        }
        // Lower panels
        r.set(18f, 300f, 476f, 468f);
        fill.setColor(FACE);
        c.drawRoundRect(r, 14f, 14f, fill);
        r.set(486f, 300f, 782f, 468f);
        c.drawRoundRect(r, 14f, 14f, fill);
        setText(11f, BOLD, LABEL);
        text.setLetterSpacing(0.2f);
        c.drawText("AGENTS", 30f, 316f, text);
        c.drawText("CONTROLS", 498f, 316f, text);
        text.setLetterSpacing(0f);
        for (int i = 0; i < LAMPS; i++) {
            RectF b = lampBox[i];
            float cx = b.centerX(), cy = b.top + 40f;
            fill.setColor(BEZEL);
            c.drawCircle(cx, cy, 26f, fill);
            fill.setColor(OFF);
            c.drawCircle(cx, cy, 20f, fill);
            if (i < lamps.size()) {
                Scene.Job j = lamps.get(i);
                setText(12f, BOLD, TICK);
                String a = j.agent == null ? "" : j.agent;
                drawTextCentered(c, a.length() > 8 ? a.substring(0, 8) : a, cx, b.top + 88f, 84f);
                setText(11f, MEDIUM, lampColor(j.lane));
                drawTextCentered(c, lampWord(j), cx, b.top + 106f, 84f);
            } else {
                setText(11f, MEDIUM, 0xFF4A5160);
                drawTextCentered(c, "—", cx, b.top + 88f, 84f);
            }
        }
        // Control labels
        setText(11f, BOLD, LABEL);
        drawTextCentered(c, "声音", switchBox.centerX(), 462f, 70f);
        drawTextCentered(c, "音量", knobBox.centerX(), 462f, 90f);
        drawTextCentered(c, "全部收下", buttonBox.centerX(), 462f, 90f);
        // Knob ticks
        stroke.setStrokeWidth(2f);
        stroke.setColor(0xFF4A5160);
        for (int i = 0; i <= 10; i++) {
            double a = Math.toRadians(START + SWEEP * i / 10f);
            float cx = knobBox.centerX(), cy = knobBox.centerY();
            c.drawLine(cx + (float) Math.cos(a) * 40f, cy + (float) Math.sin(a) * 40f,
                    cx + (float) Math.cos(a) * 46f, cy + (float) Math.sin(a) * 46f, stroke);
        }
    }

    private void paintGauge(Canvas c, int i) {
        float cx = gaugeX[i];
        Scene.Quota q = scene.quotas.get(i);
        fill.setColor(BEZEL);
        c.drawCircle(cx, GY, GR + 10f, fill);
        fill.setShader(new RadialGradient(cx, GY - 30f, GR * 1.3f, 0xFF1A1E26, FACE, Shader.TileMode.CLAMP));
        c.drawCircle(cx, GY, GR, fill);
        fill.setShader(null);
        // Zones: red 0–10 %, amber 10–30 %, green above.
        r.set(cx - GR + 12f, GY - GR + 12f, cx + GR - 12f, GY + GR - 12f);
        stroke.setStrokeCap(Paint.Cap.BUTT);
        stroke.setStrokeWidth(8f);
        stroke.setColor(Motion.withAlpha(RED, 0.85f));
        c.drawArc(r, START, SWEEP * 0.10f, false, stroke);
        stroke.setColor(Motion.withAlpha(AMBER, 0.85f));
        c.drawArc(r, START + SWEEP * 0.10f, SWEEP * 0.20f, false, stroke);
        stroke.setColor(Motion.withAlpha(GREEN, 0.55f));
        c.drawArc(r, START + SWEEP * 0.30f, SWEEP * 0.70f, false, stroke);
        stroke.setStrokeCap(Paint.Cap.ROUND);
        // Ticks and numbers
        for (int t = 0; t <= 20; t++) {
            double a = Math.toRadians(START + SWEEP * t / 20f);
            boolean major = t % 5 == 0;
            float r1 = GR - 24f, r2 = major ? GR - 38f : GR - 31f;
            stroke.setStrokeWidth(major ? 3f : 1.5f);
            stroke.setColor(TICK);
            c.drawLine(cx + (float) Math.cos(a) * r1, GY + (float) Math.sin(a) * r1,
                    cx + (float) Math.cos(a) * r2, GY + (float) Math.sin(a) * r2, stroke);
            if (major) {
                setText(11f, MEDIUM, LABEL);
                float rn = GR - 50f;
                drawTextCentered(c, String.valueOf(t * 5), cx + (float) Math.cos(a) * rn, GY + (float) Math.sin(a) * rn + 4f, 30f);
            }
        }
        setText(13f, BOLD, TICK);
        drawTextCentered(c, fit(q.name, 110f), cx, GY + 56f, 110f);
        float p = pct(q);
        setText(20f, MONO, p <= 10f ? RED : p <= 30f ? AMBER : GREEN);
        drawTextCentered(c, Math.round(p) + "%", cx, GY + 80f, 90f);
    }

    private void drawNeedle(Canvas c, int i) {
        float cx = gaugeX[i];
        float v = Math.max(-0.03f, Math.min(1.05f, needle[i].value));
        double a = Math.toRadians(START + SWEEP * v);
        float len = GR - 22f;
        stroke.setStrokeWidth(4f);
        stroke.setColor(0xFFFF6A3D);
        c.drawLine(cx - (float) Math.cos(a) * 14f, GY - (float) Math.sin(a) * 14f,
                cx + (float) Math.cos(a) * len, GY + (float) Math.sin(a) * len, stroke);
        fill.setColor(BEZEL);
        c.drawCircle(cx, GY, 10f, fill);
        fill.setColor(0xFFFF6A3D);
        c.drawCircle(cx, GY, 4f, fill);
    }

    private void drawLamps(Canvas c, long now) {
        for (int i = 0; i < lamps.size(); i++) {
            Scene.Job j = lamps.get(i);
            RectF b = lampBox[i];
            float cx = b.centerX(), cy = b.top + 40f;
            int col = lampColor(j.lane);
            float on;
            switch (j.lane) {
                case "wait":
                    on = (now % 1000L) < 600L ? 1f : 0.15f;
                    break;
                case "fail":
                    on = (now % 500L) < 300L ? 1f : 0.2f;
                    break;
                case "seen":
                    on = 0.25f;
                    break;
                default:
                    on = 1f;
            }
            // Glow: a cached radial gradient around the origin, moved and faded per lamp.
            RadialGradient g = glows.get(col);
            if (g == null) {
                g = new RadialGradient(0f, 0f, 34f, Motion.withAlpha(col, 0.45f), 0, Shader.TileMode.CLAMP);
                glows.put(col, g);
            }
            glow.setShader(g);
            glow.setAlpha(Math.round(255 * on));
            c.save();
            c.translate(cx, cy);
            c.drawCircle(0f, 0f, 34f, glow);
            c.restore();
            fill.setColor(Motion.mix(OFF, col, on));
            c.drawCircle(cx, cy, 20f, fill);
            fill.setColor(Motion.withAlpha(0xFFFFFFFF, 0.35f * on));
            c.drawCircle(cx - 6f, cy - 7f, 6f, fill);
        }
    }

    private void drawSwitch(Canvas c) {
        float cx = switchBox.centerX();
        float top = switchBox.top + 12f, bottom = switchBox.bottom - 26f;
        r.set(cx - 20f, top, cx + 20f, bottom);
        fill.setColor(BEZEL);
        c.drawRoundRect(r, 20f, 20f, fill);
        float v = lever.value;
        float ky = bottom - 20f - (bottom - top - 40f) * v;
        fill.setColor(Motion.mix(0xFF59606E, GREEN, v));
        c.drawCircle(cx, ky, 17f, fill);
        fill.setColor(Motion.withAlpha(0xFFFFFFFF, 0.3f));
        c.drawCircle(cx - 5f, ky - 5f, 5f, fill);
        setText(10f, BOLD, v > 0.5f ? GREEN : LABEL);
        drawTextCentered(c, v > 0.5f ? "开" : "关", cx + 32f, ky + 4f, 20f);
    }

    private void drawKnob(Canvas c) {
        float cx = knobBox.centerX(), cy = knobBox.centerY();
        fill.setShader(new LinearGradient(cx, cy - 34f, cx, cy + 34f, 0xFF4A505C, 0xFF262A32, Shader.TileMode.CLAMP));
        c.drawCircle(cx, cy, 34f, fill);
        fill.setShader(null);
        fill.setColor(0xFF30353F);
        c.drawCircle(cx, cy, 26f, fill);
        double a = Math.toRadians(START + SWEEP * Math.max(0f, Math.min(1f, knob.value)));
        stroke.setStrokeWidth(4f);
        stroke.setColor(AMBER);
        c.drawLine(cx + (float) Math.cos(a) * 10f, cy + (float) Math.sin(a) * 10f,
                cx + (float) Math.cos(a) * 28f, cy + (float) Math.sin(a) * 28f, stroke);
        setText(11f, MONO, AMBER);
        drawTextCentered(c, String.valueOf(Math.round(knob.target * 100f)), cx, cy + 50f, 40f);
    }

    private void drawButton(Canvas c) {
        float cx = buttonBox.centerX(), cy = buttonBox.centerY();
        float s = Motion.pressScale(push.value);
        fill.setColor(BEZEL);
        c.drawCircle(cx, cy, 38f, fill);
        fill.setShader(new RadialGradient(cx - 8f, cy - 10f, 40f * s, 0xFFFF7A7A, 0xFFC81E28, Shader.TileMode.CLAMP));
        c.drawCircle(cx, cy, 30f * s, fill);
        fill.setShader(null);
        // Safety cover: hinged at the top, flips up when tapped.
        float open = Math.max(0f, Math.min(1.1f, cover.value));
        c.save();
        c.scale(1f, Math.max(0.05f, 1f - open * 1.85f), cx, buttonBox.top - 4f);
        fill.setColor(Motion.withAlpha(0xFFE8EEF6, 0.28f));
        r.set(cx - 40f, cy - 40f, cx + 40f, cy + 40f);
        c.drawRoundRect(r, 14f, 14f, fill);
        stroke.setStrokeWidth(2f);
        stroke.setColor(Motion.withAlpha(AMBER, 0.9f));
        c.drawRoundRect(r, 14f, 14f, stroke);
        // Hazard stripes along the cover's edge.
        fill.setColor(Motion.withAlpha(AMBER, 0.8f));
        for (int i = 0; i < 5; i++) {
            float x = cx - 36f + i * 16f;
            path.reset();
            path.moveTo(x, cy + 34f);
            path.lineTo(x + 8f, cy + 34f);
            path.lineTo(x + 14f, cy + 40f);
            path.lineTo(x + 6f, cy + 40f);
            path.close();
            c.drawPath(path, fill);
        }
        c.restore();
    }

    private void drawClockColon(Canvas c, long now) {
        // The colon blinks with the seconds.
        if ((now / 1000L) % 2L == 0L) {
            fill.setColor(GREEN);
            c.drawCircle(400f, 25f, 2.6f, fill);
            c.drawCircle(400f, 37f, 2.6f, fill);
        }
    }

    private static int lampColor(String lane) {
        switch (lane) {
            case "wait":
                return AMBER;
            case "fail":
                return RED;
            case "run":
                return GREEN;
            case "fresh":
                return CYAN;
            default:
                return 0xFF6A7384;
        }
    }

    private static String lampWord(Scene.Job j) {
        switch (j.lane) {
            case "wait":
                return j.yourTurn() ? "轮到你了" : "等你确认";
            case "fail":
                return "出错";
            case "run":
                return "运行中";
            case "fresh":
                return "刚完成";
            default:
                return j.quietEnd() != null ? j.quietEnd() : "已看过";
        }
    }

    // ---- touch ------------------------------------------------------------------------------

    private float knobAngle(float vx, float vy) {
        double a = Math.toDegrees(Math.atan2(vy - knobBox.centerY(), vx - knobBox.centerX()));
        // Map to 0..270 from the start angle.
        double rel = (a - START + 720.0) % 360.0;
        return (float) rel;
    }

    @Override
    void onPress(float vx, float vy) {
        if (sheet.press(vx, vy)) {
            invalidate();
            return;
        }
        if (buttonBox.contains(vx, vy) && cover.target > 0.5f) {
            Motion.pressDown(push);
        }
        invalidate();
    }

    @Override
    void onPressEnd() {
        sheet.pressEnd();
        Motion.pressUp(push);
        invalidate();
    }

    @Override
    boolean onTap(float vx, float vy) {
        if (sheet.tap(vx, vy)) {
            invalidate();
            return true;
        }
        for (int i = 0; i < lamps.size(); i++) {
            if (lampBox[i].contains(vx, vy)) {
                sheet.show(scene, lamps.get(i).id);
                return true;
            }
        }
        for (int i = 0; i < gauges; i++) {
            if (Math.hypot(vx - gaugeX[i], vy - GY) < GR + 10f) {
                needle[i].velocity += 1.6f; // a little knock on the glass
                sfx(Sfx.TICK, 0.9f + i * 0.1f);
                invalidate();
                return true;
            }
        }
        if (switchBox.contains(vx, vy)) {
            soundOn = !soundOn;
            lever.target = soundOn ? 1f : 0f;
            localControlAt = SystemClock.uptimeMillis();
            Sfx.get().play(Sfx.TICK, soundOn ? 1.2f : 0.8f, 60);
            if (host != null) {
                host.sendAction("sound:" + (soundOn ? "on" : "off"));
            }
            invalidate();
            return true;
        }
        if (knobBox.contains(vx, vy)) {
            // Tap the left half to turn down, the right half to turn up.
            float v = Math.max(0f, Math.min(1f, knob.target + (vx < knobBox.centerX() ? -0.1f : 0.1f)));
            setVolume(v);
            return true;
        }
        if (buttonBox.contains(vx, vy) || Math.hypot(vx - buttonBox.centerX(), vy - buttonBox.centerY()) < 46f) {
            if (cover.target < 0.5f) {
                cover.target = 1f;
                coverOpenedAt = SystemClock.uptimeMillis();
                sfx(Sfx.TICK, 1.3f);
            } else {
                ackAll();
                cover.target = 0f;
            }
            invalidate();
            return true;
        }
        return false;
    }

    private void setVolume(float v) {
        knob.target = v;
        localControlAt = SystemClock.uptimeMillis();
        Sfx.get().play(Sfx.TICK, 0.8f + v * 0.8f, Math.round(v * 100f));
        if (host != null) {
            host.sendAction("volume:" + Math.round(v * 100f));
        }
        invalidate();
    }

    private void ackAll() {
        int n = 0;
        if (scene != null && host != null) {
            for (Scene.Job j : scene.jobs) {
                if ("fresh".equals(j.lane) || "fail".equals(j.lane)) {
                    host.sendAction("ack:" + j.state + ":" + j.upd + ":" + j.id);
                    n++;
                }
            }
        }
        sfx(n > 0 ? Sfx.SPARKLE : Sfx.BOOP, n > 0 ? 1f : 0.7f);
    }

    @Override
    boolean onDragStart(float vx, float vy, float dx, float dy) {
        if (sheet.isOpen()) {
            return true;
        }
        float startX = vx - dx, startY = vy - dy;
        if (Math.hypot(startX - knobBox.centerX(), startY - knobBox.centerY()) < 46f) {
            turning = true;
            turnStartAngle = knobAngle(startX, startY);
            turnStartValue = knob.target;
            return true;
        }
        return false;
    }

    @Override
    void onOwnedMove(float vx, float vy) {
        if (!turning) {
            return;
        }
        float a = knobAngle(vx, vy);
        float d = a - turnStartAngle;
        if (d > 180f) {
            d -= 360f;
        } else if (d < -180f) {
            d += 360f;
        }
        float v = Math.max(0f, Math.min(1f, turnStartValue + d / SWEEP));
        if (Math.round(v * 20f) != Math.round(knob.target * 20f)) {
            sfx(Sfx.TICK, 0.8f + v * 0.8f); // detents
        }
        knob.target = v;
        knob.snap(v);
        localControlAt = SystemClock.uptimeMillis();
        invalidate();
    }

    @Override
    void onOwnedEnd(float vx, float vy, float velX, float velY) {
        if (turning) {
            turning = false;
            setVolume(knob.target);
        }
    }

    @Override
    boolean onHold(float vx, float vy) {
        return sheet.isOpen();
    }

    @Override
    public void sheetAction(String action) {
        if (host != null) {
            host.sendAction(action);
        }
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
