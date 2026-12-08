package com.lx04.aicompanion;

import android.annotation.SuppressLint;
import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RadialGradient;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.Shader;
import android.os.SystemClock;
import android.view.MotionEvent;
import android.view.View;

import java.util.Calendar;
import java.util.Random;

/**
 * The animated Christmas gift card, composed on the speaker from {@link GiftLayers}.
 *
 * <p>It opens on a wrapped present. A tap unties the bow and opens the paper, and the music
 * starts. The card then comes up as dusk: the fairy lights come on one by one on the beat, the
 * star lights, the letter writes itself line by line, and the name tag swings down from the bow.
 * After that it stays alive and quiet: falling snow that settles on the boughs, twinkling
 * lights, a glint on the star now and then, and the tag stirring in a breeze.
 *
 * <p>Things to find: tap the tree to shake the snow off it, tap the star for a burst of
 * sparkles, tap a light to switch it off or on (switch them all off and they come back in a
 * wave), tap the tag to turn it over (the back draws a new little blessing each time, over
 * a stamp of when the present was opened), and hold anywhere to make a
 * wish, which flies off as a shooting star when you let go.
 *
 * <p>Frame pacing follows the scene pages: every vsync while the paper opens, 30 fps during the
 * rest of the opening and while something is moving, 20 fps when only snow and lights move.
 */
final class GiftStage extends View {
    interface Listener {
        /** The present was opened; returns when it was first opened (wall clock ms). */
        long onGiftOpened();

        /** The opening has played out; controls can come back. */
        void onGiftIntroDone();
    }

    private static final float W = 800f, H = 480f;

    // Opening timeline, ms after the tap. Bulbs and the star land on beats of the opening music
    // (a ~72 bpm ballad: first note 0.23 s, half beat 0.418 s); the rest follows from them.
    private static final long BOW_POP_AT = 110L, BOW_POP_MS = 640L;
    private static final long DOOR_AT = 380L, DOOR_MS = 950L;
    private static final long BULB_AT = 1070L, BULB_STEP = 418L;
    private static final long STAR_AT = 6110L;
    private static final long DUSK_FADE_MS = 1300L;
    private static final long TITLE_AT = 6500L, TITLE_MS = 800L;
    private static final long LINE_AT = 7380L, LINE_STEP = 836L;
    private static final long TAG_AT = 11100L;
    private static final long SNOW_UP_AT = 12300L;
    private static final long INTRO_MS = 14400L;

    private static final int COVER = 0, OPENED = 1;

    private final Random rnd = new Random();
    private final Paint bmpPaint = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint stroke = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint text = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Rect src = new Rect();
    private final RectF dst = new RectF();
    private final Path star4 = new Path();
    private final Confetti confetti = new Confetti();

    private GiftLayers g;
    private Listener listener;
    private int phase = COVER;
    private long shownAt, openAt;
    private long openedWall;
    private boolean introDone;
    private boolean attached;

    // Sprites
    private Bitmap dotSmall, dotMid, crystal, glow, starGlow, ray;

    // ---- snow ----------------------------------------------------------------------------
    private static final int MAXF = 100;
    private final float[] fx = new float[MAXF], fy = new float[MAXF], fvy = new float[MAXF];
    private final float[] fvx = new float[MAXF], famp = new float[MAXF], fph = new float[MAXF];
    private final float[] ffreq = new float[MAXF], fsize = new float[MAXF], falpha = new float[MAXF];
    private final int[] flayer = new int[MAXF]; // 0 far, 1 mid (settles), 2 near crystal, 3 puff
    private final float[] fmelt = new float[MAXF];
    private int nf;
    // Snow resting on the boughs.
    private static final int MAXS = 44;
    private final float[] sx = new float[MAXS], sy = new float[MAXS];
    private final long[] sborn = new long[MAXS];
    private int ns;
    private long lastStep;

    // ---- lights --------------------------------------------------------------------------
    private float[] bulbLevel, bulbPhase, bulbSpeed;
    private boolean[] bulbOn;
    private long[] bulbPopAt;
    private long relightAt;
    private long flickerUntil;

    // ---- star, tag, wish, sparkles --------------------------------------------------------
    private long glintAt = -1L;
    private long tagKickAt = -1L;
    private float tagKick;
    private boolean tagBack;
    private long flipAt = -1L;
    private long downAt;
    private float downX, downY;
    private boolean wishing, moved;
    private float wishX, wishY;
    private long wishAt;
    private long meteorAt = -1L;
    private float meteorX, meteorY;
    private long wishDoneAt = -1L;
    private long lastInteractAt;

    private static final int MAXP = 14;
    private final float[] px = new float[MAXP], py = new float[MAXP], psz = new float[MAXP];
    private final long[] pborn = new long[MAXP];
    private final long[] plife = new long[MAXP];
    private int np;

    // Tag-back lines, worked out when the card is shown.
    private String noteStamp = "";

    private final Runnable frame = new Runnable() {
        @Override
        public void run() {
            invalidate();
        }
    };

    GiftStage(Context c) {
        super(c);
        stroke.setStyle(Paint.Style.STROKE);
        text.setTextAlign(Paint.Align.CENTER);
        buildStar4();
        setClickable(true);
    }

    // ---- lifecycle -----------------------------------------------------------------------

    /** Shows {@code layers} as a wrapped present. The stage owns and recycles the pictures. */
    void start(GiftLayers layers, Listener l) {
        stop();
        g = layers;
        listener = l;
        phase = COVER;
        introDone = false;
        shownAt = SystemClock.uptimeMillis();
        openAt = 0L;
        nf = 0;
        ns = 0;
        np = 0;
        lastStep = 0L;
        tagBack = false;
        flipAt = -1L;
        glintAt = -1L;
        tagKickAt = -1L;
        wishing = false;
        meteorAt = -1L;
        wishDoneAt = -1L;
        relightAt = 0L;
        flickerUntil = 0L;
        confetti.clear();
        int n = g.bulbX.length;
        bulbLevel = new float[n];
        bulbPhase = new float[n];
        bulbSpeed = new float[n];
        bulbOn = new boolean[n];
        bulbPopAt = new long[n];
        for (int i = 0; i < n; i++) {
            bulbPhase[i] = rnd.nextFloat() * 6.283f;
            bulbSpeed[i] = 1.1f + rnd.nextFloat() * 1.5f;
            bulbOn[i] = true;
            bulbPopAt[i] = BULB_AT + i * BULB_STEP;
        }
        ensureSprites();
        for (int i = 0; i < 22; i++) {
            spawnFlake(true, false);
        }
        setVisibility(VISIBLE);
        invalidate();
    }

    void stop() {
        removeCallbacks(frame);
        if (g != null) {
            g.recycle();
            g = null;
        }
        listener = null;
        confetti.clear();
    }

    boolean isShowing() {
        return g != null;
    }

    @Override
    protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        attached = true;
        invalidate();
    }

    @Override
    protected void onDetachedFromWindow() {
        attached = false;
        removeCallbacks(frame);
        super.onDetachedFromWindow();
    }

    // ---- drawing -------------------------------------------------------------------------

    @Override
    protected void onDraw(Canvas c) {
        if (g == null || getWidth() == 0) {
            return;
        }
        long now = SystemClock.uptimeMillis();
        float dt = lastStep == 0L ? 0.033f : Math.min(0.08f, (now - lastStep) / 1000f);
        lastStep = now;
        int save = c.save();
        c.scale(getWidth() / W, getHeight() / H);

        long t = phase == OPENED ? now - openAt : 0L;
        if (phase == COVER) {
            drawCover(c, now, dt);
        } else {
            drawCard(c, now, t, dt);
            if (t < DOOR_AT + DOOR_MS + 400L) {
                drawOpening(c, t);
            }
        }
        c.restoreToCount(save);

        if (phase == OPENED && !introDone && t >= INTRO_MS) {
            introDone = true;
            if (listener != null) {
                listener.onGiftIntroDone();
            }
        }
        schedule(now, t);
    }

    private void schedule(long now, long t) {
        if (!attached || g == null || getVisibility() != VISIBLE) {
            return;
        }
        removeCallbacks(frame);
        if (phase == OPENED && t < DOOR_AT + DOOR_MS + 400L) {
            postInvalidateOnAnimation();
            return;
        }
        boolean busy = phase == OPENED && (!introDone || now - lastInteractAt < 2500L
                || confetti.active() || wishing || meteorAt >= 0L || wishDoneAt >= 0L || flipAt >= 0L);
        postOnAnimationDelayed(frame, busy ? 25L : 42L);
    }

    private void drawCover(Canvas c, long now, float dt) {
        GiftLayers.Layer cv = g.cover;
        c.drawBitmap(cv.bmp, cv.x, cv.y, bmpPaint);
        stepSnow(c, now, dt, 26, false);
        drawSparkles(c, now, true);
        // The bow breathes, and gives a little wiggle every few seconds.
        float age = (now - shownAt) / 1000f;
        float breathe = 1f + 0.025f * (float) Math.sin(age * 2.6f);
        float w = (age % 5f);
        float wiggle = w < 1.2f ? 4f * (float) Math.exp(-3f * w) * (float) Math.sin(w * 16f) : 0f;
        int s = c.save();
        c.rotate(wiggle, g.coverBowX, g.coverBowY - 20f);
        c.scale(breathe, breathe, g.coverBowX, g.coverBowY);
        c.drawBitmap(g.bow.bmp, g.bow.x, g.bow.y, bmpPaint);
        c.restoreToCount(s);
        // Hint, on a small paper label over the ribbon.
        float a = 0.7f + 0.3f * (float) Math.sin(age * 2.4f);
        text.setTypeface(Fonts.kai);
        text.setTextSize(23f);
        String hint = "轻触 · 拆开你的礼物";
        float hw = text.measureText(hint) / 2f + 22f;
        dst.set(W / 2f - hw, 418f, W / 2f + hw, 458f);
        fill.setColor(0x26000000);
        dst.offset(0f, 2f);
        c.drawRoundRect(dst, 20f, 20f, fill);
        dst.offset(0f, -2f);
        fill.setColor(0xF5FFFDF8);
        c.drawRoundRect(dst, 20f, 20f, fill);
        stroke.setStrokeWidth(1.2f);
        stroke.setColor(Motion.withAlpha(0xFFC9A45A, 0.6f + 0.4f * a));
        c.drawRoundRect(dst, 20f, 20f, stroke);
        text.setColor(Motion.withAlpha(0xFF8E1E25, a));
        c.drawText(hint, W / 2f, 446f, text);
    }

    private void drawOpening(Canvas c, long t) {
        GiftLayers.Layer cv = g.cover;
        // The bright burst of the box opening, behind the paper.
        if (t > DOOR_AT) {
            float p = Motion.clamp((t - DOOR_AT) / 1300f, 0f, 1f);
            float a = (float) Math.sin(Math.PI * p) * 0.85f;
            float r = 220f + 260f * p;
            drawSprite(c, glow, W / 2f, H / 2f, r, a);
        }
        float pd = Motion.clamp((t - DOOR_AT) / (float) DOOR_MS, 0f, 1f);
        float e = pd * pd * pd;
        if (pd < 1f) {
            float off = e * 470f;
            int s = c.save();
            c.translate(-off, 0f);
            c.rotate(-7f * e, 0f, H / 2f);
            c.clipRect(0f, 0f, W / 2f, H);
            c.drawBitmap(cv.bmp, cv.x, cv.y, bmpPaint);
            edgeShade(c, W / 2f, -1f, 1f - pd);
            c.restoreToCount(s);
            s = c.save();
            c.translate(off, 0f);
            c.rotate(7f * e, W, H / 2f);
            c.clipRect(W / 2f, 0f, W, H);
            c.drawBitmap(cv.bmp, cv.x, cv.y, bmpPaint);
            edgeShade(c, W / 2f, 1f, 1f - pd);
            c.restoreToCount(s);
        }
        // The bow: a quick squeeze, then it springs loose and floats away.
        if (t < BOW_POP_AT + BOW_POP_MS) {
            float scale, alpha, rot, lift;
            if (t < BOW_POP_AT) {
                float q = t / (float) BOW_POP_AT;
                scale = 1f - 0.07f * (float) Math.sin(Math.PI * q);
                alpha = 1f;
                rot = 0f;
                lift = 0f;
            } else {
                float q = (t - BOW_POP_AT) / (float) BOW_POP_MS;
                scale = 1f + 0.45f * Motion.easeOutCubic(q);
                alpha = (1f - q) * (1f - q);
                rot = 12f * q;
                lift = -60f * Motion.easeOutCubic(q);
            }
            int s = c.save();
            c.translate(0f, lift);
            c.rotate(rot, g.coverBowX, g.coverBowY);
            c.scale(scale, scale, g.coverBowX, g.coverBowY);
            bmpPaint.setAlpha(Math.round(alpha * 255f));
            c.drawBitmap(g.bow.bmp, g.bow.x, g.bow.y, bmpPaint);
            bmpPaint.setAlpha(255);
            c.restoreToCount(s);
        }
    }

    /** Soft shadow along the opening edge of a paper half; {@code dir} points into the paper. */
    private void edgeShade(Canvas c, float x, float dir, float a) {
        if (a <= 0.01f) {
            return;
        }
        float x2 = x + dir * 26f;
        fill.setShader(new LinearGradient(x, 0f, x2, 0f, Motion.withAlpha(0xFF3A2418, 0.28f * a), 0x003A2418, Shader.TileMode.CLAMP));
        c.drawRect(Math.min(x, x2), 0f, Math.max(x, x2), H, fill);
        fill.setShader(null);
    }

    private void drawCard(Canvas c, long now, long t, float dt) {
        GiftLayers.Layer b = g.base;
        c.drawBitmap(b.bmp, b.x, b.y, bmpPaint);

        // Dusk lifts as the lights come on, and is gone once the star is lit.
        int lit = 0;
        for (int i = 0; i < bulbPopAt.length; i++) {
            if (t >= bulbPopAt[i] && bulbPopAt[i] <= STAR_AT) {
                lit++;
            }
        }
        float dusk;
        if (t < STAR_AT) {
            dusk = 0.6f - 0.24f * lit / Math.max(1, bulbPopAt.length);
        } else {
            dusk = 0.36f * (1f - Motion.easeInOutSine(Motion.clamp((t - STAR_AT) / (float) DUSK_FADE_MS, 0f, 1f)));
        }
        if (dusk > 0.004f) {
            c.drawColor(Motion.withAlpha(0xFF0E1630, dusk));
        }

        drawBulbs(c, now, t, dt);
        drawStar(c, now, t);
        drawSettled(c, now);
        stepSnow(c, now, dt, t < SNOW_UP_AT ? 44 : 64, true);
        drawLetter(c, t);
        drawTag(c, now, t);
        drawSparkles(c, now, false);
        if (confetti.active()) {
            confetti.draw(c, now);
        }
        drawWish(c, now);
    }

    // ---- lights --------------------------------------------------------------------------

    private void drawBulbs(Canvas c, long now, long t, float dt) {
        if (relightAt > 0L && now >= relightAt) {
            for (int i = 0; i < bulbOn.length; i++) {
                bulbOn[i] = true;
                bulbPopAt[i] = t + i * 90L;
            }
            relightAt = 0L;
        }
        float boost = now < flickerUntil ? 1.3f : 1f;
        float sec = now / 1000f;
        for (int i = 0; i < bulbOn.length; i++) {
            long pt = bulbPopAt[i];
            if (t < pt) {
                continue;
            }
            float target = bulbOn[i] ? 1f : 0f;
            bulbLevel[i] += (target - bulbLevel[i]) * Math.min(1f, dt * 9f);
            float pop = Motion.clamp((t - pt) / 300f, 0f, 1f);
            float popScale = pop < 1f ? Motion.easeOutBack(pop) : 1f;
            float flash = pop < 1f ? (1f - pop) * 0.8f : 0f;
            float tw = 0.5f + 0.5f * (float) Math.sin(sec * bulbSpeed[i] + bulbPhase[i]);
            if (now < flickerUntil) {
                tw = rnd.nextFloat();
            }
            float level = bulbLevel[i] * popScale;
            if (level < 0.02f) {
                continue;
            }
            float r = 15f * (0.82f + 0.3f * tw + flash) * level * boost;
            drawSprite(c, glow, g.bulbX[i], g.bulbY[i], r, Math.min(1f, (0.62f + 0.38f * tw) * level));
            fill.setColor(Motion.withAlpha(0xFFFFFBE6, Math.min(1f, level)));
            c.drawCircle(g.bulbX[i], g.bulbY[i], 2.6f * Math.min(1.2f, level), fill);
        }
    }

    private void drawStar(Canvas c, long now, long t) {
        if (t < STAR_AT) {
            return;
        }
        float ign = Motion.clamp((t - STAR_AT) / 500f, 0f, 1f);
        float pulse = 0.88f + 0.12f * (float) Math.sin(now / 1000f * 1.4f);
        drawSprite(c, starGlow, g.starX, g.starY, 62f * (0.7f + 0.3f * ign) * pulse, ign * 0.95f);
        long since = t - STAR_AT;
        if (since < 1000L) {
            float p = since / 1000f;
            stroke.setColor(Motion.withAlpha(0xFFF2C655, (1f - p) * 0.75f));
            stroke.setStrokeWidth(3f * (1f - p) + 0.5f);
            c.drawCircle(g.starX, g.starY, 14f + 130f * Motion.easeOutCubic(p), stroke);
        }
        // Glint: at ignition, every few seconds, and when tapped.
        float gl = 0f;
        if (since < 900L) {
            gl = (float) Math.sin(Math.PI * since / 900f);
        } else if (introDone || since > 2000L) {
            long q = (since - 900L) % 6500L;
            if (q < 800L) {
                gl = (float) Math.sin(Math.PI * q / 800f) * 0.8f;
            }
        }
        if (glintAt >= 0L) {
            long q = now - glintAt;
            if (q < 800L) {
                gl = Math.max(gl, (float) Math.sin(Math.PI * q / 800f));
            } else {
                glintAt = -1L;
            }
        }
        if (gl > 0.02f) {
            float rot = (now / 40f) % 360f * 0.08f;
            drawRay(c, g.starX, g.starY, 120f * gl, rot, gl);
            drawRay(c, g.starX, g.starY, 120f * gl, rot + 90f, gl);
            drawRay(c, g.starX, g.starY, 60f * gl, rot + 45f, gl * 0.8f);
            drawRay(c, g.starX, g.starY, 60f * gl, rot + 135f, gl * 0.8f);
        }
    }

    private void drawRay(Canvas c, float x, float y, float halfLen, float deg, float a) {
        int s = c.save();
        c.rotate(deg, x, y);
        dst.set(x - halfLen, y - 4f, x + halfLen, y + 4f);
        bmpPaint.setAlpha(Math.round(Motion.clamp(a, 0f, 1f) * 255f));
        c.drawBitmap(ray, null, dst, bmpPaint);
        bmpPaint.setAlpha(255);
        c.restoreToCount(s);
    }

    // ---- letter --------------------------------------------------------------------------

    private void drawLetter(Canvas c, long t) {
        GiftLayers.Layer tx = g.text;
        RectF[] lines = g.lines;
        if (introDone || lines.length == 0) {
            c.drawBitmap(tx.bmp, tx.x, tx.y, bmpPaint);
            return;
        }
        // Title: fades up into place.
        float pt = Motion.clamp((t - TITLE_AT) / (float) TITLE_MS, 0f, 1f);
        if (pt > 0f) {
            float e = Motion.easeOutCubic(pt);
            int s = c.save();
            c.translate(0f, (1f - e) * 12f);
            drawTextPart(c, lines[0], lines[0].left, lines[0].right, e);
            c.restoreToCount(s);
        }
        // Body: each line is written out left to right with a soft leading edge.
        final float edge = 30f;
        for (int i = 1; i < lines.length; i++) {
            RectF r = lines[i];
            long at = LINE_AT + (i - 1) * LINE_STEP;
            if (t < at) {
                break;
            }
            float dur = Motion.clamp(r.width() / 0.27f, 600f, 1500f);
            float p = Motion.clamp((t - at) / dur, 0f, 1f);
            float head = r.left + (r.width() + edge) * Motion.easeInOutSine(p);
            float solid = Math.min(r.right, head - edge);
            if (solid > r.left) {
                drawTextPart(c, r, r.left, solid, 1f);
            }
            int slices = 6;
            for (int k = 0; k < slices; k++) {
                float x0 = head - edge + edge * k / slices;
                float x1 = head - edge + edge * (k + 1) / slices;
                x0 = Math.max(x0, r.left);
                x1 = Math.min(x1, r.right);
                if (x1 > x0) {
                    drawTextPart(c, r, x0, x1, 1f - (k + 0.5f) / slices);
                }
            }
        }
    }

    /** Draws the part of the letter inside line box {@code r} between x0 and x1. */
    private void drawTextPart(Canvas c, RectF r, float x0, float x1, float alpha) {
        GiftLayers.Layer tx = g.text;
        float top = Math.max(r.top, tx.y), bottom = Math.min(r.bottom, tx.y + tx.bmp.getHeight());
        x0 = Math.max(x0, tx.x);
        x1 = Math.min(x1, tx.x + tx.bmp.getWidth());
        if (x1 <= x0 || bottom <= top) {
            return;
        }
        src.set(Math.round(x0 - tx.x), Math.round(top - tx.y), Math.round(x1 - tx.x), Math.round(bottom - tx.y));
        dst.set(tx.x + src.left, tx.y + src.top, tx.x + src.right, tx.y + src.bottom);
        bmpPaint.setAlpha(Math.round(Motion.clamp(alpha, 0f, 1f) * 255f));
        c.drawBitmap(tx.bmp, src, dst, bmpPaint);
        bmpPaint.setAlpha(255);
    }

    // ---- tag -----------------------------------------------------------------------------

    private float tagAngle(long now, long t) {
        float a = (t - TAG_AT) / 1000f;
        float ang = -80f * (float) Math.exp(-1.2f * a) * (float) Math.cos(2 * Math.PI * a / 1.7f);
        // A breeze now and then once it has settled.
        if (a > 6f) {
            float q = (a - 6f) % 9.5f;
            ang += 3.2f * (float) Math.exp(-0.9f * q) * (float) Math.sin(2 * Math.PI * q / 1.7f);
        }
        if (tagKickAt >= 0L) {
            float q = (now - tagKickAt) / 1000f;
            if (q < 4f) {
                ang += tagKick * (float) Math.exp(-1.4f * q) * (float) Math.sin(2 * Math.PI * q / 1.7f);
            } else {
                tagKickAt = -1L;
            }
        }
        return ang;
    }

    private void drawTag(Canvas c, long now, long t) {
        if (t < TAG_AT) {
            return;
        }
        float fade = Motion.clamp((t - TAG_AT) / 160f, 0f, 1f);
        int alpha = Math.round(fade * 255f);
        int s = c.save();
        c.rotate(tagAngle(now, t), g.knotX, g.knotY);
        bmpPaint.setAlpha(alpha);
        c.drawBitmap(g.twine.bmp, g.twine.x, g.twine.y, bmpPaint);

        // Turning over: squeeze to edge-on, swap sides, open out again.
        boolean back = tagBack;
        float sx = 1f, lift = 1f;
        if (flipAt >= 0L) {
            float f = Motion.clamp((now - flipAt) / 650f, 0f, 1f);
            float ang = (float) Math.PI * Motion.easeInOutSine(f);
            sx = Math.abs((float) Math.cos(ang));
            lift = 1f + 0.08f * (float) Math.sin(ang);
            back = ang < Math.PI / 2 ? !tagBack : tagBack;
            if (f >= 1f) {
                flipAt = -1L;
            }
        }
        float cx = g.tag.centerX(), cy = g.tag.centerY();
        c.scale(Math.max(0.02f, sx) * lift, lift, cx, cy);
        GiftLayers.Layer side = back ? g.tagBack : g.tagFront;
        c.drawBitmap(side.bmp, side.x, side.y, bmpPaint);
        bmpPaint.setAlpha(255);
        if (back) {
            c.rotate(g.tagRot, g.tagRotCx, g.tagRotCy);
            drawNote(c, fade);
        }
        c.restoreToCount(s);
    }

    /** Little blessings for the back of the tag, two short lines each; a new one every turn. */
    private static final String[][] BLESSINGS = {
            {"灵感常来", "好梦常在"},
            {"今天也要", "好好吃饭"},
            {"愿你的作品", "都被看见"},
            {"慢慢来", "比较快"},
            {"累了就", "歇一会儿"},
            {"好运正在", "派送中"},
            {"所求皆如愿", "所行化坦途"},
            {"保持热爱", "奔赴山海"},
            {"天冷了", "记得加衣"},
            {"你很好", "不用怀疑"},
            {"平安喜乐", "岁岁无忧"},
            {"好事", "正在发生"},
            {"一切都会", "刚刚好"},
            {"愿你", "被温柔以待"},
            {"今晚的星星", "替我陪你"},
            {"新的一年", "万事胜意"},
    };
    private int blessing = -1;

    private void drawNote(Canvas c, float a) {
        RectF r = g.tagNote;
        float cx = r.centerX();
        String[] b = BLESSINGS[Math.max(0, blessing)];
        text.setTypeface(Fonts.kai);
        text.setColor(Motion.withAlpha(0xFF9B232A, a));
        float size = 16.5f;
        text.setTextSize(size);
        float widest = Math.max(text.measureText(b[0]), text.measureText(b[1]));
        if (widest > r.width() - 12f) {
            text.setTextSize(size * (r.width() - 12f) / widest);
        }
        c.drawText(b[0], cx, r.top + 24f, text);
        c.drawText(b[1], cx, r.top + 45f, text);
        text.setTypeface(Fonts.mono);
        text.setTextSize(9.5f);
        text.setColor(Motion.withAlpha(0xFFA07A46, a));
        c.drawText(noteStamp, cx, r.top + 64f, text);
    }

    /** Draws a different blessing from the last one. */
    private void nextBlessing() {
        int n = rnd.nextInt(BLESSINGS.length - (blessing >= 0 ? 1 : 0));
        if (blessing >= 0 && n >= blessing) {
            n++;
        }
        blessing = n;
    }

    /** The postmark under the blessing: when the present was unwrapped. */
    private void prepareNote(long openedWallMs) {
        Calendar o = Calendar.getInstance();
        o.setTimeInMillis(openedWallMs);
        noteStamp = String.format(java.util.Locale.ROOT, "拆封 %02d.%02d %02d:%02d",
                o.get(Calendar.MONTH) + 1, o.get(Calendar.DAY_OF_MONTH),
                o.get(Calendar.HOUR_OF_DAY), o.get(Calendar.MINUTE));
        blessing = -1;
        nextBlessing();
    }

    // ---- snow ----------------------------------------------------------------------------

    private void spawnFlake(boolean anywhere, boolean puff) {
        if (nf >= MAXF) {
            return;
        }
        int i = nf++;
        float r = rnd.nextFloat();
        int layer = r < 0.42f ? 0 : (r < 0.9f ? 1 : 2);
        flayer[i] = layer;
        fx[i] = rnd.nextFloat() * (W + 60f) - 30f;
        fy[i] = anywhere ? rnd.nextFloat() * H : -12f - rnd.nextFloat() * 20f;
        fvx[i] = 0f;
        fmelt[i] = 0f;
        fph[i] = rnd.nextFloat() * 6.283f;
        ffreq[i] = 0.5f + rnd.nextFloat() * 0.8f;
        if (layer == 0) {
            fsize[i] = 1.5f + rnd.nextFloat() * 0.9f;
            fvy[i] = 16f + rnd.nextFloat() * 12f;
            famp[i] = 8f + rnd.nextFloat() * 8f;
            falpha[i] = 0.6f;
        } else if (layer == 1) {
            fsize[i] = 2.5f + rnd.nextFloat() * 1.2f;
            fvy[i] = 30f + rnd.nextFloat() * 20f;
            famp[i] = 12f + rnd.nextFloat() * 12f;
            falpha[i] = 0.92f;
        } else {
            fsize[i] = 6f + rnd.nextFloat() * 2.5f;
            fvy[i] = 52f + rnd.nextFloat() * 22f;
            famp[i] = 16f + rnd.nextFloat() * 14f;
            falpha[i] = 0.85f;
        }
    }

    private void spawnPuff(float x, float y) {
        if (nf >= MAXF) {
            return;
        }
        int i = nf++;
        flayer[i] = 3;
        fx[i] = x;
        fy[i] = y;
        fvx[i] = (rnd.nextFloat() - 0.5f) * 70f;
        fvy[i] = -30f - rnd.nextFloat() * 50f;
        fph[i] = rnd.nextFloat() * 6.283f;
        ffreq[i] = 0.8f + rnd.nextFloat();
        famp[i] = 10f;
        fsize[i] = 2.2f + rnd.nextFloat() * 1.4f;
        falpha[i] = 0.95f;
        fmelt[i] = 0f;
    }

    private void stepSnow(Canvas c, long now, float dt, int target, boolean ground) {
        int level = ScenePage.fxLevel;
        if (level == 1) {
            target = target * 3 / 5;
        } else if (level == 0) {
            target = target / 3;
        }
        int base = 0;
        for (int i = 0; i < nf; i++) {
            if (flayer[i] != 3) {
                base++;
            }
        }
        if (base < target && rnd.nextFloat() < 0.6f) {
            spawnFlake(false, false);
        }
        float sec = now / 1000f;
        int i = 0;
        while (i < nf) {
            int layer = flayer[i];
            float prevY = fy[i];
            if (layer == 3) {
                fvy[i] = Math.min(46f, fvy[i] + 170f * dt);
                fvx[i] *= 1f - 1.5f * dt;
            }
            fy[i] += fvy[i] * dt;
            fx[i] += ((float) Math.cos(fph[i] + sec * ffreq[i]) * famp[i] + 5f + fvx[i]) * dt;
            boolean remove = fy[i] > H + 12f || fx[i] < -40f || fx[i] > W + 40f;
            if (ground && !remove && (layer == 1 || layer == 3)) {
                if (fmelt[i] > 0f) {
                    fmelt[i] -= dt * 2.5f;
                    fy[i] = prevY;
                    if (fmelt[i] <= 0f) {
                        remove = true;
                    }
                } else if (fy[i] >= g.groundAt(fx[i])) {
                    fmelt[i] = 1f;
                } else if (layer == 1 && fvy[i] > 0f && rnd.nextFloat() < 0.3f) {
                    trySettle(i, prevY, now);
                    if (fx[i] == -999f) {
                        remove = true;
                    }
                }
            }
            if (remove) {
                removeFlake(i);
                continue;
            }
            float a = falpha[i] * (fmelt[i] > 0f ? fmelt[i] : 1f);
            Bitmap sp = layer == 2 ? crystal : (layer == 0 ? dotSmall : dotMid);
            drawSprite(c, sp, fx[i], fy[i], fsize[i] * (layer == 2 ? 1f : 1.6f), a);
            i++;
        }
    }

    /** A flake crossing a bough may come to rest on it. */
    private void trySettle(int i, float prevY, long now) {
        if (ns >= MAXS) {
            return;
        }
        for (float[] b : g.boughs) {
            float by = b[2];
            if (prevY < by && fy[i] >= by && fx[i] > b[0] && fx[i] < b[1]) {
                sx[ns] = fx[i];
                sy[ns] = by - 1.5f;
                sborn[ns] = now;
                ns++;
                fx[i] = -999f;
                return;
            }
        }
    }

    private void drawSettled(Canvas c, long now) {
        int i = 0;
        while (i < ns) {
            float age = (now - sborn[i]) / 1000f;
            if (age > 11f) {
                ns--;
                sx[i] = sx[ns];
                sy[i] = sy[ns];
                sborn[i] = sborn[ns];
                continue;
            }
            float a = age < 8f ? 1f : 1f - (age - 8f) / 3f;
            drawSprite(c, dotMid, sx[i], sy[i], 3.6f, a);
            i++;
        }
    }

    private void removeFlake(int i) {
        int j = --nf;
        fx[i] = fx[j];
        fy[i] = fy[j];
        fvy[i] = fvy[j];
        fvx[i] = fvx[j];
        famp[i] = famp[j];
        fph[i] = fph[j];
        ffreq[i] = ffreq[j];
        fsize[i] = fsize[j];
        falpha[i] = falpha[j];
        flayer[i] = flayer[j];
        fmelt[i] = fmelt[j];
    }

    // ---- sparkles ------------------------------------------------------------------------

    private void addSparkle(float x, float y, float size, long life, long now) {
        if (np >= MAXP) {
            return;
        }
        px[np] = x;
        py[np] = y;
        psz[np] = size;
        pborn[np] = now;
        plife[np] = life;
        np++;
    }

    private void drawSparkles(Canvas c, long now, boolean ambient) {
        if (ambient && np < 7 && rnd.nextFloat() < 0.08f) {
            addSparkle(30f + rnd.nextFloat() * (W - 60f), 20f + rnd.nextFloat() * (H - 90f),
                    7f + rnd.nextFloat() * 6f, 1500L + rnd.nextInt(700), now);
        }
        int i = 0;
        while (i < np) {
            float p = (now - pborn[i]) / (float) plife[i];
            if (p >= 1f) {
                np--;
                px[i] = px[np];
                py[i] = py[np];
                psz[i] = psz[np];
                pborn[i] = pborn[np];
                plife[i] = plife[np];
                continue;
            }
            float k = (float) Math.sin(Math.PI * p);
            int s = c.save();
            c.translate(px[i], py[i]);
            c.rotate(p * 40f);
            c.scale(psz[i] * k, psz[i] * k);
            fill.setColor(Motion.withAlpha(0xFFE8BE5C, 0.9f * k));
            c.drawPath(star4, fill);
            c.restoreToCount(s);
            i++;
        }
    }

    // ---- wish ----------------------------------------------------------------------------

    private void drawWish(Canvas c, long now) {
        if (wishing) {
            float age = (now - wishAt) / 1000f;
            float grow = Motion.easeOutBack(Motion.clamp(age / 0.5f, 0f, 1f));
            float pulse = 1f + 0.12f * (float) Math.sin(age * 7f);
            // The room goes a little dark, like a wish made at night.
            c.drawColor(Motion.withAlpha(0xFF0E1630, 0.3f * Motion.clamp(age / 0.5f, 0f, 1f)));
            drawSprite(c, starGlow, wishX, wishY, 46f * grow * pulse, 0.95f);
            int s = c.save();
            c.translate(wishX, wishY);
            c.scale(9f * grow, 9f * grow);
            fill.setColor(0xFFFFF6D8);
            c.drawPath(star4, fill);
            c.restoreToCount(s);
            label(c, "许个愿吧……", wishX, wishY > 110f ? wishY - 62f : wishY + 62f, Motion.clamp(age / 0.4f, 0f, 1f));
        }
        if (meteorAt >= 0L) {
            float p = (now - meteorAt) / 1100f;
            if (p >= 1f) {
                meteorAt = -1L;
                wishDoneAt = now;
            } else {
                float e = p * p;
                float hx = meteorX + 760f * e, hy = meteorY - 560f * e;
                float tailX = hx - 150f * (0.3f + p), tailY = hy + 110f * (0.3f + p);
                stroke.setStrokeWidth(4f);
                stroke.setStrokeCap(Paint.Cap.ROUND);
                stroke.setShader(new LinearGradient(hx, hy, tailX, tailY, 0xFFFFF2C2, 0x00F6C85F, Shader.TileMode.CLAMP));
                c.drawLine(hx, hy, tailX, tailY, stroke);
                stroke.setShader(null);
                drawSprite(c, starGlow, hx, hy, 30f, 1f);
            }
        }
        if (wishDoneAt >= 0L) {
            float q = (now - wishDoneAt) / 2600f;
            if (q >= 1f) {
                wishDoneAt = -1L;
            } else {
                float a = q < 0.2f ? q / 0.2f : (q > 0.75f ? (1f - q) / 0.25f : 1f);
                label(c, "愿望已经收到啦 ✨", 510f, 40f, a);
            }
        }
    }

    /** A line of text on a small paper label centred on (x, y). */
    private void label(Canvas c, String s, float x, float y, float a) {
        text.setTypeface(Fonts.kai);
        text.setTextSize(22f);
        float hw = text.measureText(s) / 2f + 18f;
        x = Motion.clamp(x, hw + 8f, W - hw - 8f);
        dst.set(x - hw, y - 19f, x + hw, y + 19f);
        fill.setColor(Motion.withAlpha(0xFF000000, 0.16f * a));
        dst.offset(0f, 2f);
        c.drawRoundRect(dst, 19f, 19f, fill);
        dst.offset(0f, -2f);
        fill.setColor(Motion.withAlpha(0xFFFFFDF8, 0.96f * a));
        c.drawRoundRect(dst, 19f, 19f, fill);
        stroke.setStrokeWidth(1.2f);
        stroke.setColor(Motion.withAlpha(0xFFC9A45A, a));
        c.drawRoundRect(dst, 19f, 19f, stroke);
        text.setColor(Motion.withAlpha(0xFF8E1E25, a));
        c.drawText(s, x, y + 7.5f, text);
    }

    // ---- touch ---------------------------------------------------------------------------

    private final Runnable wishStart = new Runnable() {
        @Override
        public void run() {
            if (!moved && phase == OPENED) {
                wishing = true;
                wishAt = SystemClock.uptimeMillis();
                lastInteractAt = wishAt;
                invalidate();
            }
        }
    };

    @SuppressLint("ClickableViewAccessibility")
    @Override
    public boolean onTouchEvent(MotionEvent e) {
        if (g == null) {
            return false;
        }
        float x = e.getX() * W / Math.max(1, getWidth());
        float y = e.getY() * H / Math.max(1, getHeight());
        long now = SystemClock.uptimeMillis();
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                downAt = now;
                downX = x;
                downY = y;
                moved = false;
                wishing = false;
                if (phase == OPENED && now - openAt > DOOR_AT + DOOR_MS) {
                    removeCallbacks(wishStart);
                    postDelayed(wishStart, 550L);
                }
                return true;
            case MotionEvent.ACTION_MOVE:
                if (Math.abs(x - downX) > 18f || Math.abs(y - downY) > 18f) {
                    moved = true;
                    if (!wishing) {
                        removeCallbacks(wishStart);
                    }
                }
                if (wishing) {
                    wishX = x;
                    wishY = y;
                }
                return true;
            case MotionEvent.ACTION_UP:
                removeCallbacks(wishStart);
                if (wishing) {
                    wishing = false;
                    meteorAt = now;
                    meteorX = wishX;
                    meteorY = wishY;
                    lastInteractAt = now;
                    Sfx.get().play(Sfx.SPARKLE, 1.5f, 45);
                } else if (!moved) {
                    tap(x, y, now);
                }
                invalidate();
                return true;
            case MotionEvent.ACTION_CANCEL:
                removeCallbacks(wishStart);
                wishing = false;
                return true;
            default:
                return true;
        }
    }

    @Override
    public boolean performClick() {
        return super.performClick();
    }

    private void tap(float x, float y, long now) {
        if (phase == COVER) {
            open(now);
            return;
        }
        long t = now - openAt;
        if (t < DOOR_AT + DOOR_MS) {
            return;
        }
        lastInteractAt = now;
        // The tag.
        if (t > TAG_AT + 1200L) {
            RectF tg = g.tag;
            if (x > tg.left - 14f && x < tg.right + 14f && y > tg.top - 10f && y < tg.bottom + 10f && flipAt < 0L) {
                tagBack = !tagBack;
                if (tagBack) {
                    nextBlessing();
                }
                flipAt = now;
                tagKick = 6f;
                tagKickAt = now;
                Sfx.get().play(Sfx.BOOP, tagBack ? 1.15f : 0.95f, 40);
                return;
            }
        }
        // The star.
        if (t > STAR_AT && dist(x, y, g.starX, g.starY) < g.starR + 26f) {
            glintAt = now;
            confetti.burst(g.starX, g.starY, 24, 30f,
                    new int[]{0xFFF2C655, 0xFFE8A93A, 0xFFC93238, 0xFFFFF3C8, 0xFF2F7A50}, H);
            Sfx.get().play(Sfx.SPARKLE, 1f, 50);
            return;
        }
        // A light.
        for (int i = 0; i < bulbOn.length; i++) {
            if (t >= bulbPopAt[i] && dist(x, y, g.bulbX[i], g.bulbY[i]) < 20f) {
                bulbOn[i] = !bulbOn[i];
                Sfx.get().play(Sfx.TICK, bulbOn[i] ? 1.3f : 0.85f, 45);
                boolean anyOn = false;
                for (boolean on : bulbOn) {
                    anyOn |= on;
                }
                if (!anyOn) {
                    relightAt = now + 900L;
                }
                return;
            }
        }
        // The tree: shake the snow off.
        if (g.tree.contains(x, y)) {
            for (int i = 0; i < ns; i++) {
                spawnPuff(sx[i], sy[i]);
            }
            ns = 0;
            for (float[] b : g.boughs) {
                for (int k = 0; k < 3; k++) {
                    spawnPuff(b[0] + rnd.nextFloat() * 22f, b[2] - 2f);
                    spawnPuff(b[1] - rnd.nextFloat() * 22f, b[2] - 2f);
                }
            }
            flickerUntil = now + 450L;
            Sfx.get().play(Sfx.SPARKLE, 0.75f, 35);
            return;
        }
        // Anywhere else: a few sparkles under the finger.
        for (int k = 0; k < 4; k++) {
            addSparkle(x + (rnd.nextFloat() - 0.5f) * 50f, y + (rnd.nextFloat() - 0.5f) * 40f,
                    6f + rnd.nextFloat() * 5f, 700L + rnd.nextInt(400), now);
        }
    }

    private void open(long now) {
        phase = OPENED;
        openAt = now;
        np = 0;
        lastInteractAt = now;
        long opened = listener != null ? listener.onGiftOpened() : System.currentTimeMillis();
        openedWall = opened > 0L ? opened : System.currentTimeMillis();
        prepareNote(openedWall);
        Sfx.get().play(Sfx.POP, 0.9f, 45);
        invalidate();
    }

    private static float dist(float x0, float y0, float x1, float y1) {
        float dx = x0 - x1, dy = y0 - y1;
        return (float) Math.sqrt(dx * dx + dy * dy);
    }

    // ---- sprites -------------------------------------------------------------------------

    private void drawSprite(Canvas c, Bitmap b, float x, float y, float r, float a) {
        if (a <= 0.01f || r <= 0.1f) {
            return;
        }
        dst.set(x - r, y - r, x + r, y + r);
        bmpPaint.setAlpha(Math.round(Motion.clamp(a, 0f, 1f) * 255f));
        c.drawBitmap(b, null, dst, bmpPaint);
        bmpPaint.setAlpha(255);
    }

    private void ensureSprites() {
        if (glow != null) {
            return;
        }
        dotSmall = dot(8, 0x30A6B2C4);
        dotMid = dot(12, 0x48A6B2C4);
        crystal = crystal(28);
        glow = radial(64, new int[]{0xF0FFF7D8, 0xC8FFDC78, 0x48F8C852, 0x00F8C852}, new float[]{0f, 0.22f, 0.6f, 1f});
        starGlow = radial(128, new int[]{0xF0FFF2B8, 0x90FFD966, 0x30F6C85F, 0x00F6C85F}, new float[]{0f, 0.2f, 0.55f, 1f});
        ray = Bitmap.createBitmap(160, 8, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(ray);
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        p.setShader(new LinearGradient(0, 0, 160, 0, new int[]{0x00FFF3C0, 0xFFFFF7DA, 0x00FFF3C0}, null, Shader.TileMode.CLAMP));
        Path d = new Path();
        d.moveTo(0, 4);
        d.lineTo(80, 0.5f);
        d.lineTo(160, 4);
        d.lineTo(80, 7.5f);
        d.close();
        c.drawPath(d, p);
    }

    /** A soft white snow dot with a faint cool rim so it reads on the cream paper too. */
    private static Bitmap dot(int size, int rim) {
        Bitmap b = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(b);
        float r = size / 2f;
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        p.setShader(new RadialGradient(r, r, r, new int[]{0xFFFFFFFF, 0xF0FFFFFF, 0x00FFFFFF},
                new float[]{0f, 0.55f, 1f}, Shader.TileMode.CLAMP));
        c.drawCircle(r, r, r, p);
        Paint s = new Paint(Paint.ANTI_ALIAS_FLAG);
        s.setStyle(Paint.Style.STROKE);
        s.setStrokeWidth(1f);
        s.setColor(rim);
        c.drawCircle(r, r, r * 0.62f, s);
        return b;
    }

    private static Bitmap crystal(int size) {
        Bitmap b = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(b);
        float r = size / 2f;
        Paint shadow = new Paint(Paint.ANTI_ALIAS_FLAG);
        shadow.setStyle(Paint.Style.STROKE);
        shadow.setStrokeCap(Paint.Cap.ROUND);
        shadow.setStrokeWidth(3.2f);
        shadow.setColor(0x50A0AABB);
        Paint line = new Paint(shadow);
        line.setStrokeWidth(1.7f);
        line.setColor(0xFFFFFFFF);
        for (Paint p : new Paint[]{shadow, line}) {
            for (int k = 0; k < 3; k++) {
                double a = k * Math.PI / 3;
                float dx = (float) Math.cos(a) * (r - 3f), dy = (float) Math.sin(a) * (r - 3f);
                c.drawLine(r - dx, r - dy, r + dx, r + dy, p);
                for (int sgn = -1; sgn <= 1; sgn += 2) {
                    float bx = r + sgn * dx * 0.6f, by = r + sgn * dy * 0.6f;
                    for (int q = -1; q <= 1; q += 2) {
                        double ba = a + (sgn > 0 ? 0 : Math.PI) + q * 0.8;
                        c.drawLine(bx, by, bx + (float) Math.cos(ba) * r * 0.3f, by + (float) Math.sin(ba) * r * 0.3f, p);
                    }
                }
            }
        }
        return b;
    }

    private static Bitmap radial(int size, int[] colors, float[] stops) {
        Bitmap b = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(b);
        float r = size / 2f;
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        p.setShader(new RadialGradient(r, r, r, colors, stops, Shader.TileMode.CLAMP));
        c.drawCircle(r, r, r, p);
        return b;
    }

    /** A four-point sparkle of radius 1, for scaling. */
    private void buildStar4() {
        star4.reset();
        star4.moveTo(0f, -1f);
        star4.quadTo(0.12f, -0.12f, 1f, 0f);
        star4.quadTo(0.12f, 0.12f, 0f, 1f);
        star4.quadTo(-0.12f, 0.12f, -1f, 0f);
        star4.quadTo(-0.12f, -0.12f, 0f, -1f);
        star4.close();
    }
}
