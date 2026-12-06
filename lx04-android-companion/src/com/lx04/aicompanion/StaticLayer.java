package com.lx04.aicompanion;

import android.graphics.Canvas;
import android.util.Log;
import android.view.View;

import java.lang.reflect.Method;

/**
 * A recorded drawing kept on the GPU: the parts of a page that only change with data (card,
 * text, lists, rings) are recorded once and then only composited each frame, while the buddy and
 * small effects keep animating on top. Saves most of a frame's main-thread work on this speaker.
 *
 * <p>Android 8.1 has no public API for this (android.graphics.RenderNode is public from API 29),
 * so the platform's own {@code android.view.RenderNode} is used through reflection. If anything
 * is missing or throws, {@link #available()} turns false for good and pages draw everything live,
 * exactly as before.
 */
final class StaticLayer {
    private static final String TAG = "LX04Layer";
    private static final int LAYER_TYPE_HARDWARE = View.LAYER_TYPE_HARDWARE;

    private static volatile boolean ok;
    private static Method create;
    private static Method start;
    private static Method end;
    private static Method isValid;
    private static Method setBounds;
    private static Method setLayerType;
    private static Method drawRenderNode;
    private static Method destroy;
    private static Method setAlpha;

    static {
        try {
            Class<?> rn = Class.forName("android.view.RenderNode");
            Class<?> dlc = Class.forName("android.view.DisplayListCanvas");
            create = rn.getMethod("create", String.class, View.class);
            start = rn.getMethod("start", int.class, int.class);
            end = rn.getMethod("end", dlc);
            isValid = rn.getMethod("isValid");
            setBounds = rn.getMethod("setLeftTopRightBottom", int.class, int.class, int.class, int.class);
            setLayerType = rn.getMethod("setLayerType", int.class);
            drawRenderNode = dlc.getMethod("drawRenderNode", rn);
            try {
                setAlpha = rn.getMethod("setAlpha", float.class);
            } catch (NoSuchMethodException e) {
                setAlpha = null;
            }
            try {
                destroy = rn.getMethod("destroy");
            } catch (NoSuchMethodException e) {
                destroy = null;
            }
            ok = true;
        } catch (Throwable t) {
            ok = false;
            Log.i(TAG, "static layers unavailable, drawing live: " + t);
        }
    }

    static boolean available() {
        return ok;
    }

    private static void disable(Throwable t) {
        if (ok) {
            ok = false;
            Log.w(TAG, "static layers disabled, drawing live", t);
        }
    }

    private final View owner;
    private final String name;
    private Object node;
    private int w;
    private int h;
    private float alpha = 1f;

    StaticLayer(View owner) {
        this(owner, "lx04-static");
    }

    StaticLayer(View owner, String name) {
        this.owner = owner;
        this.name = name;
    }

    /** Whether the layer can be faded for free (composited with alpha on the GPU). */
    static boolean canFade() {
        return ok && setAlpha != null;
    }

    /** GPU-side opacity of the recording; no re-record, no offscreen pass. */
    void setAlpha(float a) {
        if (!ok || node == null || setAlpha == null) {
            return;
        }
        try {
            setAlpha.invoke(node, a);
            alpha = a;
        } catch (Throwable t) {
            disable(t);
        }
    }

    /** Starts recording at {@code width}×{@code height}; null when layers are unavailable. */
    Canvas begin(int width, int height) {
        if (!ok) {
            return null;
        }
        try {
            if (node == null) {
                node = create.invoke(null, name, owner);
                alpha = 1f;
                setLayerType.invoke(node, LAYER_TYPE_HARDWARE);
            }
            if (width != w || height != h) {
                setBounds.invoke(node, 0, 0, width, height);
                w = width;
                h = height;
            }
            return (Canvas) start.invoke(node, width, height);
        } catch (Throwable t) {
            disable(t);
            return null;
        }
    }

    void finish(Canvas recording) {
        if (recording == null) {
            return;
        }
        try {
            end.invoke(node, recording);
        } catch (Throwable t) {
            disable(t);
        }
    }

    /** True when there is a recording for this size that can be drawn. */
    boolean ready(int width, int height) {
        if (!ok || node == null || width != w || height != h) {
            return false;
        }
        try {
            return (Boolean) isValid.invoke(node);
        } catch (Throwable t) {
            disable(t);
            return false;
        }
    }

    /** Draws the recording into a hardware-accelerated canvas; false if it could not. */
    boolean draw(Canvas c) {
        if (!ok || node == null || !c.isHardwareAccelerated()) {
            return false;
        }
        try {
            drawRenderNode.invoke(c, node);
            return true;
        } catch (Throwable t) {
            disable(t);
            return false;
        }
    }

    void release() {
        Object n = node;
        node = null;
        w = h = 0;
        if (n != null && destroy != null) {
            try {
                destroy.invoke(n);
            } catch (Throwable ignored) {
            }
        }
    }
}
