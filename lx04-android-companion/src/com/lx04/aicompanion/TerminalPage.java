package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.os.SystemClock;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * 终端: a modern dark terminal (a night-sky colour scheme, powerline prompt, tabs per agent
 * session, an htop-like side pane and a tmux status line), drawn and animated by the speaker.
 * The focused job's latest sentence types itself out after the prompt, a braille spinner runs
 * while it works, the block cursor blinks; the status line changes colour with the state.
 * Tap a tab or a process to focus it; tap the output for the job's details.
 */
final class TerminalPage extends ScenePage implements Sprite.Painter, JobSheet.Host {
    private static final int BG = 0xFF0F1117;
    private static final int CHROME = 0xFF161925;
    private static final int PANE = 0xFF13151E;
    private static final int TAB_ON = 0xFF1E2230;
    private static final int LINE = 0xFF232737;
    private static final int TEXT = 0xFFC8D3F5;
    private static final int DIM = 0xFF6B7394;
    private static final int BLUE = 0xFF7AA2F7;
    private static final int CYAN = 0xFF7DCFFF;
    private static final int GREEN = 0xFF9ECE6A;
    private static final int YELLOW = 0xFFE0AF68;
    private static final int RED = 0xFFF7768E;
    private static final int MAGENTA = 0xFFBB9AF7;
    private static final int DARK_INK = 0xFF15161E;

    private static final Typeface MONO = Typeface.create(Typeface.MONOSPACE, Typeface.NORMAL);
    private static final Typeface MONO_B = Typeface.create(Typeface.MONOSPACE, Typeface.BOLD);
    private static final String SPIN = "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏";
    private static final long CHAR_MS = 26L;

    private static final RectF TABS = new RectF(0f, 36f, 800f, 74f);
    private static final RectF OUT = new RectF(12f, 82f, 524f, 440f);
    private static final RectF SIDE = new RectF(536f, 82f, 788f, 440f);
    private static final RectF STATUS = new RectF(0f, 446f, 800f, 480f);
    private static final RectF FULL = new RectF(0f, 0f, W, H);

    private final Sprite frame;
    private final Sprite pane;
    private final JobSheet sheet;
    private final RectF r = new RectF();
    private final List<Scene.Job> jobs = new ArrayList<>();
    private final RectF[] tabBox = {new RectF(), new RectF(), new RectF(), new RectF()};
    private final RectF[] procBox = new RectF[5];
    private final List<Scene.Job> procs = new ArrayList<>();
    private String focusId;
    private String lastWaitId;
    private Scene.Job focus;
    private String typed = "";
    private long typeAt = -1L;
    private long frameKey;
    private long paneKey;
    private int stateColor = DIM;
    private int prevStateColor = DIM;
    private long stateAt = -1L;
    private long flashAt = -1L;
    private int flashColor;
    private long shakeAt = -1L;
    private final List<String> lines = new ArrayList<>();
    private float cursorX;
    private float cursorY;
    private float spinX;
    private float spinY;
    private boolean spinning;
    private int pressedTab = -1;
    private int pressedProc = -1;
    private boolean pressedOut;
    private final Motion.Spring press = new Motion.Spring(0f, 600f, 30f);

    TerminalPage(Context context, AssetStore store) {
        super(context, store);
        frame = new Sprite(this, "term-frame", 0, 0);
        pane = new Sprite(this, "term-pane", 1, 0);
        sheet = new JobSheet(this, this);
        sheet.setColors(TEXT, DIM, CHROME, TAB_ON, BLUE);
        for (int i = 0; i < procBox.length; i++) {
            float y = SIDE.top + 36f + i * 40f;
            procBox[i] = new RectF(SIDE.left + 6f, y, SIDE.right - 6f, y + 36f);
        }
    }

    @Override
    int backgroundColor() {
        return BG;
    }

    // ---- data -------------------------------------------------------------------------------

    @Override
    void onBind(Scene s, boolean animate) {
        long now = SystemClock.uptimeMillis();
        jobs.clear();
        jobs.addAll(FlapPage.ordered(s.jobs));
        Scene.Job f = null;
        for (Scene.Job j : jobs) {
            if (j.id.equals(focusId)) {
                f = j;
            }
        }
        // Something new that needs you takes the focus (once; you can look elsewhere after).
        Scene.Job top = jobs.isEmpty() ? null : jobs.get(0);
        if (top != null && "wait".equals(top.lane) && !top.id.equals(lastWaitId)) {
            lastWaitId = top.id;
            f = top;
        } else if (f == null) {
            f = top;
        }
        setFocus(f, animate, now);
        procs.clear();
        for (Scene.Job j : jobs) {
            if (focus == null || !j.id.equals(focus.id)) {
                if (procs.size() < 3) {
                    procs.add(j);
                }
            }
        }
        layoutTabs();
        frameKey++;
        paneKey++;
        sheet.rebind(s);
    }

    private void setFocus(Scene.Job f, boolean animate, long now) {
        String prevState = focus == null ? null : focus.lane;
        String prevId = focus == null ? null : focus.id;
        focus = f;
        focusId = f == null ? null : f.id;
        String nextText = f == null ? (scene != null && scene.offline ? "没连上电脑，等待连接…" : "一切安静。没有正在运行的任务。")
                : f.headline();
        boolean sameJob = prevId != null && prevId.equals(focusId);
        if (!nextText.equals(typed) || !sameJob) {
            typed = nextText;
            typeAt = animate && isActivePage() ? now : -1L;
        }
        int col = laneColor(f);
        if (col != stateColor) {
            prevStateColor = stateColor;
            stateColor = col;
            stateAt = animate ? now : -1L;
        }
        if (animate && sameJob && f != null && prevState != null && !prevState.equals(f.lane)) {
            if ("fresh".equals(f.lane) || "fail".equals(f.lane)) {
                flashAt = now;
                flashColor = col;
                if ("fail".equals(f.lane)) {
                    shakeAt = now;
                }
                sfx("fail".equals(f.lane) ? Sfx.DIZZY : Sfx.SPARKLE, 1f);
            }
        }
    }

    private void layoutTabs() {
        int n = Math.max(1, Math.min(4, jobs.size()));
        float w = Math.min(190f, (800f - 24f) / n);
        for (int i = 0; i < 4; i++) {
            float x = 12f + i * (w + 4f);
            tabBox[i].set(x, TABS.top + 4f, x + w, TABS.bottom);
        }
    }

    private static int laneColor(Scene.Job j) {
        if (j == null) {
            return DIM;
        }
        switch (j.lane) {
            case "wait":
                return YELLOW;
            case "fail":
                return RED;
            case "run":
                return BLUE;
            case "fresh":
                return GREEN;
            default:
                return "error".equals(j.state) ? RED : GREEN;
        }
    }

    private static String mode(Scene.Job j) {
        if (j == null) {
            return "IDLE";
        }
        switch (j.lane) {
            case "wait":
                return "WAIT";
            case "fail":
                return "ERR";
            case "run":
                return "RUN";
            default:
                return "error".equals(j.state) ? "ERR" : "reply".equals(j.fin) ? "REPLY" : "paused".equals(j.fin) ? "PAUSE" : "DONE";
        }
    }

    // ---- drawing ----------------------------------------------------------------------------

    private long lastMinute = -1L;

    @Override
    long idleFrameMs() {
        // Spinner while working, otherwise the cursor's blink.
        return focus != null && "run".equals(focus.lane) ? 100L : 500L;
    }

    @Override
    boolean drawPage(Canvas c, long now) {
        if (scene == null) {
            return false;
        }
        long minute = scene.nowSec(SystemClock.elapsedRealtime()) / 60L;
        if (minute != lastMinute) {
            lastMinute = minute;
            frameKey++;
            paneKey++;
        }
        boolean fast = false;
        frame.draw(c, FULL, frameKey, 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
        // Status line colour glides between states.
        if (stateAt >= 0L) {
            float p = Motion.progress(now, stateAt, 0L, 360L);
            if (p >= 1f) {
                stateAt = -1L;
                frameKey++;
            } else {
                drawStatus(c, Motion.mix(prevStateColor, stateColor, p));
                fast = true;
            }
        }
        if (flashAt >= 0L) {
            float p = Motion.progress(now, flashAt, 0L, 900L);
            if (p >= 1f) {
                flashAt = -1L;
            } else {
                fill.setColor(Motion.withAlpha(flashColor, 0.35f * (1f - p)));
                c.drawRect(STATUS, fill);
                fast = true;
            }
        }
        float tx = 0f;
        if (shakeAt >= 0L) {
            float p = (now - shakeAt) / 420f;
            if (p >= 1f) {
                shakeAt = -1L;
            } else {
                tx = 8f * (1f - p) * (float) Math.sin(p * 30f);
                fast = true;
            }
        }
        boolean typing = typeAt >= 0L && revealed(now) < typed.length();
        if (typing || tx != 0f) {
            int save = c.save();
            c.translate(tx, 0f);
            paintPane(c, now, true);
            c.restoreToCount(save);
            fast = true;
        } else {
            if (typeAt >= 0L) {
                typeAt = -1L;
                paneKey++;
            }
            pane.draw(c, OUT, paneKey, 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
        }
        // Spinner and cursor are the only things that move at rest.
        if (spinning) {
            setText(19f, MONO_B, CYAN);
            int i = (int) ((now / 90L) % SPIN.length());
            c.drawText(String.valueOf(SPIN.charAt(i)), spinX, spinY, text);
        }
        boolean on = typing || (now / 530L) % 2L == 0L;
        if (on) {
            fill.setColor(Motion.withAlpha(TEXT, 0.85f));
            c.drawRect(cursorX + tx, cursorY - 19f, cursorX + tx + 11f, cursorY + 4f, fill);
        }
        fast |= press.step(0.016f);
        drawPress(c);
        fast |= sheet.draw(c, now);
        return fast;
    }

    private int revealed(long now) {
        if (typeAt < 0L) {
            return typed.length();
        }
        long per = Math.max(8L, Math.min(CHAR_MS, 1400L / Math.max(1, typed.length())));
        return (int) Math.min(typed.length(), Math.max(0L, (now - typeAt - 120L) / per));
    }

    @Override
    public void paint(Canvas c, int id) {
        if (id == 0) {
            paintFrame(c);
        } else {
            paintPane(c, SystemClock.uptimeMillis(), false);
        }
    }

    private void paintFrame(Canvas c) {
        c.drawColor(BG);
        long nowSec = scene.nowSec(SystemClock.elapsedRealtime());
        // Window chrome
        fill.setColor(CHROME);
        c.drawRect(0f, 0f, W, 36f, fill);
        int[] lights = {0xFFFF5F57, 0xFFFEBC2E, 0xFF28C840};
        for (int i = 0; i < 3; i++) {
            fill.setColor(lights[i]);
            c.drawCircle(22f + i * 20f, 18f, 6f, fill);
        }
        String ws = focus != null && focus.ws != null && !focus.ws.isEmpty() ? focus.ws : "lx04";
        setText(13f, MONO, DIM);
        drawTextCentered(c, "agent@lx04 — ~/" + ws, W / 2f, 23f, 420f);
        drawTextRight(c, hhmm(nowSec), W - 16f, 23f, 80f);
        // Tabs
        fill.setColor(PANE);
        c.drawRect(TABS, fill);
        int n = Math.min(4, jobs.size());
        if (n == 0) {
            drawTab(c, 0, null, true);
        }
        for (int i = 0; i < n; i++) {
            drawTab(c, i, jobs.get(i), focus != null && jobs.get(i).id.equals(focus.id));
        }
        // Side pane: processes and quota meters
        fill.setColor(PANE);
        c.drawRoundRect(SIDE, 12f, 12f, fill);
        setText(11f, MONO_B, DIM);
        text.setLetterSpacing(0.12f);
        c.drawText("PROCESSES", SIDE.left + 14f, SIDE.top + 22f, text);
        text.setLetterSpacing(0f);
        drawTextRight(c, jobs.size() + " total", SIDE.right - 14f, SIDE.top + 22f, 100f);
        for (int i = 0; i < procs.size(); i++) {
            Scene.Job j = procs.get(i);
            RectF b = procBox[i];
            int col = laneColor(j);
            fill.setColor(Motion.withAlpha(col, 0.16f));
            String m = mode(j);
            setText(11f, MONO_B, col);
            float mw = text.measureText(m) + 12f;
            r.set(b.left + 6f, b.top + 9f, b.left + 6f + mw, b.top + 27f);
            c.drawRoundRect(r, 4f, 4f, fill);
            c.drawText(m, r.left + 6f, r.top + 13f, text);
            setText(13f, MONO_B, TEXT);
            drawText(c, j.agent.toLowerCase(Locale.ROOT), r.right + 8f, b.top + 23f, 80f);
            setText(13f, REGULAR, DIM);
            drawText(c, j.headline(), r.right + 8f + Math.min(80f, measure(j.agent.toLowerCase(Locale.ROOT), 13f, MONO_B)) + 8f,
                    b.top + 23f, b.right - r.right - 104f);
        }
        if (procs.isEmpty()) {
            setText(13f, MONO, DIM);
            c.drawText("no other sessions", SIDE.left + 14f, SIDE.top + 56f, text);
        }
        float qy = SIDE.top + 214f;
        fill.setColor(LINE);
        c.drawRect(SIDE.left + 12f, qy - 20f, SIDE.right - 12f, qy - 19f, fill);
        setText(11f, MONO_B, DIM);
        text.setLetterSpacing(0.12f);
        c.drawText("QUOTA", SIDE.left + 14f, qy, text);
        text.setLetterSpacing(0f);
        int qn = Math.min(4, scene.quotas.size());
        for (int i = 0; i < qn; i++) {
            Scene.Quota q = scene.quotas.get(i);
            Scene.Window win = q.primary != null ? q.primary : q.secondary;
            float pct = win == null ? 0f : win.pct;
            float y = qy + 26f + i * 30f;
            setText(12f, MONO_B, TEXT);
            drawText(c, q.name, SIDE.left + 14f, y, 76f);
            int col = pct <= 10f ? RED : pct <= 30f ? YELLOW : GREEN;
            int cellsLit = Math.round(pct / 100f * 14f);
            for (int k = 0; k < 14; k++) {
                fill.setColor(k < cellsLit ? col : LINE);
                c.drawRect(SIDE.left + 94f + k * 7.5f, y - 11f, SIDE.left + 94f + k * 7.5f + 5.5f, y + 1f, fill);
            }
            setText(12f, MONO_B, col);
            drawTextRight(c, Math.round(pct) + "%", SIDE.right - 14f, y, 50f);
        }
        if (qn == 0) {
            setText(12f, MONO, DIM);
            c.drawText(scene.offline ? "offline" : "no quota data", SIDE.left + 14f, qy + 26f, text);
        }
        if (stateAt < 0L) {
            drawStatus(c, stateColor);
        }
    }

    private float measure(String s, float size, Typeface face) {
        setText(size, face, TEXT);
        return text.measureText(s);
    }

    private void drawTab(Canvas c, int i, Scene.Job j, boolean on) {
        RectF b = tabBox[i];
        if (on) {
            fill.setColor(TAB_ON);
            c.drawRoundRect(b.left, b.top, b.right, b.bottom + 8f, 8f, 8f, fill);
            fill.setColor(laneColor(j));
            c.drawRect(b.left + 8f, b.top, b.right - 8f, b.top + 2.5f, fill);
        }
        fill.setColor(laneColor(j));
        c.drawCircle(b.left + 16f, b.centerY() + 1f, 4.5f, fill);
        setText(13f, on ? MONO_B : MONO, on ? TEXT : DIM);
        String label = j == null ? "~" : j.agent.toLowerCase(Locale.ROOT)
                + (j.ws == null || j.ws.isEmpty() ? "" : " · " + j.ws);
        drawText(c, label, b.left + 28f, b.centerY() + 5.5f, b.width() - 38f);
    }

    private void drawStatus(Canvas c, int col) {
        fill.setColor(CHROME);
        c.drawRect(STATUS, fill);
        String m = mode(focus);
        setText(14f, MONO_B, DARK_INK);
        float mw = text.measureText(m) + 28f;
        fill.setColor(col);
        c.drawRect(STATUS.left, STATUS.top, STATUS.left + mw, STATUS.bottom, fill);
        c.drawText(m, STATUS.left + 14f, STATUS.top + 22f, text);
        int running = 0;
        for (Scene.Job j : jobs) {
            if ("run".equals(j.lane)) {
                running++;
            }
        }
        setText(13f, MONO, DIM);
        c.drawText(jobs.size() + " sessions · " + running + " running · 今天完成 " + scene.today.done,
                STATUS.left + mw + 14f, STATUS.top + 22f, text);
        String right = " LX04 ";
        setText(13f, MONO_B, DARK_INK);
        float rw = text.measureText(right) + 16f;
        fill.setColor(MAGENTA);
        c.drawRect(STATUS.right - rw, STATUS.top, STATUS.right, STATUS.bottom, fill);
        c.drawText(right, STATUS.right - rw + 8f, STATUS.top + 22f, text);
    }

    /** Prompt, typed output, the action / result line and the checklist bar. */
    private void paintPane(Canvas c, long now, boolean live) {
        float x = OUT.left + 8f;
        float y = OUT.top + 26f;
        // Powerline prompt: agent chip, workspace chip, then ❯.
        String agent = focus == null ? "lx04" : focus.agent.toLowerCase(Locale.ROOT);
        int ac = focus == null ? DIM : agentColor(focus.agent, pal);
        setText(13f, MONO_B, DARK_INK);
        float aw = text.measureText(agent) + 20f;
        fill.setColor(ac);
        r.set(x, y - 17f, x + aw, y + 6f);
        c.drawRoundRect(r, 5f, 5f, fill);
        c.drawText(agent, x + 10f, y - 1f, text);
        String ws = focus == null || focus.ws == null || focus.ws.isEmpty() ? "~" : "~/" + focus.ws;
        setText(13f, MONO, TEXT);
        float ww = text.measureText(ws) + 20f;
        fill.setColor(LINE);
        r.set(x + aw + 6f, y - 17f, x + aw + 6f + ww, y + 6f);
        c.drawRoundRect(r, 5f, 5f, fill);
        c.drawText(ws, x + aw + 16f, y - 1f, text);
        setText(16f, MONO_B, GREEN);
        c.drawText("❯", x + aw + ww + 16f, y, text);
        setText(14f, MONO, DIM);
        c.drawText(focus == null ? "status" : "agent watch", x + aw + ww + 34f, y - 1f, text);

        // Output: the latest sentence, typed.
        y += 40f;
        int shownChars = live ? revealed(now) : typed.length();
        String out = typed.substring(0, Math.min(typed.length(), shownChars));
        setText(20f, MONO_B, TEXT);
        lines.clear();
        wrapInto(typed, OUT.width() - 24f, 4, lines);
        int left = out.length();
        float lastX = x;
        float lastY = y;
        for (String l : lines) {
            if (left <= 0) {
                break;
            }
            String part = l.length() <= left ? l : l.substring(0, left);
            left -= l.length();
            c.drawText(part, x, y, text);
            lastX = x + text.measureText(part) + 3f;
            lastY = y;
            y += 30f;
        }
        if (out.isEmpty()) {
            y += 30f;
        }
        cursorX = lastX;
        cursorY = lastY;
        // Result / action line
        y += 14f;
        spinning = false;
        if (focus != null) {
            long nowSec = scene.nowSec(SystemClock.elapsedRealtime());
            String act = focus.act == null ? "" : focus.act.trim();
            String line;
            int col = laneColor(focus);
            String sym;
            switch (focus.lane) {
                case "run":
                    sym = null;
                    line = (act.isEmpty() ? "思考中" : act) + "  · " + FocusPage.mins(nowSec - focus.start);
                    break;
                case "wait":
                    sym = "?";
                    line = "等你确认 · 已等 " + FocusPage.mins(nowSec - focus.upd);
                    break;
                case "fail":
                    sym = "✗";
                    line = "出错了 · " + hhmm(focus.end > 0 ? focus.end : focus.upd);
                    break;
                default:
                    long end = focus.end > 0 ? focus.end : focus.upd;
                    sym = "error".equals(focus.state) ? "✗" : "✓";
                    line = ("error".equals(focus.state) ? "出过错" : "完成") + " · 用了 " + FocusPage.mins(end - focus.start);
                    break;
            }
            if (sym == null) {
                spinning = true;
                spinX = x;
                spinY = y;
            } else {
                setText(19f, MONO_B, col);
                c.drawText(sym, x, y, text);
            }
            setText(17f, MONO, col);
            drawText(c, line, x + 26f, y, OUT.width() - 46f);
            y += 34f;
            if (focus.stepTotal >= 2) {
                int done = Math.min(focus.stepDone, focus.stepTotal);
                int cellsN = 20;
                int lit = Math.round(cellsN * done / (float) focus.stepTotal);
                setText(16f, MONO_B, MAGENTA);
                c.drawText("[", x, y, text);
                for (int k = 0; k < cellsN; k++) {
                    fill.setColor(k < lit ? MAGENTA : LINE);
                    c.drawRect(x + 12f + k * 10f, y - 13f, x + 12f + k * 10f + 7f, y + 1f, fill);
                }
                c.drawText("]", x + 12f + cellsN * 10f + 2f, y, text);
                setText(15f, MONO, TEXT);
                String cur = focus.stepCur == null ? "" : focus.stepCur.trim();
                drawText(c, done + "/" + focus.stepTotal + (cur.isEmpty() ? "" : " " + cur),
                        x + 24f + cellsN * 10f + 8f, y, OUT.right - (x + 24f + cellsN * 10f + 16f));
                y += 32f;
            }
            String title = focus.title == null ? "" : focus.title.trim();
            if (!title.isEmpty() && !title.equals(focus.headline())) {
                setText(13f, MONO, DIM);
                drawText(c, "# " + title, x, Math.min(y + 4f, OUT.bottom - 10f), OUT.width() - 24f);
            }
        }
    }

    private void drawPress(Canvas c) {
        float g = press.value;
        if (g < 0.01f) {
            return;
        }
        RectF b = pressedTab >= 0 ? tabBox[pressedTab] : pressedProc >= 0 ? procBox[pressedProc] : pressedOut ? OUT : null;
        if (b == null) {
            return;
        }
        fill.setColor(Motion.withAlpha(0xFFFFFFFF, 0.06f * g));
        c.drawRoundRect(b, 8f, 8f, fill);
        stroke.setStrokeWidth(1.5f);
        stroke.setColor(Motion.withAlpha(BLUE, 0.7f * g));
        c.drawRoundRect(b, 8f, 8f, stroke);
    }

    private void wrapInto(String s, float maxW, int maxLines, List<String> out) {
        wrapWords(text, s, maxW, maxLines, out);
    }

    // ---- touch ------------------------------------------------------------------------------

    private int tabAt(float vx, float vy) {
        int n = Math.min(4, jobs.size());
        for (int i = 0; i < n; i++) {
            if (tabBox[i].contains(vx, vy)) {
                return i;
            }
        }
        return -1;
    }

    private int procAt(float vx, float vy) {
        for (int i = 0; i < procs.size(); i++) {
            if (procBox[i].contains(vx, vy)) {
                return i;
            }
        }
        return -1;
    }

    @Override
    void onPress(float vx, float vy) {
        if (sheet.press(vx, vy)) {
            invalidate();
            return;
        }
        pressedTab = tabAt(vx, vy);
        pressedProc = pressedTab < 0 ? procAt(vx, vy) : -1;
        pressedOut = pressedTab < 0 && pressedProc < 0 && OUT.contains(vx, vy) && focus != null;
        if (pressedTab >= 0 || pressedProc >= 0 || pressedOut) {
            press.target = 1f;
            invalidate();
        }
    }

    @Override
    void onPressEnd() {
        sheet.pressEnd();
        press.target = 0f;
        invalidate();
    }

    @Override
    boolean onTap(float vx, float vy) {
        if (sheet.tap(vx, vy)) {
            invalidate();
            return true;
        }
        long now = SystemClock.uptimeMillis();
        int t = tabAt(vx, vy);
        Scene.Job pick = t >= 0 ? jobs.get(t) : null;
        int p = procAt(vx, vy);
        if (pick == null && p >= 0) {
            pick = procs.get(p);
        }
        if (pick != null) {
            if (focus != null && pick.id.equals(focus.id)) {
                sheet.show(scene, pick.id);
                return true;
            }
            sfx(Sfx.TICK, 1.3f);
            focusId = pick.id;
            onBind(scene, true);
            typeAt = now; // "clear" and type it out again
            invalidate();
            return true;
        }
        if (OUT.contains(vx, vy) && focus != null) {
            sheet.show(scene, focus.id);
            return true;
        }
        if (SIDE.contains(vx, vy) && vy > SIDE.top + 194f && host != null) {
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
    void onEnter() {
        super.onEnter();
        typeAt = SystemClock.uptimeMillis();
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
