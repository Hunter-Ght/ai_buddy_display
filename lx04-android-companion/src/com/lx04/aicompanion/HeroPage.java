package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.os.SystemClock;

/**
 * Page 1: the theme's own overview, rendered on the Mac as a background picture. Character
 * themes arrive with the sticker lifted out, and {@link CharacterActor} draws it alive on top.
 * A new background crossfades in; only the parts that changed appear to move.
 */
final class HeroPage extends ScenePage {
    private static final long FADE_MS = 280L;
    private static final RectF FULL = new RectF(0, 0, W, H);

    private final CharacterActor actor;
    private final Paint bmpPaint = new Paint(Paint.FILTER_BITMAP_FLAG);
    private Bitmap hero;
    private Bitmap oldHero;
    private long heroAt;
    private boolean hasCharacter;

    HeroPage(Context context, AssetStore store) {
        super(context, store);
        actor = new CharacterActor(store);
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
        return hasCharacter ? 33L : 0L;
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
            fast |= actor.draw(c, now);
        }
        return fast;
    }

    @Override
    boolean onTap(float vx, float vy) {
        if (hasCharacter && actor.hitTest(vx, vy)) {
            actor.poke();
            invalidate();
            return true;
        }
        return false;
    }
}
