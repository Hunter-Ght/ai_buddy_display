package com.lx04.aicompanion;

import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Canvas;
import android.graphics.Path;
import android.graphics.RectF;
import android.os.SystemClock;

import java.util.Random;

/**
 * Page 4 "陪伴": the character big and alive. Its speech bubble pops in with a new line every
 * so often; a tap pets it (squash, hop, hearts, a reply); a long press switches to the next
 * character with a little swap animation. The choice is remembered on the speaker.
 */
final class CompanionPage extends ScenePage implements CharacterActor.Listener {
    private static final String[] ORDER = FocusPage.BUDDIES;
    private static final long LINE_EVERY_MS = 14000L;
    private static final String PREF = "scene_prefs";

    private final CharacterActor actor;
    private final Random random = new Random();
    private final RectF r = new RectF();
    private final Path tail = new Path();
    private final SharedPreferences prefs;

    private Scene.CharacterDef def;
    private String override;
    private long overrideAt;
    private String line = "";
    private long lineAt;
    private long nextLineAt;
    private boolean hintSeen;

    CompanionPage(Context context, AssetStore store) {
        super(context, store);
        actor = new CharacterActor(store);
        actor.setBounds(new RectF(76f, 28f, 436f, 446f));
        actor.setListener(this);
        prefs = context.getSharedPreferences(PREF, Context.MODE_PRIVATE);
        // The buddy is a Mac setting now; drop the old speaker-only choice.
        prefs.edit().remove("companion").apply();
        hintSeen = prefs.getBoolean("companion_hint_seen", false);
    }

    private String characterId(Scene s) {
        if (override != null && (override.equals(s.buddy)
                || SystemClock.uptimeMillis() - overrideAt > 10000L)) {
            override = null; // the Mac caught up (or didn't take it)
        }
        if (override != null && s.characters.containsKey(override)) {
            return override;
        }
        return s.characters.containsKey(s.buddy) ? s.buddy : s.companion;
    }

    @Override
    void onBind(Scene s, boolean animate) {
        Scene.CharacterDef next = s.characters.get(characterId(s));
        if (next == null) {
            def = null;
            actor.setCharacter(null, "idle", false);
            return;
        }
        boolean changed = def == null || !def.id.equals(next.id);
        String oldState = actor.currentState();
        def = next;
        Scene.Palette cp = def.palette != null ? def.palette : s.palette;
        actor.setColors(cp.accent, cp.ink);
        actor.setCharacter(def, s.status.state, animate && isActivePage());
        actor.setActivity(runningActivity());
        if (changed || !s.status.state.equals(oldState) || line.isEmpty()) {
            say(pick(def.linesFor(s.status.state)));
        }
    }

    private Scene.Palette cpal() {
        return def != null && def.palette != null ? def.palette : pal;
    }

    @Override
    int backgroundColor() {
        return cpal().bg;
    }

    @Override
    void onEnter() {
        super.onEnter();
        actor.entrance();
        lineAt = SystemClock.uptimeMillis() + 180L;
    }

    @Override
    boolean layered() {
        return true; // status text and hints are static; halo, buddy and bubble draw live
    }

    long idleFrameMs() {
        // Breathing at 30 fps, or 20 when it is the slow idle kind (static parts are a GPU layer).
        return actor.calm() ? actor.calmFrameMs() : 33L;
    }

    private String pick(String[] pool) {
        if (pool == null || pool.length == 0) {
            return "";
        }
        for (int i = 0; i < 4; i++) {
            String c = pool[random.nextInt(pool.length)];
            if (!c.equals(line)) {
                return c;
            }
        }
        return pool[0];
    }

    private void say(String s) {
        line = s == null ? "" : s;
        lineAt = SystemClock.uptimeMillis();
        nextLineAt = lineAt + LINE_EVERY_MS;
    }

    @Override
    boolean drawPage(Canvas c, long now) {
        Scene.Palette p = cpal();
        boolean fast = false;
        if (def != null) {
            actor.setNight(scene.isNight(android.os.SystemClock.elapsedRealtime()));
            if (actor.isSleeping() && !"Zzz…".equals(line)) {
                say("Zzz…");
            }
        }
        if (def != null && now > nextLineAt && !actor.isSleeping() && !actor.isPetting()) {
            say(pick(def.linesFor(scene.status.state)));
        }

        // The status strip (right, below the bubble) never overlaps the buddy or its bubble, so
        // drawing it first, in the static layer, looks the same as drawing it last.
        if (pass != PASS_DYNAMIC) {
            float si = stagger(now, 2, 0L, 500L);
            drawStatus(c, p, si);
            staticBusy = si < 1f;
        }
        if (pass == PASS_STATIC) {
            return false;
        }

        // Soft halo that breathes with the character.
        float breathe = (float) Math.sin(now / 1000f * 2 * Math.PI / 4.6f);
        float enter = Motion.easeOutCubic(Motion.progress(now, enterAt, 0L, 700L));
        fill.setColor(p.halo);
        c.drawCircle(255f, 272f, (176f + 4f * breathe) * (0.85f + 0.15f * enter), fill);

        if (def != null) {
            fast |= actor.draw(c, now);
        }

        // Speech bubble pops in from its tail.
        float pop = Motion.progress(now, lineAt, 0L, 420L);
        float s = pop <= 0f ? 0f : Motion.easeOutBack(pop);
        if (pop < 1f) {
            fast = true;
        }
        if (s > 0.01f && !line.isEmpty()) {
            float bx = 452f, by = 70f, bw = 312f, bh = 128f;
            int save = c.save();
            c.scale(s, s, bx + 30f, by + bh);
            fill.setColor(p.surface);
            stroke.setStrokeWidth(3.5f);
            stroke.setColor(p.ink);
            tail.reset();
            tail.moveTo(bx + 34f, by + bh - 8f);
            tail.lineTo(bx - 18f, by + bh + 30f);
            tail.lineTo(bx + 76f, by + bh - 4f);
            tail.close();
            c.drawPath(tail, fill);
            c.drawPath(tail, stroke);
            r.set(bx, by, bx + bw, by + bh);
            c.drawRoundRect(r, 34f, 34f, fill);
            c.drawRoundRect(r, 34f, 34f, stroke);
            fill.setColor(p.surface);
            c.drawRect(bx + 30f, by + bh - 10f, bx + 74f, by + bh - 1.8f, fill);
            setText(34f, BOLD, p.ink);
            if (text.measureText(line) > bw - 44f) {
                setText(28f, BOLD, p.ink);
            }
            drawTextCentered(c, line, bx + bw / 2f, by + 66f, bw - 36f);
            setText(17f, MEDIUM, p.muted);
            drawTextCentered(c, def != null ? def.name : "", bx + bw / 2f, by + 100f, bw - 40f);
            c.restoreToCount(save);
        }

        return fast;
    }

    private void drawStatus(Canvas c, Scene.Palette p, float si) {
        Scene.Status st = scene.status;
        float sy = 300f;
        fill.setColor(Motion.withAlpha(p.forState(st.state), si));
        c.drawCircle(470f, sy - 7f, 8f, fill);
        setText(22f, BOLD, Motion.withAlpha(p.ink, si));
        String who = scene.offline ? scene.offlineNote
                : st.agent == null || st.agent.isEmpty() ? "没有进行中的任务" : st.agent + " " + stateVerb(st.state);
        drawText(c, who, 488f, sy, 290f);
        setText(18f, REGULAR, Motion.withAlpha(p.muted, si));
        String sub = scene.offline ? "我先陪着你，连上后接着干活～"
                : st.title == null || st.title.isEmpty() ? "随时叫我～" : st.title;
        drawText(c, sub, 488f, sy + 30f, 290f);
        if (st.active > 1) {
            drawText(c, st.active + " 个任务在并行", 488f, sy + 58f, 290f);
        }

        if (!hintSeen) {
            setText(16f, REGULAR, Motion.withAlpha(p.muted, 0.75f * si));
            drawText(c, "轻点戳戳 · 按住摸摸 · 往上拖能拎起来", 470f, 420f, 310f);
            drawText(c, "长按空白处换一个角色", 470f, 446f, 310f);
        }
    }

    private void markHintSeen() {
        if (!hintSeen) {
            hintSeen = true;
            prefs.edit().putBoolean("companion_hint_seen", true).apply();
        }
    }

    @Override
    boolean onTap(float vx, float vy) {
        if (def != null && actor.touchTap(vx, vy)) {
            markHintSeen();
            invalidate();
            return true;
        }
        return false;
    }

    @Override
    void onPress(float vx, float vy) {
        if (def != null && actor.touchPress(vx, vy)) {
            invalidate();
        }
    }

    @Override
    void onPressEnd() {
        actor.touchPressEnd();
        invalidate();
    }

    @Override
    boolean onHold(float vx, float vy) {
        if (def != null && actor.touchHold(vx, vy)) {
            markHintSeen();
            invalidate();
            return true;
        }
        return false;
    }

    @Override
    boolean onDragStart(float vx, float vy, float dx, float dy) {
        if (def != null && actor.touchDragStart(vx, vy, dx, dy)) {
            markHintSeen();
            invalidate();
            return true;
        }
        return false;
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
    public void onActorSay(String l) {
        String greet = morningGreeting();
        say(greet != null ? greet : l);
    }

    @Override
    boolean onLongPress(float vx, float vy) {
        if (scene == null || (def != null && actor.hitTest(vx, vy))) {
            return false;
        }
        String cur = def != null ? def.id : scene.companion;
        int idx = 0;
        for (int i = 0; i < ORDER.length; i++) {
            if (ORDER[i].equals(cur)) {
                idx = i;
            }
        }
        for (int k = 1; k <= ORDER.length; k++) {
            String next = ORDER[(idx + k) % ORDER.length];
            if (scene.characters.containsKey(next)) {
                override = next;
                overrideAt = SystemClock.uptimeMillis();
                if (host != null) {
                    host.sendAction("buddy:" + next);
                }
                break;
            }
        }
        markHintSeen();
        def = null;
        onBind(scene, true);
        actor.entrance();
        sfx(Sfx.SPARKLE, CharacterActor.voice(override));
        invalidate();
        return true;
    }
}
