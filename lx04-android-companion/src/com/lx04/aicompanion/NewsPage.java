package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Path;
import android.graphics.RectF;

import java.util.ArrayList;
import java.util.List;

/**
 * 报纸: the day's work as the front page of a morning paper, set in serif type.
 *
 * <ul>
 *   <li>Masthead "AI 日报" with the issue number and the date.</li>
 *   <li>The lead story is the item that matters most: a request or a question is a red 号外 with
 *       允许 / 拒绝 under it; a finished turn says what it changed; a failure is an 事故 report.</li>
 *   <li>A "news photo" of the buddy at work beside it, with a caption that says what it does.</li>
 *   <li>The other jobs as short briefs (简讯); quotas along the bottom like a market table.</li>
 * </ul>
 * Tap the lead for details (or to take a finished one), a brief to make it the lead, the market
 * row for the quota page.
 */
final class NewsPage extends DeckPage implements CharacterActor.Listener {
    private static final RectF FULL = new RectF(0f, 0f, W, H);
    private static final RectF LEAD = new RectF(32f, 98f, 516f, 404f);
    private static final RectF PHOTO = new RectF(540f, 100f, 768f, 250f);
    private static final RectF BRIEFS = new RectF(540f, 294f, 768f, 404f);
    private static final RectF MARKET = new RectF(32f, 420f, 768f, 468f);
    private static final int ID_BACK = 1;
    private static final int ID_LEAD = 2;

    private static final int PAPER = 0xFFF3EEE3;
    private static final int INK = 0xFF1D1A16;
    private static final int GREY = 0xFF7B7266;
    private static final int RULE = 0xFFCFC6B6;
    private static final int RED = 0xFFB3261E;
    private static final int GREEN_INK = 0xFF2F6B3A;

    private final Sprite back;
    private final Sprite lead;
    private final CharacterActor actor;
    private Scene.CharacterDef def;
    private final List<Item> briefs = new ArrayList<>();
    private final RectF[] briefBox = {new RectF(), new RectF(), new RectF()};
    private final Motion.Spring leadIn = new Motion.Spring(1f, 220f, 20f);
    private final Motion.Spring leadPress = Motion.pressSpring();
    private boolean leadDown;
    private String leadId;
    private final Path clip = new Path();

    NewsPage(Context context, AssetStore store) {
        super(context, store);
        back = new Sprite(this, "news-back", ID_BACK, 0);
        lead = new Sprite(this, "news-lead", ID_LEAD, 0);
        actor = new CharacterActor(store);
        actor.setBounds(new RectF(PHOTO.left + 24f, PHOTO.top + 6f, PHOTO.right - 24f, PHOTO.bottom + 26f));
        actor.setListener(this);
    }

    @Override
    void skinChanged() {
        back.invalidate();
        lead.invalidate();
    }

    @Override
    int backgroundColor() {
        return PAPER;
    }

    // ---- data -------------------------------------------------------------------------------

    @Override
    void layout(boolean animate) {
        briefs.clear();
        for (Item it : others()) {
            if (briefs.size() >= 3) {
                break;
            }
            if (!"seen".equals(it.lane)) {
                briefs.add(it);
            }
        }
        String id = main == null ? null : main.id;
        if (animate && id != null && !id.equals(leadId)) {
            leadIn.snap(0f); // a new lead story is set in
            leadIn.target = 1f;
        }
        leadId = id;
        bindActor();
    }

    @Override
    void entered() {
        leadIn.snap(0f);
        leadIn.target = 1f;
        actor.entrance();
    }

    private void bindActor() {
        if (scene == null) {
            return;
        }
        Scene.CharacterDef d = scene.characters.get(scene.buddy);
        if (d == null) {
            d = scene.characters.get(scene.companion);
        }
        def = d;
        if (d == null) {
            actor.setCharacter(null, "idle", false);
            return;
        }
        String state = "idle";
        if (main != null) {
            switch (main.lane) {
                case "ask":
                case "wait":
                    state = "waiting";
                    break;
                case "fail":
                    state = "error";
                    break;
                case "run":
                    state = "working";
                    break;
                case "fresh":
                    state = "done";
                    break;
                default:
                    break;
            }
        }
        Scene.Palette cp = d.palette != null ? d.palette : pal;
        actor.setColors(cp.accent, cp.ink);
        actor.setCharacter(d, state, isActivePage());
        actor.setActivity(main != null && main.job != null ? CharacterActor.activityOf(main.job.act) : CharacterActor.ACT_TYPE);
        actor.setNight(scene.isNight(android.os.SystemClock.elapsedRealtime()));
    }

    @Override
    public void onActorSound(String kind) {
        sfx(kind, CharacterActor.voice(actor.currentId()));
    }

    @Override
    public void onActorSay(String line) {
    }

    /** The photo caption: what the buddy is doing in the picture. */
    private String caption() {
        String name = def != null ? def.name : "噜噜";
        if (main == null) {
            return "图｜" + name + "在报社打盹";
        }
        switch (main.lane) {
            case "ask":
            case "wait":
                return "图｜" + name + "举手等你回话";
            case "fail":
                return "图｜" + name + "在事故现场";
            case "fresh":
                return "图｜" + name + "庆祝完工";
            case "run": {
                String a = main.job == null ? "" : CharacterActor.activityOf(main.job.act);
                switch (a) {
                    case CharacterActor.ACT_READ:
                        return "图｜" + name + "在翻阅代码";
                    case CharacterActor.ACT_RUN:
                        return "图｜" + name + "盯着命令跑完";
                    case CharacterActor.ACT_WEB:
                        return "图｜" + name + "上网查资料";
                    case CharacterActor.ACT_THINK:
                        return "图｜" + name + "陷入沉思";
                    default:
                        return "图｜" + name + "埋头写代码";
                }
            }
            default:
                return "图｜" + name + "整理版面";
        }
    }

    private static String kicker(Item it) {
        switch (it.lane) {
            case "ask":
            case "wait":
                return "号外";
            case "fail":
                return "事故";
            case "run":
                return "进行中";
            case "fresh":
                return "头条";
            default:
                return "回顾";
        }
    }

    private static int kickerColor(String lane) {
        switch (lane) {
            case "ask":
            case "wait":
            case "fail":
                return RED;
            case "fresh":
                return GREEN_INK;
            default:
                return GREY;
        }
    }

    // ---- frame ------------------------------------------------------------------------------

    @Override
    boolean drawPage(Canvas c, long now) {
        if (!beginFrame(now)) {
            return false;
        }
        sheet.setColors(INK, GREY, PAPER, RULE, RED);
        back.draw(c, FULL, backKey(), 0f, 0f, 1f, 1f, 0f, 0f, 1f, this);
        boolean fast = leadIn.step(dt) | leadPress.step(dt);
        // The lead story: recorded once, set in with a short rise and fade, pressable.
        float k = Motion.clamp(leadIn.value, 0f, 1f);
        float s = Motion.pressScale(leadPress.value);
        int save = c.save();
        c.translate(0f, 14f * (1f - k));
        c.scale(s, s, LEAD.centerX(), LEAD.centerY());
        if (main != null && main.isAsk()) {
            c.translate(denyShake(now), 0f);
        }
        lead.draw(c, LEAD, leadKey(), 0f, 0f, 1f, 1f, 0f, 0f, k, this);
        if (main != null && main.isAsk()) {
            placeButtons(LEAD.left, LEAD.left + 340f, LEAD.bottom - 4f, 48f);
            fast |= drawButtons(c, main, k, now);
        } else {
            buttonsLive = false;
        }
        if (main != null && needsYou(main)) {
            float p = 0.5f + 0.5f * (float) Math.sin(now / 320.0);
            fill.setColor(Motion.withAlpha(RED, k * (0.5f + 0.5f * p)));
            c.drawCircle(LEAD.left + 6f, LEAD.top + 12f, 5f, fill);
        }
        c.restoreToCount(save);

        // The news photo: the buddy at work, in a frame.
        clip.reset();
        clip.addRect(PHOTO, Path.Direction.CW);
        int s2 = c.save();
        c.clipPath(clip);
        if (def != null) {
            fast |= actor.draw(c, now);
        }
        c.restoreToCount(s2);
        stroke.setStrokeWidth(1.2f);
        stroke.setColor(INK);
        c.drawRect(PHOTO, stroke);

        fast |= confetti.draw(c, now);
        fast |= sheet.draw(c, now);
        return fast || k < 1f;
    }

    @Override
    long idleFrameMs() {
        // The buddy in the photo breathes like on the other buddy pages.
        if (def != null) {
            return actor.calm() ? actor.calmFrameMs() : 33L;
        }
        return super.idleFrameMs();
    }

    // ---- static: masthead, briefs, market ---------------------------------------------------

    private long backKey() {
        long h = Sprite.mix(131L, (float) lastMinute);
        h = Sprite.mix(h, caption());
        for (Item it : briefs) {
            h = Sprite.mix(h, it.id);
            h = Sprite.mix(h, it.lane);
            h = Sprite.mix(h, headline(it));
            h = Sprite.mix(h, meta(it));
        }
        h = Sprite.mix(h, scene == null ? 0f : scene.today.done);
        return quotaKey(h);
    }

    private long leadKey() {
        long h = Sprite.mix(137L, main == null ? "-" : main.id);
        if (main != null) {
            h = Sprite.mix(h, main.lane);
            h = Sprite.mix(h, headline(main));
            h = Sprite.mix(h, meta(main));
            h = Sprite.mix(h, doing(main));
            h = Sprite.mix(h, main.isAsk() && main.ap.summary != null ? main.ap.summary : "");
        }
        h = Sprite.mix(h, (float) lastMinute);
        return h;
    }

    @Override
    void paintOther(Canvas c, int id) {
        if (id == ID_BACK) {
            paintBack(c);
        } else if (id == ID_LEAD) {
            paintLead(c);
        }
    }

    private void paintBack(Canvas c) {
        c.drawColor(PAPER);
        // Newsprint grain: faint dots, always the same.
        java.util.Random rnd = new java.util.Random(5);
        fill.setColor(0x0F000000);
        for (int i = 0; i < 260; i++) {
            c.drawCircle(rnd.nextFloat() * W, rnd.nextFloat() * H, 0.6f + rnd.nextFloat() * 0.6f, fill);
        }
        if (scene == null) {
            return;
        }
        long now = nowSec();
        java.util.Calendar cal = java.util.Calendar.getInstance();
        cal.setTimeInMillis(now * 1000L);
        String[] wk = {"星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"};
        // Masthead.
        setText(42f, Fonts.serif, INK);
        drawTextCentered(c, "AI 日报", W / 2f, 62f, 300f);
        setText(12f, Fonts.bodoniText, GREY);
        c.drawText("No. " + cal.get(java.util.Calendar.DAY_OF_YEAR) + " · " + cal.get(java.util.Calendar.YEAR), 34f, 50f, text);
        setText(13f, MEDIUM, GREY);
        c.drawText("今日完成 " + scene.today.done + " 件", 34f, 68f, text);
        drawTextRight(c, (cal.get(java.util.Calendar.MONTH) + 1) + "月" + cal.get(java.util.Calendar.DAY_OF_MONTH) + "日  "
                + wk[cal.get(java.util.Calendar.DAY_OF_WEEK) - 1], W - 34f, 50f, 220f);
        drawTextRight(c, scene.offline ? "截至 " + scene.syncedLabel(android.os.SystemClock.elapsedRealtime()) : hhmm(now) + " 出版", W - 34f, 68f, 220f);
        fill.setColor(INK);
        c.drawRect(32f, 80f, W - 32f, 82.5f, fill);
        c.drawRect(32f, 85f, W - 32f, 86f, fill);
        // Column rule between the lead and the side column.
        fill.setColor(RULE);
        c.drawRect(527f, 98f, 528f, 404f, fill);

        // Photo caption.
        setText(12f, Fonts.serif, GREY);
        c.drawText(fit(caption(), PHOTO.width()), PHOTO.left, PHOTO.bottom + 18f, text);

        // Briefs.
        setText(13f, Fonts.serif, INK);
        c.drawText("简讯", BRIEFS.left, BRIEFS.top, text);
        fill.setColor(INK);
        c.drawRect(BRIEFS.left + 34f, BRIEFS.top - 5f, BRIEFS.right, BRIEFS.top - 4f, fill);
        float y = BRIEFS.top + 22f;
        for (int i = 0; i < briefBox.length; i++) {
            briefBox[i].setEmpty();
        }
        if (briefs.isEmpty()) {
            setText(13f, Fonts.serif, GREY);
            c.drawText("暂无其他消息", BRIEFS.left, y, text);
        }
        for (int i = 0; i < briefs.size(); i++) {
            Item it = briefs.get(i);
            setText(11f, BOLD, kickerColor(it.lane));
            String kick = "【" + kicker(it) + "】";
            c.drawText(kick, BRIEFS.left - 4f, y, text);
            float kw = text.measureText(kick);
            setText(13f, Fonts.serif, INK);
            c.drawText(fit(headline(it), BRIEFS.width() - kw), BRIEFS.left + kw - 4f, y, text);
            setText(11f, MEDIUM, GREY);
            c.drawText(fit(agentOf(it) + " · " + meta(it), BRIEFS.width()), BRIEFS.left, y + 15f, text);
            briefBox[i].set(BRIEFS.left - 6f, y - 16f, BRIEFS.right, y + 18f);
            y += 34f;
        }

        // Market table: quotas like stock quotes.
        fill.setColor(INK);
        c.drawRect(32f, MARKET.top - 4f, W - 32f, MARKET.top - 3f, fill);
        setText(13f, Fonts.serif, INK);
        c.drawText("额度行情", MARKET.left, MARKET.top + 26f, text);
        List<Q> qs = quotaList(3);
        float x = MARKET.left + 92f, w = (MARKET.right - x) / Math.max(1, qs.size());
        if (qs.isEmpty()) {
            setText(13f, MEDIUM, GREY);
            c.drawText(scene.offline ? "连上电脑后显示额度" : "暂无额度数据", x, MARKET.top + 26f, text);
        }
        for (int i = 0; i < qs.size(); i++) {
            Q q = qs.get(i);
            float qx = x + i * w;
            setText(13f, MEDIUM, INK);
            c.drawText(fit(q.name, w - 92f), qx, MARKET.top + 26f, text);
            boolean low = q.pct <= 20f;
            setText(18f, Fonts.bodoniText, low ? RED : GREEN_INK);
            String v = String.format(java.util.Locale.US, "%.1f", q.pct);
            drawTextRight(c, v, qx + w - 34f, MARKET.top + 27f, 70f);
            setText(12f, BOLD, low ? RED : GREEN_INK);
            c.drawText(low ? "▼" : "▲", qx + w - 30f, MARKET.top + 26f, text);
        }
    }

    private void paintLead(Canvas c) {
        if (scene == null) {
            return;
        }
        float x = LEAD.left, w = LEAD.width();
        if (main == null) {
            setText(13f, BOLD, GREY);
            c.drawText("本 报 讯", x + 14f, LEAD.top + 18f, text);
            setText(40f, Fonts.serif, INK);
            c.drawText(scene.offline ? "暂时失联" : "今日无大事", x, LEAD.top + 78f, text);
            setText(16f, Fonts.serif, GREY);
            c.drawText(scene.offline ? scene.offlineNote + "，连上后照常出版。" : "AI 们都歇着，有任务开工就会上头版。", x, LEAD.top + 116f, text);
            return;
        }
        Item it = main;
        int kc = kickerColor(it.lane);
        // Kicker: a red (or green, grey) label over the headline.
        setText(13f, BOLD, kc);
        String kick = kicker(it);
        text.setLetterSpacing(0.3f);
        c.drawText(kick, x + 14f, LEAD.top + 18f, text);
        text.setLetterSpacing(0f);
        setText(12f, MEDIUM, GREY);
        c.drawText(fit("本报讯 · " + who(it), w - 120f), x + 90f, LEAD.top + 18f, text);
        // Headline: big bold serif, up to three lines.
        boolean ask = it.isAsk();
        setText(ask ? 30f : 34f, Fonts.serif, INK);
        lines.clear();
        wrapWords(text, headline(it), w, ask ? 2 : 3, lines);
        float y = LEAD.top + 62f;
        for (String l : lines) {
            c.drawText(l, x, y, text);
            y += ask ? 40f : 44f;
        }
        // Deck: the facts in one line.
        setText(16f, Fonts.serif, kc == GREY ? GREY : kc);
        c.drawText(fit(meta(it), w), x, y + 2f, text);
        y += 30f;
        if (ask) {
            String sum = it.ap.summary == null || it.ap.summary.isEmpty() ? "（没有更多细节，回电脑上看）" : it.ap.summary.replace('\n', ' ');
            setText(14f, Fonts.mono, INK);
            lines.clear();
            wrapWords(text, "$ " + sum, w - 28f, 3, lines);
            float bh = 18f + lines.size() * 20f;
            r.set(x, y - 6f, x + w, y - 6f + bh);
            stroke.setStrokeWidth(1f);
            stroke.setColor(RULE);
            c.drawRect(r, stroke);
            float ly = r.top + 22f;
            for (String l : lines) {
                c.drawText(l, r.left + 14f, ly, text);
                ly += 20f;
            }
            return;
        }
        // Body: what it is doing, the task, the step; a closing line for what to do.
        setText(15f, Fonts.serif, INK);
        String task = taskName(it);
        if (!doing(it).isEmpty()) {
            c.drawText(fit("现场：" + doing(it), w), x, y, text);
            y += 26f;
        }
        if (!task.isEmpty() && !task.equals(headline(it))) {
            c.drawText(fit("任务：" + task, w), x, y, text);
            y += 26f;
        }
        Scene.Job j = it.job;
        if (j != null && "run".equals(it.lane) && j.stepTotal > 0 && j.stepCur != null && !j.stepCur.isEmpty()) {
            c.drawText(fit("进度：第 " + Math.min(j.stepDone + 1, j.stepTotal) + "/" + j.stepTotal + " 步 · " + j.stepCur, w), x, y, text);
            y += 26f;
        }
        setText(13f, Fonts.serif, kc == GREY ? GREY : kc);
        String end = "fresh".equals(it.lane) ? "（点一下头版，收下这条新闻）"
                : "fail".equals(it.lane) ? "（点一下头版，看看出了什么事）"
                : "wait".equals(it.lane) ? "（它在等你回话，回电脑上答复）" : "";
        if (!end.isEmpty()) {
            c.drawText(end, x, Math.min(LEAD.bottom - 8f, y + 6f), text);
        }
    }

    @Override
    void paintContent(Canvas c, Item it, int v, float w, float h) {
        // No tiles on this page.
    }

    /** Newspaper buttons: ink outline for 拒绝, red block for 允许. */
    @Override
    protected void drawButton(Canvas c, RectF b, String label, int color, boolean solid, float press,
                              boolean chosen, float alpha) {
        float s = Motion.pressScale(press);
        int save = c.save();
        c.scale(s, s, b.centerX(), b.centerY());
        boolean allow = color == GREEN;
        if (solid || chosen) {
            fill.setColor(Motion.withAlpha(allow ? RED : INK, alpha));
            c.drawRect(b, fill);
        } else {
            stroke.setStrokeWidth(1.6f);
            stroke.setColor(Motion.withAlpha(INK, alpha));
            r.set(b);
            r.inset(0.8f, 0.8f);
            c.drawRect(r, stroke);
        }
        setText(20f, Fonts.serif, Motion.withAlpha(solid || chosen ? PAPER : INK, alpha));
        drawTextCentered(c, label, b.centerX(), b.centerY() + 7f, b.width() - 12f);
        c.restoreToCount(save);
    }

    // ---- touch ------------------------------------------------------------------------------

    @Override
    void onPress(float vx, float vy) {
        if (sheet.press(vx, vy) || buttonsPress(vx, vy)) {
            invalidate();
            return;
        }
        if (main != null && LEAD.contains(vx, vy)) {
            leadDown = true;
            Motion.pressDown(leadPress);
        }
        invalidate();
    }

    @Override
    void pressEnded() {
        if (leadDown) {
            leadDown = false;
            Motion.pressUp(leadPress);
        }
    }

    @Override
    boolean onTap(float vx, float vy) {
        if (sheet.tap(vx, vy)) {
            invalidate();
            return true;
        }
        if (buttonsTap(vx, vy)) {
            return true;
        }
        if (main != null && LEAD.contains(vx, vy)) {
            if ("fresh".equals(main.lane) || "fail".equals(main.lane) && !openSheet(main)) {
                ack(main, LEAD.centerX(), LEAD.top + 60f);
            } else if (!openSheet(main)) {
                sfx(Sfx.BOOP, 1f);
            }
            return true;
        }
        for (int i = 0; i < briefs.size() && i < briefBox.length; i++) {
            if (briefBox[i].contains(vx, vy)) {
                sfx(Sfx.POP, 1.15f);
                pin(briefs.get(i).id);
                return true;
            }
        }
        if (PHOTO.contains(vx, vy) && def != null) {
            actor.glance(vx, vy);
            return true;
        }
        if (MARKET.contains(vx, vy) && host != null) {
            sfx(Sfx.BOOP, 1f);
            host.sendAction("local:page:quota");
            return true;
        }
        return false;
    }
}
