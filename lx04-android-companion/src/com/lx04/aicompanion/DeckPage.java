package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.os.SystemClock;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Shared ground for the "one big, a few small" layouts (主次赛道, 便当盒, 手牌, 放大镜): every
 * one of them shows the parallel jobs with a clear hierarchy, answers permission requests inside
 * the main item (no modal), lets you take finished work, and keeps the quotas in view.
 *
 * <p>What lives here:
 * <ul>
 *   <li>the ranked item list (a pending approval first, then wait → fail → run → fresh → seen),
 *       who is the main item (approval, a just-finished job celebrating, a job you picked, else the
 *       most urgent), local acknowledgements until the Mac catches up;</li>
 *   <li>inline 允许 / 拒绝 buttons with press feel and a short result state;</li>
 *   <li>{@link Tile}: an item's content recorded once per size variant into a GPU sprite, then only
 *       moved / scaled / cross-faded while its box springs to a new place and size. A frame is a
 *       few round rects plus texture blits; nothing re-measures text while it moves.</li>
 * </ul>
 */
abstract class DeckPage extends ScenePage implements Sprite.Painter, JobSheet.Host {
    static final int AMBER = 0xFFF5A524;
    static final int RED = 0xFFF0524F;
    static final int BLUE = 0xFF3A8DFF;
    static final int GREEN = 0xFF2FBF71;
    static final int GRAY = 0xFF9AA3B2;
    static final Typeface MONO = Typeface.create("monospace", Typeface.NORMAL);

    // Skin slots.
    static final int BG = 0;
    static final int SURF = 1;
    static final int SURF2 = 2;
    static final int INK = 3;
    static final int MUTED = 4;
    static final int LINE = 5;
    static final int TRACK = 6;
    static final int WAIT_SURF = 7;
    static final int CODE = 8;
    static final int CODE_INK = 9;
    static final int DONE_SURF = 10;
    static final int[] DARK = {0xFF0F1218, 0xFF191E28, 0xFF202634, 0xFFEEF1F6, 0xFF8B95A7, 0xFF2A3140,
            0xFF2A3140, 0xFF2E2416, 0xFF0A0D12, 0xFFF2F5F9, 0xFF15231C};
    static final int[] LIGHT = {0xFFF1F2F5, 0xFFFFFFFF, 0xFFF7F8FA, 0xFF18202C, 0xFF7D8798, 0xFFDFE3EA,
            0xFFE6E9EF, 0xFFFFF3DC, 0xFF1B2130, 0xFFF2F5F9, 0xFFE6F6EC};

    protected int[] k = LIGHT;
    protected boolean dark = false;

    /** One thing on screen: a pending approval or a job. */
    static final class Item {
        final String id;
        Scene.Job job;
        Scene.Approval ap;
        /** ask (approval), wait, fail, run, fresh, seen. */
        String lane = "seen";

        Item(String id) {
            this.id = id;
        }

        boolean isAsk() {
            return ap != null;
        }

        boolean ackable() {
            return job != null && ("fresh".equals(lane) || "fail".equals(lane));
        }
    }

    protected final List<Item> items = new ArrayList<>();
    protected Item main;
    protected String pinned;
    protected final Map<String, Long> acked = new HashMap<>();
    private final Map<String, String> lastLane = new HashMap<>();
    protected String cheerId;
    protected long cheerAt;
    protected static final long CHEER_MS = 1700L;

    // Inline approval.
    protected String answeredId;
    protected int answered;
    protected long answeredAt;
    protected final Motion.Spring pressDeny = Motion.pressSpring();
    protected final Motion.Spring pressAllow = Motion.pressSpring();
    protected final RectF denyBtn = new RectF();
    protected final RectF allowBtn = new RectF();
    protected boolean buttonsLive;
    private int downBtn;

    protected final JobSheet sheet;
    protected final Confetti confetti = new Confetti();
    protected final RectF r = new RectF();
    protected final List<String> lines = new ArrayList<>();
    protected long lastMinute = -1L;
    protected long lastStep;
    protected float dt = 0.016f;
    private boolean relayoutPending;

    DeckPage(Context context, AssetStore store) {
        super(context, store);
        Fonts.load(context);
        sheet = new JobSheet(this, this);
    }

    // ---- skin -------------------------------------------------------------------------------

    @Override
    int backgroundColor() {
        return k[BG];
    }

    private boolean wantDark() {
        if (scene == null) {
            return false;
        }
        String s = scene.prefs.scheme;
        if ("light".equals(s)) {
            return false;
        }
        if ("dark".equals(s)) {
            return true;
        }
        return defaultDark() || scene.isNight(SystemClock.elapsedRealtime());
    }

    /** The skin used in "auto" during the day. */
    boolean defaultDark() {
        return false;
    }

    private void applySkin() {
        boolean d = wantDark();
        if (d != dark) {
            dark = d;
            k = d ? DARK : LIGHT;
            skinChanged();
        }
        k = dark ? DARK : LIGHT;
        sheet.setColors(k[INK], k[MUTED], dark ? k[SURF2] : k[SURF], k[TRACK], AMBER);
    }

    /** Re-record everything (skin flip). */
    abstract void skinChanged();

    // ---- data -------------------------------------------------------------------------------

    String lane(Scene.Job j) {
        Long t = acked.get(j.id);
        if (t != null && t == j.upd && ("fresh".equals(j.lane) || "fail".equals(j.lane))) {
            return "seen";
        }
        return j.lane;
    }

    @Override
    final void onBind(Scene s, boolean animate) {
        applySkin();
        boolean live = animate && isActivePage();
        long now = SystemClock.uptimeMillis();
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
        items.clear();
        Scene.Approval ap = s.approval;
        if (ap != null && ap.id.equals(answeredId) && SystemClock.uptimeMillis() - answeredAt > 900L) {
            ap = null; // answered here; the Mac just hasn't dropped it yet
        }
        if (ap == null && answeredId != null && (s.approval == null || !s.approval.id.equals(answeredId))) {
            answeredId = null;
            answered = 0;
        }
        Item ask = null;
        if (ap != null) {
            ask = new Item("ask:" + ap.id);
            ask.ap = ap;
            ask.lane = "ask";
            items.add(ask);
        }
        for (Scene.Job j : FlapPage.ordered(s.jobs)) {
            if (ask != null && ask.job == null && "wait".equals(j.lane) && sameSource(ap, j)) {
                ask.job = j; // the approval stands for this job
                continue;
            }
            Item item = new Item(j.id);
            item.job = j;
            item.lane = lane(j);
            items.add(item);
        }
        // Re-sort with local acks applied (an acked job drops to the end).
        java.util.Collections.sort(items, new java.util.Comparator<Item>() {
            @Override
            public int compare(Item a, Item b) {
                int ra = rank(a.lane), rb = rank(b.lane);
                if (ra != rb) {
                    return ra - rb;
                }
                long ua = a.job == null ? 0L : a.job.upd;
                long ub = b.job == null ? 0L : b.job.upd;
                return Long.compare(ub, ua);
            }
        });
        // State changes: a job that just finished gets the stage for a moment.
        Map<String, String> seenNow = new HashMap<>();
        for (Item item : items) {
            String before = lastLane.get(item.id);
            seenNow.put(item.id, item.lane);
            if (live && before != null && !before.equals(item.lane)) {
                if ("fresh".equals(item.lane) && ("run".equals(before) || "wait".equals(before))) {
                    cheerId = item.id;
                    cheerAt = now;
                }
                laneChanged(item, before);
            }
        }
        lastLane.clear();
        lastLane.putAll(seenNow);
        pickMain(now);
        sheet.rebind(s);
        layoutAndKey(live);
        invalidate();
    }

    private void layoutAndKey(boolean animate) {
        layout(animate);
        for (Tile t : tileOrder) {
            if (t.item != null) {
                for (int v = 0; v < t.keys.length; v++) {
                    t.keys[v] = contentKey(t, v);
                }
            }
        }
    }

    private static boolean sameSource(Scene.Approval ap, Scene.Job j) {
        String a = ap.agent == null ? "" : ap.agent.toLowerCase(java.util.Locale.US);
        String b = j.agent == null ? "" : j.agent.toLowerCase(java.util.Locale.US);
        boolean agent = a.isEmpty() || b.contains(a) || a.contains(b);
        boolean ws = ap.ws == null || ap.ws.isEmpty() || ap.ws.equals(j.ws);
        return agent && ws;
    }

    static int rank(String lane) {
        switch (lane) {
            case "ask":
                return -1;
            case "wait":
                return 0;
            case "fail":
                return 1;
            case "run":
                return 2;
            case "fresh":
                return 3;
            default:
                return 4;
        }
    }

    private void pickMain(long now) {
        Item m = null;
        if (!items.isEmpty() && items.get(0).isAsk()) {
            m = items.get(0);
        }
        if (m == null && cheerId != null && now - cheerAt < CHEER_MS) {
            m = find(cheerId);
        }
        if (m == null && pinned != null) {
            m = find(pinned);
            if (m == null || "seen".equals(m.lane)) {
                pinned = null;
                m = null;
            }
        }
        if (m == null && !items.isEmpty()) {
            m = items.get(0);
        }
        main = m;
    }

    protected Item find(String id) {
        for (Item i : items) {
            if (i.id.equals(id)) {
                return i;
            }
        }
        return null;
    }

    /** Items other than the main one, in rank order. */
    protected List<Item> others() {
        List<Item> out = new ArrayList<>();
        for (Item i : items) {
            if (i != main) {
                out.add(i);
            }
        }
        return out;
    }

    /** Make {@code id} the main item (a tap on a small one). */
    protected void pin(String id) {
        pinned = id;
        pickMain(SystemClock.uptimeMillis());
        layoutAndKey(true);
        invalidate();
    }

    protected void relayout() {
        if (scene == null) {
            return;
        }
        pickMain(SystemClock.uptimeMillis());
        layoutAndKey(true);
    }

    /** Places everything for the current {@link #items} / {@link #main}. */
    abstract void layout(boolean animate);

    void laneChanged(Item item, String before) {
    }

    @Override
    void onEnter() {
        super.onEnter();
        applySkin();
        entered();
    }

    abstract void entered();

    // ---- frame ------------------------------------------------------------------------------

    /** Per-frame bookkeeping; call first in drawPage. Returns false when there's no scene. */
    protected boolean beginFrame(long now) {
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
        dt = lastStep == 0L ? 0.016f : Math.min(0.05f, (now - lastStep) / 1000f);
        lastStep = now;
        // A celebration ends, a pick goes stale, an answered request goes away: lay out again.
        if (cheerId != null && now - cheerAt >= CHEER_MS) {
            cheerId = null;
            relayoutPending = true;
        }
        if (pinned != null && now - lastTouchAt > 180000L) {
            pinned = null;
            relayoutPending = true;
        }
        if (answeredId != null && answered != 0 && now - answeredAt > 900L && main != null && main.isAsk()) {
            onBind(scene, true);
        }
        if (relayoutPending) {
            relayoutPending = false;
            relayout();
        }
        return true;
    }

    /** True while {@code it} should wear its "attention" pulse. */
    protected boolean needsYou(Item it) {
        return it != null && ("ask".equals(it.lane) || "wait".equals(it.lane));
    }

    protected boolean anyNeeds() {
        for (Item i : items) {
            if (needsYou(i)) {
                return true;
            }
        }
        return false;
    }

    protected boolean anyRun() {
        for (Item i : items) {
            if ("run".equals(i.lane)) {
                return true;
            }
        }
        return false;
    }

    protected int countLane(String lane) {
        int n = 0;
        for (Item i : items) {
            if (lane.equals(i.lane)) {
                n++;
            }
        }
        return n;
    }

    protected boolean cheering(Item it, long now) {
        return it != null && it.id.equals(cheerId) && now - cheerAt < CHEER_MS;
    }

    // ---- words ------------------------------------------------------------------------------

    static int laneColor(String lane) {
        switch (lane) {
            case "ask":
            case "wait":
                return AMBER;
            case "fail":
                return RED;
            case "run":
                return BLUE;
            case "fresh":
                return GREEN;
            default:
                return GRAY;
        }
    }

    static String laneLabel(String lane) {
        switch (lane) {
            case "ask":
            case "wait":
                return "等你确认";
            case "fail":
                return "出错了";
            case "run":
                return "在干活";
            case "fresh":
                return "完成了";
            default:
                return "已收下";
        }
    }

    protected String who(Item it) {
        if (it.isAsk()) {
            Scene.Approval a = it.ap;
            return a.ws == null || a.ws.isEmpty() ? a.agent : a.agent + " · " + a.ws;
        }
        return it.job.who();
    }

    protected String agentOf(Item it) {
        return it.isAsk() ? it.ap.agent : it.job.agent;
    }

    /** The big line: what it wants / is doing / said. */
    protected String headline(Item it) {
        if (it.isAsk()) {
            String t = it.ap.title == null || it.ap.title.isEmpty() ? "想执行一个操作" : it.ap.title;
            return t;
        }
        Scene.Job j = it.job;
        String h = j.headline();
        return h.isEmpty() ? j.title : h;
    }

    /** What a running job is doing right now ("运行 cargo test"), or "". */
    protected static String doing(Item it) {
        if (it.job == null || !"run".equals(it.lane) || it.job.act == null) {
            return "";
        }
        return it.job.act.trim();
    }

    /** The task's name (the second line under a "doing now" headline). */
    protected String taskName(Item it) {
        if (it.isAsk()) {
            return it.job != null ? it.job.title : "";
        }
        return it.job.title == null ? "" : it.job.title;
    }

    protected long nowSec() {
        return scene == null ? 0L : scene.nowSec(SystemClock.elapsedRealtime());
    }

    /** "等你 3 分钟", "第 2/5 步", "完成 14:20"… */
    protected String meta(Item it) {
        long now = nowSec();
        if (it.isAsk()) {
            Scene.Approval a = it.ap;
            String w = a.since > 0 && now > a.since ? "等了 " + FocusPage.mins(now - a.since) : "刚刚";
            return a.more > 0 ? w + " · 还有 " + a.more + " 个" : w;
        }
        Scene.Job j = it.job;
        long end = j.end > 0 ? j.end : j.upd;
        switch (it.lane) {
            case "wait":
                return (j.yourTurn() ? "轮到你 " : "等你 ") + FocusPage.mins(now - j.upd);
            case "fail":
                return "出错 " + hhmm(end);
            case "run":
                return j.stepTotal > 0 ? "第 " + Math.min(j.stepDone + 1, j.stepTotal) + "/" + j.stepTotal + " 步 · 已 "
                        + FocusPage.mins(now - j.start) : "已 " + FocusPage.mins(now - j.start);
            case "fresh": {
                String chg = j.changeLine();
                return "完成 " + hhmm(end) + (chg != null ? " · " + chg : " · 用了 " + FocusPage.mins(Math.max(0L, end - j.start)));
            }
            default:
                return (j.quietEnd() != null ? j.quietEnd() + " " : "完成 ") + hhmm(end);
        }
    }

    /** 0..1 checklist progress, 1 when finished, -1 when unknown. */
    protected static float progress(Item it) {
        if (it.isAsk() || it.job == null) {
            return -1f;
        }
        if ("fresh".equals(it.lane) || "seen".equals(it.lane)) {
            return 1f;
        }
        Scene.Job j = it.job;
        if (j.stepTotal > 0) {
            // Still running with every box ticked: close to the line, not on it.
            return Math.min(0.94f, j.stepDone / (float) j.stepTotal);
        }
        return -1f;
    }

    /** Where a job without a checklist sits on a track: time-based, slowing, never "done". */
    protected float trackPos(Item it) {
        float p = progress(it);
        if (p >= 0f) {
            return p;
        }
        if (it.job == null) {
            return 0.5f;
        }
        long secs = Math.max(0L, nowSec() - it.job.start);
        return 0.9f * (1f - (float) Math.exp(-secs / 900.0)); // 15 min ≈ 57 %
    }

    // ---- quotas -----------------------------------------------------------------------------

    /** A quota window flattened for display. */
    static final class Q {
        String name;
        float pct;
        long reset;
        int color;
    }

    protected final List<Q> quotas = new ArrayList<>();

    /** Up to {@code max} windows: every provider's main one, then the long ones. */
    protected List<Q> quotaList(int max) {
        quotas.clear();
        if (scene == null) {
            return quotas;
        }
        for (int pass = 0; pass < 2; pass++) {
            for (Scene.Quota q : scene.quotas) {
                Scene.Window w = pass == 0 ? (q.primary != null ? q.primary : q.secondary)
                        : (q.primary != null ? q.secondary : null);
                if (w == null || quotas.size() >= max) {
                    continue;
                }
                Q o = new Q();
                String nm = q.name != null && !q.name.isEmpty() ? q.name : q.shortName;
                o.name = w.label != null && !w.label.isEmpty() ? nm + " " + w.label : nm;
                o.pct = w.pct;
                o.reset = w.reset;
                o.color = quotaColor(w.pct);
                quotas.add(o);
            }
        }
        return quotas;
    }

    static int quotaColor(float pct) {
        return pct <= 10f ? RED : pct <= 30f ? AMBER : GREEN;
    }

    /** The agent's own quota (its "fuel"), or null. */
    protected Q fuelFor(String agent) {
        if (scene == null || agent == null) {
            return null;
        }
        String a = agent.toLowerCase(java.util.Locale.US);
        for (Scene.Quota q : scene.quotas) {
            String n = (q.id + " " + q.name).toLowerCase(java.util.Locale.US);
            boolean match = (a.contains("claude") && n.contains("claude"))
                    || (a.contains("codex") && (n.contains("codex") || n.contains("openai")))
                    || (a.contains("gemini") && n.contains("gemini"))
                    || (a.contains("antigravity") && (n.contains("antigravity") || n.contains("gemini")))
                    || (!a.isEmpty() && n.contains(a));
            Scene.Window w = q.primary != null ? q.primary : q.secondary;
            if (match && w != null) {
                Q o = new Q();
                o.name = q.name != null && !q.name.isEmpty() ? q.name : q.shortName;
                if (w.label != null && !w.label.isEmpty()) {
                    o.name += " " + w.label;
                }
                o.pct = w.pct;
                o.reset = w.reset;
                o.color = quotaColor(w.pct);
                return o;
            }
        }
        return null;
    }

    protected long quotaKey(long h) {
        if (scene == null) {
            return h;
        }
        h = Sprite.mix(h, scene.offline ? "off" : "on");
        for (Scene.Quota q : scene.quotas) {
            h = Sprite.mix(h, q.name);
            h = Sprite.mix(h, q.primary == null ? -1f : Math.round(q.primary.pct));
            h = Sprite.mix(h, q.secondary == null ? -1f : Math.round(q.secondary.pct));
        }
        return h;
    }

    /** Earliest reset among windows under 30 %, as "重置 14:20", else "". */
    protected String resetNote() {
        long best = Long.MAX_VALUE;
        if (scene != null) {
            for (Scene.Quota q : scene.quotas) {
                for (Scene.Window w : new Scene.Window[]{q.primary, q.secondary}) {
                    if (w != null && w.reset > 0 && w.reset < best) {
                        best = w.reset;
                    }
                }
            }
        }
        return best == Long.MAX_VALUE ? "" : "重置 " + hhmm(best);
    }

    // ---- shared painters (content only, local coordinates) -----------------------------------

    protected void paintPill(Canvas c, String label, int color, float right, float baseline, float size) {
        setText(size, BOLD, color);
        float tw = text.measureText(label);
        float ph = size + 10f;
        r.set(right - tw - 20f, baseline - size - 2f, right, baseline - size - 2f + ph);
        fill.setColor(Motion.withAlpha(color, dark ? 0.16f : 0.13f));
        c.drawRoundRect(r, ph / 2f, ph / 2f, fill);
        c.drawText(label, r.left + 10f, baseline + 1f, text);
    }

    /** Agent dot + who, left; status pill, right. Returns nothing. */
    protected void paintWhoRow(Canvas c, Item it, float x, float baseline, float w, float size) {
        String lbl = laneLabel(it.lane);
        if (it.job != null && it.job.yourTurn() && "wait".equals(it.lane)) {
            lbl = "轮到你了";
        } else if (it.job != null && it.job.quietEnd() != null && "seen".equals(it.lane)) {
            lbl = it.job.quietEnd();
        }
        int lc = laneColor(it.lane);
        setText(size - 1f, BOLD, lc);
        float pillW = text.measureText(lbl) + 20f;
        fill.setColor(agentColor(agentOf(it), pal));
        c.drawCircle(x + 5f, baseline - size * 0.36f, size * 0.33f, fill);
        setText(size, MEDIUM, k[MUTED]);
        c.drawText(fit(who(it), w - pillW - 30f), x + 16f, baseline, text);
        paintPill(c, lbl, lc, x + w, baseline, size - 1f);
    }

    /** The request in a code box; returns the box bottom. */
    protected float paintCodeBox(Canvas c, String summary, float x, float y, float w, float size, int maxLines) {
        String sum = summary == null || summary.isEmpty() ? "（没有更多细节，回电脑上看）" : summary.replace('\n', ' ');
        setText(size, MONO, k[CODE_INK]);
        lines.clear();
        wrapWords(text, "$ " + sum, w - 32f, maxLines, lines);
        float lh = size * 1.38f;
        float h = 22f + lines.size() * lh;
        r.set(x, y, x + w, y + h);
        fill.setColor(k[CODE]);
        c.drawRoundRect(r, 14f, 14f, fill);
        float ly = y + 11f + size;
        for (String l : lines) {
            c.drawText(l, x + 16f, ly, text);
            ly += lh;
        }
        return y + h;
    }

    // ---- inline approval buttons (live) -----------------------------------------------------

    /** Places the two buttons along the bottom of {@code box}. */
    protected void placeButtons(float left, float right, float bottom, float h) {
        float gap = 14f;
        float w = (right - left - gap) / 2f;
        denyBtn.set(left, bottom - h, left + w, bottom);
        allowBtn.set(left + w + gap, bottom - h, right, bottom);
    }

    /** Draws 拒绝 / 允许 (or the result) at {@link #denyBtn} / {@link #allowBtn}. */
    protected boolean drawButtons(Canvas c, Item ask, float alpha, long now) {
        buttonsLive = alpha > 0.6f;
        boolean moving = pressDeny.step(dt) | pressAllow.step(dt);
        boolean mine = ask != null && ask.ap != null && ask.ap.id.equals(answeredId) && answered != 0;
        drawButton(c, denyBtn, mine && answered < 0 ? "已拒绝" : "拒绝", RED, false,
                pressDeny.value, mine && answered < 0, alpha * (mine && answered > 0 ? 0.35f : 1f));
        drawButton(c, allowBtn, mine && answered > 0 ? "已允许 ✓" : "允许", GREEN, true,
                pressAllow.value, mine && answered > 0, alpha * (mine && answered < 0 ? 0.35f : 1f));
        return moving || mine;
    }

    protected void drawButton(Canvas c, RectF b, String label, int color, boolean solid, float press,
                            boolean chosen, float alpha) {
        float s = Motion.pressScale(press);
        int save = c.save();
        c.scale(s, s, b.centerX(), b.centerY());
        float rad = Math.min(18f, b.height() / 2f);
        if (solid || chosen) {
            fill.setColor(Motion.withAlpha(Motion.mix(color, 0xFF000000, press * 0.12f), alpha));
            c.drawRoundRect(b, rad, rad, fill);
        } else {
            fill.setColor(Motion.withAlpha(color, alpha * (0.08f + press * 0.1f)));
            c.drawRoundRect(b, rad, rad, fill);
            stroke.setStrokeWidth(2.5f);
            stroke.setColor(Motion.withAlpha(color, alpha));
            r.set(b);
            r.inset(1.25f, 1.25f);
            c.drawRoundRect(r, rad, rad, stroke);
        }
        setText(Math.min(24f, b.height() * 0.42f), BOLD, Motion.withAlpha(solid || chosen ? 0xFFFFFFFF : color, alpha));
        drawTextCentered(c, label, b.centerX(), b.centerY() + text.getTextSize() * 0.36f, b.width() - 12f);
        c.restoreToCount(save);
    }

    private static boolean hitBtn(RectF b, float x, float y) {
        return x >= b.left - 8f && x <= b.right + 8f && y >= b.top - 10f && y <= b.bottom + 10f;
    }

    /** Press on a button: true if handled. */
    protected boolean buttonsPress(float vx, float vy) {
        if (!buttonsLive || main == null || !main.isAsk() || answered != 0) {
            return false;
        }
        downBtn = hitBtn(denyBtn, vx, vy) ? 1 : hitBtn(allowBtn, vx, vy) ? 2 : 0;
        if (downBtn == 1) {
            Motion.pressDown(pressDeny);
        } else if (downBtn == 2) {
            Motion.pressDown(pressAllow);
        }
        return downBtn != 0;
    }

    protected void buttonsRelease() {
        Motion.pressUp(pressDeny);
        Motion.pressUp(pressAllow);
    }

    protected boolean buttonsTap(float vx, float vy) {
        int was = downBtn;
        downBtn = 0;
        if (!buttonsLive || main == null || !main.isAsk()) {
            return false;
        }
        if (answered != 0) {
            return hitBtn(denyBtn, vx, vy) || hitBtn(allowBtn, vx, vy);
        }
        boolean deny = hitBtn(denyBtn, vx, vy);
        boolean allow = hitBtn(allowBtn, vx, vy);
        if ((deny && was == 1) || (allow && was == 2)) {
            answer(main, allow);
            return true;
        }
        return deny || allow;
    }

    private void answer(Item ask, boolean allow) {
        answeredId = ask.ap.id;
        answered = allow ? 1 : -1;
        answeredAt = SystemClock.uptimeMillis();
        sfx(allow ? Sfx.SPARKLE : Sfx.BOOP, allow ? 1.1f : 0.8f);
        if (allow) {
            confetti.burst(allowBtn.centerX(), allowBtn.top, 16, allowBtn.width() * 0.7f,
                    new int[]{GREEN, AMBER, BLUE, 0xFFFF7AA8}, H);
        }
        answeredItem(ask, allow);
        if (host != null) {
            host.sendAction("approve:" + ask.ap.id + ":" + (allow ? "allow" : "deny"));
        }
        invalidate();
    }

    /** Hook: the request was just answered here. */
    void answeredItem(Item ask, boolean allow) {
    }

    /** A "no" shake offset for the answered request, 0 otherwise. */
    protected float denyShake(long now) {
        if (answered >= 0 || answeredId == null) {
            return 0f;
        }
        float t = (now - answeredAt) / 1000f;
        return (float) Math.sin(t * 40f) * 9f * Math.max(0f, 1f - t * 2.5f);
    }

    // ---- acknowledgements -------------------------------------------------------------------

    protected void ack(Item it, float fx, float fy) {
        if (it == null || !it.ackable() || host == null) {
            return;
        }
        Scene.Job j = it.job;
        host.sendAction("ack:" + j.state + ":" + j.upd + ":" + j.id);
        acked.put(j.id, j.upd);
        sfx(Sfx.SPARKLE, 1.1f);
        confetti.burst(fx, fy, 14, 80f, new int[]{GREEN, AMBER, BLUE}, H);
        if (it.id.equals(pinned)) {
            pinned = null;
        }
        if (scene != null) {
            onBind(scene, true);
        }
    }

    /** Takes every finished job at once; returns how many. */
    protected int ackAll(float fx, float fy, float spread) {
        int n = 0;
        if (host == null) {
            return 0;
        }
        for (Item it : items) {
            if ("fresh".equals(it.lane) && it.job != null) {
                Scene.Job j = it.job;
                host.sendAction("ack:" + j.state + ":" + j.upd + ":" + j.id);
                acked.put(j.id, j.upd);
                n++;
            }
        }
        if (n > 0) {
            sfx(Sfx.SPARKLE, 1.2f);
            confetti.burst(fx, fy, 22, spread, new int[]{GREEN, AMBER, BLUE, 0xFFFF7AA8}, H);
            if (scene != null) {
                onBind(scene, true);
            }
        }
        return n;
    }

    // ---- sheet ------------------------------------------------------------------------------

    @Override
    public void sheetAction(String action) {
        if (action != null && action.startsWith("ack:")) {
            String[] p = action.split(":", 4);
            if (p.length == 4) {
                try {
                    acked.put(p[3], Long.parseLong(p[2]));
                } catch (NumberFormatException ignored) {
                    // keep it as it is
                }
            }
            sfx(Sfx.SPARKLE, 1.1f);
            confetti.burst(400f, 300f, 16, 160f, new int[]{GREEN, AMBER, BLUE}, H);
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

    /** Opens the detail sheet for an item (approvals have no sheet: they're already open). */
    protected boolean openSheet(Item it) {
        if (it == null || it.isAsk() || it.job == null) {
            return false;
        }
        sheet.show(scene, it.job.id);
        return true;
    }

    // ---- touch plumbing ---------------------------------------------------------------------

    @Override
    void onPressEnd() {
        sheet.pressEnd();
        buttonsRelease();
        pressEnded();
        invalidate();
    }

    void pressEnded() {
    }

    @Override
    boolean onDragStart(float vx, float vy, float dx, float dy) {
        return sheet.isOpen();
    }

    // ---- tiles ------------------------------------------------------------------------------

    /**
     * An item's box. The background is drawn live at the box's current rect (one round rect);
     * the content is a sprite per size variant, drawn top-left anchored at a uniform scale, and
     * cross-faded when the variant changes, so a small card can grow into the main one smoothly.
     */
    final class Tile {
        final int sid;
        Item item;
        final Motion.Spring x;
        final Motion.Spring y;
        final Motion.Spring w;
        final Motion.Spring h;
        final Motion.Spring alpha = new Motion.Spring(0f, 150f, 22f);
        final Motion.Spring press = Motion.pressSpring();
        final Motion.Spring morph = new Motion.Spring(1f, 170f, 24f);
        final Motion.Spring rot = new Motion.Spring(0f, 170f, 20f);
        final Motion.Spring lift = new Motion.Spring(0f, 240f, 24f);
        /** Page-specific motion (a car's place on its track, a card's flip). */
        final Motion.Spring aux = new Motion.Spring(0f, 40f, 11f);
        /** Page-specific one-shot flag (a celebration already thrown). */
        boolean fired;
        /** Background colour, cross-faded when the item's state changes. */
        int bgFrom;
        int bgTo;
        final Motion.Spring bgT = new Motion.Spring(1f, 120f, 22f);
        final Sprite[] sprites;
        final float[] vw;
        final float[] vh;
        /** Content keys per variant, refreshed after each layout (not every frame). */
        final long[] keys;
        int variant = -1;
        int prevVariant = -1;
        boolean visible;
        boolean leaving;
        int slot;
        final RectF box = new RectF();

        Tile(int sid, int variants, float stiffness, float damping) {
            this.sid = sid;
            x = new Motion.Spring(0f, stiffness, damping);
            y = new Motion.Spring(0f, stiffness, damping);
            w = new Motion.Spring(0f, stiffness, damping);
            h = new Motion.Spring(0f, stiffness, damping);
            sprites = new Sprite[variants];
            vw = new float[variants];
            vh = new float[variants];
            keys = new long[variants];
            for (int i = 0; i < variants; i++) {
                sprites[i] = new Sprite(DeckPage.this, "deck-tile", sid * 8 + i, 2);
            }
        }

        /** Target box and size variant (content recorded at exactly this size). */
        void target(float tx, float ty, float tw, float th, int v, boolean animate) {
            x.target = tx;
            y.target = ty;
            w.target = tw;
            h.target = th;
            if (v != variant) {
                if (animate && variant >= 0 && alpha.value > 0.05f) {
                    prevVariant = variant;
                    morph.snap(0f);
                    morph.target = 1f;
                } else {
                    prevVariant = -1;
                    morph.snap(1f);
                }
                variant = v;
            }
            vw[v] = tw;
            vh[v] = th;
            if (!animate) {
                x.snap(tx);
                y.snap(ty);
                w.snap(tw);
                h.snap(th);
            }
        }

        boolean step(float dt) {
            boolean m = x.step(dt);
            m |= y.step(dt);
            m |= w.step(dt);
            m |= h.step(dt);
            m |= alpha.step(dt);
            m |= press.step(dt);
            m |= morph.step(dt);
            m |= rot.step(dt);
            m |= lift.step(dt);
            m |= aux.step(dt);
            m |= bgT.step(dt);
            if (!m && prevVariant >= 0) {
                prevVariant = -1;
            }
            return m;
        }

        /** Current background for target colour {@code to} (fades from the previous one). */
        int bg(int to) {
            if (bgTo == 0) {
                bgFrom = to;
                bgTo = to;
            } else if (to != bgTo) {
                bgFrom = Motion.mix(bgFrom, bgTo, bgT.value);
                bgTo = to;
                bgT.snap(0f);
                bgT.target = 1f;
            }
            return Motion.mix(bgFrom, bgTo, Motion.clamp(bgT.value, 0f, 1f));
        }

        boolean settled() {
            return x.atRest() && y.atRest() && w.atRest() && h.atRest() && morph.atRest();
        }

        RectF rect() {
            box.set(x.value, y.value, x.value + Math.max(0f, w.value), y.value + Math.max(0f, h.value));
            return box;
        }

        void release() {
            for (Sprite s : sprites) {
                s.release();
            }
        }

        void invalidate() {
            for (Sprite s : sprites) {
                s.invalidate();
            }
        }
    }

    private final RectF contentBox = new RectF();

    /** Draws a tile's content variants at its current box. */
    protected void drawContent(Canvas c, Tile t, float alpha) {
        if (t.item == null || t.variant < 0) {
            return;
        }
        float m = Motion.clamp(t.morph.value, 0f, 1f);
        if (t.prevVariant >= 0 && m < 0.999f) {
            drawVariant(c, t, t.prevVariant, alpha * (1f - m) * (1f - m));
        }
        drawVariant(c, t, t.variant, alpha * (t.prevVariant >= 0 ? Math.min(1f, m * 1.25f) : 1f));
    }

    protected void drawVariant(Canvas c, Tile t, int v, float alpha) {
        float vw = t.vw[v], vh = t.vh[v];
        if (vw <= 0f || vh <= 0f || alpha <= 0.01f) {
            return;
        }
        float s = Math.min(t.w.value / vw, t.h.value / vh);
        s = Motion.clamp(s, 0.05f, 2f);
        contentBox.set(0f, 0f, vw, vh);
        t.sprites[v].draw(c, contentBox, t.keys[v], t.x.value, t.y.value, s, s, 0f, 0f, alpha, this);
    }

    /**
     * While nothing moves, record one not-yet-recorded face per frame (off-screen), so the first
     * swap / magnification doesn't have to lay out text mid-animation. True if it recorded.
     */
    protected boolean prewarm(Canvas c, boolean busy) {
        if (busy || !c.isHardwareAccelerated() || !StaticLayer.available()) {
            return false;
        }
        for (Tile t : tileOrder) {
            if (t.item == null || t.leaving) {
                continue;
            }
            for (int v = 0; v < t.sprites.length; v++) {
                if (t.vw[v] <= 0f || t.vh[v] <= 0f) {
                    continue;
                }
                long key = t.keys[v];
                if (!t.sprites[v].isCurrent(key)) {
                    contentBox.set(0f, 0f, t.vw[v], t.vh[v]);
                    // On screen (an off-screen layer is culled and only rasterised later, mid-animation),
                    // but a few pixels wide and almost transparent.
                    t.sprites[v].draw(c, contentBox, key, 0f, 0f, 0.01f, 0.01f, 0f, 0f, 0.005f, this);
                    return true;
                }
            }
        }
        return false;
    }

    private long contentKey(Tile t, int v) {
        long h = Sprite.mix(dark ? 17L : 9L, (long) v);
        h = Sprite.mix(h, t.vw[v]);
        h = Sprite.mix(h, t.vh[v]);
        h = Sprite.mix(h, t.item.id);
        h = Sprite.mix(h, t.item.lane);
        h = Sprite.mix(h, headline(t.item));
        h = Sprite.mix(h, doing(t.item));
        h = Sprite.mix(h, meta(t.item));
        h = Sprite.mix(h, who(t.item));
        if (t.item.isAsk()) {
            h = Sprite.mix(h, t.item.ap.summary);
        } else {
            h = Sprite.mix(h, (float) (t.item.job.stepDone * 100 + t.item.job.stepTotal));
            h = Sprite.mix(h, t.item.job.stepCur);
        }
        return extraKey(t, v, h);
    }

    /** Pages can fold more into a content key (a fuel gauge, a count). */
    long extraKey(Tile t, int v, long h) {
        return h;
    }

    protected final Map<String, Tile> tiles = new HashMap<>();
    protected final List<Tile> tileOrder = new ArrayList<>();
    private int nextSid = 2;

    protected Tile tileFor(Item it, int variants, float stiffness, float damping) {
        Tile t = tiles.get(it.id);
        if (t == null) {
            t = new Tile(nextSid++, variants, stiffness, damping);
            tiles.put(it.id, t);
            tileOrder.add(t);
        }
        t.item = it;
        t.visible = true;
        t.leaving = false;
        return t;
    }

    /** Marks all tiles invisible before a layout pass. */
    protected void beginTiles() {
        for (Tile t : tileOrder) {
            t.visible = false;
        }
    }

    /** Tiles not placed by this pass fade out (or drop at once). */
    protected void endTiles(boolean animate) {
        for (int i = tileOrder.size() - 1; i >= 0; i--) {
            Tile t = tileOrder.get(i);
            if (!t.visible) {
                if (animate && t.alpha.value > 0.02f) {
                    t.leaving = true;
                    t.alpha.target = 0f;
                } else {
                    dropTile(t);
                }
            }
        }
    }

    protected void dropTile(Tile t) {
        tileOrder.remove(t);
        for (Map.Entry<String, Tile> e : tiles.entrySet()) {
            if (e.getValue() == t) {
                tiles.remove(e.getKey());
                break;
            }
        }
        t.release();
    }

    /** Steps all tiles, drops faded-out ones; true while anything moves. */
    protected boolean stepTiles() {
        boolean m = false;
        for (int i = tileOrder.size() - 1; i >= 0; i--) {
            Tile t = tileOrder.get(i);
            m |= t.step(dt);
            if (t.leaving && t.alpha.value <= 0.02f && t.alpha.atRest()) {
                dropTile(t);
            }
        }
        return m;
    }

    protected Tile tileAt(float vx, float vy) {
        for (int i = tileOrder.size() - 1; i >= 0; i--) {
            Tile t = tileOrder.get(i);
            if (t.leaving || t.item == null || t.alpha.value < 0.3f) {
                continue;
            }
            if (t.rect().contains(vx, vy)) {
                return t;
            }
        }
        return null;
    }

    protected void invalidateTiles() {
        for (Tile t : tileOrder) {
            t.invalidate();
        }
    }

    @Override
    public void paint(Canvas c, int id) {
        int sid = id / 8, v = id % 8;
        for (Tile t : tileOrder) {
            if (t.sid == sid && t.item != null) {
                paintContent(c, t.item, v, t.vw[v], t.vh[v]);
                return;
            }
        }
        paintOther(c, id);
    }

    /** Content of an item at size variant {@code v}, in local coordinates (0,0)-(w,h). */
    abstract void paintContent(Canvas c, Item it, int v, float w, float h);

    /** Other sprites of the page (ids below 16). */
    void paintOther(Canvas c, int id) {
    }

    /** Soft drop shadow under a box (two faint layers). */
    protected void shadow(Canvas c, RectF b, float rad, float strength) {
        if (strength <= 0.01f) {
            return;
        }
        float a = (dark ? 0.34f : 0.06f) * strength;
        fill.setColor(Motion.withAlpha(0xFF000000, a));
        r.set(b.left + 4f, b.top + 6f, b.right - 4f, b.bottom + 6f + 4f * strength);
        c.drawRoundRect(r, rad, rad, fill);
        r.inset(-5f, -3f);
        r.offset(0f, 2f);
        fill.setColor(Motion.withAlpha(0xFF000000, a * 0.55f));
        c.drawRoundRect(r, rad + 4f, rad + 4f, fill);
    }

    /** The amber "needs you" breathing outline. */
    protected void attention(Canvas c, RectF b, float rad, long now, float alpha) {
        float p = (now % 1600L) / 1600f;
        stroke.setStrokeWidth(2.5f);
        stroke.setColor(Motion.withAlpha(AMBER, alpha * 0.6f * (1f - p)));
        r.set(b);
        r.inset(-9f * p, -9f * p);
        c.drawRoundRect(r, rad + 9f * p, rad + 9f * p, stroke);
        stroke.setColor(Motion.withAlpha(AMBER, alpha * 0.9f));
        stroke.setStrokeWidth(2f);
        r.set(b);
        r.inset(1f, 1f);
        c.drawRoundRect(r, rad, rad, stroke);
    }

    /** A small live "working" dot with a ripple. */
    protected void runDot(Canvas c, float cx, float cy, long now, float alpha) {
        float p = (now % 1400L) / 1400f;
        fill.setColor(Motion.withAlpha(BLUE, alpha * 0.3f * (1f - p)));
        c.drawCircle(cx, cy, 4f + 9f * p, fill);
        fill.setColor(Motion.withAlpha(BLUE, alpha));
        c.drawCircle(cx, cy, 4f, fill);
    }

    /** Idle redraw: pulses need ~15 fps, running work ~10 fps, otherwise once a second. */
    @Override
    long idleFrameMs() {
        if (anyNeeds() || answeredId != null) {
            return 66L;
        }
        return anyRun() ? 100L : 1000L;
    }

}
