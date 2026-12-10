package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapShader;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RadialGradient;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.Typeface;
import android.os.SystemClock;
import android.view.MotionEvent;
import android.view.View;
import android.view.animation.DecelerateInterpolator;
import android.view.animation.OvershootInterpolator;
import android.widget.FrameLayout;
import android.widget.ImageView;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * 正在播放 — what the AirPlay sender plays, as a record leaving its sleeve.
 *
 * <p>Hierarchy: the sleeve and the title are the page; artist, album and time come second; the
 * Mac's task status, pending approvals and quota sit in one quiet line at the bottom (approvals
 * still rise over everything through {@link ApprovalView}). Swipe down or tap the chevron to put
 * the music away: a small pill stays in the corner and brings it back.
 *
 * <p>Cost: the record spins as a RenderThread animation of a pre-drawn bitmap (no frames on the
 * UI thread); the page itself redraws once a second for the clock, and only animates while
 * something changes.
 */
final class NowPlayingView extends FrameLayout implements AirPlay.Listener {
    interface Host {
        /** The page was put away or brought back by a touch. */
        void onNowPlayingMode(boolean expanded);
    }

    private static final float W = 800f;
    private static final float H = 480f;
    private static final int INK = 0xFFF4EFE7;
    private static final int DEFAULT_ART = 0xFF6B5A48;
    private static final float SLEEVE = 296f;
    private static final float SLEEVE_X = 56f;
    private static final float SLEEVE_Y = 84f;
    private static final float DISC = 280f;
    private static final float DISC_OUT = 120f;
    private static final float TEXT_X = 476f;
    private static final float TEXT_R = 760f;
    /** Linger on the finished page before hiding it. */
    private static final long LINGER_MS = 20000L;

    static final int HIDDEN = 0;
    static final int EXPANDED = 1;
    static final int COLLAPSED = 2;

    private final Host host;
    private final Back back;
    private final FrameLayout slot;
    private final ImageView disc;
    private final Front front;
    private int mode = HIDDEN;
    private boolean spinning;
    private boolean out;
    /** The user put this session away: new tracks don't bring it back, a new session does. */
    private boolean dismissed;
    private AirPlay.NowPlaying np = new AirPlay.NowPlaying();
    private int shownArtVersion = -1;
    private Scene scene;
    private float scale = 1f;
    private float offX;
    private float offY;

    NowPlayingView(Context context, Host host) {
        super(context);
        this.host = host;
        Fonts.load(context);
        setClipChildren(false);
        back = new Back(context);
        addView(back, new LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
        slot = new FrameLayout(context);
        disc = new ImageView(context);
        disc.setScaleType(ImageView.ScaleType.FIT_XY);
        slot.addView(disc, new LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
        addView(slot, new LayoutParams(1, 1));
        front = new Front(context);
        // Each frame of the spin then composites three textures instead of replaying the
        // gradient and every glyph; the layers re-render only when their content changes.
        back.setLayerType(LAYER_TYPE_HARDWARE, null);
        front.setLayerType(LAYER_TYPE_HARDWARE, null);
        addView(front, new LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
        setVisibility(GONE);
    }

    int mode() {
        return mode;
    }

    boolean isExpanded() {
        return mode == EXPANDED;
    }

    @Override
    protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        AirPlay.addListener(this);
        onNowPlaying(AirPlay.now());
    }

    @Override
    protected void onDetachedFromWindow() {
        AirPlay.removeListener(this);
        removeCallbacks(lingerEnd);
        super.onDetachedFromWindow();
    }

    void setScene(Scene s) {
        scene = s;
        front.sceneChanged();
    }

    @Override
    protected void onLayout(boolean changed, int l, int t, int r, int b) {
        int w = r - l, h = b - t;
        scale = Math.min(w / W, h / H);
        offX = (w - W * scale) / 2f;
        offY = (h - H * scale) / 2f;
        super.onLayout(changed, l, t, r, b);
        int size = Math.round(DISC * scale);
        float cx = offX + (SLEEVE_X + SLEEVE / 2f) * scale;
        float cy = offY + (SLEEVE_Y + SLEEVE / 2f) * scale;
        int left = Math.round(cx - size / 2f), top = Math.round(cy - size / 2f);
        slot.layout(left, top, left + size, top + size);
        disc.layout(0, 0, size, size);
        disc.setPivotX(size / 2f);
        disc.setPivotY(size / 2f);
        if (changed) {
            artChanged(true);
        }
    }

    // ---- state --------------------------------------------------------------------------

    @Override
    public void onNowPlaying(AirPlay.NowPlaying n) {
        AirPlay.NowPlaying old = np;
        np = n;
        if (n.session && !old.session) {
            dismissed = false;
        }
        if (n.artVersion != shownArtVersion) {
            artChanged(false);
        }
        front.nowPlayingChanged(old, n);
        removeCallbacks(lingerEnd);
        if (n.session && n.playing) {
            if (mode == HIDDEN) {
                setMode(dismissed ? COLLAPSED : EXPANDED, true);
            }
        } else if (!n.session && mode != HIDDEN) {
            postDelayed(lingerEnd, LINGER_MS);
        }
        updateDisc();
    }

    private final Runnable lingerEnd = new Runnable() {
        @Override
        public void run() {
            if (!np.session) {
                setMode(HIDDEN, true);
            }
        }
    };

    void setMode(int m, boolean animate) {
        if (m == mode) {
            return;
        }
        int was = mode;
        mode = m;
        if (m == HIDDEN) {
            if (animate && was == EXPANDED) {
                animate().alpha(0f).translationY(18f * scale).setDuration(320L)
                        .setInterpolator(new DecelerateInterpolator()).withEndAction(new Runnable() {
                            @Override
                            public void run() {
                                if (mode == HIDDEN) {
                                    setVisibility(GONE);
                                }
                            }
                        }).start();
            } else {
                setVisibility(GONE);
            }
        } else {
            setVisibility(VISIBLE);
            boolean full = m == EXPANDED;
            back.setVisibility(full ? VISIBLE : GONE);
            slot.setVisibility(full ? VISIBLE : GONE);
            animate().cancel();
            if (full && animate) {
                setAlpha(0f);
                setTranslationY(22f * scale);
                animate().alpha(1f).translationY(0f).setDuration(420L)
                        .setInterpolator(new DecelerateInterpolator(2f)).start();
                front.enter();
            } else {
                setAlpha(1f);
                setTranslationY(0f);
            }
        }
        updateDisc();
        front.invalidate();
        host.onNowPlayingMode(m == EXPANDED);
    }

    /** Record out of the sleeve and spinning while music plays on the full page. */
    private void updateDisc() {
        boolean want = mode == EXPANDED && np.playing;
        if (want != out) {
            out = want;
            slot.animate().cancel();
            if (want) {
                slot.animate().translationX(DISC_OUT * scale).setDuration(900L)
                        .setInterpolator(new OvershootInterpolator(0.6f)).start();
            } else {
                slot.animate().translationX(0f).setDuration(700L)
                        .setInterpolator(new DecelerateInterpolator(1.6f)).start();
            }
        }
        if (want != spinning) {
            spinning = want;
            removeCallbacks(spinFrame);
            if (want) {
                spinFrom = disc.getRotation();
                spinAt = SystemClock.uptimeMillis();
                postOnAnimation(spinFrame);
            }
        }
    }

    /** 33⅓ rpm. */
    private static final float DEG_PER_MS = 360f * 33.333f / 60000f;
    /**
     * Spin frame period. Only the disc's rotation property changes (no redrawing of content),
     * but the GPU still composes a whole frame: 30 fps keeps the turning smooth at half the cost.
     */
    private static final long SPIN_FRAME_MS = 33L;
    /** Fades and slides on this page run at the record's pace too. */
    private static final long ANIM_FRAME_MS = 33L;
    private float spinFrom;
    private long spinAt;

    private final Runnable spinFrame = new Runnable() {
        @Override
        public void run() {
            if (!spinning) {
                return;
            }
            long now = SystemClock.uptimeMillis();
            disc.setRotation((spinFrom + (now - spinAt) * DEG_PER_MS) % 360f);
            postOnAnimationDelayed(this, SPIN_FRAME_MS - 6L);
        }
    };

    private void artChanged(boolean relayout) {
        if (getWidth() == 0) {
            return;
        }
        if (!relayout) {
            shownArtVersion = np.artVersion;
        }
        int size = Math.max(32, Math.round(DISC * scale));
        Bitmap old = disc.getDrawable() instanceof android.graphics.drawable.BitmapDrawable
                ? ((android.graphics.drawable.BitmapDrawable) disc.getDrawable()).getBitmap() : null;
        disc.setImageBitmap(drawDisc(size, np.art, accentOf(np)));
        if (old != null) {
            old.recycle();
        }
        front.artChanged();
        back.artChanged();
    }

    // ---- colour -------------------------------------------------------------------------

    private static int baseOf(AirPlay.NowPlaying n) {
        return n.artColor != 0 ? n.artColor : DEFAULT_ART;
    }

    private static int bgOf(AirPlay.NowPlaying n) {
        return Motion.mix(baseOf(n), 0xFF0B0A09, 0.84f);
    }

    /** The art's colour, lifted until it reads on the dark page. */
    private static int accentOf(AirPlay.NowPlaying n) {
        int c = baseOf(n);
        float[] hsv = new float[3];
        android.graphics.Color.colorToHSV(c, hsv);
        hsv[1] = Math.min(0.62f, Math.max(0.28f, hsv[1]));
        hsv[2] = Math.max(0.86f, hsv[2]);
        return android.graphics.Color.HSVToColor(hsv);
    }

    // ---- the record ---------------------------------------------------------------------

    private static Bitmap drawDisc(int size, Bitmap art, int accent) {
        Bitmap b = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(b);
        float r = size / 2f;
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        p.setColor(0xFF0E0E0F);
        c.drawCircle(r, r, r, p);
        // Grooves: fine rings in two greys, a little irregular like a pressed record.
        p.setStyle(Paint.Style.STROKE);
        float k = size / DISC;
        java.util.Random rnd = new java.util.Random(7);
        for (float gr = r * 0.97f; gr > r * 0.40f; gr -= 1.7f * k) {
            p.setStrokeWidth(0.7f * k);
            p.setColor(rnd.nextFloat() < 0.5f ? 0x1CFFFFFF : 0x10FFFFFF);
            c.drawCircle(r, r, gr, p);
        }
        // Track gaps.
        p.setColor(0xFF070707);
        p.setStrokeWidth(2.2f * k);
        for (float f : new float[]{0.86f, 0.74f, 0.63f, 0.52f}) {
            c.drawCircle(r, r, r * f, p);
        }
        // A satin sheen across, so the turning catches the light.
        p.setStyle(Paint.Style.FILL);
        p.setShader(new LinearGradient(0, 0, size, size,
                new int[]{0x00FFFFFF, 0x16FFFFFF, 0x00FFFFFF, 0x0CFFFFFF, 0x00FFFFFF},
                new float[]{0.18f, 0.34f, 0.5f, 0.68f, 0.84f}, Shader.TileMode.CLAMP));
        c.drawCircle(r, r, r * 0.98f, p);
        p.setShader(null);
        // Label: the cover, round, with a thin rim.
        float lr = r * 0.36f;
        if (art != null) {
            Matrix m = new Matrix();
            float s = (lr * 2f) / Math.min(art.getWidth(), art.getHeight());
            m.setScale(s, s);
            m.postTranslate(r - art.getWidth() * s / 2f, r - art.getHeight() * s / 2f);
            BitmapShader sh = new BitmapShader(art, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP);
            sh.setLocalMatrix(m);
            p.setShader(sh);
            c.drawCircle(r, r, lr, p);
            p.setShader(null);
        } else {
            p.setColor(accent);
            c.drawCircle(r, r, lr, p);
            p.setColor(0x33000000);
            p.setStyle(Paint.Style.STROKE);
            p.setStrokeWidth(1f * k);
            c.drawCircle(r, r, lr * 0.62f, p);
            p.setStyle(Paint.Style.FILL);
        }
        p.setStyle(Paint.Style.STROKE);
        p.setStrokeWidth(1.2f * k);
        p.setColor(0x40000000);
        c.drawCircle(r, r, lr, p);
        p.setStyle(Paint.Style.FILL);
        p.setColor(0xFF0B0A09);
        c.drawCircle(r, r, 4.5f * k, p);
        p.setColor(0x55FFFFFF);
        c.drawCircle(r, r, 2f * k, p);
        return b;
    }

    // ---- background ---------------------------------------------------------------------

    /** The room: dark, tinted by the cover, a soft light behind the record. Static. */
    private final class Back extends View {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private int fromBg;
        private int toBg;
        private long fadeAt;

        Back(Context c) {
            super(c);
            fromBg = toBg = bgOf(np);
        }

        void artChanged() {
            int next = bgOf(np);
            if (next == toBg) {
                return;
            }
            fromBg = currentBg(SystemClock.uptimeMillis());
            toBg = next;
            fadeAt = SystemClock.uptimeMillis();
            invalidate();
        }

        private int currentBg(long now) {
            float t = Motion.easeInOutSine(Motion.progress(now, fadeAt, 0L, 900L));
            return Motion.mix(fromBg, toBg, t);
        }

        @Override
        protected void onDraw(Canvas c) {
            long now = SystemClock.uptimeMillis();
            int bg = currentBg(now);
            c.drawColor(bg);
            c.save();
            c.translate(offX, offY);
            c.scale(scale, scale);
            int glow = Motion.mix(bg, accentOf(np), 0.22f);
            paint.setShader(new RadialGradient(SLEEVE_X + SLEEVE * 0.62f, SLEEVE_Y + SLEEVE * 0.5f, 430f,
                    new int[]{glow, Motion.withAlpha(glow, 0.35f), Motion.withAlpha(glow, 0f)},
                    new float[]{0f, 0.45f, 1f}, Shader.TileMode.CLAMP));
            c.drawRect(0, 0, W, H, paint);
            paint.setShader(null);
            c.restore();
            if (now - fadeAt < 900L) {
                postInvalidateDelayed(ANIM_FRAME_MS);
            }
        }
    }

    // ---- sleeve, words, controls --------------------------------------------------------

    private final class Front extends View {
        private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint stroke = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint text = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.SUBPIXEL_TEXT_FLAG);
        private final Paint image = new Paint(Paint.FILTER_BITMAP_FLAG);
        private final RectF r = new RectF();
        private final Path path = new Path();
        private final List<String> titleLines = new ArrayList<>();
        private String titleKey = "";
        private Bitmap sleeve;
        private long enterAt;
        private long trackAt;
        private String oldTitle = "";
        private String oldArtist = "";
        /** Press feedback: which control (0 none, 1 prev, 2 play, 3 next, 4 chevron, 5 pill, 6 strip). */
        private int pressed;
        private final Motion.Spring press = Motion.pressSpring();
        private long lastStep;
        private float downX;
        private float downY;
        private boolean swiping;

        // Hit areas (virtual).
        private final RectF hitPrev = new RectF(TEXT_X - 6f, 332f, TEXT_X + 66f, 392f);
        private final RectF hitPlay = new RectF(TEXT_X + 78f, 326f, TEXT_X + 150f, 398f);
        private final RectF hitNext = new RectF(TEXT_X + 162f, 332f, TEXT_X + 234f, 392f);
        private final RectF hitChevron = new RectF(700f, 8f, 796f, 72f);
        /** A tab hanging from the top edge, centred, as wide as the title needs. */
        private final RectF pill = new RectF(330f, -16f, 470f, 28f);
        private final RectF hitStrip = new RectF(0f, 446f, 800f, 480f);

        Front(Context c) {
            super(c);
            stroke.setStyle(Paint.Style.STROKE);
            stroke.setStrokeCap(Paint.Cap.ROUND);
            stroke.setStrokeJoin(Paint.Join.ROUND);
            text.setFontFeatureSettings("tnum");
        }

        void enter() {
            enterAt = SystemClock.uptimeMillis();
            invalidate();
        }

        void sceneChanged() {
            if (mode == EXPANDED) {
                invalidate();
            }
        }

        void artChanged() {
            if (sleeve != null) {
                sleeve.recycle();
            }
            sleeve = drawSleeve(Math.max(32, Math.round(SLEEVE * scale)));
            invalidate();
        }

        void nowPlayingChanged(AirPlay.NowPlaying old, AirPlay.NowPlaying n) {
            boolean text = !safe(old.title).equals(safe(n.title)) || !safe(old.artist).equals(safe(n.artist))
                    || !safe(old.album).equals(safe(n.album)) || !safe(old.sender).equals(safe(n.sender))
                    || !safe(old.source).equals(safe(n.source)) || old.canSkip != n.canSkip;
            if (!safe(old.title).equals(safe(n.title)) || !safe(old.artist).equals(safe(n.artist))) {
                oldTitle = safe(old.title);
                oldArtist = safe(old.artist);
                trackAt = SystemClock.uptimeMillis();
            }
            // Volume changes (a burst while the slider moves) show nothing here: no redraw.
            if (text || old.playing != n.playing || old.session != n.session || old.canControl != n.canControl
                    || old.durationMs != n.durationMs || Math.abs(old.positionNow() - n.positionNow()) > 400L) {
                invalidate();
            }
        }

        private Bitmap drawSleeve(int size) {
            Bitmap b = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
            Canvas c = new Canvas(b);
            Paint p = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
            if (np.art != null) {
                c.drawBitmap(np.art, null, new RectF(0, 0, size, size), p);
            } else {
                // No cover: a plain paper sleeve with the title's first character, letterpress.
                int base = DEFAULT_ART;
                p.setColor(Motion.mix(base, 0xFFE9E1D3, 0.78f));
                c.drawRect(0, 0, size, size, p);
                String t = safe(np.title);
                String g = t.isEmpty() ? "♪" : t.substring(0, t.offsetByCodePoints(0, 1));
                p.setTypeface(Fonts.serif);
                p.setTextSize(size * 0.5f);
                p.setTextAlign(Paint.Align.CENTER);
                p.setColor(Motion.withAlpha(base, 0.85f));
                Paint.FontMetrics fm = p.getFontMetrics();
                c.drawText(g, size / 2f, size / 2f - (fm.ascent + fm.descent) / 2f, p);
                p.setTypeface(Fonts.mono);
                p.setTextSize(size * 0.045f);
                p.setLetterSpacing(0.3f);
                p.setColor(Motion.withAlpha(base, 0.6f));
                c.drawText("bluetooth".equals(np.source) ? "BLUETOOTH" : "dlna".equals(np.source) ? "DLNA" : "AIRPLAY",
                        size / 2f, size * 0.9f, p);
            }
            // Cardboard: a light edge on top, the opening's shadow on the right.
            p.setShader(new LinearGradient(0, 0, 0, size * 0.25f, 0x22FFFFFF, 0x00FFFFFF, Shader.TileMode.CLAMP));
            c.drawRect(0, 0, size, size * 0.25f, p);
            p.setShader(new LinearGradient(size * 0.94f, 0, size, 0, 0x00000000, 0x30000000, Shader.TileMode.CLAMP));
            c.drawRect(size * 0.94f, 0, size, size, p);
            p.setShader(null);
            return b;
        }

        @Override
        protected void onDraw(Canvas c) {
            long now = SystemClock.uptimeMillis();
            float dt = lastStep == 0L ? 0.016f : (now - lastStep) / 1000f;
            lastStep = now;
            boolean moving = press.step(dt);
            c.save();
            c.translate(offX, offY);
            c.scale(scale, scale);
            if (mode == COLLAPSED) {
                drawPill(c);
            } else {
                moving |= drawPage(c, now);
            }
            c.restore();
            if (moving) {
                // 30 fps like the record: each frame re-renders this layer's text.
                postInvalidateDelayed(ANIM_FRAME_MS);
            } else if (mode == EXPANDED && np.playing) {
                // The clock: next whole second of the track.
                long pos = np.positionNow();
                postInvalidateDelayed(Math.max(80L, 1000L - pos % 1000L + 10L));
            } else {
                lastStep = 0L;
            }
        }

        private boolean drawPage(Canvas c, long now) {
            boolean moving = false;
            int accent = accentOf(np);
            int muted = Motion.withAlpha(INK, 0.52f);
            // Sleeve shadow, then the sleeve (the record turns behind it).
            // A soft shadow from stacked rounded rects (blur filters are not drawn by the GPU here).
            fill.setColor(0x12000000);
            for (int i = 0; i < 6; i++) {
                float g = 2f + i * 3f;
                r.set(SLEEVE_X + 2f - g, SLEEVE_Y + 10f - g * 0.6f, SLEEVE_X + SLEEVE + 2f + g, SLEEVE_Y + SLEEVE + 8f + g);
                c.drawRoundRect(r, g, g, fill);
            }
            if (sleeve != null) {
                r.set(SLEEVE_X, SLEEVE_Y, SLEEVE_X + SLEEVE, SLEEVE_Y + SLEEVE);
                c.drawBitmap(sleeve, null, r, image);
            }

            // Words: staggered on entry, a soft crossfade on a new track.
            float e1 = Motion.easeOutCubic(Motion.progress(now, enterAt, 80L, 520L));
            float e2 = Motion.easeOutCubic(Motion.progress(now, enterAt, 160L, 520L));
            float e3 = Motion.easeOutCubic(Motion.progress(now, enterAt, 240L, 520L));
            float swap = Motion.easeInOutSine(Motion.progress(now, trackAt, 0L, 560L));
            moving |= e3 < 1f || swap < 1f;

            String kicker = sourceLabel(np);
            if (!np.sender.isEmpty()) {
                kicker += "  ·  " + np.sender;
            }
            text.setTypeface(Fonts.mono);
            text.setTextSize(12.5f);
            text.setLetterSpacing(0.16f);
            text.setTextAlign(Paint.Align.LEFT);
            text.setColor(Motion.withAlpha(accent, 0.9f * e1));
            c.drawText(fit(kicker, TEXT_R - TEXT_X), TEXT_X, 104f + (1f - e1) * 10f, text);
            text.setLetterSpacing(0f);

            float y = 154f + (1f - e2) * 14f;
            if (swap < 1f && !oldTitle.isEmpty()) {
                drawTitle(c, oldTitle, y - swap * 10f, (1f - swap) * e2);
                drawTitle(c, title(), y + (1f - swap) * 12f, swap * e2);
            } else {
                drawTitle(c, title(), y, e2);
            }
            float after = y + (titleLines.size() - 1) * titleSize * 1.28f + 38f;
            text.setTypeface(ScenePage.MEDIUM);
            text.setTextSize(21f);
            text.setColor(Motion.withAlpha(INK, 0.86f * e3 * Math.max(swap, 0.001f)));
            c.drawText(fit(np.artist, TEXT_R - TEXT_X), TEXT_X, after, text);
            if (!np.album.isEmpty()) {
                text.setTypeface(ScenePage.REGULAR);
                text.setTextSize(15f);
                text.setColor(Motion.withAlpha(muted, e3 * Math.max(swap, 0.001f)));
                c.drawText(fit(np.album, TEXT_R - TEXT_X), TEXT_X, after + 27f, text);
            }

            drawProgress(c, accent, muted, e3);
            if (np.canControl && np.session) {
                drawControls(c, accent, e3);
            }
            drawChevron(c, muted, e1);
            drawStrip(c, muted, e3);
            return moving;
        }

        private String sourceLabel(AirPlay.NowPlaying n) {
            if ("bluetooth".equals(n.source)) {
                return "蓝牙";
            }
            if ("dlna".equals(n.source)) {
                return "投放";
            }
            return "AIRPLAY";
        }

        private String title() {
            String t = safe(np.title);
            if (t.isEmpty()) {
                return np.session ? "正在播放" : "播放结束";
            }
            return t;
        }

        private float titleSize = 36f;

        private void drawTitle(Canvas c, String t, float y, float alpha) {
            text.setTypeface(Fonts.serif);
            if (!t.equals(titleKey)) {
                titleKey = t;
                layoutTitle(t);
            }
            text.setTextSize(titleSize);
            text.setColor(Motion.withAlpha(INK, alpha));
            for (int i = 0; i < titleLines.size(); i++) {
                c.drawText(titleLines.get(i), TEXT_X, y + i * titleSize * 1.28f, text);
            }
        }

        /**
         * One line if it fits at 36 or 30; else two lines at 30, broken near the middle (no
         * one-character orphan), the second cut with an ellipsis if still too long.
         */
        private void layoutTitle(String t) {
            float w = TEXT_R - TEXT_X;
            titleLines.clear();
            for (float size : new float[]{36f, 30f}) {
                text.setTextSize(size);
                if (text.measureText(t) <= w) {
                    titleSize = size;
                    titleLines.add(t);
                    return;
                }
            }
            titleSize = 30f;
            text.setTextSize(titleSize);
            float full = text.measureText(t);
            // Narrowest width that still fits in two lines, so both lines are about as long.
            float lineW = Math.min(w, Math.max(full / 2f + 2f * titleSize, w * 0.6f));
            ScenePage.wrapWords(text, t, lineW, 2, titleLines);
            if (titleLines.size() == 2 && text.measureText(titleLines.get(1)) > w) {
                titleLines.clear();
                ScenePage.wrapWords(text, t, w, 2, titleLines);
            }
        }

        private void drawProgress(Canvas c, int accent, int muted, float a) {
            float top = 296f;
            long dur = np.durationMs;
            long pos = np.positionNow();
            float f = dur > 0 ? Math.min(1f, pos / (float) dur) : 0f;
            stroke.setStrokeWidth(1.4f);
            stroke.setColor(Motion.withAlpha(INK, 0.16f * a));
            c.drawLine(TEXT_X, top, TEXT_R, top, stroke);
            if (dur > 0) {
                float x = TEXT_X + (TEXT_R - TEXT_X) * f;
                stroke.setStrokeWidth(2f);
                stroke.setColor(Motion.withAlpha(accent, a));
                c.drawLine(TEXT_X, top, x, top, stroke);
                fill.setColor(Motion.withAlpha(accent, a));
                c.drawCircle(x, top, 3.6f, fill);
            }
            text.setTypeface(Fonts.mono);
            text.setTextSize(12.5f);
            text.setColor(Motion.withAlpha(muted, a));
            text.setTextAlign(Paint.Align.LEFT);
            c.drawText(clock(pos), TEXT_X, top + 24f, text);
            if (dur > 0) {
                text.setTextAlign(Paint.Align.RIGHT);
                c.drawText("-" + clock(Math.max(0L, dur - pos)), TEXT_R, top + 24f, text);
                text.setTextAlign(Paint.Align.LEFT);
            }
        }

        private void drawControls(Canvas c, int accent, float a) {
            float cy = 362f;
            float ps = Motion.pressScale(press.value);
            // Previous / next: two thin chevrons and a bar.
            if (np.canSkip) {
                drawSkip(c, hitPrev.centerX(), cy, -1, pressed == 1 ? ps : 1f, a);
                drawSkip(c, hitNext.centerX(), cy, 1, pressed == 3 ? ps : 1f, a);
            }
            // Play / pause in a hairline ring.
            float px = hitPlay.centerX();
            float s = pressed == 2 ? ps : 1f;
            c.save();
            c.scale(s, s, px, cy);
            stroke.setStrokeWidth(1.4f);
            stroke.setColor(Motion.withAlpha(INK, 0.5f * a));
            c.drawCircle(px, cy, 27f, stroke);
            fill.setColor(Motion.withAlpha(INK, a));
            if (np.playing) {
                c.drawRect(px - 7f, cy - 9f, px - 2.6f, cy + 9f, fill);
                c.drawRect(px + 2.6f, cy - 9f, px + 7f, cy + 9f, fill);
            } else {
                path.reset();
                path.moveTo(px - 5f, cy - 10f);
                path.lineTo(px + 10f, cy);
                path.lineTo(px - 5f, cy + 10f);
                path.close();
                c.drawPath(path, fill);
            }
            c.restore();
        }

        private void drawSkip(Canvas c, float cx, float cy, int dir, float s, float a) {
            c.save();
            c.scale(s * dir, s, cx, cy);
            fill.setColor(Motion.withAlpha(INK, 0.8f * a));
            path.reset();
            path.moveTo(cx - 9f, cy - 8f);
            path.lineTo(cx + 3f, cy);
            path.lineTo(cx - 9f, cy + 8f);
            path.close();
            c.drawPath(path, fill);
            c.drawRect(cx + 4f, cy - 8f, cx + 6.4f, cy + 8f, fill);
            c.restore();
        }

        private void drawChevron(Canvas c, int muted, float a) {
            float cx = 752f, cy = 40f;
            float s = pressed == 4 ? Motion.pressScale(press.value) : 1f;
            c.save();
            c.scale(s, s, cx, cy);
            stroke.setStrokeWidth(2f);
            stroke.setColor(Motion.withAlpha(INK, 0.7f * a));
            c.drawLine(cx - 9f, cy - 4f, cx, cy + 5f, stroke);
            c.drawLine(cx, cy + 5f, cx + 9f, cy - 4f, stroke);
            c.restore();
            text.setTypeface(Fonts.mono);
            text.setTextSize(11f);
            text.setLetterSpacing(0.2f);
            text.setTextAlign(Paint.Align.RIGHT);
            text.setColor(Motion.withAlpha(muted, a));
            c.drawText("任务", cx - 20f, cy + 4f, text);
            text.setTextAlign(Paint.Align.LEFT);
            text.setLetterSpacing(0f);
        }

        /** The Mac, one line: who is working, what waits for you, how much quota is left. */
        private void drawStrip(Canvas c, int muted, float a) {
            Scene s = scene;
            if (s == null || s.offline) {
                return;
            }
            float base = 469f;
            stroke.setStrokeWidth(1f);
            stroke.setColor(Motion.withAlpha(INK, 0.1f * a));
            c.drawLine(SLEEVE_X, 444f, TEXT_R, 444f, stroke);
            String state = s.status != null && s.status.state != null ? s.status.state : "idle";
            int dot = "waiting".equals(state) ? 0xFFF5A524 : "error".equals(state) ? 0xFFE5484D
                    : "working".equals(state) ? 0xFF3FB950 : Motion.withAlpha(INK, 0.4f);
            fill.setColor(Motion.withAlpha(dot, a));
            c.drawCircle(SLEEVE_X + 4f, base - 4.5f, 4f, fill);
            String who = s.status != null && s.status.agent != null && !s.status.agent.isEmpty()
                    ? s.status.agent + " " : "";
            String line = who + ScenePage.stateVerb(state);
            if (s.status != null && s.status.title != null && !s.status.title.isEmpty()
                    && !"idle".equals(state)) {
                line += " · " + s.status.title;
            }
            StringBuilder right = new StringBuilder();
            if (s.approval != null) {
                right.append(1 + Math.max(0, s.approval.more)).append(" 个待批");
            }
            String quota = quotaText(s);
            if (quota != null) {
                if (right.length() > 0) {
                    right.append("   ");
                }
                right.append(quota);
            }
            text.setTypeface(ScenePage.REGULAR);
            text.setTextSize(14f);
            text.setTextAlign(Paint.Align.RIGHT);
            text.setColor(Motion.withAlpha(s.approval != null ? 0xFFF5A524 : muted, a));
            float rw = right.length() > 0 ? text.measureText(right.toString()) : 0f;
            if (rw > 0f) {
                c.drawText(right.toString(), 760f, base, text);
            }
            text.setTextAlign(Paint.Align.LEFT);
            text.setColor(Motion.withAlpha(INK, 0.72f * a));
            c.drawText(fit(line, TEXT_R - SLEEVE_X - 16f - rw - 24f), SLEEVE_X + 16f, base, text);
        }

        /** The tightest quota: pct is what is left, 0..100. */
        private String quotaText(Scene s) {
            Scene.Quota low = null;
            for (Scene.Quota q : s.quotas) {
                if (q.primary != null && (low == null || q.primary.pct < low.primary.pct)) {
                    low = q;
                }
            }
            if (low == null) {
                return null;
            }
            String who = low.shortName != null && !low.shortName.isEmpty() ? low.shortName : "额度";
            return String.format(Locale.US, "%s 余 %d%%", who, Math.round(Math.max(0f, low.primary.pct)));
        }

        private void drawPill(Canvas c) {
            text.setTypeface(ScenePage.MEDIUM);
            text.setTextSize(13.5f);
            text.setTextAlign(Paint.Align.LEFT);
            String t = fit(title(), 190f);
            float w = Math.max(120f, 36f + text.measureText(t) + 18f);
            pill.set(W / 2f - w / 2f, -16f, W / 2f + w / 2f, 28f);
            float s = pressed == 5 ? Motion.pressScale(press.value) : 1f;
            c.save();
            c.scale(s, s, pill.centerX(), 0f);
            fill.setColor(0xF2161412);
            c.drawRoundRect(pill, 15f, 15f, fill);
            int accent = accentOf(np);
            // Three still bars: an equaliser at rest (no per-frame animation on other pages).
            fill.setColor(np.playing ? accent : Motion.withAlpha(INK, 0.4f));
            float bx = pill.left + 15f, by = 19f;
            float[] hs = {8f, 13f, 10f};
            for (int i = 0; i < 3; i++) {
                c.drawRect(bx + i * 5f, by - hs[i], bx + i * 5f + 2.6f, by, fill);
            }
            text.setColor(INK);
            c.drawText(t, pill.left + 36f, 18.5f, text);
            c.restore();
        }

        private final java.util.HashMap<String, String> fitCache = new java.util.HashMap<>();

        private String fit(String s, float maxW) {
            String key = s + '\u0001' + maxW + '\u0001' + text.getTextSize() + '\u0001'
                    + System.identityHashCode(text.getTypeface()) + '\u0001' + text.getLetterSpacing();
            String hit = fitCache.get(key);
            if (hit == null) {
                hit = text.measureText(s) <= maxW ? s
                        : android.text.TextUtils.ellipsize(s, new android.text.TextPaint(text), maxW,
                        android.text.TextUtils.TruncateAt.END).toString();
                if (fitCache.size() > 64) {
                    fitCache.clear();
                }
                fitCache.put(key, hit);
            }
            return hit;
        }

        // ---- touch ----------------------------------------------------------------------

        @Override
        public boolean onTouchEvent(MotionEvent e) {
            float vx = (e.getX() - offX) / scale, vy = (e.getY() - offY) / scale;
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    if (mode == COLLAPSED && !hit(pill, vx, vy, 10f)) {
                        return false; // the page below gets it
                    }
                    ScenePage.lastTouchAt = SystemClock.uptimeMillis();
                    downX = vx;
                    downY = vy;
                    swiping = false;
                    pressed = target(vx, vy);
                    if (pressed != 0) {
                        Motion.pressDown(press);
                        lastStep = 0L;
                        invalidate();
                    }
                    return true;
                case MotionEvent.ACTION_MOVE:
                    if (mode == EXPANDED && vy - downY > 30f && Math.abs(vy - downY) > Math.abs(vx - downX)) {
                        swiping = true;
                        release();
                    }
                    return true;
                case MotionEvent.ACTION_UP: {
                    int which = pressed;
                    release();
                    if (swiping) {
                        if (vy - downY > 70f) {
                            collapseByUser();
                        }
                        return true;
                    }
                    if (which != 0 && which == target(vx, vy)) {
                        act(which);
                    }
                    return true;
                }
                case MotionEvent.ACTION_CANCEL:
                    release();
                    return true;
                default:
                    return true;
            }
        }

        private void release() {
            if (pressed != 0) {
                Motion.pressUp(press);
                lastStep = 0L;
                invalidate();
            }
            pressed = 0;
        }

        private int target(float x, float y) {
            if (mode == COLLAPSED) {
                return hit(pill, x, y, 10f) ? 5 : 0;
            }
            if (np.canControl && np.session) {
                if (np.canSkip && hit(hitPrev, x, y, 0f)) {
                    return 1;
                }
                if (hit(hitPlay, x, y, 0f)) {
                    return 2;
                }
                if (np.canSkip && hit(hitNext, x, y, 0f)) {
                    return 3;
                }
            }
            if (hit(hitChevron, x, y, 0f)) {
                return 4;
            }
            if (scene != null && hit(hitStrip, x, y, 0f)) {
                return 6;
            }
            return 0;
        }

        private boolean hit(RectF rr, float x, float y, float slop) {
            return x >= rr.left - slop && x <= rr.right + slop && y >= rr.top - slop && y <= rr.bottom + slop;
        }

        private void act(int which) {
            switch (which) {
                case 1:
                    Sfx.get().play(Sfx.TICK, 0.9f, 40);
                    AirPlay.command("previous");
                    break;
                case 2:
                    Sfx.get().play(Sfx.TICK, 1f, 40);
                    AirPlay.command(np.playing ? "pause" : "play");
                    break;
                case 3:
                    Sfx.get().play(Sfx.TICK, 1.1f, 40);
                    AirPlay.command("next");
                    break;
                case 4:
                case 6:
                    collapseByUser();
                    break;
                case 5:
                    dismissed = false;
                    setMode(EXPANDED, true);
                    break;
                default:
                    break;
            }
        }
    }

    private void collapseByUser() {
        dismissed = true;
        setMode(np.session ? COLLAPSED : HIDDEN, true);
    }

    private static String safe(String s) {
        return s == null ? "" : s.trim();
    }

    private static String clock(long ms) {
        long s = ms / 1000L;
        return String.format(Locale.US, "%d:%02d", s / 60L, s % 60L);
    }
}
