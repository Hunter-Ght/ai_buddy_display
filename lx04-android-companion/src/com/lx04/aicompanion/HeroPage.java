package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.os.SystemClock;

/**
 * Page 1: the theme's own overview, rendered on the Mac as a background picture. Character
 * themes arrive with the sticker lifted out, and {@link CharacterActor} draws it alive on top
 * (tap, hold to pet, drag up to pick it up). On top of the picture the speaker draws:
 * <ul>
 *   <li>a toast that slides down when a task changes state ("Codex 完成了");</li>
 *   <li>a pulsing "等你确认" button while an agent waits — one tap confirms;</li>
 *   <li>a little speech bubble over the character for its reactions.</li>
 * </ul>
 */
final class HeroPage extends ScenePage implements CharacterActor.Listener {
    private static final long FADE_MS = 280L;
    private static final long TOAST_MS = 3200L;
    private static final long SAY_MS = 2300L;
    private static final RectF FULL = new RectF(0, 0, W, H);

    private final CharacterActor actor;
    private final Paint bmpPaint = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final RectF r = new RectF();
    private final RectF pill = new RectF();
    private final Path tail = new Path();
    private Bitmap hero;
    private Bitmap oldHero;
    private long heroAt;
    private boolean hasCharacter;

    private String lastState;
    private String toast;
    private int toastColor;
    private long toastAt = -1L;

    private final Motion.Spring pillPress = new Motion.Spring(0f, 600f, 22f);
    private boolean pillPressed;
    private long waitingEndedAt = -1L;
    private long waitingSince = -1L;

    private String saying;
    private long sayAt = -1L;

    HeroPage(Context context, AssetStore store) {
        super(context, store);
        actor = new CharacterActor(store);
        actor.setListener(this);
    }

    /** Takes ownership of {@code bmp}; the previous picture is recycled after the crossfade. */
    void setHeroBitmap(Bitmap bmp) {
        if (bmp == null || bmp == hero) {
            return;
        }
        recycleOld();
        oldHero = hero;
        hero = bmp;
        heroAt = SystemClock.uptimeMillis();
        invalidate();
    }

    boolean hasHero() {
        return hero != null;
    }

    private void recycleOld() {
        if (oldHero != null && !oldHero.isRecycled()) {
            oldHero.recycle();
        }
        oldHero = null;
    }

    void release() {
        recycleOld();
        if (hero != null && !hero.isRecycled()) {
            hero.recycle();
        }
        hero = null;
    }

    @Override
    void onBind(Scene s, boolean animate) {
        Scene.HeroCharacter hc = s.heroCharacter;
        Scene.CharacterDef def = hc == null ? null : s.characters.get(hc.id);
        hasCharacter = def != null;
        if (def != null) {
            actor.setBounds(def.rect);
            Scene.Palette cp = def.palette != null ? def.palette : pal;
            actor.setColors(cp.accent, cp.ink);
            actor.setCharacter(def, hc.state, animate && isActivePage());
        } else {
            actor.setCharacter(null, "idle", false);
        }
        actor.setNight(s.isNight(SystemClock.elapsedRealtime()));

        String st = s.status.state;
        long now = SystemClock.uptimeMillis();
        if (lastState != null && !lastState.equals(st) && animate && !"idle".equals(st)) {
            String who = s.status.agent == null || s.status.agent.isEmpty() ? "" : s.status.agent + " ";
            toast = who + stateVerb(st);
            toastColor = pal.forState(st);
            toastAt = now;
        }
        if ("waiting".equals(st)) {
            if (!"waiting".equals(lastState)) {
                waitingSince = now;
                waitingEndedAt = -1L;
                pill.setEmpty();
            }
        } else if ("waiting".equals(lastState)) {
            waitingEndedAt = now;
        }
        lastState = st;
    }

    @Override
    void onEnter() {
        super.onEnter();
        if (hasCharacter) {
            actor.entrance();
        }
    }

    @Override
    int backgroundColor() {
        return pal.bg;
    }

    @Override
    long idleFrameMs() {
        return hasCharacter || waitingSince >= 0L ? 33L : 0L;
    }

    @Override
    boolean drawPage(Canvas c, long now) {
        boolean fast = false;
        float f = oldHero == null ? 1f : Motion.progress(now, heroAt, 0L, FADE_MS);
        if (oldHero != null && f < 1f && !oldHero.isRecycled()) {
            bmpPaint.setAlpha(255);
            c.drawBitmap(oldHero, null, FULL, bmpPaint);
            fast = true;
        } else if (oldHero != null) {
            recycleOld();
        }
        if (hero != null && !hero.isRecycled()) {
            bmpPaint.setAlpha(Math.round(255 * Motion.easeInOutSine(f)));
            c.drawBitmap(hero, null, FULL, bmpPaint);
            bmpPaint.setAlpha(255);
        }
        if (hasCharacter) {
            actor.setNight(scene.isNight(SystemClock.elapsedRealtime()));
            fast |= actor.draw(c, now);
            fast |= drawSaying(c, now);
        }
        fast |= drawWaitingPill(c, now);
        fast |= drawToast(c, now);
        return fast;
    }

    /** Small bubble above the character for its reactions. */
    private boolean drawSaying(Canvas c, long now) {
        if (saying == null || sayAt < 0L) {
            return false;
        }
        long age = now - sayAt;
        if (age > SAY_MS) {
            saying = null;
            return false;
        }
        float in = Motion.easeOutBack(Motion.progress(now, sayAt, 0L, 320L));
        float out = 1f - Motion.progress(now, sayAt, SAY_MS - 260L, 260L);
        float s = in * out;
        if (s <= 0.01f) {
            return true;
        }
        RectF sr = actor.spriteRect();
        setText(24f, BOLD, pal.ink);
        float tw = Math.min(text.measureText(saying), 300f);
        float bw = tw + 40f, bh = 52f;
        float cx = Motion.clamp(sr.centerX() + sr.width() * 0.18f, bw / 2f + 12f, W - bw / 2f - 12f);
        float by = Math.max(14f, sr.top + sr.height() * 0.04f - bh - 10f);
        int save = c.save();
        c.scale(s, s, cx - bw * 0.2f, by + bh + 12f);
        fill.setColor(pal.surface);
        stroke.setStrokeWidth(3f);
        stroke.setColor(pal.ink);
        tail.reset();
        tail.moveTo(cx - bw * 0.22f, by + bh - 6f);
        tail.lineTo(cx - bw * 0.3f, by + bh + 14f);
        tail.lineTo(cx - bw * 0.06f, by + bh - 4f);
        tail.close();
        c.drawPath(tail, fill);
        c.drawPath(tail, stroke);
        r.set(cx - bw / 2f, by, cx + bw / 2f, by + bh);
        c.drawRoundRect(r, bh / 2f, bh / 2f, fill);
        c.drawRoundRect(r, bh / 2f, bh / 2f, stroke);
        c.drawRect(cx - bw * 0.24f, by + bh - 8f, cx - bw * 0.04f, by + bh - 1.5f, fill);
        drawTextCentered(c, saying, cx, by + 34f, 300f);
        c.restoreToCount(save);
        return age < 340L || age > SAY_MS - 280L;
    }

    /** Slides down from the top when a task changes state, then tucks away. */
    private boolean drawToast(Canvas c, long now) {
        if (toast == null || toastAt < 0L) {
            return false;
        }
        long age = now - toastAt;
        if (age > TOAST_MS) {
            toast = null;
            return false;
        }
        float in = Motion.easeOutBack(Motion.progress(now, toastAt, 0L, 460L));
        float out = Motion.easeOutCubic(Motion.progress(now, toastAt, TOAST_MS - 320L, 320L));
        float y = -70f + 88f * in - 88f * out;
        setText(22f, BOLD, pal.ink);
        float tw = Math.min(text.measureText(toast), 420f);
        float w = tw + 70f, h = 48f;
        r.set(W / 2f - w / 2f, y, W / 2f + w / 2f, y + h);
        fill.setColor(Motion.withAlpha(0xFF000000, 0.10f));
        c.drawRoundRect(r.left, r.top + 3f, r.right, r.bottom + 3f, h / 2f, h / 2f, fill);
        fill.setColor(pal.surface);
        c.drawRoundRect(r, h / 2f, h / 2f, fill);
        stroke.setStrokeWidth(2f);
        stroke.setColor(Motion.withAlpha(pal.ink, 0.12f));
        c.drawRoundRect(r, h / 2f, h / 2f, stroke);
        float pulse = 0.5f + 0.5f * (float) Math.sin(age / 1000f * 2 * Math.PI * 1.2f);
        fill.setColor(Motion.withAlpha(toastColor, 0.25f * pulse));
        c.drawCircle(r.left + 30f, r.centerY(), 10f + 3f * pulse, fill);
        fill.setColor(toastColor);
        c.drawCircle(r.left + 30f, r.centerY(), 7f, fill);
        drawText(c, toast, r.left + 48f, r.centerY() + 8f, tw);
        return true; // short-lived; its status dot pulses
    }

    /** Pulsing refresh button while an agent waits for you. */
    private boolean drawWaitingPill(Canvas c, long now) {
        // 纸墨 boards already show who is waiting, and the pill would cover their bottom row.
        if (waitingSince < 0L || (!hasCharacter && scene.theme.startsWith("ink_"))) {
            pill.setEmpty();
            return false;
        }
        boolean fast = pillPress.step(0.016f);
        float in = Motion.easeOutBack(Motion.progress(now, waitingSince, 250L, 480L));
        float gone = waitingEndedAt < 0L ? 0f : Motion.easeOutCubic(Motion.progress(now, waitingEndedAt, 0L, 360L));
        if (gone >= 1f) {
            waitingSince = -1L;
            pill.setEmpty();
            return false;
        }
        float a = in * (1f - gone);
        if (a <= 0.01f) {
            return fast || in < 1f;
        }
        String label = "刷新状态";
        setText(20f, BOLD, 0xFFFFFFFF);
        float tw = text.measureText(label);
        float w = tw + 52f, h = 46f;
        if (hasCharacter) {
            // Like a name badge at the character's feet; the theme's info panel stays clear.
            RectF sr = actor.spriteRect();
            float cx = Motion.clamp(sr.centerX(), w / 2f + 16f, W - w / 2f - 16f);
            float bottom = Math.min(H - 12f, sr.bottom + 6f);
            pill.set(cx - w / 2f, bottom - h, cx + w / 2f, bottom);
        } else {
            float right = W - 26f, bottom = H - 34f;
            pill.set(right - w, bottom - h, right, bottom);
        }
        float sc = (0.6f + 0.4f * in) * (1f - pillPress.value) * (1f + 0.15f * gone);
        int save = c.save();
        c.scale(sc, sc, pill.centerX(), pill.centerY());
        // Outward pulse ring
        float t = ((now - waitingSince) % 1600L) / 1600f;
        stroke.setStrokeWidth(3f);
        stroke.setColor(Motion.withAlpha(pal.alert, a * 0.45f * (1f - t)));
        float grow = 14f * Motion.easeOutCubic(t);
        r.set(pill.left - grow, pill.top - grow, pill.right + grow, pill.bottom + grow);
        c.drawRoundRect(r, h / 2f + grow, h / 2f + grow, stroke);
        fill.setColor(Motion.withAlpha(0xFF000000, 0.14f * a));
        c.drawRoundRect(pill.left, pill.top + 4f, pill.right, pill.bottom + 4f, h / 2f, h / 2f, fill);
        fill.setColor(Motion.withAlpha(pal.alert, a));
        c.drawRoundRect(pill, h / 2f, h / 2f, fill);
        text.setColor(Motion.withAlpha(0xFFFFFFFF, a));
        c.drawText(label, pill.left + 26f, pill.centerY() + 7f, text);
        c.restoreToCount(save);
        return fast || in < 1f || (gone > 0f && gone < 1f);
    }

    private boolean onPill(float vx, float vy) {
        return waitingSince >= 0L && waitingEndedAt < 0L && pill.width() > 0f
                && vx >= pill.left - 12f && vx <= pill.right + 12f && vy >= pill.top - 12f && vy <= pill.bottom + 12f;
    }

    // ---- touch ------------------------------------------------------------------------------

    @Override
    void onPress(float vx, float vy) {
        if (onPill(vx, vy)) {
            pillPressed = true;
            pillPress.target = 0.06f;
            invalidate();
        } else if (hasCharacter) {
            actor.touchPress(vx, vy);
            invalidate();
        }
    }

    @Override
    void onPressEnd() {
        if (pillPressed) {
            pillPressed = false;
            pillPress.target = 0f;
            pillPress.velocity -= 1.5f;
        }
        actor.touchPressEnd();
        invalidate();
    }

    @Override
    boolean onTap(float vx, float vy) {
        if (onPill(vx, vy)) {
            sfx(Sfx.POP, 1f);
            if (host != null) {
                host.requestRefresh();
            }
            invalidate();
            return true;
        }
        if (hasCharacter && actor.touchTap(vx, vy)) {
            invalidate();
            return true;
        }
        return false;
    }

    @Override
    boolean onHold(float vx, float vy) {
        return hasCharacter && actor.touchHold(vx, vy) && invalidateTrue();
    }

    @Override
    boolean onDragStart(float vx, float vy, float dx, float dy) {
        return hasCharacter && actor.touchDragStart(vx, vy, dx, dy) && invalidateTrue();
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
        String greet = morningGreeting();
        saying = greet != null ? greet : line;
        sayAt = SystemClock.uptimeMillis();
    }
}
