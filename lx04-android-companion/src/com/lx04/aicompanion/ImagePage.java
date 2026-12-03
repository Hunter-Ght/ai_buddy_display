package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.os.SystemClock;

/** Gallery photo page: a slow settle-in zoom on entrance and a crossfade when the photo changes. */
final class ImagePage extends ScenePage {
    private static final RectF FULL = new RectF(0, 0, W, H);
    private final Paint bmpPaint = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final RectF r = new RectF();
    private Bitmap image;
    private Bitmap old;
    private long changedAt;

    ImagePage(Context context, AssetStore store) {
        super(context, store);
    }

    void setImage(Bitmap bmp) {
        if (bmp == null || bmp == image) {
            return;
        }
        if (old != null && !old.isRecycled()) {
            old.recycle();
        }
        old = image;
        image = bmp;
        changedAt = SystemClock.uptimeMillis();
        invalidate();
    }

    void release() {
        if (old != null && !old.isRecycled()) {
            old.recycle();
        }
        if (image != null && !image.isRecycled()) {
            image.recycle();
        }
        old = null;
        image = null;
    }

    @Override
    void onBind(Scene s, boolean animate) {
    }

    @Override
    int backgroundColor() {
        return 0xFF0F1115;
    }

    @Override
    boolean drawPage(Canvas c, long now) {
        float zoom = Motion.easeOutCubic(Motion.progress(now, enterAt, 0L, 900L));
        float k = 1.035f - 0.035f * zoom;
        r.set(W / 2f - W * k / 2f, H / 2f - H * k / 2f, W / 2f + W * k / 2f, H / 2f + H * k / 2f);
        float f = old == null ? 1f : Motion.progress(now, changedAt, 0L, 400L);
        if (old != null && f < 1f && !old.isRecycled()) {
            c.drawBitmap(old, null, FULL, bmpPaint);
        } else if (old != null) {
            old.recycle();
            old = null;
        }
        if (image != null && !image.isRecycled()) {
            bmpPaint.setAlpha(Math.round(255 * f));
            c.drawBitmap(image, null, r, bmpPaint);
            bmpPaint.setAlpha(255);
        }
        return zoom < 1f || f < 1f;
    }
}
