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
import java.util.Calendar;
import java.util.List;
import java.util.Random;

/**
 * 伙伴小屋: the buddy lives in a little room and every agent task is something happening in it.
 *
 * <ul>
 *   <li>正在干活 — the computer on the desk is on, its screen types out what the agent is doing;</li>
 *   <li>等你确认 — the doorbell rings, someone waits at the door holding a sign, the buddy turns
 *       to look; tap the door to see the question;</li>
 *   <li>出错了 — the screen goes red and smokes; tap it for the error;</li>
 *   <li>完成了 — a gift box sits on the floor; tap it to unwrap (confetti) — that is 收下;</li>
 *   <li>额度 — jars of water on the shelf; low ones blink;</li>
 *   <li>other jobs are sticky notes on the wall; the window and the light follow the time of
 *       day, and at night the desk lamp glows and the buddy sleeps.</li>
 * </ul>
 *
 * <p>Everything is drawn in code as a flat illustration. When the Mac has painted pictures
 * (made with an image model from the layout of this page) they replace the room and the props;
 * the live parts — screen text, clock hands, jar levels, the buddy — are always drawn here.
 * The still room is one GPU sprite; a frame is that blit plus a few small live things.
 */
final class RoomPage extends ScenePage implements Sprite.Painter, JobSheet.Host,
        CharacterActor.Listener {
    private static final float FLOOR = 340f;
    private static final RectF WINDOW = new RectF(200f, 52f, 360f, 212f);
    private static final RectF DOOR = new RectF(40f, 112f, 150f, 340f);
    private static final RectF DESK = new RectF(452f, 296f, 742f, 308f);
    private static final RectF MONITOR = new RectF(508f, 168f, 718f, 284f);
    private static final RectF SCREEN = new RectF(518f, 178f, 708f, 270f);
    private static final RectF SHELF = new RectF(560f, 112f, 770f, 120f);
    private static final RectF GIFT = new RectF(168f, 366f, 248f, 440f);
    private static final RectF VISITOR = new RectF(70f, 170f, 150f, 340f);
    private static final RectF ACTOR_BOX = new RectF(272f, 252f, 438f, 434f);
    private static final RectF PLANT = new RectF(748f, 250f, 796f, 400f);
    private static final RectF NOTES = new RectF(392f, 128f, 540f, 236f);
    private static final RectF CAPTION = new RectF(0f, 446f, 800f, 480f);
    private static final float CLOCK_X = 450f;
    private static final float CLOCK_Y = 74f;
    private static final float CLOCK_R = 30f;

    private static final int AMBER = 0xFFF5A524;
    private static final int RED = 0xFFF0524F;
    private static final int BLUE = 0xFF3A8DFF;
    private static final int GREEN = 0xFF2FBF71;
    private static final int INK = 0xFF2B2A33;

    /** Time-of-day skins: wall, wall shadow, floor, floor line, sky top, sky bottom. */
    private static final int[] DAY = {0xFFF6EADB, 0xFFEAD9C6, 0xFFDDB68C, 0xFFC99C6E, 0xFF8FCBF2, 0xFFD9F0FF};
    private static final int[] DUSK = {0xFFF1DCCB, 0xFFE2C6B3, 0xFFC99D7A, 0xFFB08463, 0xFF6F6AB8, 0xFFF7A77A};
    private static final int[] NIGHT = {0xFF2C3047, 0xFF242839, 0xFF3A3346, 0xFF2E2838, 0xFF0E1330, 0xFF27305A};

    private static final int SP_ROOM = 1;

    private final CharacterActor actor;
    private final Sprite room;
    private final JobSheet sheet;
    private final Confetti confetti = new Confetti();
    private final Random random = new Random();
    private final RectF r = new RectF();
    private final Path path = new Path();
    private final List<String> lines = new ArrayList<>();

    private int[] k = DAY;
    private int tod; // 0 day, 1 dusk, 2 night
    private Scene.Job top;
    private String lane = "seen";
    private final List<Scene.Job> notes = new ArrayList<>();
    private final RectF[] noteBox = {new RectF(), new RectF(), new RectF()};
    private String screenText = "";
    private long screenSince;
    private long giftOpenedAt = -1L;
    /** Newest finished-but-unseen job: its gift waits on the floor whatever else goes on. */
    private Scene.Job gift;
    private long doorBellAt;
    private long plantPokedAt = -1L;
    private boolean curtains;
    private String saying;
    private long sayAt = -1L;
    private long lastMinute = -1L;
    /** Optional painted art from the Mac ("" = none). */
    private String artRev = "";
    private final java.util.Set<String> art = new java.util.HashSet<>();

    RoomPage(Context context, AssetStore store) {
        super(context, store);
        actor = new CharacterActor(store);
        actor.setBounds(ACTOR_BOX);
        actor.setListener(this);
        room = new Sprite(this, "room", SP_ROOM, 0);
        sheet = new JobSheet(this, this);
        sheet.setColors(0xFF18202C, 0xFF8A95A6, 0xFFFFFFFF, 0xFFEEF1F6, AMBER);
    }

    // ---- data -------------------------------------------------------------------------------

    @Override
    int backgroundColor() {
        return k[0];
    }

    private int timeOfDay() {
        if (scene == null) {
            return 0;
        }
        if (scene.isNight(SystemClock.elapsedRealtime())) {
            return 2;
        }
        int h = scene.localHour(SystemClock.elapsedRealtime());
        if (h >= 19 || h < 6) {
            return 2;
        }
        return h >= 17 || h < 8 ? 1 : 0;
    }

    @Override
    void onBind(Scene s, boolean animate) {
        tod = timeOfDay();
        k = tod == 2 ? NIGHT : tod == 1 ? DUSK : DAY;
        artRev = s.roomRev == null ? "" : s.roomRev;
        art.clear();
        art.addAll(s.roomArt);

        List<Scene.Job> ordered = FlapPage.ordered(s.jobs);
        Scene.Job prevTop = top;
        String prevLane = lane;
        top = ordered.isEmpty() ? null : ordered.get(0);
        lane = top == null ? "seen" : top.lane;
        Scene.Job prevGift = gift;
        gift = null;
        for (Scene.Job j : ordered) {
            if ("fresh".equals(j.lane) && (gift == null || j.upd > gift.upd)) {
                gift = j;
            }
        }
        notes.clear();
        for (int i = 1; i < ordered.size() && notes.size() < 3; i++) {
            Scene.Job j = ordered.get(i);
            if (!"seen".equals(j.lane) && j != gift) {
                notes.add(j);
            }
        }
        for (int i = 0; i < 3; i++) {
            float x = NOTES.left + i * 52f;
            float y = NOTES.top + (i % 2) * 22f;
            noteBox[i].set(x, y, x + 46f, y + 46f);
        }

        String text;
        switch (lane) {
            case "run":
                text = top.act != null && !top.act.trim().isEmpty() ? top.act.trim() : top.headline();
                break;
            case "fail":
                text = top.headline();
                break;
            default:
                text = "";
        }
        if (!text.equals(screenText)) {
            screenText = text;
            screenSince = animate ? SystemClock.uptimeMillis() : 0L;
        }
        boolean changed = prevTop == null || top == null || !prevTop.id.equals(top.id) || !prevLane.equals(lane);
        if (changed && animate && isActivePage()) {
            if ("wait".equals(lane)) {
                doorBellAt = SystemClock.uptimeMillis();
                sfx(Sfx.WAKE, 1.3f);
                actor.glance(DOOR.centerX(), DOOR.centerY());
                onActorSay("有人敲门！");
            } else if ("fail".equals(lane)) {
                sfx(Sfx.DIZZY, 1f);
                onActorSay("哎呀，冒烟了！");
            }
        }
        if (gift != null && (prevGift == null || !prevGift.id.equals(gift.id) || prevGift.upd != gift.upd)
                && animate && isActivePage() && giftOpenedAt < 0L) {
            sfx(Sfx.POP, 1.1f);
            onActorSay("有礼物到啦～");
        }

        Scene.CharacterDef def = s.characters.get(s.buddy);
        if (def == null) {
            def = s.characters.get("lulu");
        }
        String state;
        switch (lane) {
            case "wait":
                state = "waiting";
                break;
            case "fail":
                state = "error";
                break;
            case "run":
                state = "working";
                break;
            case "fresh":
                state = "done";
                break;
            default:
                state = "idle";
        }
        actor.setColors(AMBER, INK);
        actor.setCharacter(def, state, animate);
        actor.setNight(tod == 2 && drowsy(SystemClock.uptimeMillis()));
        sheet.rebind(s);
        invalidate();
    }

    @Override
    void onEnter() {
        super.onEnter();
        actor.entrance();
    }

    // ---- drawing ----------------------------------------------------------------------------

    @Override
    long idleFrameMs() {
        // A calm 12 fps while the screen types, 8 fps in a quiet room, 15 when something needs you.
        if ("wait".equals(lane) || "fail".equals(lane)) {
            return 66L; // the sign sways, smoke rises
        }
        return "run".equals(lane) ? 84L : 125L;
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
                onBind(scene, true); // time of day, "等了…"
            }
        }
        room.draw(c, FULL, roomKey(), 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
        boolean fast = false;
        drawClock(c);
        drawScreen(c, now);
        fast |= drawDoor(c, now);
        fast |= drawGift(c, now);
        drawJars(c, now, true);
        drawPlantLive(c, now);
        // The buddy's idle motion is fine at the page's calm 15 fps; full speed only while it is
        // being touched, carried or has just been (reactions, landing).
        boolean actorFast = actor.draw(c, now);
        fast |= actorFast && (actor.isCarrying() || now - ScenePage.lastTouchAt < 2500L);
        drawBubble(c, now);
        drawCaption(c);
        fast |= confetti.draw(c, now);
        fast |= sheet.draw(c, now);
        return fast;
    }

    private static final RectF FULL = new RectF(0f, 0f, W, H);

    private long roomKey() {
        long h = Sprite.mix(tod, artRev);
        h = Sprite.mix(h, curtains ? 1f : 0f);
        for (Scene.Job j : notes) {
            h = Sprite.mix(h, j.id + j.lane);
        }
        h = Sprite.mix(h, (float) notes.size());
        for (Scene.Quota q : scene.quotas) {
            h = Sprite.mix(h, q.name);
            h = Sprite.mix(h, Math.round(jarPct(q)));
        }
        h = Sprite.mix(h, art.size());
        h = Sprite.mix(h, store.get(artName(bgName())) != null ? 1f : 0f);
        return h;
    }

    private String bgName() {
        return tod == 2 ? "room_night" : tod == 1 ? "room_dusk" : "room_day";
    }

    private String artName(String name) {
        return art.contains(name) ? "room/" + artRev + "/" + name + ".png" : null;
    }

    private Bitmap artBitmap(String name) {
        String n = artName(name);
        return n == null ? null : store.get(n);
    }

    @Override
    public void paint(Canvas c, int id) {
        Bitmap bg = artBitmap(bgName());
        if (bg != null) {
            r.set(0f, 0f, W, H);
            c.drawBitmap(bg, null, r, fill);
            paintClockFace(c);
        } else {
            paintRoom(c);
        }
        if (tod == 2) {
            drawLampGlow(c);
        }
        paintShelf(c);
        drawJars(c, 0L, false);
        paintNotes(c);
        if (curtains) {
            paintCurtains(c);
        }
    }

    /** The flat illustrated room: wall, floor, window, door, desk, monitor, rug, plant. */
    private void paintRoom(Canvas c) {
        c.drawColor(k[0]);
        // Wall: a soft shade toward the corners; floor boards.
        fill.setShader(new LinearGradient(0f, 0f, 0f, FLOOR, k[0], k[1], Shader.TileMode.CLAMP));
        c.drawRect(0f, 0f, W, FLOOR, fill);
        fill.setShader(null);
        fill.setColor(k[2]);
        c.drawRect(0f, FLOOR, W, H, fill);
        fill.setColor(k[3]);
        for (int i = 0; i < 4; i++) {
            float y = FLOOR + 30f + i * 30f;
            c.drawRect(0f, y, W, y + 1.5f, fill);
        }
        fill.setColor(Motion.mix(k[1], 0xFF000000, 0.12f));
        c.drawRect(0f, FLOOR - 8f, W, FLOOR, fill); // skirting board

        // Window with the sky of the hour.
        fill.setColor(0xFFFFFFFF);
        r.set(WINDOW);
        r.inset(-8f, -8f);
        c.drawRoundRect(r, 10f, 10f, fill);
        fill.setShader(new LinearGradient(0f, WINDOW.top, 0f, WINDOW.bottom, k[4], k[5], Shader.TileMode.CLAMP));
        c.drawRect(WINDOW, fill);
        fill.setShader(null);
        if (tod == 2) {
            fill.setColor(0xFFF4F1DE);
            c.drawCircle(WINDOW.right - 40f, WINDOW.top + 38f, 15f, fill);
            fill.setColor(k[4]);
            c.drawCircle(WINDOW.right - 33f, WINDOW.top + 33f, 13f, fill);
            fill.setColor(0xCCFFFFFF);
            float[][] stars = {{226, 80}, {262, 118}, {300, 70}, {236, 160}, {330, 150}, {280, 186}};
            for (float[] st : stars) {
                c.drawCircle(st[0], st[1], 1.6f, fill);
            }
        } else {
            fill.setColor(tod == 1 ? 0xFFFFC37A : 0xFFFFE17A);
            c.drawCircle(WINDOW.left + 48f, WINDOW.top + (tod == 1 ? 110f : 46f), 18f, fill);
            fill.setColor(0xE6FFFFFF);
            cloud(c, WINDOW.left + 104f, WINDOW.top + 64f, 1f);
            cloud(c, WINDOW.left + 58f, WINDOW.top + 128f, 0.75f);
        }
        fill.setColor(0xFFFFFFFF);
        c.drawRect(WINDOW.centerX() - 3f, WINDOW.top, WINDOW.centerX() + 3f, WINDOW.bottom, fill);
        c.drawRect(WINDOW.left, WINDOW.centerY() - 3f, WINDOW.right, WINDOW.centerY() + 3f, fill);
        fill.setColor(Motion.mix(k[1], 0xFF000000, 0.08f));
        r.set(WINDOW.left - 16f, WINDOW.bottom + 6f, WINDOW.right + 16f, WINDOW.bottom + 14f);
        c.drawRoundRect(r, 4f, 4f, fill); // sill

        // Door (the closed leaf; an open door is drawn live).
        fill.setColor(0xFFB9825A);
        r.set(DOOR);
        r.inset(-6f, -6f);
        r.bottom = DOOR.bottom;
        c.drawRoundRect(r, 8f, 8f, fill);
        fill.setColor(0xFFD69C6E);
        c.drawRect(DOOR, fill);
        fill.setColor(0xFFC58A5E);
        r.set(DOOR.left + 14f, DOOR.top + 16f, DOOR.right - 14f, DOOR.top + 96f);
        c.drawRoundRect(r, 6f, 6f, fill);
        r.set(DOOR.left + 14f, DOOR.top + 116f, DOOR.right - 14f, DOOR.bottom - 18f);
        c.drawRoundRect(r, 6f, 6f, fill);
        fill.setColor(0xFFF2C14E);
        c.drawCircle(DOOR.right - 18f, DOOR.top + 112f, 5f, fill);
        // Doorbell
        fill.setColor(0xFFFFFFFF);
        c.drawCircle(DOOR.right + 22f, DOOR.top + 30f, 9f, fill);
        fill.setColor(0xFFF2C14E);
        c.drawCircle(DOOR.right + 22f, DOOR.top + 30f, 4.5f, fill);

        // Rug under the buddy.
        fill.setColor(tod == 2 ? 0xFF4A3F63 : 0xFFE8A6A1);
        r.set(ACTOR_BOX.left - 10f, 404f, ACTOR_BOX.right + 10f, 446f);
        c.drawOval(r, fill);
        fill.setColor(tod == 2 ? 0xFF56497A : 0xFFF2BDB8);
        r.inset(16f, 7f);
        c.drawOval(r, fill);

        // Desk
        fill.setColor(0xFF8A5A3C);
        c.drawRect(DESK.left + 14f, DESK.bottom, DESK.left + 24f, 402f, fill);
        c.drawRect(DESK.right - 24f, DESK.bottom, DESK.right - 14f, 402f, fill);
        fill.setColor(0xFFA66E4A);
        c.drawRoundRect(DESK, 5f, 5f, fill);
        fill.setColor(0xFF946140);
        r.set(DESK.right - 96f, DESK.bottom, DESK.right - 28f, DESK.bottom + 40f);
        c.drawRoundRect(r, 4f, 4f, fill); // drawer
        // Monitor
        fill.setColor(0xFF3C3F4A);
        c.drawRect(MONITOR.centerX() - 8f, MONITOR.bottom, MONITOR.centerX() + 8f, DESK.top, fill);
        r.set(MONITOR.centerX() - 34f, DESK.top - 5f, MONITOR.centerX() + 34f, DESK.top);
        c.drawRoundRect(r, 3f, 3f, fill);
        fill.setColor(0xFF2A2D36);
        c.drawRoundRect(MONITOR, 10f, 10f, fill);
        // Keyboard + mug
        fill.setColor(0xFFE9E6EF);
        r.set(MONITOR.centerX() - 56f, DESK.top - 7f, MONITOR.centerX() + 30f, DESK.top - 1f);
        c.drawRoundRect(r, 2f, 2f, fill);
        fill.setColor(0xFFFFFFFF);
        r.set(DESK.left + 12f, DESK.top - 26f, DESK.left + 34f, DESK.top);
        c.drawRoundRect(r, 4f, 4f, fill);
        // Desk lamp (glows at night, live)
        fill.setColor(0xFF4C7DD9);
        c.drawRect(DESK.right - 22f, DESK.top - 52f, DESK.right - 18f, DESK.top, fill);
        path.reset();
        path.moveTo(DESK.right - 40f, DESK.top - 48f);
        path.lineTo(DESK.right - 4f, DESK.top - 48f);
        path.lineTo(DESK.right - 12f, DESK.top - 66f);
        path.lineTo(DESK.right - 32f, DESK.top - 66f);
        path.close();
        c.drawPath(path, fill);

        // Plant in a pot
        paintPlant(c, 0f);
        paintClockFace(c);
    }

    /** Wall clock face (hands are live); drawn over painted art too, so it always lines up. */
    private void paintClockFace(Canvas c) {
        fill.setColor(0xFFFFFFFF);
        c.drawCircle(CLOCK_X, CLOCK_Y, CLOCK_R + 4f, fill);
        stroke.setStrokeWidth(3f);
        stroke.setColor(0xFF4A4458);
        c.drawCircle(CLOCK_X, CLOCK_Y, CLOCK_R + 4f, stroke);
        fill.setColor(0xFF9A93A8);
        for (int i = 0; i < 12; i++) {
            double a = Math.PI * 2 * i / 12;
            c.drawCircle(CLOCK_X + (float) Math.sin(a) * (CLOCK_R - 5f), CLOCK_Y - (float) Math.cos(a) * (CLOCK_R - 5f),
                    i % 3 == 0 ? 2.4f : 1.3f, fill);
        }
    }

    private void cloud(Canvas c, float x, float y, float s) {
        c.drawCircle(x, y, 14f * s, fill);
        c.drawCircle(x + 16f * s, y - 6f * s, 16f * s, fill);
        c.drawCircle(x + 32f * s, y, 12f * s, fill);
        r.set(x - 6f * s, y, x + 40f * s, y + 10f * s);
        c.drawRoundRect(r, 5f * s, 5f * s, fill);
    }

    private void paintPlant(Canvas c, float sway) {
        float bx = PLANT.centerX();
        float by = PLANT.bottom - 40f;
        fill.setColor(0xFF4FA36A);
        int[] col = {0xFF3E8E58, 0xFF5DB87A, 0xFF4FA36A};
        for (int i = 0; i < 5; i++) {
            float ang = -60f + i * 30f + sway * (i - 2) * 0.5f;
            c.save();
            c.rotate(ang, bx, by);
            fill.setColor(col[i % 3]);
            r.set(bx - 9f, by - 92f + Math.abs(i - 2) * 14f, bx + 9f, by);
            c.drawOval(r, fill);
            c.restore();
        }
        fill.setColor(0xFFD2775A);
        path.reset();
        path.moveTo(bx - 22f, by - 4f);
        path.lineTo(bx + 22f, by - 4f);
        path.lineTo(bx + 16f, PLANT.bottom);
        path.lineTo(bx - 16f, PLANT.bottom);
        path.close();
        c.drawPath(path, fill);
    }

    private void paintShelf(Canvas c) {
        fill.setColor(0xFFA66E4A);
        c.drawRoundRect(SHELF, 3f, 3f, fill);
        fill.setColor(0xFF8A5A3C);
        c.drawRect(SHELF.left + 20f, SHELF.bottom, SHELF.left + 26f, SHELF.bottom + 14f, fill);
        c.drawRect(SHELF.right - 26f, SHELF.bottom, SHELF.right - 20f, SHELF.bottom + 14f, fill);
        int n = Math.min(3, scene.quotas.size());
        setText(11f, MEDIUM, tod == 2 ? 0xFFB9B4C9 : 0xFF6E6576);
        for (int i = 0; i < n; i++) {
            drawTextCentered(c, scene.quotas.get(i).name, jarX(i), SHELF.bottom + 30f, 64f);
        }
        if (n == 0) {
            drawTextCentered(c, "额度罐子是空的", SHELF.centerX(), SHELF.top - 20f, 180f);
        }
    }

    private float jarX(int i) {
        return SHELF.left + 40f + i * 66f;
    }

    private void paintNotes(Canvas c) {
        for (int i = 0; i < notes.size(); i++) {
            Scene.Job j = notes.get(i);
            RectF b = noteBox[i];
            int col = laneColor(j.lane);
            c.save();
            c.rotate(i % 2 == 0 ? -5f : 4f, b.centerX(), b.centerY());
            fill.setColor(Motion.mix(col, 0xFFFFFFFF, 0.62f));
            c.drawRect(b, fill);
            fill.setColor(Motion.withAlpha(0xFF000000, 0.08f));
            c.drawRect(b.left, b.bottom - 6f, b.right, b.bottom, fill);
            fill.setColor(RED);
            c.drawCircle(b.centerX(), b.top + 4f, 3.5f, fill);
            setText(11f, BOLD, INK);
            String a = j.agent == null ? "" : j.agent;
            drawTextCentered(c, a.length() > 6 ? a.substring(0, 6) : a, b.centerX(), b.top + 24f, 42f);
            setText(10f, MEDIUM, Motion.mix(col, 0xFF000000, 0.35f));
            drawTextCentered(c, laneWord(j.lane), b.centerX(), b.top + 38f, 42f);
            c.restore();
        }
    }

    private void paintCurtains(Canvas c) {
        fill.setColor(tod == 2 ? 0xFF6D5A8E : 0xFFE58F84);
        r.set(WINDOW.left - 12f, WINDOW.top - 14f, WINDOW.centerX() + 2f, WINDOW.bottom + 10f);
        c.drawRoundRect(r, 8f, 8f, fill);
        r.set(WINDOW.centerX() - 2f, WINDOW.top - 14f, WINDOW.right + 12f, WINDOW.bottom + 10f);
        c.drawRoundRect(r, 8f, 8f, fill);
        fill.setColor(Motion.withAlpha(0xFF000000, 0.1f));
        for (int i = 1; i < 6; i++) {
            float x = WINDOW.left - 12f + i * 30f;
            c.drawRect(x, WINDOW.top - 14f, x + 3f, WINDOW.bottom + 10f, fill);
        }
    }

    // ---- live bits ----------------------------------------------------------------------------

    private void drawClock(Canvas c) {
        Calendar cal = Calendar.getInstance();
        cal.setTimeInMillis(scene.nowSec(SystemClock.elapsedRealtime()) * 1000L);
        float m = cal.get(Calendar.MINUTE);
        float h = cal.get(Calendar.HOUR) + m / 60f;
        stroke.setColor(0xFF2B2A33);
        stroke.setStrokeWidth(3.5f);
        double ah = Math.PI * 2 * h / 12;
        c.drawLine(CLOCK_X, CLOCK_Y, CLOCK_X + (float) Math.sin(ah) * 15f, CLOCK_Y - (float) Math.cos(ah) * 15f, stroke);
        stroke.setStrokeWidth(2.5f);
        double am = Math.PI * 2 * m / 60;
        c.drawLine(CLOCK_X, CLOCK_Y, CLOCK_X + (float) Math.sin(am) * 23f, CLOCK_Y - (float) Math.cos(am) * 23f, stroke);
        fill.setColor(RED);
        c.drawCircle(CLOCK_X, CLOCK_Y, 3f, fill);
    }

    /** The computer screen: typing what the agent does, red with smoke on failure, asleep otherwise. */
    private void drawScreen(Canvas c, long now) {
        boolean fail = "fail".equals(lane);
        boolean run = "run".equals(lane);
        int bg = fail ? 0xFF5A1E24 : run ? 0xFF14233A : tod == 2 ? 0xFF101218 : 0xFF1B1E26;
        fill.setColor(bg);
        c.drawRoundRect(SCREEN, 4f, 4f, fill);
        if (run) {
            setText(11f, MEDIUM, 0xFF7FB2FF);
            c.drawText(fit(top.agent + " · " + (top.ws == null ? "" : top.ws), SCREEN.width() - 20f), SCREEN.left + 10f, SCREEN.top + 18f, text);
            long t = screenSince == 0L ? Long.MAX_VALUE : now - screenSince;
            int chars = (int) Math.min(screenText.length(), Math.max(0L, t / 45L));
            setText(13f, MONO_FACE, 0xFFE6EDF5);
            lines.clear();
            wrapWords(text, screenText.substring(0, chars), SCREEN.width() - 20f, 3, lines);
            float y = SCREEN.top + 40f;
            String last = "";
            for (String l : lines) {
                c.drawText(l, SCREEN.left + 10f, y, text);
                last = l;
                y += 17f;
            }
            if ((now / 500L) % 2L == 0L) {
                float cx = SCREEN.left + 10f + text.measureText(last);
                fill.setColor(0xFF7FB2FF);
                c.drawRect(cx + 2f, y - 17f - 11f, cx + 9f, y - 17f + 2f, fill);
            }
            if (top.stepTotal > 0) {
                float p = Math.min(1f, top.stepDone / (float) top.stepTotal);
                fill.setColor(0xFF2A3B57);
                c.drawRect(SCREEN.left + 10f, SCREEN.bottom - 10f, SCREEN.right - 10f, SCREEN.bottom - 6f, fill);
                fill.setColor(BLUE);
                c.drawRect(SCREEN.left + 10f, SCREEN.bottom - 10f, SCREEN.left + 10f + (SCREEN.width() - 20f) * p, SCREEN.bottom - 6f, fill);
            }
        } else if (fail) {
            setText(34f, BOLD, 0xFFFF8A8F);
            drawTextCentered(c, "!", SCREEN.centerX(), SCREEN.top + 44f, 40f);
            setText(12f, MEDIUM, 0xFFFFD6D8);
            drawTextCentered(c, fit(screenText, SCREEN.width() - 20f), SCREEN.centerX(), SCREEN.top + 70f, SCREEN.width() - 20f);
            // Smoke puffs rising from the monitor.
            for (int i = 0; i < 3; i++) {
                float p = ((now + i * 700L) % 2100L) / 2100f;
                float x = MONITOR.right - 30f - i * 22f + (float) Math.sin(p * 6f + i) * 6f;
                float y = MONITOR.top - 6f - p * 70f;
                fill.setColor(Motion.withAlpha(0xFF9AA0AC, 0.55f * (1f - p)));
                c.drawCircle(x, y, 8f + p * 12f, fill);
            }
        } else {
            setText(12f, MEDIUM, 0xFF4A5060);
            drawTextCentered(c, "wait".equals(lane) ? "去门口看看" : "fresh".equals(lane) ? "活儿干完啦" : "zZ", SCREEN.centerX(), SCREEN.centerY() + 4f, SCREEN.width());
        }
    }

    /** Waiting: the door opens, a visitor holds a sign, the bell wiggles. */
    private boolean drawDoor(Canvas c, long now) {
        if (!"wait".equals(lane)) {
            return false;
        }
        // Open door: the dark doorway and the leaf swung toward us.
        fill.setColor(tod == 2 ? 0xFF14161F : 0xFF3A3040);
        c.drawRect(DOOR, fill);
        Bitmap v = artBitmap("visitor");
        float bob = (float) Math.sin(now / 380.0) * 2f;
        if (v != null) {
            r.set(VISITOR);
            r.offset(0f, bob);
            c.drawBitmap(v, null, r, fill);
        } else {
            // A friendly courier: body, head, cap, and a sign.
            float cx = VISITOR.centerX() - 8f;
            fill.setColor(0xFF4C7DD9);
            r.set(cx - 26f, 252f + bob, cx + 26f, 340f);
            c.drawRoundRect(r, 18f, 18f, fill);
            fill.setColor(0xFFF2C7A5);
            c.drawCircle(cx, 228f + bob, 20f, fill);
            fill.setColor(0xFFF5A524);
            r.set(cx - 22f, 206f + bob, cx + 22f, 222f + bob);
            c.drawRoundRect(r, 8f, 8f, fill);
            fill.setColor(0xFF2B2A33);
            c.drawCircle(cx - 7f, 230f + bob, 2.2f, fill);
            c.drawCircle(cx + 7f, 230f + bob, 2.2f, fill);
        }
        // The sign
        c.save();
        c.rotate((float) Math.sin(now / 520.0) * 4f, VISITOR.centerX() + 20f, 270f);
        fill.setColor(0xFFFFFFFF);
        r.set(VISITOR.centerX() - 10f, 256f + bob, VISITOR.centerX() + 62f, 296f + bob);
        c.drawRoundRect(r, 6f, 6f, fill);
        stroke.setStrokeWidth(2f);
        stroke.setColor(AMBER);
        c.drawRoundRect(r, 6f, 6f, stroke);
        setText(15f, BOLD, 0xFFB06A00);
        drawTextCentered(c, "请确认", r.centerX(), r.centerY() + 5f, 70f);
        c.restore();
        // Door leaf, swung open
        fill.setColor(0xFFD69C6E);
        path.reset();
        path.moveTo(DOOR.left, DOOR.top);
        path.lineTo(DOOR.left - 30f, DOOR.top + 14f);
        path.lineTo(DOOR.left - 30f, DOOR.bottom + 10f);
        path.lineTo(DOOR.left, DOOR.bottom);
        path.close();
        c.drawPath(path, fill);
        // Bell wiggle and rings
        float since = (now - doorBellAt) % 4000L / 1000f;
        float wig = since < 0.8f ? (float) Math.sin(since * 40f) * (1f - since / 0.8f) * 18f : 0f;
        c.save();
        c.rotate(wig, DOOR.right + 22f, DOOR.top + 22f);
        fill.setColor(AMBER);
        c.drawCircle(DOOR.right + 22f, DOOR.top + 30f, 9f, fill);
        c.restore();
        if (since < 1.2f) {
            stroke.setStrokeWidth(2f);
            for (int i = 0; i < 2; i++) {
                float p = Motion.clamp(since / 1.2f - i * 0.25f, 0f, 1f);
                stroke.setColor(Motion.withAlpha(AMBER, 0.8f * (1f - p)));
                c.drawCircle(DOOR.right + 22f, DOOR.top + 30f, 12f + p * 22f, stroke);
            }
        }
        return since < 1.2f;
    }

    /** Done: a gift on the floor (bounces now and then); unwrapped when tapped. */
    private boolean drawGift(Canvas c, long now) {
        if (gift == null && giftOpenedAt < 0L) {
            return false;
        }
        boolean open = giftOpenedAt >= 0L;
        float t = open ? (now - giftOpenedAt) / 1000f : 0f;
        Bitmap img = artBitmap(open ? "gift_open" : "gift_closed");
        float hop = 0f;
        if (!open) {
            float p = (now % 3200L) / 3200f;
            hop = p < 0.12f ? (float) Math.sin(p / 0.12f * Math.PI) * 10f : 0f;
        }
        if (img != null) {
            r.set(GIFT);
            r.offset(0f, -hop);
            c.drawBitmap(img, null, r, fill);
        } else {
            float gx = GIFT.left, gy = GIFT.top + 18f - hop;
            fill.setColor(0xFFE85D75);
            r.set(gx + 6f, gy + 12f, GIFT.right - 6f, GIFT.bottom - hop);
            c.drawRoundRect(r, 6f, 6f, fill);
            fill.setColor(0xFFFFD166);
            c.drawRect(GIFT.centerX() - 6f, gy + 12f, GIFT.centerX() + 6f, GIFT.bottom - hop, fill);
            // Lid: flies up and spins when opened.
            c.save();
            if (open) {
                float k2 = Math.min(1f, t / 0.5f);
                c.translate(18f * k2, -46f * k2 + 60f * Math.max(0f, t - 0.5f) * Math.max(0f, t - 0.5f));
                c.rotate(30f * k2, GIFT.centerX(), gy + 6f);
            }
            fill.setColor(0xFFF07489);
            r.set(gx, gy, GIFT.right, gy + 16f);
            c.drawRoundRect(r, 5f, 5f, fill);
            fill.setColor(0xFFFFD166);
            c.drawRect(GIFT.centerX() - 6f, gy, GIFT.centerX() + 6f, gy + 16f, fill);
            c.drawCircle(GIFT.centerX() - 10f, gy - 4f, 8f, fill);
            c.drawCircle(GIFT.centerX() + 10f, gy - 4f, 8f, fill);
            c.restore();
        }
        if (open && t > 1.6f) {
            giftOpenedAt = -1L;
            gift = null; // until the Mac confirms
        }
        return open || hop > 0f;
    }

    private static float jarPct(Scene.Quota q) {
        Scene.Window w = q.primary != null ? q.primary : q.secondary;
        return w == null ? 0f : Math.max(0f, Math.min(100f, w.pct));
    }

    /**
     * Quota jars. Still jars are part of the room sprite ({@code live} false); only a nearly
     * empty one, which blinks, is drawn every frame ({@code live} true).
     */
    private void drawJars(Canvas c, long now, boolean live) {
        int n = Math.min(3, scene.quotas.size());
        for (int i = 0; i < n; i++) {
            Scene.Quota q = scene.quotas.get(i);
            float pct = jarPct(q);
            if (live != (pct <= 10f)) {
                continue;
            }
            float x = jarX(i);
            r.set(x - 20f, SHELF.top - 56f, x + 20f, SHELF.top);
            int col = pct <= 10f ? RED : pct <= 30f ? AMBER : 0xFF5BB8E8;
            float blink = pct <= 10f ? 0.5f + 0.5f * Motion.heartbeat(now, 1600L) : 1f;
            // Glass
            fill.setColor(Motion.withAlpha(0xFFFFFFFF, tod == 2 ? 0.18f : 0.55f));
            c.drawRoundRect(r, 9f, 9f, fill);
            // Water
            float top = r.bottom - 4f - (r.height() - 12f) * pct / 100f;
            fill.setColor(Motion.withAlpha(col, 0.85f * blink));
            c.save();
            c.clipRect(r.left + 3f, top, r.right - 3f, r.bottom - 3f);
            c.drawRoundRect(r.left + 3f, r.top, r.right - 3f, r.bottom - 3f, 7f, 7f, fill);
            c.restore();
            stroke.setStrokeWidth(2f);
            stroke.setColor(tod == 2 ? 0xFF8F8AA6 : 0xFF9C8F86);
            c.drawRoundRect(r, 9f, 9f, stroke);
            fill.setColor(0xFFC58A5E);
            c.drawRect(r.left + 4f, r.top - 6f, r.right - 4f, r.top + 2f, fill); // lid
            setText(11f, BOLD, tod == 2 ? 0xFFEDEAF6 : INK);
            drawTextCentered(c, Math.round(pct) + "%", x, r.top + 24f, 40f);
        }
    }

    private void drawPlantLive(Canvas c, long now) {
        if (plantPokedAt < 0L) {
            return;
        }
        float t = (now - plantPokedAt) / 1000f;
        if (t > 1.4f) {
            plantPokedAt = -1L;
            return;
        }
        // Redraw the plant swaying over the still one.
        fill.setColor(k[0]);
        c.drawRect(PLANT.left - 30f, PLANT.top - 30f, W, FLOOR - 8f, fill);
        paintPlant(c, (float) Math.sin(t * 14f) * 14f * (1f - t / 1.4f));
    }

    private void drawLampGlow(Canvas c) {
        float cx = DESK.right - 22f;
        float cy = DESK.top - 46f;
        fill.setShader(new android.graphics.RadialGradient(cx, cy + 40f, 120f,
                0x55FFD98A, 0x00FFD98A, Shader.TileMode.CLAMP));
        c.drawCircle(cx, cy + 40f, 120f, fill);
        fill.setShader(null);
    }

    private void drawCaption(Canvas c) {
        String s;
        switch (lane) {
            case "wait":
                s = top.agent + " 在门口等你确认 · 点门看看";
                break;
            case "fail":
                s = top.agent + " 的电脑冒烟了 · 点屏幕看看";
                break;
            case "run":
                s = top.agent + " 正在干活" + (gift != null ? " · 地上有份礼物，点开收下" : "");
                break;
            case "fresh":
                s = top.agent + " 送来一份礼物 · 点开就是收下";
                break;
            case "seen":
                s = gift != null ? gift.agent + " 送来一份礼物 · 点开就是收下"
                        : scene.offline ? "没连上电脑 · 先在小屋里陪你" : "小屋里很安静";
                break;
            default:
                s = scene.offline ? "没连上电脑 · 先在小屋里陪你" : "小屋里很安静";
        }
        setText(15f, BOLD, tod == 2 ? 0xFFEDEAF6 : 0xFF4A3B33);
        drawTextCentered(c, s, 560f, 470f, 460f);
    }

    private void drawBubble(Canvas c, long now) {
        if (saying == null || sayAt < 0L) {
            return;
        }
        float t = (now - sayAt) / 1000f;
        if (t > 2.6f) {
            saying = null;
            return;
        }
        float a = t < 0.2f ? t / 0.2f : t > 2.2f ? (2.6f - t) / 0.4f : 1f;
        RectF sr = actor.spriteRect();
        setText(15f, BOLD, Motion.withAlpha(INK, a));
        float w = text.measureText(saying) + 28f;
        r.set(sr.centerX() - w / 2f, sr.top - 30f, sr.centerX() + w / 2f, sr.top + 4f);
        fill.setColor(Motion.withAlpha(0xFFFFFFFF, a));
        c.drawRoundRect(r, 17f, 17f, fill);
        drawTextCentered(c, saying, r.centerX(), r.centerY() + 5f, w);
    }

    private static final android.graphics.Typeface MONO_FACE = android.graphics.Typeface.MONOSPACE;

    private static int laneColor(String l) {
        switch (l) {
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

    private static String laneWord(String l) {
        switch (l) {
            case "wait":
                return "等你";
            case "fail":
                return "出错";
            case "run":
                return "干活中";
            case "fresh":
                return "完成";
            default:
                return "";
        }
    }

    // ---- touch ------------------------------------------------------------------------------

    @Override
    void onPress(float vx, float vy) {
        if (sheet.press(vx, vy)) {
            invalidate();
            return;
        }
        if (actor.hitTest(vx, vy)) {
            actor.touchPress(vx, vy);
        }
        invalidate();
    }

    @Override
    void onPressEnd() {
        sheet.pressEnd();
        actor.touchPressEnd();
        invalidate();
    }

    @Override
    boolean onTap(float vx, float vy) {
        if (sheet.tap(vx, vy)) {
            invalidate();
            return true;
        }
        if (gift != null && giftOpenedAt < 0L && hit(GIFT, vx, vy, 16f)) {
            // Unwrap: confetti, and it counts as 收下.
            giftOpenedAt = SystemClock.uptimeMillis();
            confetti.burst(GIFT.centerX(), GIFT.top + 10f, 26, 80f,
                    new int[]{0xFFE85D75, 0xFFFFD166, GREEN, BLUE}, FLOOR + 110f);
            sfx(Sfx.SPARKLE, 1.1f);
            onActorSay("谢谢！");
            if (host != null) {
                host.sendAction("ack:" + gift.state + ":" + gift.upd + ":" + gift.id);
            }
            invalidate();
            return true;
        }
        if (top != null && "wait".equals(lane) && hit(DOOR, vx, vy, 20f)) {
            sheet.show(scene, top.id);
            return true;
        }
        if (top != null && hit(MONITOR, vx, vy, 8f)) {
            sheet.show(scene, top.id);
            return true;
        }
        for (int i = 0; i < notes.size(); i++) {
            if (hit(noteBox[i], vx, vy, 6f)) {
                sheet.show(scene, notes.get(i).id);
                return true;
            }
        }
        if (vx > SHELF.left && vx < SHELF.right && vy > SHELF.top - 64f && vy < SHELF.bottom + 34f && host != null) {
            sfx(Sfx.BOOP, 1f);
            host.sendAction("local:page:quota");
            return true;
        }
        if (Math.hypot(vx - CLOCK_X, vy - CLOCK_Y) < CLOCK_R + 10f && host != null) {
            sfx(Sfx.TICK, 1.2f);
            host.sendAction("local:page:today");
            return true;
        }
        if (hit(WINDOW, vx, vy, 10f)) {
            curtains = !curtains;
            sfx(Sfx.TICK, curtains ? 0.8f : 1.2f);
            invalidate();
            return true;
        }
        if (hit(PLANT, vx, vy, 10f)) {
            plantPokedAt = SystemClock.uptimeMillis();
            sfx(Sfx.POP, 1.4f);
            invalidate();
            return true;
        }
        if (actor.touchTap(vx, vy)) {
            invalidate();
            return true;
        }
        if (vy > FLOOR) {
            // The buddy looks where you tapped.
            actor.glance(vx, vy);
            invalidate();
            return true;
        }
        return false;
    }

    private static boolean hit(RectF b, float x, float y, float slop) {
        return x >= b.left - slop && x <= b.right + slop && y >= b.top - slop && y <= b.bottom + slop;
    }

    @Override
    boolean onHold(float vx, float vy) {
        if (sheet.isOpen()) {
            return true;
        }
        return actor.hitTest(vx, vy) && actor.touchHold(vx, vy);
    }

    @Override
    boolean onDragStart(float vx, float vy, float dx, float dy) {
        return sheet.isOpen() || actor.touchDragStart(vx, vy, dx, dy);
    }

    @Override
    void onOwnedMove(float vx, float vy) {
        actor.touchMove(vx, vy);
        invalidate();
    }

    @Override
    void onOwnedEnd(float vx, float vy, float velX, float velY) {
        actor.touchEnd(velY);
        invalidate();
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
        saying = line;
        sayAt = SystemClock.uptimeMillis();
        invalidate();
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
