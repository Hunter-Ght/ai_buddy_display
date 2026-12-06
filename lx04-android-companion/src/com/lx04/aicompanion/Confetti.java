package com.lx04.aicompanion;

import android.graphics.Canvas;
import android.graphics.Paint;

import java.util.Random;

/**
 * A short celebration: small paper bits thrown up from a point, tumbling down under gravity.
 * Fixed pool, no allocation while running, plain rect draws (one per bit). Honours the effects
 * tier: fewer bits on a struggling speaker, none at all on the lowest tier.
 */
final class Confetti {
    private static final int MAX = 28;
    private final float[] x = new float[MAX];
    private final float[] y = new float[MAX];
    private final float[] vx = new float[MAX];
    private final float[] vy = new float[MAX];
    private final float[] rot = new float[MAX];
    private final float[] vr = new float[MAX];
    private final float[] w = new float[MAX];
    private final float[] life = new float[MAX];
    private final int[] color = new int[MAX];
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Random random = new Random();
    private int count;
    private long last;
    /** Bits below this line are dropped (keeps them off the rest of the layout). */
    private float floor = 480f;

    /** Throws {@code n} bits up from (cx, cy) in the given colours. */
    void burst(float cx, float cy, int n, float spread, int[] colors, float floorY) {
        int level = ScenePage.fxLevel;
        if (level == 0) {
            return;
        }
        if (level == 1) {
            n = n / 2;
        }
        floor = floorY;
        for (int k = 0; k < n && count < MAX; k++) {
            int i = count++;
            x[i] = cx + (random.nextFloat() - 0.5f) * spread;
            y[i] = cy;
            double a = Math.toRadians(-90 + (random.nextFloat() - 0.5f) * 110);
            float sp = 260f + random.nextFloat() * 320f;
            vx[i] = (float) Math.cos(a) * sp;
            vy[i] = (float) Math.sin(a) * sp;
            rot[i] = random.nextFloat() * 360f;
            vr[i] = (random.nextFloat() - 0.5f) * 900f;
            w[i] = 5f + random.nextFloat() * 5f;
            life[i] = 1.1f + random.nextFloat() * 0.5f;
            color[i] = colors[random.nextInt(colors.length)];
        }
        last = 0L;
    }

    boolean active() {
        return count > 0;
    }

    /** Steps and draws; true while bits remain. */
    boolean draw(Canvas c, long now) {
        if (count == 0) {
            return false;
        }
        float dt = last == 0L ? 0.016f : Math.min(0.05f, (now - last) / 1000f);
        last = now;
        int i = 0;
        while (i < count) {
            life[i] -= dt;
            vy[i] += 900f * dt;
            vx[i] *= 1f - 1.6f * dt;
            x[i] += vx[i] * dt;
            y[i] += vy[i] * dt;
            rot[i] += vr[i] * dt;
            if (life[i] <= 0f || y[i] > floor) {
                remove(i);
                continue;
            }
            float a = Math.min(1f, life[i] / 0.35f);
            paint.setColor(Motion.withAlpha(color[i], a));
            // A flat bit seen turning: its height follows the spin, which reads as tumbling.
            float h = w[i] * 0.55f * Math.abs((float) Math.cos(Math.toRadians(rot[i] * 1.7f)));
            int save = c.save();
            c.rotate(rot[i], x[i], y[i]);
            c.drawRect(x[i] - w[i] / 2f, y[i] - h / 2f - 0.5f, x[i] + w[i] / 2f, y[i] + h / 2f + 0.5f, paint);
            c.restoreToCount(save);
            i++;
        }
        if (count == 0) {
            last = 0L;
        }
        return count > 0;
    }

    private void remove(int i) {
        int j = --count;
        x[i] = x[j];
        y[i] = y[j];
        vx[i] = vx[j];
        vy[i] = vy[j];
        rot[i] = rot[j];
        vr[i] = vr[j];
        w[i] = w[j];
        life[i] = life[j];
        color[i] = color[j];
    }

    void clear() {
        count = 0;
        last = 0L;
    }
}
