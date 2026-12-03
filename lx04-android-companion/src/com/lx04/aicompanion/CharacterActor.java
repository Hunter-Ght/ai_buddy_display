package com.lx04.aicompanion;

import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;

import java.util.ArrayList;
import java.util.List;
import java.util.Random;

/**
 * Brings a character sticker to life with cheap whole-sprite transforms (no per-pixel work):
 * breathing squash-and-stretch, sway, state-specific bob/hop/shake, blinking via small closed-eye
 * patches, a springy reaction when poked, and heart/sparkle particles. All coordinates are in the
 * 800×480 virtual page space.
 */
final class CharacterActor {
    private static final long CROSSFADE_MS = 170L;
    private static final long BLINK_MS = 120L;
    private static final long SHAKE_MS = 620L;

    private final AssetStore store;
    private final Random random = new Random();
    private final Paint spritePaint = new Paint(Paint.FILTER_BITMAP_FLAG | Paint.ANTI_ALIAS_FLAG);
    private final Paint fxPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final RectF bounds = new RectF();
    private final RectF dst = new RectF();
    private final RectF tmp = new RectF();
    private final Path heart = new Path();
    private final Path star = new Path();

    private Scene.CharacterDef def;
    private String state = "idle";
    private String sprite;
    private String prevSprite;
    private long changedAt;
    private boolean groundShadow = true;
    private int accent = 0xFFE36E1E;
    private int shadowColor = 0xFF1A1A18;

    /** Squash amount (positive = flatter and wider). */
    private final Motion.Spring squash = new Motion.Spring(0f, 420f, 11f);
    /** Height above rest in px (positive = up). */
    private final Motion.Spring hop = new Motion.Spring(0f, 150f, 9f);
    private long shakeAt = -1L;
    private long blinkAt;
    private long nextBlinkAt;
    private boolean doubleBlink;
    private long lastFrame;
    private long nextAttentionHop;

    private final List<Particle> particles = new ArrayList<>();

    private static final class Particle {
        float x, y, vx, vy, size, rot, spin;
        float life;
        final float maxLife;
        final boolean isHeart;
        final int color;

        Particle(float x, float y, float vx, float vy, float size, float life, boolean heart, int color) {
            this.x = x;
            this.y = y;
            this.vx = vx;
            this.vy = vy;
            this.size = size;
            this.life = life;
            this.maxLife = life;
            this.isHeart = heart;
            this.color = color;
        }
    }

    CharacterActor(AssetStore store) {
        this.store = store;
        long now = android.os.SystemClock.uptimeMillis();
        nextBlinkAt = now + 1200L;
        nextAttentionHop = now + 2500L;
        buildShapes();
    }

    private void buildShapes() {
        // Unit heart (about 1×1) centred on the origin.
        heart.reset();
        heart.moveTo(0f, 0.35f);
        heart.cubicTo(-0.55f, -0.05f, -0.5f, -0.55f, -0.18f, -0.5f);
        heart.cubicTo(-0.05f, -0.48f, 0f, -0.38f, 0f, -0.3f);
        heart.cubicTo(0f, -0.38f, 0.05f, -0.48f, 0.18f, -0.5f);
        heart.cubicTo(0.5f, -0.55f, 0.55f, -0.05f, 0f, 0.35f);
        heart.close();
        star.reset();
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
    }

    void setBounds(RectF virtualRect) {
        bounds.set(virtualRect);
    }

    void setColors(int accentColor, int ink) {
        accent = accentColor;
        shadowColor = ink;
    }

    /** Sets character and state; a state change plays a transition (hop, burst or shake). */
    void setCharacter(Scene.CharacterDef d, String newState, boolean animateChange) {
        if (d == null) {
            def = null;
            sprite = null;
            return;
        }
        boolean charChanged = def == null || !def.id.equals(d.id);
        String nextSprite = d.spriteFor(newState);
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
            prevSprite = sprite;
            sprite = nextSprite;
            changedAt = android.os.SystemClock.uptimeMillis();
            if (animateChange) {
                squash.velocity += 1.4f;
            }
        }
        if (!newState.equals(state)) {
            state = newState;
            if (animateChange) {
                react(newState);
            }
        }
    }

    String currentState() {
        return state;
    }

    /** Pop-in when a page with this character comes on screen. */
    void entrance() {
        squash.value = -0.12f;
        squash.velocity = 0f;
        hop.velocity = 260f;
    }

    private void react(String s) {
        long now = android.os.SystemClock.uptimeMillis();
        if ("done".equals(s)) {
            hop.velocity = 520f;
            squash.velocity = 2.2f;
            burst(10, false);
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

    /** Tap reaction: squash down, spring up, scatter hearts. */
    void poke() {
        squash.velocity += 3.4f;
        hop.velocity += 380f;
        burst(6 + random.nextInt(3), true);
        nextBlinkAt = android.os.SystemClock.uptimeMillis() + 90L;
    }

    boolean hitTest(float vx, float vy) {
        tmp.set(dst);
        tmp.inset(dst.width() * 0.08f, dst.height() * 0.05f);
        return sprite != null && tmp.contains(vx, vy);
    }

    private void burst(int n, boolean hearts) {
        if (dst.isEmpty()) {
            return;
        }
        float cx = dst.centerX();
        float cy = dst.top + dst.height() * 0.28f;
        for (int i = 0; i < n; i++) {
            float ang = (float) (-Math.PI / 2 + (random.nextFloat() - 0.5f) * Math.PI * 1.1f);
            float sp = 110f + random.nextFloat() * 150f;
            int color = hearts ? (i % 3 == 0 ? 0xFFFF7A9C : accent) : (i % 2 == 0 ? accent : 0xFFFFC53D);
            particles.add(new Particle(
                    cx + (random.nextFloat() - 0.5f) * dst.width() * 0.4f, cy,
                    (float) Math.cos(ang) * sp, (float) Math.sin(ang) * sp - 60f,
                    hearts ? 20f + random.nextFloat() * 14f : 14f + random.nextFloat() * 12f,
                    1.0f + random.nextFloat() * 0.5f, hearts, color));
        }
        if (particles.size() > 40) {
            particles.subList(0, particles.size() - 40).clear();
        }
    }

    /**
     * Draws into a canvas already scaled to the 800×480 virtual space.
     * Returns true when something fast is happening (spring, particles, blink, crossfade) and the
     * caller should keep drawing at full frame rate; false means the slow idle loop is enough.
     */
    boolean draw(Canvas c, long now) {
        if (def == null || sprite == null) {
            return false;
        }
        float dt = lastFrame == 0L ? 0.016f : Math.min(0.064f, (now - lastFrame) / 1000f);
        lastFrame = now;

        Bitmap bmp = store.get(sprite);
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

        boolean fast = squash.step(dt) | hop.step(dt);
        fast |= prevSprite != null;

        // Idle rhythm per state.
        float t = now / 1000f;
        float breathPeriod, breathAmp, swayDeg, swayPeriod, bob = 0f, droop = 0f;
        if ("working".equals(state)) {
            breathPeriod = 1.25f;
            breathAmp = 0.014f;
            swayDeg = 0.9f;
            swayPeriod = 2.5f;
            bob = (float) Math.abs(Math.sin(t * Math.PI / 0.62f)) * 5f;
        } else if ("waiting".equals(state)) {
            breathPeriod = 2.3f;
            breathAmp = 0.014f;
            swayDeg = 1.8f;
            swayPeriod = 3.0f;
            if (now > nextAttentionHop && hop.atRest()) {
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
        float sq = squash.value;
        float sy = 1f + breathAmp * breath - sq;
        float sx = 1f - breathAmp * 0.55f * breath + sq * 0.7f;
        float rot = swayDeg * (float) Math.sin(t * 2 * Math.PI / swayPeriod) + droop;
        if (shakeAt >= 0L) {
            float p = (now - shakeAt) / (float) SHAKE_MS;
            if (p >= 1f) {
                shakeAt = -1L;
            } else {
                rot += 7f * (1f - p) * (float) Math.sin(p * 34f);
                fast = true;
            }
        }
        float lift = Math.max(0f, hop.value) + bob;
        float ax = dst.centerX();
        float ay = dst.bottom;

        if (groundShadow) {
            float k = Motion.clamp(1f - lift / 140f, 0.55f, 1f);
            fxPaint.setStyle(Paint.Style.FILL);
            fxPaint.setColor(Motion.withAlpha(shadowColor, 0.10f * k));
            float sw = dst.width() * 0.30f * k * sx;
            tmp.set(ax - sw, ay - 10f, ax + sw, ay + 6f);
            c.drawOval(tmp, fxPaint);
        }

        int save = c.save();
        c.translate(ax, ay - lift);
        c.rotate(rot);
        c.scale(sx, sy);
        c.translate(-ax, -ay);
        if (prev != null && prevSprite != null) {
            spritePaint.setAlpha(Math.round(255 * (1f - fade)));
            c.drawBitmap(prev, null, dst, spritePaint);
        }
        if (bmp != null) {
            spritePaint.setAlpha(Math.round(255 * fade));
            c.drawBitmap(bmp, null, dst, spritePaint);
            fast |= drawBlink(c, now, bmp);
        }
        spritePaint.setAlpha(255);
        c.restoreToCount(save);

        fast |= drawParticles(c, dt);
        return fast;
    }

    private boolean drawBlink(Canvas c, long now, Bitmap bmp) {
        if (now >= nextBlinkAt && blinkAt == 0L) {
            blinkAt = now;
            doubleBlink = random.nextFloat() < 0.22f;
        }
        if (blinkAt == 0L) {
            return false;
        }
        float p = (now - blinkAt) / (float) BLINK_MS;
        if (p >= 1f) {
            if (doubleBlink) {
                doubleBlink = false;
                blinkAt = now + 70L;
            } else {
                blinkAt = 0L;
                nextBlinkAt = now + 2400L + random.nextInt(3400);
            }
            return true;
        }
        if (p < 0f) {
            return true;
        }
        List<Scene.BlinkPatch> patches = def.blink.get(sprite);
        if (patches == null || patches.isEmpty()) {
            return false;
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
        return true;
    }

    private boolean drawParticles(Canvas c, float dt) {
        if (particles.isEmpty()) {
            return false;
        }
        fxPaint.setStyle(Paint.Style.FILL);
        for (int i = particles.size() - 1; i >= 0; i--) {
            Particle p = particles.get(i);
            p.life -= dt;
            if (p.life <= 0f) {
                particles.remove(i);
                continue;
            }
            p.vy += (p.isHeart ? -40f : 140f) * dt;
            p.vx *= 0.985f;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.rot += p.spin * dt;
            float age = 1f - p.life / p.maxLife;
            float alpha = age < 0.15f ? age / 0.15f : Motion.clamp(p.life / (p.maxLife * 0.5f), 0f, 1f);
            float s = p.size * (age < 0.2f ? Motion.easeOutBack(age / 0.2f) : 1f);
            fxPaint.setColor(Motion.withAlpha(p.color, alpha));
            int save = c.save();
            c.translate(p.x, p.y);
            c.rotate(p.isHeart ? (float) Math.sin(age * 9f) * 12f : age * 220f);
            c.scale(s, s);
            c.drawPath(p.isHeart ? heart : star, fxPaint);
            c.restoreToCount(save);
        }
        return true;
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

    RectF spriteRect() {
        return dst;
    }
}
