package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.RectF;
import android.os.SystemClock;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * 任务看板: every job is a card in one of three columns — 需要你 (waiting / failed), 进行中,
 * 已完成 — for people running many agents at once. The speaker draws and animates it itself:
 *
 * <ul>
 *   <li>when a job changes state its card lifts and glides to its new column; landing in 已完成
 *       throws a little confetti;</li>
 *   <li>tap a card for everything about it (a sheet with 收下 / 知道了);</li>
 *   <li>press and hold a finished or failed card and the quota strip turns into a tray: drop
 *       the card there to acknowledge it, like clearing a sticky note off a real board;</li>
 *   <li>waiting cards breathe an amber outline, running cards a small pulse.</li>
 * </ul>
 *
 * <p>Every card is its own GPU sprite recorded once; a frame is a dozen blits plus the few
 * live bits, and with nothing waiting the page redraws about once a second.
 */
final class BoardPage extends ScenePage implements Sprite.Painter, JobSheet.Host {
    // Lane colours, shared by both skins.
    private static final int AMBER = 0xFFF5A524;
    private static final int RED = 0xFFF0524F;
    private static final int BLUE = 0xFF3A8DFF;
    private static final int GREEN = 0xFF2FBF71;

    /** Light / dark skin: background, column, card, ink, muted, line. */
    private static final int[] LIGHT = {0xFFF3F4F7, 0xFFE8EBF0, 0xFFFFFFFF, 0xFF1B2230, 0xFF8A93A3, 0xFFDCE0E7};
    private static final int[] DARK = {0xFF0F1218, 0xFF181C25, 0xFF232835, 0xFFEDEFF4, 0xFF8A93A3, 0xFF2C3240};

    private static final int COLS = 3;
    private static final int SLOTS = 4;
    private static final float COL_W = 248f;
    private static final float COL_GAP = 12f;
    private static final float COL_TOP = 58f;
    private static final float COL_BOTTOM = 420f;
    private static final float CARD_W = 232f;
    private static final float CARD_H = 74f;
    private static final float CARD_TOP = 98f;
    private static final float CARD_STEP = 82f;
    private static final String[] COL_NAME = {"需要你", "进行中", "已完成"};
    private static final int[] COL_COLOR = {AMBER, BLUE, GREEN};

    private static final int ID_BACK = -1;

    /** A card on the board, following its job between columns. */
    private static final class Card {
        final String id;
        final int sid;
        final Sprite sprite;
        Scene.Job job;
        int col = -1;
        int slot;
        final Motion.Spring x = new Motion.Spring(0f, 170f, 22f);
        final Motion.Spring y = new Motion.Spring(0f, 170f, 22f);
        /** 0 = resting, 1 = lifted (moving between columns or dragged). */
        final Motion.Spring lift = new Motion.Spring(0f, 260f, 24f);
        final Motion.Spring press = Motion.pressSpring();
        final Motion.Spring alpha = new Motion.Spring(0f, 120f, 20f);
        boolean leaving;
        boolean visible;
        /** Moved into 已完成 by a state change: celebrate when it lands. */
        boolean cheer;

        Card(String id, int sid, Sprite sprite) {
            this.id = id;
            this.sid = sid;
            this.sprite = sprite;
        }
    }

    private final Map<String, Card> cards = new HashMap<>();
    private final List<Card> order = new ArrayList<>();
    private int nextSid = 1;
    private final Sprite back;
    private final JobSheet sheet;
    private final Confetti confetti = new Confetti();
    private final RectF r = new RectF();
    private final RectF cardBox = new RectF(0f, 0f, CARD_W, CARD_H);
    private final RectF quotaBox = new RectF(16f, 424f, 784f, 476f);
    private final RectF[] colBox = new RectF[COLS];
    private final List<String> lines = new ArrayList<>();

    private int[] k = LIGHT;
    private boolean dark;
    private final int[] counts = new int[COLS];
    private final int[] more = new int[COLS];
    private final RectF[] moreBox = new RectF[COLS];
    private boolean anyWait;
    private boolean anyRun;
    private long lastMinute = -1L;
    private long lastStep;
    /** Ids acknowledged here, shown as seen until the Mac confirms. */
    private final Map<String, Long> acked = new HashMap<>();

    private Card pressed;
    private Card dragged;
    private float dragDx;
    private float dragDy;
    private boolean overTray;
    private final RectF tray = new RectF(16f, 426f, 784f, 474f);

    BoardPage(Context context, AssetStore store) {
        super(context, store);
        back = new Sprite(this, "board-back", ID_BACK, 0);
        sheet = new JobSheet(this, this);
        for (int i = 0; i < COLS; i++) {
            float x = colX(i);
            colBox[i] = new RectF(x, COL_TOP, x + COL_W, COL_BOTTOM);
            float my = CARD_TOP + (SLOTS - 1) * CARD_STEP;
            moreBox[i] = new RectF(x + 8f, my, x + 8f + CARD_W, my + CARD_H);
        }
    }

    private static float colX(int col) {
        return 16f + col * (COL_W + COL_GAP);
    }

    // ---- data -------------------------------------------------------------------------------

    @Override
    int backgroundColor() {
        return k[0];
    }

    private boolean wantDark() {
        if (scene == null) {
            return false;
        }
        String s = scene.prefs.scheme;
        if ("dark".equals(s)) {
            return true;
        }
        return !"light".equals(s) && scene.isNight(SystemClock.elapsedRealtime());
    }

    private void applySkin() {
        boolean d = wantDark();
        if (d != dark || k == null) {
            dark = d;
            k = d ? DARK : LIGHT;
            for (Card c : order) {
                c.sprite.invalidate();
            }
        }
        sheet.setColors(k[3], k[4], k[2], k[1], AMBER);
    }

    /** Which column a job belongs in. */
    private int column(Scene.Job j) {
        String lane = lane(j);
        if ("wait".equals(lane) || "fail".equals(lane)) {
            return 0;
        }
        return "run".equals(lane) ? 1 : 2;
    }

    private String lane(Scene.Job j) {
        Long t = acked.get(j.id);
        if (t != null && t == j.upd && ("fresh".equals(j.lane) || "fail".equals(j.lane))) {
            return "seen";
        }
        return j.lane;
    }

    @Override
    void onBind(Scene s, boolean animate) {
        applySkin();
        long now = SystemClock.uptimeMillis();
        boolean live = animate && isActivePage();
        // Forget local acks the Mac has caught up with.
        java.util.Iterator<Map.Entry<String, Long>> it = acked.entrySet().iterator();
        while (it.hasNext()) {
            Map.Entry<String, Long> e = it.next();
            boolean still = false;
            for (Scene.Job j : s.jobs) {
                if (j.id.equals(e.getKey()) && j.upd == e.getValue() && !"seen".equals(j.lane)) {
                    still = true;
                }
            }
            if (!still) {
                it.remove();
            }
        }

        List<Scene.Job> sorted = FlapPage.ordered(s.jobs);
        int[] used = new int[COLS];
        int[] total = new int[COLS];
        for (Scene.Job j : sorted) {
            total[column(j)]++;
        }
        java.util.Arrays.fill(counts, 0);
        java.util.Arrays.fill(more, 0);
        anyWait = false;
        anyRun = false;
        for (Card c : order) {
            c.visible = false;
        }
        for (Scene.Job j : sorted) {
            int col = column(j);
            counts[col]++;
            // A full column keeps its last slot for "还有 N 个".
            if (used[col] >= (total[col] > SLOTS ? SLOTS - 1 : SLOTS)) {
                more[col]++;
                continue;
            }
            int slot = used[col]++;
            Card c = cards.get(j.id);
            float tx = colX(col) + 8f;
            float ty = CARD_TOP + slot * CARD_STEP;
            if (c == null) {
                int sid = nextSid++;
                c = new Card(j.id, sid, new Sprite(this, "board-card", sid, 4));
                cards.put(j.id, c);
                order.add(c);
                c.x.snap(tx);
                c.y.snap(live ? ty - 26f : ty);
                c.alpha.snap(live ? 0f : 1f);
                c.col = col;
            } else if (c.col != col) {
                // A state change: lift and glide to the new column.
                if (live) {
                    c.lift.snap(0f);
                    c.lift.target = 1f;
                    c.cheer = col == 2 && "fresh".equals(lane(j));
                    sfx(Sfx.POP, col == 2 ? 1.25f : 1f);
                }
                c.col = col;
            }
            c.job = j;
            c.slot = slot;
            c.leaving = false;
            c.visible = true;
            c.alpha.target = 1f;
            if (c != dragged) {
                c.x.target = tx;
                c.y.target = ty;
                if (!live) {
                    c.x.snap(tx);
                    c.y.snap(ty);
                    c.alpha.snap(1f);
                }
            }
            String ln = lane(j);
            anyWait |= "wait".equals(ln);
            anyRun |= "run".equals(ln);
        }
        // Cards whose job left the board (or slid under "+N") fade out.
        for (int i = order.size() - 1; i >= 0; i--) {
            Card c = order.get(i);
            if (!c.visible) {
                if (live && c.alpha.value > 0.02f) {
                    c.leaving = true;
                    c.alpha.target = 0f;
                } else {
                    drop(c);
                }
            }
        }
        sheet.rebind(s);
        invalidate();
    }

    private void drop(Card c) {
        order.remove(c);
        cards.remove(c.id);
        if (c == pressed) {
            pressed = null;
        }
        if (c == dragged) {
            dragged = null;
        }
        c.sprite.release();
    }

    @Override
    void onEnter() {
        super.onEnter();
        applySkin();
        // Cards drop in, later columns and lower slots from a little higher (a cascade).
        for (Card c : order) {
            c.y.value = c.y.target - 16f - c.col * 10f - c.slot * 8f;
            c.alpha.value = 0f;
        }
        invalidate();
    }

    // ---- drawing ----------------------------------------------------------------------------

    @Override
    long idleFrameMs() {
        if (anyWait) {
            return 66L;
        }
        return anyRun ? 120L : 1000L;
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
                onBind(scene, true); // "等你 3 分钟", the clock, night skin
            }
        }
        float dt = lastStep == 0L ? 0.016f : Math.min(0.05f, (now - lastStep) / 1000f);
        lastStep = now;

        back.draw(c, FULL, backKey(minute), 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
        if (dragged != null) {
            drawTray(c);
        }

        boolean fast = false;
        for (int i = 0; i < COLS; i++) {
            if (more[i] > 0) {
                drawMore(c, i, moreBox[i]);
            }
        }
        float breath = 0.5f + 0.5f * (float) Math.sin(now / 420.0);
        for (int i = order.size() - 1; i >= 0; i--) {
            Card card = order.get(i);
            fast |= step(card, dt, now);
            if (card.leaving && card.alpha.atRest() && card.alpha.value <= 0.02f) {
                drop(card);
            }
        }
        for (Card card : order) {
            if (card != dragged) {
                drawCard(c, card, now, breath);
            }
        }
        if (dragged != null) {
            drawCard(c, dragged, now, breath);
        }
        fast |= confetti.draw(c, now);
        fast |= sheet.draw(c, now);
        return fast;
    }

    private static final RectF FULL = new RectF(0f, 0f, W, H);

    /** While a card is held the quota strip becomes the "收下" tray. */
    private void drawTray(Canvas c) {
        fill.setColor(k[0]);
        c.drawRect(0f, 422f, W, H, fill);
        fill.setColor(Motion.withAlpha(GREEN, overTray ? 0.22f : 0.08f));
        c.drawRoundRect(tray, 16f, 16f, fill);
        stroke.setStrokeWidth(overTray ? 3f : 2f);
        stroke.setColor(Motion.withAlpha(GREEN, overTray ? 1f : 0.7f));
        stroke.setPathEffect(overTray ? null : DASH);
        c.drawRoundRect(tray, 16f, 16f, stroke);
        stroke.setPathEffect(null);
        setText(16f, BOLD, GREEN);
        drawTextCentered(c, overTray ? "松手就收下 ✓" : "拖到这里收下", tray.centerX(), tray.centerY() + 6f, 300f);
    }

    private static final android.graphics.DashPathEffect DASH =
            new android.graphics.DashPathEffect(new float[]{8f, 7f}, 0f);

    private boolean step(Card c, float dt, long now) {
        boolean moving = false;
        moving |= c.x.step(dt);
        moving |= c.y.step(dt);
        moving |= c.alpha.step(dt);
        moving |= c.press.step(dt);
        boolean lifting = c.lift.step(dt);
        moving |= lifting;
        // A card gliding to a new column stays lifted until it is nearly there.
        if (c != dragged && c.lift.target > 0f
                && Math.abs(c.x.value - c.x.target) < 6f && Math.abs(c.y.value - c.y.target) < 6f) {
            c.lift.target = 0f;
            if (c.cheer) {
                c.cheer = false;
                confetti.burst(c.x.target + CARD_W / 2f, c.y.target + 10f, 18, CARD_W * 0.6f,
                        new int[]{GREEN, AMBER, BLUE, 0xFFFF7AA8}, COL_BOTTOM);
                sfx(Sfx.SPARKLE, 1f);
            } else {
                sfx(Sfx.LAND, 1.2f);
            }
            moving = true;
        }
        return moving;
    }

    private void drawCard(Canvas c, Card card, long now, float breath) {
        Scene.Job j = card.job;
        if (j == null) {
            return;
        }
        float a = card.alpha.value;
        String ln = lane(j);
        if ("seen".equals(ln)) {
            a *= 0.62f;
        }
        float lift = card.lift.value;
        float s = Motion.pressScale(card.press.value) * (1f + 0.05f * lift);
        float x = card.x.value;
        float y = card.y.value - 6f * lift;
        if (lift > 0.02f) {
            // Shadow under a lifted card.
            // Soft shadow: two faint layers rather than one hard block.
            float sa = (dark ? 0.30f : 0.07f) * lift * a;
            fill.setColor(Motion.withAlpha(0xFF000000, sa));
            r.set(x + 6f, y + 8f + 6f * lift, x + CARD_W - 6f, y + CARD_H + 6f + 8f * lift);
            c.drawRoundRect(r, 16f, 16f, fill);
            r.inset(-5f, -3f);
            r.offset(0f, 2f);
            fill.setColor(Motion.withAlpha(0xFF000000, sa * 0.6f));
            c.drawRoundRect(r, 20f, 20f, fill);
        }
        card.sprite.draw(c, cardBox, cardKey(card), x, y, s, s, CARD_W / 2f, CARD_H / 2f, a, this);
        // Live bits on top.
        if ("wait".equals(ln) && a > 0.5f) {
            stroke.setStrokeWidth(2f + 1.5f * breath);
            stroke.setColor(Motion.withAlpha(AMBER, 0.35f + 0.55f * breath));
            r.set(x - 1f, y - 1f, x + CARD_W + 1f, y + CARD_H + 1f);
            c.drawRoundRect(r, 13f, 13f, stroke);
        } else if ("run".equals(ln) && a > 0.5f) {
            float p = (now % 1400L) / 1400f;
            fill.setColor(Motion.withAlpha(BLUE, 0.25f * (1f - p)));
            c.drawCircle(x + CARD_W - 16f, y + 17f, 4f + 8f * p, fill);
            fill.setColor(BLUE);
            c.drawCircle(x + CARD_W - 16f, y + 17f, 4f, fill);
        }
    }

    private long cardKey(Card card) {
        Scene.Job j = card.job;
        long h = Sprite.mix(dark ? 7L : 3L, j.id);
        h = Sprite.mix(h, lane(j));
        h = Sprite.mix(h, j.headline());
        h = Sprite.mix(h, j.act);
        h = Sprite.mix(h, meta(j));
        h = Sprite.mix(h, (float) (j.stepDone * 100 + j.stepTotal));
        return h;
    }

    private long backKey(long minute) {
        long h = Sprite.mix(dark ? 11L : 5L, (float) minute);
        for (int i = 0; i < COLS; i++) {
            h = Sprite.mix(h, (float) counts[i]);
        }
        h = Sprite.mix(h, scene.offline ? "off" : "on");
        for (Scene.Quota q : scene.quotas) {
            Scene.Window w = q.primary != null ? q.primary : q.secondary;
            h = Sprite.mix(h, q.name);
            h = Sprite.mix(h, w == null ? -1f : Math.round(w.pct));
        }
        return h;
    }

    @Override
    public void paint(Canvas c, int id) {
        if (id == ID_BACK) {
            paintBack(c);
            return;
        }
        for (Card card : order) {
            if (card.sid == id) {
                paintCard(c, card);
                return;
            }
        }
    }

    private void paintBack(Canvas c) {
        c.drawColor(k[0]);
        // Header: title, counts, clock.
        setText(22f, BOLD, k[3]);
        c.drawText("任务看板", 22f, 38f, text);
        String sub;
        if (scene.offline) {
            sub = "没连上电脑 · 连上后自动恢复";
        } else if (scene.jobs.isEmpty()) {
            sub = "现在没有任务 · 今天完成了 " + scene.today.done + " 件";
        } else {
            sub = scene.jobs.size() + " 个任务 · 今天完成 " + scene.today.done + " 件";
        }
        setText(14f, MEDIUM, k[4]);
        c.drawText(fit(sub, 420f), 124f, 37f, text);
        setText(24f, BOLD, k[3]);
        drawTextRight(c, hhmm(scene.nowSec(SystemClock.elapsedRealtime())), 780f, 39f, 120f);

        for (int i = 0; i < COLS; i++) {
            RectF b = colBox[i];
            fill.setColor(k[1]);
            c.drawRoundRect(b, 18f, 18f, fill);
            float x = b.left + 16f;
            fill.setColor(COL_COLOR[i]);
            c.drawCircle(x + 5f, COL_TOP + 21f, 5f, fill);
            setText(16f, BOLD, k[3]);
            c.drawText(COL_NAME[i], x + 18f, COL_TOP + 27f, text);
            if (counts[i] > 0) {
                String n = String.valueOf(counts[i]);
                setText(13f, BOLD, i == 0 ? 0xFFFFFFFF : k[3]);
                float tw = Math.max(22f, text.measureText(n) + 14f);
                r.set(b.right - 14f - tw, COL_TOP + 10f, b.right - 14f, COL_TOP + 32f);
                fill.setColor(i == 0 ? AMBER : k[dark ? 2 : 0]);
                c.drawRoundRect(r, 11f, 11f, fill);
                text.setColor(i == 0 ? 0xFFFFFFFF : k[3]);
                drawTextCentered(c, n, r.centerX(), r.bottom - 6.5f, tw);
            } else {
                // An empty column says so, quietly.
                String e = i == 0 ? "没有要你处理的事" : i == 1 ? "没有在跑的任务" : "还没有完成的任务";
                stroke.setStrokeWidth(1.5f);
                stroke.setColor(k[5]);
                stroke.setPathEffect(DASH);
                r.set(b.left + 8f, CARD_TOP, b.right - 8f, CARD_TOP + CARD_H);
                c.drawRoundRect(r, 12f, 12f, stroke);
                stroke.setPathEffect(null);
                setText(14f, MEDIUM, k[4]);
                drawTextCentered(c, e, r.centerX(), r.centerY() + 5f, CARD_W - 20f);
            }
        }
        paintQuotas(c);
    }

    private void paintQuotas(Canvas c) {
        if (scene.quotas.isEmpty()) {
            setText(13f, MEDIUM, k[4]);
            c.drawText(scene.offline ? "连上电脑后显示额度" : "暂无额度数据", 24f, 455f, text);
            return;
        }
        int n = Math.min(3, scene.quotas.size());
        float w = (768f - (n - 1) * 16f) / n;
        for (int i = 0; i < n; i++) {
            Scene.Quota q = scene.quotas.get(i);
            Scene.Window win = q.primary != null ? q.primary : q.secondary;
            float pct = win == null ? 0f : win.pct;
            float x = 16f + i * (w + 16f);
            int col = pct <= 10f ? RED : pct <= 30f ? AMBER : GREEN;
            setText(13f, BOLD, k[3]);
            c.drawText(fit(q.name, w - 60f), x + 4f, 446f, text);
            setText(13f, BOLD, col);
            drawTextRight(c, Math.round(pct) + "%", x + w - 4f, 446f, 56f);
            r.set(x + 4f, 455f, x + w - 4f, 463f);
            fill.setColor(k[1]);
            c.drawRoundRect(r, 4f, 4f, fill);
            r.right = r.left + Math.max(8f, (r.width()) * Math.min(1f, pct / 100f));
            fill.setColor(col);
            c.drawRoundRect(r, 4f, 4f, fill);
        }
    }

    private void drawMore(Canvas c, int col, RectF b) {
        stroke.setStrokeWidth(1.5f);
        stroke.setColor(k[5]);
        fill.setColor(Motion.withAlpha(k[2], 0.6f));
        c.drawRoundRect(b, 12f, 12f, fill);
        c.drawRoundRect(b, 12f, 12f, stroke);
        setText(15f, BOLD, k[4]);
        drawTextCentered(c, "还有 " + more[col] + " 个 · 点开看", b.centerX(), b.centerY() + 5f, CARD_W - 20f);
    }

    private void paintCard(Canvas c, Card card) {
        Scene.Job j = card.job;
        String ln = lane(j);
        int lc = laneColor(ln);
        fill.setColor(k[2]);
        c.drawRoundRect(cardBox, 12f, 12f, fill);
        if (!dark) {
            stroke.setStrokeWidth(1f);
            stroke.setColor(k[5]);
            c.drawRoundRect(cardBox, 12f, 12f, stroke);
        }
        // Lane bar on the left.
        fill.setColor(lc);
        r.set(0f, 0f, 5f, CARD_H);
        c.save();
        c.clipRect(r);
        c.drawRoundRect(cardBox, 12f, 12f, fill);
        c.restore();

        // Agent dot + name, meta on the right.
        fill.setColor(agentColor(j.agent, pal));
        c.drawCircle(18f, 17f, 4.5f, fill);
        String m = meta(j);
        setText(12f, MEDIUM, "wait".equals(ln) || "fail".equals(ln) || "fresh".equals(ln) ? lc : k[4]);
        float mw = text.measureText(m);
        float right = "run".equals(ln) ? CARD_W - 30f : CARD_W - 12f;
        c.drawText(m, right - mw, 21f, text);
        setText(12f, MEDIUM, k[4]);
        c.drawText(fit(j.who(), right - mw - 36f), 28f, 21f, text);

        // Headline, up to two lines.
        String head = "run".equals(ln) && j.act != null && !j.act.trim().isEmpty() ? j.act.trim() : j.headline();
        setText(14.5f, BOLD, k[3]);
        lines.clear();
        wrapWords(text, head.isEmpty() ? j.title : head, CARD_W - 26f, 2, lines);
        float ly = 43f;
        for (String l : lines) {
            c.drawText(l, 14f, ly, text);
            ly += 19f;
        }
        // Checklist progress along the bottom edge.
        if ("run".equals(ln) && j.stepTotal > 0) {
            float p = Math.min(1f, j.stepDone / (float) j.stepTotal);
            r.set(14f, CARD_H - 6f, CARD_W - 14f, CARD_H - 3f);
            fill.setColor(k[1]);
            c.drawRoundRect(r, 1.5f, 1.5f, fill);
            r.right = r.left + Math.max(3f, r.width() * p);
            fill.setColor(BLUE);
            c.drawRoundRect(r, 1.5f, 1.5f, fill);
        }
    }

    private static int laneColor(String ln) {
        switch (ln) {
            case "wait":
                return AMBER;
            case "fail":
                return RED;
            case "run":
                return BLUE;
            case "fresh":
                return GREEN;
            default:
                return 0xFF9AA3B2;
        }
    }

    private String meta(Scene.Job j) {
        long nowSec = scene == null ? 0L : scene.nowSec(SystemClock.elapsedRealtime());
        String ln = lane(j);
        long end = j.end > 0 ? j.end : j.upd;
        switch (ln) {
            case "wait":
                return (j.yourTurn() ? "轮到你 " : "等你 ") + FocusPage.mins(nowSec - j.upd);
            case "fail":
                return "出错 " + hhmm(end);
            case "run":
                return j.stepTotal > 0 ? "第 " + Math.min(j.stepDone + 1, j.stepTotal) + "/" + j.stepTotal + " 步"
                        : "已 " + FocusPage.mins(nowSec - j.start);
            case "fresh":
                return "新 · 完成 " + hhmm(end);
            default:
                return (j.quietEnd() != null ? j.quietEnd() + " " : "完成 ") + hhmm(end);
        }
    }

    // ---- touch ------------------------------------------------------------------------------

    private Card cardAt(float vx, float vy) {
        for (int i = order.size() - 1; i >= 0; i--) {
            Card c = order.get(i);
            if (c.leaving || c.job == null) {
                continue;
            }
            if (vx >= c.x.value && vx <= c.x.value + CARD_W && vy >= c.y.value && vy <= c.y.value + CARD_H) {
                return c;
            }
        }
        return null;
    }

    @Override
    void onPress(float vx, float vy) {
        if (sheet.press(vx, vy)) {
            invalidate();
            return;
        }
        pressed = cardAt(vx, vy);
        if (pressed != null) {
            Motion.pressDown(pressed.press);
            invalidate();
        }
    }

    @Override
    void onPressEnd() {
        sheet.pressEnd();
        if (pressed != null) {
            Motion.pressUp(pressed.press);
            pressed = null;
        }
        invalidate();
    }

    @Override
    boolean onTap(float vx, float vy) {
        if (sheet.tap(vx, vy)) {
            invalidate();
            return true;
        }
        Card c = cardAt(vx, vy);
        if (c != null) {
            sheet.show(scene, c.id);
            return true;
        }
        for (int i = 0; i < COLS; i++) {
            if (more[i] > 0 && moreBox[i].contains(vx, vy)) {
                sheet.show(scene, "*");
                return true;
            }
        }
        if (quotaBox.contains(vx, vy) && host != null) {
            sfx(Sfx.BOOP, 1f);
            host.sendAction("local:page:quota");
            return true;
        }
        return false;
    }

    /** Hold a finished or failed card to pick it up. */
    @Override
    boolean onHold(float vx, float vy) {
        if (sheet.isOpen()) {
            return true;
        }
        Card c = cardAt(vx, vy);
        if (c == null || c.job == null) {
            return false;
        }
        String ln = lane(c.job);
        if (!"fresh".equals(ln) && !"fail".equals(ln)) {
            return false;
        }
        dragged = c;
        dragDx = vx - c.x.value;
        dragDy = vy - c.y.value;
        c.lift.target = 1f;
        Motion.pressUp(c.press);
        pressed = null;
        sfx(Sfx.POP, 1.4f);
        invalidate();
        return true;
    }

    @Override
    boolean onDragStart(float vx, float vy, float dx, float dy) {
        return sheet.isOpen();
    }

    @Override
    void onOwnedMove(float vx, float vy) {
        if (dragged == null) {
            return;
        }
        dragged.x.snap(vx - dragDx);
        dragged.y.snap(vy - dragDy);
        boolean over = vy + (CARD_H - dragDy) * 0.5f > tray.top;
        if (over != overTray) {
            overTray = over;
            if (over) {
                sfx(Sfx.TICK, 1.6f);
            }
        }
        invalidate();
    }

    @Override
    void onOwnedEnd(float vx, float vy, float velX, float velY) {
        Card c = dragged;
        dragged = null;
        boolean drop = overTray;
        overTray = false;
        if (c == null) {
            return;
        }
        c.lift.target = 0f;
        if (drop && c.job != null && host != null) {
            Scene.Job j = c.job;
            host.sendAction("ack:" + j.state + ":" + j.upd + ":" + j.id);
            acked.put(j.id, j.upd);
            sfx(Sfx.SPARKLE, 1.1f);
            confetti.burst(vx, vy, 14, 80f, new int[]{GREEN, AMBER, BLUE}, COL_BOTTOM);
            if (scene != null) {
                onBind(scene, true);
            }
        } else {
            // Not dropped on the tray: back to its place.
            sfx(Sfx.LAND, 0.9f);
        }
        invalidate();
    }

    @Override
    public void sheetAction(String action) {
        if (action != null && action.startsWith("ack:")) {
            String[] p = action.split(":", 4);
            if (p.length == 4) {
                try {
                    acked.put(p[3], Long.parseLong(p[2]));
                } catch (NumberFormatException ignored) {
                    // keep the board as it is
                }
            }
        }
        if (host != null) {
            host.sendAction(action);
        }
        if (scene != null) {
            onBind(scene, true);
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
