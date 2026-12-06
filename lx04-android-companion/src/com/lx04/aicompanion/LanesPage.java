package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.RectF;

import java.util.ArrayList;
import java.util.List;

/**
 * 主次赛道: the most important job owns a big lane across the top (headline, its car on a track,
 * its agent's quota as a fuel gauge); the next two run in small lanes underneath; finished work
 * drives into the ✓ pocket at the bottom right.
 *
 * <ul>
 *   <li>tap a small lane: it overtakes — grows into the big lane while the old one drops back;</li>
 *   <li>a permission request takes the big lane, amber, with 拒绝 / 允许 right in it;</li>
 *   <li>a job that finishes crosses the line (confetti at the flag), then parks in the pocket;</li>
 *   <li>tap the pocket to take everything finished at once; tap the big lane for details.</li>
 * </ul>
 *
 * <p>Cars, road marks and the flag are the only live drawing; lane contents are sprites.
 */
final class LanesPage extends DeckPage {
    private static final int BIG = 0;
    private static final int SMALL = 1;
    private static final RectF MAIN = new RectF(16f, 16f, 784f, 298f);
    private static final RectF[] SEC = {new RectF(16f, 312f, 392f, 416f), new RectF(408f, 312f, 784f, 416f)};
    private static final RectF POCKET = new RectF(676f, 428f, 784f, 472f);
    private static final RectF STRIP = new RectF(16f, 428f, 664f, 472f);
    private static final RectF FULL = new RectF(0f, 0f, W, H);
    private static final int ID_BACK = 1;

    private final Sprite back;
    private final Motion.Spring pocketPop = new Motion.Spring(0f, 420f, 14f);
    private int pocketCount;
    private int hidden;
    private int nSmall;
    private Tile pressedTile;
    private boolean pocketDown;
    private final Motion.Spring pocketPress = Motion.pressSpring();

    LanesPage(Context context, AssetStore store) {
        super(context, store);
        back = new Sprite(this, "lanes-back", ID_BACK, 0);
    }

    @Override
    void skinChanged() {
        back.invalidate();
        invalidateTiles();
    }

    // ---- layout -----------------------------------------------------------------------------

    @Override
    void layout(boolean animate) {
        beginTiles();
        List<Item> active = new ArrayList<>();
        List<Item> done = new ArrayList<>();
        for (Item it : others()) {
            if ("fresh".equals(it.lane) || "seen".equals(it.lane)) {
                done.add(it);
            } else {
                active.add(it);
            }
        }
        // Small lanes: active work first, then the freshest finished ones.
        List<Item> small = new ArrayList<>();
        for (Item it : active) {
            if (small.size() < 2) {
                small.add(it);
            }
        }
        for (Item it : done) {
            if (small.size() < 2 && "fresh".equals(it.lane)) {
                small.add(it);
            }
        }
        // Still room: the most recent finished (and already taken) work, dimmed.
        for (Item it : done) {
            if (small.size() < 2 && !small.contains(it)) {
                small.add(it);
            }
        }
        nSmall = small.size();
        hidden = active.size() - Math.min(active.size(), 2);
        int fresh = countLane("fresh");
        if (fresh > pocketCount && animate) {
            pocketPop.velocity = 9f;
        }
        pocketCount = fresh;

        if (main != null) {
            Tile t = tileFor(main, 2, 190f, 20f);
            boolean isNew = t.variant < 0;
            t.target(MAIN.left, MAIN.top, MAIN.width(), MAIN.height(), BIG, animate && !isNew);
            if (isNew) {
                t.alpha.snap(animate ? 0f : 1f);
                if (animate) {
                    t.x.value = MAIN.left - 30f;
                }
            }
            t.alpha.target = 1f;
            t.slot = 0;
            aimCar(t, isNew);
        }
        for (int i = 0; i < small.size(); i++) {
            RectF b = SEC[i];
            Tile t = tileFor(small.get(i), 2, 190f, 20f);
            boolean isNew = t.variant < 0;
            t.target(b.left, b.top, b.width(), b.height(), SMALL, animate && !isNew);
            t.vw[BIG] = MAIN.width();
            t.vh[BIG] = MAIN.height();
            if (isNew) {
                t.alpha.snap(animate ? 0f : 1f);
                if (animate) {
                    t.y.value = b.top + 24f;
                }
            }
            t.alpha.target = 1f;
            t.slot = 1 + i;
            aimCar(t, isNew);
        }
        // Everything else drives off into the pocket.
        for (Tile t : tileOrder) {
            if (!t.visible) {
                t.x.target = POCKET.left + 10f;
                t.y.target = POCKET.top;
                t.w.target = 90f;
                t.h.target = 40f;
            }
        }
        endTiles(animate);
    }

    private void aimCar(Tile t, boolean isNew) {
        float p = trackPos(t.item);
        if (isNew) {
            t.aux.snap(Math.max(0f, p - 0.25f));
        }
        t.aux.target = p;
        if (!"fresh".equals(t.item.lane)) {
            t.fired = false;
        }
    }

    @Override
    void entered() {
        for (Tile t : tileOrder) {
            if (t.slot == 0) {
                t.x.value = t.x.target - 34f;
            } else {
                t.y.value = t.y.target + 22f + t.slot * 6f;
            }
            t.alpha.value = 0f;
            t.aux.value = Math.max(0f, t.aux.target - 0.3f);
        }
        invalidate();
    }

    // ---- frame ------------------------------------------------------------------------------

    // ---- look: a race broadcast's timing tower ------------------------------------------------
    // Carbon black, a red leader slab, team-colour bars, flag colours for state (green = on
    // track, yellow = in the pit waiting for you, red = failed, chequered = finished), skewed
    // mono timing digits. No pills, no rounded cards.

    private static final int CARBON = 0xFF0A0B0E;
    private static final int WEAVE = 0xFF111319;
    private static final int PANEL = 0xFF14161C;
    private static final int PANEL_HI = 0xFF1C1F27;
    private static final int RULE = 0xFF2A2E38;
    private static final int WHITE = 0xFFF4F5F7;
    private static final int DIM = 0xFF7E8594;
    private static final int F1_RED = 0xFFE10600;
    private static final int FLAG_GREEN = 0xFF00D26A;
    private static final int FLAG_YELLOW = 0xFFFFD400;
    private static final int FLAG_RED = 0xFFFF3B30;
    private static final float SKEW = -0.2f;
    private final android.graphics.Path path = new android.graphics.Path();
    /** The car, built once at the origin (k = 1): moving it never makes a new path to raster. */
    private final android.graphics.Path car = new android.graphics.Path();

    {
        car.moveTo(14f, 0f);
        car.lineTo(-10f, -9f);
        car.lineTo(-5f, 0f);
        car.lineTo(-10f, 9f);
        car.close();
    }

    @Override
    int backgroundColor() {
        return CARBON;
    }

    static int flag(String lane) {
        switch (lane) {
            case "ask":
            case "wait":
                return FLAG_YELLOW;
            case "fail":
                return FLAG_RED;
            case "run":
                return FLAG_GREEN;
            case "fresh":
                return WHITE;
            default:
                return DIM;
        }
    }

    static String flagWord(String lane) {
        switch (lane) {
            case "ask":
                return "PIT  等你批准";
            case "wait":
                return "PIT  等你确认";
            case "fail":
                return "DNF  故障";
            case "run":
                return "ON TRACK";
            case "fresh":
                return "FINISH  完赛";
            default:
                return "已收车";
        }
    }

    /** "12:07" from seconds (mm:ss under an hour, h:mm:ss above). */
    static String clock(long secs) {
        secs = Math.max(0L, secs);
        long h = secs / 3600, m = (secs / 60) % 60, s = secs % 60;
        return h > 0 ? String.format(java.util.Locale.US, "%d:%02d:%02d", h, m, s)
                : String.format(java.util.Locale.US, "%02d:%02d", m, s);
    }

    private long elapsed(Item it) {
        if (it.job == null) {
            return it.ap != null && it.ap.since > 0 ? nowSec() - it.ap.since : 0L;
        }
        long end = ("fresh".equals(it.lane) || "seen".equals(it.lane) || "fail".equals(it.lane))
                ? (it.job.end > 0 ? it.job.end : it.job.upd) : nowSec();
        return end - it.job.start;
    }

    @Override
    boolean drawPage(Canvas c, long now) {
        if (!beginFrame(now)) {
            return false;
        }
        sheet.setColors(WHITE, DIM, PANEL_HI, RULE, FLAG_YELLOW);
        back.draw(c, FULL, backKey(), 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
        boolean fast = stepTiles();
        fast |= pocketPop.step(dt) | pocketPress.step(dt);
        if (main == null) {
            drawEmpty(c, now);
        }
        for (int i = nSmall; i < 2; i++) {
            RectF b = SEC[i];
            stroke.setStrokeWidth(1f);
            stroke.setColor(RULE);
            stroke.setPathEffect(DASH);
            c.drawRect(b, stroke);
            stroke.setPathEffect(null);
            setText(13f, Fonts.monoBold, DIM);
            drawTextCentered(c, "P" + (i + 2) + "  ·  空车位", b.centerX(), b.centerY() + 5f, 300f);
        }
        Tile big = null;
        for (Tile t : tileOrder) {
            if (t.item == main && !t.leaving) {
                big = t;
                continue;
            }
            drawLane(c, t, now);
        }
        if (big != null) {
            drawLane(c, big, now);
        }
        drawPocket(c, now);
        fast |= confetti.draw(c, now);
        fast |= sheet.draw(c, now);
        fast |= prewarm(c, fast);
        return fast;
    }

    private void drawLane(Canvas c, Tile t, long now) {
        Item it = t.item;
        float a = t.alpha.value;
        if (a <= 0.01f || it == null) {
            return;
        }
        if ("seen".equals(it.lane) && it != main) {
            a *= 0.55f;
        }
        RectF b = t.rect();
        float bigness = Motion.clamp((b.height() - SEC[0].height()) / (MAIN.height() - SEC[0].height()), 0f, 1f);
        float s = Motion.pressScale(t.press.value);
        int save = c.save();
        if (s != 1f) {
            c.scale(s, s, b.centerX(), b.centerY());
        }
        boolean isMain = it == main;
        if (isMain && it.isAsk()) {
            c.translate(denyShake(now), 0f);
        }
        // Panel: hard edges, a lighter top hairline like broadcast glass.
        fill.setColor(Motion.withAlpha(t.bg(it.isAsk() ? 0xFF1E1B10 : PANEL), a));
        c.drawRect(b, fill);
        fill.setColor(Motion.withAlpha(0xFFFFFFFF, a * 0.06f));
        c.drawRect(b.left, b.top, b.right, b.top + 1f, fill);
        // Position slab on the left (P1 red, the rest white).
        float slab = Motion.lerp(46f, 92f, bigness);
        fill.setColor(Motion.withAlpha(t.slot == 0 ? F1_RED : WHITE, a));
        c.drawRect(b.left, b.top, b.left + slab, b.bottom, fill);
        // Team colour bar.
        fill.setColor(Motion.withAlpha(agentColor(agentOf(it), pal), a));
        c.drawRect(b.left + slab, b.top, b.left + slab + 5f, b.bottom, fill);
        // "P1" — skewed timing digits.
        text.setTextSkewX(SKEW);
        setText(Motion.lerp(24f, 50f, bigness), Fonts.monoBold, Motion.withAlpha(t.slot == 0 ? WHITE : CARBON, a));
        drawTextCentered(c, "P" + (t.slot + 1), b.left + slab / 2f + 2f, b.top + Motion.lerp(42f, 74f, bigness), slab);
        text.setTextSkewX(0f);
        // Waiting: a hazard-striped strip under the slab number.
        if (needsYou(it)) {
            hazard(c, b.left, b.bottom - Motion.lerp(10f, 18f, bigness), slab, Motion.lerp(10f, 18f, bigness), a, now);
        }

        drawContent(c, t, a);
        if (!it.isAsk()) {
            drawTrack(c, t, b, slab, bigness, now, a);
        } else if (isMain) {
            float m = Motion.clamp(t.morph.value, 0f, 1f) * (t.settled() ? 1f : 0.6f);
            placeButtons(b.left + slab + 30f, b.right - 24f, b.bottom - 20f, 58f);
            drawButtons(c, it, a * m, now);
        }
        if (needsYou(it) && a > 0.5f) {
            float p = 0.5f + 0.5f * (float) Math.sin(now / 260.0);
            stroke.setStrokeWidth(2f);
            stroke.setColor(Motion.withAlpha(FLAG_YELLOW, a * (0.35f + 0.65f * p)));
            r.set(b);
            r.inset(1f, 1f);
            c.drawRect(r, stroke);
        }
        c.restoreToCount(save);
    }

    private void hazard(Canvas c, float x, float y, float w, float h, float a, long now) {
        int save = c.save();
        c.clipRect(x, y, x + w, y + h);
        fill.setColor(Motion.withAlpha(FLAG_YELLOW, a));
        c.drawRect(x, y, x + w, y + h, fill);
        // Stripes as rotated rectangles (cheap on the GPU, unlike fresh paths every frame).
        fill.setColor(Motion.withAlpha(CARBON, a));
        float off = (now / 40L) % 14L;
        c.rotate(-45f, x, y + h);
        float span = (w + h) * 1.5f;
        for (float sx = -h * 2f + off; sx < span; sx += 14f) {
            c.drawRect(x + sx * 0.7071f, y + h - span, x + sx * 0.7071f + 5f, y + h + span, fill);
        }
        c.restoreToCount(save);
    }

    /** A thin racing line with sector ticks, a chevron car and a chequered finish line. */
    private void drawTrack(Canvas c, Tile t, RectF b, float slab, float bigness, long now, float a) {
        Item it = t.item;
        float left = b.left + slab + Motion.lerp(18f, 30f, bigness);
        float right = b.right - Motion.lerp(110f, 150f, bigness);
        float cy = b.bottom - Motion.lerp(22f, 92f, bigness);
        float th = Motion.lerp(2f, 3f, bigness);
        boolean run = "run".equals(it.lane);
        int fc = flag(it.lane);
        fill.setColor(Motion.withAlpha(RULE, a));
        c.drawRect(left, cy - th / 2f, right, cy + th / 2f, fill);
        // Sector ticks.
        for (int i = 1; i < 3; i++) {
            float x = left + (right - left) * i / 3f;
            c.drawRect(x - 0.75f, cy - 5f * (0.6f + bigness), x + 0.75f, cy + 5f * (0.6f + bigness), fill);
        }
        float p = Motion.clamp(t.aux.value, 0f, 1f);
        float carX = left + (right - left) * p;
        fill.setColor(Motion.withAlpha(fc == WHITE ? FLAG_GREEN : fc, a));
        c.drawRect(left, cy - th / 2f, carX, cy + th / 2f, fill);
        // Speed streaks behind a running car.
        if (run) {
            for (int i = 0; i < 3; i++) {
                float ph = ((now + i * 330L) % 1000L) / 1000f;
                float len = Motion.lerp(14f, 34f, bigness) * (1f - ph);
                fill.setColor(Motion.withAlpha(WHITE, a * 0.35f * (1f - ph)));
                float yy = cy + (i - 1) * Motion.lerp(3f, 6f, bigness);
                c.drawRect(carX - 16f - ph * 30f - len, yy - 0.6f, carX - 16f - ph * 30f, yy + 0.6f, fill);
            }
        }
        // Chequered finish line.
        float cell = Motion.lerp(3.5f, 6f, bigness);
        float fx = right + 6f;
        for (int row = -3; row < 3; row++) {
            for (int col = 0; col < 2; col++) {
                boolean on = ((row + col) & 1) == 0;
                fill.setColor(Motion.withAlpha(on ? WHITE : CARBON, a));
                c.drawRect(fx + col * cell, cy + row * cell, fx + (col + 1) * cell, cy + (row + 1) * cell, fill);
            }
        }
        // Car: a chevron in team colour, white edge.
        float k = Motion.lerp(0.62f, 1f, bigness);
        float bob = run ? (float) Math.sin(now / 200.0) * 0.8f : 0f;
        float shake = "fail".equals(it.lane) ? (float) Math.sin(now / 45.0) * 1.5f * Motion.heartbeat(now, 1600L) : 0f;
        float cx = carX + shake, yy = cy + bob;
        int csave = c.save();
        c.translate(cx, yy);
        c.scale(k, k);
        fill.setColor(Motion.withAlpha(agentColor(agentOf(it), pal), a));
        c.drawPath(car, fill);
        stroke.setStrokeWidth(1.5f / k);
        stroke.setColor(Motion.withAlpha(WHITE, a));
        c.drawPath(car, stroke);
        c.restoreToCount(csave);
        if ("wait".equals(it.lane) && (now / 380L) % 2L == 0L) {
            fill.setColor(Motion.withAlpha(FLAG_YELLOW, a));
            c.drawCircle(cx, yy - 13f * k, 3f * k, fill);
        }
        // Timing on the right: elapsed, big and skewed.
        text.setTextSkewX(SKEW);
        setText(Motion.lerp(15f, 30f, bigness), Fonts.monoBold, Motion.withAlpha(WHITE, a));
        drawTextRight(c, clock(elapsed(it)), b.right - Motion.lerp(14f, 24f, bigness), cy + Motion.lerp(5f, 11f, bigness), 140f);
        text.setTextSkewX(0f);
        if ("fresh".equals(it.lane) && !t.fired && p > 0.97f && t.alpha.value > 0.8f) {
            t.fired = true;
            if (cheering(it, now)) {
                confetti.burst(fx + 6f, cy - 8f, bigness > 0.5f ? 22 : 12, 70f,
                        new int[]{WHITE, F1_RED, FLAG_YELLOW, 0xFF1A1A1A}, H);
                sfx(Sfx.SPARKLE, 1.15f);
            }
        }
    }

    private static final android.graphics.DashPathEffect DASH =
            new android.graphics.DashPathEffect(new float[]{6f, 6f}, 0f);

    /** The ✓ pocket: a chequered flag tile with the finished count. */
    private void drawPocket(Canvas c, long now) {
        float pop = 1f + 0.18f * Motion.clamp(pocketPop.value, -1f, 1f);
        float s = Motion.pressScale(pocketPress.value) * pop;
        int save = c.save();
        c.scale(s, s, POCKET.centerX(), POCKET.centerY());
        boolean any = pocketCount > 0;
        float cell = 11f;
        int save2 = c.save();
        c.clipRect(POCKET);
        for (float y = POCKET.top; y < POCKET.bottom; y += cell) {
            for (float x = POCKET.left; x < POCKET.right; x += cell) {
                boolean on = (((int) ((x - POCKET.left) / cell) + (int) ((y - POCKET.top) / cell)) & 1) == 0;
                fill.setColor(on ? (any ? 0xFF2A2D35 : 0xFF181A20) : (any ? 0xFF1A1C22 : 0xFF121419));
                c.drawRect(x, y, x + cell, y + cell, fill);
            }
        }
        c.restoreToCount(save2);
        fill.setColor(any ? WHITE : RULE);
        c.drawRect(POCKET.left, POCKET.top, POCKET.left + 3f, POCKET.bottom, fill);
        text.setTextSkewX(SKEW);
        setText(22f, Fonts.monoBold, any ? WHITE : DIM);
        drawTextRight(c, String.valueOf(pocketCount), POCKET.right - 12f, POCKET.centerY() + 8f, 60f);
        text.setTextSkewX(0f);
        setText(11f, Fonts.monoBold, any ? WHITE : DIM);
        c.drawText("FIN", POCKET.left + 12f, POCKET.top + 18f, text);
        setText(11f, Fonts.heavy, any ? WHITE : DIM);
        c.drawText("完赛", POCKET.left + 12f, POCKET.bottom - 9f, text);
        c.restoreToCount(save);
    }

    private void drawEmpty(Canvas c, long now) {
        fill.setColor(PANEL);
        c.drawRect(MAIN, fill);
        fill.setColor(F1_RED);
        c.drawRect(MAIN.left, MAIN.top, MAIN.left + 92f, MAIN.bottom, fill);
        text.setTextSkewX(SKEW);
        setText(50f, Fonts.monoBold, WHITE);
        drawTextCentered(c, "P1", MAIN.left + 48f, MAIN.top + 74f, 92f);
        text.setTextSkewX(0f);
        setText(34f, Fonts.heavy, WHITE);
        c.drawText(scene.offline ? scene.offlineNote : "赛道空闲", MAIN.left + 126f, MAIN.top + 84f, text);
        setText(14f, Fonts.mono, DIM);
        c.drawText(scene.offline ? "连上后自动恢复" : "有 AI 开始干活，它会从这里发车  ·  今天完赛 " + scene.today.done,
                MAIN.left + 128f, MAIN.top + 116f, text);
        fill.setColor(RULE);
        c.drawRect(MAIN.left + 126f, MAIN.bottom - 93f, MAIN.right - 150f, MAIN.bottom - 90f, fill);
    }

    // ---- static parts -----------------------------------------------------------------------

    private long backKey() {
        long h = Sprite.mix(61L, (float) lastMinute);
        h = Sprite.mix(h, (float) hidden);
        return quotaKey(h);
    }

    @Override
    void paintOther(Canvas c, int id) {
        if (id != ID_BACK) {
            return;
        }
        c.drawColor(CARBON);
        // Carbon weave: faint diagonal hatching.
        stroke.setStrokeWidth(1f);
        stroke.setColor(WEAVE);
        for (float x = -H; x < W; x += 6f) {
            c.drawLine(x, H, x + H, 0f, stroke);
        }
        // Fuel strip: mono labels, slim segmented gauges.
        List<Q> qs = quotaList(3);
        float x = STRIP.left;
        fill.setColor(PANEL);
        c.drawRect(STRIP, fill);
        if (qs.isEmpty()) {
            setText(13f, Fonts.mono, DIM);
            c.drawText(scene != null && scene.offline ? "连上电脑后显示额度" : "FUEL  ·  暂无额度数据", x + 14f, STRIP.centerY() + 5f, text);
        }
        float avail = STRIP.width() - (hidden > 0 ? 96f : 0f);
        float w = qs.isEmpty() ? 0f : avail / qs.size();
        for (int i = 0; i < qs.size(); i++) {
            Q q = qs.get(i);
            float qx = x + i * w + 14f;
            float qw = w - 28f;
            setText(10f, Fonts.monoBold, DIM);
            c.drawText("FUEL", qx, STRIP.top + 16f, text);
            setText(12f, Fonts.heavy, WHITE);
            c.drawText(fit(q.name, qw - 90f), qx + 36f, STRIP.top + 17f, text);
            text.setTextSkewX(SKEW);
            setText(14f, Fonts.monoBold, q.pct <= 20f ? FLAG_RED : q.pct <= 40f ? FLAG_YELLOW : WHITE);
            drawTextRight(c, Math.round(q.pct) + "%", qx + qw, STRIP.top + 18f, 60f);
            text.setTextSkewX(0f);
            int segs = 20, lit = Math.round(q.pct / 5f);
            float sw = qw / segs;
            for (int k2 = 0; k2 < segs; k2++) {
                fill.setColor(k2 < lit ? (q.pct <= 20f ? FLAG_RED : q.pct <= 40f ? FLAG_YELLOW : FLAG_GREEN) : RULE);
                c.drawRect(qx + k2 * sw, STRIP.top + 26f, qx + (k2 + 1) * sw - 2f, STRIP.top + 34f, fill);
            }
            if (i > 0) {
                fill.setColor(RULE);
                c.drawRect(x + i * w, STRIP.top + 8f, x + i * w + 1f, STRIP.bottom - 8f, fill);
            }
        }
        if (hidden > 0) {
            setText(12f, Fonts.monoBold, DIM);
            drawTextRight(c, "+" + hidden + " IN PIT ›", STRIP.right - 12f, STRIP.centerY() + 4f, 92f);
        }
    }

    @Override
    void paintContent(Canvas c, Item it, int v, float w, float h) {
        if (v == BIG) {
            float x = 92f + 5f + 28f;
            float cw = w - x - 24f;
            // Team / workspace line.
            setText(13f, Fonts.monoBold, WHITE);
            String agent = agentOf(it).toUpperCase(java.util.Locale.US);
            c.drawText(fit(agent, 220f), x, 36f, text);
            float aw = Math.min(220f, text.measureText(agent));
            String ws = it.isAsk() ? it.ap.ws : it.job.ws;
            if (ws != null && !ws.isEmpty()) {
                setText(13f, Fonts.mono, DIM);
                c.drawText(fit("/ " + ws, cw - aw - 200f), x + aw + 10f, 36f, text);
            }
            flagTag(c, it.lane, x + cw, 22f);
            // Headline.
            setText(it.isAsk() ? 30f : 32f, Fonts.heavy, WHITE);
            c.drawText(fit(headline(it), cw), x, 84f, text);
            String act = doing(it);
            String sub = it.isAsk() ? meta(it) : !act.isEmpty() ? "▸ " + act : meta(it);
            setText(14f, Fonts.mono, it.isAsk() ? FLAG_YELLOW : !act.isEmpty() ? 0xFFB8BEC9 : DIM);
            c.drawText(fit(sub, cw), x, 112f, text);
            if (it.isAsk()) {
                String sum = it.ap.summary == null || it.ap.summary.isEmpty() ? "（没有更多细节，回电脑上看）" : it.ap.summary.replace('\n', ' ');
                fill.setColor(0xFF060708);
                c.drawRect(x, 126f, x + cw, 172f, fill);
                fill.setColor(FLAG_YELLOW);
                c.drawRect(x, 126f, x + 3f, 172f, fill);
                setText(17f, Fonts.mono, WHITE);
                c.drawText(fit("$ " + sum, cw - 28f), x + 16f, 155f, text);
                return;
            }
            // Lap / step info above the track.
            Scene.Job j = it.job;
            setText(11f, Fonts.monoBold, DIM);
            String lap = j.stepTotal > 0 ? "LAP " + Math.min(j.stepDone + 1, j.stepTotal) + "/" + j.stepTotal : "LAP —";
            c.drawText(lap, x, h - 112f, text);
            if (j.stepTotal > 0 && j.stepCur != null && !j.stepCur.isEmpty() && "run".equals(it.lane)) {
                setText(12f, Fonts.heavy, 0xFFB8BEC9);
                c.drawText(fit(j.stepCur, cw - 90f), x + 72f, h - 112f, text);
            }
            paintFuel(c, it, x, h - 40f, cw);
        } else {
            float x = 46f + 5f + 14f;
            float cw = w - x - 14f;
            setText(11f, Fonts.monoBold, WHITE);
            String agent = agentOf(it).toUpperCase(java.util.Locale.US);
            c.drawText(fit(agent, 140f), x, 24f, text);
            flagTagSmall(c, it.lane, x + cw, 14f);
            setText(18f, Fonts.heavy, WHITE);
            c.drawText(fit(headline(it), cw), x, 54f, text);
        }
    }

    /** A skewed flag-colour tag: "PIT 等你确认", "ON TRACK"… */
    private void flagTag(Canvas c, String lane, float right, float top) {
        String w = flagWord(lane);
        setText(12f, Fonts.monoBold, CARBON);
        float tw = text.measureText(w) + 24f;
        int col = flag(lane);
        path.reset();
        path.moveTo(right - tw + 6f, top);
        path.lineTo(right, top);
        path.lineTo(right - 6f, top + 22f);
        path.lineTo(right - tw, top + 22f);
        path.close();
        fill.setColor("fresh".equals(lane) ? WHITE : col);
        c.drawPath(path, fill);
        c.drawText(w, right - tw + 12f, top + 16f, text);
    }

    private void flagTagSmall(Canvas c, String lane, float right, float top) {
        int col = flag(lane);
        String w = "run".equals(lane) ? "ON" : "fresh".equals(lane) ? "FIN" : "fail".equals(lane) ? "DNF"
                : "seen".equals(lane) ? "IN" : "PIT";
        setText(10f, Fonts.monoBold, CARBON);
        float tw = text.measureText(w) + 16f;
        path.reset();
        path.moveTo(right - tw + 4f, top);
        path.lineTo(right, top);
        path.lineTo(right - 4f, top + 15f);
        path.lineTo(right - tw, top + 15f);
        path.close();
        fill.setColor(col);
        c.drawPath(path, fill);
        c.drawText(w, right - tw + 8f, top + 11f, text);
    }

    /** The agent's quota as a fuel gauge: twenty slim cells. */
    private void paintFuel(Canvas c, Item it, float x, float y, float w) {
        Q f = fuelFor(agentOf(it));
        setText(10f, Fonts.monoBold, DIM);
        c.drawText("FUEL", x, y + 13f, text);
        if (f == null) {
            setText(12f, Fonts.mono, DIM);
            c.drawText("暂无这个 AI 的额度数据", x + 44f, y + 13f, text);
            return;
        }
        setText(12f, Fonts.heavy, WHITE);
        c.drawText(fit(f.name, 160f), x + 44f, y + 13f, text);
        float gx = x + 200f, gw = w - 200f - 74f;
        int segs = 24, lit = Math.round(f.pct / 100f * segs);
        float sw = gw / segs;
        int col = f.pct <= 20f ? FLAG_RED : f.pct <= 40f ? FLAG_YELLOW : FLAG_GREEN;
        for (int i = 0; i < segs; i++) {
            fill.setColor(i < lit ? col : RULE);
            c.drawRect(gx + i * sw, y + 2f, gx + (i + 1) * sw - 2.5f, y + 14f, fill);
        }
        text.setTextSkewX(SKEW);
        setText(20f, Fonts.monoBold, col);
        drawTextRight(c, Math.round(f.pct) + "%", x + w, y + 16f, 70f);
        text.setTextSkewX(0f);
    }

    @Override
    long extraKey(Tile t, int v, long h) {
        Q f = fuelFor(agentOf(t.item));
        h = Sprite.mix(h, (long) t.slot);
        return f == null ? h : Sprite.mix(h, Math.round(f.pct) + f.name.length() * 1000L);
    }

    /** Racing buttons: square-cut, flag colours. */
    @Override
    protected void drawButton(Canvas c, RectF b, String label, int color, boolean solid, float press,
                              boolean chosen, float alpha) {
        float s = Motion.pressScale(press);
        int save = c.save();
        c.scale(s, s, b.centerX(), b.centerY());
        boolean allow = color == GREEN;
        int col = allow ? FLAG_GREEN : WHITE;
        if (solid || chosen) {
            fill.setColor(Motion.withAlpha(chosen && !allow ? FLAG_RED : col, alpha));
            c.drawRect(b, fill);
        } else {
            stroke.setStrokeWidth(2f);
            stroke.setColor(Motion.withAlpha(col, alpha));
            r.set(b);
            r.inset(1f, 1f);
            c.drawRect(r, stroke);
        }
        setText(22f, Fonts.heavy, Motion.withAlpha(solid || chosen ? CARBON : col, alpha));
        drawTextCentered(c, label, b.centerX(), b.centerY() + 8f, b.width() - 12f);
        c.restoreToCount(save);
    }

    // ---- touch ------------------------------------------------------------------------------

    @Override
    void onPress(float vx, float vy) {
        if (sheet.press(vx, vy) || buttonsPress(vx, vy)) {
            invalidate();
            return;
        }
        if (POCKET.contains(vx, vy)) {
            pocketDown = true;
            Motion.pressDown(pocketPress);
        } else {
            pressedTile = tileAt(vx, vy);
            if (pressedTile != null) {
                Motion.pressDown(pressedTile.press);
            }
        }
        invalidate();
    }

    @Override
    void pressEnded() {
        if (pressedTile != null) {
            Motion.pressUp(pressedTile.press);
            pressedTile = null;
        }
        if (pocketDown) {
            pocketDown = false;
            Motion.pressUp(pocketPress);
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
        if (POCKET.contains(vx, vy)) {
            if (ackAll(POCKET.centerX(), POCKET.top, 60f) == 0) {
                sfx(Sfx.BOOP, 0.9f);
            }
            return true;
        }
        Tile t = tileAt(vx, vy);
        if (t != null) {
            if (t.item == main) {
                if (!openSheet(t.item)) {
                    sfx(Sfx.BOOP, 1f);
                }
            } else {
                sfx(Sfx.POP, 1.2f);
                pin(t.item.id);
            }
            return true;
        }
        if (STRIP.contains(vx, vy) && host != null) {
            if (hidden > 0 && vx > STRIP.right - 100f) {
                sheet.show(scene, "*");
            } else {
                sfx(Sfx.BOOP, 1f);
                host.sendAction("local:page:quota");
            }
            return true;
        }
        return false;
    }
}
