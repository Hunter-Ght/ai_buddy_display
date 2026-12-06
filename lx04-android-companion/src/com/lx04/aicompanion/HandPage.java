package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.RectF;

import java.util.ArrayList;
import java.util.List;

/**
 * 手牌: the jobs are playing cards. The one that matters most is played face-up in the middle of
 * the table (big, readable); the rest are a hand fanned along the bottom; quotas are mana
 * crystals across the top; taken work goes onto the discard pile.
 *
 * <ul>
 *   <li>tap a card in the hand: it is played into the middle, the old one goes back to the hand;</li>
 *   <li>a permission request is drawn from the deck: it flies in face-down and flips over, with
 *       拒绝 / 允许 on its face;</li>
 *   <li>a finished card: tap it, or flick it down, and it lands on the discard pile;</li>
 *   <li>press a card in the hand and it rises to show it's picked.</li>
 * </ul>
 */
final class HandPage extends DeckPage {
    private static final int BIG = 0;
    private static final int SMALL = 1;
    private static final RectF MAIN = new RectF(150f, 62f, 650f, 322f);
    private static final float CW = 112f;
    private static final float CH = 140f;
    private static final RectF PILE = new RectF(694f, 356f, 774f, 456f);
    private static final RectF DECK = new RectF(26f, 356f, 106f, 456f);
    private static final RectF TOP = new RectF(16f, 10f, 784f, 50f);
    private static final RectF FULL = new RectF(0f, 0f, W, H);
    private static final int ID_BACK = 1;
    private static final int PAPER = 0xFFF8F6F0;
    private static final int PAPER_INK = 0xFF1B2230;
    private static final int PAPER_MUTED = 0xFF6B7385;
    private static final int PAPER_LINE = 0xFFE4E1D8;
    private static final int[] FELT_DARK = {0xFF0E2621, 0xFF143229};
    private static final int[] FELT_LIGHT = {0xFFDCE8E2, 0xFFE8F0EC};

    private final Sprite back;
    private final Motion.Spring pilePop = new Motion.Spring(0f, 420f, 14f);
    private final Motion.Spring pilePress = Motion.pressSpring();
    private int pileCount;
    private Tile pressedTile;
    private Tile dragged;
    private float dragDx;
    private float dragDy;
    private float dragStartY;
    private boolean pileDown;
    private String flipId;

    HandPage(Context context, AssetStore store) {
        super(context, store);
        back = new Sprite(this, "hand-back", ID_BACK, 0);
    }

    @Override
    void skinChanged() {
        back.invalidate();
    }

    @Override
    int backgroundColor() {
        return BAIZE;
    }

    // ---- layout -----------------------------------------------------------------------------

    @Override
    void layout(boolean animate) {
        beginTiles();
        List<Item> hand = new ArrayList<>();
        for (Item it : others()) {
            if (!"seen".equals(it.lane) && hand.size() < 7) {
                hand.add(it);
            }
        }
        int seen = countLane("seen");
        if (seen > pileCount && animate) {
            pilePop.velocity = 8f;
        }
        pileCount = seen;

        if (main != null) {
            Tile t = tileFor(main, 2, 170f, 19f);
            boolean isNew = t.variant < 0;
            boolean wasMain = !isNew && t.slot == 0;
            t.target(MAIN.left, MAIN.top, MAIN.width(), MAIN.height(), BIG, animate && !isNew);
            t.vw[SMALL] = CW;
            t.vh[SMALL] = CH;
            t.rot.target = 0f;
            t.alpha.target = 1f;
            t.slot = 0;
            if (isNew) {
                t.alpha.snap(animate ? 1f : 1f);
                if (animate) {
                    // Drawn from the deck: flies in from the side, face down, then flips.
                    boolean ask = main.isAsk();
                    t.x.value = ask ? 820f : DECK.left;
                    t.y.value = ask ? 120f : DECK.top;
                    t.w.value = CW;
                    t.h.value = CH;
                    t.rot.value = ask ? 18f : -12f;
                    t.aux.snap(0f);
                    t.aux.target = 1f;
                    flipId = main.id;
                    sfx(Sfx.POP, 0.9f);
                } else {
                    t.aux.snap(1f);
                }
            } else if (t.aux.target < 1f) {
                t.aux.target = 1f;
            }
            if (animate && !isNew && !wasMain) {
                t.lift.value = 1f; // played from the hand: carried over the table
                t.lift.target = 0f;
            }
        }
        int n = hand.size();
        float spacing = n <= 1 ? 0f : Math.min(104f, 470f / (n - 1));
        for (int i = 0; i < n; i++) {
            float d = i - (n - 1) / 2f;
            float cx = 400f + d * spacing;
            float cy = 336f + d * d * 3.2f;
            Tile t = tileFor(hand.get(i), 2, 170f, 19f);
            boolean isNew = t.variant < 0;
            t.target(cx - CW / 2f, cy, CW, CH, SMALL, animate && !isNew);
            t.vw[BIG] = MAIN.width();
            t.vh[BIG] = MAIN.height();
            t.rot.target = d * 5.5f;
            t.alpha.target = 1f;
            t.slot = 1 + i;
            if (isNew) {
                t.aux.snap(1f);
                if (animate) {
                    t.x.value = DECK.left;
                    t.y.value = DECK.top;
                    t.rot.value = -14f;
                    t.alpha.snap(1f);
                    t.lift.value = 1f;
                } else {
                    t.rot.snap(t.rot.target);
                }
            }
        }
        // Taken cards fly onto the discard pile (once).
        for (Tile t : tileOrder) {
            if (!t.visible && !t.leaving) {
                t.x.target = PILE.left + 4f;
                t.y.target = PILE.top;
                t.w.target = 76f;
                t.h.target = 100f;
                t.rot.target = 10f;
                t.lift.value = 1f;
                t.lift.target = 0f;
            }
        }
        endTiles(animate);
    }

    @Override
    void entered() {
        // Dealt from the deck, one after another.
        for (Tile t : tileOrder) {
            t.x.value = DECK.left;
            t.y.value = DECK.top;
            t.w.value = CW;
            t.h.value = CH;
            t.rot.value = -14f;
            t.alpha.value = 0f;
            t.alpha.velocity = -t.slot * 2.2f;
            t.x.velocity = -t.slot * 120f;
        }
        invalidate();
    }

    // ---- look: a card room --------------------------------------------------------------------
    // Deep green baize with a vignette and a gold inlay line; ivory cards with corner indices
    // (agent initial in Bodoni, a suit for the state: ♠ working, ♥ needs you, ♦ done, ♣ failed),
    // hand-lettered faces in 霞鹜文楷, burgundy backs with a gold lattice, quotas as chip stacks.

    private static final int BAIZE = 0xFF0E3A2C;
    private static final int BAIZE_DEEP = 0xFF082519;
    private static final int BAIZE_LIGHT = 0xFF14513D;
    private static final int GOLD = 0xFFC8A85A;
    private static final int IVORY = 0xFFFBF7EE;
    private static final int IVORY_ASK = 0xFFFFF1DC;
    private static final int CARD_INK = 0xFF2A2522;
    private static final int CARD_MUTED = 0xFF8A7F72;
    private static final int CARD_RED = 0xFFB3242E;
    private static final int BURGUNDY = 0xFF6B1D28;
    private static final int CHIP_CREAM = 0xFFEDE3CC;
    private final android.graphics.Path path = new android.graphics.Path();
    private android.graphics.RadialGradient vignette;

    static String suit(String lane) {
        switch (lane) {
            case "ask":
            case "wait":
                return "♥";
            case "fresh":
            case "seen":
                return "♦";
            case "fail":
                return "♣";
            default:
                return "♠";
        }
    }

    static boolean redSuit(String lane) {
        return "ask".equals(lane) || "wait".equals(lane) || "fresh".equals(lane) || "seen".equals(lane);
    }

    static String cardRank(String agent) {
        String a = agent == null ? "" : agent.trim();
        String lo = a.toLowerCase(java.util.Locale.US);
        if (lo.contains("codex")) {
            return "X";
        }
        return a.isEmpty() ? "?" : a.substring(0, 1).toUpperCase(java.util.Locale.US);
    }

    @Override
    boolean drawPage(Canvas c, long now) {
        if (!beginFrame(now)) {
            return false;
        }
        sheet.setColors(CARD_INK, CARD_MUTED, IVORY, 0xFFE9E1CF, CARD_RED);
        back.draw(c, FULL, backKey(), 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
        boolean fast = stepTiles();
        fast |= pilePop.step(dt) | pilePress.step(dt);
        drawPile(c);
        if (main == null) {
            drawEmpty(c);
        }
        Tile big = null;
        for (Tile t : tileOrder) {
            if (t.item == main && !t.leaving) {
                big = t;
            } else if (t.settled() && t != dragged) {
                drawCard(c, t, now);
            }
        }
        for (Tile t : tileOrder) {
            if (t != big && !t.settled() && t != dragged) {
                drawCard(c, t, now);
            }
        }
        if (big != null && big != dragged) {
            drawCard(c, big, now);
        }
        if (dragged != null) {
            drawCard(c, dragged, now);
        }
        fast |= confetti.draw(c, now);
        fast |= sheet.draw(c, now);
        fast |= prewarm(c, fast);
        return fast;
    }

    private void drawCard(Canvas c, Tile t, long now) {
        Item it = t.item;
        float a = t.alpha.value;
        if (a <= 0.01f || it == null) {
            return;
        }
        RectF b = t.rect();
        boolean isMain = it == main && !t.leaving;
        float press = t.press.value;
        float lift = Math.max(t.lift.value, press) + (t == dragged ? 1f : 0f);
        int save = c.save();
        if (!isMain) {
            c.translate(0f, -18f * press);
        }
        c.rotate(t.rot.value * (1f - 0.4f * press), b.centerX(), b.centerY());
        if (isMain && it.isAsk()) {
            c.translate(denyShake(now), 0f);
        }
        float f = Motion.clamp(t.aux.value, 0f, 1f);
        float sx = Math.abs((float) Math.cos(Math.PI * (1f - f)));
        boolean face = f >= 0.5f;
        if (sx < 0.999f) {
            c.scale(Math.max(0.02f, sx), 1f + 0.04f * (1f - sx), b.centerX(), b.centerY());
        }
        if (f > 0.9f && t.aux.target >= 1f && !t.fired && it.id.equals(flipId)) {
            t.fired = true;
            sfx(Sfx.TICK, 1.4f);
        }
        float rad = Math.max(8f, b.width() * 0.045f);
        // Shadow on the cloth: darker and softer the higher the card.
        float sh = 0.45f + 0.6f * Math.min(1f, lift);
        fill.setColor(Motion.withAlpha(0xFF000000, 0.28f * sh * a));
        r.set(b);
        r.offset(2f + 4f * lift, 4f + 8f * lift);
        c.drawRoundRect(r, rad, rad, fill);
        if (!face) {
            drawBack(c, b, rad, a);
        } else {
            fill.setColor(Motion.withAlpha(it.isAsk() ? IVORY_ASK : IVORY, a));
            c.drawRoundRect(b, rad, rad, fill);
            // Gold hairline frame inside the edge.
            float in = Math.max(5f, b.width() * 0.035f);
            stroke.setStrokeWidth(1f);
            stroke.setColor(Motion.withAlpha(GOLD, a * 0.85f));
            r.set(b);
            r.inset(in, in);
            c.drawRoundRect(r, rad * 0.5f, rad * 0.5f, stroke);
            drawContent(c, t, a);
            if (isMain && it.isAsk()) {
                placeButtons(b.left + 30f, b.right - 30f, b.bottom - 22f, 52f);
                drawButtons(c, it, a * (t.settled() && f > 0.98f ? 1f : 0f), now);
            }
            if (needsYou(it) && a > 0.5f && t.settled()) {
                float p = 0.5f + 0.5f * (float) Math.sin(now / 300.0);
                stroke.setStrokeWidth(3f);
                stroke.setColor(Motion.withAlpha(CARD_RED, a * (0.25f + 0.55f * p)));
                r.set(b);
                r.inset(-3f, -3f);
                c.drawRoundRect(r, rad + 3f, rad + 3f, stroke);
            }
        }
        c.restoreToCount(save);
    }

    /** Card back: burgundy, a gold lattice and an oval medallion. */
    private void drawBack(Canvas c, RectF b, float rad, float a) {
        fill.setColor(Motion.withAlpha(BURGUNDY, a));
        c.drawRoundRect(b, rad, rad, fill);
        float in = Math.max(5f, b.width() * 0.06f);
        r.set(b);
        r.inset(in, in);
        stroke.setStrokeWidth(1.2f);
        stroke.setColor(Motion.withAlpha(GOLD, a * 0.9f));
        c.drawRoundRect(r, rad * 0.5f, rad * 0.5f, stroke);
        int save = c.save();
        c.clipRect(r);
        stroke.setStrokeWidth(0.8f);
        stroke.setColor(Motion.withAlpha(GOLD, a * 0.28f));
        float step = 10f;
        for (float x = r.left - r.height(); x < r.right; x += step) {
            c.drawLine(x, r.top, x + r.height(), r.bottom, stroke);
            c.drawLine(x + r.height(), r.top, x, r.bottom, stroke);
        }
        c.restoreToCount(save);
        float mw = r.width() * 0.42f, mh = r.height() * 0.3f;
        r.set(b.centerX() - mw / 2f, b.centerY() - mh / 2f, b.centerX() + mw / 2f, b.centerY() + mh / 2f);
        fill.setColor(Motion.withAlpha(BURGUNDY, a));
        c.drawOval(r, fill);
        stroke.setStrokeWidth(1.2f);
        stroke.setColor(Motion.withAlpha(GOLD, a));
        c.drawOval(r, stroke);
        setText(Math.max(10f, mh * 0.55f), Fonts.bodoniTextItalic, Motion.withAlpha(GOLD, a));
        drawTextCentered(c, "AI", r.centerX(), r.centerY() + mh * 0.2f, mw);
    }

    private void drawPile(Canvas c) {
        float s = Motion.pressScale(pilePress.value) * (1f + 0.08f * Motion.clamp(pilePop.value, -1f, 1f));
        int save = c.save();
        c.scale(s, s, PILE.centerX(), PILE.centerY());
        int shown = Math.min(3, Math.max(1, pileCount));
        for (int i = 0; i < shown; i++) {
            r.set(PILE);
            r.offset(i * 3f, -i * 3f);
            c.save();
            c.rotate(6f + i * 5f, r.centerX(), r.centerY());
            if (pileCount == 0) {
                stroke.setStrokeWidth(1.2f);
                stroke.setColor(Motion.withAlpha(GOLD, 0.45f));
                stroke.setPathEffect(DASH);
                c.drawRoundRect(r, 8f, 8f, stroke);
                stroke.setPathEffect(null);
            } else {
                fill.setColor(0x47000000);
                c.drawRoundRect(r.left + 2f, r.top + 3f, r.right + 2f, r.bottom + 3f, 8f, 8f, fill);
                drawBack(c, r, 8f, 1f);
            }
            c.restore();
        }
        setText(13f, Fonts.kai, GOLD);
        drawTextCentered(c, pileCount > 0 ? "已收下 " + pileCount : "弃牌堆", PILE.centerX() + 3f, PILE.bottom + 18f, 110f);
        c.restoreToCount(save);
    }

    private void drawEmpty(Canvas c) {
        stroke.setStrokeWidth(1.2f);
        stroke.setColor(Motion.withAlpha(GOLD, 0.5f));
        stroke.setPathEffect(DASH);
        c.drawRoundRect(MAIN, 18f, 18f, stroke);
        stroke.setPathEffect(null);
        setText(30f, Fonts.kai, IVORY);
        drawTextCentered(c, scene.offline ? scene.offlineNote : "这一局还没开始", MAIN.centerX(), MAIN.centerY() - 4f, 440f);
        setText(16f, Fonts.kai, Motion.withAlpha(IVORY, 0.6f));
        drawTextCentered(c, scene.offline ? "连上后自动恢复" : "有 AI 开始干活，就发一张牌给你 · 今天完成 "
                + scene.today.done + " 件", MAIN.centerX(), MAIN.centerY() + 30f, 460f);
    }

    private static final android.graphics.DashPathEffect DASH =
            new android.graphics.DashPathEffect(new float[]{7f, 6f}, 0f);

    // ---- static parts -----------------------------------------------------------------------

    private long backKey() {
        long h = Sprite.mix(73L, (float) lastMinute);
        h = Sprite.mix(h, (float) countLane("run"));
        h = Sprite.mix(h, (float) (countLane("wait") + countLane("ask")));
        return quotaKey(h);
    }

    @Override
    void paintOther(Canvas c, int id) {
        if (id != ID_BACK) {
            return;
        }
        // Baize with a lamp-lit centre and dark edges.
        if (vignette == null) {
            vignette = new android.graphics.RadialGradient(400f, 230f, 520f,
                    new int[]{BAIZE_LIGHT, BAIZE, BAIZE_DEEP}, new float[]{0f, 0.55f, 1f},
                    android.graphics.Shader.TileMode.CLAMP);
        }
        fill.setShader(vignette);
        c.drawRect(0f, 0f, W, H, fill);
        fill.setShader(null);
        // Felt grain.
        java.util.Random rnd = new java.util.Random(11);
        fill.setColor(0x0DFFFFFF);
        for (int i = 0; i < 900; i++) {
            float x = rnd.nextFloat() * W, y = rnd.nextFloat() * H;
            c.drawRect(x, y, x + 1.2f, y + 1.2f, fill);
        }
        // Gold inlay line around the playing area.
        stroke.setStrokeWidth(1.2f);
        stroke.setColor(Motion.withAlpha(GOLD, 0.35f));
        r.set(58f, 54f, 742f, 520f);
        c.drawRoundRect(r, 230f, 230f, stroke);

        // Chip stacks: one per quota window, a chip per 20 %.
        List<Q> qs = quotaList(3);
        float x = TOP.left + 6f;
        if (qs.isEmpty()) {
            setText(14f, Fonts.kai, Motion.withAlpha(IVORY, 0.7f));
            c.drawText(scene != null && scene.offline ? "连上电脑后显示额度" : "暂无额度数据", x, TOP.centerY() + 5f, text);
        }
        for (Q q : qs) {
            int chips = Math.max(0, Math.min(5, Math.round(q.pct / 20f)));
            int col = q.pct <= 20f ? 0xFFB3242E : q.pct <= 50f ? 0xFF2E5C9A : 0xFF1F1F1F;
            float cx = x + 16f, base = TOP.bottom - 2f;
            if (chips == 0) {
                stroke.setStrokeWidth(1.2f);
                stroke.setColor(Motion.withAlpha(GOLD, 0.5f));
                r.set(cx - 14f, base - 8f, cx + 14f, base);
                c.drawOval(r, stroke);
            }
            for (int i = 0; i < chips; i++) {
                float y = base - i * 4.5f;
                r.set(cx - 14f, y - 8f, cx + 14f, y);
                fill.setColor(Motion.mix(col, 0xFF000000, 0.35f));
                c.drawRect(cx - 14f, y - 4f, cx + 14f, y + 0f, fill);
                c.drawOval(r.left, r.top + 2f, r.right, r.bottom + 2f, fill);
                fill.setColor(col);
                c.drawOval(r, fill);
                // Edge spots and the inner ring.
                stroke.setStrokeWidth(2f);
                stroke.setColor(CHIP_CREAM);
                stroke.setPathEffect(CHIP);
                c.drawOval(r, stroke);
                stroke.setPathEffect(null);
            }
            setText(14f, Fonts.kai, IVORY);
            String nm = fit(q.name, 120f);
            c.drawText(nm, x + 38f, TOP.centerY(), text);
            setText(14f, Fonts.bodoniText, q.pct <= 20f ? 0xFFE58A7E : GOLD);
            String pv = String.valueOf(Math.round(q.pct));
            c.drawText(pv, x + 38f, TOP.centerY() + 17f, text);
            float pw = text.measureText(pv);
            setText(10f, MEDIUM, q.pct <= 20f ? 0xFFE58A7E : GOLD);
            c.drawText("%", x + 40f + pw, TOP.centerY() + 17f, text);
            setText(14f, Fonts.kai, IVORY);
            x += 38f + Math.max(text.measureText(nm), 40f) + 30f;
        }
        setText(18f, Fonts.bodoniText, GOLD);
        drawTextRight(c, hhmm(nowSec()), TOP.right, TOP.centerY() + 8f, 80f);
        // The deck in the corner.
        for (int i = 2; i >= 0; i--) {
            r.set(DECK);
            r.offset(-i * 2.5f, -i * 2.5f);
            fill.setColor(0x40000000);
            c.drawRoundRect(r.left + 2f, r.top + 3f, r.right + 2f, r.bottom + 3f, 8f, 8f, fill);
            drawBack(c, r, 8f, 1f);
        }
        setText(13f, Fonts.kai, GOLD);
        int running = countLane("run");
        drawTextCentered(c, running > 0 ? running + " 局在打" : "牌库", DECK.centerX(), DECK.bottom + 18f, 110f);
    }

    private static final android.graphics.DashPathEffect CHIP =
            new android.graphics.DashPathEffect(new float[]{4f, 5f}, 0f);

    /** Corner index: rank over suit; drawn again upside down in the opposite corner. */
    private void cornerIndex(Canvas c, Item it, float w, float h, float size) {
        int col = redSuit(it.lane) ? CARD_RED : CARD_INK;
        String rk = cardRank(agentOf(it));
        String st = suit(it.lane);
        for (int k2 = 0; k2 < 2; k2++) {
            c.save();
            if (k2 == 1) {
                c.rotate(180f, w / 2f, h / 2f);
            }
            setText(size, Fonts.bodoniText, col);
            drawTextCentered(c, rk, 13f + size * 0.5f, 12f + size * 0.95f, size * 2f);
            setText(size * 0.82f, REGULAR, col);
            drawTextCentered(c, st, 13f + size * 0.5f, 12f + size * 1.85f, size * 2f);
            c.restore();
        }
    }

    @Override
    void paintContent(Canvas c, Item it, int v, float w, float h) {
        if (v == BIG) {
            cornerIndex(c, it, w, h, 22f);
            // A big faint suit, like a court card's art.
            setText(150f, REGULAR, Motion.withAlpha(redSuit(it.lane) ? CARD_RED : CARD_INK, 0.06f));
            drawTextRight(c, suit(it.lane), w - 40f, h - 40f, 200f);
            float x = 58f, cw = w - x - 58f;
            setText(12f, Fonts.bodoniText, CARD_MUTED);
            text.setLetterSpacing(0.14f);
            String ws = it.isAsk() ? it.ap.ws : it.job.ws;
            String head = agentOf(it).toUpperCase(java.util.Locale.US) + (ws == null || ws.isEmpty() ? "" : "  ·  " + ws);
            c.drawText(fit(head, cw), x, 40f, text);
            text.setLetterSpacing(0f);
            setText(28f, Fonts.kai, CARD_INK);
            lines.clear();
            wrapWords(text, headline(it), cw, it.isAsk() ? 1 : 2, lines);
            float y = 82f;
            for (String l : lines) {
                c.drawText(l, x, y, text);
                y += 36f;
            }
            setText(15f, Fonts.kai, it.isAsk() ? CARD_RED : CARD_MUTED);
            c.drawText(fit(laneLabel(it.lane) + " · " + meta(it), cw), x, y - 4f, text);
            if (it.isAsk()) {
                String sum = it.ap.summary == null || it.ap.summary.isEmpty() ? "（没有更多细节，回电脑上看）" : it.ap.summary.replace('\n', ' ');
                setText(15f, Fonts.mono, CARD_INK);
                lines.clear();
                lines.add(fit("$ " + sum, cw - 24f));
                float top = y + 8f;
                float bh = 14f + lines.size() * 21f;
                fill.setColor(0xFFF1E8D6);
                r.set(x, top, x + cw, top + bh);
                c.drawRoundRect(r, 6f, 6f, fill);
                fill.setColor(GOLD);
                c.drawRect(x, top, x + 2f, top + bh, fill);
                float ly = top + 7f + 15f;
                for (String l : lines) {
                    c.drawText(l, x + 12f, ly, text);
                    ly += 21f;
                }
                return;
            }
            String act = doing(it);
            float fy = y + 22f;
            if (!act.isEmpty()) {
                setText(14f, Fonts.mono, CARD_INK);
                c.drawText(fit("▸ " + act, cw), x, fy, text);
                fy += 24f;
            }
            Scene.Job j = it.job;
            if ("run".equals(it.lane) && j.stepTotal > 0 && j.stepCur != null && !j.stepCur.isEmpty()) {
                setText(15f, Fonts.kai, CARD_MUTED);
                c.drawText(fit("这一步：" + j.stepCur, cw), x, fy, text);
            }
            float p = progress(it);
            float by = h - 34f;
            if (p >= 0f) {
                fill.setColor(0xFFE6DCC6);
                c.drawRect(x, by, x + cw, by + 2f, fill);
                fill.setColor(GOLD);
                c.drawRect(x, by - 0.5f, x + Math.max(4f, cw * p), by + 2.5f, fill);
            }
            setText(14f, Fonts.kai, redSuit(it.lane) ? CARD_RED : CARD_MUTED);
            String hint = "fresh".equals(it.lane) ? "点一下或往下甩，收进弃牌堆"
                    : "fail".equals(it.lane) ? "点开看看出了什么事" : "点开看详情";
            c.drawText(hint, x, by - 12f, text);
        } else {
            cornerIndex(c, it, w, h, 15f);
            float x = 30f, cw = w - x - 14f;
            setText(16f, Fonts.kai, CARD_INK);
            lines.clear();
            wrapWords(text, headline(it), cw, 4, lines);
            float y = 34f;
            for (String l : lines) {
                c.drawText(l, x, y, text);
                y += 21f;
            }
        }
    }

    /** On the card: 拒绝 in ink outline, 允许 in baize green with gold lettering. */
    @Override
    protected void drawButton(Canvas c, RectF b, String label, int color, boolean solid, float press,
                              boolean chosen, float alpha) {
        float s = Motion.pressScale(press);
        int save = c.save();
        c.scale(s, s, b.centerX(), b.centerY());
        boolean allow = color == GREEN;
        if (solid || chosen) {
            fill.setColor(Motion.withAlpha(allow ? BAIZE : CARD_RED, alpha));
            c.drawRoundRect(b, 8f, 8f, fill);
            stroke.setStrokeWidth(1f);
            stroke.setColor(Motion.withAlpha(GOLD, alpha));
            r.set(b);
            r.inset(4f, 4f);
            c.drawRoundRect(r, 5f, 5f, stroke);
        } else {
            stroke.setStrokeWidth(1.6f);
            stroke.setColor(Motion.withAlpha(CARD_INK, alpha));
            r.set(b);
            r.inset(1f, 1f);
            c.drawRoundRect(r, 8f, 8f, stroke);
        }
        setText(22f, Fonts.kai, Motion.withAlpha(solid || chosen ? (allow ? GOLD : IVORY) : CARD_INK, alpha));
        drawTextCentered(c, label, b.centerX(), b.centerY() + 8f, b.width() - 12f);
        c.restoreToCount(save);
    }

    // ---- touch ------------------------------------------------------------------------------

    private Tile cardAt(float vx, float vy) {
        // The played card first, then the hand from the top-most (rightmost) card down.
        Tile big = main == null ? null : tiles.get(main.id);
        if (big != null && !big.leaving && big.rect().contains(vx, vy)) {
            return big;
        }
        for (int i = tileOrder.size() - 1; i >= 0; i--) {
            Tile t = tileOrder.get(i);
            if (t == big || t.leaving || t.item == null) {
                continue;
            }
            r.set(t.rect());
            r.inset(-4f, -10f);
            if (r.contains(vx, vy)) {
                return t;
            }
        }
        return null;
    }

    @Override
    void onPress(float vx, float vy) {
        if (sheet.press(vx, vy) || buttonsPress(vx, vy)) {
            invalidate();
            return;
        }
        if (PILE.contains(vx, vy)) {
            pileDown = true;
            Motion.pressDown(pilePress);
        } else {
            pressedTile = cardAt(vx, vy);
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
        if (pileDown) {
            pileDown = false;
            Motion.pressUp(pilePress);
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
        if (PILE.contains(vx, vy)) {
            sfx(Sfx.BOOP, 0.9f);
            pilePop.velocity = 5f;
            return true;
        }
        Tile t = cardAt(vx, vy);
        if (t != null) {
            if (t.item == main) {
                if ("fresh".equals(t.item.lane)) {
                    RectF b = t.rect();
                    ack(t.item, b.centerX(), b.top);
                } else if (!openSheet(t.item)) {
                    sfx(Sfx.BOOP, 1f);
                }
            } else {
                sfx(Sfx.POP, 1.2f);
                pin(t.item.id);
            }
            return true;
        }
        if (TOP.contains(vx, vy) && host != null) {
            sfx(Sfx.BOOP, 1f);
            host.sendAction("local:page:quota");
            return true;
        }
        return false;
    }

    /** Flick the played card down to discard it (finished or failed ones). */
    @Override
    boolean onDragStart(float vx, float vy, float ddx, float ddy) {
        if (sheet.isOpen()) {
            return true;
        }
        if (main == null || !main.ackable() || ddy <= 0f || Math.abs(ddy) < Math.abs(ddx)) {
            return false;
        }
        Tile t = tiles.get(main.id);
        if (t == null || !t.rect().contains(vx, vy)) {
            return false;
        }
        dragged = t;
        dragDx = vx - t.x.value;
        dragDy = vy - t.y.value;
        dragStartY = t.y.value;
        Motion.pressUp(t.press);
        pressedTile = null;
        sfx(Sfx.TICK, 1.2f);
        return true;
    }

    @Override
    void onOwnedMove(float vx, float vy) {
        if (dragged == null) {
            return;
        }
        dragged.x.snap(vx - dragDx);
        dragged.y.snap(Math.max(dragStartY - 20f, vy - dragDy));
        dragged.rot.snap((vx - dragDx - MAIN.left) * 0.04f);
        invalidate();
    }

    @Override
    void onOwnedEnd(float vx, float vy, float velX, float velY) {
        Tile t = dragged;
        dragged = null;
        if (t == null) {
            return;
        }
        boolean toss = t.y.value - dragStartY > 90f || velY > 700f;
        if (toss && t.item != null && t.item.ackable()) {
            RectF b = t.rect();
            t.x.velocity = velX * 0.4f;
            t.y.velocity = velY * 0.4f;
            ack(t.item, b.centerX(), b.centerY());
        } else {
            t.x.target = MAIN.left;
            t.y.target = MAIN.top;
            t.rot.target = 0f;
            sfx(Sfx.LAND, 0.9f);
        }
        invalidate();
    }
}
