package com.lx04.aicompanion;

import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.os.SystemClock;

import java.util.ArrayList;
import java.util.List;
import java.util.Random;

/**
 * Brings a character sticker to life with cheap whole-sprite transforms (no per-pixel work).
 * <ul>
 *   <li>Idle rhythm per task state: breathing squash-and-stretch, sway, bob, hops, shake.</li>
 *   <li>Blinking and "happy squint" via small closed-eye patches.</li>
 *   <li>Touch: press squish, head pat vs. body poke, combo spin, dizzy after hammering, petting
 *       (hold and stroke), and picking it up to dangle and drop with a bounce.</li>
 *   <li>Left alone: stretches, leans, little hops; at night it falls asleep with floating Z's.</li>
 * </ul>
 * Particles are textured quads from two tiny alpha masks, tinted by the paint colour, so they
 * stay crisp on the speaker's old GL renderer and cost one blit each. Coordinates are in the
 * 800×480 virtual page space.
 */
final class CharacterActor {
    /** Reaction to a tap, so the page can pick a line and a sound. */
    static final int REACT_NONE = 0;
    static final int REACT_HEAD = 1;
    static final int REACT_BODY = 2;
    static final int REACT_SPIN = 3;
    static final int REACT_DIZZY = 4;
    static final int REACT_WAKE = 5;

    interface Listener {
        void onActorSound(String kind);

        /** Something worth a speech bubble ("" = nothing to say). */
        void onActorSay(String line);
    }

    private static final String[][] LINES = {
            {},
            {"嘿嘿～", "摸摸头～", "好舒服呀", "再摸一下嘛"},
            {"哎呀！", "痒痒的！", "被你发现啦", "戳我干嘛～", "今天也要加油哦"},
            {"转圈圈！", "看我的！", "呜呼～"},
            {"别戳啦～晕了晕了", "眼冒金星…", "慢点慢点～"},
            {"啊…我醒着呢！", "嗯？天亮了吗", "刚刚眯了一下下"},
    };
    static final String[] PET_LINES = {"好舒服～", "呼噜呼噜…", "再摸摸～"};
    static final String[] CARRY_LINES = {"放我下来～", "飞起来啦！", "好高呀"};
    static final String[] LAND_LINES = {"哎哟！", "安全着陆！", "再来一次！"};

    static String pick(String[] pool, Random r) {
        return pool == null || pool.length == 0 ? "" : pool[r.nextInt(pool.length)];
    }

    static String lineFor(int reaction, Random r) {
        return reaction > 0 && reaction < LINES.length ? pick(LINES[reaction], r) : "";
    }

    /** Each character has its own voice for the little sounds. */
    static float voice(String id) {
        if ("lulu".equals(id)) {
            return 1.25f;
        } else if ("doujie".equals(id)) {
            return 0.85f;
        } else if ("capy".equals(id)) {
            return 0.72f;
        }
        return 1.08f;
    }

    private static final long CROSSFADE_MS = 170L;
    private static final long BLINK_MS = 120L;
    private static final long SHAKE_MS = 620L;
    private static final long CLAWD_ERROR_FACE_MS = 850L;
    private static final long SPIN_MS = 760L;
    private static final long DIZZY_MS = 2600L;
    private static final long COMBO_GAP_MS = 650L;
    private static final long SLEEP_AFTER_MS = 45000L;
    private static final int MAX_PARTICLES = 36;

    private static Bitmap heartMask;
    private static Bitmap starMask;

    private final AssetStore store;
    private final Random random = new Random();
    private final Paint spritePaint = new Paint(Paint.FILTER_BITMAP_FLAG | Paint.ANTI_ALIAS_FLAG);
    private final Paint fxPaint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
    private final RectF bounds = new RectF();
    private final RectF dst = new RectF();
    private final RectF tmp = new RectF();
    private final RectF shown = new RectF();
    private Listener listener;

    private Scene.CharacterDef def;
    private String state = "idle";
    private String sprite;
    private String prevSprite;
    private long changedAt;
    private long stateSince;
    private boolean groundShadow = true;
    private int accent = 0xFFE36E1E;
    private int shadowColor = 0xFF1A1A18;

    /** Squash amount (positive = flatter and wider). */
    private final Motion.Spring squash = new Motion.Spring(0f, 420f, 11f);
    /** Height above rest in px (positive = up). */
    private final Motion.Spring hop = new Motion.Spring(0f, 150f, 9f);
    /** Finger-down squish, separate so release springs back on its own. */
    private final Motion.Spring press = new Motion.Spring(0f, 700f, 24f);
    /** Idle lean in degrees. */
    private final Motion.Spring lean = new Motion.Spring(0f, 60f, 9f);
    /** Carry offset (picked up and dragged). */
    private final Motion.Spring offX = new Motion.Spring(0f, 340f, 24f);
    private final Motion.Spring offY = new Motion.Spring(0f, 340f, 24f);
    private final Motion.Spring dangle = new Motion.Spring(0f, 120f, 7f);
    /** 1 while held (pivot at the finger), springs to 0 after release (pivot at the feet). */
    private final Motion.Spring held = new Motion.Spring(0f, 260f, 30f);

    private long shakeAt = -1L;
    private long blinkAt;
    private long nextBlinkAt;
    private boolean doubleBlink;
    private long lastFrame;
    private long nextAttentionHop;
    private long spinAt = -1L;
    private int spinDir = 1;
    private long dizzyUntil;
    private long squintUntil;
    private int combo;
    private long lastPokeAt;

    private boolean petting;
    private float petTravel;
    private long nextPetHeart;

    private boolean carrying;
    private boolean falling;
    private float fallVy;
    private float grabDx;
    private float grabDy;
    private float lastDragX;
    private long lastDragAt;

    private boolean night;
    private boolean sleeping;
    private long lastInteraction = SystemClock.uptimeMillis();
    private long nextQuirkAt;
    private long nextZAt;
    private long leanUntil;

    private final List<Particle> particles = new ArrayList<>();
    private final List<Particle> pool = new ArrayList<>();

    private static final int P_HEART = 0;
    private static final int P_STAR = 1;
    private static final int P_Z = 2;

    private static final class Particle {
        float x, y, vx, vy, size, life, maxLife, gravity;
        int kind;
        int color;
    }

    CharacterActor(AssetStore store) {
        this.store = store;
        long now = SystemClock.uptimeMillis();
        nextBlinkAt = now + 1200L;
        nextAttentionHop = now + 2500L;
        nextQuirkAt = now + 20000L + random.nextInt(20000);
        ensureMasks();
        fxPaint.setTextAlign(Paint.Align.CENTER);
        fxPaint.setTypeface(ScenePage.BOLD);
    }

    /** Two 64×64 alpha masks shared by every actor (8 KB in total). */
    private static synchronized void ensureMasks() {
        if (heartMask != null) {
            return;
        }
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        Path heart = new Path();
        heart.moveTo(0f, 0.35f);
        heart.cubicTo(-0.55f, -0.05f, -0.5f, -0.55f, -0.18f, -0.5f);
        heart.cubicTo(-0.05f, -0.48f, 0f, -0.38f, 0f, -0.3f);
        heart.cubicTo(0f, -0.38f, 0.05f, -0.48f, 0.18f, -0.5f);
        heart.cubicTo(0.5f, -0.55f, 0.55f, -0.05f, 0f, 0.35f);
        heart.close();
        Path star = new Path();
        for (int i = 0; i < 8; i++) {
            double a = Math.PI / 4 * i - Math.PI / 2;
            float r = (i % 2 == 0) ? 0.5f : 0.14f;
            float x = (float) (Math.cos(a) * r);
            float y = (float) (Math.sin(a) * r);
            if (i == 0) {
                star.moveTo(x, y);
            } else {
                star.lineTo(x, y);
            }
        }
        star.close();
        heartMask = mask(heart, p, 0.06f);
        starMask = mask(star, p, 0f);
    }

    private static Bitmap mask(Path unit, Paint p, float dy) {
        Bitmap b = Bitmap.createBitmap(64, 64, Bitmap.Config.ALPHA_8);
        Canvas c = new Canvas(b);
        c.translate(32f, 32f + dy * 64f);
        c.scale(62f, 62f);
        c.drawPath(unit, p);
        return b;
    }

    void setListener(Listener l) {
        listener = l;
    }

    private void sound(String kind) {
        if (listener != null) {
            listener.onActorSound(kind);
        }
    }

    private void say(String line) {
        if (listener != null && line != null && !line.isEmpty()) {
            listener.onActorSay(line);
        }
    }

    /**
     * The user touched something else on the page: lean toward it and give a small hop, so the
     * buddy visibly notices (whole-sprite transform, costs nothing).
     */
    void glance(float vx, float vy) {
        if (def == null || carrying || falling) {
            return;
        }
        long now = SystemClock.uptimeMillis();
        lastInteraction = now;
        sleeping = false;
        float cx = dst.isEmpty() ? bounds.centerX() : dst.centerX();
        lean.target = Motion.clamp((vx - cx) / 28f, -10f, 10f);
        leanUntil = now + 1500L;
        if (hop.atRest()) {
            hop.velocity = 160f;
        }
        squintUntil = now + 500L;
    }

    // ---- page gesture glue (same on every page that hosts a character) ----------------------

    private boolean pressedOn;
    private float lastOwnedX;

    boolean touchPress(float vx, float vy) {
        if (!hitTest(vx, vy)) {
            return false;
        }
        pressedOn = true;
        pressDown();
        return true;
    }

    void touchPressEnd() {
        if (pressedOn) {
            pressedOn = false;
            pressUp();
        }
    }

    boolean touchTap(float vx, float vy) {
        if (!hitTest(vx, vy)) {
            return false;
        }
        say(lineFor(poke(vx, vy), random));
        return true;
    }

    /** Hold still on the character → petting. */
    boolean touchHold(float vx, float vy) {
        if (!hitTest(vx, vy)) {
            return false;
        }
        petStart();
        lastOwnedX = vx;
        say(pick(PET_LINES, random));
        return true;
    }

    /** A mostly vertical drag that starts on the character picks it up. */
    boolean touchDragStart(float vx, float vy, float dx, float dy) {
        if (!hitTest(vx, vy) || Math.abs(dy) < Math.abs(dx) * 1.1f) {
            return false;
        }
        grab(vx, vy);
        say(pick(CARRY_LINES, random));
        return true;
    }

    void touchMove(float vx, float vy) {
        if (carrying) {
            dragTo(vx, vy);
        } else if (petting) {
            petMove(vx - lastOwnedX);
        }
        lastOwnedX = vx;
    }

    void touchEnd(float velY) {
        if (carrying) {
            release(velY);
        } else if (petting) {
            petEnd();
        }
        touchPressEnd();
    }

    void setBounds(RectF virtualRect) {
        bounds.set(virtualRect);
    }

    void setColors(int accentColor, int ink) {
        accent = accentColor;
        shadowColor = ink;
    }

    /** Night window from the Mac's settings: the character dozes off when left alone. */
    void setNight(boolean on) {
        night = on;
        if (!on && sleeping) {
            sleeping = false;
        }
    }

    /**
     * Only the slow rhythm is playing (idle, done, error, asleep; nobody touching it): its breath
     * and sway move a few tenths of a pixel per frame even at 20 fps, so pages can redraw at 20
     * instead of 30 without any visible change. Working, waiting and handling keep 30 or more.
     */
    boolean calm() {
        return !petting && !carrying && !falling
                && (sleeping || "idle".equals(state) || "done".equals(state) || "error".equals(state));
    }

    /** Fastest a point of the body moves in the slow rhythm, in screen pixels per second. */
    private float calmSpeed;

    /**
     * Frame interval for the slow rhythm: as long as nothing moves more than half a pixel between
     * frames, fewer frames look the same (a slow breath needs ~10 a second, not 20). Never slower
     * than 8 fps, never faster than the old calm 20 fps.
     */
    long calmFrameMs() {
        if (calmSpeed <= 0.01f) {
            return 50L;
        }
        return (long) Motion.clamp(500f / calmSpeed, 50f, 125f);
    }

    // ---- what the agent is doing while "working" ------------------------------------------

    static final String ACT_TYPE = "type";
    static final String ACT_READ = "read";
    static final String ACT_RUN = "run";
    static final String ACT_WEB = "web";
    static final String ACT_THINK = "think";

    private String activity = ACT_TYPE;

    /**
     * Sorts the agent's current action ("修改 FocusPage.java", "$ cargo test", "搜索网页：…") into
     * a way of working the buddy can show: typing, reading, waiting for a command, looking around,
     * thinking.
     */
    static String activityOf(String act) {
        String a = act == null ? "" : act.trim();
        if (a.isEmpty() || a.startsWith("思考")) {
            return ACT_THINK;
        }
        if (a.startsWith("修改") || a.startsWith("写入") || a.startsWith("编辑") || a.startsWith("创建")) {
            return ACT_TYPE;
        }
        if (a.startsWith("查看") || a.startsWith("读取") || a.startsWith("搜索代码")
                || (a.startsWith("搜索") && !a.startsWith("搜索网页"))) {
            return ACT_READ;
        }
        if (a.startsWith("搜索网页") || a.startsWith("打开网页") || a.startsWith("浏览")) {
            return ACT_WEB;
        }
        if (a.startsWith("$") || a.startsWith("运行") || a.startsWith("执行")) {
            return ACT_RUN;
        }
        String l = a.toLowerCase(java.util.Locale.ROOT);
        if (l.contains("test") || l.contains("build") || l.contains("测试") || l.contains("编译")
                || l.contains("构建") || l.contains("安装") || l.contains("install")) {
            return ACT_RUN;
        }
        return ACT_TYPE; // tool descriptions and calls: busy at the keyboard
    }

    /** How the buddy works while its state is "working" (see {@link #activityOf}). */
    void setActivity(String a) {
        activity = a == null ? ACT_TYPE : a;
    }

    // ---- the little prop bubble by its head (magnifier, terminal, globe, thinking dots) ----

    private static final int BADGE_INK = 0xFF2A3142;
    private static final long BADGE_POP_MS = 340L;
    private String badgeKind;
    private long badgeAt;
    private final android.graphics.Path badgePath = new android.graphics.Path();

    /** Which prop shows now: none while typing (the laptop says it) or not working. */
    private String badgeWanted() {
        if (!"working".equals(state) || petting || carrying || falling || sleeping) {
            return null;
        }
        return ACT_TYPE.equals(activity) ? null : activity;
    }

    /** Draws the prop bubble centred on (cx, cy); returns true while it animates. */
    private boolean drawBadge(Canvas c, long now, float cx, float cy) {
        String want = badgeWanted();
        if (want == null ? badgeKind != null : !want.equals(badgeKind)) {
            badgeKind = want;
            badgeAt = now;
        }
        if (badgeKind == null) {
            return false;
        }
        float t = Motion.clamp((now - badgeAt) / (float) BADGE_POP_MS, 0f, 1f);
        float s = Motion.easeOutBack(t);
        if (s <= 0.01f) {
            return true;
        }
        // A gentle float of its own, out of step with the body.
        cy += 2f * (float) Math.sin(now / 1000.0 * 2 * Math.PI / 2.4);
        int save = c.save();
        c.translate(cx, cy);
        c.scale(s, s);
        float r = 19f;
        fxPaint.setStyle(Paint.Style.FILL);
        fxPaint.setColor(Motion.withAlpha(0xFF000000, 0.12f));
        c.drawCircle(0f, 2f, r, fxPaint);
        fxPaint.setColor(0xF5FFFFFF);
        c.drawCircle(0f, 0f, r, fxPaint);
        // The bubble's tail, towards the head.
        badgePath.reset();
        badgePath.moveTo(-13f, 9f);
        badgePath.lineTo(-20f, 19f);
        badgePath.lineTo(-5f, 15f);
        badgePath.close();
        c.drawPath(badgePath, fxPaint);

        fxPaint.setColor(BADGE_INK);
        fxPaint.setStrokeCap(Paint.Cap.ROUND);
        fxPaint.setStrokeJoin(Paint.Join.ROUND);
        // Only the pop asks for full frame rate; blinking cursor and dots are fine at the working 30 fps.
        boolean moving = t < 1f;
        switch (badgeKind) {
            case ACT_READ:
                fxPaint.setStyle(Paint.Style.STROKE);
                fxPaint.setStrokeWidth(2.6f);
                c.drawCircle(-2.2f, -2.2f, 6.6f, fxPaint);
                fxPaint.setStrokeWidth(3.4f);
                c.drawLine(2.8f, 2.8f, 8f, 8f, fxPaint);
                break;
            case ACT_RUN: {
                fxPaint.setStyle(Paint.Style.STROKE);
                fxPaint.setStrokeWidth(2.2f);
                tmp.set(-10f, -8f, 10f, 8f);
                c.drawRoundRect(tmp, 3f, 3f, fxPaint);
                fxPaint.setStrokeWidth(2f);
                c.drawLine(-5.5f, -2.5f, -2.5f, 0f, fxPaint);
                c.drawLine(-2.5f, 0f, -5.5f, 2.5f, fxPaint);
                // The cursor blinks: the command is still going.
                if ((now / 530L) % 2L == 0L) {
                    c.drawLine(0.5f, 3f, 5.5f, 3f, fxPaint);
                }
                break;
            }
            case ACT_WEB:
                fxPaint.setStyle(Paint.Style.STROKE);
                fxPaint.setStrokeWidth(2.2f);
                c.drawCircle(0f, 0f, 8.5f, fxPaint);
                fxPaint.setStrokeWidth(1.7f);
                tmp.set(-3.6f, -8.5f, 3.6f, 8.5f);
                c.drawOval(tmp, fxPaint);
                c.drawLine(-8.5f, 0f, 8.5f, 0f, fxPaint);
                break;
            default: { // thinking: three dots lighting up in turn
                fxPaint.setStyle(Paint.Style.FILL);
                float ph = (now % 1200L) / 1200f;
                for (int i = 0; i < 3; i++) {
                    float d = Motion.clamp(1f - Math.abs(ph * 3f - i - 0.5f), 0f, 1f);
                    fxPaint.setColor(Motion.withAlpha(BADGE_INK, 0.35f + 0.65f * d));
                    c.drawCircle(-7f + i * 7f, 0f, 2.6f, fxPaint);
                }
                break;
            }
        }
        fxPaint.setStyle(Paint.Style.FILL);
        c.restoreToCount(save);
        return moving;
    }

    boolean isSleeping() {
        return sleeping;
    }

    /** Sets character and state; a state change plays a transition (hop, burst or shake). */
    void setCharacter(Scene.CharacterDef d, String newState, boolean animateChange) {
        setCharacter(d, newState, animateChange, newState);
    }

    /**
     * Like {@link #setCharacter(Scene.CharacterDef, String, boolean)} but draws the sticker of
     * {@code spriteState} (e.g. an awake face while behaving "idle" in daytime).
     */
    void setCharacter(Scene.CharacterDef d, String newState, boolean animateChange, String spriteState) {
        if (d == null) {
            def = null;
            sprite = null;
            return;
        }
        boolean charChanged = def == null || !def.id.equals(d.id);
        boolean clawd = "clawd".equals(d.id);
        String nextSprite = d.spriteFor(clawd && "idle".equals(newState) ? "idle" : spriteState);
        long now = SystemClock.uptimeMillis();
        String oldSprite = settledErrorFace(now) ? d.spriteFor("idle") : sprite;
        if (charChanged || !newState.equals(state)) {
            stateSince = now;
        }
        if (clawd && "error".equals(newState)) {
            store.get(d.spriteFor("idle"));
        }
        groundShadow = !"doujie".equals(d.id);
        def = d;
        if (nextSprite != null) {
            store.get(nextSprite);
            List<Scene.BlinkPatch> patches = d.blink.get(nextSprite);
            if (patches != null) {
                for (Scene.BlinkPatch p : patches) {
                    store.get(p.file);
                }
            }
        }
        if (charChanged || sprite == null) {
            prevSprite = null;
            sprite = nextSprite;
            state = newState;
            if (animateChange) {
                entrance();
            }
            return;
        }
        if (nextSprite != null && !nextSprite.equals(sprite)) {
            prevSprite = nextSprite.equals(oldSprite) ? null : oldSprite;
            sprite = nextSprite;
            changedAt = now;
            if (animateChange) {
                squash.velocity += 1.4f;
            }
        }
        if (!newState.equals(state)) {
            state = newState;
            if (!"idle".equals(newState)) {
                wakeQuietly();
            }
            if (animateChange) {
                react(newState);
            }
        }
    }

    /** Drops any carry / fall / pet in progress (e.g. when the character is swapped). */
    void resetPose() {
        carrying = false;
        falling = false;
        petting = false;
        fallVy = 0f;
        offX.snap(0f);
        offY.snap(0f);
        held.snap(0f);
        dangle.snap(0f);
        press.snap(0f);
        hop.snap(0f);
        squash.snap(0f);
        particles.clear();
    }

    /** Offset of a carry in progress (virtual px), for throwing the character off the page. */
    float carryX() {
        return offX.value;
    }

    float carryY() {
        return offY.value;
    }

    String currentState() {
        return state;
    }

    String currentId() {
        return def == null ? null : def.id;
    }

    /** Pop-in when a page with this character comes on screen. */
    void entrance() {
        squash.value = -0.12f;
        squash.velocity = 0f;
        hop.velocity = 260f;
    }

    private void react(String s) {
        long now = SystemClock.uptimeMillis();
        if ("done".equals(s)) {
            hop.velocity = 520f;
            squash.velocity = 2.2f;
            burst(10, P_STAR, 0f);
        } else if ("error".equals(s)) {
            shakeAt = now;
            squash.velocity = 1.2f;
        } else if ("waiting".equals(s)) {
            hop.velocity = 330f;
            nextAttentionHop = now + 3200L;
        } else {
            hop.velocity = 200f;
        }
    }

    private void touched() {
        lastInteraction = SystemClock.uptimeMillis();
        nextQuirkAt = lastInteraction + 25000L + random.nextInt(30000);
    }

    private void wakeQuietly() {
        sleeping = false;
        touched();
    }

    // ---- touch ------------------------------------------------------------------------------

    boolean hitTest(float vx, float vy) {
        tmp.set(dst);
        tmp.offset(offX.value, offY.value);
        tmp.inset(dst.width() * 0.08f, dst.height() * 0.05f);
        return sprite != null && tmp.contains(vx, vy);
    }

    /** Finger down on the character: an immediate small squish. */
    void pressDown() {
        press.target = 0.055f;
        touched();
    }

    void pressUp() {
        press.target = 0f;
    }

    /** Tap. Head pats squint, body pokes bounce, quick repeats spin, hammering makes it dizzy. */
    int poke(float vx, float vy) {
        long now = SystemClock.uptimeMillis();
        press.target = 0f;
        touched();
        if (sleeping) {
            sleeping = false;
            hop.velocity = 460f;
            squash.velocity = -1.2f;
            burst(4, P_STAR, 0f);
            sound(Sfx.WAKE);
            return REACT_WAKE;
        }
        if (now < dizzyUntil) {
            squash.velocity += 1.2f;
            return REACT_NONE;
        }
        combo = now - lastPokeAt < COMBO_GAP_MS ? combo + 1 : 1;
        lastPokeAt = now;
        if (combo >= 8) {
            combo = 0;
            dizzyUntil = now + DIZZY_MS;
            hop.velocity = 300f;
            squash.velocity = 2.4f;
            sound(Sfx.DIZZY);
            return REACT_DIZZY;
        }
        if (combo == 3) {
            spinAt = now;
            spinDir = vx < dst.centerX() + offX.value ? -1 : 1;
            hop.velocity = 560f;
            squash.velocity = 1.6f;
            burst(lowFx() ? 5 : 9, P_STAR, 0f);
            sound(Sfx.SPARKLE);
            return REACT_SPIN;
        }
        boolean head = vy < dst.top + offY.value + dst.height() * 0.42f;
        if (head) {
            squintUntil = now + 560L;
            squash.velocity += 1.8f;
            hop.velocity += 180f;
            burst(lowFx() ? 3 : 5, P_HEART, 0f);
            sound(Sfx.BOOP);
            return REACT_HEAD;
        }
        squash.velocity += 3.4f;
        hop.velocity += 380f;
        burst(lowFx() ? 4 : 6 + random.nextInt(3), P_HEART, 0f);
        nextBlinkAt = now + 90L;
        sound(Sfx.BOOP);
        return REACT_BODY;
    }

    /** Hold still on the character: petting (eyes close happily, hearts stream). */
    void petStart() {
        petting = true;
        petTravel = 0f;
        press.target = 0.03f;
        nextPetHeart = SystemClock.uptimeMillis();
        if (sleeping) {
            sleeping = false;
        }
        touched();
        sound(Sfx.PURR);
    }

    /** Stroking while petting: every ~70 px of travel gives a heart and a purr. */
    void petMove(float dx) {
        if (!petting) {
            return;
        }
        petTravel += Math.abs(dx);
        if (petTravel > 70f) {
            petTravel = 0f;
            squash.velocity += 0.8f;
            burst(1, P_HEART, 0f);
            sound(Sfx.PURR);
        }
        touched();
    }

    void petEnd() {
        petting = false;
        press.target = 0f;
        squash.velocity += 1.2f;
        hop.velocity += 160f;
    }

    /** Picks the character up at (vx, vy); it then dangles after the finger. */
    void grab(float vx, float vy) {
        carrying = true;
        falling = false;
        sleeping = false;
        press.target = 0f;
        grabDx = vx - offX.value;
        grabDy = vy - offY.value;
        lastDragX = vx;
        lastDragAt = SystemClock.uptimeMillis();
        held.target = 1f;
        squash.velocity -= 1.6f;
        touched();
        sound(Sfx.BOOP);
    }

    void dragTo(float vx, float vy) {
        if (!carrying) {
            return;
        }
        long now = SystemClock.uptimeMillis();
        float dt = Math.max(1f, now - lastDragAt) / 1000f;
        float velX = (vx - lastDragX) / dt;
        lastDragX = vx;
        lastDragAt = now;
        offX.target = Motion.clamp(vx - grabDx, -dst.left - dst.width() * 0.3f, ScenePage.W - dst.right + dst.width() * 0.3f);
        offY.target = Motion.clamp(vy - grabDy, -dst.top - dst.height() * 0.2f, 24f);
        dangle.velocity += Motion.clamp(-velX * 0.012f, -40f, 40f);
        touched();
    }

    /** Lets go: falls back down with gravity and bounces on landing. */
    void release(float velY) {
        if (!carrying) {
            return;
        }
        carrying = false;
        falling = true;
        held.target = 0f;
        offY.snap(offY.value);
        fallVy = Motion.clamp(velY, -900f, 1400f);
        offX.target = 0f;
    }

    boolean isCarrying() {
        return carrying;
    }

    boolean isPetting() {
        return petting;
    }


    private void burst(int n, int kind, float spread) {
        if (dst.isEmpty()) {
            return;
        }
        float cx = dst.centerX() + offX.value;
        float cy = dst.top + offY.value + dst.height() * 0.28f;
        for (int i = 0; i < n; i++) {
            float ang = (float) (-Math.PI / 2 + (random.nextFloat() - 0.5f) * Math.PI * 1.1f);
            float sp = 110f + random.nextFloat() * 150f;
            Particle p = obtain();
            p.kind = kind;
            p.color = kind == P_HEART ? (i % 3 == 0 ? 0xFFFF7A9C : accent) : (i % 2 == 0 ? accent : 0xFFFFC53D);
            p.x = cx + (random.nextFloat() - 0.5f) * dst.width() * (0.4f + spread);
            p.y = cy;
            p.vx = (float) Math.cos(ang) * sp;
            p.vy = (float) Math.sin(ang) * sp - 60f;
            p.size = kind == P_HEART ? 20f + random.nextFloat() * 14f : 14f + random.nextFloat() * 12f;
            p.life = p.maxLife = 1.0f + random.nextFloat() * 0.5f;
            p.gravity = kind == P_HEART ? -40f : 140f;
            particles.add(p);
        }
        trimParticles();
    }

    private void floatZ() {
        Particle p = obtain();
        p.kind = P_Z;
        p.color = shadowColor;
        p.x = dst.left + dst.width() * 0.66f;
        p.y = dst.top + dst.height() * 0.18f;
        p.vx = 16f + random.nextFloat() * 10f;
        p.vy = -26f;
        p.size = 22f + random.nextFloat() * 8f;
        p.life = p.maxLife = 3.0f;
        p.gravity = 0f;
        particles.add(p);
        trimParticles();
    }

    private Particle obtain() {
        return pool.isEmpty() ? new Particle() : pool.remove(pool.size() - 1);
    }

    private void trimParticles() {
        int max = lowFx() ? MAX_PARTICLES / 2 : MAX_PARTICLES;
        while (particles.size() > max) {
            pool.add(particles.remove(0));
        }
    }

    private static boolean lowFx() {
        return ScenePage.lowFx;
    }

    private boolean settledErrorFace(long now) {
        return def != null && "clawd".equals(def.id) && "error".equals(state)
                && now - stateSince >= CLAWD_ERROR_FACE_MS;
    }

    // ---- drawing ----------------------------------------------------------------------------

    /**
     * Draws into a canvas already scaled to the 800×480 virtual space.
     * Returns true when something fast is happening and the caller should keep drawing at full
     * frame rate; false means the slow idle loop is enough.
     */
    boolean draw(Canvas c, long now) {
        if (def == null || sprite == null) {
            return false;
        }
        float dt = lastFrame == 0L ? 0.016f : Math.min(0.064f, (now - lastFrame) / 1000f);
        lastFrame = now;

        // Clawd and Codex both type on a little laptop, so they share the gentle two-tap bob.
        boolean laptop = "clawd".equals(def.id) || "codex".equals(def.id);
        String idleSprite = settledErrorFace(now) ? def.spriteFor("idle") : null;
        Bitmap idle = idleSprite != null ? store.get(idleSprite) : null;
        String displayedSprite = idle != null ? idleSprite : sprite;
        Bitmap bmp = idle != null ? idle : store.get(sprite);
        Bitmap prev = prevSprite != null ? store.get(prevSprite) : null;
        float fade = prevSprite == null ? 1f : Motion.progress(now, changedAt, 0L, CROSSFADE_MS);
        if (fade >= 1f) {
            prevSprite = null;
        }
        Bitmap layout = bmp != null ? bmp : prev;
        if (layout == null) {
            return true;
        }
        fitInto(layout, dst);

        boolean fast = squash.step(dt) | hop.step(dt) | press.step(dt) | lean.step(dt) | dangle.step(dt);
        fast |= offX.step(dt) | held.step(dt);
        if (carrying) {
            fast |= offY.step(dt);
            fast = true;
        } else if (falling) {
            fallVy += 3200f * dt;
            offY.value += fallVy * dt;
            if (offY.value >= 0f) {
                offY.value = 0f;
                if (fallVy > 280f) {
                    squash.velocity += Motion.clamp(fallVy / 260f, 1f, 5f);
                    burst(lowFx() ? 2 : 4, P_STAR, 0.3f);
                    if (fallVy > 700f) {
                        sound(Sfx.LAND);
                        say(pick(LAND_LINES, random));
                    }
                    fallVy = -fallVy * 0.3f;
                } else {
                    falling = false;
                    fallVy = 0f;
                }
            }
            offY.target = offY.value;
            fast = true;
        }
        fast |= prevSprite != null;

        updateIdleLife(now);

        // Idle rhythm per state.
        float t = now / 1000f;
        float breathPeriod, breathAmp, swayDeg, swayPeriod, bob = 0f, droop = 0f;
        if (sleeping) {
            breathPeriod = 6.0f;
            breathAmp = 0.02f;
            swayDeg = 0.4f;
            swayPeriod = 9f;
            droop = 2.2f;
        } else if (petting) {
            breathPeriod = 1.6f;
            breathAmp = 0.016f;
            swayDeg = 3.2f;
            swayPeriod = 1.4f;
        } else if ("working".equals(state) && !ACT_TYPE.equals(activity)) {
            // The same sticker, a different way of working.
            if (ACT_READ.equals(activity)) {
                // Leaning in to read: no typing, a slow nod now and then.
                breathPeriod = 2.2f;
                breathAmp = 0.012f;
                swayDeg = 0.5f;
                swayPeriod = 4.0f;
                droop = 3.6f;
                float nod = ((now - stateSince) % 2600L) / 2600f;
                bob = nod < 0.18f ? -1.6f * (float) Math.sin(Math.PI * nod / 0.18f) : 0f;
                fast |= nod < 0.18f;
            } else if (ACT_RUN.equals(activity)) {
                // Waiting on a command: still, a small hop of anticipation every so often.
                breathPeriod = 1.8f;
                breathAmp = 0.012f;
                swayDeg = 0.4f;
                swayPeriod = 3.0f;
                float beat = ((now - stateSince) % 1700L) / 1700f;
                bob = beat < 0.22f ? 5.5f * (float) Math.sin(Math.PI * beat / 0.22f) : 0f;
                fast |= beat < 0.22f;
            } else if (ACT_WEB.equals(activity)) {
                // Looking this way and that.
                breathPeriod = 2.0f;
                breathAmp = 0.012f;
                swayDeg = 0.4f;
                swayPeriod = 3.0f;
                if (!carrying && !falling && !petting) {
                    lean.target = ((now - stateSince) / 1900L) % 2L == 0L ? 7f : -7f;
                    leanUntil = now + 2000L;
                }
            } else {
                // Thinking: leaning back, a slow sway.
                breathPeriod = 3.0f;
                breathAmp = 0.015f;
                swayDeg = 1.6f;
                swayPeriod = 5.0f;
                droop = -1.4f;
            }
        } else if ("working".equals(state)) {
            breathPeriod = 1.25f;
            breathAmp = 0.014f;
            swayDeg = 0.9f;
            swayPeriod = 2.5f;
            if (laptop) {
                // Tap twice, then pause. Keep the laptop nearly level.
                float beat = ((now - stateSince) % 2000L) / 220f;
                bob = beat < 2f ? 2.5f * (float) Math.sin(Math.PI * (beat % 1f)) : 0f;
                swayDeg = 0.35f;
                fast |= beat < 2f;
            } else {
                bob = (float) Math.abs(Math.sin(t * Math.PI / 0.62f)) * 5f;
            }
        } else if ("waiting".equals(state)) {
            breathPeriod = 2.3f;
            breathAmp = 0.014f;
            swayDeg = 1.8f;
            swayPeriod = 3.0f;
            if (now > nextAttentionHop && hop.atRest() && !carrying && !falling) {
                hop.velocity = 240f;
                nextAttentionHop = now + 3600L;
            }
        } else if ("done".equals(state)) {
            breathPeriod = 3.0f;
            breathAmp = 0.015f;
            swayDeg = 1.5f;
            swayPeriod = 3.8f;
        } else if ("error".equals(state)) {
            breathPeriod = 5.2f;
            breathAmp = 0.009f;
            swayDeg = 0.6f;
            swayPeriod = 6.5f;
            droop = -1.6f;
        } else {
            breathPeriod = 4.6f;
            breathAmp = 0.012f;
            swayDeg = 1.0f;
            swayPeriod = 6.2f;
        }
        float breath = (float) Math.sin(t * 2 * Math.PI / breathPeriod);
        // Peak speed of the head (the pivot is at the feet): breathing stretch plus the sway.
        float bodyH = dst.height();
        calmSpeed = (float) (breathAmp * bodyH * 2 * Math.PI / breathPeriod
                + Math.toRadians(Math.abs(swayDeg)) * bodyH * 2 * Math.PI / swayPeriod);
        float sq = squash.value + press.value;
        float sy = 1f + breathAmp * breath - sq;
        float sx = 1f - breathAmp * 0.55f * breath + sq * 0.7f;
        float k = held.value;
        // Hanging from the finger: stretched a little.
        sy += 0.05f * k;
        sx -= 0.03f * k;
        float rot = swayDeg * (float) Math.sin(t * 2 * Math.PI / swayPeriod) + droop + lean.value + dangle.value;
        if (shakeAt >= 0L) {
            float p = (now - shakeAt) / (float) SHAKE_MS;
            if (p >= 1f) {
                shakeAt = -1L;
            } else {
                rot += 7f * (1f - p) * (float) Math.sin(p * 34f);
                fast = true;
            }
        }
        float spin = 0f;
        if (spinAt >= 0L) {
            float p = Motion.progress(now, spinAt, 0L, SPIN_MS);
            if (p >= 1f) {
                spinAt = -1L;
            } else {
                spin = spinDir * 360f * Motion.easeInOutSine(p);
                fast = true;
            }
        }
        boolean dizzy = now < dizzyUntil;
        if (dizzy) {
            float dk = (dizzyUntil - now) / (float) DIZZY_MS;
            rot += 9f * dk * (float) Math.sin(t * 2 * Math.PI * 1.3f);
            fast = true;
        }
        float lift = Math.max(0f, hop.value) + bob;
        float ox = offX.value;
        float oy = offY.value;
        float ax = dst.centerX() + ox;
        float ay = dst.bottom;

        if (groundShadow) {
            float height = lift - oy;
            float sk = Motion.clamp(1f - height / 160f, 0.35f, 1f);
            fxPaint.setStyle(Paint.Style.FILL);
            fxPaint.setColor(Motion.withAlpha(shadowColor, 0.10f * sk));
            float sw = dst.width() * 0.30f * sk * sx;
            tmp.set(ax - sw, ay - 10f, ax + sw, ay + 6f);
            c.drawOval(tmp, fxPaint);
        }

        // Pivot at the feet normally, at the finger while held, blended so nothing jumps.
        float px = Motion.lerp(dst.centerX(), grabDx, k);
        float py = Motion.lerp(ay, grabDy, k);
        int save = c.save();
        c.translate(ox, oy - lift);
        c.rotate(rot, px, py);
        c.scale(sx, sy, px, py);
        if (spin != 0f) {
            // A spin turns around the body's middle, not the feet.
            c.rotate(spin, dst.centerX(), dst.centerY());
        }
        if (prev != null && prevSprite != null) {
            spritePaint.setAlpha(Math.round(255 * (1f - fade)));
            c.drawBitmap(prev, null, dst, spritePaint);
        }
        if (bmp != null) {
            spritePaint.setAlpha(Math.round(255 * fade));
            c.drawBitmap(bmp, null, dst, spritePaint);
            boolean eyesShut = sleeping || petting || now < squintUntil || dizzy;
            fast |= drawEyes(c, now, bmp, displayedSprite, eyesShut);
        }
        spritePaint.setAlpha(255);
        c.restoreToCount(save);

        if (dizzy) {
            drawDizzyStars(c, now, ax, dst.top + oy - lift + dst.height() * 0.08f);
        }
        if (petting && now >= nextPetHeart) {
            nextPetHeart = now + 320L;
            burst(1, P_HEART, 0f);
        }
        // Above the right shoulder, well inside the sticker's box (pages clip at their card edge).
        fast |= drawBadge(c, now, dst.right - dst.width() * 0.2f + ox,
                dst.top + oy - lift - dst.height() * 0.02f);
        fast |= drawParticles(c, dt);
        return fast;
    }

    /** Night sleep, idle quirks (stretch, lean, hop) when left alone for a while. */
    private void updateIdleLife(long now) {
        boolean calm = "idle".equals(state) || "done".equals(state);
        if (night && calm && !sleeping && !carrying && !petting && now - lastInteraction > SLEEP_AFTER_MS) {
            sleeping = true;
            nextZAt = now + 600L;
        }
        if (sleeping) {
            if (!night || !calm) {
                sleeping = false;
            } else if (now >= nextZAt) {
                nextZAt = now + 2400L;
                floatZ();
            }
            return;
        }
        if (now > leanUntil && lean.target != 0f) {
            lean.target = 0f;
        }
        if (!calm || carrying || falling || petting || now < nextQuirkAt) {
            return;
        }
        nextQuirkAt = now + 30000L + random.nextInt(40000);
        switch (random.nextInt(3)) {
            case 0: // stretch tall, then settle
                squash.velocity -= 1.8f;
                break;
            case 1: // look around
                lean.target = random.nextBoolean() ? 5f : -5f;
                leanUntil = now + 1400L;
                break;
            default: // little hop
                hop.velocity = 220f;
                break;
        }
    }

    private boolean drawEyes(Canvas c, long now, Bitmap bmp, String displayedSprite, boolean shut) {
        boolean fast = false;
        boolean closed = shut;
        if (!shut) {
            if (now >= nextBlinkAt && blinkAt == 0L) {
                blinkAt = now;
                doubleBlink = random.nextFloat() < 0.22f;
            }
            if (blinkAt != 0L) {
                fast = true;
                float p = (now - blinkAt) / (float) BLINK_MS;
                if (p >= 1f) {
                    if (doubleBlink) {
                        doubleBlink = false;
                        blinkAt = now + 70L;
                    } else {
                        blinkAt = 0L;
                        nextBlinkAt = now + 2400L + random.nextInt(3400);
                    }
                } else if (p >= 0f) {
                    closed = true;
                }
            }
        }
        if (!closed) {
            return fast;
        }
        List<Scene.BlinkPatch> patches = def.blink.get(displayedSprite);
        if (patches == null || patches.isEmpty()) {
            return fast;
        }
        // Hard swap: a dissolve between open and closed eyes reads as a ghosted double image.
        float scale = dst.width() / bmp.getWidth();
        for (Scene.BlinkPatch patch : patches) {
            Bitmap pb = store.get(patch.file);
            if (pb == null) {
                continue;
            }
            float x = dst.left + patch.x * scale;
            float y = dst.top + patch.y * scale;
            tmp.set(x, y, x + pb.getWidth() * scale, y + pb.getHeight() * scale);
            spritePaint.setAlpha(255);
            c.drawBitmap(pb, null, tmp, spritePaint);
        }
        return fast;
    }

    private void drawDizzyStars(Canvas c, long now, float cx, float cy) {
        float t = now / 1000f;
        float rx = dst.width() * 0.26f;
        for (int i = 0; i < 3; i++) {
            double a = t * 4.2 + i * 2 * Math.PI / 3;
            float x = cx + (float) Math.cos(a) * rx;
            float y = cy + (float) Math.sin(a) * rx * 0.28f;
            float depth = 0.75f + 0.25f * (float) Math.sin(a);
            fxPaint.setColor(i == 1 ? accent : 0xFFFFC53D);
            float s = 22f * depth;
            tmp.set(x - s / 2f, y - s / 2f, x + s / 2f, y + s / 2f);
            c.drawBitmap(starMask, null, tmp, fxPaint);
        }
    }

    private boolean drawParticles(Canvas c, float dt) {
        if (particles.isEmpty()) {
            return false;
        }
        boolean fast = false;
        for (int i = particles.size() - 1; i >= 0; i--) {
            Particle p = particles.get(i);
            p.life -= dt;
            if (p.life <= 0f) {
                pool.add(particles.remove(i));
                continue;
            }
            p.vy += p.gravity * dt;
            p.vx *= 0.985f;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            float age = 1f - p.life / p.maxLife;
            float alpha = age < 0.15f ? age / 0.15f : Motion.clamp(p.life / (p.maxLife * 0.5f), 0f, 1f);
            if (p.kind == P_Z) {
                fxPaint.setColor(Motion.withAlpha(p.color, alpha * 0.55f));
                fxPaint.setTextSize(p.size * (0.7f + 0.4f * age));
                c.drawText("Z", p.x + (float) Math.sin(age * 6f) * 6f, p.y, fxPaint);
                continue;
            }
            fast = true;
            float s = p.size * (age < 0.2f ? Motion.easeOutBack(age / 0.2f) : 1f);
            fxPaint.setColor(Motion.withAlpha(p.color, alpha));
            int save = c.save();
            c.translate(p.x, p.y);
            c.rotate(p.kind == P_HEART ? (float) Math.sin(age * 9f) * 12f : age * 220f);
            tmp.set(-s / 2f, -s / 2f, s / 2f, s / 2f);
            c.drawBitmap(p.kind == P_HEART ? heartMask : starMask, null, tmp, fxPaint);
            c.restoreToCount(save);
        }
        return fast;
    }

    /** Fits the sprite into {@link #bounds} like SVG "xMidYMid meet". */
    private void fitInto(Bitmap b, RectF out) {
        float bw = b.getWidth(), bh = b.getHeight();
        float s = Math.min(bounds.width() / bw, bounds.height() / bh);
        float w = bw * s, h = bh * s;
        float left = bounds.centerX() - w / 2f;
        float top = bounds.centerY() - h / 2f;
        out.set(left, top, left + w, top + h);
    }

    /** Where the sprite currently is (including a carry offset), for bubbles and hit areas. */
    RectF spriteRect() {
        shown.set(dst);
        shown.offset(offX.value, offY.value);
        return shown;
    }
}
