package com.lx04.airplay;

import android.graphics.Bitmap;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;

import java.util.HashMap;
import java.util.Map;
import java.util.concurrent.CopyOnWriteArrayList;

/**
 * What the speaker is playing for a phone or computer, shared between the receivers that fill it
 * (AirPlay, Bluetooth, DLNA) and the screen that shows it. Listeners are called on the main thread.
 *
 * <p>Every source publishes its own state with {@link #update}; the screen sees one of them, the
 * {@link #now() active} one: whoever started playing last. When a source starts while another one
 * plays, the other one is paused (the speaker plays one thing at a time), and the screen's
 * commands go to the active source.
 */
final class AirPlay {
    static final String AIRPLAY = "airplay";
    static final String BLUETOOTH = "bluetooth";
    static final String DLNA = "dlna";

    /** Immutable snapshot; a new one is published on every change. */
    static final class NowPlaying {
        /** Where it comes from: {@link #AIRPLAY}, {@link #BLUETOOTH} or {@link #DLNA}. */
        String source = AIRPLAY;
        /** A sender is connected (between pbeg and pend). */
        boolean session;
        /** Sound is coming out right now. */
        boolean playing;
        String title = "";
        String artist = "";
        String album = "";
        /** Cover art, about 320 px square, or null. */
        Bitmap art;
        /** Changes whenever the art does (cheap equality for the views). */
        int artVersion;
        /** Average colour of the art (0 when none): the screen tints itself with it. */
        int artColor;
        long durationMs;
        long positionMs;
        /** elapsedRealtime of positionMs. */
        long positionAt;
        /** iPhone / Mac / phone / app name ("我的 iPhone", "网易云音乐"). */
        String sender = "";
        /** AirPlay 2 session (else classic): tells how remote control works. */
        boolean airplay2;
        /** The sender can be driven from here (play/pause, and next/previous if canSkip). */
        boolean canControl;
        /** Next / previous work (a DLNA sender keeps its own queue: only play/pause there). */
        boolean canSkip = true;
        /** AirPlay volume, 0..1 (sender's slider). */
        float volume = 1f;
        /** elapsedRealtime of the last session end, 0 while one runs. */
        long endedAt;

        long positionNow() {
            if (positionAt == 0L) {
                return 0L;
            }
            long p = positionMs + (playing ? SystemClock.elapsedRealtime() - positionAt : 0L);
            return durationMs > 0 ? Math.min(durationMs, Math.max(0L, p)) : Math.max(0L, p);
        }

        NowPlaying copy() {
            NowPlaying n = new NowPlaying();
            n.source = source;
            n.session = session;
            n.playing = playing;
            n.title = title;
            n.artist = artist;
            n.album = album;
            n.art = art;
            n.artVersion = artVersion;
            n.artColor = artColor;
            n.durationMs = durationMs;
            n.positionMs = positionMs;
            n.positionAt = positionAt;
            n.sender = sender;
            n.airplay2 = airplay2;
            n.canControl = canControl;
            n.canSkip = canSkip;
            n.volume = volume;
            n.endedAt = endedAt;
            return n;
        }
    }

    interface Listener {
        void onNowPlaying(NowPlaying np);
    }

    /** Commands the screen can give (sent to the sender). */
    interface Remote {
        void command(String cmd);
    }

    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final CopyOnWriteArrayList<Listener> LISTENERS = new CopyOnWriteArrayList<>();
    private static final Object LOCK = new Object();
    /** Guarded by LOCK. */
    private static final Map<String, NowPlaying> STATES = new HashMap<>();
    private static final Map<String, Remote> REMOTES = new HashMap<>();
    /** elapsedRealtime each source last went from silent to playing. */
    private static final Map<String, Long> STARTED = new HashMap<>();
    private static String active = AIRPLAY;
    /** The artVersion the screen sees: unique across sources, so switching source swaps the art. */
    private static final Map<String, Integer> ART_BASE = new HashMap<>();
    private static int artSerial;
    private static volatile NowPlaying current = new NowPlaying();

    private AirPlay() {
    }

    /** What the screen shows: the active source's state. */
    static NowPlaying now() {
        return current;
    }

    /** One source's own latest state (a blank one if it never published). */
    static NowPlaying of(String source) {
        synchronized (LOCK) {
            NowPlaying n = STATES.get(source);
            if (n == null) {
                n = new NowPlaying();
                n.source = source;
            }
            return n;
        }
    }

    static void addListener(Listener l) {
        LISTENERS.addIfAbsent(l);
    }

    static void removeListener(Listener l) {
        LISTENERS.remove(l);
    }

    /** A source's new state; picks the active source and tells the screen. Any thread. */
    static void update(String source, NowPlaying np) {
        String pauseOther = null;
        NowPlaying show;
        synchronized (LOCK) {
            np.source = source;
            NowPlaying old = STATES.get(source);
            STATES.put(source, np);
            boolean started = np.playing && (old == null || !old.playing);
            if (started) {
                STARTED.put(source, SystemClock.elapsedRealtime());
                if (!source.equals(active)) {
                    NowPlaying was = STATES.get(active);
                    if (was != null && was.playing) {
                        pauseOther = active; // one thing at a time: the newcomer wins
                    }
                }
            }
            active = pick();
            show = forScreen(STATES.get(active));
            current = show;
        }
        if (pauseOther != null) {
            sendTo(pauseOther, "pause");
        }
        MAIN.post(DELIVER);
    }

    /** Guarded by LOCK. */
    private static String pick() {
        String best = null;
        long bestAt = -1L;
        // Something playing: the one that started last.
        for (Map.Entry<String, NowPlaying> e : STATES.entrySet()) {
            if (e.getValue().playing) {
                Long at = STARTED.get(e.getKey());
                long t = at == null ? 0L : at;
                if (t > bestAt) {
                    bestAt = t;
                    best = e.getKey();
                }
            }
        }
        if (best != null) {
            return best;
        }
        // Nothing plays: stay with the active one while its session lasts.
        NowPlaying cur = STATES.get(active);
        if (cur != null && cur.session) {
            return active;
        }
        for (Map.Entry<String, NowPlaying> e : STATES.entrySet()) {
            if (e.getValue().session) {
                Long at = STARTED.get(e.getKey());
                long t = at == null ? 0L : at;
                if (t > bestAt) {
                    bestAt = t;
                    best = e.getKey();
                }
            }
        }
        // No session anywhere: the last active one (so the screen shows how it ended).
        return best != null ? best : active;
    }

    /** Guarded by LOCK. */
    private static NowPlaying forScreen(NowPlaying n) {
        if (n == null) {
            n = new NowPlaying();
            n.source = active;
        }
        NowPlaying s = n.copy();
        Integer base = ART_BASE.get(n.source);
        if (base == null) {
            base = (++artSerial) << 20;
            ART_BASE.put(n.source, base);
        }
        s.artVersion = base + (n.artVersion & 0xFFFFF);
        return s;
    }

    private static final Runnable DELIVER = new Runnable() {
        @Override
        public void run() {
            NowPlaying latest = current;
            for (Listener l : LISTENERS) {
                l.onNowPlaying(latest);
            }
        }
    };

    static void setRemote(String source, Remote r) {
        synchronized (LOCK) {
            if (r == null) {
                REMOTES.remove(source);
            } else {
                REMOTES.put(source, r);
            }
        }
    }

    /** "playpause", "next", "previous", "play", "pause": for the source on screen. */
    static void command(String cmd) {
        String to;
        synchronized (LOCK) {
            to = active;
        }
        sendTo(to, cmd);
    }

    /** Pauses everything except {@code keep} (e.g. a phone just connected over Bluetooth). */
    static void pauseOthers(String keep) {
        java.util.List<String> who = new java.util.ArrayList<>();
        synchronized (LOCK) {
            for (Map.Entry<String, NowPlaying> e : STATES.entrySet()) {
                if (!e.getKey().equals(keep) && e.getValue().playing) {
                    who.add(e.getKey());
                }
            }
        }
        for (String s : who) {
            sendTo(s, "pause");
        }
    }

    private static void sendTo(String source, String cmd) {
        Remote r;
        synchronized (LOCK) {
            r = REMOTES.get(source);
        }
        if (r != null) {
            r.command(cmd);
        }
    }
}
