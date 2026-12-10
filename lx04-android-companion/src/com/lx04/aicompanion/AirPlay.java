package com.lx04.aicompanion;

import android.graphics.Bitmap;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;

import java.util.concurrent.CopyOnWriteArrayList;

/**
 * What the AirPlay receiver is playing, mirrored from its own app by {@link AirPlayLink}, for the
 * screen (which shows it). Listeners are called on the main thread.
 */
final class AirPlay {
    /** Immutable snapshot; a new one is published on every change. */
    static final class NowPlaying {
        /** Where it comes from: "airplay", "bluetooth" or "dlna". */
        String source = "airplay";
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
        /** iPhone / Mac name ("我的 iPhone"). */
        String sender = "";
        /** AirPlay 2 session (else classic): tells how remote control works. */
        boolean airplay2;
        /** The sender can be driven from here (play/pause, next, previous). */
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
            n.canSkip = canSkip;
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
            n.volume = volume;
            n.endedAt = endedAt;
            return n;
        }
    }

    interface Listener {
        void onNowPlaying(NowPlaying np);
    }

    /** Commands the screen can give (sent to the AirPlay sender). */
    interface Remote {
        void command(String cmd);
    }

    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final CopyOnWriteArrayList<Listener> LISTENERS = new CopyOnWriteArrayList<>();
    private static volatile NowPlaying current = new NowPlaying();
    private static volatile Remote remote;

    private AirPlay() {
    }

    static NowPlaying now() {
        return current;
    }

    static void addListener(Listener l) {
        LISTENERS.addIfAbsent(l);
    }

    static void removeListener(Listener l) {
        LISTENERS.remove(l);
    }

    static void publish(NowPlaying np) {
        current = np;
        MAIN.post(new Runnable() {
            @Override
            public void run() {
                NowPlaying latest = current;
                for (Listener l : LISTENERS) {
                    l.onNowPlaying(latest);
                }
            }
        });
    }

    static void setRemote(Remote r) {
        remote = r;
    }

    /** "playpause", "next", "previous", "play", "pause". */
    static void command(String cmd) {
        Remote r = remote;
        if (r != null) {
            r.command(cmd);
        }
    }
}
