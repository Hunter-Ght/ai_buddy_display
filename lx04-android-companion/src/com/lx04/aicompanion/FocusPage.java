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
final class FocusPage extends ScenePage implements CharacterActor.Listener, Sprite.Painter {
    // 团子 (mochi) is hidden for now; the Mac still serves its art.
    static final String[] BUDDIES = {"lulu", "doujie", "capy", "clawd", "codex"};

    private static final float LOW_QUOTA = 10f;
    private static final long DONE_SHOW_MS = 45000L;
    private static final long ACK_TIMEOUT_MS = 5000L;
    private static final long WAIT_ROTATE_MS = 8000L;
    private static final long FLIP_OUT_MS = 180L;
    private static final long FLIP_IN_MS = 300L;
    private static final long SAY_MS = 2300L;
    private static final long THROW_MS = 320L;
    private static final long DROP_MS = 560L;
    /** A side job tapped up onto the big card stays there this long. */
    private static final long PIN_MS = 20000L;
    private static final long PROMOTE_MS = 420L;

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
        /** How the buddy works on a running card (CharacterActor.activityOf). */
        String activity = CharacterActor.ACT_TYPE;
        boolean outlined;

        String buttonKey() {
            return button == null ? null : action != null ? action : "quota:" + jobId;
        }

        String key() {
            return scene + "|" + jobId;
        }

        private long hash;
        private boolean hashed;

        /** What the card face looks like (its sprite records again when this changes). */
        long look(boolean dark) {
            if (!hashed) {
                long h = 17L;
                h = Sprite.mix(h, scene);
                h = Sprite.mix(h, jobId);
                h = Sprite.mix(h, (long) c1 * 31 + c2);
                h = Sprite.mix(h, (long) fg * 31 + chip);
                h = Sprite.mix(h, tag);
                h = Sprite.mix(h, title);
                h = Sprite.mix(h, unit);
                h = Sprite.mix(h, body);
                h = Sprite.mix(h, head);
                h = Sprite.mix(h, actLine);
                h = Sprite.mix(h, stepLine);
                h = Sprite.mix(h, stepFrac);
                h = Sprite.mix(h, source);
                h = Sprite.mix(h, button);
                h = Sprite.mix(h, progress);
                h = Sprite.mix(h, dots * 64L + dot);
                h = Sprite.mix(h, (huge ? 1 : 0) + (outlined ? 2 : 0));
                hash = h;
                hashed = true;
            }
            return hash * 2 + (dark ? 1 : 0);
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
        /** Window label ("5h", "7d") and seconds to its reset (0 = unknown), for the buddy's line. */
        String label;
        long resetIn;
        float pct;
        long textKey;
        final Motion.Spring shown = new Motion.Spring(0f, 70f, 14f);
        final Motion.Spring press = Motion.pressSpring();
        /** Tap pop: a quick scale-up that rings out. */
        final Motion.Spring pop = new Motion.Spring(0f, 380f, 12f);
    }

    // ---- sprites: every block is recorded once, then only moved / scaled / faded ------------
    private static final int SP_CARD = 0;
    private static final int SP_OLD = 1;
    private static final int SP_BTN = 2;
    private static final int SP_ROW = 10;
    private static final int SP_RING = 20;
    private static final int SP_RINGS_EMPTY = 30;
    private final Sprite cardSprite;
    private final Sprite oldSprite;
    private final Sprite btnSprite;
    private final Sprite ringsEmptySprite;
    private final Sprite[] rowSprites = new Sprite[3];
    private final Sprite[] ringSprites = new Sprite[4];
    private final long[] rowKeys = new long[3];
    private final RectF[] rowBox = {new RectF(), new RectF(), new RectF()};
    private final Motion.Spring[] rowPress = {Motion.pressSpring(), Motion.pressSpring(), Motion.pressSpring()};
    private final RectF ringBox = new RectF();
    private final RectF ringsEmptyBox = new RectF(18f, 364f, 782f, 464f);
    /** Time the sprite painters draw at (they run inside a frame). */
    private long paintNow;

    // Pinned side job (tapped up onto the card) and the flight that brings it there.
    private String pinnedJob;
    private long pinAt;
    private boolean promotePending;
    private long promoteAt = -1L;
    private final RectF promoteFrom = new RectF();

    // Button: spring press, spinner while syncing, a check when the Mac took it.
    private final Motion.Spring btnPress = Motion.pressSpring();
    private String btnMeasured;
    private String btnLabel;
    private long ackOkAt = -1L;
    private float ackOkX;
    private float ackOkY;

    // Scene signatures.
    private final Confetti confetti = new Confetti();
    private long celebrateAt = -1L;
    private long stampAt = -1L;
    private long sweepAt = -1L;
    private LinearGradient sweepShader;
    private final android.graphics.Matrix sweepMatrix = new android.graphics.Matrix();
    /** A long press on a ring took the gesture (it opens the quota page). */
    private boolean ownedByRing;
    private int pressedRing = -1;
    private int pressedRow = -1;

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
        cardSprite = new Sprite(this, "focus-card", SP_CARD, 2);
        oldSprite = new Sprite(this, "focus-card-old", SP_OLD, 2);
        btnSprite = new Sprite(this, "focus-btn", SP_BTN, 2);
        ringsEmptySprite = new Sprite(this, "focus-rings-empty", SP_RINGS_EMPTY, 2);
        for (int i = 0; i < rowSprites.length; i++) {
            rowSprites[i] = new Sprite(this, "focus-row" + i, SP_ROW + i, 2);
        }
        for (int i = 0; i < ringSprites.length; i++) {
            ringSprites[i] = new Sprite(this, "focus-ring" + i, SP_RING + i, 2);
        }
        float h = (CARD.height() - 16f) / 3f;
        for (int i = 0; i < 3; i++) {
            float y = CARD.top + i * (h + 8f);
            rowBox[i].set(SIDE_X, y, SIDE_R, y + h);
        }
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
        if (pendingAck != null && !unacknowledged.contains(pendingAck) && animate) {
            // The Mac took it: a check pops where the button was, then the card moves on.
            ackOkAt = now;
            ackOkX = btn.isEmpty() ? CARD.left + 60f : btn.left + 22f;
            ackOkY = btn.isEmpty() ? CARD.bottom - 43f : btn.centerY();
            sfx(Sfx.SPARKLE, 1.1f);
        }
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
        // A job that was showing in the side list takes the card by itself (it started waiting,
        // failed, finished): it flies up from its row, so you see where it came from.
        if (animate && card != null && !promotePending && next.jobId != null
                && !next.jobId.equals(card.jobId)) {
            for (int i = 0; i < side.size() && i < rowBox.length; i++) {
                if (next.jobId.equals(side.get(i).id)) {
                    promoteFrom.set(rowBox[i]);
                    promotePending = true;
                    break;
                }
            }
        }
        if (card == null || !animate) {
            card = next;
            oldCard = null;
            flipAt = -1L;
            promotePending = false;
        } else if (promotePending && !card.key().equals(next.key())) {
            // A side job flies up onto the card (the old face fades out underneath).
            promotePending = false;
            oldCard = card;
            card = next;
            promoteAt = now;
            flipAt = -1L;
            slideAt = -1L;
            shakeAt = -1L;
            if ("done".equals(next.scene) && pinnedJob == null) {
                celebrateAt = now + PROMOTE_MS; // confetti and the seal once it has landed
            } else if ("fail".equals(next.scene)) {
                shakeAt = now + PROMOTE_MS;
            }
            if (pinnedJob == null) {
                sfx(Sfx.POP, 1.1f);
            }
        } else if (!card.scene.equals(next.scene)) {
            if ("done".equals(next.scene) && pinnedJob == null) {
                celebrateAt = now + FLIP_OUT_MS + 60L;
            }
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
        promotePending = false;
        if (animate && flipAt == now && "fail".equals(card.scene)) {
            shakeAt = now + FLIP_OUT_MS + FLIP_IN_MS;
            sweepAt = shakeAt + 260L;
        }
        Scene.CharacterDef def = buddyDef();
        if (def != null) {
            Scene.Palette cp = def.palette != null ? def.palette : pal;
            actor.setColors(cp.accent, dark ? 0xFF000000 : cp.ink);
            actor.setCharacter(def, card.actorState, animate, card.spriteState);
            actor.setActivity(card.activity);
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

        Scene.Job pinned = pinnedJob();
        if (pinned != null) {
            jobCard(c, pinned, nowSec);
        } else if (!waits.isEmpty()) {
            if (waitIndex >= waits.size()) {
                waitIndex = 0;
            }
            waitCard(c, waits.get(waitIndex), nowSec);
            c.dots = waits.size();
            c.dot = waitIndex;
        } else if (!fails.isEmpty()) {
            failCard(c, fails.get(0));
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
            doneCard(c, freshNow);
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
            runCard(c, runs.get(0), nowSec);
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

    // ---- one card per kind of job (also used when a side job is tapped up onto the card) ----

    private void waitCard(Card c, Scene.Job j, long nowSec) {
        c.scene = "wait";
        c.jobId = j.id;
        c.c1 = accent();
        c.c2 = accentDeep();
        String who = j.who().toUpperCase(java.util.Locale.ROOT);
        // "轮到你了" leads: a long project name must not cut it off.
        c.tag = j.yourTurn() ? "轮到你了 · " + who : who + " 在等你";
        jobLines(c, j, "已等 " + mins(nowSec - j.upd));
        c.actorState = "waiting";
        c.spriteState = "waiting";
    }

    private void failCard(Card c, Scene.Job j) {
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
    }

    private void doneCard(Card c, Scene.Job j) {
        c.scene = "done";
        c.jobId = j.id;
        c.c1 = 0xFF4FE3A4;
        c.c2 = 0xFF1FB877;
        c.tag = j.who().toUpperCase(java.util.Locale.ROOT) + " · 刚完成";
        long end = j.end > 0 ? j.end : j.upd;
        // The card's text column is narrow: what changed first (it matters most), time after.
        if (j.chgFiles > 0) {
            jobLines(c, j, "改了 " + j.chgFiles + " 个文件  +" + j.chgAdd + " −" + j.chgDel);
            // Time first: a long task title is cut at the end, not the time.
            c.source = "用时 " + shortMins(end - j.start) + (c.source.isEmpty() ? "" : " · " + c.source);
        } else {
            jobLines(c, j, "用了 " + mins(end - j.start));
        }
        c.button = "收下";
        c.action = ackAction(j);
        c.actorState = "done";
        c.spriteState = "done";
    }

    private void runCard(Card c, Scene.Job j, long nowSec) {
        long secs = Math.max(0L, nowSec - j.start);
        c.scene = "run";
        c.jobId = j.id;
        c.c1 = 0xFF6CC2FF;
        c.c2 = 0xFF3A8BF0;
        c.tag = j.who().toUpperCase(java.util.Locale.ROOT) + " · " + mins(secs);
        String act = j.act == null || j.act.trim().isEmpty() ? "思考中…" : j.act.trim();
        long quiet = j.quietSecs(nowSec);
        // Long silence: a long build, or stuck. Say it plainly; you decide.
        jobLines(c, j, quiet > 0L ? "⏸ " + mins(quiet) + "没有新动静 · " + act : "▶ " + act);
        c.activity = CharacterActor.activityOf(j.act);
        c.actorState = "working";
        c.spriteState = "working";
    }

    /** Any job by its lane; finished / seen jobs get a calm slate card. */
    private void jobCard(Card c, Scene.Job j, long nowSec) {
        if ("wait".equals(j.lane)) {
            waitCard(c, j, nowSec);
        } else if ("fail".equals(j.lane)) {
            failCard(c, j);
        } else if ("fresh".equals(j.lane)) {
            doneCard(c, j);
        } else if ("run".equals(j.lane)) {
            runCard(c, j, nowSec);
        } else {
            c.scene = "past";
            c.jobId = j.id;
            c.c1 = dark ? 0xFF3A465C : 0xFF9AA8C0;
            c.c2 = dark ? 0xFF263042 : 0xFF6D7C98;
            boolean err = "error".equals(j.state);
            String quiet = j.quietEnd();
            c.tag = j.who().toUpperCase(java.util.Locale.ROOT) + (err ? " · 已看过" : " · " + (quiet != null ? quiet : "已完成"));
            long end = j.end > 0 ? j.end : j.upd;
            jobLines(c, j, (end > 0 ? hhmm(end) + " " : "") + (err ? "出过错" : "用了 " + mins(end - j.start)));
            c.actorState = "idle";
            c.spriteState = "waiting";
        }
    }

    /** The pinned side job if it still exists (else the pin ends). */
    private Scene.Job pinnedJob() {
        if (pinnedJob == null || scene == null) {
            return null;
        }
        if (SystemClock.uptimeMillis() - pinAt >= PIN_MS) {
            pinnedJob = null;
            return null;
        }
        for (Scene.Job j : scene.jobs) {
            if (pinnedJob.equals(j.id)) {
                return j;
            }
        }
        pinnedJob = null;
        return null;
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
        long nowSec = scene.nowSec(SystemClock.elapsedRealtime());
        for (int i = 0; i < 3; i++) {
            long h = dark ? 3L : 5L;
            if (i < side.size()) {
                Scene.Job j = side.get(i);
                h = Sprite.mix(h, j.id);
                h = Sprite.mix(h, j.lane);
                h = Sprite.mix(h, j.state);
                h = Sprite.mix(h, rowLabel(j, nowSec));
                h = Sprite.mix(h, j.who());
                h = Sprite.mix(h, j.headline());
                h = Sprite.mix(h, j.act);
                h = Sprite.mix(h, j.title);
                h = Sprite.mix(h, j.stepDone * 1000L + j.stepTotal);
                h = Sprite.mix(h, accent());
            } else {
                h = Sprite.mix(h, i == 0 ? (scene.offline ? 7L : 11L) : 13L);
            }
            rowKeys[i] = h;
        }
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
                ring.label = w.label;
                ring.resetIn = s.offline || w.reset <= nowSec ? 0L : w.reset - nowSec;
                ring.textKey = Sprite.mix(Sprite.mix(Sprite.mix(1L, q.name), ring.sub), ring.pct);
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
        return false; // blocks are their own sprites (see drawPage)
    }

    // Small live effects inside the card, drawn over its sprite every frame from the geometry the
    // last recording of the card noted: the glint along the progress bar and along the checklist
    // bar, and the countdown strip of a "just finished" or pinned card.
    private boolean glintBarOn;
    private float glintBarX;
    private float glintBarW;
    private int glintBarColor;
    private boolean glintStepOn;
    private float glintStepX;
    private float glintStepY;
    private float glintStepW;
    private int glintStepColor;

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
        long from = -1L;
        long span = 1L;
        if (pinnedJob != null && pinnedJob.equals(card.jobId)) {
            from = pinAt;
            span = PIN_MS;
        } else if ("done".equals(card.scene) && card.action != null) {
            Long seen = freshSeenAt.get(card.action);
            if (seen != null) {
                from = seen;
                span = DONE_SHOW_MS;
            }
        }
        if (from >= 0L) {
            float left = 1f - Motion.clamp((now - from) / (float) span, 0f, 1f);
            fill.setColor(Motion.withAlpha(card.fg, 0.6f));
            c.drawRect(CARD.left + 22f, CARD.bottom - 4f, CARD.left + 22f + (CARD.width() - 44f) * left, CARD.bottom, fill);
        }
    }

    long idleFrameMs() {
        // Every block is a GPU sprite, a frame is a few blits plus the buddy: 30 fps, or 20 while
        // only the buddy's slow breathing moves (the gliding progress glints need 30).
        return actor.calm() && !glintBarOn && !glintStepOn ? actor.calmFrameMs() : 33L;
    }

    // ---- drawing ----------------------------------------------------------------------------

    private long lastTick;
    private long lastMinuteCheck;

    @Override
    public void paint(Canvas c, int id) {
        int was = pass;
        pass = PASS_STATIC; // recordings never contain the moving bits
        try {
            if (id == SP_CARD) {
                drawCard(c, card, paintNow);
            } else if (id == SP_OLD) {
                if (oldCard != null) {
                    drawCard(c, oldCard, paintNow);
                }
            } else if (id == SP_BTN) {
                drawButton(c, card);
            } else if (id >= SP_ROW && id < SP_ROW + 3) {
                drawRow(c, id - SP_ROW);
            } else if (id >= SP_RING && id < SP_RING + 4) {
                drawRing(c, id - SP_RING);
            } else if (id == SP_RINGS_EMPTY) {
                drawRingsEmpty(c);
            }
        } finally {
            pass = was;
        }
    }

    @Override
    boolean drawPage(Canvas c, long now) {
        if (card == null) {
            return false;
        }
        paintNow = now;
        if (pendingAck != null && now >= ackDeadline) {
            retryAck = pendingAck;
            pendingAck = null;
        }
        boolean fast = false;
        float dt = lastTick == 0L ? 0.016f : Math.min(0.064f, (now - lastTick) / 1000f);
        lastTick = now;

        // Scene timers: done card expiry, waiting rotation, clock minutes, night switch, pin end.
        if (now - lastMinuteCheck > 1000L) {
            lastMinuteCheck = now;
            if ("wait".equals(card.scene) && card.dots > 1 && now - waitShownAt > WAIT_ROTATE_MS && !wheelOpen) {
                waitIndex = (waitIndex + 1) % card.dots;
                waitShownAt = now;
            }
            refresh(isActivePage());
        }

        // Card motion: flip (scene change), slide (another job), shake (error), promote (tap).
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
        float sy = 1f, ty = 0f;
        float pp = -1f;
        if (promoteAt >= 0L) {
            pp = Motion.progress(now, promoteAt, 0L, PROMOTE_MS);
            float e = Motion.easeOutBack(pp);
            float s0 = promoteFrom.width() / CARD.width();
            sx = sy = Motion.lerp(s0, 1f, e);
            tx = Motion.lerp(promoteFrom.centerX() - CARD.centerX(), 0f, e);
            ty = Motion.lerp(promoteFrom.centerY() - CARD.centerY(), 0f, e);
            alpha = Motion.clamp(0.25f + pp * 1.6f, 0f, 1f);
            if (pp >= 1f) {
                promoteAt = -1L;
                oldCard = null;
            }
            fast = true;
        }
        boolean cardBusy = flipAt >= 0L || slideAt >= 0L || shakeAt >= 0L || promoteAt >= 0L;
        layoutButton(card);

        // Stacked cards behind when several jobs wait, and a slow breathing halo.
        if ("wait".equals(card.scene) && !cardBusy) {
            if (card.dots > 1) {
                for (int i = Math.min(2, card.dots - 1); i >= 1; i--) {
                    fill.setShader(null);
                    fill.setColor(Motion.withAlpha(card.c2, i == 1 ? 0.45f : 0.22f));
                    float o = 8f * i;
                    c.drawRoundRect(CARD.left + o, CARD.top + o, CARD.right + o * 0.5f, CARD.bottom + o, 22f, 22f, fill);
                }
            }
            float breath = 0.5f + 0.5f * (float) Math.sin(now / 2200f * 2 * Math.PI);
            stroke.setStrokeWidth(5f);
            stroke.setColor(Motion.withAlpha(card.c1, 0.16f + 0.3f * breath));
            c.drawRoundRect(CARD.left - 3.5f, CARD.top - 3.5f, CARD.right + 3.5f, CARD.bottom + 3.5f, 25f, 25f, stroke);
        }

        // The old face sinks away under a promoted card.
        if (pp >= 0f && oldCard != null) {
            float k = 1f - Motion.easeOutCubic(pp);
            float os = 0.94f + 0.06f * k;
            oldSprite.draw(c, CARD, oldCard.look(dark), 0f, 0f, os, os, CARD.centerX(), CARD.centerY(), k, this);
        }
        Sprite faceSprite = face == card ? cardSprite : oldSprite;
        faceSprite.draw(c, CARD, face.look(dark), tx, ty, sx, sy, CARD.centerX(), CARD.centerY(), alpha, this);

        // Everything that lives on the card shares its motion.
        int save = c.save();
        c.translate(tx, ty);
        c.scale(Math.max(0.001f, sx), Math.max(0.001f, sy), CARD.centerX(), CARD.centerY());
        if (face == card) {
            fast |= btnPress.step(dt);
            if (!btn.isEmpty()) {
                float bs = Motion.pressScale(btnPress.value);
                btnSprite.draw(c, btn, buttonLook(card), 0f, 0f, bs, bs, btn.centerX(), btn.centerY(), alpha, this);
                if (card.action != null && card.action.equals(pendingAck)) {
                    drawSpinner(c, now, alpha);
                    fast = true;
                }
            }
            if (!cardBusy) {
                drawCardFx(c, now);
                fast |= drawSweep(c, now);
                fast |= drawStamp(c, now);
            }
        }
        drawnButton = !cardBusy ? face.buttonKey() : null;
        // The buddy lives on the card (clipped to it), and moves with it.
        clip.reset();
        clip.addRoundRect(CARD, 22f, 22f, Path.Direction.CW);
        int s2 = c.save();
        c.clipPath(clip);
        if (pp >= 0f && pp < 1f) {
            // Riding along with a promoted card would shrink it: it hops in at full size instead.
            c.restoreToCount(s2);
            c.restoreToCount(save);
            save = c.save();
            c.clipPath(clip);
            s2 = save;
        }
        fast |= drawActor(c, now);
        c.restoreToCount(s2);
        c.restoreToCount(save);

        // Side list and rings: sprites with press / appear / pop transforms.
        fast |= drawSide(c, now, dt);
        fast |= drawRings(c, now, dt);
        drawRingsFx(c, now);

        if (celebrateAt >= 0L && now >= celebrateAt) {
            celebrateAt = -1L;
            stampAt = now;
            int[] colors = {0xFFFFFFFF, 0xFFFFD84D, accent(), 0xFF6CC2FF, 0xFFFF8FA3};
            confetti.burst(CARD.left + 150f, CARD.top + 40f, 26, 220f, colors, H + 20f);
            sfx(Sfx.SPARKLE, 1f);
        }
        fast |= celebrateAt >= 0L;
        fast |= confetti.draw(c, now);
        fast |= drawAckOk(c, now);
        fast |= drawSaying(c, now);
        if (wheelOpen || holdPending) {
            fast |= drawWheel(c, now);
        }
        return fast;
    }

    private String buttonLabel(Card k) {
        return k.action == null ? k.button
                : k.action.equals(pendingAck) ? "正在同步"
                : k.action.equals(retryAck) ? "重试" : k.button;
    }

    /** Button geometry for the current card (measured only when its label changes). */
    private void layoutButton(Card k) {
        if (k == null || k.progress >= 0f || k.button == null) {
            btn.setEmpty();
            btnMeasured = null;
            btnLabel = null;
            return;
        }
        String label = buttonLabel(k);
        if (!label.equals(btnMeasured) || btn.isEmpty()) {
            setText(17f, BOLD, k.btnColor);
            boolean spin = k.action != null && k.action.equals(pendingAck);
            float bw = text.measureText(label) + 44f + (spin ? 24f : 0f);
            float x = CARD.left + 24f;
            btn.set(x, CARD.bottom - 64f, x + bw, CARD.bottom - 22f);
            btnMeasured = label;
        }
        btnLabel = label;
    }

    private long buttonLook(Card k) {
        long h = Sprite.mix(Sprite.mix(19L, btnLabel), k.btnColor);
        return Sprite.mix(h, (long) btn.width());
    }

    private void drawButton(Canvas c, Card k) {
        if (k == null || btn.isEmpty() || btnLabel == null) {
            return;
        }
        boolean spin = k.action != null && k.action.equals(pendingAck);
        fill.setColor(0xFFFFFFFF);
        c.drawRoundRect(btn, 21f, 21f, fill);
        setText(17f, BOLD, k.btnColor);
        drawTextCentered(c, btnLabel, btn.centerX() + (spin ? 12f : 0f), btn.centerY() + 6f, 200f);
    }

    private void drawSpinner(Canvas c, long now, float alpha) {
        float cx = btn.left + 26f, cy = btn.centerY();
        stroke.setStrokeWidth(3f);
        stroke.setColor(Motion.withAlpha(card.btnColor, 0.25f * alpha));
        c.drawCircle(cx, cy, 8f, stroke);
        stroke.setColor(Motion.withAlpha(card.btnColor, alpha));
        r.set(cx - 8f, cy - 8f, cx + 8f, cy + 8f);
        c.drawArc(r, (now % 900L) / 900f * 360f, 100f, false, stroke);
    }

    /** "The Mac took it": a green disc with a check that draws itself, then fades. */
    private boolean drawAckOk(Canvas c, long now) {
        if (ackOkAt < 0L) {
            return false;
        }
        long t = now - ackOkAt;
        if (t > 1100L) {
            ackOkAt = -1L;
            return false;
        }
        float in = Motion.easeOutBack(Motion.progress(now, ackOkAt, 0L, 260L));
        float out = 1f - Motion.progress(now, ackOkAt, 800L, 300L);
        float rad = 20f * in;
        fill.setColor(Motion.withAlpha(kDone, out));
        c.drawCircle(ackOkX, ackOkY, rad, fill);
        float k = Motion.easeOutCubic(Motion.progress(now, ackOkAt, 120L, 260L));
        stroke.setStrokeWidth(4f);
        stroke.setColor(Motion.withAlpha(0xFFFFFFFF, out));
        float ax = ackOkX - 8f, ay = ackOkY + 1f, bx = ackOkX - 2f, by = ackOkY + 7f, cx2 = ackOkX + 9f, cy2 = ackOkY - 6f;
        float first = Math.min(1f, k / 0.4f);
        c.drawLine(ax, ay, Motion.lerp(ax, bx, first), Motion.lerp(ay, by, first), stroke);
        if (k > 0.4f) {
            float second = (k - 0.4f) / 0.6f;
            c.drawLine(bx, by, Motion.lerp(bx, cx2, second), Motion.lerp(by, cy2, second), stroke);
        }
        return true;
    }

    /** One bright band sweeping across a card that just turned red. */
    private boolean drawSweep(Canvas c, long now) {
        if (sweepAt < 0L || now < sweepAt) {
            return sweepAt >= 0L;
        }
        float p = Motion.progress(now, sweepAt, 0L, 650L);
        if (p >= 1f || fxLevel == 0) {
            sweepAt = -1L;
            return false;
        }
        if (sweepShader == null) {
            sweepShader = new LinearGradient(0f, 0f, 140f, 0f,
                    new int[]{0x00FFFFFF, 0x55FFFFFF, 0x00FFFFFF}, null, Shader.TileMode.CLAMP);
        }
        float x = Motion.lerp(CARD.left - 160f, CARD.right + 20f, Motion.easeInOutSine(p));
        sweepMatrix.setTranslate(x, 0f);
        sweepMatrix.postSkew(-0.35f, 0f);
        sweepShader.setLocalMatrix(sweepMatrix);
        fill.setColor(0xFFFFFFFF);
        fill.setShader(sweepShader);
        c.drawRoundRect(CARD, 22f, 22f, fill);
        fill.setShader(null);
        return true;
    }

    /** A round "done" seal that stamps onto the card corner, then fades. */
    private boolean drawStamp(Canvas c, long now) {
        if (stampAt < 0L) {
            return false;
        }
        long t = now - stampAt;
        if (t > 2200L || !"done".equals(card.scene)) {
            stampAt = -1L;
            return false;
        }
        float in = Motion.progress(now, stampAt, 0L, 280L);
        float s = 1.9f - 0.9f * Motion.easeOutBack(in);
        float a = Math.min(1f, in * 3f) * (1f - Motion.progress(now, stampAt, 1700L, 500L));
        float cx = CARD.right - 66f, cy = CARD.top + 62f;
        int save = c.save();
        c.rotate(-14f, cx, cy);
        c.scale(s, s, cx, cy);
        stroke.setStrokeWidth(3.5f);
        stroke.setColor(Motion.withAlpha(0xFFFFFFFF, a));
        c.drawCircle(cx, cy, 30f, stroke);
        stroke.setStrokeWidth(1.5f);
        c.drawCircle(cx, cy, 24f, stroke);
        setText(15f, BOLD, Motion.withAlpha(0xFFFFFFFF, a));
        drawTextCentered(c, "完成", cx, cy + 5.5f, 60f);
        c.restoreToCount(save);
        return true;
    }

    private void drawCard(Canvas c, Card k, long now) {
        if (k == null) {
            return;
        }
        if (k == card) {
            glintBarOn = false;
            glintStepOn = false;
        }
        if (shader == null || shaderC1 != k.c1 || shaderC2 != k.c2) {
            shader = new LinearGradient(CARD.left, CARD.top, CARD.right, CARD.bottom, k.c1, k.c2, Shader.TileMode.CLAMP);
            shaderC1 = k.c1;
            shaderC2 = k.c2;
        }
        fill.setColor(0xFFFFFFFF); // opaque: the paint's alpha would scale the gradient
        fill.setShader(shader);
        c.drawRoundRect(CARD, 22f, 22f, fill);
        fill.setShader(null);
        if (k.outlined) {
            stroke.setStrokeWidth(1.5f);
            stroke.setColor(kLine);
            c.drawRoundRect(CARD, 22f, 22f, stroke);
        }
        float alpha = 1f;
        float x = CARD.left + 24f;
        // Tag chip
        setText(13f, BOLD, k.fg);
        text.setLetterSpacing(0.08f);
        String tag = fit(k.tag, 250f);
        float tw = text.measureText(tag);
        fill.setColor(Motion.withAlpha(k.chip, 0.2f));
        r.set(x, CARD.top + 20f, x + tw + 22f, CARD.top + 46f);
        c.drawRoundRect(r, 13f, 13f, fill);
        text.setColor(k.fg);
        c.drawText(tag, x + 11f, CARD.top + 38f, text);
        text.setLetterSpacing(0f);

        float y;
        if (k.head != null) {
            drawJobLines(c, k, x, alpha, now);
            y = 0f;
        } else if (k.huge) {
            setText(64f, BOLD, k.fg);
            c.drawText(k.title, x - 2f, CARD.top + 132f, text);
            if (k.unit != null) {
                float w = text.measureText(k.title);
                setText(20f, BOLD, k.fg);
                c.drawText(k.unit, x + w + 8f, CARD.top + 130f, text);
            }
            y = CARD.top + 172f;
        } else {
            setText(30f, BOLD, k.fg);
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
        setText(15f, REGULAR, Motion.withAlpha(k.fg, 0.88f));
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

        if (k.progress >= 0f) {
            r.set(x, CARD.bottom - 34f, x + 240f, CARD.bottom - 24f);
            fill.setColor(Motion.withAlpha(0xFFFFFFFF, 0.35f));
            c.drawRoundRect(r, 5f, 5f, fill);
            float w = 240f * k.progress;
            r.set(x, CARD.bottom - 34f, x + w, CARD.bottom - 24f);
            fill.setColor(0xFFFFFFFF);
            c.drawRoundRect(r, 5f, 5f, fill);
            if (k == card) {
                // A soft glint travelling along the bar (drawn live over the sprite): it's alive.
                glintBarOn = true;
                glintBarX = x;
                glintBarW = w;
                glintBarColor = Motion.withAlpha(k.c1, 0.55f);
            }
        }
        if (k.dots > 1) {
            float dx = x;
            if (k.button != null) {
                setText(17f, BOLD, k.btnColor);
                dx = x + text.measureText(buttonLabel(k)) + 44f + 18f;
            }
            float dy = CARD.bottom - 34f;
            for (int i = 0; i < k.dots && i < 6; i++) {
                boolean on = i == k.dot;
                fill.setColor(Motion.withAlpha(0xFFFFFFFF, on ? 1f : 0.45f));
                r.set(dx, dy - 4f, dx + (on ? 20f : 8f), dy + 4f);
                c.drawRoundRect(r, 4f, 4f, fill);
                dx += (on ? 20f : 8f) + 6f;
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
            if (k == card && "run".equals(k.scene) && w > 0f) {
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

    private String rowLabel(Scene.Job j, long nowSec) {
        if ("wait".equals(j.lane)) {
            return j.yourTurn() ? "轮到你" : "等你";
        } else if ("fail".equals(j.lane)) {
            return "出错";
        } else if ("fresh".equals(j.lane)) {
            return "完成 ✓";
        } else if ("run".equals(j.lane)) {
            return mins(nowSec - j.start);
        }
        String quiet = j.quietEnd();
        return "error".equals(j.state) ? "已看过" : quiet != null ? quiet : "已完成";
    }

    private int rowColor(Scene.Job j) {
        if ("wait".equals(j.lane)) {
            return accent();
        } else if ("fail".equals(j.lane)) {
            return kErr;
        } else if ("fresh".equals(j.lane)) {
            return kDone;
        } else if ("run".equals(j.lane)) {
            return kRun;
        }
        return kMuted;
    }

    private boolean drawSide(Canvas c, long now, float dt) {
        boolean fast = false;
        for (int i = 0; i < 3; i++) {
            RectF box = rowBox[i];
            float p = 1f;
            if (i < side.size()) {
                Long at = rowAppearAt.get(side.get(i).id);
                p = at == null ? 1f : Motion.easeOutCubic(Motion.progress(now, at, i * 60L, 380L));
            }
            fast |= p < 1f;
            fast |= rowPress[i].step(dt);
            float s = Motion.pressScale(rowPress[i].value);
            rowSprites[i].draw(c, box, rowKeys[i], 40f * (1f - p), 0f, s, s, box.centerX(), box.centerY(), p, this);
        }
        return fast;
    }

    private void drawRow(Canvas c, int i) {
        RectF box = rowBox[i];
        float y = box.top;
        float h = box.height();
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
            return;
        }
        Scene.Job j = side.get(i);
        long nowSec = scene.nowSec(SystemClock.elapsedRealtime());
        fill.setColor(kSurface);
        c.drawRoundRect(box, 16f, 16f, fill);
        int col = rowColor(j);
        String label = rowLabel(j, nowSec);
        // A thin lane-coloured edge: wait / error / done read at a glance from across the room.
        if (!"seen".equals(j.lane)) {
            fill.setColor(col);
            r.set(box.left, box.top + 18f, box.left + 4f, box.bottom - 18f);
            c.drawRoundRect(r, 2f, 2f, fill);
        }
        setText(12f, BOLD, col);
        float lw = text.measureText(label);
        drawTextRight(c, label, SIDE_R - 14f, y + 30f, 120f);
        setText(12f, MEDIUM, kMuted);
        text.setLetterSpacing(0.04f);
        drawText(c, j.who().toUpperCase(java.util.Locale.ROOT), SIDE_X + 14f, y + 30f, SIDE_R - SIDE_X - 40f - lw);
        text.setLetterSpacing(0f);
        // Second line: what it last said; third: what it's doing (running) or where it's from.
        float bw = SIDE_R - SIDE_X - 28f;
        String head = j.headline();
        setText(16f, BOLD, kInk);
        drawText(c, head, SIDE_X + 14f, y + 58f, bw);
        boolean running = "run".equals(j.lane);
        long quiet = running ? j.quietSecs(scene.nowSec(SystemClock.elapsedRealtime())) : 0L;
        String chg = "fresh".equals(j.lane) ? j.changeLine() : null;
        String third = quiet > 0L ? "⏸ " + mins(quiet) + "没有新动静"
                : running ? (j.act == null || j.act.isEmpty() ? "思考中…" : "▶ " + j.act)
                : chg != null ? chg
                : (j.title != null && !j.title.trim().equals(head) ? j.title.trim() : "");
        float thirdY = running && j.stepTotal >= 2 ? y + 96f : y + 84f;
        if (!third.isEmpty()) {
            setText(12f, MEDIUM, kMuted);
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
    }

    private static final android.graphics.DashPathEffect DASH = new android.graphics.DashPathEffect(new float[]{7f, 6f}, 0f);

    private static final float RING_TOP = 364f;
    private static final float RING_GAP = 10f;

    private float ringW() {
        int n = Math.max(1, rings.size());
        return (764f - RING_GAP * (n - 1)) / n;
    }

    private void ringRect(int i, RectF out) {
        float cw = ringW();
        float x = 18f + i * (cw + RING_GAP);
        out.set(x, RING_TOP, x + cw, RING_TOP + 100f);
    }

    private int ringColor(int i, Ring ring) {
        boolean low = ring.pct <= LOW_QUOTA;
        return low ? kErr : ring.pct <= 30f ? kWarn : i % 2 == 1 ? kRun : kDone;
    }

    private boolean drawRings(Canvas c, long now, float dt) {
        if (rings.isEmpty()) {
            long key = Sprite.mix(dark ? 3L : 5L, scene.offline ? 7L : 11L);
            ringsEmptySprite.draw(c, ringsEmptyBox, key, 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
            return false;
        }
        boolean fast = false;
        for (int i = 0; i < rings.size() && i < ringSprites.length; i++) {
            Ring ring = rings.get(i);
            fast |= ring.shown.step(dt);
            fast |= ring.press.step(dt);
            fast |= ring.pop.step(dt);
            ringRect(i, ringBox);
            float v = Motion.clamp(ring.shown.value, 0f, 100f);
            long key = Sprite.mix(ring.textKey, Math.round(v * 8f));
            key = Sprite.mix(key, ringColor(i, ring) * 2L + (dark ? 1 : 0));
            key = Sprite.mix(key, i);
            float s = Motion.pressScale(ring.press.value) + 0.5f * ring.pop.value;
            if (ring.pct <= LOW_QUOTA) {
                s += 0.035f * Motion.heartbeat(now, 1600L);
            }
            ringSprites[i].draw(c, ringBox, key, 0f, 0f, s, s, ringBox.centerX(), ringBox.centerY(), 1f, this);
        }
        return fast;
    }

    private void drawRingsEmpty(Canvas c) {
        fill.setColor(kSurface);
        c.drawRoundRect(ringsEmptyBox, 16f, 16f, fill);
        setText(14f, MEDIUM, kMuted);
        drawTextCentered(c, scene.offline ? "连上电脑后显示额度" : "还没有额度数据", 400f, RING_TOP + 56f, 400f);
    }

    private void drawRing(Canvas c, int i) {
        if (i >= rings.size()) {
            return;
        }
        Ring ring = rings.get(i);
        ringRect(i, r);
        float x = r.left;
        float cw = r.width();
        float top = r.top;
        boolean low = ring.pct <= LOW_QUOTA;
        fill.setColor(kSurface);
        c.drawRoundRect(r, 16f, 16f, fill);
        float cx = x + 44f, cy = top + 50f, rad = 25f;
        stroke.setStrokeWidth(7f);
        stroke.setColor(kTrack);
        c.drawCircle(cx, cy, rad, stroke);
        stroke.setColor(ringColor(i, ring));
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

    /** The low-quota glow around a ring (outside the ring's panel, drawn live so it can breathe). */
    private void drawRingsFx(Canvas c, long now) {
        int n = rings.size();
        if (n == 0) {
            return;
        }
        float pulse = 0.5f + 0.5f * (float) Math.sin(now / 1600f * 2 * Math.PI);
        for (int i = 0; i < n; i++) {
            if (rings.get(i).pct > LOW_QUOTA) {
                continue;
            }
            ringRect(i, ringBox);
            stroke.setStrokeWidth(4f);
            stroke.setColor(Motion.withAlpha(kErr, 0.35f * pulse));
            c.drawRoundRect(ringBox.left - 2f, ringBox.top - 2f, ringBox.right + 2f, ringBox.bottom + 2f, 18f, 18f, stroke);
        }
    }

    private int ringAt(float vx, float vy) {
        for (int i = 0; i < rings.size() && i < ringSprites.length; i++) {
            ringRect(i, ringBox);
            if (ringBox.contains(vx, vy)) {
                return i;
            }
        }
        return -1;
    }

    private int rowAt(float vx, float vy) {
        for (int i = 0; i < 3; i++) {
            if (rowBox[i].contains(vx, vy)) {
                return i;
            }
        }
        return -1;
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

    /** Buddies fan out evenly over the upper half circle, left to right. */
    private static final float WHEEL_STEP = 180f / (BUDDIES.length - 1);

    private float wheelX(int i) {
        return ACTOR_BOX.centerX() + (float) Math.cos(Math.toRadians(180 + i * WHEEL_STEP)) * 175f;
    }

    private float wheelY(int i) {
        return ACTOR_BOX.centerY() + 6f + (float) Math.sin(Math.toRadians(180 + i * WHEEL_STEP)) * 175f;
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
            if (card != null && drawnButton != null && drawnButton.equals(card.buttonKey())) {
                pressedButton = drawnButton;
                btnPressed = true;
                Motion.pressDown(btnPress);
            }
        } else if (!busy() && CARD.contains(vx, vy)) {
            actor.touchPress(vx, vy);
        } else if ((pressedRing = ringAt(vx, vy)) >= 0) {
            Motion.pressDown(rings.get(pressedRing).press);
        } else if ((pressedRow = rowAt(vx, vy)) >= 0) {
            Motion.pressDown(rowPress[pressedRow]);
        }
        invalidate();
    }

    @Override
    void onPressEnd() {
        btnPressed = false;
        pressedButton = null;
        Motion.pressUp(btnPress);
        if (pressedRing >= 0 && pressedRing < rings.size()) {
            Motion.pressUp(rings.get(pressedRing).press);
        }
        if (pressedRow >= 0) {
            Motion.pressUp(rowPress[pressedRow]);
        }
        pressedRing = -1;
        pressedRow = -1;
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
        int ri = ringAt(vx, vy);
        if (ri >= 0) {
            tapRing(ri);
            return true;
        }
        int row = rowAt(vx, vy);
        if (row >= 0) {
            tapRow(row);
            return true;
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
        if (CARD.contains(vx, vy) && pinnedJob != null && pinnedJob.equals(card.jobId)) {
            // Tapping a pinned card lets it go back to what matters most.
            pinnedJob = null;
            refresh(true);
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

    /** A ring: it pops, sweeps again, and the buddy turns to read it out. */
    private void tapRing(int i) {
        Ring ring = rings.get(i);
        ring.pop.velocity += 2.4f;
        ring.shown.snap(0f);
        ring.shown.target = ring.pct;
        ringRect(i, ringBox);
        actor.glance(ringBox.centerX(), ringBox.centerY());
        String line = ring.name + " " + (ring.label == null ? "" : ring.label + " ") + "还剩 " + Math.round(ring.pct) + "%";
        if (ring.resetIn > 0L) {
            line += "，" + shortDur(ring.resetIn) + "后重置";
        }
        onActorSay(line);
        sfx(Sfx.TICK, 1.05f + 0.08f * i);
        invalidate();
    }

    /** A side job: it flies up onto the big card for a while (tap the card to let it go). */
    private void tapRow(int i) {
        RectF box = rowBox[i];
        actor.glance(box.centerX(), box.centerY());
        if (i >= side.size()) {
            onActorSay(scene.offline ? "连上电脑我就能看到啦" : "现在没有别的任务～");
            sfx(Sfx.BOOP, 1f);
            return;
        }
        Scene.Job j = side.get(i);
        long now = SystemClock.uptimeMillis();
        pinnedJob = j.id;
        pinAt = now;
        promoteFrom.set(box);
        promotePending = true;
        sfx(Sfx.POP, 1.15f);
        refresh(true);
        invalidate();
    }

    @Override
    boolean onHold(float vx, float vy) {
        int ri = ringAt(vx, vy);
        if (!wheelOpen && ri >= 0 && host != null) {
            // Hold a ring: off to the quota page for the details.
            ownedByRing = true;
            Motion.pressUp(rings.get(ri).press);
            pressedRing = -1;
            sfx(Sfx.BOOP, 1.1f);
            host.sendAction("local:page:quota");
            return true;
        }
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
        if (ownedByRing) {
            return;
        }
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
        if (ownedByRing) {
            ownedByRing = false;
            return;
        }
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

    /** "12 分钟", "1 小时 5 分", "1 分钟内": {@link #mins} without the long "不到". */
    private static String shortMins(long secs) {
        return secs < 60L ? "1 分钟内" : mins(secs);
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
