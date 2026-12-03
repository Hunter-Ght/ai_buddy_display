package com.lx04.aicompanion;

import android.graphics.Color;

/** Easing curves, a damped spring and colour helpers shared by the animated scene pages. */
final class Motion {
    private Motion() {
    }

    static float clamp(float v, float lo, float hi) {
        return v < lo ? lo : (v > hi ? hi : v);
    }

    static float lerp(float a, float b, float t) {
        return a + (b - a) * t;
    }

    /** Progress 0..1 of an animation that starts {@code delayMs} after {@code startMs}. */
    static float progress(long nowMs, long startMs, long delayMs, long durationMs) {
        return clamp((nowMs - startMs - delayMs) / (float) durationMs, 0f, 1f);
    }

    static float easeOutCubic(float t) {
        float u = 1f - t;
        return 1f - u * u * u;
    }

    static float easeOutQuint(float t) {
        float u = 1f - t;
        return 1f - u * u * u * u * u;
    }

    static float easeInOutSine(float t) {
        return (float) (-(Math.cos(Math.PI * t) - 1) / 2);
    }

    /** Overshoots slightly before settling, like a pop. */
    static float easeOutBack(float t) {
        final float c1 = 1.70158f;
        final float c3 = c1 + 1f;
        float u = t - 1f;
        return 1f + c3 * u * u * u + c1 * u * u;
    }

    static int withAlpha(int color, float alpha) {
        int a = Math.round(Color.alpha(color) * clamp(alpha, 0f, 1f));
        return (color & 0x00FFFFFF) | (a << 24);
    }

    static int mix(int a, int b, float t) {
        t = clamp(t, 0f, 1f);
        int r = Math.round(Color.red(a) + (Color.red(b) - Color.red(a)) * t);
        int g = Math.round(Color.green(a) + (Color.green(b) - Color.green(a)) * t);
        int bl = Math.round(Color.blue(a) + (Color.blue(b) - Color.blue(a)) * t);
        int al = Math.round(Color.alpha(a) + (Color.alpha(b) - Color.alpha(a)) * t);
        return Color.argb(al, r, g, bl);
    }

    static int parseColor(String hex, int fallback) {
        if (hex == null || hex.isEmpty()) {
            return fallback;
        }
        try {
            return Color.parseColor(hex);
        } catch (IllegalArgumentException e) {
            return fallback;
        }
    }

    static boolean isLight(int color) {
        return (0.299f * Color.red(color) + 0.587f * Color.green(color) + 0.114f * Color.blue(color)) > 140f;
    }

    /**
     * Critically-tunable damped spring integrated with a fixed small step, so it behaves the same
     * at 30 and 60 fps. Used for page settling, squash-and-stretch and hops.
     */
    static final class Spring {
        float value;
        float velocity;
        float target;
        float stiffness;
        float damping;

        Spring(float value, float stiffness, float damping) {
            this.value = value;
            this.target = value;
            this.stiffness = stiffness;
            this.damping = damping;
        }

        /** Advances by {@code dtSec}; returns true while still moving. */
        boolean step(float dtSec) {
            float remaining = Math.min(dtSec, 0.064f);
            while (remaining > 0f) {
                float h = Math.min(remaining, 0.004f);
                float force = -stiffness * (value - target) - damping * velocity;
                velocity += force * h;
                value += velocity * h;
                remaining -= h;
            }
            if (Math.abs(velocity) < 0.0005f && Math.abs(value - target) < 0.0005f) {
                value = target;
                velocity = 0f;
                return false;
            }
            return true;
        }

        boolean atRest() {
            return velocity == 0f && value == target;
        }

        void snap(float v) {
            value = v;
            target = v;
            velocity = 0f;
        }
    }
}
