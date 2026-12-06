package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.os.SystemClock;
import android.view.MotionEvent;
import android.view.VelocityTracker;
import android.view.ViewConfiguration;
import android.widget.FrameLayout;

import java.util.ArrayList;
import java.util.List;

/**
 * Finger-following page carousel, entirely on-device (no Mac round-trip).
 * <ul>
 *   <li>The page tracks the finger 1:1; the page underneath slides at 30% (parallax), shrinks a
 *       little and dims, so pages read as a stack with depth.</li>
 *   <li>Release uses velocity: a flick changes page even if short; a slow drag snaps to the
 *       nearest page. Settling is a damped spring, so a mid-flight touch catches the page.</li>
 *   <li>Pages wrap around. Page dots morph (active dot stretches into a pill) and fade out
 *       shortly after the page settles.</li>
 * </ul>
 */
final class ScenePager extends FrameLayout {
    interface Callbacks {
        /** Tap not used by the page (e.g. toggles the control dock). */
        void onBackgroundTap();

        void onDoubleTap();

        /** +1 = swipe up, -1 = swipe down. */
        void onVerticalSwipe(int direction);

        void onPageSettled(String key);

        /** A page wants the Mac to do something ("ack:<state>:<time>:<id>", "buddy:<id>"). */
        void onPageAction(String action);

        /** The connection pill at the top was tapped. */
        void onLinkTap();
    }

    private static final int MODE_IDLE = 0;
    private static final int MODE_PENDING = 1;
    private static final int MODE_DRAG_H = 2;
    private static final int MODE_DRAG_V = 3;
    /** The page owns the gesture (carrying a character, scrubbing a timeline…). */
    private static final int MODE_OWNED = 4;
    private static final long HOLD_MS = 260L;
    private static final long WRAP_GLOW_MS = 650L;
    private static final long DOUBLE_TAP_MS = 280L;
    private static final long LONG_PRESS_MS = 520L;
    private static final long DOTS_HOLD_MS = 1600L;
    private static final long DOTS_FADE_MS = 420L;

    private final List<ScenePage> pages = new ArrayList<>();
    private final List<String> keys = new ArrayList<>();
    private final Motion.Spring spring = new Motion.Spring(0f, 230f, 28f);
    private final int touchSlop;
    private final float minFling;
    private final Paint dotPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final RectF dotRect = new RectF();
    private Callbacks callbacks;

    private float position;
    private int settledIndex;
    private int mode = MODE_IDLE;
    private float downX;
    private float downY;
    private float dragStartPos;
    private VelocityTracker velocity;
    private boolean longPressFired;
    private long lastStep;
    private long dotsShownAt = -1L;
    private boolean running = true;
    private long wrapGlowAt = -1L;
    private int wrapSide;
    private final Paint glowPaint = new Paint();
    private boolean pressed;

    // Connection pill: null = connected, nothing shown.
    private String linkText;
    private boolean linkBusy;
    private boolean linkHideOnHero;
    private final Paint linkPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint linkText2 = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.SUBPIXEL_TEXT_FLAG);
    private final RectF linkRect = new RectF();

    private final Runnable startDotsFade = new Runnable() {
        @Override
        public void run() {
            if (running) {
                invalidate();
            }
        }
    };

    private final Runnable stepper = new Runnable() {
        @Override
        public void run() {
            long now = SystemClock.uptimeMillis();
            float dt = lastStep == 0L ? 0.016f : (now - lastStep) / 1000f;
            lastStep = now;
            boolean moving = spring.step(dt);
            position = spring.value;
            applyTransforms();
            if (moving) {
                postOnAnimation(this);
            } else {
                lastStep = 0L;
                settle();
            }
        }
    };

    private long singleTapPendingAt = -1L;
    private final Runnable singleTap = new Runnable() {
        @Override
        public void run() {
            singleTapPendingAt = -1L;
            if (callbacks != null) {
                callbacks.onBackgroundTap();
            }
        }
    };

    private float pressX;
    private float pressY;
    private final Runnable longPress = new Runnable() {
        @Override
        public void run() {
            if (mode != MODE_PENDING) {
                return;
            }
            ScenePage p = current();
            if (p != null && p.onLongPress(p.toVirtualX(pressX), p.toVirtualY(pressY))) {
                longPressFired = true;
                endPress();
            }
        }
    };

    private final Runnable hold = new Runnable() {
        @Override
        public void run() {
            if (mode != MODE_PENDING) {
                return;
            }
            ScenePage p = current();
            if (p != null && p.onHold(p.toVirtualX(pressX), p.toVirtualY(pressY))) {
                mode = MODE_OWNED;
                removeCallbacks(longPress);
                getParent().requestDisallowInterceptTouchEvent(true);
            }
        }
    };

    private final ScenePage.Host host = new ScenePage.Host() {
        @Override
        public void requestRefresh() {
            if (callbacks != null) {
                callbacks.onDoubleTap();
            }
        }

        @Override
        public void sendAction(String action) {
            if (callbacks != null) {
                callbacks.onPageAction(action);
            }
        }
    };

    ScenePager(Context context) {
        super(context);
        ViewConfiguration vc = ViewConfiguration.get(context);
        touchSlop = vc.getScaledTouchSlop();
        minFling = 600f * context.getResources().getDisplayMetrics().density / 1.5f;
        setWillNotDraw(false);
        setClipChildren(true);
    }

    void setCallbacks(Callbacks cb) {
        callbacks = cb;
    }

    /** Installs the page list, keeping the current page if it still exists. */
    void setPages(List<String> newKeys, List<ScenePage> newPages) {
        String currentKey = keys.isEmpty() ? null : keys.get(settledIndex);
        ScenePage shownBefore = current();
        // The hero slot can switch between the picture page and the focus card under one key.
        boolean same = newKeys.equals(keys) && newPages.equals(pages);
        if (!same) {
            removeAllViews();
            pages.clear();
            keys.clear();
            keys.addAll(newKeys);
            pages.addAll(newPages);
            for (ScenePage p : pages) {
                p.setOutlineProvider(null);
                p.setHost(host);
                addView(p, new LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
            }
            int idx = currentKey == null ? 0 : Math.max(0, keys.indexOf(currentKey));
            settledIndex = idx;
            position = idx;
            spring.snap(idx);
        }
        applyTransforms();
        ScenePage now = current();
        if (!same && running && now != null && now != shownBefore && shownBefore != null) {
            // A new layout took this slot (theme switched): play its entrance.
            now.onEnter();
        }
    }

    ScenePage current() {
        return pages.isEmpty() ? null : pages.get(settledIndex);
    }

    String currentKey() {
        return keys.isEmpty() ? "" : keys.get(settledIndex);
    }

    /** Pauses all page animation loops (screen hidden / app paused). */
    void setRunning(boolean on) {
        if (running != on) {
            running = on;
            scheduleDotsFade();
        }
        applyTransforms();
    }

    void goTo(String key, boolean animate) {
        int idx = keys.indexOf(key);
        if (idx < 0) {
            return;
        }
        if (!animate) {
            spring.snap(idx);
            position = idx;
            settle();
            return;
        }
        spring.target = nearestEquivalent(idx, position);
        startStepping();
    }

    /** The copy of page {@code idx} (idx + k·n) closest to {@code from}, for wrap-around. */
    private float nearestEquivalent(int idx, float from) {
        int n = pages.size();
        return idx + Math.round((from - idx) / n) * (float) n;
    }

    private int wrap(int i) {
        int n = pages.size();
        return ((i % n) + n) % n;
    }

    /** Signed distance of page i from the current position, wrapped into (-n/2, n/2]. */
    private float delta(int i) {
        int n = pages.size();
        float d = i - position;
        if (n <= 1) {
            return d;
        }
        d = d % n;
        if (d > n / 2f) {
            d -= n;
        } else if (d <= -n / 2f) {
            d += n;
        }
        return d;
    }

    private void applyTransforms() {
        int w = getWidth();
        int n = pages.size();
        for (int i = 0; i < n; i++) {
            ScenePage p = pages.get(i);
            float d = n == 1 ? 0f : delta(i);
            if (Math.abs(d) >= 0.999f) {
                p.setVisibility(INVISIBLE);
                p.setActive(false);
                continue;
            }
            p.setVisibility(VISIBLE);
            p.setActive(running);
            if (p instanceof HeroPage && ((HeroPage) p).wantsParallax() && d != 0f) {
                p.invalidate(); // its buddy moves at its own depth while the page slides
            }
            if (d >= 0f) {
                p.setTranslationX(d * w);
                p.setScaleX(1f);
                p.setScaleY(1f);
                p.setTranslationZ(2f);
                p.setDim(0f);
            } else {
                float a = -d;
                p.setTranslationX(-a * w * 0.30f);
                float s = 1f - 0.06f * a;
                p.setScaleX(s);
                p.setScaleY(s);
                p.setTranslationZ(0f);
                p.setDim(0.30f * a);
            }
        }
        invalidate();
    }

    private void startStepping() {
        removeCallbacks(stepper);
        removeCallbacks(startDotsFade);
        lastStep = 0L;
        dotsShownAt = SystemClock.uptimeMillis();
        postOnAnimation(stepper);
    }

    private void settle() {
        int n = pages.size();
        if (n == 0) {
            return;
        }
        int raw = Math.round(position);
        int idx = wrap(raw);
        if (n > 2 && raw != idx) {
            wrapGlowAt = SystemClock.uptimeMillis();
            wrapSide = raw >= n ? 1 : -1;
        }
        position = idx;
        spring.snap(idx);
        boolean changed = idx != settledIndex;
        settledIndex = idx;
        applyTransforms();
        dotsShownAt = SystemClock.uptimeMillis();
        scheduleDotsFade();
        if (changed) {
            pages.get(idx).sfx(Sfx.TICK, 1f);
            pages.get(idx).onEnter();
            if (callbacks != null) {
                callbacks.onPageSettled(keys.get(idx));
            }
        }
    }

    private void scheduleDotsFade() {
        removeCallbacks(startDotsFade);
        if (!running || pages.size() <= 1 || dotsShownAt < 0L || !spring.atRest()) {
            return;
        }
        long delay = DOTS_HOLD_MS - (SystemClock.uptimeMillis() - dotsShownAt);
        if (delay > 0L) {
            postDelayed(startDotsFade, delay);
        }
    }

    @Override
    protected void onSizeChanged(int w, int h, int oldw, int oldh) {
        super.onSizeChanged(w, h, oldw, oldh);
        applyTransforms();
    }

    @Override
    public boolean onTouchEvent(MotionEvent ev) {
        if (pages.isEmpty()) {
            return false;
        }
        // A touch can start an animation in a page's static parts (a pressed button, the
        // wheel): draw it in full until the page reports it settled again.
        ScenePage touched = current();
        if (touched != null) {
            touched.staticMaybeAnimating();
        }
        if (velocity == null) {
            velocity = VelocityTracker.obtain();
        }
        velocity.addMovement(ev);
        int w = Math.max(1, getWidth());
        switch (ev.getActionMasked()) {
            case MotionEvent.ACTION_DOWN: {
                downX = ev.getX();
                downY = ev.getY();
                pressX = downX;
                pressY = downY;
                longPressFired = false;
                ScenePage.lastTouchAt = SystemClock.uptimeMillis();
                boolean inFlight = !spring.atRest();
                removeCallbacks(stepper);
                lastStep = 0L;
                dragStartPos = position;
                spring.snap(position);
                if (inFlight) {
                    // Caught mid-flight: continue as a drag from here.
                    mode = MODE_DRAG_H;
                } else {
                    mode = MODE_PENDING;
                    postDelayed(longPress, LONG_PRESS_MS);
                    postDelayed(hold, HOLD_MS);
                    ScenePage p = current();
                    if (p != null) {
                        pressed = true;
                        p.onPress(p.toVirtualX(downX), p.toVirtualY(downY));
                    }
                }
                return true;
            }
            case MotionEvent.ACTION_MOVE: {
                float dx = ev.getX() - downX;
                float dy = ev.getY() - downY;
                if (mode == MODE_OWNED) {
                    ScenePage p = current();
                    if (p != null) {
                        p.onOwnedMove(p.toVirtualX(ev.getX()), p.toVirtualY(ev.getY()));
                    }
                    return true;
                }
                if (mode == MODE_PENDING && (Math.abs(dx) > touchSlop || Math.abs(dy) > touchSlop)) {
                    ScenePage p = current();
                    float k = p == null ? 1f : Math.max(0.01f, p.virtualScale());
                    if (p != null && p.onDragStart(p.toVirtualX(pressX), p.toVirtualY(pressY), dx / k, dy / k)) {
                        mode = MODE_OWNED;
                        removeCallbacks(longPress);
                        removeCallbacks(hold);
                        getParent().requestDisallowInterceptTouchEvent(true);
                        p.onOwnedMove(p.toVirtualX(ev.getX()), p.toVirtualY(ev.getY()));
                        return true;
                    }
                }
                if (mode == MODE_PENDING) {
                    if (Math.abs(dx) > touchSlop && Math.abs(dx) > Math.abs(dy) && pages.size() > 1) {
                        mode = MODE_DRAG_H;
                        removeCallbacks(longPress);
                        removeCallbacks(hold);
                        endPress();
                        // Start from the slop edge so the page doesn't jump, but keep the rest
                        // of the distance (a slow device may report one big move).
                        downX += Math.signum(dx) * touchSlop;
                        dx = ev.getX() - downX;
                        getParent().requestDisallowInterceptTouchEvent(true);
                    } else if (Math.abs(dy) > touchSlop * 2 && Math.abs(dy) > Math.abs(dx)) {
                        mode = MODE_DRAG_V;
                        removeCallbacks(longPress);
                        removeCallbacks(hold);
                        endPress();
                    }
                }
                if (mode == MODE_DRAG_H) {
                    float raw = dragStartPos - dx / w;
                    // Never travel more than one page per gesture.
                    position = Motion.clamp(raw, dragStartPos - 1f, dragStartPos + 1f);
                    spring.snap(position);
                    dotsShownAt = SystemClock.uptimeMillis();
                    removeCallbacks(startDotsFade);
                    applyTransforms();
                }
                return true;
            }
            case MotionEvent.ACTION_UP: {
                removeCallbacks(longPress);
                removeCallbacks(hold);
                velocity.computeCurrentVelocity(1000);
                float vx = velocity.getXVelocity();
                float dy = ev.getY() - downY;
                if (mode == MODE_OWNED) {
                    ScenePage p = current();
                    if (p != null) {
                        float k = Math.max(0.01f, p.virtualScale());
                        p.onOwnedEnd(p.toVirtualX(ev.getX()), p.toVirtualY(ev.getY()),
                                vx / k, velocity.getYVelocity() / k);
                    }
                    endPress();
                } else if (mode == MODE_DRAG_H) {
                    float base = Math.round(dragStartPos);
                    float target;
                    if (vx < -minFling) {
                        target = (float) Math.floor(position) + 1f;
                    } else if (vx > minFling) {
                        target = (float) Math.ceil(position) - 1f;
                    } else {
                        target = Math.round(position);
                    }
                    target = Motion.clamp(target, base - 1f, base + 1f);
                    spring.target = target;
                    spring.velocity = -vx / w;
                    startStepping();
                } else if (mode == MODE_DRAG_V) {
                    if (Math.abs(dy) > 80f && callbacks != null) {
                        callbacks.onVerticalSwipe(dy < 0 ? 1 : -1);
                    }
                } else if (mode == MODE_PENDING && !longPressFired) {
                    handleTap(ev.getX(), ev.getY());
                }
                endPress();
                mode = MODE_IDLE;
                recycleVelocity();
                return true;
            }
            case MotionEvent.ACTION_CANCEL: {
                removeCallbacks(longPress);
                removeCallbacks(hold);
                if (mode == MODE_OWNED) {
                    ScenePage p = current();
                    if (p != null) {
                        p.onOwnedEnd(p.toVirtualX(ev.getX()), p.toVirtualY(ev.getY()), 0f, 0f);
                    }
                }
                endPress();
                if (mode == MODE_DRAG_H) {
                    spring.target = Math.round(position);
                    startStepping();
                }
                mode = MODE_IDLE;
                recycleVelocity();
                return true;
            }
            default:
                return true;
        }
    }

    /**
     * Small pill at the top while the computer is away. {@code busy} pulses the dot (trying to
     * reconnect). {@code hideOnHero}: the focus card already explains it on the first page.
     */
    void setLink(String text, boolean busy, boolean hideOnHero) {
        boolean same = text == null ? linkText == null : text.equals(linkText);
        linkText = text;
        linkBusy = busy;
        linkHideOnHero = hideOnHero;
        if (!same || busy) {
            invalidate();
        }
    }

    private boolean linkShown() {
        if (linkText == null || linkText.isEmpty()) {
            return false;
        }
        String key = settledIndex >= 0 && settledIndex < keys.size() ? keys.get(settledIndex) : "";
        return !(linkHideOnHero && "hero".equals(key) && Math.abs(position - settledIndex) < 0.5f);
    }

    private void drawLink(Canvas canvas) {
        if (!linkShown()) {
            linkRect.setEmpty();
            return;
        }
        float unit = getHeight() / 480f;
        linkText2.setTextSize(14f * unit);
        float tw = linkText2.measureText(linkText);
        float dotR = 4f * unit;
        float padX = 12f * unit;
        float w = padX * 2f + dotR * 2f + 8f * unit + tw;
        float h = 26f * unit;
        float x = (getWidth() - w) / 2f;
        float y = 8f * unit;
        linkRect.set(x, y, x + w, y + h);
        ScenePage cur = current();
        int bg = cur != null ? cur.backgroundColor() : 0xFFFFFFFF;
        boolean light = Motion.isLight(bg);
        linkPaint.setColor(light ? 0xE61A1A18 : 0xE6FFFFFF);
        canvas.drawRoundRect(linkRect, h / 2f, h / 2f, linkPaint);
        float pulse = 1f;
        if (linkBusy) {
            pulse = 0.35f + 0.65f * (0.5f + 0.5f * (float) Math.sin(SystemClock.uptimeMillis() / 220.0));
        }
        linkPaint.setColor(Motion.withAlpha(linkBusy ? 0xFFF2A93B : 0xFF9AA0A6, pulse));
        canvas.drawCircle(x + padX + dotR, y + h / 2f, dotR, linkPaint);
        linkText2.setColor(light ? 0xFFFFFFFF : 0xFF1A1A18);
        canvas.drawText(linkText, x + padX + dotR * 2f + 8f * unit, y + h / 2f + 5f * unit, linkText2);
        if (linkBusy && running) {
            postInvalidateOnAnimation();
        }
    }

    // Touch ripple for taps nothing on the page handled (they open the control dock), so every
    // touch visibly lands. One circle for ~0.4 s.
    private float rippleX;
    private float rippleY;
    private long rippleAt = -1L;
    private final android.graphics.Paint ripplePaint = new android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG);
    /** Page dots as drawn (x centre per page), so a tap on a visible dot jumps to that page. */
    private float[] dotX = new float[0];
    private float dotY;
    private float dotAlpha;

    private boolean tapDots(float x, float y) {
        if (dotAlpha < 0.3f || dotX.length < 2 || Math.abs(y - dotY) > 22f * getHeight() / 480f) {
            return false;
        }
        int best = -1;
        float bestD = 24f * getHeight() / 480f;
        for (int i = 0; i < dotX.length; i++) {
            float d = Math.abs(x - dotX[i]);
            if (d < bestD) {
                bestD = d;
                best = i;
            }
        }
        if (best < 0) {
            return false;
        }
        if (best != settledIndex) {
            goTo(keys.get(best), true);
            dotsShownAt = SystemClock.uptimeMillis(); // settling reports the page as usual
        }
        return true;
    }

    private void handleTap(float x, float y) {
        if (tapDots(x, y)) {
            return;
        }
        if (!linkRect.isEmpty() && linkShown()) {
            float slop = 10f * getHeight() / 480f;
            if (x >= linkRect.left - slop && x <= linkRect.right + slop
                    && y >= linkRect.top - slop && y <= linkRect.bottom + slop) {
                if (callbacks != null) {
                    callbacks.onLinkTap();
                }
                return;
            }
        }
        ScenePage p = current();
        long now = SystemClock.uptimeMillis();
        if (p != null && p.onTap(p.toVirtualX(x), p.toVirtualY(y))) {
            removeCallbacks(singleTap);
            singleTapPendingAt = -1L;
            return;
        }
        if (singleTapPendingAt >= 0L && now - singleTapPendingAt < DOUBLE_TAP_MS) {
            removeCallbacks(singleTap);
            singleTapPendingAt = -1L;
            if (callbacks != null) {
                callbacks.onDoubleTap();
            }
            return;
        }
        singleTapPendingAt = now;
        postDelayed(singleTap, DOUBLE_TAP_MS);
        rippleX = x;
        rippleY = y;
        rippleAt = now;
        invalidate();
    }

    private void drawRipple(Canvas canvas) {
        if (rippleAt < 0L) {
            return;
        }
        float p = (SystemClock.uptimeMillis() - rippleAt) / 420f;
        if (p >= 1f) {
            rippleAt = -1L;
            return;
        }
        float unit = getHeight() / 480f;
        float e = Motion.easeOutCubic(p);
        ScenePage cur = current();
        int bg = cur != null ? cur.backgroundColor() : 0xFFFFFFFF;
        int ink = Motion.isLight(bg) ? 0xFF1A2333 : 0xFFFFFFFF;
        ripplePaint.setStyle(android.graphics.Paint.Style.FILL);
        ripplePaint.setColor(Motion.withAlpha(ink, 0.10f * (1f - p)));
        canvas.drawCircle(rippleX, rippleY, (10f + 44f * e) * unit, ripplePaint);
        ripplePaint.setStyle(android.graphics.Paint.Style.STROKE);
        ripplePaint.setStrokeWidth(2f * unit);
        ripplePaint.setColor(Motion.withAlpha(ink, 0.22f * (1f - p)));
        canvas.drawCircle(rippleX, rippleY, (10f + 44f * e) * unit, ripplePaint);
        postInvalidateOnAnimation();
    }

    private void endPress() {
        if (pressed) {
            pressed = false;
            ScenePage p = current();
            if (p != null) {
                p.onPressEnd();
            }
        }
    }

    private void recycleVelocity() {
        if (velocity != null) {
            velocity.recycle();
            velocity = null;
        }
    }

    @Override
    protected void dispatchDraw(Canvas canvas) {
        super.dispatchDraw(canvas);
        drawWrapGlow(canvas);
        drawLink(canvas);
        drawRipple(canvas);
        int n = pages.size();
        dotAlpha = 0f;
        if (n <= 1 || dotsShownAt < 0L) {
            return;
        }
        long now = SystemClock.uptimeMillis();
        long since = now - dotsShownAt;
        boolean dragging = mode == MODE_DRAG_H || !spring.atRest();
        float alpha = dragging ? 1f : 1f - Motion.clamp((since - DOTS_HOLD_MS) / (float) DOTS_FADE_MS, 0f, 1f);
        if (alpha <= 0f) {
            return;
        }
        dotAlpha = alpha;
        if (dotX.length != n) {
            dotX = new float[n];
        }
        float unit = getHeight() / 480f;
        float r = 4.5f * unit;
        float gap = 12f * unit;
        float pill = 20f * unit;
        float total = 0f;
        for (int i = 0; i < n; i++) {
            float closeness = Math.max(0f, 1f - Math.abs(delta(i)));
            total += r * 2f + (pill - r * 2f) * closeness;
        }
        total += gap * (n - 1);
        float x = (getWidth() - total) / 2f;
        float y = getHeight() - 16f * unit;
        ScenePage cur = current();
        int ink = cur != null ? cur.pal.ink : 0xFF1A1A18;
        int bg = cur != null ? cur.backgroundColor() : 0xFFFFFFFF;
        int base = Motion.isLight(bg) ? 0xFF1A1A18 : 0xFFFFFFFF;
        for (int i = 0; i < n; i++) {
            float closeness = Math.max(0f, 1f - Math.abs(delta(i)));
            dotPaint.setColor(Motion.withAlpha(closeness > 0.5f ? ink : base, alpha * (0.28f + 0.6f * closeness)));
            float width = r * 2f + (pill - r * 2f) * closeness;
            dotRect.set(x, y - r, x + width, y + r);
            canvas.drawRoundRect(dotRect, r, r, dotPaint);
            dotX[i] = x + width / 2f;
            dotY = y;
            x += width + gap;
        }
        if (running && !dragging && since >= DOTS_HOLD_MS) {
            postInvalidateOnAnimation();
        }
    }

    /** Soft light along the edge the first page came in from after looping around. */
    private void drawWrapGlow(Canvas canvas) {
        if (wrapGlowAt < 0L) {
            return;
        }
        float p = (SystemClock.uptimeMillis() - wrapGlowAt) / (float) WRAP_GLOW_MS;
        if (p >= 1f) {
            wrapGlowAt = -1L;
            return;
        }
        ScenePage cur = current();
        int color = cur != null ? cur.pal.accent : 0xFFE36E1E;
        float a = (float) Math.sin(Math.PI * Math.min(1f, p * 1.6f)) * (1f - p);
        float band = getWidth() * 0.012f;
        for (int i = 0; i < 6; i++) {
            glowPaint.setColor(Motion.withAlpha(color, a * 0.30f * (1f - i / 6f)));
            float x0 = wrapSide > 0 ? getWidth() - band * (i + 1) : band * i;
            canvas.drawRect(x0, 0, x0 + band, getHeight(), glowPaint);
        }
        postInvalidateOnAnimation();
    }

    @Override
    protected void onDetachedFromWindow() {
        super.onDetachedFromWindow();
        removeCallbacks(startDotsFade);
        removeCallbacks(stepper);
        removeCallbacks(longPress);
        removeCallbacks(hold);
        removeCallbacks(singleTap);
        recycleVelocity();
    }
}
