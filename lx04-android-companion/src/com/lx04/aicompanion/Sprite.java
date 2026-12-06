package com.lx04.aicompanion;

import android.graphics.Canvas;
import android.graphics.RectF;
import android.view.View;

/**
 * One element of a page (a card, a list row, a ring) recorded once into its own GPU layer and
 * then only moved: translate, scale and fade are applied when the layer is composited, so an
 * element can slide, flip, pop or fly across the screen for the cost of a texture blit instead
 * of redrawing its text every frame. The content is re-recorded only when its key changes.
 *
 * <p>The painter draws in page space, exactly as it would without layers. Without platform
 * layers (or on a software canvas) it is simply called live each frame under the same
 * transform, so the result looks the same, it just costs more.
 */
final class Sprite {
    /** Draws element {@code id} in page coordinates. */
    interface Painter {
        void paint(Canvas c, int id);
    }

    private final StaticLayer layer;
    private final int id;
    private long key = Long.MIN_VALUE;
    /** Margin around the element for things that spill over (a stroke, a glow). */
    private final int pad;

    Sprite(View owner, String name, int id, int pad) {
        this.layer = new StaticLayer(owner, name);
        this.id = id;
        this.pad = pad;
    }

    /** Forgets the recording, so the next draw records again. */
    void invalidate() {
        key = Long.MIN_VALUE;
    }

    /**
     * Draws the element whose untransformed box is {@code box} (page space), scaled by
     * {@code sx}/{@code sy} around ({@code px}, {@code py}), then moved by ({@code tx},
     * {@code ty}), faded to {@code alpha}. {@code contentKey} identifies what the content looks
     * like: a different key records again. Returns true if it recorded this frame.
     */
    boolean draw(Canvas c, RectF box, long contentKey, float tx, float ty, float sx, float sy,
                 float px, float py, float alpha, Painter painter) {
        if (alpha <= 0.003f || Math.abs(sx) < 0.002f || Math.abs(sy) < 0.002f) {
            return false;
        }
        int save = c.save();
        c.translate(tx, ty);
        if (sx != 1f || sy != 1f) {
            c.scale(sx, sy, px, py);
        }
        boolean recorded = false;
        boolean drawn = false;
        if (c.isHardwareAccelerated() && StaticLayer.available()) {
            int left = (int) Math.floor(box.left) - pad;
            int top = (int) Math.floor(box.top) - pad;
            int bw = (int) Math.ceil(box.right) + pad - left;
            int bh = (int) Math.ceil(box.bottom) + pad - top;
            if (key != contentKey || !layer.ready(bw, bh)) {
                Canvas rc = layer.begin(bw, bh);
                if (rc != null) {
                    try {
                        rc.translate(-left, -top);
                        painter.paint(rc, id);
                    } finally {
                        layer.finish(rc);
                    }
                    key = contentKey;
                    recorded = true;
                }
            }
            if (key == contentKey && layer.ready(bw, bh)) {
                c.translate(left, top);
                if (alpha < 0.999f && !StaticLayer.canFade()) {
                    c.saveLayerAlpha(0f, 0f, bw, bh, Math.round(alpha * 255f));
                } else {
                    layer.setAlpha(alpha);
                }
                drawn = layer.draw(c);
                if (!drawn) {
                    c.translate(-left, -top);
                }
            }
        }
        if (!drawn) {
            if (alpha < 0.999f) {
                c.saveLayerAlpha(box.left - pad, box.top - pad, box.right + pad, box.bottom + pad,
                        Math.round(alpha * 255f));
            }
            painter.paint(c, id);
        }
        c.restoreToCount(save);
        return recorded;
    }

    /** True when the recorded content is {@code contentKey} (no re-record needed). */
    boolean isCurrent(long contentKey) {
        return key == contentKey;
    }

    void release() {
        layer.release();
        key = Long.MIN_VALUE;
    }

    /** Cheap, allocation-free mixing of key parts. */
    static long mix(long h, long v) {
        h ^= v + 0x9E3779B97F4A7C15L + (h << 6) + (h >>> 2);
        return h;
    }

    static long mix(long h, String s) {
        return mix(h, s == null ? 0x5EEDL : s.hashCode());
    }

    static long mix(long h, float f) {
        return mix(h, Float.floatToIntBits(f));
    }
}
