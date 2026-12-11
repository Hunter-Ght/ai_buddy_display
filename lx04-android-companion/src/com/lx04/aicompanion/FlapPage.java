package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.os.SystemClock;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Random;

/**
 * 翻牌屏: an airport split-flap departures board in colour, drawn and animated by the speaker.
 * Jobs are flights (Codex → CX 6991), their latest sentence the destination, their state the
 * status column: 登机中 (running, green), 请确认 (waits for you, amber, blinking lamp), 延误
 * (failed, red), 已到达 (done, cyan). Quotas are the fuel gauges at the bottom.
 *
 * <p>Whenever a character changes, its tile flips through a few random glyphs to the new one,
 * the columns cascading left to right with a soft clatter, like the real thing. While nothing
 * flips the whole board is one GPU sprite; only the lamp, the clock colon and pressed rows are
 * drawn live.
 */
final class FlapPage extends ScenePage implements Sprite.Painter, JobSheet.Host {
    // Palette: graphite board, warm white glyphs, signal colours of real departure boards.
    private static final int BG = 0xFF0B0D10;
    private static final int TILE_TOP = 0xFF262A31;
    private static final int TILE_BOTTOM = 0xFF1C1F25;
    private static final int HINGE = 0xFF07080A;
    private static final int GLYPH = 0xFFF3EFE4;
    private static final int MUTED = 0xFF7D8696;
    private static final int RULE = 0xFF1B1F25;
    private static final int AMBER = 0xFFFFB020;
    private static final int GREEN = 0xFF39D98A;
    private static final int CYAN = 0xFF4CC9F0;
    private static final int RED = 0xFFFF5A5F;
    private static final int GREY = 0xFF8A93A3;
    private static final int OFF = 0xFF2A2F37;

    private static final Typeface MONO = Typeface.create(Typeface.MONOSPACE, Typeface.BOLD);
    private static final String LATIN_POOL = "ABCDEFGHJKLMNPRSTUVWXYZ0123456789";
    private static final String CJK_POOL = "登机中确认延误已到达出发航班准时取消飞行候补晚点返航";

    private static final int ROWS = 4;
    private static final int DEST = 16;
    private static final long STEP_MS = 64L;

    /** One split-flap tile. */
    private static final class Cell {
        final RectF r = new RectF();
        float size;
        Typeface face;
        int color = GLYPH;
        String cur = "";
        String target = "";
        String next = "";
        /** Remaining intermediate glyphs before the target. */
        int left;
        long stepAt = -1L;
        boolean latin;
    }

    private final List<Cell> cells = new ArrayList<>();
    private final Cell[] heroStatus = new Cell[3];
    private final Cell[] clock = new Cell[4];
    private final Cell[][] rowFlight = new Cell[ROWS][6];
    private final Cell[][] rowDest = new Cell[ROWS][DEST];
    private final Cell[][] rowTime = new Cell[ROWS][5];
    private final Cell[][] rowStatus = new Cell[ROWS][3];
    private final RectF[] rowBox = new RectF[ROWS];
    private final RectF heroBox = new RectF(16f, 72f, 784f, 198f);
    private final RectF clockBox = new RectF();
    private final RectF fuelBox = new RectF(16f, 414f, 784f, 474f);
    private final Random random = new Random();
    private final Sprite board;
    private final JobSheet sheet;
    private final RectF r = new RectF();
    private final Path plane = new Path();
    private final Paint glyph = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.SUBPIXEL_TEXT_FLAG);

    private final List<Scene.Job> shown = new ArrayList<>();
    private Scene.Job hero;
    private int heroColor = GREY;
    private String heroFlight = "";
    private String heroDest = "";
    private String heroMeta = "";
    private String prevHeroDest = "";
    private long heroChangedAt = -1L;
    private final int[] rowColor = new int[ROWS];
    private final boolean[] rowWait = new boolean[ROWS];
    private boolean heroWait;
    private long boardKey;
    private boolean flipping;
    private long lastClack;
    private int pressedRow = -1;
    private boolean pressedHero;
    private final Motion.Spring pressGlow = new Motion.Spring(0f, 600f, 30f);

    FlapPage(Context context, AssetStore store) {
        super(context, store);
        board = new Sprite(this, "flap-board", 0, 0);
        sheet = new JobSheet(this, this);
        sheet.setColors(0xFF18202C, 0xFF8A95A6, 0xFFFFFFFF, 0xFFEEF1F6, AMBER);
        glyph.setTextAlign(Paint.Align.CENTER);
        layout();
        buildPlane();
    }

    // ---- layout -----------------------------------------------------------------------------

    private Cell cell(float x, float y, float w, float h, float size, Typeface face, boolean latin) {
        Cell c = new Cell();
        c.r.set(x, y, x + w, y + h);
        c.size = size;
        c.face = face;
        c.latin = latin;
        cells.add(c);
        return c;
    }

    private void layout() {
        // Clock: four tiles at the top right.
        float cw = 34f, ch = 46f, gap = 4f;
        float x = 776f - (cw * 4 + gap * 2 + 16f);
        clockBox.set(x - 6f, 8f, 782f, 60f);
        for (int i = 0; i < 4; i++) {
            clock[i] = cell(x, 10f, cw, ch, 34f, MONO, true);
            x += cw + (i == 1 ? 16f + gap : gap);
        }
        // Hero status: three big tiles.
        for (int i = 0; i < 3; i++) {
            heroStatus[i] = cell(28f + i * 70f, 86f, 64f, 78f, 46f, BOLD, false);
        }
        // Rows: flight (6), destination (16), time (5), status (3).
        for (int row = 0; row < ROWS; row++) {
            float y = 238f + row * 44f;
            rowBox[row] = new RectF(16f, y - 4f, 784f, y + 38f);
            for (int i = 0; i < 6; i++) {
                rowFlight[row][i] = cell(24f + i * 19f, y, 17f, 34f, 20f, MONO, true);
            }
            for (int i = 0; i < DEST; i++) {
                rowDest[row][i] = cell(146f + i * 24.5f, y, 22.5f, 34f, 18f, BOLD, false);
            }
            for (int i = 0; i < 5; i++) {
                rowTime[row][i] = cell(550f + i * 17f, y, 15.5f, 34f, 18f, MONO, true);
            }
            for (int i = 0; i < 3; i++) {
                rowStatus[row][i] = cell(652f + i * 30f, y, 28f, 34f, 18f, BOLD, false);
            }
        }
    }

    private void buildPlane() {
        // A small airliner seen from above, nose to the right.
        plane.reset();
        plane.moveTo(0f, -2f);
        plane.lineTo(14f, -2f);
        plane.quadTo(20f, -1.5f, 22f, 0f);
        plane.quadTo(20f, 1.5f, 14f, 2f);
        plane.lineTo(0f, 2f);
        plane.close();
        plane.moveTo(6f, -1.5f);
        plane.lineTo(1f, -13f);
        plane.lineTo(4f, -13f);
        plane.lineTo(12f, -1.5f);
        plane.close();
        plane.moveTo(6f, 1.5f);
        plane.lineTo(1f, 13f);
        plane.lineTo(4f, 13f);
        plane.lineTo(12f, 1.5f);
        plane.close();
        plane.moveTo(0.5f, -1.5f);
        plane.lineTo(-3f, -6f);
        plane.lineTo(-1f, -6f);
        plane.lineTo(3f, -1.5f);
        plane.close();
        plane.moveTo(0.5f, 1.5f);
        plane.lineTo(-3f, 6f);
        plane.lineTo(-1f, 6f);
        plane.lineTo(3f, 1.5f);
        plane.close();
    }

    // ---- data -------------------------------------------------------------------------------

    @Override
    int backgroundColor() {
        return BG;
    }

    @Override
    void onBind(Scene s, boolean animate) {
        long now = SystemClock.uptimeMillis();
        shown.clear();
        List<Scene.Job> ordered = ordered(s.jobs);
        hero = ordered.isEmpty() ? null : ordered.get(0);
        for (int i = 1; i < ordered.size() && shown.size() < ROWS; i++) {
            shown.add(ordered.get(i));
        }
        long nowSec = s.nowSec(SystemClock.elapsedRealtime());
        // Hero
        String word;
        if (s.offline) {
            word = "停飞";
            heroColor = GREY;
            heroFlight = "LX 0404";
            heroDest = s.giftOffline ? "等待连接电脑 · 先陪着你" : "没连上电脑";
            heroMeta = "连上后自动恢复显示";
        } else if (hero == null) {
            word = "准时";
            heroColor = GREY;
            heroFlight = "—";
            heroDest = "暂无航班 · 一切安静";
            heroMeta = "今天完成了 " + s.today.done + " 件事";
        } else {
            word = statusWord(hero);
            heroColor = statusColor(hero);
            heroFlight = flight(hero);
            heroDest = hero.headline();
            heroMeta = "起飞 " + hhmm(hero.start) + " · " + flightTime(hero, nowSec)
                    + (hero.ws == null || hero.ws.isEmpty() ? "" : " · " + hero.ws);
        }
        heroWait = hero != null && "wait".equals(hero.lane);
        if (!heroDest.equals(prevHeroDest)) {
            heroChangedAt = animate ? now : -1L;
            prevHeroDest = heroDest;
        }
        setWord(heroStatus, word, heroColor, animate, now, 0);
        // Rows
        for (int row = 0; row < ROWS; row++) {
            Scene.Job j = row < shown.size() ? shown.get(row) : null;
            int col = j == null ? GLYPH : statusColor(j);
            rowColor[row] = col;
            rowWait[row] = j != null && "wait".equals(j.lane);
            long delay = 120L + row * 70L;
            setWord(rowFlight[row], j == null ? "" : flight(j).replace(" ", ""), GLYPH, animate, now, delay);
            setWord(rowDest[row], j == null ? "" : j.headline(), GLYPH, animate, now, delay + 60L);
            setWord(rowTime[row], j == null ? "" : hhmm(j.start), GLYPH, animate, now, delay + 400L);
            setWord(rowStatus[row], j == null ? "" : statusWord(j), col, animate, now, delay + 480L);
        }
        updateClock(animate, now);
        sheet.rebind(s);
        boardKey++;
    }

    private void updateClock(boolean animate, long now) {
        if (scene == null) {
            return;
        }
        String t = hhmm(scene.nowSec(SystemClock.elapsedRealtime())).replace(":", "");
        setWord(clock, t, GLYPH, animate, now, 0);
    }

    /** Assigns a word to a run of tiles (one character each, cut to fit, blanks after). */
    private void setWord(Cell[] run, String word, int color, boolean animate, long now, long delay) {
        int[] cps = word == null ? new int[0] : word.codePoints().toArray();
        boolean changed = false;
        for (int i = 0; i < run.length; i++) {
            Cell c = run[i];
            String t = i < cps.length ? new String(Character.toChars(cps[i])) : "";
            if (i == run.length - 1 && cps.length > run.length) {
                t = "…";
            }
            if (c.color != color) {
                c.color = color;
                changed = true;
            }
            if (t.equals(c.target)) {
                continue;
            }
            changed = true;
            c.target = t;
            if (!animate || !isActivePage()) {
                c.cur = t;
                c.left = 0;
                c.stepAt = -1L;
                continue;
            }
            int extra = ScenePage.fxLevel == 0 ? 0 : ScenePage.fxLevel == 1 ? 1 : 2 + random.nextInt(3);
            c.left = extra;
            c.stepAt = now + delay + i * 32L;
            c.next = extra > 0 ? randomGlyph(c) : t;
        }
        if (changed) {
            boardKey++;
            if (animate) {
                flipping = true;
                invalidate();
            }
        }
    }

    private String randomGlyph(Cell c) {
        String pool = c.latin ? LATIN_POOL : CJK_POOL;
        return String.valueOf(pool.charAt(random.nextInt(pool.length())));
    }

    @Override
    void onEnter() {
        super.onEnter();
        // Arriving on the page: the whole board shuffles once into place.
        reflipAll(SystemClock.uptimeMillis());
    }

    private void reflipAll(long now) {
        int k = 0;
        for (Cell c : cells) {
            if (c.target.isEmpty() && c.cur.isEmpty()) {
                continue;
            }
            int extra = ScenePage.fxLevel == 0 ? 0 : 1 + random.nextInt(ScenePage.fxLevel == 2 ? 3 : 1);
            c.left = extra;
            c.next = extra > 0 ? randomGlyph(c) : c.target;
            c.stepAt = now + (long) (c.r.left * 0.9f) + (long) (c.r.top * 0.5f) + (k++ % 3) * 8L;
        }
        flipping = true;
        boardKey++;
        invalidate();
    }

    // ---- drawing ----------------------------------------------------------------------------

    private long lastMinute = -1L;

    @Override
    long idleFrameMs() {
        // The lamp of a waiting flight blinks; otherwise only the clock colon (and the minute).
        return heroWait || anyRowWait() ? 66L : 500L;
    }

    private boolean anyRowWait() {
        for (boolean w : rowWait) {
            if (w) {
                return true;
            }
        }
        return false;
    }

    @Override
    boolean drawPage(Canvas c, long now) {
        if (scene == null) {
            return false;
        }
        long minute = scene.nowSec(SystemClock.elapsedRealtime()) / 60L;
        if (minute != lastMinute) {
            boolean first = lastMinute < 0L;
            lastMinute = minute;
            updateClock(!first, now);
            if (!first) {
                onBind(scene, true); // "已飞 12 分钟" and friends
            }
        }
        boolean fast = false;
        if (flipping) {
            flipping = stepFlaps(now);
            fast = flipping;
        }
        boolean heroAnim = heroChangedAt >= 0L && now - heroChangedAt < 600L;
        if (flipping || heroAnim) {
            paintBoard(c, now, true);
        } else {
            board.draw(c, FULL, boardKey, 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
        }
        fast |= drawLive(c, now);
        fast |= sheet.draw(c, now);
        return fast;
    }

    private static final RectF FULL = new RectF(0f, 0f, W, H);

    /** Advances every tile's flip; true while any tile still moves. */
    private boolean stepFlaps(long now) {
        boolean any = false;
        boolean clack = false;
        for (Cell c : cells) {
            if (c.stepAt < 0L) {
                continue;
            }
            any = true;
            if (now >= c.stepAt + STEP_MS) {
                c.cur = c.next;
                clack = true;
                if (c.left > 0) {
                    c.left--;
                    c.next = c.left > 0 ? randomGlyph(c) : c.target;
                    c.stepAt = now;
                } else if (!c.cur.equals(c.target)) {
                    c.next = c.target;
                    c.stepAt = now;
                } else {
                    c.stepAt = -1L;
                }
            }
        }
        if (clack && now - lastClack > 55L) {
            lastClack = now;
            sfx(Sfx.TICK, 1.5f + random.nextFloat() * 0.5f);
        }
        if (!any) {
            boardKey++;
        }
        return any;
    }

    @Override
    public void paint(Canvas c, int id) {
        paintBoard(c, SystemClock.uptimeMillis(), false);
    }

    private void paintBoard(Canvas c, long now, boolean live) {
        c.drawColor(BG);
        // Header
        int save = c.save();
        c.translate(30f, 36f);
        c.scale(1.05f, 1.05f);
        fill.setColor(AMBER);
        c.drawPath(plane, fill);
        c.restoreToCount(save);
        setText(26f, BOLD, GLYPH);
        c.drawText("出发", 64f, 45f, text);
        setText(13f, MEDIUM, AMBER);
        text.setLetterSpacing(0.3f);
        c.drawText("DEPARTURES", 126f, 44f, text);
        text.setLetterSpacing(0f);
        fill.setColor(RULE);
        c.drawRect(16f, 66f, 784f, 67.5f, fill);

        // Hero: big status tiles, flight + destination + meta.
        for (Cell cell : heroStatus) {
            drawCell(c, cell, now, live);
        }
        float tx = 28f + 3 * 70f + 18f;
        setText(24f, MONO, AMBER);
        text.setLetterSpacing(0.06f);
        c.drawText(heroFlight, tx, 112f, text);
        text.setLetterSpacing(0f);
        float dy = 0f;
        float da = 1f;
        if (live && heroChangedAt >= 0L) {
            float p = Motion.easeOutCubic(Motion.progress(now, heroChangedAt, 160L, 420L));
            dy = 14f * (1f - p);
            da = p;
        }
        setText(23f, BOLD, Motion.withAlpha(GLYPH, da));
        float lineY = 146f + dy;
        List<String> lines = wrapLines(heroDest, 784f - tx - 12f, 2);
        for (String l : lines) {
            c.drawText(l, tx, lineY, text);
            lineY += 30f;
        }
        setText(14f, MEDIUM, MUTED);
        c.drawText(fit(heroMeta, 784f - tx - 12f), tx, lines.size() > 1 ? 196f : 172f, text);
        fill.setColor(RULE);
        c.drawRect(16f, 206f, 784f, 207.5f, fill);

        // Column heads
        setText(12f, MEDIUM, MUTED);
        text.setLetterSpacing(0.12f);
        c.drawText("航班 FLIGHT", 24f, 226f, text);
        c.drawText("目的地 DESTINATION", 146f, 226f, text);
        c.drawText("时间", 550f, 226f, text);
        c.drawText("状态 STATUS", 652f, 226f, text);
        text.setLetterSpacing(0f);

        // Rows
        for (int row = 0; row < ROWS; row++) {
            for (Cell cell : rowFlight[row]) {
                drawCell(c, cell, now, live);
            }
            for (Cell cell : rowDest[row]) {
                drawCell(c, cell, now, live);
            }
            for (Cell cell : rowTime[row]) {
                drawCell(c, cell, now, live);
            }
            for (Cell cell : rowStatus[row]) {
                drawCell(c, cell, now, live);
            }
            // Lamp housing (the light itself is drawn live).
            fill.setColor(OFF);
            c.drawCircle(762f, rowBox[row].centerY() - 2f, 7f, fill);
        }
        // Clock
        for (Cell cell : clock) {
            drawCell(c, cell, now, live);
        }
        fill.setColor(GLYPH);
        float colonX = clock[1].r.right + 10f;
        c.drawCircle(colonX, 26f, 3f, fill);
        c.drawCircle(colonX, 44f, 3f, fill);

        drawFuel(c);
    }

    private void drawFuel(Canvas c) {
        fill.setColor(RULE);
        c.drawRect(16f, 416f, 784f, 417.5f, fill);
        setText(12f, MEDIUM, MUTED);
        text.setLetterSpacing(0.12f);
        c.drawText("燃油 FUEL", 24f, 450f, text);
        text.setLetterSpacing(0f);
        if (scene == null || scene.quotas.isEmpty()) {
            setText(14f, MEDIUM, MUTED);
            c.drawText(scene != null && scene.offline ? "连上电脑后显示额度" : "暂无额度数据", 120f, 450f, text);
            return;
        }
        int n = Math.min(3, scene.quotas.size());
        float x = 112f;
        float w = (784f - x) / n;
        for (int i = 0; i < n; i++) {
            Scene.Quota q = scene.quotas.get(i);
            Scene.Window win = q.primary != null ? q.primary : q.secondary;
            float pct = win == null ? 0f : win.pct;
            float bx = x + i * w;
            setText(14f, BOLD, GLYPH);
            c.drawText(fit(q.name, w - 132f), bx, 450f, text);
            int lit = Math.round(pct / 10f);
            int col = pct <= 10f ? RED : pct <= 30f ? AMBER : GREEN;
            float sx = bx + w - 124f;
            for (int k = 0; k < 10; k++) {
                fill.setColor(k < lit ? col : OFF);
                r.set(sx + k * 8f, 437f, sx + k * 8f + 5.5f, 455f);
                c.drawRoundRect(r, 1.5f, 1.5f, fill);
            }
            setText(14f, MONO, col);
            drawTextRight(c, Math.round(pct) + "%", bx + w - 6f, 451f, 44f);
        }
    }

    /** A tile: two shaded halves, the hinge, the glyph — or a flap in mid-fall. */
    private void drawCell(Canvas c, Cell cell, long now, boolean live) {
        RectF b = cell.r;
        float hinge = b.centerY();
        float rad = Math.min(4f, b.width() * 0.16f);
        fill.setColor(TILE_BOTTOM);
        c.drawRoundRect(b, rad, rad, fill);
        fill.setColor(TILE_TOP);
        r.set(b.left, b.top, b.right, hinge);
        c.drawRoundRect(r, rad, rad, fill);
        c.drawRect(b.left, hinge - rad, b.right, hinge, fill);
        boolean moving = live && cell.stepAt >= 0L && now >= cell.stepAt;
        if (!moving) {
            drawGlyph(c, cell, cell.cur, b.top, b.bottom);
        } else {
            float t = Motion.clamp((now - cell.stepAt) / (float) STEP_MS, 0f, 1f);
            // Behind the moving flap: the next glyph's top, the current glyph's bottom.
            drawGlyph(c, cell, cell.next, b.top, hinge);
            drawGlyph(c, cell, cell.cur, hinge, b.bottom);
            int save = c.save();
            if (t < 0.5f) {
                // The current top half falls toward the hinge.
                float k = 1f - t / 0.5f;
                c.scale(1f, Math.max(0.02f, k), b.centerX(), hinge);
                fill.setColor(Motion.mix(TILE_TOP, 0xFF000000, 0.35f * (1f - k)));
                c.drawRect(b.left, b.top + rad, b.right, hinge, fill);
                r.set(b.left, b.top, b.right, b.top + rad * 2f);
                c.drawRoundRect(r, rad, rad, fill);
                drawGlyph(c, cell, cell.cur, b.top, hinge);
            } else {
                // ...and lands as the next glyph's bottom half.
                float k = (t - 0.5f) / 0.5f;
                c.scale(1f, Math.max(0.02f, k), b.centerX(), hinge);
                fill.setColor(Motion.mix(TILE_BOTTOM, 0xFFFFFFFF, 0.06f * (1f - k)));
                c.drawRect(b.left, hinge, b.right, b.bottom - rad, fill);
                r.set(b.left, b.bottom - rad * 2f, b.right, b.bottom);
                c.drawRoundRect(r, rad, rad, fill);
                drawGlyph(c, cell, cell.next, hinge, b.bottom);
            }
            c.restoreToCount(save);
        }
        fill.setColor(HINGE);
        c.drawRect(b.left, hinge - 0.75f, b.right, hinge + 0.75f, fill);
    }

    private void drawGlyph(Canvas c, Cell cell, String g, float clipTop, float clipBottom) {
        if (g == null || g.isEmpty()) {
            return;
        }
        RectF b = cell.r;
        int save = c.save();
        c.clipRect(b.left, clipTop, b.right, clipBottom);
        glyph.setTypeface(cell.face);
        glyph.setTextSize(cell.size);
        glyph.setColor(cell.color);
        c.drawText(g, b.centerX(), b.centerY() + cell.size * 0.36f, glyph);
        c.restoreToCount(save);
    }

    /** Lamps (blink while a flight waits), the clock colon, a pressed row. */
    private boolean drawLive(Canvas c, long now) {
        boolean fast = pressGlow.step(0.016f);
        float blink = (now % 1000L) < 560L ? 1f : 0.18f;
        for (int row = 0; row < ROWS; row++) {
            if (row >= shown.size()) {
                continue;
            }
            int col = rowColor[row];
            float a = rowWait[row] ? blink : 1f;
            fill.setColor(Motion.withAlpha(col, 0.25f * a));
            c.drawCircle(762f, rowBox[row].centerY() - 2f, 11f, fill);
            fill.setColor(Motion.withAlpha(col, a));
            c.drawCircle(762f, rowBox[row].centerY() - 2f, 5.5f, fill);
        }
        if (hero != null) {
            float a = heroWait ? blink : 1f;
            float lx = 28f + 3 * 70f - 4f, ly = 182f;
            fill.setColor(Motion.withAlpha(heroColor, 0.25f * a));
            c.drawCircle(lx, ly, 10f, fill);
            fill.setColor(Motion.withAlpha(heroColor, a));
            c.drawCircle(lx, ly, 5f, fill);
        }
        // The clock colon blinks with the seconds.
        if ((now / 1000L) % 2L == 1L) {
            fill.setColor(TILE_TOP);
            float colonX = clock[1].r.right + 10f;
            c.drawCircle(colonX, 26f, 3.5f, fill);
            c.drawCircle(colonX, 44f, 3.5f, fill);
            fill.setColor(BG);
            c.drawCircle(colonX, 26f, 3.5f, fill);
            c.drawCircle(colonX, 44f, 3.5f, fill);
        }
        // Pressed: an amber edge and a lift of light over the row.
        float g = pressGlow.value;
        if (g > 0.01f) {
            RectF b = pressedHero ? heroBox : pressedRow >= 0 ? rowBox[pressedRow] : null;
            if (b != null) {
                fill.setColor(Motion.withAlpha(0xFFFFFFFF, 0.06f * g));
                c.drawRoundRect(b, 10f, 10f, fill);
                stroke.setStrokeWidth(2f);
                stroke.setColor(Motion.withAlpha(AMBER, 0.8f * g));
                c.drawRoundRect(b, 10f, 10f, stroke);
            }
        }
        return fast || heroChangedAt >= 0L && now - heroChangedAt < 700L;
    }

    // ---- words ------------------------------------------------------------------------------

    static List<Scene.Job> ordered(List<Scene.Job> jobs) {
        List<Scene.Job> out = new ArrayList<>(jobs);
        java.util.Collections.sort(out, new java.util.Comparator<Scene.Job>() {
            @Override
            public int compare(Scene.Job a, Scene.Job b) {
                int ra = rank(a), rb = rank(b);
                if (ra != rb) {
                    return ra - rb;
                }
                return Long.compare(b.upd, a.upd);
            }
        });
        return out;
    }

    static int rank(Scene.Job j) {
        switch (j.lane) {
            case "wait":
                return 0;
            case "fail":
                return 1;
            case "run":
                return 2;
            case "fresh":
                return 3;
            default:
                return 4;
        }
    }

    private static String statusWord(Scene.Job j) {
        switch (j.lane) {
            case "wait":
                return "请确认";
            case "fail":
                return "延误";
            case "run":
                return "登机中";
            case "fresh":
                return "已到达";
            default:
                return "error".equals(j.state) ? "取消" : "已到达";
        }
    }

    private static int statusColor(Scene.Job j) {
        switch (j.lane) {
            case "wait":
                return AMBER;
            case "fail":
                return RED;
            case "run":
                return GREEN;
            case "fresh":
                return CYAN;
            default:
                return GREY;
        }
    }

    /** "CX 6991": airline code from the agent, a stable number from the job. */
    static String flight(Scene.Job j) {
        String a = j.agent == null ? "" : j.agent.toLowerCase(Locale.ROOT);
        String code;
        if (a.contains("codex")) {
            code = "CX";
        } else if (a.contains("claude")) {
            code = "CC";
        } else if (a.contains("cindy")) {
            code = "CD";
        } else if (a.contains("antigravity") || a.contains("gemini")) {
            code = "AG";
        } else if (a.contains("workbuddy")) {
            code = "WB";
        } else {
            String up = (j.agent == null ? "XX" : j.agent.replaceAll("[^A-Za-z]", "") + "XX").toUpperCase(Locale.ROOT);
            code = up.substring(0, 2);
        }
        int n = 1000 + Math.abs(j.id.hashCode() % 9000);
        return code + " " + n;
    }

    private static String flightTime(Scene.Job j, long nowSec) {
        if ("run".equals(j.lane)) {
            return "已飞 " + FocusPage.mins(nowSec - j.start);
        } else if ("wait".equals(j.lane)) {
            return (j.yourTurn() ? "轮到你 " : "等你 ") + FocusPage.mins(nowSec - j.upd);
        }
        long end = j.end > 0 ? j.end : j.upd;
        return hhmm(end) + " " + ("fail".equals(j.lane) ? "出错" : j.quietEnd() != null ? j.quietEnd() : "到达");
    }

    private List<String> wrapLines(String s, float maxW, int maxLines) {
        List<String> out = new ArrayList<>();
        wrapWords(text, s, maxW, maxLines, out);
        return out;
    }

    // ---- touch ------------------------------------------------------------------------------

    @Override
    void onPress(float vx, float vy) {
        if (sheet.press(vx, vy)) {
            invalidate();
            return;
        }
        pressedRow = -1;
        pressedHero = false;
        if (heroBox.contains(vx, vy) && hero != null) {
            pressedHero = true;
        } else {
            for (int i = 0; i < ROWS; i++) {
                if (i < shown.size() && rowBox[i].contains(vx, vy)) {
                    pressedRow = i;
                }
            }
        }
        if (pressedHero || pressedRow >= 0) {
            pressGlow.target = 1f;
            invalidate();
        }
    }

    @Override
    void onPressEnd() {
        sheet.pressEnd();
        pressGlow.target = 0f;
        invalidate();
    }

    @Override
    boolean onTap(float vx, float vy) {
        if (sheet.tap(vx, vy)) {
            invalidate();
            return true;
        }
        if (heroBox.contains(vx, vy) && hero != null) {
            sheet.show(scene, hero.id);
            return true;
        }
        for (int i = 0; i < ROWS; i++) {
            if (i < shown.size() && rowBox[i].contains(vx, vy)) {
                sheet.show(scene, shown.get(i).id);
                return true;
            }
        }
        if (clockBox.contains(vx, vy) || heroBox.contains(vx, vy)) {
            // The board shuffles once, for the joy of it.
            reflipAll(SystemClock.uptimeMillis());
            return true;
        }
        if (fuelBox.contains(vx, vy) && host != null) {
            sfx(Sfx.BOOP, 1f);
            host.sendAction("local:page:quota");
            return true;
        }
        return false;
    }

    @Override
    boolean onHold(float vx, float vy) {
        return sheet.isOpen();
    }

    @Override
    boolean onDragStart(float vx, float vy, float dx, float dy) {
        return sheet.isOpen();
    }

    @Override
    public void sheetAction(String action) {
        if (host != null) {
            host.sendAction(action);
        }
    }

    @Override
    public void sheetSound(String kind, float pitch) {
        sfx(kind, pitch);
    }

    @Override
    public void sheetInvalidate() {
        invalidate();
    }
}
