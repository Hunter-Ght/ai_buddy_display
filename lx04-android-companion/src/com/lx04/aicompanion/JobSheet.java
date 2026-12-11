package com.lx04.aicompanion;

import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.os.SystemClock;
import android.text.TextUtils;

import java.util.ArrayList;
import java.util.List;

/**
 * A card that slides up from the bottom with everything about one job (or a short list of all
 * jobs to pick from). Any page can host it: the page forwards draw / tap, the sheet records its
 * content once into a {@link Sprite} and only slides it, so it costs a blit per frame.
 *
 * <p>Tap outside or on 关闭 to close; a finished or failed job offers 收下 / 知道了, which goes
 * to the Mac like the focus card's button. It closes by itself after a while.
 */
final class JobSheet implements Sprite.Painter {
    interface Host {
        void sheetAction(String action);

        void sheetSound(String kind, float pitch);

        void sheetInvalidate();
    }

    private static final float W = ScenePage.W;
    private static final float H = ScenePage.H;
    private static final long AUTO_CLOSE_MS = 12000L;

    private final Host host;
    private final Sprite sprite;
    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint stroke = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint text = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.SUBPIXEL_TEXT_FLAG);
    private final RectF card = new RectF();
    private final RectF btn = new RectF();
    private final RectF close = new RectF();
    private final RectF r = new RectF();
    private final RectF[] rows = {new RectF(), new RectF(), new RectF(), new RectF()};
    private final Motion.Spring slide = new Motion.Spring(0f, 260f, 26f);
    /** The action button is held down (drawn darker; one re-record on press and release). */
    private boolean btnDown;

    private Scene scene;
    private int ink = 0xFF18202C;
    private int muted = 0xFF8A95A6;
    private int surface = 0xFFFFFFFF;
    private int track = 0xFFEEF1F6;
    private int accent = 0xFF3A9BF0;

    /** Shown job, or null with {@link #list} for the pick list. */
    private Scene.Job job;
    private final List<Scene.Job> list = new ArrayList<>();
    private boolean open;
    private long openedAt;
    private long lastTouch;
    private String action;
    private String actionLabel;
    private boolean sent;
    private long lastStep;
    private long key = 1L;

    JobSheet(android.view.View owner, Host host) {
        this.host = host;
        this.sprite = new Sprite(owner, "job-sheet", 0, 4);
        stroke.setStyle(Paint.Style.STROKE);
        stroke.setStrokeCap(Paint.Cap.ROUND);
    }

    void setColors(int ink, int muted, int surface, int track, int accent) {
        this.ink = ink;
        this.muted = muted;
        this.surface = surface;
        this.track = track;
        this.accent = accent;
        key++;
    }

    boolean isOpen() {
        return open || slide.value > 0.01f;
    }

    /** Opens on job {@code id}, or the pick list for "*". */
    void show(Scene s, String id) {
        scene = s;
        job = null;
        list.clear();
        if ("*".equals(id)) {
            for (Scene.Job j : s.jobs) {
                if (list.size() < 4) {
                    list.add(j);
                }
            }
        } else {
            for (Scene.Job j : s.jobs) {
                if (j.id.equals(id)) {
                    job = j;
                }
            }
            if (job == null) {
                return;
            }
        }
        prepare();
        open = true;
        openedAt = lastTouch = SystemClock.uptimeMillis();
        slide.target = 1f;
        host.sheetSound(Sfx.POP, 1.1f);
        host.sheetInvalidate();
    }

    /** Fresh data: the shown job follows it, and the sheet closes if it is gone. */
    void rebind(Scene s) {
        if (!open) {
            return;
        }
        scene = s;
        if (job != null) {
            Scene.Job next = null;
            for (Scene.Job j : s.jobs) {
                if (j.id.equals(job.id)) {
                    next = j;
                }
            }
            if (next == null) {
                dismiss();
                return;
            }
            job = next;
        }
        prepare();
    }

    void dismiss() {
        if (open) {
            open = false;
            slide.target = 0f;
            host.sheetSound(Sfx.TICK, 0.9f);
            host.sheetInvalidate();
        }
    }

    private void prepare() {
        action = null;
        actionLabel = null;
        sent = false;
        if (job != null) {
            if ("fresh".equals(job.lane)) {
                action = ack(job);
                actionLabel = "收下";
            } else if ("fail".equals(job.lane)) {
                action = ack(job);
                actionLabel = "知道了";
            }
        }
        key++;
    }

    private static String ack(Scene.Job j) {
        return "ack:" + j.state + ":" + j.upd + ":" + j.id;
    }

    // ---- frame ------------------------------------------------------------------------------

    /** Draws the backdrop and the card; true while it moves. */
    boolean draw(Canvas c, long now) {
        float dt = lastStep == 0L ? 0.016f : Math.min(0.05f, (now - lastStep) / 1000f);
        lastStep = now;
        boolean moving = slide.step(dt);
        if (open && now - lastTouch > AUTO_CLOSE_MS) {
            dismiss();
        }
        float v = Motion.clamp(slide.value, 0f, 1.2f);
        if (v <= 0.002f && !open) {
            lastStep = 0L;
            return false;
        }
        fill.setColor(Motion.withAlpha(0xFF000000, 0.32f * Math.min(1f, v)));
        c.drawRect(0f, 0f, W, H, fill);
        layout();
        float ty = (1f - v) * (card.height() + 30f);
        sprite.draw(c, card, key, 0f, ty, 1f, 1f, 0f, 0f, 1f, this);
        return moving || open && now - openedAt < 600L;
    }

    private float cardHeight() {
        if (job == null) {
            return 70f + Math.max(1, list.size()) * 58f;
        }
        return job.stepTotal >= 2 ? 252f : 226f;
    }

    private void layout() {
        float h = cardHeight();
        card.set(20f, H - h, W - 20f, H + 24f);
        close.set(card.right - 64f, card.top + 12f, card.right - 14f, card.top + 52f);
        btn.setEmpty();
        if (job != null && actionLabel != null) {
            setText(18f, ScenePage.BOLD, 0xFFFFFFFF);
            float bw = text.measureText(sent ? "正在同步" : actionLabel) + 56f;
            btn.set(card.right - 24f - bw, H - 66f, card.right - 24f, H - 20f);
        }
        for (int i = 0; i < rows.length; i++) {
            float y = card.top + 62f + i * 58f;
            rows[i].set(card.left + 16f, y, card.right - 16f, y + 52f);
        }
    }

    @Override
    public void paint(Canvas c, int id) {
        fill.setColor(0x22000000);
        c.drawRoundRect(card.left, card.top - 2f, card.right, card.bottom, 26f, 26f, fill);
        fill.setColor(surface);
        c.drawRoundRect(card, 24f, 24f, fill);
        // Grab handle and close.
        fill.setColor(Motion.withAlpha(muted, 0.4f));
        r.set(W / 2f - 22f, card.top + 9f, W / 2f + 22f, card.top + 14f);
        c.drawRoundRect(r, 3f, 3f, fill);
        stroke.setStrokeWidth(2.5f);
        stroke.setColor(muted);
        float cx = close.centerX(), cy = close.centerY();
        c.drawLine(cx - 7f, cy - 7f, cx + 7f, cy + 7f, stroke);
        c.drawLine(cx + 7f, cy - 7f, cx - 7f, cy + 7f, stroke);
        if (scene == null) {
            return;
        }
        if (job == null) {
            paintList(c);
        } else {
            paintJob(c);
        }
    }

    private void paintList(Canvas c) {
        setText(20f, ScenePage.BOLD, ink);
        c.drawText(list.isEmpty() ? "现在没有任务" : "正在进行的任务", card.left + 28f, card.top + 44f, text);
        long nowSec = scene.nowSec(SystemClock.elapsedRealtime());
        for (int i = 0; i < list.size(); i++) {
            Scene.Job j = list.get(i);
            RectF row = rows[i];
            fill.setColor(track);
            c.drawRoundRect(row, 14f, 14f, fill);
            int col = laneColor(j);
            fill.setColor(col);
            c.drawCircle(row.left + 22f, row.centerY(), 6f, fill);
            setText(12f, ScenePage.BOLD, col);
            String label = laneLabel(j, nowSec);
            float lw = text.measureText(label);
            Paint.Align old = text.getTextAlign();
            text.setTextAlign(Paint.Align.RIGHT);
            c.drawText(label, row.right - 18f, row.centerY() + 5f, text);
            text.setTextAlign(old);
            setText(12f, ScenePage.MEDIUM, muted);
            c.drawText(fit(j.who().toUpperCase(java.util.Locale.ROOT), 150f), row.left + 40f, row.centerY() + 5f, text);
            setText(16f, ScenePage.BOLD, ink);
            c.drawText(fit(j.headline(), row.width() - 230f - lw), row.left + 196f, row.centerY() + 6f, text);
        }
    }

    private void paintJob(Canvas c) {
        Scene.Job j = job;
        long nowSec = scene.nowSec(SystemClock.elapsedRealtime());
        int col = laneColor(j);
        float x = card.left + 28f;
        // Lane chip
        String label = laneLabel(j, nowSec);
        setText(13f, ScenePage.BOLD, col);
        float lw = text.measureText(label);
        fill.setColor(Motion.withAlpha(col, 0.14f));
        r.set(x, card.top + 24f, x + lw + 24f, card.top + 50f);
        c.drawRoundRect(r, 13f, 13f, fill);
        c.drawText(label, x + 12f, card.top + 42f, text);
        setText(13f, ScenePage.MEDIUM, muted);
        text.setLetterSpacing(0.05f);
        c.drawText(fit(j.who().toUpperCase(java.util.Locale.ROOT), 380f), r.right + 12f, card.top + 42f, text);
        text.setLetterSpacing(0f);
        // What it said, big.
        setText(22f, ScenePage.BOLD, ink);
        float y = card.top + 86f;
        float maxW = card.width() - 56f;
        for (String line : wrap(j.headline(), maxW, 2)) {
            c.drawText(line, x, y, text);
            y += 30f;
        }
        // What it does / did.
        String act = j.act == null ? "" : j.act.trim();
        String status = "run".equals(j.lane) ? (act.isEmpty() ? "思考中…" : "▶ " + act)
                : timeLine(j, nowSec);
        setText(15f, ScenePage.MEDIUM, muted);
        c.drawText(fit(status, maxW), x, y + 2f, text);
        y += 28f;
        if (j.stepTotal >= 2) {
            int done = Math.min(j.stepDone, j.stepTotal);
            String cur = j.stepCur == null ? "" : j.stepCur.trim();
            setText(13f, ScenePage.MEDIUM, muted);
            c.drawText(fit("清单 " + done + "/" + j.stepTotal + (cur.isEmpty() || done >= j.stepTotal ? "" : " · " + cur),
                    btn.isEmpty() ? maxW : maxW - btn.width() - 20f), x, y, text);
            float bw = (btn.isEmpty() ? maxW : maxW - btn.width() - 20f);
            fill.setColor(track);
            r.set(x, y + 9f, x + bw, y + 15f);
            c.drawRoundRect(r, 3f, 3f, fill);
            fill.setColor(col);
            r.set(x, y + 9f, x + Math.max(6f, bw * done / (float) j.stepTotal), y + 15f);
            c.drawRoundRect(r, 3f, 3f, fill);
            y += 30f;
        }
        String title = j.title == null ? "" : j.title.trim();
        if (!title.isEmpty() && !title.equals(j.headline())) {
            setText(12f, ScenePage.REGULAR, muted);
            c.drawText(fit(title, btn.isEmpty() ? maxW : maxW - btn.width() - 20f), x, Math.min(y + 4f, H - 30f), text);
        }
        paintButton(c);
    }

    private void paintButton(Canvas c) {
        if (btn.isEmpty() || job == null) {
            return;
        }
        int col = laneColor(job);
        fill.setColor(sent ? Motion.withAlpha(col, 0.55f) : btnDown ? Motion.mix(col, 0xFF000000, 0.18f) : col);
        c.drawRoundRect(btn, btn.height() / 2f, btn.height() / 2f, fill);
        setText(18f, ScenePage.BOLD, 0xFFFFFFFF);
        Paint.Align old = text.getTextAlign();
        text.setTextAlign(Paint.Align.CENTER);
        c.drawText(sent ? "正在同步" : actionLabel, btn.centerX(), btn.centerY() + 6.5f, text);
        text.setTextAlign(old);
    }

    private String timeLine(Scene.Job j, long nowSec) {
        long end = j.end > 0 ? j.end : j.upd;
        if ("wait".equals(j.lane)) {
            return "已经等了 " + FocusPage.mins(nowSec - j.upd);
        } else if ("fail".equals(j.lane) || "error".equals(j.state)) {
            return ScenePage.hhmm(end) + " 出错";
        }
        return ScenePage.hhmm(end) + " 完成 · 用了 " + FocusPage.mins(end - j.start);
    }

    private int laneColor(Scene.Job j) {
        if ("wait".equals(j.lane)) {
            return accent;
        } else if ("fail".equals(j.lane)) {
            return 0xFFF0475A;
        } else if ("fresh".equals(j.lane)) {
            return 0xFF22C07E;
        } else if ("run".equals(j.lane)) {
            return 0xFF3A9BF0;
        }
        return muted;
    }

    private String laneLabel(Scene.Job j, long nowSec) {
        if ("wait".equals(j.lane)) {
            return j.yourTurn() ? "轮到你了" : "等你确认";
        } else if ("fail".equals(j.lane)) {
            return "出错了";
        } else if ("fresh".equals(j.lane)) {
            return "刚完成";
        } else if ("run".equals(j.lane)) {
            return "进行中 · " + FocusPage.mins(nowSec - j.start);
        }
        String quiet = j.quietEnd();
        return "error".equals(j.state) ? "已看过" : quiet != null ? quiet : "已完成";
    }

    // ---- touch ------------------------------------------------------------------------------

    /** Finger down while open (returns true: the sheet owns every touch while it's up). */
    boolean press(float vx, float vy) {
        if (!open) {
            return false;
        }
        lastTouch = SystemClock.uptimeMillis();
        if (!btn.isEmpty() && !sent && inflate(btn, 10f, vx, vy)) {
            btnDown = true;
            key++;
            host.sheetInvalidate();
        }
        return true;
    }

    void pressEnd() {
        if (btnDown) {
            btnDown = false;
            key++;
            host.sheetInvalidate();
        }
    }

    boolean tap(float vx, float vy) {
        if (!open) {
            return false;
        }
        lastTouch = SystemClock.uptimeMillis();
        if (!card.contains(vx, vy) || inflate(close, 8f, vx, vy)) {
            dismiss();
            return true;
        }
        if (!btn.isEmpty() && !sent && inflate(btn, 10f, vx, vy)) {
            sent = true;
            key++;
            host.sheetSound(Sfx.POP, 1f);
            host.sheetAction(action);
            return true;
        }
        if (job == null) {
            for (int i = 0; i < list.size(); i++) {
                if (rows[i].contains(vx, vy)) {
                    job = list.get(i);
                    prepare();
                    host.sheetSound(Sfx.TICK, 1.2f);
                    // A small re-entrance so the swap reads as a new card.
                    slide.value = 0.82f;
                    host.sheetInvalidate();
                    return true;
                }
            }
        }
        return true;
    }

    private static boolean inflate(RectF b, float d, float x, float y) {
        return x >= b.left - d && x <= b.right + d && y >= b.top - d && y <= b.bottom + d;
    }

    // ---- text -------------------------------------------------------------------------------

    private void setText(float size, Typeface face, int color) {
        text.setTextSize(size);
        text.setTypeface(face);
        text.setColor(color);
        text.setTextAlign(Paint.Align.LEFT);
    }

    private String fit(String s, float maxW) {
        if (s == null) {
            return "";
        }
        return text.measureText(s) <= maxW ? s
                : TextUtils.ellipsize(s, new android.text.TextPaint(text), maxW, TextUtils.TruncateAt.END).toString();
    }

    private List<String> wrap(String s, float maxW, int maxLines) {
        List<String> out = new ArrayList<>();
        ScenePage.wrapWords(text, s, maxW, maxLines, out);
        return out;
    }
}
