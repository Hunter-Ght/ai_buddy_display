package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.RectF;
import android.graphics.Shader;

import java.util.List;

/**
 * 放大镜列表: every job in one column, like the Dock's magnification turned on its side — the item
 * in the middle is magnified into a full card, its neighbours shrink and fade with distance.
 * However many jobs there are, the list never gets crowded: far items are just slim rows.
 *
 * <ul>
 *   <li>drag the list up / down: each item swells as it passes the middle and shrinks again; let
 *       go and it settles on the nearest one with a soft "tick" (flings carry on with inertia);</li>
 *   <li>a permission request scrolls itself into the middle, 拒绝 / 允许 on the card;</li>
 *   <li>tap a slim row to bring it to the middle; tap the middle card for details (or to take it
 *       when it has just finished).</li>
 * </ul>
 *
 * <p>Every item has two recorded faces (card and row); a frame only computes positions and
 * blends those textures, so dragging costs a few blits, not text layout.
 */
final class LensPage extends DeckPage {
    private static final int BIG = 0;
    private static final int SMALL = 1;
    private static final float BIG_W = 744f;
    private static final float BIG_H = 236f;
    private static final float ROW_W = 580f;
    private static final float ROW_H = 58f;
    private static final float GAP = 10f;
    private static final float CY = 236f;
    private static final float LIST_TOP = 44f;
    private static final float LIST_BOTTOM = 420f;
    /** Drag distance that moves the list by one item. */
    private static final float STEP_PX = 104f;
    private static final RectF HEAD = new RectF(0f, 0f, W, LIST_TOP);
    private static final RectF FOOT = new RectF(0f, LIST_BOTTOM, W, H);
    private static final int ID_HEAD = 1;
    private static final int ID_FOOT = 2;

    private final Sprite head;
    private final Sprite foot;
    private final Motion.Spring scroll = new Motion.Spring(0f, 150f, 22f);
    private boolean dragging;
    private float lastDragY;
    private int lastTick = Integer.MIN_VALUE;
    private Tile pressedTile;
    private float[] ys = new float[8];
    private float[] hs = new float[8];
    private float[] ks = new float[8];
    private LinearGradient headShade;
    private LinearGradient footShade;
    private int shadeBg;

    LensPage(Context context, AssetStore store) {
        super(context, store);
        head = new Sprite(this, "lens-head", ID_HEAD, 0);
        foot = new Sprite(this, "lens-foot", ID_FOOT, 0);
    }

    @Override
    void skinChanged() {
        head.invalidate();
        foot.invalidate();
        invalidateTiles();
    }

    // ---- layout -----------------------------------------------------------------------------

    private int mainIndex() {
        return main == null ? 0 : Math.max(0, items.indexOf(main));
    }

    @Override
    void layout(boolean animate) {
        beginTiles();
        for (int i = 0; i < items.size(); i++) {
            Tile t = tileFor(items.get(i), 2, 200f, 24f);
            boolean isNew = t.variant < 0;
            t.target(0f, 0f, BIG_W, BIG_H, BIG, false);
            t.vw[SMALL] = ROW_W;
            t.vh[SMALL] = ROW_H;
            t.slot = i;
            t.alpha.target = 1f;
            if (isNew) {
                t.alpha.snap(animate ? 0f : 1f);
            }
            t.aux.target = Math.max(0f, progress(t.item));
            if (isNew) {
                t.aux.snap(t.aux.target);
            }
        }
        endTiles(animate);
        // The main item always sits in the middle.
        float target = mainIndex();
        if (!dragging) {
            if (animate) {
                scroll.target = target;
            } else {
                scroll.snap(target);
            }
        }
        if (ys.length < items.size()) {
            int n = items.size() + 8;
            ys = new float[n];
            hs = new float[n];
            ks = new float[n];
        }
    }

    @Override
    void entered() {
        scroll.value = scroll.target - 0.6f;
        for (Tile t : tileOrder) {
            t.alpha.value = 0f;
        }
        invalidate();
    }

    // ---- frame ------------------------------------------------------------------------------

    /** Magnification of an item at distance {@code d} (in items) from the middle. */
    private static float mag(float d) {
        return (float) Math.exp(-d * d * 1.5f);
    }

    private void positions() {
        int n = items.size();
        float pos = scroll.value;
        for (int i = 0; i < n; i++) {
            float kk = mag(i - pos);
            ks[i] = kk;
            hs[i] = ROW_H + (BIG_H - ROW_H) * kk;
        }
        if (n == 0) {
            return;
        }
        // Anchor: the item nearest the middle, offset by how far between items we are.
        int base = Math.round(Motion.clamp(pos, 0f, n - 1));
        float frac = pos - base;
        float span = frac >= 0f ? (base + 1 < n ? hs[base] / 2f + hs[base + 1] / 2f + GAP : hs[base] + GAP)
                : (base - 1 >= 0 ? hs[base] / 2f + hs[base - 1] / 2f + GAP : hs[base] + GAP);
        ys[base] = CY - frac * span;
        for (int i = base + 1; i < n; i++) {
            ys[i] = ys[i - 1] + hs[i - 1] / 2f + hs[i] / 2f + GAP;
        }
        for (int i = base - 1; i >= 0; i--) {
            ys[i] = ys[i + 1] - hs[i + 1] / 2f - hs[i] / 2f - GAP;
        }
    }

    @Override
    boolean drawPage(Canvas c, long now) {
        if (!beginFrame(now)) {
            return false;
        }
        sheet.setColors(INK, GREY, SHEET, 0xFFE8E3D8, ORANGE);
        boolean fast = stepTiles();
        if (!dragging) {
            fast |= scroll.step(dt);
            // Snap to an item when a fling slows down near one.
            if (!fast && main != null && items.size() > 0) {
                int idx = Math.round(Motion.clamp(scroll.value, 0f, items.size() - 1));
                if (items.get(idx) != main) {
                    pinned = items.get(idx).id;
                    relayout();
                }
            }
        }
        tickIfCrossed();
        positions();
        if (items.isEmpty()) {
            drawEmpty(c);
        }
        // Far items first so the magnified one is on top.
        int n = items.size();
        int center = n == 0 ? 0 : Math.round(Motion.clamp(scroll.value, 0f, n - 1));
        for (int dist = n; dist >= 0; dist--) {
            if (center - dist >= 0) {
                drawItem(c, center - dist, now);
            }
            if (dist > 0 && center + dist < n) {
                drawItem(c, center + dist, now);
            }
        }
        drawShades(c);
        head.draw(c, HEAD, headKey(), 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
        foot.draw(c, FOOT, footKey(), 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
        drawRail(c);
        fast |= confetti.draw(c, now);
        fast |= sheet.draw(c, now);
        fast |= prewarm(c, fast || dragging);
        return fast || dragging;
    }

    private void tickIfCrossed() {
        int idx = Math.round(scroll.value);
        if (idx != lastTick) {
            if (lastTick != Integer.MIN_VALUE && idx >= 0 && idx < items.size()) {
                sfx(Sfx.TICK, 1.1f + 0.05f * (idx % 4));
            }
            lastTick = idx;
        }
    }

    private final RectF box = new RectF();

    // ---- look: a Swiss magazine's table of contents ---------------------------------------------
    // Warm paper, black ink, one accent (international orange), Bodoni index numbers, 思源宋体
    // headlines, mono captions; rows are separated by hairlines, not boxed in cards.

    private static final int PAPER = 0xFFF3F0E8;
    private static final int SHEET = 0xFFFBF9F4;
    private static final int INK = 0xFF111111;
    private static final int GREY = 0xFF8C877C;
    private static final int HAIR = 0xFFD6D0C3;
    private static final int ORANGE = 0xFFFF5A1F;
    private static final int ASK_TINT = 0xFFFFE9DD;

    @Override
    int backgroundColor() {
        return PAPER;
    }

    /** State as a caption: a small square + capital word. */
    static int stateInk(String lane) {
        switch (lane) {
            case "ask":
            case "wait":
            case "fail":
                return ORANGE;
            case "run":
                return INK;
            default:
                return GREY;
        }
    }

    static String stateWord(String lane) {
        switch (lane) {
            case "ask":
                return "APPROVE · 等你批准";
            case "wait":
                return "WAITING · 等你确认";
            case "fail":
                return "ERROR · 出错了";
            case "run":
                return "RUNNING · 在干活";
            case "fresh":
                return "DONE · 完成";
            default:
                return "FILED · 已收下";
        }
    }

    private void drawItem(Canvas c, int i, long now) {
        if (i >= items.size()) {
            return;
        }
        Item it = items.get(i);
        Tile t = tiles.get(it.id);
        if (t == null) {
            return;
        }
        float kk = ks[i], h = hs[i];
        float y = ys[i];
        if (y + h / 2f < 0f || y - h / 2f > H) {
            return;
        }
        float w = ROW_W + (BIG_W - ROW_W) * kk;
        float s = Motion.pressScale(t.press.value);
        box.set(400f - w / 2f, y - h / 2f, 400f + w / 2f, y + h / 2f);
        t.x.snap(box.left);
        t.y.snap(box.top);
        t.w.snap(w);
        t.h.snap(h);
        float a = t.alpha.value * (0.4f + 0.6f * kk);
        if ("seen".equals(it.lane)) {
            a *= 0.6f;
        }
        int save = c.save();
        if (s != 1f) {
            c.scale(s, s, box.centerX(), box.centerY());
        }
        boolean isMain = it == main && kk > 0.9f;
        if (isMain && it.isAsk()) {
            c.translate(denyShake(now), 0f);
        }
        // The magnified entry sits on a lighter sheet with a heavy ink rule on top; rows are
        // just hairlines.
        float sheetA = smooth(0.35f, 0.85f, kk);
        if (sheetA > 0.01f) {
            fill.setColor(Motion.withAlpha(t.bg(it.isAsk() ? ASK_TINT : SHEET), a * sheetA));
            c.drawRect(box, fill);
            fill.setColor(Motion.withAlpha(needsYou(it) ? ORANGE : INK, a * sheetA));
            c.drawRect(box.left, box.top, box.right, box.top + 3f, fill);
        }
        fill.setColor(Motion.withAlpha(HAIR, a * (1f - sheetA)));
        c.drawRect(box.left, box.bottom + GAP / 2f - 0.5f, box.right, box.bottom + GAP / 2f + 0.5f, fill);

        float big = smooth(0.46f, 0.8f, kk);
        float row = 1f - smooth(0.26f, 0.54f, kk);
        if (row > 0.01f) {
            float sc = Math.min(1.15f, Math.min(w / ROW_W, h / ROW_H));
            drawFace(c, t, SMALL, box.left + (w - ROW_W * sc) / 2f, box.top + (h - ROW_H * sc) / 2f, sc, a * row);
        }
        if (big > 0.01f) {
            float sc = Math.min(w / BIG_W, h / BIG_H);
            drawFace(c, t, BIG, box.left, box.top, sc, a * big);
        }
        if (isMain && it.isAsk()) {
            placeButtons(box.left + 170f, box.right - 24f, box.bottom - 16f, 48f);
            drawButtons(c, it, a * smooth(0.9f, 1f, kk), now);
        } else if (isMain && "run".equals(it.lane)) {
            drawProgress(c, t, box, now, a * smooth(0.85f, 1f, kk));
        }
        if (needsYou(it) && kk > 0.5f && a > 0.4f) {
            // The big index number's orange square pulses instead of an outline.
            float p = 0.5f + 0.5f * (float) Math.sin(now / 280.0);
            fill.setColor(Motion.withAlpha(ORANGE, a * (0.4f + 0.6f * p)));
            c.drawRect(box.left + 26f, box.top + 22f, box.left + 36f, box.top + 32f, fill);
        } else if ("run".equals(it.lane) && kk < 0.5f) {
            float p = (now % 1400L) / 1400f;
            fill.setColor(Motion.withAlpha(INK, a * (1f - p) * 0.8f));
            c.drawRect(box.right - 24f, box.centerY() - 3f, box.right - 18f, box.centerY() + 3f, fill);
        }
        c.restoreToCount(save);
    }

    private final RectF faceBox = new RectF();

    private void drawFace(Canvas c, Tile t, int v, float x, float y, float sc, float alpha) {
        // Move the tile's origin so the shared sprite drawing lands at (x, y) with scale sc.
        float ox = t.x.value, oy = t.y.value, ow = t.w.value, oh = t.h.value;
        t.x.value = x;
        t.y.value = y;
        t.w.value = t.vw[v] * sc;
        t.h.value = t.vh[v] * sc;
        drawVariant(c, t, v, alpha);
        t.x.value = ox;
        t.y.value = oy;
        t.w.value = ow;
        t.h.value = oh;
    }

    private static float smooth(float e0, float e1, float x) {
        float t = Motion.clamp((x - e0) / (e1 - e0), 0f, 1f);
        return t * t * (3f - 2f * t);
    }

    /** A two-point ink line with an orange head along the magnified running entry. */
    private void drawProgress(Canvas c, Tile t, RectF b, long now, float a) {
        if (a <= 0.01f) {
            return;
        }
        float left = b.left + 170f, right = b.right - 26f, y = b.bottom - 24f;
        fill.setColor(Motion.withAlpha(HAIR, a));
        c.drawRect(left, y - 1f, right, y + 1f, fill);
        float p = progress(t.item);
        if (p >= 0f) {
            float x = left + (right - left) * Motion.clamp(t.aux.value, 0f, 1f);
            fill.setColor(Motion.withAlpha(INK, a));
            c.drawRect(left, y - 1f, x, y + 1f, fill);
            float pulse = 0.5f + 0.5f * (float) Math.sin(now / 260.0);
            fill.setColor(Motion.withAlpha(ORANGE, a));
            c.drawRect(x - 4f, y - 4f - pulse, x + 4f, y + 4f + pulse, fill);
        } else {
            float ph = Motion.easeInOutSine(Math.abs(((now % 2400L) / 1200f) - 1f));
            float segW = (right - left) * 0.18f;
            float sx = left + (right - left - segW) * ph;
            fill.setColor(Motion.withAlpha(INK, a));
            c.drawRect(sx, y - 1.5f, sx + segW, y + 1.5f, fill);
        }
    }

    /** Fades where the list slides under the header and the quota bar. */
    private void drawShades(Canvas c) {
        if (headShade == null || shadeBg != PAPER) {
            shadeBg = PAPER;
            headShade = new LinearGradient(0f, LIST_TOP, 0f, LIST_TOP + 28f, PAPER, PAPER & 0x00FFFFFF, Shader.TileMode.CLAMP);
            footShade = new LinearGradient(0f, LIST_BOTTOM - 30f, 0f, LIST_BOTTOM, PAPER & 0x00FFFFFF, PAPER, Shader.TileMode.CLAMP);
        }
        fill.setShader(headShade);
        c.drawRect(0f, LIST_TOP, W, LIST_TOP + 28f, fill);
        fill.setShader(footShade);
        c.drawRect(0f, LIST_BOTTOM - 30f, W, LIST_BOTTOM, fill);
        fill.setShader(null);
    }

    /** Index rail on the right: a tick per entry, the current one long and orange. */
    private void drawRail(Canvas c) {
        int n = items.size();
        if (n < 2) {
            return;
        }
        float step = Math.min(16f, 220f / n);
        float top = CY - step * (n - 1) / 2f;
        for (int i = 0; i < n; i++) {
            float kk = ks[i];
            float y = top + i * step;
            boolean cur = kk > 0.5f;
            fill.setColor(cur ? ORANGE : Motion.withAlpha(INK, 0.35f));
            c.drawRect(786f - 6f - 10f * kk, y - 0.75f, 786f, y + 0.75f, fill);
        }
    }

    private void drawEmpty(Canvas c) {
        setText(64f, Fonts.bodoni, INK);
        c.drawText("00", 40f, CY + 22f, text);
        setText(30f, Fonts.serif, INK);
        c.drawText(scene.offline ? scene.offlineNote : "目录是空的", 170f, CY - 4f, text);
        setText(13f, Fonts.mono, GREY);
        c.drawText(scene.offline ? "连上后自动恢复" : "有 AI 开始干活，会按轻重缓急排进来 · 今天完成 " + scene.today.done,
                172f, CY + 24f, text);
    }

    // ---- static parts -----------------------------------------------------------------------

    private long headKey() {
        long h = Sprite.mix(79L, (float) lastMinute);
        h = Sprite.mix(h, (float) items.size());
        h = Sprite.mix(h, (float) (countLane("wait") + countLane("ask")));
        h = Sprite.mix(h, (float) countLane("run"));
        h = Sprite.mix(h, (float) countLane("fresh"));
        return h;
    }

    private long footKey() {
        return quotaKey(Sprite.mix(83L, resetNote()));
    }

    @Override
    void paintOther(Canvas c, int id) {
        if (id == ID_HEAD) {
            fill.setColor(PAPER);
            c.drawRect(HEAD, fill);
            setText(11f, Fonts.monoBold, INK);
            text.setLetterSpacing(0.16f);
            c.drawText("INDEX", 28f, 27f, text);
            text.setLetterSpacing(0f);
            setText(24f, Fonts.bodoniText, INK);
            String n = items.size() < 10 ? "0" + items.size() : String.valueOf(items.size());
            c.drawText(n, 84f, 30f, text);
            float x = 84f + text.measureText(n) + 20f;
            x = caption(c, x, countLane("wait") + countLane("ask"), "等你", ORANGE);
            x = caption(c, x, countLane("run"), "在跑", INK);
            caption(c, x, countLane("fresh"), "完成", GREY);
            setText(24f, Fonts.bodoniText, INK);
            drawTextRight(c, hhmm(nowSec()), 772f, 30f, 100f);
            fill.setColor(INK);
            c.drawRect(28f, 40f, 772f, 41f, fill);
        } else if (id == ID_FOOT) {
            fill.setColor(PAPER);
            c.drawRect(FOOT, fill);
            fill.setColor(INK);
            c.drawRect(28f, FOOT.top + 4f, 772f, FOOT.top + 5f, fill);
            List<Q> qs = quotaList(3);
            String reset = resetNote();
            float x = 28f, right = 772f;
            if (!reset.isEmpty()) {
                setText(11f, Fonts.mono, GREY);
                drawTextRight(c, reset, right, FOOT.top + 38f, 110f);
                right -= text.measureText(reset) + 24f;
            }
            if (qs.isEmpty()) {
                setText(12f, Fonts.mono, GREY);
                c.drawText(scene != null && scene.offline ? "连上电脑后显示额度" : "暂无额度数据", x, FOOT.top + 38f, text);
                return;
            }
            float w = (right - x) / qs.size();
            for (int i = 0; i < qs.size(); i++) {
                Q q = qs.get(i);
                float qx = x + i * w, qw = w - 24f;
                boolean low = q.pct <= 20f;
                setText(11f, Fonts.monoBold, low ? ORANGE : INK);
                text.setLetterSpacing(0.08f);
                c.drawText(fit(q.name.toUpperCase(java.util.Locale.US), qw - 60f), qx, FOOT.top + 26f, text);
                text.setLetterSpacing(0f);
                setText(26f, Fonts.bodoniText, low ? ORANGE : INK);
                String v = String.valueOf(Math.round(q.pct));
                float vw = text.measureText(v);
                drawTextRight(c, v, qx + qw - 12f, FOOT.top + 40f, 60f);
                setText(11f, Fonts.mono, low ? ORANGE : GREY);
                c.drawText("%", qx + qw - 10f, FOOT.top + 40f, text);
                fill.setColor(HAIR);
                c.drawRect(qx, FOOT.top + 36f, qx + qw - 20f - vw, FOOT.top + 37f, fill);
                fill.setColor(low ? ORANGE : INK);
                c.drawRect(qx, FOOT.top + 35f, qx + Math.max(2f, (qw - 20f - vw) * Math.min(1f, q.pct / 100f)),
                        FOOT.top + 38f, fill);
            }
        }
    }

    private float caption(Canvas c, float x, int n, String label, int color) {
        if (n <= 0) {
            return x;
        }
        fill.setColor(color);
        c.drawRect(x, 19f, x + 7f, 26f, fill);
        setText(12f, Fonts.mono, color);
        String s = n + " " + label;
        c.drawText(s, x + 12f, 27f, text);
        return x + 12f + text.measureText(s) + 18f;
    }

    @Override
    long extraKey(Tile t, int v, long h) {
        return Sprite.mix(h, (long) t.slot);
    }

    @Override
    void paintContent(Canvas c, Item it, int v, float w, float h) {
        Tile t = tiles.get(it.id);
        int idx = t == null ? 0 : t.slot + 1;
        String no = idx < 10 ? "0" + idx : String.valueOf(idx);
        if (v == BIG) {
            // Left column: the index number, huge.
            setText(92f, Fonts.bodoni, needsYou(it) ? ORANGE : INK);
            c.drawText(no, 22f, 120f, text);
            setText(11f, Fonts.monoBold, stateInk(it.lane));
            text.setLetterSpacing(0.06f);
            c.drawText(stateWord(it.lane), 26f, 152f, text);
            text.setLetterSpacing(0f);
            // Right column.
            float x = 170f, cw = w - x - 26f;
            String ws = it.isAsk() ? it.ap.ws : it.job.ws;
            setText(11f, Fonts.monoBold, INK);
            text.setLetterSpacing(0.14f);
            String who = agentOf(it).toUpperCase(java.util.Locale.US);
            c.drawText(fit(who, 260f), x, 36f, text);
            float ww = Math.min(260f, text.measureText(who));
            text.setLetterSpacing(0f);
            if (ws != null && !ws.isEmpty()) {
                setText(11f, Fonts.mono, GREY);
                c.drawText(fit("— " + ws, cw - ww - 20f), x + ww + 12f, 36f, text);
            }
            setText(it.isAsk() ? 28f : 30f, Fonts.serif, INK);
            lines.clear();
            wrapWords(text, headline(it), cw, it.isAsk() ? 1 : 2, lines);
            float y = 78f;
            for (String l : lines) {
                c.drawText(l, x, y, text);
                y += 38f;
            }
            setText(12f, Fonts.mono, it.isAsk() ? ORANGE : GREY);
            c.drawText(fit(meta(it), cw), x, y - 8f, text);
            if (it.isAsk()) {
                String sum = it.ap.summary == null || it.ap.summary.isEmpty() ? "（没有更多细节，回电脑上看）" : it.ap.summary.replace('\n', ' ');
                setText(15f, Fonts.mono, INK);
                c.drawText(fit("$ " + sum, cw), x, y + 22f, text);
                return;
            }
            float fy = y + 20f;
            if (!doing(it).isEmpty()) {
                setText(13f, Fonts.mono, INK);
                c.drawText(fit("▸ " + doing(it), cw), x, fy, text);
                fy += 22f;
            }
            Scene.Job j = it.job;
            if ("run".equals(it.lane) && j.stepTotal > 0 && j.stepCur != null && !j.stepCur.isEmpty()) {
                setText(13f, MEDIUM, GREY);
                c.drawText(fit("这一步：" + j.stepCur, cw), x, fy, text);
            }
            String hint = "fresh".equals(it.lane) ? "点一下收下 →" : "fail".equals(it.lane) ? "点开看出了什么事 →"
                    : "wait".equals(it.lane) ? "回电脑上回复它" : "";
            if (!hint.isEmpty()) {
                setText(15f, Fonts.serif, "fresh".equals(it.lane) ? INK : ORANGE);
                c.drawText(hint, x, h - 22f, text);
            }
        } else {
            setText(22f, Fonts.bodoniText, needsYou(it) ? ORANGE : INK);
            c.drawText(no, 14f, h / 2f + 8f, text);
            String sw = stateWord(it.lane);
            int cut = sw.indexOf(" · ");
            String tag = cut > 0 ? sw.substring(cut + 3) : sw;
            setText(11f, Fonts.mono, stateInk(it.lane));
            float tw = text.measureText(tag);
            c.drawText(tag, w - 14f - tw, h / 2f + 4f, text);
            fill.setColor(stateInk(it.lane));
            c.drawRect(w - 26f - tw, h / 2f - 4f, w - 20f - tw, h / 2f + 2f, fill);
            setText(17f, MEDIUM, INK);
            c.drawText(fit(headline(it), w - 90f - tw - 30f), 62f, h / 2f + 6f, text);
        }
    }

    /** Swiss buttons: hard corners, 拒绝 as an ink outline, 允许 as solid orange. */
    @Override
    protected void drawButton(Canvas c, RectF b, String label, int color, boolean solid, float press,
                              boolean chosen, float alpha) {
        float s = Motion.pressScale(press);
        int save = c.save();
        c.scale(s, s, b.centerX(), b.centerY());
        boolean allow = color == GREEN;
        if (solid || chosen) {
            fill.setColor(Motion.withAlpha(allow ? ORANGE : INK, alpha));
            c.drawRect(b, fill);
        } else {
            stroke.setStrokeWidth(1.5f);
            stroke.setColor(Motion.withAlpha(INK, alpha));
            r.set(b);
            r.inset(0.75f, 0.75f);
            c.drawRect(r, stroke);
        }
        setText(19f, Fonts.serif, Motion.withAlpha(solid || chosen ? 0xFFFFFFFF : INK, alpha));
        drawTextCentered(c, label, b.centerX(), b.centerY() + 7f, b.width() - 12f);
        c.restoreToCount(save);
    }

    // ---- touch ------------------------------------------------------------------------------

    private int indexAt(float vx, float vy) {
        for (int i = 0; i < items.size(); i++) {
            float w = ROW_W + (BIG_W - ROW_W) * ks[i];
            if (Math.abs(vy - ys[i]) <= hs[i] / 2f + GAP / 2f && Math.abs(vx - 400f) <= w / 2f
                    && vy > LIST_TOP && vy < LIST_BOTTOM) {
                return i;
            }
        }
        return -1;
    }

    @Override
    void onPress(float vx, float vy) {
        if (sheet.press(vx, vy) || buttonsPress(vx, vy)) {
            invalidate();
            return;
        }
        // A finger on a moving list stops it.
        if (!scroll.atRest()) {
            scroll.target = Math.round(scroll.value);
        }
        int i = indexAt(vx, vy);
        if (i >= 0) {
            pressedTile = tiles.get(items.get(i).id);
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
        int i = indexAt(vx, vy);
        if (i >= 0) {
            Item it = items.get(i);
            if (it == main && ks[i] > 0.9f) {
                if ("fresh".equals(it.lane)) {
                    ack(it, 400f, ys[i]);
                } else if (!openSheet(it)) {
                    sfx(Sfx.BOOP, 1f);
                }
            } else {
                pin(it.id);
            }
            return true;
        }
        if (FOOT.contains(vx, vy) && host != null) {
            sfx(Sfx.BOOP, 1f);
            host.sendAction("local:page:quota");
            return true;
        }
        return false;
    }

    /** Vertical drags on the list scroll it (start on the header or quota bar to change theme). */
    @Override
    boolean onDragStart(float vx, float vy, float dx, float dy) {
        if (sheet.isOpen()) {
            return true;
        }
        if (Math.abs(dy) <= Math.abs(dx) || vy < LIST_TOP || vy > LIST_BOTTOM || items.size() < 2) {
            return false;
        }
        dragging = true;
        lastDragY = vy;
        scroll.velocity = 0f;
        if (pressedTile != null) {
            Motion.pressUp(pressedTile.press);
            pressedTile = null;
        }
        return true;
    }

    @Override
    void onOwnedMove(float vx, float vy) {
        if (!dragging) {
            return;
        }
        float d = (vy - lastDragY) / STEP_PX;
        lastDragY = vy;
        float v = scroll.value - d;
        // Rubber band past the ends.
        float lo = 0f, hi = items.size() - 1;
        if (v < lo) {
            v = scroll.value - d * 0.35f;
        } else if (v > hi) {
            v = scroll.value - d * 0.35f;
        }
        scroll.snap(v);
        invalidate();
    }

    @Override
    void onOwnedEnd(float vx, float vy, float velX, float velY) {
        if (!dragging) {
            return;
        }
        dragging = false;
        float vel = -velY / STEP_PX;
        float projected = scroll.value + vel * 0.28f;
        int target = Math.round(Motion.clamp(projected, 0f, items.size() - 1));
        scroll.target = target;
        scroll.velocity = Motion.clamp(vel, -14f, 14f);
        if (target >= 0 && target < items.size()) {
            pinned = items.get(target).id;
            pickMainQuiet();
        }
        invalidate();
    }

    /** The settled item becomes the main one without moving the list again. */
    private void pickMainQuiet() {
        Item m = find(pinned);
        if (m != null && (main == null || !main.isAsk())) {
            main = m;
        }
    }
}
