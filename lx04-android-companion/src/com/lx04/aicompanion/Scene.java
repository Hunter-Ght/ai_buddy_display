package com.lx04.aicompanion;

import android.graphics.RectF;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.Iterator;
import java.util.List;
import java.util.Map;

/** Parsed layered scene from {@code GET /lx04/scene} (see the Mac's scene.rs). */
final class Scene {
    long seq;
    long now;
    String theme = "";
    String themeLabel = "";
    String assetRev = "";
    Palette palette = new Palette();
    final List<String> pages = new ArrayList<>();
    final Map<String, String> layerHashes = new HashMap<>();
    Status status = new Status();
    /** Character drawn over the hero picture (character themes only). */
    HeroCharacter heroCharacter;
    String companion = "lulu";
    /** The buddy every layout uses (Mac setting, also changed from the speaker's buddy wheel). */
    String buddy = "lulu";
    /** "focus" = the speaker draws the 焦点卡 itself instead of showing the hero picture. */
    String heroKind = "picture";
    /** 伙伴小屋 painted art on the Mac: revision and which pictures exist ("room_day"…). */
    String roomRev = "";
    final List<String> roomArt = new ArrayList<>();

    /** A permission request waiting for 允许 / 拒绝 here, or null. */
    Approval approval;

    static final class Approval {
        String id = "";
        String agent = "";
        String title = "";
        String summary = "";
        String ws = "";
        long since;
        int more;
    }

    /** Jobs, most urgent first (wait → fail → fresh → run → seen). */
    final List<Job> jobs = new ArrayList<>();
    /** Where each job's words sit on the hero picture (classic themes); id "*" = all jobs. */
    final List<Hot> hot = new ArrayList<>();

    static final class Hot {
        String id;
        final android.graphics.RectF r = new android.graphics.RectF();
    }
    /** The overview is a dense job board (no overlay pill). */
    boolean dense;
    final Map<String, CharacterDef> characters = new HashMap<>();
    Today today = new Today();
    final List<Quota> quotas = new ArrayList<>();
    Prefs prefs = new Prefs();
    /** Device uptime (ms) when the scene was parsed; maps scene time to the local clock. */
    long receivedAtElapsed;
    /** Shown from the copy kept on the speaker while no computer is connected. */
    boolean offline;
    /** Mac time (unix seconds) the kept data is from; only meaningful when {@link #offline}. */
    long syncedAt;
    /** Offline on a sealed gift: only the buddy, none of the sender's data. */
    boolean giftOffline;
    /** "没连上电脑" / "电脑睡着了". */
    String offlineNote = "没连上电脑";

    static final class Palette {
        int bg = 0xFFF7F5F0;
        int surface = 0xFFFFFFFF;
        int halo = 0xFFF1E6D6;
        int ink = 0xFF1A1A18;
        int muted = 0xFF77736C;
        int line = 0xFFDEDAD2;
        int accent = 0xFFE36E1E;
        int ok = 0xFF2E8458;
        int alert = 0xFFD9480F;
        int error = 0xFFC93B3B;
        int track = 0xFFECE8E0;

        static Palette parse(JSONObject o, Palette fallback) {
            Palette p = new Palette();
            if (o == null) {
                return fallback != null ? fallback : p;
            }
            p.bg = Motion.parseColor(o.optString("bg"), p.bg);
            p.surface = Motion.parseColor(o.optString("surface"), p.surface);
            p.halo = Motion.parseColor(o.optString("halo"), p.halo);
            p.ink = Motion.parseColor(o.optString("ink"), p.ink);
            p.muted = Motion.parseColor(o.optString("muted"), p.muted);
            p.line = Motion.parseColor(o.optString("line"), p.line);
            p.accent = Motion.parseColor(o.optString("accent"), p.accent);
            p.ok = Motion.parseColor(o.optString("ok"), p.ok);
            p.alert = Motion.parseColor(o.optString("alert"), p.alert);
            p.error = Motion.parseColor(o.optString("error"), p.error);
            p.track = Motion.parseColor(o.optString("track"), p.track);
            return p;
        }

        int forState(String state) {
            if ("done".equals(state)) {
                return ok;
            } else if ("waiting".equals(state)) {
                return alert;
            } else if ("error".equals(state)) {
                return error;
            } else if ("working".equals(state)) {
                return accent;
            }
            return muted;
        }
    }

    /** Behaviour switches set on the Mac (sounds, quiet hours, night). */
    static final class Prefs {
        boolean sound = true;
        int volume = 60;
        int[] dnd;
        int[] night;
        int tzOffsetSec = java.util.TimeZone.getDefault().getRawOffset() / 1000;
        /** "auto" (dark in the night window), "light" or "dark". */
        String scheme = "auto";

        static int[] window(JSONArray a) {
            return a == null || a.length() < 2 ? null : new int[]{a.optInt(0), a.optInt(1)};
        }

        static boolean inWindow(int[] w, int hour) {
            if (w == null || w[0] == w[1]) {
                return false;
            }
            return w[0] < w[1] ? hour >= w[0] && hour < w[1] : hour >= w[0] || hour < w[1];
        }
    }

    /** Hour of day (0–23) on the Mac's clock. */
    int localHour(long elapsedNow) {
        long t = nowSec(elapsedNow) + prefs.tzOffsetSec;
        return (int) (((t % 86400L) + 86400L) % 86400L / 3600L);
    }

    boolean isNight(long elapsedNow) {
        return Prefs.inWindow(prefs.night, localHour(elapsedNow));
    }

    /** Volume (0–100) for little UI sounds; 0 while muted or in do-not-disturb. */
    int uiVolume(long elapsedNow) {
        if (!prefs.sound || Prefs.inWindow(prefs.dnd, localHour(elapsedNow))) {
            return 0;
        }
        return prefs.volume;
    }

    static final class Status {
        String state = "idle";
        String agent = "";
        String title = "";
        String detail = "";
        long since;
        int active;
    }

    static final class HeroCharacter {
        String id;
        String state;
        String sprite;
        String line;
    }

    static final class BlinkPatch {
        String file;
        int x;
        int y;
    }

    static final class CharacterDef {
        String id;
        String name;
        final Map<String, String> sprites = new HashMap<>();
        final Map<String, List<BlinkPatch>> blink = new HashMap<>();
        final Map<String, String[]> lines = new HashMap<>();
        RectF rect = new RectF(16, 70, 358, 480);
        Palette palette;

        String spriteFor(String state) {
            String s = sprites.get(state);
            return s != null ? s : sprites.get("idle");
        }

        String[] linesFor(String state) {
            String[] l = lines.get(state);
            return l != null && l.length > 0 ? l : new String[]{""};
        }
    }

    static final class Job {
        String id = "";
        String agent = "";
        String ws = "";
        String title = "";
        String detail = "";
        /** Latest sentence worth reading (question / error / what it last said). */
        String say = "";
        /** What it is doing right now ("运行 cargo test"). */
        String act = "";
        /** Its own checklist; total 0 when it has none. */
        int stepDone;
        int stepTotal;
        String stepCur = "";
        String state = "idle";
        /** wait, fail, fresh, run or seen. */
        String lane = "seen";
        /**
         * How its turn ended (the Mac's finish rule): "done" a real finish, "reply" a quick answer,
         * "paused" stopped halfway through its checklist, "turn" its reply hands the work back to
         * you, "bg" background work still going; "" while running or from an older Mac.
         */
        String fin = "";
        long start;
        long upd;
        long end = -1L;
        /** What its finished turn changed in the project: files, +lines, −lines (files −1: unknown). */
        int chgFiles = -1;
        int chgAdd;
        int chgDel;

        /** Its reply hands the work back to you: "轮到你了", not a question tool or an approval. */
        boolean yourTurn() {
            return "turn".equals(fin);
        }

        /**
         * What a finished job says when it wasn't a real finish: "已回复" for a quick answer,
         * "停在 3/5" when it stopped halfway. Null for a real finish (it says 完成).
         */
        String quietEnd() {
            if ("reply".equals(fin)) {
                return "已回复";
            }
            if ("paused".equals(fin)) {
                return stepTotal > 0 ? "停在 " + Math.min(stepDone, stepTotal) + "/" + stepTotal : "停在中途";
            }
            return null;
        }

        /** Running with no news this long counts as quiet (a long build, or stuck). */
        static final long QUIET_SECS = 10L * 60L;

        /** Seconds a running job has gone without any news, 0 while it keeps reporting. */
        long quietSecs(long nowSec) {
            long q = nowSec - upd;
            return "run".equals(lane) && upd > 0L && q >= QUIET_SECS ? q : 0L;
        }

        /** "改了 5 个文件 +120 −30", or null when unknown. */
        String changeLine() {
            if (chgFiles <= 0) {
                return null;
            }
            return "改了 " + chgFiles + " 个文件 +" + chgAdd + " −" + chgDel;
        }

        String who() {
            return ws == null || ws.isEmpty() ? agent : agent + " · " + ws;
        }

        /** The line to show first: what it said, else the legacy detail, else the title. */
        String headline() {
            if (say != null && !say.trim().isEmpty()) {
                return say.trim();
            }
            if (detail != null && !detail.trim().isEmpty()) {
                return detail.trim();
            }
            return title == null ? "" : title.trim();
        }
    }

    static final class Segment {
        String agent;
        String state;
        long start;
        long end;
    }

    static final class Recent {
        String agent;
        String title;
        String state;
        long ts;
    }

    static final class Today {
        long dayStart;
        int done;
        int count;
        long workSecs;
        long longestSecs;
        final List<Segment> segments = new ArrayList<>();
        final List<Recent> recent = new ArrayList<>();
    }

    static final class Window {
        String label = "";
        float pct;
        long reset = -1;
    }

    static final class Quota {
        String id = "";
        String name = "";
        String shortName = "";
        String plan = "";
        Window primary;
        Window secondary;
    }

    static Scene parse(String body, long elapsedNow) throws Exception {
        JSONObject root = new JSONObject(body);
        Scene s = new Scene();
        s.receivedAtElapsed = elapsedNow;
        s.seq = root.optLong("seq", 0L);
        JSONObject layers = root.optJSONObject("layers");
        if (layers != null) {
            Iterator<String> it = layers.keys();
            while (it.hasNext()) {
                String k = it.next();
                s.layerHashes.put(k, layers.optString(k, ""));
            }
        }
        JSONObject o = root.getJSONObject("scene");
        s.now = o.optLong("now", System.currentTimeMillis() / 1000L);
        // Time of serving beats the build time of a scene that hasn't changed for a while.
        s.now = Math.max(s.now, root.optLong("server_now", 0L));
        s.theme = o.optString("theme", "");
        s.themeLabel = o.optString("theme_label", "");
        s.assetRev = o.optString("asset_rev", "");
        s.palette = Palette.parse(o.optJSONObject("palette"), null);
        JSONArray pages = o.optJSONArray("pages");
        if (pages != null) {
            for (int i = 0; i < pages.length(); i++) {
                s.pages.add(pages.optString(i));
            }
        }
        if (s.pages.isEmpty()) {
            s.pages.add("hero");
        }

        JSONObject st = o.optJSONObject("status");
        if (st != null) {
            s.status.state = st.optString("state", "idle");
            s.status.agent = st.optString("agent", "");
            s.status.title = st.optString("title", "");
            s.status.detail = st.optString("detail", "");
            s.status.since = st.optLong("since", 0L);
            s.status.active = st.optInt("active", 0);
        }

        JSONObject hc = o.optJSONObject("character");
        if (hc != null) {
            HeroCharacter h = new HeroCharacter();
            h.id = hc.optString("id", "");
            h.state = hc.optString("state", "idle");
            h.sprite = hc.optString("sprite", "");
            h.line = hc.optString("line", "");
            s.heroCharacter = h;
        }
        s.companion = o.optString("companion", "lulu");
        s.dense = o.optBoolean("dense", false);
        s.buddy = o.optString("buddy", s.companion);
        s.heroKind = o.optString("hero_kind", "picture");
        JSONObject room = o.optJSONObject("room");
        if (room != null) {
            s.roomRev = room.optString("rev");
            JSONArray ra = room.optJSONArray("art");
            for (int i = 0; ra != null && i < ra.length(); i++) {
                s.roomArt.add(ra.optString(i));
            }
        }
        JSONObject ap = o.optJSONObject("approval");
        if (ap != null && !ap.optString("id").isEmpty()) {
            Approval a = new Approval();
            a.id = ap.optString("id");
            a.agent = ap.optString("agent");
            a.title = ap.optString("title");
            a.summary = ap.optString("summary");
            a.ws = ap.optString("ws");
            a.since = ap.optLong("since");
            a.more = ap.optInt("more");
            s.approval = a;
        }
        JSONArray hot = o.optJSONArray("hot");
        for (int i = 0; hot != null && i < hot.length(); i++) {
            JSONObject h = hot.optJSONObject(i);
            JSONArray rr = h == null ? null : h.optJSONArray("r");
            if (rr == null || rr.length() < 4) {
                continue;
            }
            Hot spot = new Hot();
            spot.id = h.optString("id");
            float x = (float) rr.optDouble(0), y = (float) rr.optDouble(1);
            spot.r.set(x, y, x + (float) rr.optDouble(2), y + (float) rr.optDouble(3));
            s.hot.add(spot);
        }
        JSONArray jobs = o.optJSONArray("jobs");
        for (int i = 0; jobs != null && i < jobs.length(); i++) {
            JSONObject j = jobs.getJSONObject(i);
            Job job = new Job();
            job.id = j.optString("id");
            job.agent = j.optString("agent");
            job.ws = j.optString("ws");
            job.title = j.optString("title");
            job.detail = j.optString("detail");
            job.say = j.optString("say", "");
            job.act = j.optString("act", "");
            JSONObject st2 = j.optJSONObject("steps");
            if (st2 != null) {
                job.stepDone = st2.optInt("done", 0);
                job.stepTotal = st2.optInt("total", 0);
                job.stepCur = st2.optString("cur", "");
            }
            job.state = j.optString("state", "idle");
            job.lane = j.optString("lane", "seen");
            job.fin = j.optString("fin", "");
            job.start = j.optLong("start");
            job.upd = j.optLong("upd");
            job.end = j.isNull("end") ? -1L : j.optLong("end", -1L);
            org.json.JSONArray chg = j.optJSONArray("chg");
            if (chg != null && chg.length() >= 3) {
                job.chgFiles = chg.optInt(0, -1);
                job.chgAdd = chg.optInt(1, 0);
                job.chgDel = chg.optInt(2, 0);
            }
            s.jobs.add(job);
        }
        JSONObject pr = o.optJSONObject("prefs");
        if (pr != null) {
            s.prefs.sound = pr.optBoolean("sound", true);
            s.prefs.volume = pr.optInt("volume", 60);
            s.prefs.dnd = Prefs.window(pr.optJSONArray("dnd"));
            s.prefs.night = Prefs.window(pr.optJSONArray("night"));
            s.prefs.tzOffsetSec = pr.optInt("tz", s.prefs.tzOffsetSec);
            s.prefs.scheme = pr.optString("scheme", "auto");
        }

        JSONObject chars = o.optJSONObject("characters");
        if (chars != null) {
            Iterator<String> it = chars.keys();
            while (it.hasNext()) {
                String id = it.next();
                JSONObject c = chars.getJSONObject(id);
                CharacterDef d = new CharacterDef();
                d.id = id;
                d.name = c.optString("name", id);
                JSONObject sp = c.optJSONObject("sprites");
                if (sp != null) {
                    Iterator<String> si = sp.keys();
                    while (si.hasNext()) {
                        String k = si.next();
                        d.sprites.put(k, sp.optString(k));
                    }
                }
                JSONObject bl = c.optJSONObject("blink");
                if (bl != null) {
                    Iterator<String> bi = bl.keys();
                    while (bi.hasNext()) {
                        String file = bi.next();
                        JSONArray arr = bl.optJSONArray(file);
                        List<BlinkPatch> list = new ArrayList<>();
                        for (int i = 0; arr != null && i < arr.length(); i++) {
                            JSONObject p = arr.getJSONObject(i);
                            BlinkPatch bp = new BlinkPatch();
                            bp.file = p.optString("file");
                            bp.x = p.optInt("x");
                            bp.y = p.optInt("y");
                            list.add(bp);
                        }
                        d.blink.put(file, list);
                    }
                }
                JSONObject ln = c.optJSONObject("lines");
                if (ln != null) {
                    Iterator<String> li = ln.keys();
                    while (li.hasNext()) {
                        String k = li.next();
                        JSONArray arr = ln.optJSONArray(k);
                        String[] lines = new String[arr == null ? 0 : arr.length()];
                        for (int i = 0; i < lines.length; i++) {
                            lines[i] = arr.optString(i);
                        }
                        d.lines.put(k, lines);
                    }
                }
                JSONArray r = c.optJSONArray("rect");
                if (r != null && r.length() == 4) {
                    float x = (float) r.optDouble(0), y = (float) r.optDouble(1);
                    d.rect = new RectF(x, y, x + (float) r.optDouble(2), y + (float) r.optDouble(3));
                }
                d.palette = Palette.parse(c.optJSONObject("palette"), s.palette);
                s.characters.put(id, d);
            }
        }

        JSONObject td = o.optJSONObject("today");
        if (td != null) {
            s.today.dayStart = td.optLong("day_start");
            s.today.done = td.optInt("done");
            s.today.count = td.optInt("count");
            s.today.workSecs = td.optLong("work_secs");
            s.today.longestSecs = td.optLong("longest_secs");
            JSONArray segs = td.optJSONArray("segments");
            for (int i = 0; segs != null && i < segs.length(); i++) {
                JSONObject g = segs.getJSONObject(i);
                Segment seg = new Segment();
                seg.agent = g.optString("agent");
                seg.state = g.optString("state");
                seg.start = g.optLong("start");
                seg.end = g.optLong("end");
                s.today.segments.add(seg);
            }
            JSONArray rec = td.optJSONArray("recent");
            for (int i = 0; rec != null && i < rec.length(); i++) {
                JSONObject g = rec.getJSONObject(i);
                Recent r = new Recent();
                r.agent = g.optString("agent");
                r.title = g.optString("title");
                r.state = g.optString("state");
                r.ts = g.optLong("ts");
                s.today.recent.add(r);
            }
        }

        JSONArray qs = o.optJSONArray("quotas");
        for (int i = 0; qs != null && i < qs.length(); i++) {
            JSONObject q = qs.getJSONObject(i);
            Quota quota = new Quota();
            quota.id = q.optString("id");
            quota.name = q.optString("name");
            quota.shortName = q.optString("short");
            quota.plan = q.isNull("plan") ? "" : q.optString("plan", "");
            quota.primary = parseWindow(q.optJSONObject("primary"));
            quota.secondary = parseWindow(q.optJSONObject("secondary"));
            s.quotas.add(quota);
        }
        return s;
    }

    /**
     * Turns a freshly parsed copy of the last scene into the offline scene: the clock keeps
     * running from {@code nowSec}, everything that is only true while connected (jobs, their
     * status, pictures from the Mac) goes, and Today / Quota stay as "data as of" pages.
     * A sealed gift keeps only the buddy so none of the sender's work shows up.
     */
    void goOffline(long nowSec, long elapsedNow, boolean gift, String keptBuddy) {
        offline = true;
        giftOffline = gift;
        syncedAt = now;
        now = nowSec;
        receivedAtElapsed = elapsedNow;
        heroKind = "focus";
        heroCharacter = null;
        approval = null;
        layerHashes.clear();
        jobs.clear();
        dense = false;
        status = new Status();
        List<String> keep = new ArrayList<>();
        for (String k : pages) {
            boolean data = "today".equals(k) || "quota".equals(k);
            if ("hero".equals(k) || "companion".equals(k) || (data && !gift)) {
                if (!keep.contains(k)) {
                    keep.add(k);
                }
            }
        }
        if (!keep.contains("hero")) {
            keep.add(0, "hero");
        }
        pages.clear();
        pages.addAll(keep);
        if (gift) {
            today = new Today();
            quotas.clear();
        }
        if (keptBuddy != null && characters.containsKey(keptBuddy)) {
            buddy = keptBuddy;
        }
        if (!characters.containsKey(buddy) && characters.containsKey(companion)) {
            buddy = companion;
        }
    }

    /**
     * "14:20", or "12/3 14:20" when the kept data is from another day. Uses the speaker's own
     * clock, like every other time on screen, so it always matches the clock next to it.
     */
    String syncedLabel(long elapsedNow) {
        java.util.Calendar a = java.util.Calendar.getInstance();
        a.setTimeInMillis(syncedAt * 1000L);
        java.util.Calendar b = java.util.Calendar.getInstance();
        b.setTimeInMillis(nowSec(elapsedNow) * 1000L);
        String hm = String.format(java.util.Locale.US, "%02d:%02d",
                a.get(java.util.Calendar.HOUR_OF_DAY), a.get(java.util.Calendar.MINUTE));
        if (a.get(java.util.Calendar.YEAR) == b.get(java.util.Calendar.YEAR)
                && a.get(java.util.Calendar.DAY_OF_YEAR) == b.get(java.util.Calendar.DAY_OF_YEAR)) {
            return hm;
        }
        return (a.get(java.util.Calendar.MONTH) + 1) + "/" + a.get(java.util.Calendar.DAY_OF_MONTH) + " " + hm;
    }

    private static Window parseWindow(JSONObject w) {
        if (w == null) {
            return null;
        }
        Window win = new Window();
        win.label = w.optString("label", "");
        win.pct = (float) w.optDouble("pct", 0.0);
        win.reset = w.isNull("reset") ? -1L : w.optLong("reset", -1L);
        return win;
    }

    /** Scene time (unix seconds) right now, advanced by the local clock since it arrived. */
    long nowSec(long elapsedNow) {
        return now + Math.max(0L, (elapsedNow - receivedAtElapsed) / 1000L);
    }

    /** All asset files (stickers and blink patches) a character needs. */
    static List<String> assetsFor(CharacterDef d) {
        List<String> out = new ArrayList<>();
        if (d == null) {
            return out;
        }
        for (String f : d.sprites.values()) {
            if (!out.contains(f)) {
                out.add(f);
            }
        }
        for (List<BlinkPatch> l : d.blink.values()) {
            for (BlinkPatch p : l) {
                if (!out.contains(p.file)) {
                    out.add(p.file);
                }
            }
        }
        return out;
    }
}
