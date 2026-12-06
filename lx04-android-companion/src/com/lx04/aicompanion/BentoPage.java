package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.RectF;

import java.util.ArrayList;
import java.util.List;

/**
 * 自适应便当盒: a bento box whose compartments are sized by urgency. The main compartment on
 * the left is the item that matters most; it grows wider for a permission request (允许 / 拒绝
 * inside it) and the right column squeezes to make room. Two smaller compartments hold the next
 * jobs, a third stacks everything finished; the quota strip runs along the bottom.
 *
 * <ul>
 *   <li>tap a small compartment: it swells into the main one, the old main shrinks into its place
 *       (spring with a little wobble — the box "re-packs" like jelly);</li>
 *   <li>tap the finished stack: take it all at once (the count rolls down, confetti);</li>
 *   <li>tap the main one for details, or to take it when it has just finished.</li>
 * </ul>
 */
final class BentoPage extends DeckPage {
    private static final int BIG = 0;
    private static final int SMALL = 1;
    private static final float G = 12f;
    private static final float TOP = 12f;
    private static final float BOTTOM = 400f;
    private static final RectF STRIP = new RectF(12f, 412f, 788f, 468f);
    private static final RectF FULL = new RectF(0f, 0f, W, H);
    private static final int ID_BACK = 1;
    private static final int ID_DONE = 2;

    private final Sprite back;
    private final Sprite doneSprite;
    private final Motion.Spring dx = new Motion.Spring(0f, 260f, 18f);
    private final Motion.Spring dy = new Motion.Spring(0f, 260f, 18f);
    private final Motion.Spring dw = new Motion.Spring(0f, 260f, 18f);
    private final Motion.Spring dh = new Motion.Spring(0f, 260f, 18f);
    private final Motion.Spring dAlpha = new Motion.Spring(1f, 150f, 22f);
    private final Motion.Spring dPress = Motion.pressSpring();
    private final Motion.Spring dPop = new Motion.Spring(0f, 420f, 14f);
    private final Motion.Spring countRoll = new Motion.Spring(0f, 90f, 16f);
    private final RectF doneBox = new RectF();
    private final RectF doneContent = new RectF();
    private int doneCount;
    private float doneW = 1f;
    private float doneH = 1f;
    private final List<String> doneTitles = new ArrayList<>();
    private int hidden;
    private boolean lowQuota;
    private Tile pressedTile;
    private boolean doneDown;
    private final Motion.Spring stripPress = Motion.pressSpring();
    private boolean stripDown;

    BentoPage(Context context, AssetStore store) {
        super(context, store);
        back = new Sprite(this, "bento-back", ID_BACK, 0);
        doneSprite = new Sprite(this, "bento-done", ID_DONE, 2);
    }

    @Override
    void skinChanged() {
        back.invalidate();
        doneSprite.invalidate();
        invalidateTiles();
    }

    // ---- layout -----------------------------------------------------------------------------

    private float mainWidth() {
        if (main == null) {
            return 470f;
        }
        switch (main.lane) {
            case "ask":
                return 556f;
            case "wait":
            case "fail":
                return 500f;
            default:
                return 470f;
        }
    }

    @Override
    void layout(boolean animate) {
        beginTiles();
        List<Item> active = new ArrayList<>();
        doneTitles.clear();
        int fresh = 0;
        for (Item it : others()) {
            if ("fresh".equals(it.lane)) {
                fresh++;
                if (doneTitles.size() < 3) {
                    doneTitles.add(it.job.title);
                }
            } else if (!"seen".equals(it.lane)) {
                active.add(it);
            }
        }
        if (fresh != doneCount) {
            if (animate) {
                countRoll.target = fresh;
                if (fresh > doneCount) {
                    dPop.velocity = 8f;
                }
            } else {
                countRoll.snap(fresh);
            }
        }
        doneCount = fresh;
        int nSec = Math.min(2, active.size());
        hidden = active.size() - nSec;
        float mw = main == null ? 470f : mainWidth();
        float colX = G + mw + G;
        float colW = 800f - colX - G;
        float avail = BOTTOM - TOP;
        // Weights: small compartments 1, the finished stack 0.85 (0.6 when empty).
        float doneWeight = fresh > 0 ? 0.85f : 0.6f;
        float total = nSec + doneWeight;
        float unit = (avail - G * nSec) / total;

        if (main != null) {
            Tile t = tileFor(main, 2, 250f, 17f);
            boolean isNew = t.variant < 0;
            t.target(G, TOP, mw, avail, BIG, animate && !isNew);
            if (isNew) {
                t.alpha.snap(animate ? 0f : 1f);
                if (animate) {
                    t.w.value = mw * 0.85f;
                    t.h.value = avail * 0.85f;
                    t.x.value = G + mw * 0.075f;
                    t.y.value = TOP + avail * 0.075f;
                }
            }
            t.alpha.target = 1f;
            t.slot = 0;
            t.aux.target = Math.max(0f, progress(main));
            if (isNew) {
                t.aux.snap(t.aux.target);
            }
        }
        float y = TOP;
        for (int i = 0; i < nSec; i++) {
            Tile t = tileFor(active.get(i), 2, 250f, 17f);
            boolean isNew = t.variant < 0;
            t.target(colX, y, colW, unit, SMALL, animate && !isNew);
            t.vw[BIG] = 470f;
            t.vh[BIG] = avail;
            if (isNew) {
                t.alpha.snap(animate ? 0f : 1f);
                if (animate) {
                    t.x.value = colX + 30f;
                }
            }
            t.alpha.target = 1f;
            t.slot = 1 + i;
            y += unit + G;
        }
        float dhT = BOTTOM - y;
        doneW = colW;
        doneH = dhT;
        if (animate && dw.value > 1f) {
            dx.target = colX;
            dy.target = y;
            dw.target = colW;
            dh.target = dhT;
        } else {
            dx.snap(colX);
            dy.snap(y);
            dw.snap(colW);
            dh.snap(dhT);
        }
        // Leaving compartments fold into the finished stack.
        for (Tile t : tileOrder) {
            if (!t.visible) {
                t.x.target = colX + 10f;
                t.y.target = y + 10f;
                t.w.target = colW - 20f;
                t.h.target = Math.max(40f, dhT - 20f);
            }
        }
        lowQuota = false;
        for (Q q : quotaList(3)) {
            lowQuota |= q.pct <= 20f;
        }
        endTiles(animate);
    }

    @Override
    void entered() {
        for (Tile t : tileOrder) {
            float cx = t.x.target + t.w.target / 2f, cy = t.y.target + t.h.target / 2f;
            t.w.value = t.w.target * 0.88f;
            t.h.value = t.h.target * 0.88f;
            t.x.value = cx - t.w.value / 2f;
            t.y.value = cy - t.h.value / 2f;
            t.alpha.value = 0f;
            t.alpha.velocity = t.slot * -1.5f;
        }
        dAlpha.value = 0f;
        invalidate();
    }

    // ---- look: a lacquered bento box --------------------------------------------------------
    // Black lacquer walls between cream compartments, washi paper around it, 思源宋体 headlines,
    // Bodoni numerals, vermilion seals for state, a gold-lettered quota rail set into the lid.

    private static final int PAPER = 0xFFE9E0CE;
    private static final int FIBER = 0xFFDDD2BD;
    private static final int LACQUER = 0xFF1B1613;
    private static final int LACQUER_HI = 0xFF2B231E;
    private static final int CREAM = 0xFFF7F1E5;
    private static final int CREAM_WAIT = 0xFFFBEADB;
    private static final int CREAM_DONE = 0xFFEFF0E1;
    private static final int SUMI = 0xFF1E1A17;
    private static final int SUMI_MUTED = 0xFF857969;
    private static final int VERMILION = 0xFFC23B22;
    private static final int GOLD = 0xFFC9A45C;
    private static final int MATCHA = 0xFF5E7A4A;
    private static final RectF FRAME = new RectF(4f, 4f, 796f, 476f);

    @Override
    int backgroundColor() {
        return PAPER;
    }

    /** Two-character seal for a state, and whether it is filled (needs attention / done). */
    static String sealWord(String lane) {
        switch (lane) {
            case "ask":
                return "待批";
            case "wait":
                return "待复";
            case "fail":
                return "有误";
            case "run":
                return "进行";
            case "fresh":
                return "已成";
            default:
                return "已阅";
        }
    }

    static int sealColor(String lane) {
        switch (lane) {
            case "fresh":
            case "seen":
                return MATCHA;
            case "run":
                return SUMI_MUTED;
            default:
                return VERMILION;
        }
    }

    /** A square seal, chars stacked, filled or outlined. */
    private void seal(Canvas c, String lane, float right, float top, float size) {
        String w = sealWord(lane);
        int col = sealColor(lane);
        boolean solid = !"run".equals(lane);
        r.set(right - size, top, right, top + size);
        if (solid) {
            fill.setColor(col);
            c.drawRoundRect(r, 3f, 3f, fill);
        } else {
            stroke.setStrokeWidth(1.6f);
            stroke.setColor(col);
            c.drawRoundRect(r, 3f, 3f, stroke);
        }
        setText(size * 0.36f, Fonts.serif, solid ? CREAM : col);
        float cx = r.centerX();
        drawTextCentered(c, w.substring(0, 1), cx, r.top + size * 0.45f, size);
        drawTextCentered(c, w.substring(1), cx, r.top + size * 0.86f, size);
    }

    @Override
    boolean drawPage(Canvas c, long now) {
        if (!beginFrame(now)) {
            return false;
        }
        sheet.setColors(SUMI, SUMI_MUTED, CREAM, 0xFFE6DCCB, VERMILION);
        back.draw(c, FULL, backKey(), 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
        boolean fast = stepTiles();
        fast |= dx.step(dt) | dy.step(dt) | dw.step(dt) | dh.step(dt) | dAlpha.step(dt) | dPress.step(dt)
                | dPop.step(dt) | countRoll.step(dt) | stripPress.step(dt);
        dAlpha.target = 1f;

        drawStrip(c, now);
        drawDone(c, now);
        if (main == null) {
            drawEmpty(c);
        }
        Tile big = null;
        for (Tile t : tileOrder) {
            if (t.item == main && !t.leaving) {
                big = t;
            } else {
                drawBox(c, t, now);
            }
        }
        if (big != null) {
            drawBox(c, big, now);
        }
        fast |= confetti.draw(c, now);
        fast |= sheet.draw(c, now);
        fast |= prewarm(c, fast);
        return fast;
    }

    private void drawBox(Canvas c, Tile t, long now) {
        Item it = t.item;
        float a = t.alpha.value;
        if (a <= 0.01f || it == null) {
            return;
        }
        RectF b = t.rect();
        boolean isMain = it == main;
        float sx = Motion.pressScale(t.press.value), sy = sx;
        float vel = (t.w.velocity - t.h.velocity) / 4000f;
        sx *= 1f + Motion.clamp(vel, -0.03f, 0.03f);
        sy *= 1f - Motion.clamp(vel, -0.03f, 0.03f);
        int save = c.save();
        c.scale(sx, sy, b.centerX(), b.centerY());
        if (isMain && it.isAsk()) {
            c.translate(denyShake(now), 0f);
        }
        float rad = 8f;
        int target = it.isAsk() || "wait".equals(it.lane) ? CREAM_WAIT : "fresh".equals(it.lane) ? CREAM_DONE : CREAM;
        // A compartment lifted out of the box casts onto the lacquer.
        if (!t.settled()) {
            fill.setColor(Motion.withAlpha(0xFF000000, 0.35f * a));
            r.set(b);
            r.offset(0f, 5f);
            c.drawRoundRect(r, rad, rad, fill);
        }
        fill.setColor(Motion.withAlpha(t.bg(target), a));
        c.drawRoundRect(b, rad, rad, fill);
        // Inner shadow line at the top edge: the compartment sits below the lacquer rim.
        fill.setColor(Motion.withAlpha(0xFF000000, 0.08f * a));
        c.drawRect(b.left + rad, b.top, b.right - rad, b.top + 2f, fill);
        drawContent(c, t, a);
        if (isMain) {
            float m = Motion.clamp(t.morph.value, 0f, 1f);
            if (it.isAsk()) {
                placeButtons(b.left + 26f, b.right - 26f, b.bottom - 24f, 58f);
                drawButtons(c, it, a * m * (t.settled() ? 1f : 0.7f), now);
            } else if ("run".equals(it.lane)) {
                drawProgress(c, t, b, now, a * m);
            }
        }
        if (needsYou(it) && a > 0.5f) {
            float p = 0.5f + 0.5f * (float) Math.sin(now / 300.0);
            stroke.setStrokeWidth(2.5f);
            stroke.setColor(Motion.withAlpha(VERMILION, a * (0.3f + 0.6f * p)));
            r.set(b);
            r.inset(3f, 3f);
            c.drawRoundRect(r, rad - 2f, rad - 2f, stroke);
        }
        c.restoreToCount(save);
    }

    /** Steps as a row of ink dots; the current one breathes vermilion. Unknown length: a brush stroke. */
    private void drawProgress(Canvas c, Tile t, RectF b, long now, float a) {
        float left = b.left + 26f, right = b.right - 26f, cy = b.top + 226f;
        Scene.Job j = t.item.job;
        if (j != null && j.stepTotal > 0 && j.stepTotal <= 16) {
            int n = j.stepTotal;
            float gap = (right - left) / n;
            for (int i = 0; i < n; i++) {
                float x = left + gap * (i + 0.5f);
                if (i < j.stepDone) {
                    fill.setColor(Motion.withAlpha(SUMI, a));
                    c.drawCircle(x, cy, 6f, fill);
                } else if (i == j.stepDone) {
                    float p = 0.5f + 0.5f * (float) Math.sin(now / 260.0);
                    fill.setColor(Motion.withAlpha(VERMILION, a * (0.18f + 0.2f * p)));
                    c.drawCircle(x, cy, 6f + 6f * p, fill);
                    fill.setColor(Motion.withAlpha(VERMILION, a));
                    c.drawCircle(x, cy, 6f, fill);
                } else {
                    stroke.setStrokeWidth(1.5f);
                    stroke.setColor(Motion.withAlpha(SUMI_MUTED, a * 0.6f));
                    c.drawCircle(x, cy, 5.2f, stroke);
                }
                if (i < n - 1) {
                    fill.setColor(Motion.withAlpha(i < j.stepDone ? SUMI : 0xFFD9CEBB, a));
                    c.drawRect(x + 9f, cy - 0.75f, x + gap - 9f, cy + 0.75f, fill);
                }
            }
            return;
        }
        fill.setColor(Motion.withAlpha(0xFFE0D5C2, a));
        c.drawRect(left, cy - 1f, right, cy + 1f, fill);
        float ph = Motion.easeInOutSine(Math.abs(((now % 2600L) / 1300f) - 1f));
        float segW = (right - left) * 0.22f;
        float sx = left + (right - left - segW) * ph;
        fill.setColor(Motion.withAlpha(VERMILION, a));
        c.drawRoundRect(sx, cy - 2.5f, sx + segW, cy + 2.5f, 2.5f, 2.5f, fill);
    }

    private void drawDone(Canvas c, long now) {
        doneBox.set(dx.value, dy.value, dx.value + dw.value, dy.value + dh.value);
        if (doneBox.height() < 4f) {
            return;
        }
        float s = Motion.pressScale(dPress.value) * (1f + 0.05f * Motion.clamp(dPop.value, -1f, 1f));
        int save = c.save();
        c.scale(s, s, doneBox.centerX(), doneBox.centerY());
        boolean any = doneCount > 0;
        fill.setColor(Motion.withAlpha(any ? CREAM_DONE : CREAM, dAlpha.value));
        c.drawRoundRect(doneBox, 8f, 8f, fill);
        doneContent.set(0f, 0f, doneW, doneH);
        doneSprite.draw(c, doneContent, doneKey(), doneBox.left, doneBox.top,
                Math.min(1f, doneBox.width() / doneW), Math.min(1f, doneBox.height() / doneH), 0f, 0f, dAlpha.value, this);
        // The count in Bodoni, rolling like an odometer.
        float size = doneBox.height() > 110f ? 58f : 40f;
        setText(size, Fonts.bodoni, any ? SUMI : SUMI_MUTED);
        float digits = String.valueOf(Math.max(0, Math.round(countRoll.value))).length() * text.measureText("0");
        drawOdometer(c, Math.max(0f, countRoll.value), doneBox.left + 20f + digits / 2f,
                doneBox.top + 34f + size * 0.82f, dAlpha.value);
        // Hanko stamp once something is done, pressed in at an angle.
        if (any) {
            float cx = doneBox.right - 42f, cy = doneBox.top + 40f + size * 0.42f;
            c.save();
            c.rotate(-10f, cx, cy);
            float pop = 1f + 0.25f * Motion.clamp(dPop.value, -1f, 1f);
            c.scale(pop, pop, cx, cy);
            stroke.setStrokeWidth(2.5f);
            stroke.setColor(Motion.withAlpha(VERMILION, 0.9f * dAlpha.value));
            c.drawCircle(cx, cy, 24f, stroke);
            stroke.setStrokeWidth(1f);
            c.drawCircle(cx, cy, 19.5f, stroke);
            setText(20f, Fonts.serif, Motion.withAlpha(VERMILION, 0.9f * dAlpha.value));
            drawTextCentered(c, "済", cx, cy + 7f, 40f);
            c.restore();
        }
        c.restoreToCount(save);
    }

    private long doneKey() {
        long h = Sprite.mix(71L, doneW);
        h = Sprite.mix(h, doneH);
        h = Sprite.mix(h, (float) doneCount);
        h = Sprite.mix(h, (float) hidden);
        for (String s : doneTitles) {
            h = Sprite.mix(h, s);
        }
        return h;
    }

    /** A quota under 20 %: its gold letters glow red on the lid. */
    private void drawStrip(Canvas c, long now) {
        if (!lowQuota) {
            return;
        }
        float hb = Motion.heartbeat(now, 1800L);
        fill.setColor(Motion.withAlpha(VERMILION, 0.25f * hb));
        c.drawRect(STRIP.left, STRIP.bottom - 3f, STRIP.right, STRIP.bottom, fill);
    }

    private void drawEmpty(Canvas c) {
        r.set(G, TOP, G + 470f, BOTTOM);
        fill.setColor(CREAM);
        c.drawRoundRect(r, 8f, 8f, fill);
        setText(30f, Fonts.serif, SUMI);
        c.drawText(scene.offline ? scene.offlineNote : "今日无事", r.left + 28f, r.top + 76f, text);
        setText(16f, MEDIUM, SUMI_MUTED);
        c.drawText(scene.offline ? "连上后自动恢复" : "盒子空着，有 AI 开始干活就会装进来 · 今天完成 " + scene.today.done + " 件",
                r.left + 28f, r.top + 110f, text);
    }

    // ---- static parts -----------------------------------------------------------------------

    private long backKey() {
        long h = Sprite.mix(67L, (float) lastMinute);
        return quotaKey(h);
    }

    @Override
    void paintOther(Canvas c, int id) {
        if (id == ID_BACK) {
            paintBack(c);
        } else if (id == ID_DONE) {
            paintDone(c);
        }
    }

    private void paintBack(Canvas c) {
        c.drawColor(PAPER);
        // Washi fibres: short faint strokes, always the same.
        java.util.Random rnd = new java.util.Random(7);
        stroke.setStrokeWidth(1f);
        stroke.setColor(FIBER);
        for (int i = 0; i < 160; i++) {
            float x = rnd.nextFloat() * W, y = rnd.nextFloat() * H, l = 6f + rnd.nextFloat() * 18f;
            double ang = rnd.nextFloat() * Math.PI;
            c.drawLine(x, y, x + (float) Math.cos(ang) * l, y + (float) Math.sin(ang) * l, stroke);
        }
        // The lacquer box: deep black with a soft highlight along the top rim.
        fill.setColor(LACQUER);
        c.drawRoundRect(FRAME, 16f, 16f, fill);
        fill.setColor(LACQUER_HI);
        c.drawRoundRect(FRAME.left + 10f, FRAME.top + 2f, FRAME.right - 10f, FRAME.top + 5f, 2f, 2f, fill);
        // Gold lettering on the lid rail.
        List<Q> qs = quotaList(3);
        float right = STRIP.right - 16f;
        setText(16f, Fonts.bodoniText, GOLD);
        String clock = hhmm(nowSec());
        drawTextRight(c, clock, right, STRIP.centerY() + 6f, 80f);
        right -= text.measureText(clock) + 22f;
        String reset = resetNote();
        if (!reset.isEmpty()) {
            setText(12f, MEDIUM, 0xFF9C8457);
            drawTextRight(c, reset, right, STRIP.centerY() + 5f, 110f);
            right -= text.measureText(reset) + 22f;
        }
        float x = STRIP.left + 18f;
        if (qs.isEmpty()) {
            setText(13f, MEDIUM, 0xFF9C8457);
            c.drawText(scene != null && scene.offline ? "连上电脑后显示额度" : "暂无额度数据", x, STRIP.centerY() + 5f, text);
            return;
        }
        float w = (right - x) / qs.size();
        for (int i = 0; i < qs.size(); i++) {
            Q q = qs.get(i);
            float qx = x + i * w;
            float qw = w - 26f;
            setText(13f, MEDIUM, 0xFFB79A63);
            c.drawText(fit(q.name, qw - 56f), qx, STRIP.top + 22f, text);
            int gc = q.pct <= 20f ? 0xFFE2654C : GOLD;
            setText(11f, MEDIUM, gc);
            drawTextRight(c, "%", qx + qw, STRIP.top + 26f, 20f);
            setText(20f, Fonts.bodoniText, gc);
            drawTextRight(c, String.valueOf(Math.round(q.pct)), qx + qw - 11f, STRIP.top + 26f, 60f);
            fill.setColor(0xFF3A2F27);
            c.drawRect(qx, STRIP.top + 33f, qx + qw, STRIP.top + 34.5f, fill);
            fill.setColor(q.pct <= 20f ? 0xFFE2654C : GOLD);
            c.drawRect(qx, STRIP.top + 32.5f, qx + Math.max(3f, qw * Math.min(1f, q.pct / 100f)), STRIP.top + 35f, fill);
        }
    }

    private void paintDone(Canvas c) {
        boolean any = doneCount > 0;
        setText(13f, MEDIUM, any ? MATCHA : SUMI_MUTED);
        c.drawText(any ? "已完成 · 点一下全部收下" : "已完成", 20f, 26f, text);
        float size = doneH > 110f ? 58f : 40f;
        float y = 34f + size + 22f;
        setText(14f, MEDIUM, SUMI_MUTED);
        if (!any) {
            c.drawText(fit("今天完成了 " + (scene == null ? 0 : scene.today.done) + " 件", doneW - 40f), 20f, y, text);
        }
        float stop = hidden > 0 ? doneH - 34f : doneH - 12f;
        setText(14f, Fonts.serif, SUMI);
        for (String t : doneTitles) {
            if (y > stop) {
                break;
            }
            c.drawText(fit(t, doneW - 40f), 20f, y, text);
            y += 22f;
        }
        if (hidden > 0 && doneH > 80f) {
            setText(12f, MEDIUM, SUMI_MUTED);
            drawTextRight(c, "还有 " + hidden + " 件在做 ›", doneW - 18f, doneH - 14f, doneW - 30f);
        }
    }

    @Override
    void paintContent(Canvas c, Item it, int v, float w, float h) {
        String agent = agentOf(it).toUpperCase(java.util.Locale.US);
        String ws = it.isAsk() ? it.ap.ws : it.job.ws;
        if (v == BIG) {
            // Header: a vermilion tick, the agent in spaced Bodoni capitals, the seal on the right.
            fill.setColor(agentColor(agentOf(it), pal));
            c.drawRect(26f, 22f, 29f, 40f, fill);
            setText(14f, Fonts.bodoniText, SUMI);
            text.setLetterSpacing(0.12f);
            c.drawText(fit(agent, w - 200f), 38f, 37f, text);
            text.setLetterSpacing(0f);
            if (ws != null && !ws.isEmpty()) {
                setText(13f, MEDIUM, SUMI_MUTED);
                c.drawText(fit(ws, w - 150f), 38f, 58f, text);
            }
            seal(c, it.lane, w - 24f, 20f, 40f);
            // Headline in 宋体.
            setText(it.isAsk() ? 28f : 29f, Fonts.serif, SUMI);
            lines.clear();
            wrapWords(text, headline(it), w - 52f, 2, lines);
            float y = 104f;
            for (String l : lines) {
                c.drawText(l, 26f, y, text);
                y += 40f;
            }
            setText(15f, MEDIUM, it.isAsk() ? VERMILION : "fresh".equals(it.lane) ? MATCHA : SUMI_MUTED);
            c.drawText(fit(meta(it), w - 52f), 26f, y - 6f, text);
            if (it.isAsk()) {
                String sum = it.ap.summary == null || it.ap.summary.isEmpty() ? "（没有更多细节，回电脑上看）" : it.ap.summary.replace('\n', ' ');
                setText(16f, Fonts.mono, CREAM);
                lines.clear();
                wrapWords(text, "$ " + sum, w - 84f, h - y > 210f ? 4 : 3, lines);
                float bh = 24f + lines.size() * 23f;
                r.set(26f, y + 12f, w - 26f, y + 12f + bh);
                fill.setColor(LACQUER);
                c.drawRoundRect(r, 4f, 4f, fill);
                float ly = r.top + 16f + 14f;
                for (String l : lines) {
                    c.drawText(l, r.left + 16f, ly, text);
                    ly += 23f;
                }
                return;
            }
            // Facts at the bottom, under a hairline.
            float by = h - 28f;
            Scene.Job j = it.job;
            String task = taskName(it);
            if ("fresh".equals(it.lane)) {
                setText(17f, Fonts.serif, MATCHA);
                c.drawText("点一下，收进盒底", 26f, by, text);
                by -= 34f;
            } else if ("fail".equals(it.lane)) {
                setText(16f, Fonts.serif, VERMILION);
                c.drawText("点开看看出了什么事", 26f, by, text);
                by -= 32f;
            }
            setText(14f, MEDIUM, SUMI_MUTED);
            if (!task.isEmpty() && !task.equals(headline(it))) {
                c.drawText(fit("任务  " + task, w - 52f), 26f, by, text);
                by -= 24f;
            }
            if (j.stepTotal > 0 && j.stepCur != null && !j.stepCur.isEmpty() && "run".equals(it.lane)) {
                c.drawText(fit("这一步  " + j.stepCur, w - 52f), 26f, by, text);
                by -= 24f;
            }
            if (!doing(it).isEmpty()) {
                setText(14f, Fonts.mono, SUMI);
                c.drawText(fit("▸ " + doing(it), w - 52f), 26f, by, text);
                by -= 24f;
            }
            fill.setColor(0xFFE2D8C6);
            c.drawRect(26f, by - 8f, w - 26f, by - 7f, fill);
            if ("run".equals(it.lane) && j.stepTotal > 0) {
                setText(13f, Fonts.bodoniTextItalic, SUMI_MUTED);
                c.drawText("step " + Math.min(j.stepDone + 1, j.stepTotal) + " of " + j.stepTotal, 26f, 202f, text);
            }
        } else {
            fill.setColor(agentColor(agentOf(it), pal));
            c.drawRect(18f, 18f, 20.5f, 32f, fill);
            setText(12f, Fonts.bodoniText, SUMI);
            text.setLetterSpacing(0.1f);
            c.drawText(fit(agent, w - 80f), 27f, 30f, text);
            text.setLetterSpacing(0f);
            seal(c, it.lane, w - 16f, 14f, 30f);
            setText(18f, Fonts.serif, SUMI);
            lines.clear();
            int maxLines = h > 140f ? 3 : h > 104f ? 2 : 1;
            wrapWords(text, headline(it), w - 34f, maxLines, lines);
            float y = 64f;
            for (String l : lines) {
                c.drawText(l, 18f, y, text);
                y += 25f;
            }
            if (h - y > 8f) {
                setText(12f, MEDIUM, "run".equals(it.lane) ? SUMI_MUTED : sealColor(it.lane));
                c.drawText(fit(meta(it), w - 34f), 18f, Math.min(h - 14f, y + 4f), text);
            }
        }
    }

    /** Lacquer buttons: ink outline for 拒绝, vermilion for 允许. */
    @Override
    protected void drawButton(Canvas c, RectF b, String label, int color, boolean solid, float press,
                              boolean chosen, float alpha) {
        float s = Motion.pressScale(press);
        int save = c.save();
        c.scale(s, s, b.centerX(), b.centerY());
        boolean allow = color == GREEN;
        if (solid || chosen) {
            fill.setColor(Motion.withAlpha(allow ? VERMILION : SUMI, alpha));
            c.drawRoundRect(b, 6f, 6f, fill);
        } else {
            stroke.setStrokeWidth(1.8f);
            stroke.setColor(Motion.withAlpha(SUMI, alpha));
            r.set(b);
            r.inset(1f, 1f);
            c.drawRoundRect(r, 6f, 6f, stroke);
        }
        setText(22f, Fonts.serif, Motion.withAlpha(solid || chosen ? CREAM : SUMI, alpha));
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
        if (doneBox.contains(vx, vy)) {
            doneDown = true;
            Motion.pressDown(dPress);
        } else if (STRIP.contains(vx, vy)) {
            stripDown = true;
            Motion.pressDown(stripPress);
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
        if (doneDown) {
            doneDown = false;
            Motion.pressUp(dPress);
        }
        if (stripDown) {
            stripDown = false;
            Motion.pressUp(stripPress);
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
        if (doneBox.contains(vx, vy)) {
            if (doneCount > 0) {
                ackAll(doneBox.centerX(), doneBox.top + 20f, doneBox.width() * 0.6f);
            } else if (hidden > 0) {
                sheet.show(scene, "*");
            } else {
                sfx(Sfx.BOOP, 0.9f);
                dPop.velocity = 5f;
            }
            return true;
        }
        Tile t = tileAt(vx, vy);
        if (t != null) {
            if (t.item == main) {
                if ("fresh".equals(t.item.lane)) {
                    RectF b = t.rect();
                    ack(t.item, b.centerX(), b.centerY());
                } else if (!openSheet(t.item)) {
                    sfx(Sfx.BOOP, 1f);
                }
            } else {
                sfx(Sfx.POP, 1.15f);
                pin(t.item.id);
            }
            return true;
        }
        if (STRIP.contains(vx, vy) && host != null) {
            sfx(Sfx.BOOP, 1f);
            host.sendAction("local:page:quota");
            return true;
        }
        return false;
    }
}
