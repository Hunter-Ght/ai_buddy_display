package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Path;
import android.graphics.RectF;
import android.os.SystemClock;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * 地铁线路: each job is a train on its agent's line (Codex line 1 blue, Claude line 2 orange…),
 * in the style of modern transit signage. The stations are the job's own checklist (or
 * 出发 → 写代码 → 等你确认 → 完成); the train glides between them as work moves on, waits at
 * 等你确认 with its station pulsing, and pulls into 完成 with a chime. Other jobs run below as
 * small lines; quotas are the transfer lines on the right.
 *
 * <p>On arrival the line draws itself left to right, stations pop in, the train slides in.
 * Track, stations and text are one sprite; the train, the halo and the reveal are live.
 */
final class MetroPage extends ScenePage implements Sprite.Painter, JobSheet.Host {
    private static final float X0 = 70f;
    private static final float X1 = 730f;
    private static final float LY = 238f;
    private static final RectF MAP = new RectF(20f, 196f, 780f, 300f);
    private static final RectF FULL = new RectF(0f, 0f, W, H);
    private static final long REVEAL_MS = 650L;

    private int bg, surface, ink, muted, faint;
    private boolean dark;

    private final Sprite base;
    private final JobSheet sheet;
    private final RectF r = new RectF();
    private final Path train = new Path();
    private final List<Scene.Job> ordered = new ArrayList<>();
    private final List<Scene.Job> others = new ArrayList<>();
    private final RectF[] otherBox = {new RectF(), new RectF(), new RectF()};
    private final RectF quotaBox = new RectF(540f, 330f, 784f, 472f);

    private Scene.Job job;
    private String pickedId;
    private int lineColor = 0xFF3E7BF6;
    private int lineNo = 1;
    private final List<String> stations = new ArrayList<>();
    private final List<String> stationsEn = new ArrayList<>();
    /** Station index the train is at (fractional = between stations). */
    private float at;
    private int current;
    private final Motion.Spring trainX = new Motion.Spring(X0, 90f, 16f);
    private long revealAt = -1L;
    private long arriveAt = -1L;
    private long baseKey;
    private String lastLane;
    private String lastJobId;
    private boolean pressedMap;
    private int pressedOther = -1;
    private final Motion.Spring press = new Motion.Spring(0f, 600f, 30f);

    MetroPage(Context context, AssetStore store) {
        super(context, store);
        base = new Sprite(this, "metro-base", 0, 0);
        sheet = new JobSheet(this, this);
        skin(false);
        for (int i = 0; i < 3; i++) {
            float y = 344f + i * 42f;
            otherBox[i].set(16f, y, 524f, y + 38f);
        }
    }

    private void skin(boolean d) {
        dark = d;
        bg = d ? 0xFF0E1118 : 0xFFF3F4F7;
        surface = d ? 0xFF171B24 : 0xFFFFFFFF;
        ink = d ? 0xFFE3E8F2 : 0xFF1B2130;
        muted = d ? 0xFF7F8AA0 : 0xFF7C8597;
        faint = d ? 0xFF252B38 : 0xFFE3E6EC;
        sheet.setColors(ink, muted, surface, faint, lineColor);
    }

    @Override
    int backgroundColor() {
        return bg;
    }

    // ---- data -------------------------------------------------------------------------------

    @Override
    void onBind(Scene s, boolean animate) {
        long now = SystemClock.uptimeMillis();
        boolean d = "dark".equals(s.prefs.scheme)
                || (!"light".equals(s.prefs.scheme) && s.isNight(SystemClock.elapsedRealtime()));
        if (d != dark) {
            skin(d);
        }
        ordered.clear();
        ordered.addAll(FlapPage.ordered(s.jobs));
        Scene.Job pick = null;
        for (Scene.Job j : ordered) {
            if (j.id.equals(pickedId)) {
                pick = j;
            }
        }
        if (pick == null) {
            pickedId = null;
            pick = ordered.isEmpty() ? null : ordered.get(0);
        }
        job = pick;
        others.clear();
        for (Scene.Job j : ordered) {
            if (job != null && !j.id.equals(job.id) && others.size() < 3) {
                others.add(j);
            }
        }
        lineColor = job == null ? muted : agentColor(job.agent, pal);
        lineNo = job == null ? 0 : lineNumber(job.agent);
        sheet.setColors(ink, muted, surface, faint, lineColor);
        buildStations(s);
        float targetX = stationX(at);
        boolean newJob = job == null ? lastJobId != null : !job.id.equals(lastJobId);
        if (newJob || !animate) {
            trainX.snap(animate ? X0 - 80f : targetX);
            trainX.target = targetX;
            if (animate) {
                revealAt = now;
            }
        } else {
            if (Math.abs(targetX - trainX.target) >= 1f) {
                trainX.target = targetX; // sub-pixel creep waits for the next real step
            }
            String lane = job == null ? null : job.lane;
            if (lane != null && !lane.equals(lastLane)) {
                arriveAt = now + 500L;
                sfx(Sfx.BOOP, "fresh".equals(lane) ? 1.25f : 1f);
            }
        }
        lastJobId = job == null ? null : job.id;
        lastLane = job == null ? null : job.lane;
        sheet.rebind(s);
        baseKey++;
    }

    private void buildStations(Scene s) {
        stations.clear();
        stationsEn.clear();
        long nowSec = s.nowSec(SystemClock.elapsedRealtime());
        if (job != null && job.stepTotal >= 2 && job.stepTotal <= 7) {
            stations.add("出发");
            stationsEn.add("Start");
            for (int i = 1; i <= job.stepTotal; i++) {
                stations.add("第 " + i + " 步");
                stationsEn.add("Step " + i);
            }
            stations.add("完成");
            stationsEn.add("Done");
            int done = Math.min(job.stepDone, job.stepTotal);
            if ("fresh".equals(job.lane) || "seen".equals(job.lane)) {
                current = stations.size() - 1;
                at = current;
            } else {
                current = Math.min(stations.size() - 2, done + 1);
                // Between the last finished step and the next: creeping along with time.
                at = current - 1 + creep(nowSec);
                if ("wait".equals(job.lane) || "fail".equals(job.lane)) {
                    at = current;
                }
            }
            return;
        }
        String[] zh = {"出发", "写代码", "等你确认", "完成"};
        String[] en = {"Start", "Coding", "Needs you", "Done"};
        for (int i = 0; i < 4; i++) {
            stations.add(zh[i]);
            stationsEn.add(en[i]);
        }
        if (job == null) {
            current = 0;
            at = 0f;
        } else if ("wait".equals(job.lane)) {
            current = 2;
            at = 2f;
        } else if ("run".equals(job.lane)) {
            current = 1;
            at = 1f + creep(nowSec) * 0.7f;
        } else if ("fail".equals(job.lane)) {
            current = 1;
            at = 1f;
        } else {
            current = 3;
            at = 3f;
        }
    }

    /**
     * 0..0.85: how far along the current stretch, from how long the job has run. Only grows
     * (updates arrive every few seconds and must not pull the train back).
     */
    private float creep(long nowSec) {
        long secs = Math.max(0L, nowSec - (job == null ? nowSec : job.start));
        return 0.85f * (1f - (float) Math.exp(-secs / 600.0));
    }

    private float stationX(float i) {
        int n = Math.max(2, stations.size());
        return X0 + (X1 - X0) * Motion.clamp(i, 0f, n - 1) / (n - 1);
    }

    static int lineNumber(String agent) {
        String a = agent == null ? "" : agent.toLowerCase(Locale.ROOT);
        if (a.contains("codex")) {
            return 1;
        } else if (a.contains("claude")) {
            return 2;
        } else if (a.contains("antigravity") || a.contains("gemini")) {
            return 3;
        } else if (a.contains("cindy")) {
            return 4;
        } else if (a.contains("workbuddy")) {
            return 5;
        }
        return 6 + Math.abs(a.hashCode() % 4);
    }

    // ---- drawing ----------------------------------------------------------------------------

    private long lastMinute = -1L;

    @Override
    long idleFrameMs() {
        // The current station's halo breathes (smoothly when it waits for you).
        return job != null && "wait".equals(job.lane) ? 50L : 100L;
    }

    @Override
    void onEnter() {
        super.onEnter();
        revealAt = SystemClock.uptimeMillis();
        trainX.snap(X0 - 80f);
        trainX.target = stationX(at);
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
            if (!first) {
                onBind(scene, true); // clock, creeping train
            }
        }
        boolean fast = false;
        boolean revealing = revealAt >= 0L && now - revealAt < REVEAL_MS + 500L;
        if (revealing) {
            paintBase(c, now, true);
            fast = true;
        } else {
            revealAt = -1L;
            base.draw(c, FULL, baseKey, 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
        }
        fast |= trainX.step(0.016f);
        fast |= drawHalo(c, now);
        drawTrain(c, now);
        fast |= press.step(0.016f);
        drawPress(c);
        fast |= sheet.draw(c, now);
        return fast;
    }

    @Override
    public void paint(Canvas c, int id) {
        paintBase(c, SystemClock.uptimeMillis(), false);
    }

    private void paintBase(Canvas c, long now, boolean live) {
        c.drawColor(bg);
        long nowSec = scene.nowSec(SystemClock.elapsedRealtime());
        // Header: line badge, line name, direction; clock.
        fill.setColor(lineColor);
        c.drawCircle(46f, 44f, 26f, fill);
        setText(26f, BOLD, 0xFFFFFFFF);
        drawTextCentered(c, lineNo > 0 ? String.valueOf(lineNo) : "–", 46f, 53f, 40f);
        setText(24f, BOLD, ink);
        String name = job == null ? "暂无列车" : lineNo + " 号线 · " + job.agent;
        drawText(c, name, 86f, 40f, 420f);
        setText(13f, MEDIUM, muted);
        drawText(c, job == null ? (scene.offline ? "没连上电脑 · 列车停运" : "一切安静 · 列车在车库休息")
                : "开往 完成 方向 · Towards Done" + (job.ws == null || job.ws.isEmpty() ? "" : " · " + job.ws), 86f, 64f, 460f);
        setText(40f, BOLD, ink);
        drawTextRight(c, hhmm(nowSec), 778f, 58f, 160f);
        fill.setColor(lineColor);
        c.drawRect(0f, 86f, W, 92f, fill);

        // Current / next station.
        // Between stations the train is heading somewhere; at a station it is there.
        boolean between = Math.abs(at - Math.round(at)) > 0.02f;
        setText(12f, MEDIUM, muted);
        text.setLetterSpacing(0.08f);
        c.drawText(between ? "正在前往 HEADING TO" : "当前站 CURRENT", 24f, 118f, text);
        c.drawText("下一站 NEXT", 440f, 118f, text);
        text.setLetterSpacing(0f);
        String cur = stations.isEmpty() ? "" : stations.get(Math.min(current, stations.size() - 1));
        String curEn = stationsEn.isEmpty() ? "" : stationsEn.get(Math.min(current, stationsEn.size() - 1));
        if (job != null && job.stepTotal >= 2 && job.stepTotal <= 7 && current > 0 && current < stations.size() - 1) {
            // A checklist step: its own words are the station's name.
            String step = job.stepCur == null ? "" : job.stepCur.trim();
            curEn = cur + " · 共 " + job.stepTotal + " 步";
            if (!step.isEmpty()) {
                cur = step;
            }
        } else if (job != null && "run".equals(job.lane) && job.act != null && !job.act.trim().isEmpty()) {
            curEn = "▶ " + job.act.trim();
        }
        if (job != null && "fail".equals(job.lane)) {
            cur = "故障停车";
            curEn = "Stopped · error";
        }
        int curColor = job != null && "fail".equals(job.lane) ? 0xFFE5484D
                : job != null && "wait".equals(job.lane) ? 0xFFF59E0B : ink;
        setText(38f, BOLD, curColor);
        if (text.measureText(cur) > 400f) {
            text.setTextSize(28f); // a long step name: smaller, still one line
        }
        drawText(c, cur, 24f, 160f, 400f);
        setText(13f, MEDIUM, muted);
        drawText(c, curEn, 24f, 182f, 400f);
        String next = current + 1 < stations.size() ? stations.get(current + 1) : "终点站";
        setText(26f, BOLD, ink);
        drawText(c, job == null ? "—" : next, 440f, 156f, 330f);

        // The line: done part solid, the rest faint; stations on top.
        float reveal = live && revealAt >= 0L ? Motion.easeInOutSine(Motion.progress(now, revealAt, 0L, REVEAL_MS)) : 1f;
        float end = X0 + (X1 - X0) * reveal;
        float trainAt = stationX(at);
        stroke.setStrokeWidth(12f);
        stroke.setColor(Motion.withAlpha(lineColor, 0.25f));
        c.drawLine(X0, LY, end, LY, stroke);
        stroke.setColor(lineColor);
        c.drawLine(X0, LY, Math.min(end, trainAt), LY, stroke);
        int n = stations.size();
        for (int i = 0; i < n; i++) {
            float x = stationX(i);
            if (x > end + 1f) {
                break;
            }
            float pop = live && revealAt >= 0L
                    ? Motion.easeOutBack(Motion.progress(now, revealAt, (long) (REVEAL_MS * (x - X0) / (X1 - X0)), 260L)) : 1f;
            boolean passed = i <= at + 0.001f;
            float rad = (i == current ? 13f : 9f) * pop;
            fill.setColor(surface);
            c.drawCircle(x, LY, rad, fill);
            stroke.setStrokeWidth(i == current ? 5f : 4f);
            stroke.setColor(passed || i == current ? lineColor : Motion.withAlpha(lineColor, 0.4f));
            c.drawCircle(x, LY, rad, stroke);
            setText(i == current ? 15f : 13f, i == current ? BOLD : MEDIUM, i == current ? ink : muted);
            drawTextCentered(c, stations.get(i), x, LY + 40f, 110f);
        }

        // The job's own words under the map.
        if (job != null) {
            setText(17f, BOLD, ink);
            drawText(c, job.headline(), 24f, 314f, 740f);
        }
        fill.setColor(faint);
        c.drawRect(16f, 326f, 784f, 327f, fill);

        // Other trains: badge, name, a tiny line with its position, status.
        setText(12f, MEDIUM, muted);
        text.setLetterSpacing(0.08f);
        if (others.isEmpty()) {
            c.drawText("其他线路 · 暂无其他列车", 24f, 362f, text);
        }
        text.setLetterSpacing(0f);
        for (int i = 0; i < others.size(); i++) {
            Scene.Job j = others.get(i);
            RectF b = otherBox[i];
            int col = agentColor(j.agent, pal);
            fill.setColor(col);
            c.drawCircle(b.left + 18f, b.centerY(), 13f, fill);
            setText(14f, BOLD, 0xFFFFFFFF);
            drawTextCentered(c, String.valueOf(lineNumber(j.agent)), b.left + 18f, b.centerY() + 5f, 24f);
            setText(15f, BOLD, ink);
            drawText(c, j.agent, b.left + 40f, b.centerY() + 5.5f, 96f);
            float mx0 = b.left + 146f, mx1 = b.left + 266f;
            stroke.setStrokeWidth(5f);
            stroke.setColor(Motion.withAlpha(col, 0.25f));
            c.drawLine(mx0, b.centerY(), mx1, b.centerY(), stroke);
            float f = miniProgress(j);
            stroke.setColor(col);
            c.drawLine(mx0, b.centerY(), mx0 + (mx1 - mx0) * f, b.centerY(), stroke);
            fill.setColor(surface);
            c.drawCircle(mx0 + (mx1 - mx0) * f, b.centerY(), 6f, fill);
            stroke.setStrokeWidth(3f);
            c.drawCircle(mx0 + (mx1 - mx0) * f, b.centerY(), 6f, stroke);
            setText(13f, BOLD, laneColor(j));
            drawText(c, laneWord(j), b.left + 280f, b.centerY() + 5f, 60f);
            setText(13f, REGULAR, muted);
            drawText(c, j.headline(), b.left + 342f, b.centerY() + 5f, b.right - b.left - 350f);
        }

        // Transfer lines: quotas.
        fill.setColor(surface);
        c.drawRoundRect(quotaBox, 14f, 14f, fill);
        setText(12f, MEDIUM, muted);
        text.setLetterSpacing(0.08f);
        c.drawText("换乘 · 额度", quotaBox.left + 14f, quotaBox.top + 24f, text);
        text.setLetterSpacing(0f);
        int qn = Math.min(3, scene.quotas.size());
        for (int i = 0; i < qn; i++) {
            Scene.Quota q = scene.quotas.get(i);
            Scene.Window win = q.primary != null ? q.primary : q.secondary;
            float pct = win == null ? 0f : win.pct;
            float y = quotaBox.top + 52f + i * 30f;
            int col = agentColor(q.name, pal);
            fill.setColor(col);
            r.set(quotaBox.left + 14f, y - 12f, quotaBox.left + 22f, y + 2f);
            c.drawRoundRect(r, 2f, 2f, fill);
            setText(13f, BOLD, ink);
            drawText(c, q.name, quotaBox.left + 30f, y, 80f);
            float bx0 = quotaBox.left + 112f, bx1 = quotaBox.right - 62f;
            stroke.setStrokeWidth(6f);
            stroke.setColor(faint);
            c.drawLine(bx0, y - 5f, bx1, y - 5f, stroke);
            stroke.setColor(pct <= 10f ? 0xFFE5484D : pct <= 30f ? 0xFFF59E0B : col);
            if (pct > 0.5f) {
                c.drawLine(bx0, y - 5f, bx0 + (bx1 - bx0) * pct / 100f, y - 5f, stroke);
            }
            setText(13f, BOLD, ink);
            drawTextRight(c, Math.round(pct) + "%", quotaBox.right - 12f, y, 40f);
        }
        if (qn == 0) {
            setText(13f, MEDIUM, muted);
            c.drawText(scene.offline ? "连上电脑后显示" : "暂无额度数据", quotaBox.left + 14f, quotaBox.top + 56f, text);
        }
    }

    private float miniProgress(Scene.Job j) {
        if ("fresh".equals(j.lane) || "seen".equals(j.lane)) {
            return 1f;
        } else if ("wait".equals(j.lane)) {
            return 0.66f;
        } else if (j.stepTotal >= 2) {
            return Motion.clamp(Math.min(j.stepDone, j.stepTotal) / (float) j.stepTotal, 0.08f, 0.95f);
        }
        return 0.4f;
    }

    private int laneColor(Scene.Job j) {
        switch (j.lane) {
            case "wait":
                return 0xFFF59E0B;
            case "fail":
                return 0xFFE5484D;
            case "run":
                return agentColor(j.agent, pal);
            default:
                return muted;
        }
    }

    private static String laneWord(Scene.Job j) {
        switch (j.lane) {
            case "wait":
                return "等你";
            case "fail":
                return "故障";
            case "run":
                return "运行中";
            case "fresh":
                return "到站";
            default:
                return "error".equals(j.state) ? "停运" : "到站";
        }
    }

    /** The current station breathes; when the train has just arrived it rings out once. */
    private boolean drawHalo(Canvas c, long now) {
        if (job == null || stations.isEmpty()) {
            return false;
        }
        float x = stationX(current);
        boolean wait = "wait".equals(job.lane);
        boolean fail = "fail".equals(job.lane);
        int col = wait ? 0xFFF59E0B : fail ? 0xFFE5484D : lineColor;
        float period = wait ? 1200f : 2400f;
        float t = (now % (long) period) / period;
        stroke.setStrokeWidth(3f);
        stroke.setColor(Motion.withAlpha(col, (wait ? 0.6f : 0.35f) * (1f - t)));
        c.drawCircle(x, LY, 15f + 16f * Motion.easeOutCubic(t), stroke);
        if (arriveAt >= 0L && now >= arriveAt) {
            float p = Motion.progress(now, arriveAt, 0L, 700L);
            if (p >= 1f) {
                arriveAt = -1L;
            } else {
                fill.setColor(Motion.withAlpha(col, 0.3f * (1f - p)));
                c.drawCircle(x, LY, 15f + 40f * Motion.easeOutCubic(p), fill);
                return true;
            }
        }
        return arriveAt >= 0L;
    }

    /** A short two-car train in the line colour, white windows, sitting on the line. */
    private void drawTrain(Canvas c, long now) {
        if (job == null) {
            return;
        }
        float x = trainX.value;
        boolean moving = !trainX.atRest();
        float bob = moving ? 0f : (float) Math.sin(now / 900.0) * 0.6f;
        float y = LY - 30f + bob;
        float w = 58f, h = 22f;
        float left = x - w / 2f;
        fill.setColor(Motion.withAlpha(0xFF000000, 0.12f));
        r.set(left + 2f, y + 4f, left + w + 2f, y + h + 4f);
        c.drawRoundRect(r, 10f, 10f, fill);
        fill.setColor(lineColor);
        r.set(left, y, left + w, y + h);
        c.drawRoundRect(r, 10f, 10f, fill);
        // Nose
        fill.setColor(Motion.mix(lineColor, 0xFFFFFFFF, 0.25f));
        r.set(left + w - 16f, y + 3f, left + w - 3f, y + h - 3f);
        c.drawRoundRect(r, 6f, 6f, fill);
        // Windows (lit; they flicker gently while it waits with doors open)
        boolean doors = "wait".equals(job.lane) && (now / 600L) % 2L == 0L;
        fill.setColor(doors ? 0xFFFFF4C2 : 0xFFFFFFFF);
        for (int i = 0; i < 3; i++) {
            r.set(left + 6f + i * 12f, y + 5f, left + 14f + i * 12f, y + 13f);
            c.drawRoundRect(r, 2f, 2f, fill);
        }
        // Wheels
        fill.setColor(dark ? 0xFF0E1118 : 0xFF2A3140);
        c.drawCircle(left + 12f, y + h + 1f, 3f, fill);
        c.drawCircle(left + w - 12f, y + h + 1f, 3f, fill);
    }

    private void drawPress(Canvas c) {
        float g = press.value;
        if (g < 0.01f) {
            return;
        }
        RectF b = pressedMap ? MAP : pressedOther >= 0 ? otherBox[pressedOther] : null;
        if (b == null) {
            return;
        }
        fill.setColor(Motion.withAlpha(lineColor, 0.08f * g));
        c.drawRoundRect(b, 12f, 12f, fill);
    }

    // ---- touch ------------------------------------------------------------------------------

    @Override
    void onPress(float vx, float vy) {
        if (sheet.press(vx, vy)) {
            invalidate();
            return;
        }
        pressedMap = MAP.contains(vx, vy) && job != null;
        pressedOther = -1;
        for (int i = 0; i < others.size(); i++) {
            if (otherBox[i].contains(vx, vy)) {
                pressedOther = i;
            }
        }
        if (pressedMap || pressedOther >= 0) {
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
        for (int i = 0; i < others.size(); i++) {
            if (otherBox[i].contains(vx, vy)) {
                // Switch lines: the new line draws itself and its train rolls in.
                pickedId = others.get(i).id;
                sfx(Sfx.TICK, 1.2f);
                lastJobId = null;
                onBind(scene, true);
                invalidate();
                return true;
            }
        }
        if ((MAP.contains(vx, vy) || (vy > 96f && vy < 196f)) && job != null) {
            sheet.show(scene, job.id);
            return true;
        }
        if (quotaBox.contains(vx, vy) && host != null) {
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
