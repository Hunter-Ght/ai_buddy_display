package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Shader;
import android.os.SystemClock;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * 焦点卡: one big card for whatever matters most right now, the buddy living on it, the other
 * jobs on the side and quota rings below. The layout never changes; scenes are animations:
 * <ul>
 *   <li>等你确认 → the buddy's colour, cards stack when several wait (tap to flip through);</li>
 *   <li>出错 → red card that shakes, buddy dizzy-sad; "知道了" marks it seen on the Mac;</li>
 *   <li>额度告急 → dark card, the low ring pulses; "知道了" hides it until the quota changes;</li>
 *   <li>刚完成 → green card with a burst for ~45 s or until "收下";</li>
 *   <li>进行中 → the longest running job, big minutes and a creeping bar;</li>
 *   <li>空闲 → a clock; 深夜 → dark, the buddy falls asleep.</li>
 * </ul>
 * Card changes flip, a different job in the same scene slides in. Long-press the buddy for the
 * buddy wheel, or throw it off the card (drag up and let go fast) for the next buddy; the choice
 * goes back to the Mac so every layout follows.
 */
final class FocusPage extends ScenePage implements CharacterActor.Listener {
    static final String[] BUDDIES = {"lulu", "doujie", "mochi", "capy", "clawd"};

    private static final float LOW_QUOTA = 10f;
    private static final long DONE_SHOW_MS = 45000L;
    private static final long ACK_TIMEOUT_MS = 5000L;
    private static final long WAIT_ROTATE_MS = 8000L;
    private static final long FLIP_OUT_MS = 180L;
    private static final long FLIP_IN_MS = 300L;
    private static final long SAY_MS = 2300L;
    private static final long THROW_MS = 320L;
    private static final long DROP_MS = 560L;

    private static final RectF CARD = new RectF(18f, 18f, 488f, 348f);
    private static final float SIDE_X = 504f;
    private static final float SIDE_R = 782f;
    private static final RectF ACTOR_BOX = new RectF(262f, 104f, 492f, 384f);

    /** Light and dark skins (same colours as the Mac's static picture in focus.rs). */
    private static final int[] LIGHT = {0xFFF2F4F8, 0xFFFFFFFF, 0xFF18202C, 0xFF8A95A6, 0xFFD5DBE5, 0xFFEEF1F6,
            0xFF3A9BF0, 0xFFF0475A, 0xFF22C07E, 0xFFFF9F3A};
    private static final int[] DARK = {0xFF0C0F16, 0xFF161B26, 0xFFDCE3EE, 0xFF7D889A, 0xFF263042, 0xFF232B3A,
            0xFF4FB0FF, 0xFFFF5D6C, 0xFF34D399, 0xFFFFB057};
    private int kBg, kSurface, kInk, kMuted, kLine, kTrack, kRun, kErr, kDone, kWarn;
    private boolean dark;

    private final CharacterActor actor;
    private final RectF r = new RectF();
    private final RectF btn = new RectF();
    private final Path clip = new Path();
    private final Path tail = new Path();

    /** What the card shows. Snapshotted so the old face can finish flipping away. */
    private static final class Card {
        String scene = "idle";
        String jobId = "";
        int c1;
        int c2;
        int fg = 0xFFFFFFFF;
        int chip = 0xFFFFFFFF;
        int btnColor;
        String tag = "";
        String title = "";
        boolean huge;
        String unit;
        String body = "";
        /** Job scenes: latest sentence (big), action line, checklist line + bar, source title. */
        String head;
        String actLine;
        String stepLine;
        float stepFrac = -1f;
        String source;
        String button;
        String action;
        float progress = -1f;
        int dots;
        int dot;
        String actorState = "idle";
        String spriteState = "idle";
        boolean outlined;

        String buttonKey() {
            return button == null ? null : action != null ? action : "quota:" + jobId;
        }

        String key() {
            return scene + "|" + jobId;
        }
    }

    private Card card;
    private Card oldCard;
    private long flipAt = -1L;
    private long slideAt = -1L;
    private long shakeAt = -1L;
    private LinearGradient shader;
    private int shaderC1, shaderC2;

    // Scene state the speaker keeps itself.
    private final Map<String, Long> freshSeenAt = new HashMap<>();
    private String pendingAck;
    private long ackDeadline;
    private String retryAck;
    private String drawnButton;
    private String pressedButton;
    private String quotaDismissed;
    private int waitIndex;
    private long waitShownAt;
    private boolean firstBind = true;

    // Side list and rings.
    private final Map<String, Long> rowAppearAt = new HashMap<>();
    private final List<Scene.Job> side = new ArrayList<>();
    private final List<Ring> rings = new ArrayList<>();

    private static final class Ring {
        String name;
        String sub;
        float pct;
        final Motion.Spring shown = new Motion.Spring(0f, 70f, 14f);
    }

    // Buddy wheel and swapping.
    private boolean wheelOpen;
    private long wheelAt;
    private int wheelHover = -1;
    private boolean holdPending;
    private long holdAt;
    private float holdX, holdY;
    private boolean petting;
    private long throwAt = -1L;
    private float throwVx, throwVy, throwX0, throwY0;
    private long dropAt = -1L;
    private String pendingBuddy;
    private String localBuddy;
    private long localBuddyAt;

    private String saying;
    private long sayAt = -1L;
    private final java.util.Random random = new java.util.Random();

    FocusPage(Context context, AssetStore store) {
        super(context, store);
        actor = new CharacterActor(store);
        actor.setBounds(ACTOR_BOX);
        actor.setListener(this);
        applySkin(false);
    }

    private void applySkin(boolean d) {
        int[] k = d ? DARK : LIGHT;
        dark = d;
        kBg = k[0];
        kSurface = k[1];
        kInk = k[2];
        kMuted = k[3];
        kLine = k[4];
        kTrack = k[5];
        kRun = k[6];
        kErr = k[7];
        kDone = k[8];
        kWarn = k[9];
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

    private Scene.CharacterDef buddyDef() {
        if (scene == null) {
            return null;
        }
        String id = localBuddy != null ? localBuddy : scene.buddy;
        Scene.CharacterDef d = scene.characters.get(id);
        return d != null ? d : scene.characters.get("lulu");
    }

    private int accent() {
        Scene.CharacterDef d = buddyDef();
        return d != null && d.palette != null ? d.palette.accent : 0xFFE36E1E;
    }

    private int accentDeep() {
        Scene.CharacterDef d = buddyDef();
        return d != null && d.palette != null ? d.palette.alert : 0xFFD95B16;
    }

    // ---- binding ----------------------------------------------------------------------------

    @Override
    void onBind(Scene s, boolean animate) {
        long now = SystemClock.uptimeMillis();
        // Our own pick wins until the Mac echoes it (or clearly didn't take it).
        if (localBuddy != null && (localBuddy.equals(s.buddy) || now - localBuddyAt > 10000L)) {
            localBuddy = null;
        }
        Set<String> fresh = new HashSet<>();
        Set<String> unacknowledged = new HashSet<>();
        for (Scene.Job j : s.jobs) {
            if (!"fresh".equals(j.lane) && !"fail".equals(j.lane)) {
                continue;
            }
            String action = ackAction(j);
            unacknowledged.add(action);
            if ("fresh".equals(j.lane)) {
                fresh.add(action);
                if (!freshSeenAt.containsKey(action)) {
                    freshSeenAt.put(action, firstBind || !animate ? now - DONE_SHOW_MS : now);
                }
            }
        }
        freshSeenAt.keySet().retainAll(fresh);
        if (!unacknowledged.contains(pendingAck)) {
            pendingAck = null;
        }
        if (!unacknowledged.contains(retryAck)) {
            retryAck = null;
        }
        firstBind = false;
        rebuildRings(s);
        refresh(animate && isActivePage());
    }

    private static String ackAction(Scene.Job job) {
        return "ack:" + job.state + ":" + job.upd + ":" + job.id;
    }

    private List<Scene.Job> lane(String lane) {
        List<Scene.Job> out = new ArrayList<>();
        if (scene == null) {
            return out;
        }
        for (Scene.Job j : scene.jobs) {
            if (lane.equals(j.lane)) {
                out.add(j);
            }
        }
        return out;
    }

    /** Lowest quota window at or under the threshold, as {quotaIndex, primary?1:0}. */
    private Scene.Quota lowQuota;
    private Scene.Window lowWindow;

    private void findLowQuota() {
        lowQuota = null;
        lowWindow = null;
        for (Scene.Quota q : scene.quotas) {
            for (Scene.Window w : new Scene.Window[]{q.primary, q.secondary}) {
                if (w != null && w.pct <= LOW_QUOTA && (lowWindow == null || w.pct < lowWindow.pct)) {
                    lowQuota = q;
                    lowWindow = w;
                }
            }
        }
    }

    private String quotaKey() {
        return lowQuota == null ? null : lowQuota.id + "|" + lowWindow.label + "|" + Math.round(lowWindow.pct);
    }

    /** Recomputes the card; flips or slides when it changes. */
    private void refresh(boolean animate) {
        if (scene == null) {
            return;
        }
        boolean d = wantDark();
        if (d != dark) {
            applySkin(d);
        }
        long now = SystemClock.uptimeMillis();
        Card next = compute(now);
        if (card == null || !card.key().equals(next.key())) {
            waitShownAt = now;
        }
        if (card == null || !animate) {
            card = next;
            oldCard = null;
            flipAt = -1L;
        } else if (!card.scene.equals(next.scene)) {
            oldCard = card;
            card = next;
            flipAt = now;
            sfx(Sfx.TICK, 1f);
        } else if (!card.jobId.equals(next.jobId)) {
            card = next;
            slideAt = now;
            sfx(Sfx.TICK, 1.2f);
        } else {
            card = next;
        }
        if (animate && flipAt == now && "fail".equals(card.scene)) {
            shakeAt = now + FLIP_OUT_MS + FLIP_IN_MS;
        }
        Scene.CharacterDef def = buddyDef();
        if (def != null) {
            Scene.Palette cp = def.palette != null ? def.palette : pal;
            actor.setColors(cp.accent, dark ? 0xFF000000 : cp.ink);
            actor.setCharacter(def, card.actorState, animate, card.spriteState);
        } else {
            actor.setCharacter(null, "idle", false);
        }
        actor.setNight("night".equals(card.scene));
        rebuildSide(now);
        invalidate();
    }

    private Card compute(long now) {
        Card c = new Card();
        long el = SystemClock.elapsedRealtime();
        long nowSec = scene.nowSec(el);
        List<Scene.Job> waits = lane("wait");
        List<Scene.Job> fails = lane("fail");
        List<Scene.Job> fresh = lane("fresh");
        List<Scene.Job> runs = lane("run");
        findLowQuota();
        String qk = quotaKey();
        if (qk == null) {
            quotaDismissed = null;
        }
        Scene.Job freshNow = null;
        for (Scene.Job j : fresh) {
            String action = ackAction(j);
            Long seen = freshSeenAt.get(action);
            if (action.equals(pendingAck) || action.equals(retryAck)
                    || (seen != null && now - seen < DONE_SHOW_MS)) {
                freshNow = j;
                break;
            }
        }
        boolean night = scene.isNight(el);

        if (scene.offline) {
            // No computer: the buddy stays, the card says so plainly and offers to connect.
            Scene.CharacterDef def = buddyDef();
            String name = def != null ? def.name : "噜噜";
            c.scene = night ? "night" : "offline";
            c.c1 = night ? 0xFF1D2438 : 0xFF8C9AB4;
            c.c2 = night ? 0xFF121725 : 0xFF5F6E8C;
            if (night) {
                c.fg = 0xFFC9D3EA;
                c.chip = 0xFFC9D3EA;
            }
            c.tag = scene.offlineNote;
            c.title = hhmm(nowSec);
            c.huge = true;
            if (night) {
                c.body = "夜深了，" + name + "先睡啦。";
            } else if (scene.giftOffline) {
                c.body = weekday(nowSec) + "\n" + name + "陪着你～\n连上电脑，我就能帮你盯着 AI 干活。";
            } else {
                c.body = weekday(nowSec) + "\n" + name + "先陪着你，连上后接着看 AI 任务。";
            }
            c.button = "连接电脑";
            c.action = "local:connect";
            c.actorState = "idle";
            c.spriteState = night ? "idle" : "waiting";
            c.btnColor = c.c2;
            return c;
        }

        if (!waits.isEmpty()) {
            if (waitIndex >= waits.size()) {
                waitIndex = 0;
            }
            Scene.Job j = waits.get(waitIndex);
            c.scene = "wait";
            c.jobId = j.id;
            c.c1 = accent();
            c.c2 = accentDeep();
            c.tag = j.who().toUpperCase(java.util.Locale.ROOT) + " 在等你";
            jobLines(c, j, "已等 " + mins(nowSec - j.upd));
            c.dots = waits.size();
            c.dot = waitIndex;
            c.actorState = "waiting";
            c.spriteState = "waiting";
        } else if (!fails.isEmpty()) {
            Scene.Job j = fails.get(0);
            c.scene = "fail";
            c.jobId = j.id;
            c.c1 = 0xFFFF7B88;
            c.c2 = 0xFFE8435A;
            c.tag = j.who().toUpperCase(java.util.Locale.ROOT) + " · 出错了";
            jobLines(c, j, hhmm(j.end > 0 ? j.end : j.upd) + " 出错");
            c.stepLine = null;
            c.button = "知道了";
            c.action = ackAction(j);
            c.actorState = "error";
            c.spriteState = "error";
        } else if (qk != null && !qk.equals(quotaDismissed)) {
            c.scene = "quota";
            c.jobId = qk;
            c.c1 = 0xFF2B3550;
            c.c2 = 0xFF1B2133;
            c.btnColor = 0xFFFF5D6C;
            c.tag = "额度告急";
            c.title = lowQuota.name + " " + lowWindow.label + "\n只剩 " + Math.round(lowWindow.pct) + "%";
            c.body = lowWindow.reset > nowSec ? mins(lowWindow.reset - nowSec) + "后恢复，先省着点用。" : "先省着点用。";
            c.button = "知道了";
            c.actorState = "error";
            c.spriteState = "error";
        } else if (freshNow != null) {
            Scene.Job j = freshNow;
            c.scene = "done";
            c.jobId = j.id;
            c.c1 = 0xFF4FE3A4;
            c.c2 = 0xFF1FB877;
            c.tag = j.who().toUpperCase(java.util.Locale.ROOT) + " · 刚完成";
            long end = j.end > 0 ? j.end : j.upd;
            jobLines(c, j, "用了 " + mins(end - j.start));
            c.button = "收下";
            c.action = ackAction(j);
            c.actorState = "done";
            c.spriteState = "done";
        } else if (night) {
            c.scene = "night";
            c.c1 = 0xFF1D2438;
            c.c2 = 0xFF121725;
            c.fg = 0xFFC9D3EA;
            c.chip = 0xFFC9D3EA;
            c.tag = "夜深了";
            c.title = hhmm(nowSec);
            c.huge = true;
            Scene.CharacterDef def = buddyDef();
            String name = def != null ? def.name : "噜噜";
            c.body = runs.isEmpty() ? "今天完成了 " + scene.today.done + " 件事，\n" + name + "先睡啦。"
                    : runs.size() + " 个任务还在跑，\n" + name + "替你守着。";
            c.actorState = "idle";
            c.spriteState = "idle";
        } else if (!runs.isEmpty()) {
            Scene.Job j = runs.get(0);
            long secs = Math.max(0L, nowSec - j.start);
            c.scene = "run";
            c.jobId = j.id;
            c.c1 = 0xFF6CC2FF;
            c.c2 = 0xFF3A8BF0;
            c.tag = j.who().toUpperCase(java.util.Locale.ROOT) + " · " + mins(secs);
            String act = j.act == null || j.act.trim().isEmpty() ? "思考中…" : j.act.trim();
            jobLines(c, j, "▶ " + act);
            c.actorState = "working";
            c.spriteState = "working";
        } else {
            c.scene = "idle";
            c.c1 = kSurface;
            c.c2 = dark ? kSurface : 0xFFF7F9FC;
            c.fg = kInk;
            c.chip = kInk;
            c.outlined = true;
            c.tag = "一切安静";
            c.title = hhmm(nowSec);
            c.huge = true;
            c.body = weekday(nowSec) + " · 今天完成了 " + scene.today.done + " 件事";
            c.actorState = "idle";
            c.spriteState = "waiting"; // awake: the idle stickers have their eyes closed
        }
        if (c.btnColor == 0) {
            c.btnColor = c.c2;
        }
        return c;
    }

    private void rebuildSide(long now) {
        side.clear();
        if (scene == null) {
            return;
        }
        String focus = card == null ? "" : card.jobId;
        for (Scene.Job j : scene.jobs) {
            if (side.size() >= 3) {
                break;
            }
            if (!j.id.equals(focus)) {
                side.add(j);
                if (!rowAppearAt.containsKey(j.id)) {
                    rowAppearAt.put(j.id, now);
                }
            }
        }
        Set<String> keep = new HashSet<>();
        for (Scene.Job j : side) {
            keep.add(j.id);
        }
        rowAppearAt.keySet().retainAll(keep);
    }

    private void rebuildRings(Scene s) {
        List<Ring> next = new ArrayList<>();
        long nowSec = s.nowSec(SystemClock.elapsedRealtime());
        for (Scene.Quota q : s.quotas) {
            for (Scene.Window w : new Scene.Window[]{q.primary, q.secondary}) {
                if (w == null || next.size() >= 4) {
                    continue;
                }
                Ring ring = null;
                for (Ring old : rings) {
                    if (old.name.equals(q.name) && old.sub.startsWith(w.label)) {
                        ring = old;
                    }
                }
                if (ring == null) {
                    ring = new Ring();
                }
                ring.name = q.name;
                ring.pct = Motion.clamp(w.pct, 0f, 100f);
                ring.sub = s.offline ? w.label + " · 截至 " + s.syncedLabel(SystemClock.elapsedRealtime())
                        : w.label + " · " + (w.reset > nowSec ? shortDur(w.reset - nowSec) + "后重置" : "剩余");
                ring.shown.target = ring.pct;
                next.add(ring);
            }
        }
        rings.clear();
        rings.addAll(next);
    }

    @Override
    void onEnter() {
        super.onEnter();
        actor.entrance();
        for (Ring ring : rings) {
            ring.shown.snap(0f);
            ring.shown.target = ring.pct;
        }
    }

    @Override
    int backgroundColor() {
        return kBg;
    }

    @Override
    boolean layered() {
        return true;
    }

    // Small live effects inside the (static) card, drawn on top in PASS_DYNAMIC from the geometry
    // the last static draw recorded: the glint along the progress bar, the glint along the
    // checklist bar, and the "just finished" countdown strip.
    private boolean glintBarOn;
    private float glintBarX;
    private float glintBarW;
    private int glintBarColor;
    private boolean glintStepOn;
    private float glintStepX;
    private float glintStepY;
    private float glintStepW;
    private int glintStepColor;
    private String countdownKey;

    private void drawCardFx(Canvas c, long now) {
        if (glintBarOn && !lowFx) {
            float g = ((now % 2200L) / 2200f) * (glintBarW + 60f) - 30f;
            if (g > 0f && g < glintBarW) {
                fill.setColor(glintBarColor);
                c.drawCircle(glintBarX + g, CARD.bottom - 29f, 4f, fill);
            }
        }
        if (glintStepOn && !lowFx) {
            float g = ((now % 2200L) / 2200f) * (glintStepW + 60f) - 30f;
            if (g > 0f && g < glintStepW) {
                fill.setColor(glintStepColor);
                c.drawCircle(glintStepX + g, glintStepY, 3.5f, fill);
            }
        }
        if (countdownKey != null) {
            Long seen = freshSeenAt.get(countdownKey);
            if (seen != null) {
                float left = 1f - Motion.clamp((now - seen) / (float) DONE_SHOW_MS, 0f, 1f);
                fill.setColor(Motion.withAlpha(0xFFFFFFFF, 0.6f));
                c.drawRect(CARD.left + 22f, CARD.bottom - 4f, CARD.left + 22f + (CARD.width() - 44f) * left, CARD.bottom, fill);
            }
        }
    }

    long idleFrameMs() {
        // 30 fps idle: with the card in a static GPU layer a frame costs ~1 ms of main-thread work.
        return 33L;
    }

    // ---- drawing ----------------------------------------------------------------------------

    private long lastTick;
    private long lastMinuteCheck;

    @Override
    boolean drawPage(Canvas c, long now) {
        if (card == null) {
            return false;
        }
        if (pendingAck != null && now >= ackDeadline) {
            retryAck = pendingAck;
            pendingAck = null;
            staticDirty();
        }
        boolean fast = false;
        float dt = lastTick == 0L ? 0.016f : Math.min(0.064f, (now - lastTick) / 1000f);
        lastTick = now;

        // Scene timers: done card expiry, waiting rotation, clock minutes, night switch.
        if (now - lastMinuteCheck > 1000L) {
            lastMinuteCheck = now;
            if ("wait".equals(card.scene) && card.dots > 1 && now - waitShownAt > WAIT_ROTATE_MS && !wheelOpen) {
                waitIndex = (waitIndex + 1) % card.dots;
                waitShownAt = now;
            }
            refresh(isActivePage());
            staticDirty(); // clock minutes, "waited 3 min", rotating waits
        }

        // Card (flip / slide / shake).
        float sx = 1f, tx = 0f, alpha = 1f;
        Card face = card;
        if (flipAt >= 0L) {
            long t = now - flipAt;
            if (t < FLIP_OUT_MS && oldCard != null) {
                face = oldCard;
                sx = 1f - Motion.easeInOutSine(t / (float) FLIP_OUT_MS);
            } else if (t < FLIP_OUT_MS + FLIP_IN_MS) {
                sx = Motion.easeOutBack((t - FLIP_OUT_MS) / (float) FLIP_IN_MS);
            } else {
                flipAt = -1L;
                oldCard = null;
            }
            fast = true;
        }
        if (slideAt >= 0L) {
            float p = Motion.progress(now, slideAt, 0L, 320L);
            tx = 60f * (1f - Motion.easeOutCubic(p));
            alpha = 0.2f + 0.8f * p;
            if (p >= 1f) {
                slideAt = -1L;
            }
            fast = true;
        }
        if (shakeAt >= 0L && now >= shakeAt) {
            float p = (now - shakeAt) / 450f;
            if (p >= 1f) {
                shakeAt = -1L;
            } else {
                tx += 9f * (1f - p) * (float) Math.sin(p * 28f);
            }
            fast = true;
        } else if (shakeAt >= 0L) {
            fast = true;
        }

        boolean cardMoving = fast;
        if (pass == PASS_DYNAMIC && (cardMoving || btnPressed)) {
            staticBusy = true; // started this frame: draw in full from the next one
        }

        // Stacked cards behind when several jobs wait.
        if (pass != PASS_DYNAMIC && "wait".equals(card.scene) && card.dots > 1 && flipAt < 0L) {
            for (int i = Math.min(2, card.dots - 1); i >= 1; i--) {
                fill.setShader(null);
                fill.setColor(Motion.withAlpha(face.c2, i == 1 ? 0.45f : 0.22f));
                float o = 8f * i;
                c.drawRoundRect(CARD.left + o, CARD.top + o, CARD.right + o * 0.5f, CARD.bottom + o, 22f, 22f, fill);
            }
        }

        int save = c.save();
        c.translate(tx, 0f);
        c.scale(Math.max(0.001f, sx), 1f, CARD.centerX(), CARD.centerY());
        if (pass == PASS_DYNAMIC) {
            drawCardFx(c, now);
        } else {
            drawCard(c, face, alpha, now);
        }
        drawnButton = flipAt < 0L && slideAt < 0L && shakeAt < 0L ? face.buttonKey() : null;
        // The buddy lives on the card (clipped to it), and flips with it.
        if (pass != PASS_STATIC) {
            clip.reset();
            clip.addRoundRect(CARD, 22f, 22f, Path.Direction.CW);
            int s2 = c.save();
            c.clipPath(clip);
            fast |= drawActor(c, now);
            c.restoreToCount(s2);
        }
        c.restoreToCount(save);

        // Side list and rings sit beside / below the card, clear of the buddy.
        boolean sideMoving = false;
        if (pass != PASS_DYNAMIC) {
            sideMoving = drawSide(c, now);
            sideMoving |= drawRings(c, now, dt);
            fast |= sideMoving;
        } else {
            drawRingsFx(c, now);
        }
        if (pass != PASS_STATIC) {
            fast |= drawSaying(c, now);
            if (wheelOpen || holdPending) {
                fast |= drawWheel(c, now);
            }
        }
        if (pass != PASS_DYNAMIC) {
            staticBusy = cardMoving || sideMoving || btnPressed;
        }
        return fast;
    }

    private void drawCard(Canvas c, Card k, float alpha, long now) {
        glintBarOn = false;
        glintStepOn = false;
        countdownKey = null;
        if (shader == null || shaderC1 != k.c1 || shaderC2 != k.c2) {
            shader = new LinearGradient(CARD.left, CARD.top, CARD.right, CARD.bottom, k.c1, k.c2, Shader.TileMode.CLAMP);
            shaderC1 = k.c1;
            shaderC2 = k.c2;
        }
        fill.setShader(shader);
        fill.setAlpha(Math.round(255 * alpha));
        c.drawRoundRect(CARD, 22f, 22f, fill);
        fill.setShader(null);
        fill.setAlpha(255);
        if (k.outlined) {
            stroke.setStrokeWidth(1.5f);
            stroke.setColor(kLine);
            c.drawRoundRect(CARD, 22f, 22f, stroke);
        }
        float x = CARD.left + 24f;
        // Tag chip
        setText(13f, BOLD, k.fg);
        text.setLetterSpacing(0.08f);
        String tag = fit(k.tag, 250f);
        float tw = text.measureText(tag);
        fill.setColor(Motion.withAlpha(k.chip, 0.2f * alpha));
        r.set(x, CARD.top + 20f, x + tw + 22f, CARD.top + 46f);
        c.drawRoundRect(r, 13f, 13f, fill);
        text.setColor(Motion.withAlpha(k.fg, alpha));
        c.drawText(tag, x + 11f, CARD.top + 38f, text);
        text.setLetterSpacing(0f);

        float y;
        if (k.head != null) {
            drawJobLines(c, k, x, alpha, now);
            y = 0f;
        } else if (k.huge) {
            setText(64f, BOLD, Motion.withAlpha(k.fg, alpha));
            c.drawText(k.title, x - 2f, CARD.top + 132f, text);
            if (k.unit != null) {
                float w = text.measureText(k.title);
                setText(20f, BOLD, Motion.withAlpha(k.fg, alpha));
                c.drawText(k.unit, x + w + 8f, CARD.top + 130f, text);
            }
            y = CARD.top + 172f;
        } else {
            setText(30f, BOLD, Motion.withAlpha(k.fg, alpha));
            y = CARD.top + 94f;
            int lines = 0;
            for (String para : k.title.split("\n")) {
                for (String l : wrap(para, 250f, 2 - lines)) {
                    c.drawText(l, x, y, text);
                    y += 38f;
                    lines++;
                }
                if (lines >= 2) {
                    break;
                }
            }
            y = Math.max(y + 10f, CARD.top + 176f);
        }
        setText(15f, REGULAR, Motion.withAlpha(k.fg, 0.88f * alpha));
        int lines = 0;
        for (String para : k.body.split("\n")) {
            for (String l : wrap(para, 232f, 3 - lines)) {
                c.drawText(l, x, y, text);
                y += 23f;
                lines++;
            }
            if (lines >= 3) {
                break;
            }
        }

        btn.setEmpty();
        if (k.progress >= 0f) {
            r.set(x, CARD.bottom - 34f, x + 240f, CARD.bottom - 24f);
            fill.setColor(Motion.withAlpha(0xFFFFFFFF, 0.35f * alpha));
            c.drawRoundRect(r, 5f, 5f, fill);
            float w = 240f * k.progress;
            r.set(x, CARD.bottom - 34f, x + w, CARD.bottom - 24f);
            fill.setColor(Motion.withAlpha(0xFFFFFFFF, alpha));
            c.drawRoundRect(r, 5f, 5f, fill);
            // A soft glint travelling along the bar: it's alive.
            glintBarOn = true;
            glintBarX = x;
            glintBarW = w;
            glintBarColor = Motion.withAlpha(k.c1, 0.55f * alpha);
            float g = ((now % 2200L) / 2200f) * (w + 60f) - 30f;
            if (pass == PASS_ALL && !lowFx && g > 0f && g < w) {
                fill.setColor(glintBarColor);
                c.drawCircle(x + g, CARD.bottom - 29f, 4f, fill);
            }
        } else if (k.button != null) {
            setText(17f, BOLD, k.btnColor);
            String label = k.action == null ? k.button
                    : k.action.equals(pendingAck) ? "正在同步…"
                    : k.action.equals(retryAck) ? "重试" : k.button;
            float bw = text.measureText(label) + 44f;
            btn.set(x, CARD.bottom - 64f, x + bw, CARD.bottom - 22f);
            float press = btnPressed ? 0.94f : 1f;
            int s = c.save();
            c.scale(press, press, btn.centerX(), btn.centerY());
            fill.setColor(Motion.withAlpha(0xFFFFFFFF, alpha));
            c.drawRoundRect(btn, 21f, 21f, fill);
            text.setColor(Motion.withAlpha(k.btnColor, alpha));
            drawTextCentered(c, label, btn.centerX(), btn.centerY() + 6f, 200f);
            c.restoreToCount(s);
        }
        if (k.dots > 1) {
            float dx = k.button != null ? btn.right + 18f : x;
            float dy = CARD.bottom - 34f;
            for (int i = 0; i < k.dots && i < 6; i++) {
                boolean on = i == k.dot;
                fill.setColor(Motion.withAlpha(0xFFFFFFFF, (on ? 1f : 0.45f) * alpha));
                r.set(dx, dy - 4f, dx + (on ? 20f : 8f), dy + 4f);
                c.drawRoundRect(r, 4f, 4f, fill);
                dx += (on ? 20f : 8f) + 6f;
            }
        }
        if ("done".equals(k.scene) && k == card) {
            Long seen = freshSeenAt.get(k.action);
            if (seen != null) {
                countdownKey = k.action;
                if (pass == PASS_ALL) {
                    float left = 1f - Motion.clamp((now - seen) / (float) DONE_SHOW_MS, 0f, 1f);
                    fill.setColor(Motion.withAlpha(0xFFFFFFFF, 0.6f * alpha));
                    c.drawRect(CARD.left + 22f, CARD.bottom - 4f, CARD.left + 22f + (CARD.width() - 44f) * left, CARD.bottom, fill);
                }
            }
        }
    }

    /** Text column left of the buddy. */
    private static final float JOB_W = 220f;

    /**
     * Job scenes, most important first: what it said (big, up to 4 lines), a status line (the
     * action it is running / how long you've waited / when it failed), its own checklist with a
     * real bar, and the session title small at the end.
     */
    private void drawJobLines(Canvas c, Card k, float x, float alpha, long now) {
        boolean hasButton = k.button != null;
        int maxLines = k.stepLine != null || hasButton ? 3 : 4;
        float limit = hasButton ? CARD.bottom - 76f : CARD.bottom - 18f;
        setText(22f, BOLD, Motion.withAlpha(k.fg, alpha));
        float y = CARD.top + 84f;
        for (String l : wrap(k.head, JOB_W, maxLines)) {
            c.drawText(l, x, y, text);
            y += 30f;
        }
        if (k.actLine != null && !k.actLine.isEmpty()) {
            y += 2f;
            setText(14f, MEDIUM, Motion.withAlpha(k.fg, 0.92f * alpha));
            c.drawText(fit(k.actLine, JOB_W), x, y, text);
            y += 26f;
        }
        if (k.stepLine != null && y + 16f < limit) {
            setText(13f, MEDIUM, Motion.withAlpha(k.fg, 0.86f * alpha));
            c.drawText(fit(k.stepLine, JOB_W), x, y, text);
            y += 9f;
            r.set(x, y, x + JOB_W, y + 6f);
            fill.setColor(Motion.withAlpha(0xFFFFFFFF, 0.32f * alpha));
            c.drawRoundRect(r, 3f, 3f, fill);
            float w = JOB_W * Motion.clamp(k.stepFrac, 0f, 1f);
            if (w > 0f) {
                r.set(x, y, x + Math.max(6f, w), y + 6f);
                fill.setColor(Motion.withAlpha(0xFFFFFFFF, alpha));
                c.drawRoundRect(r, 3f, 3f, fill);
            }
            if ("run".equals(k.scene) && w > 0f) {
                // A soft glint travelling along the finished part: it's alive.
                glintStepOn = true;
                glintStepX = x;
                glintStepY = y + 3f;
                glintStepW = w;
                glintStepColor = Motion.withAlpha(k.c1, 0.6f * alpha);
                float g = ((now % 2200L) / 2200f) * (w + 60f) - 30f;
                if (pass == PASS_ALL && !lowFx && g > 0f && g < w) {
                    fill.setColor(glintStepColor);
                    c.drawCircle(x + g, y + 3f, 3.5f, fill);
                }
            }
            y += 6f + 22f;
        }
        if (k.source != null && !k.source.isEmpty() && y < limit) {
            setText(12f, REGULAR, Motion.withAlpha(k.fg, 0.7f * alpha));
            c.drawText(fit(k.source, JOB_W), x, y, text);
        }
    }

    private boolean drawActor(Canvas c, long now) {
        boolean fast = false;
        int save = c.save();
        if (throwAt >= 0L) {
            float t = (now - throwAt) / 1000f;
            c.translate(throwVx * t, throwVy * t + 900f * t * t);
            c.rotate(throwVx * t * 0.4f, ACTOR_BOX.centerX(), ACTOR_BOX.centerY());
            if (now - throwAt >= THROW_MS) {
                throwAt = -1L;
                swapTo(pendingBuddy);
            }
            fast = true;
        } else if (dropAt >= 0L) {
            float p = Motion.progress(now, dropAt, 0L, DROP_MS);
            c.translate(0f, 320f * (1f - Motion.easeOutBack(p)));
            if (p >= 1f) {
                dropAt = -1L;
            }
            fast = true;
        }
        fast |= actor.draw(c, now);
        c.restoreToCount(save);
        return fast;
    }

    private boolean drawSide(Canvas c, long now) {
        boolean fast = false;
        float h = (CARD.height() - 16f) / 3f;
        long nowSec = scene.nowSec(SystemClock.elapsedRealtime());
        for (int i = 0; i < 3; i++) {
            float y = CARD.top + i * (h + 8f);
            if (i >= side.size()) {
                stroke.setStrokeWidth(2f);
                stroke.setColor(kLine);
                stroke.setPathEffect(DASH);
                r.set(SIDE_X + 1f, y + 1f, SIDE_R - 1f, y + h - 1f);
                c.drawRoundRect(r, 16f, 16f, stroke);
                stroke.setPathEffect(null);
                if (i == 0) {
                    setText(14f, MEDIUM, kMuted);
                    drawTextCentered(c, scene.offline ? "连上电脑后显示任务" : "没有别的任务",
                            r.centerX(), r.centerY() + 5f, 240f);
                }
                continue;
            }
            Scene.Job j = side.get(i);
            Long at = rowAppearAt.get(j.id);
            float p = at == null ? 1f : Motion.easeOutCubic(Motion.progress(now, at, i * 60L, 380L));
            if (p < 1f) {
                fast = true;
            }
            int save = c.save();
            c.translate(40f * (1f - p), 0f);
            fill.setColor(Motion.withAlpha(kSurface, p));
            r.set(SIDE_X, y, SIDE_R, y + h);
            c.drawRoundRect(r, 16f, 16f, fill);
            int col;
            String label;
            if ("wait".equals(j.lane)) {
                col = accent();
                label = "等你";
            } else if ("fail".equals(j.lane)) {
                col = kErr;
                label = "出错";
            } else if ("fresh".equals(j.lane)) {
                col = kDone;
                label = "完成 ✓";
            } else if ("run".equals(j.lane)) {
                col = kRun;
                label = mins(nowSec - j.start);
            } else {
                col = kMuted;
                label = "error".equals(j.state) ? "已看过" : "已完成";
            }
            setText(12f, BOLD, Motion.withAlpha(col, p));
            float lw = text.measureText(label);
            drawTextRight(c, label, SIDE_R - 14f, y + 30f, 120f);
            setText(12f, MEDIUM, Motion.withAlpha(kMuted, p));
            text.setLetterSpacing(0.04f);
            drawText(c, j.who().toUpperCase(java.util.Locale.ROOT), SIDE_X + 14f, y + 30f, SIDE_R - SIDE_X - 40f - lw);
            text.setLetterSpacing(0f);
            // Second line: what it last said; third: what it's doing (running) or where it's from.
            float bw = SIDE_R - SIDE_X - 28f;
            String head = j.headline();
            setText(16f, BOLD, Motion.withAlpha(kInk, p));
            drawText(c, head, SIDE_X + 14f, y + 58f, bw);
            boolean running = "run".equals(j.lane);
            String third = running ? (j.act == null || j.act.isEmpty() ? "思考中…" : "▶ " + j.act)
                    : (j.title != null && !j.title.trim().equals(head) ? j.title.trim() : "");
            float thirdY = running && j.stepTotal >= 2 ? y + 96f : y + 84f;
            if (!third.isEmpty()) {
                setText(12f, MEDIUM, Motion.withAlpha(kMuted, p));
                drawText(c, third, SIDE_X + 14f, thirdY, bw);
            }
            if (running && j.stepTotal >= 2) {
                fill.setColor(kTrack);
                r.set(SIDE_X + 14f, y + 70f, SIDE_X + 14f + bw, y + 75f);
                c.drawRoundRect(r, 2.5f, 2.5f, fill);
                float frac = Math.max(0.04f, Math.min(j.stepDone, j.stepTotal) / (float) j.stepTotal);
                fill.setColor(col);
                r.set(SIDE_X + 14f, y + 70f, SIDE_X + 14f + bw * frac, y + 75f);
                c.drawRoundRect(r, 2.5f, 2.5f, fill);
            }
            c.restoreToCount(save);
        }
        return fast;
    }

    private static final android.graphics.DashPathEffect DASH = new android.graphics.DashPathEffect(new float[]{7f, 6f}, 0f);

    private boolean drawRings(Canvas c, long now, float dt) {
        boolean fast = false;
        int n = Math.max(1, rings.size());
        float gap = 10f;
        float cw = (764f - gap * (n - 1)) / n;
        float top = 364f;
        if (rings.isEmpty()) {
            fill.setColor(kSurface);
            r.set(18f, top, 782f, top + 100f);
            c.drawRoundRect(r, 16f, 16f, fill);
            setText(14f, MEDIUM, kMuted);
            drawTextCentered(c, scene.offline ? "连上电脑后显示额度" : "还没有额度数据", 400f, top + 56f, 400f);
            return false;
        }
        for (int i = 0; i < rings.size(); i++) {
            Ring ring = rings.get(i);
            fast |= ring.shown.step(dt);
            float x = 18f + i * (cw + gap);
            boolean low = ring.pct <= LOW_QUOTA;
            r.set(x, top, x + cw, top + 100f);
            if (low && pass == PASS_ALL) {
                float pulse = 0.5f + 0.5f * (float) Math.sin(now / 1600f * 2 * Math.PI);
                stroke.setStrokeWidth(4f);
                stroke.setColor(Motion.withAlpha(kErr, 0.35f * pulse));
                c.drawRoundRect(r.left - 2f, r.top - 2f, r.right + 2f, r.bottom + 2f, 18f, 18f, stroke);
            }
            fill.setColor(kSurface);
            c.drawRoundRect(r, 16f, 16f, fill);
            float cx = x + 44f, cy = top + 50f, rad = 25f;
            stroke.setStrokeWidth(7f);
            stroke.setColor(kTrack);
            c.drawCircle(cx, cy, rad, stroke);
            int col = low ? kErr : ring.pct <= 30f ? kWarn : i % 2 == 1 ? kRun : kDone;
            stroke.setColor(col);
            float v = Motion.clamp(ring.shown.value, 0f, 100f);
            r.set(cx - rad, cy - rad, cx + rad, cy + rad);
            if (v > 0.3f) {
                c.drawArc(r, -90f, 360f * v / 100f, false, stroke);
            }
            setText(15f, BOLD, low ? kErr : kInk);
            drawOdometer(c, v, cx, cy + 5.5f, 1f);
            setText(14f, BOLD, kInk);
            drawText(c, ring.name, x + 82f, top + 46f, cw - 92f);
            setText(12f, REGULAR, kMuted);
            drawText(c, ring.sub, x + 82f, top + 66f, cw - 92f);
        }
        return fast;
    }

    /** The low-quota glow around a ring (outside the ring's panel, so drawing it on top is the same). */
    private void drawRingsFx(Canvas c, long now) {
        int n = rings.size();
        if (n == 0) {
            return;
        }
        float gap = 10f;
        float cw = (764f - gap * (n - 1)) / n;
        float top = 364f;
        float pulse = 0.5f + 0.5f * (float) Math.sin(now / 1600f * 2 * Math.PI);
        for (int i = 0; i < n; i++) {
            if (rings.get(i).pct > LOW_QUOTA) {
                continue;
            }
            float x = 18f + i * (cw + gap);
            stroke.setStrokeWidth(4f);
            stroke.setColor(Motion.withAlpha(kErr, 0.35f * pulse));
            c.drawRoundRect(x - 2f, top - 2f, x + cw + 2f, top + 102f, 18f, 18f, stroke);
        }
    }

    private boolean drawSaying(Canvas c, long now) {
        if (saying == null || sayAt < 0L) {
            return false;
        }
        long age = now - sayAt;
        if (age > SAY_MS) {
            saying = null;
            return false;
        }
        float in = Motion.easeOutBack(Motion.progress(now, sayAt, 0L, 300L));
        float out = 1f - Motion.progress(now, sayAt, SAY_MS - 240L, 240L);
        float s = in * out;
        if (s <= 0.01f) {
            return true;
        }
        RectF sr = actor.spriteRect();
        setText(17f, BOLD, 0xFF18202C);
        float tw = Math.min(text.measureText(saying), 220f);
        float bw = tw + 30f, bh = 38f;
        float right = Math.min(sr.left + sr.width() * 0.32f, CARD.right - 8f);
        float left = Math.max(CARD.left + 8f, right - bw);
        float top = Math.max(CARD.top + 52f, sr.top + sr.height() * 0.08f);
        int save = c.save();
        c.scale(s, s, left + bw, top + bh);
        fill.setColor(0xFFFFFFFF);
        r.set(left, top, left + bw, top + bh);
        c.drawRoundRect(r, 14f, 14f, fill);
        tail.reset();
        tail.moveTo(left + bw - 18f, top + bh - 2f);
        tail.lineTo(left + bw + 6f, top + bh + 8f);
        tail.lineTo(left + bw - 4f, top + bh - 12f);
        tail.close();
        c.drawPath(tail, fill);
        drawTextCentered(c, saying, left + bw / 2f, top + 25f, 220f);
        c.restoreToCount(save);
        return age < 320L || age > SAY_MS - 260L;
    }

    // ---- buddy wheel ------------------------------------------------------------------------

    private float wheelX(int i) {
        return ACTOR_BOX.centerX() + (float) Math.cos(Math.toRadians(180 + i * 40)) * 175f;
    }

    private float wheelY(int i) {
        return ACTOR_BOX.centerY() + 6f + (float) Math.sin(Math.toRadians(180 + i * 40)) * 175f;
    }

    private void openWheel() {
        holdPending = false;
        wheelOpen = true;
        wheelAt = SystemClock.uptimeMillis();
        wheelHover = -1;
        actor.touchPressEnd();
        for (String id : BUDDIES) {
            Scene.CharacterDef d = scene.characters.get(id);
            if (d != null) {
                store.get(d.spriteFor("waiting"));
            }
        }
        sfx(Sfx.BOOP, 1f);
        invalidate();
    }

    private boolean drawWheel(Canvas c, long now) {
        if (!wheelOpen) {
            // Charging up while the finger rests: a ring fills around the buddy.
            float p = Motion.progress(now, holdAt, 0L, 320L);
            if (p >= 1f) {
                openWheel();
            } else {
                stroke.setStrokeWidth(5f);
                stroke.setColor(Motion.withAlpha(0xFFFFFFFF, 0.8f));
                r.set(holdX - 34f, holdY - 34f, holdX + 34f, holdY + 34f);
                c.drawArc(r, -90f, 360f * p, false, stroke);
                return true;
            }
        }
        float p = Motion.easeOutCubic(Motion.progress(now, wheelAt, 0L, 220L));
        fill.setColor(Motion.withAlpha(0xFF000000, 0.4f * p));
        c.drawRect(0f, 0f, W, H, fill);
        String cur = localBuddy != null ? localBuddy : scene.buddy;
        boolean fast = p < 1f;
        for (int i = 0; i < BUDDIES.length; i++) {
            Scene.CharacterDef d = scene.characters.get(BUDDIES[i]);
            if (d == null) {
                continue;
            }
            float k = Motion.easeOutBack(Motion.progress(now, wheelAt, i * 40L, 300L));
            if (k < 1f) {
                fast = true;
            }
            float x = Motion.lerp(ACTOR_BOX.centerX(), wheelX(i), k);
            float y = Motion.lerp(ACTOR_BOX.centerY(), wheelY(i), k);
            float rad = (i == wheelHover ? 42f : 36f) * Math.max(0.2f, k);
            int a = d.palette != null ? d.palette.accent : 0xFFE36E1E;
            fill.setColor(0xFFFFFFFF);
            c.drawCircle(x, y, rad, fill);
            Bitmap b = store.get(d.spriteFor("waiting"));
            if (b != null) {
                int s = c.save();
                clip.reset();
                clip.addCircle(x, y, rad - 3f, Path.Direction.CW);
                c.clipPath(clip);
                float bw = rad * 2.3f;
                float bh = bw * b.getHeight() / b.getWidth();
                r.set(x - bw / 2f, y - rad * 1.05f, x + bw / 2f, y - rad * 1.05f + bh);
                c.drawBitmap(b, null, r, null);
                c.restoreToCount(s);
            }
            stroke.setStrokeWidth(BUDDIES[i].equals(cur) ? 6f : 4f);
            stroke.setColor(BUDDIES[i].equals(cur) ? 0xFFFFFFFF : a);
            c.drawCircle(x, y, rad, stroke);
            setText(14f, BOLD, Motion.withAlpha(0xFFFFFFFF, k));
            drawTextCentered(c, d.name, x, y + rad + 20f, 100f);
        }
        return fast;
    }

    private int wheelHit(float vx, float vy) {
        for (int i = 0; i < BUDDIES.length; i++) {
            float dx = vx - wheelX(i), dy = vy - wheelY(i);
            if (dx * dx + dy * dy < 52f * 52f && scene.characters.containsKey(BUDDIES[i])) {
                return i;
            }
        }
        return -1;
    }

    private void pickBuddy(String id) {
        wheelOpen = false;
        String cur = localBuddy != null ? localBuddy : scene.buddy;
        if (id == null || id.equals(cur)) {
            invalidate();
            return;
        }
        // Hop out, then the new one drops in.
        pendingBuddy = id;
        throwAt = SystemClock.uptimeMillis();
        throwVx = 0f;
        throwVy = -900f;
        sfx(Sfx.WAKE, 1f);
    }

    private void swapTo(String id) {
        if (id == null || scene == null || !scene.characters.containsKey(id)) {
            return;
        }
        localBuddy = id;
        localBuddyAt = SystemClock.uptimeMillis();
        actor.resetPose();
        refresh(false);
        Scene.CharacterDef d = buddyDef();
        actor.entrance();
        dropAt = SystemClock.uptimeMillis();
        sfx(Sfx.LAND, CharacterActor.voice(id));
        if (d != null) {
            onActorSay(d.name + "来啦！");
        }
        if (host != null) {
            host.sendAction("buddy:" + id);
        }
    }

    private String nextBuddy() {
        String cur = localBuddy != null ? localBuddy : scene.buddy;
        int idx = 0;
        for (int i = 0; i < BUDDIES.length; i++) {
            if (BUDDIES[i].equals(cur)) {
                idx = i;
            }
        }
        for (int k = 1; k <= BUDDIES.length; k++) {
            String n = BUDDIES[(idx + k) % BUDDIES.length];
            if (scene.characters.containsKey(n)) {
                return n;
            }
        }
        return cur;
    }

    // ---- touch ------------------------------------------------------------------------------

    private boolean btnPressed;

    private boolean onButton(float vx, float vy) {
        return !btn.isEmpty() && vx >= btn.left - 12f && vx <= btn.right + 12f
                && vy >= btn.top - 12f && vy <= btn.bottom + 12f;
    }

    private boolean busy() {
        return throwAt >= 0L || dropAt >= 0L;
    }

    @Override
    void onPress(float vx, float vy) {
        pressedButton = null;
        if (wheelOpen) {
            return;
        }
        if (onButton(vx, vy)) {
            if (card != null && drawnButton != null && drawnButton.equals(card.buttonKey())
                    && flipAt < 0L && slideAt < 0L && shakeAt < 0L) {
                pressedButton = drawnButton;
                btnPressed = true;
            }
        } else if (!busy() && CARD.contains(vx, vy)) {
            actor.touchPress(vx, vy);
        }
        invalidate();
    }

    @Override
    void onPressEnd() {
        btnPressed = false;
        pressedButton = null;
        if (!holdPending && !petting) {
            actor.touchPressEnd();
        }
        invalidate();
    }

    @Override
    boolean onTap(float vx, float vy) {
        if (wheelOpen) {
            int i = wheelHit(vx, vy);
            pickBuddy(i >= 0 ? BUDDIES[i] : null);
            return true;
        }
        if (card == null) {
            return false;
        }
        if (onButton(vx, vy) || pressedButton != null) {
            if (!onButton(vx, vy) || pressedButton == null || !pressedButton.equals(drawnButton)
                    || !pressedButton.equals(card.buttonKey())
                    || flipAt >= 0L || slideAt >= 0L || shakeAt >= 0L) {
                return true;
            }
            if (card.action != null && card.action.startsWith("local:")) {
                if (host != null) {
                    host.sendAction(card.action);
                }
            } else if (card.action != null) {
                if (card.action.equals(pendingAck)) {
                    return true;
                }
                retryAck = null;
                pendingAck = card.action;
                ackDeadline = SystemClock.uptimeMillis() + ACK_TIMEOUT_MS;
                if (host != null) {
                    host.sendAction(card.action);
                }
                invalidate();
            } else {
                quotaDismissed = card.jobId;
                refresh(true);
            }
            sfx(Sfx.POP, 1f);
            return true;
        }
        if (!busy() && CARD.contains(vx, vy) && actor.touchTap(vx, vy)) {
            invalidate();
            return true;
        }
        if (CARD.contains(vx, vy) && "wait".equals(card.scene) && card.dots > 1) {
            waitIndex = (waitIndex + 1) % card.dots;
            waitShownAt = SystemClock.uptimeMillis();
            refresh(true);
            return true;
        }
        return false;
    }

    @Override
    boolean onHold(float vx, float vy) {
        if (wheelOpen || busy() || !CARD.contains(vx, vy) || !actor.hitTest(vx, vy)) {
            return false;
        }
        // Resting still opens the buddy wheel; stroking turns it into petting.
        holdPending = true;
        holdAt = SystemClock.uptimeMillis();
        holdX = vx;
        holdY = vy;
        invalidate();
        return true;
    }

    @Override
    boolean onDragStart(float vx, float vy, float dx, float dy) {
        if (wheelOpen || busy() || !CARD.contains(vx, vy)) {
            return wheelOpen;
        }
        return actor.touchDragStart(vx, vy, dx, dy) && invalidateTrue();
    }

    @Override
    void onOwnedMove(float vx, float vy) {
        if (wheelOpen) {
            wheelHover = wheelHit(vx, vy);
        } else if (holdPending) {
            if (Math.abs(vx - holdX) + Math.abs(vy - holdY) > 14f) {
                holdPending = false;
                petting = actor.touchHold(holdX, holdY);
                actor.touchMove(vx, vy);
            }
        } else {
            actor.touchMove(vx, vy);
        }
        invalidate();
    }

    @Override
    void onOwnedEnd(float vx, float vy, float velX, float velY) {
        if (wheelOpen) {
            int i = wheelHit(vx, vy);
            if (i >= 0) {
                pickBuddy(BUDDIES[i]);
            }
            wheelHover = -1;
            invalidate();
            return;
        }
        if (holdPending) {
            // Let go before the wheel opened: just a pat.
            holdPending = false;
            actor.touchPressEnd();
            invalidate();
            return;
        }
        petting = false;
        float speed = (float) Math.hypot(velX, velY);
        boolean outside = !CARD.contains(actor.spriteRect().centerX(), actor.spriteRect().centerY());
        if (actor.isCarrying() && (speed > 1500f || outside)) {
            // Thrown off the card: the next buddy comes in.
            throwVx = Motion.clamp(velX, -2500f, 2500f);
            throwVy = Motion.clamp(velY, -2500f, 2500f);
            if (Math.hypot(throwVx, throwVy) < 800f) {
                throwVy = -1200f;
            }
            pendingBuddy = nextBuddy();
            throwAt = SystemClock.uptimeMillis();
            actor.touchPressEnd();
            sfx(Sfx.WAKE, 1f);
        } else {
            actor.touchEnd(velY);
        }
        invalidate();
    }

    private boolean invalidateTrue() {
        invalidate();
        return true;
    }

    @Override
    public void onActorSound(String kind) {
        sfx(kind, CharacterActor.voice(actor.currentId()));
    }

    @Override
    public void onActorSay(String line) {
        if (line == null || line.isEmpty()) {
            return;
        }
        String greet = morningGreeting();
        saying = greet != null ? greet : line;
        sayAt = SystemClock.uptimeMillis();
    }

    // ---- text helpers -----------------------------------------------------------------------

    /** Line breaks, remembered per text / width / font (the card redraws 20 times a second). */
    private final java.util.HashMap<String, List<String>> wrapCache = new java.util.HashMap<>();

    private List<String> wrap(String s, float maxW, int maxLines) {
        if (s == null || maxLines <= 0) {
            return new ArrayList<>();
        }
        String key = s + '\u0001' + maxW + '\u0001' + maxLines + '\u0001' + text.getTextSize()
                + '\u0001' + System.identityHashCode(text.getTypeface());
        List<String> hit = wrapCache.get(key);
        if (hit != null) {
            return hit;
        }
        List<String> out = wrapUncached(s, maxW, maxLines);
        if (wrapCache.size() > 48) {
            wrapCache.clear();
        }
        wrapCache.put(key, out);
        return out;
    }

    private List<String> wrapUncached(String s, float maxW, int maxLines) {
        List<String> out = new ArrayList<>();
        String rest = s.trim();
        while (!rest.isEmpty() && out.size() < maxLines) {
            int n = text.breakText(rest, true, maxW, null);
            if (n <= 0) {
                break;
            }
            if (n >= rest.length()) {
                out.add(rest);
                rest = "";
            } else if (out.size() == maxLines - 1) {
                out.add(fit(rest, maxW));
                rest = "";
            } else {
                // Back off to a space only when the break would split a Latin word.
                boolean midWord = latin(rest.charAt(n - 1)) && latin(rest.charAt(n));
                int sp = rest.lastIndexOf(' ', n);
                int cut = midWord && sp >= 2 ? sp : n;
                out.add(rest.substring(0, cut));
                rest = rest.substring(cut).trim();
            }
        }
        return out;
    }

    /** Fills the job layout: what it said (big), a status line, its checklist, the source title. */
    private static void jobLines(Card c, Scene.Job j, String statusLine) {
        c.head = j.headline();
        c.actLine = statusLine;
        String title = j.title == null ? "" : j.title.trim();
        c.source = title.equals(c.head) ? "" : title;
        if (j.stepTotal >= 2) {
            int done = Math.min(j.stepDone, j.stepTotal);
            String cur = j.stepCur == null ? "" : j.stepCur.trim();
            c.stepLine = done >= j.stepTotal || cur.isEmpty()
                    ? "清单 " + done + "/" + j.stepTotal + (done >= j.stepTotal ? " 全部完成" : "")
                    : "第 " + Math.min(done + 1, j.stepTotal) + "/" + j.stepTotal + " 步 · " + cur;
            c.stepFrac = done / (float) j.stepTotal;
        }
    }

    private static boolean latin(char c) {
        return c < 128 && (Character.isLetterOrDigit(c) || c == '_' || c == '.' || c == '-' || c == '/');
    }

    private static String join(String a, String b) {
        return a == null || a.trim().isEmpty() ? b : a.trim() + "\n" + b;
    }

    static String mins(long secs) {
        long m = Math.max(0L, secs + 30L) / 60L;
        if (m < 1) {
            return "不到 1 分钟";
        } else if (m < 60) {
            return m + " 分钟";
        }
        long h = m / 60;
        m = m % 60;
        return m == 0 ? h + " 小时" : h + " 小时 " + m + " 分";
    }

    private static String shortDur(long secs) {
        long m = Math.max(0L, secs) / 60L;
        if (m < 60) {
            return Math.max(1, m) + "m";
        } else if (m < 48 * 60) {
            return m % 60 == 0 ? (m / 60) + "h" : (m / 60) + "h" + (m % 60) + "m";
        }
        return (m / 1440) + "d";
    }

    private String weekday(long unixSec) {
        java.util.Calendar cal = java.util.Calendar.getInstance();
        cal.setTimeInMillis(unixSec * 1000L);
        String[] names = {"周日", "周一", "周二", "周三", "周四", "周五", "周六"};
        return names[cal.get(java.util.Calendar.DAY_OF_WEEK) - 1];
    }
}
