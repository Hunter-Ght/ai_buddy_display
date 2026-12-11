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
    /**
     * The time animations should be computed for: while a frame is being animated or drawn, the
     * display's vsync time for that frame (so motion advances by exactly one refresh per frame,
     * however late in the frame the drawing starts); otherwise plain uptime. Same clock as
     * {@link android.os.SystemClock#uptimeMillis()}.
     */
    static long frameNow() {
        return android.view.animation.AnimationUtils.currentAnimationTimeMillis();
    }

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

    // ---- shared tap feel ---------------------------------------------------------------------
    // Every pressable thing uses the same rhythm: it sinks quickly and firmly under the finger
    // (scale 1 - PRESS_DEPTH · value), then springs back with a small overshoot on release.

    static final float PRESS_DEPTH = 0.05f;

    /** A press spring at rest (value 0 = up, 1 = fully pressed). */
    static Spring pressSpring() {
        return new Spring(0f, 900f, 40f);
    }

    static void pressDown(Spring s) {
        s.stiffness = 900f;
        s.damping = 40f;
        s.target = 1f;
    }

    /** Release with a little bounce past rest. */
    static void pressUp(Spring s) {
        s.stiffness = 520f;
        s.damping = 15f;
        s.target = 0f;
    }

    /** Scale of a pressable element for press value {@code v}. */
    static float pressScale(float v) {
        return 1f - PRESS_DEPTH * v;
    }

    /**
     * A heartbeat: two quick beats then a rest, 0..1, period {@code periodMs}. Used for things
     * that need attention (a quota running out) without a constant wobble.
     */
    static float heartbeat(long now, long periodMs) {
        float t = (now % periodMs) / (float) periodMs;
        float a = beat(t, 0.0f, 0.07f);
        float b = beat(t, 0.16f, 0.07f) * 0.7f;
        return Math.max(a, b);
    }

    private static float beat(float t, float at, float width) {
        float d = (t - at) / width;
        return d < 0f || d > 1f ? 0f : (float) Math.sin(Math.PI * d);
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
            float before = value;
            float remaining = Math.min(dtSec, 0.064f);
            while (remaining > 0f) {
                float h = Math.min(remaining, 0.004f);
                float force = -stiffness * (value - target) - damping * velocity;
                velocity += force * h;
                value += velocity * h;
                remaining -= h;
            }
            // At large values (a train at x = 382) float steps can stall a hair from the target
            // with a velocity that never decays: no progress and close enough counts as rest.
            if ((Math.abs(velocity) < 0.0005f && Math.abs(value - target) < 0.0005f)
                    || (value == before && dtSec > 0f && Math.abs(value - target) < 0.01f)) {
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
