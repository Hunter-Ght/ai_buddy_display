package com.lx04.airplay;

import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaPlayer;
import android.net.Uri;
import android.net.wifi.WifiManager;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.PowerManager;
import android.util.Log;

import java.util.HashMap;
import java.util.Map;

/**
 * Plays what a DLNA control point cast: one HTTP stream through Android's MediaPlayer, with audio
 * focus (XiaoAi talking pauses it, XiaoAi's own music stops it). All calls and callbacks run on
 * its own thread; every load gets a new generation, so callbacks of an older stream (a quick
 * succession of track changes) are dropped.
 */
final class DlnaPlayer implements AudioManager.OnAudioFocusChangeListener {
    private static final String TAG = "LX04Dlna";

    interface Events {
        /** Ready (duration known), started, paused, finished or failed. Player thread. */
        void onPlayerState(int gen, boolean playing, boolean prepared, long durationMs, long positionMs);

        void onCompleted(int gen);

        /** The preloaded next stream took over (gaplessly if it was ready). Player thread. */
        void onAdvanced(int gen, boolean ready);

        void onError(int gen, String what);

        /** Lost the speaker for good (XiaoAi plays now): the transport becomes paused. */
        void onFocusLost();
    }

    private final Context context;
    private final Events events;
    private final HandlerThread thread = new HandlerThread("dlna-player");
    final Handler handler;
    private final AudioManager audio;
    private final WifiManager.WifiLock wifiLock;

    private MediaPlayer mp;
    private int gen;
    private int seq;
    /** The stream after this one (SetNextAVTransportURI), prepared ahead and chained for no gap. */
    private MediaPlayer next;
    private int nextGen;
    private boolean nextPrepared;
    private String nextUrl;
    private boolean prepared;
    private boolean wantPlay;
    private boolean pausedForFocus;
    private long pendingSeek = -1L;
    private AudioFocusRequest focus;
    private boolean hasFocus;
    private float duck = 1f;

    DlnaPlayer(Context context, Events events) {
        this.context = context.getApplicationContext();
        this.events = events;
        thread.start();
        handler = new Handler(thread.getLooper());
        audio = (AudioManager) this.context.getSystemService(Context.AUDIO_SERVICE);
        WifiManager wm = (WifiManager) this.context.getSystemService(Context.WIFI_SERVICE);
        wifiLock = wm == null ? null : wm.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "lx04:dlna");
        if (wifiLock != null) {
            wifiLock.setReferenceCounted(false);
        }
    }

    /** Player thread. Starts a new stream; plays it once ready if {@code play}. Returns its generation. */
    int load(String url, boolean play) {
        release();
        gen = ++seq;
        wantPlay = play;
        prepared = false;
        pendingSeek = -1L;
        mp = open(url, gen);
        return gen;
    }

    /**
     * Player thread. Prepares {@code url} to follow the current stream without a gap (null or
     * empty forgets it). Does nothing if that stream is already the one waiting.
     */
    void preload(String url) {
        if (url == null || url.isEmpty()) {
            dropNext();
            return;
        }
        if (url.equals(nextUrl) || mp == null) {
            return;
        }
        dropNext();
        nextUrl = url;
        nextGen = ++seq;
        next = open(url, nextGen);
        Log.i(TAG, "preloading the next track");
    }

    String preloaded() {
        return nextUrl;
    }

    private MediaPlayer open(String url, final int g) {
        MediaPlayer p0 = new MediaPlayer();
        p0.setAudioAttributes(new AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                .build());
        p0.setWakeMode(context, PowerManager.PARTIAL_WAKE_LOCK);
        p0.setOnPreparedListener(new MediaPlayer.OnPreparedListener() {
            @Override
            public void onPrepared(MediaPlayer p) {
                if (g == nextGen && p == next) {
                    nextPrepared = true;
                    p.setVolume(duck, duck);
                    chain();
                    return;
                }
                if (g != gen) {
                    return;
                }
                prepared = true;
                if (pendingSeek >= 0L) {
                    p.seekTo((int) pendingSeek);
                    pendingSeek = -1L;
                }
                if (wantPlay) {
                    startNow();
                }
                chain();
                report();
            }
        });
        p0.setOnCompletionListener(new MediaPlayer.OnCompletionListener() {
            @Override
            public void onCompletion(MediaPlayer p) {
                if (g != gen) {
                    return;
                }
                if (next != null) {
                    advance();
                    return;
                }
                wantPlay = false;
                events.onCompleted(g);
            }
        });
        p0.setOnErrorListener(new MediaPlayer.OnErrorListener() {
            @Override
            public boolean onError(MediaPlayer p, int what, int extra) {
                if (g == nextGen && p == next) {
                    Log.w(TAG, "next track error " + what + "/" + extra);
                    dropNext(); // the end of this track loads it the slow way (and reports)
                } else if (g == gen) {
                    Log.w(TAG, "player error " + what + "/" + extra);
                    prepared = false;
                    wantPlay = false;
                    events.onError(g, what + "/" + extra);
                }
                return true;
            }
        });
        try {
            Map<String, String> headers = new HashMap<>();
            headers.put("User-Agent", "LX04/1.0 UPnP/1.0 DLNADOC/1.50");
            p0.setDataSource(context, Uri.parse(url), headers);
            p0.prepareAsync();
        } catch (Exception e) {
            Log.w(TAG, "cannot open " + url + ": " + e);
            final String msg = String.valueOf(e);
            handler.post(new Runnable() {
                @Override
                public void run() {
                    if (g == nextGen && next != null) {
                        dropNext();
                    } else if (g == gen) {
                        events.onError(g, msg);
                    }
                }
            });
        }
        return p0;
    }

    /** Both ready: the platform starts the next stream the moment this one ends. */
    private void chain() {
        if (mp != null && prepared && next != null && nextPrepared) {
            try {
                mp.setNextMediaPlayer(next);
            } catch (RuntimeException e) {
                Log.w(TAG, "cannot chain the next track: " + e);
            }
        }
    }

    /** The current stream ended with a next one waiting: it becomes the current one. */
    private void advance() {
        MediaPlayer old = mp;
        mp = next;
        gen = nextGen;
        prepared = nextPrepared;
        next = null;
        nextUrl = null;
        nextPrepared = false;
        wantPlay = true;
        pendingSeek = -1L;
        try {
            old.release();
        } catch (RuntimeException ignored) {
        }
        if (prepared && !isPlaying()) {
            startNow(); // not chained in time (or the platform did not start it)
        }
        events.onAdvanced(gen, prepared);
        if (prepared) {
            report();
        }
    }

    private void dropNext() {
        if (next != null) {
            try {
                if (mp != null && prepared) {
                    mp.setNextMediaPlayer(null);
                }
            } catch (RuntimeException ignored) {
            }
            try {
                next.reset();
                next.release();
            } catch (RuntimeException ignored) {
            }
        }
        next = null;
        nextUrl = null;
        nextPrepared = false;
    }

    boolean hasStream() {
        return mp != null;
    }

    void play() {
        wantPlay = true;
        if (mp != null && prepared) {
            startNow();
            report();
        }
    }

    void pause() {
        wantPlay = false;
        pausedForFocus = false;
        if (mp != null && prepared && mp.isPlaying()) {
            mp.pause();
        }
        report();
        idle();
    }

    void seek(long ms) {
        if (mp != null && prepared) {
            mp.seekTo((int) Math.max(0L, ms));
            report();
        } else {
            pendingSeek = ms;
        }
    }

    long position() {
        try {
            return mp != null && prepared ? mp.getCurrentPosition() : 0L;
        } catch (IllegalStateException e) {
            return 0L;
        }
    }

    long duration() {
        try {
            return mp != null && prepared ? Math.max(0, mp.getDuration()) : 0L;
        } catch (IllegalStateException e) {
            return 0L;
        }
    }

    boolean isPlaying() {
        try {
            return mp != null && prepared && mp.isPlaying();
        } catch (IllegalStateException e) {
            return false;
        }
    }

    /** Stops and forgets the stream. */
    void release() {
        dropNext();
        wantPlay = false;
        pausedForFocus = false;
        if (mp != null) {
            try {
                mp.reset();
                mp.release();
            } catch (RuntimeException ignored) {
            }
            mp = null;
        }
        prepared = false;
        idle();
    }

    void quit() {
        handler.post(new Runnable() {
            @Override
            public void run() {
                release();
                dropFocus();
                thread.quitSafely();
            }
        });
    }

    private void startNow() {
        takeFocus();
        if (!hasFocus) {
            Log.i(TAG, "no audio focus: stays paused");
            wantPlay = false;
            return;
        }
        mp.setVolume(duck, duck);
        mp.start();
        if (wifiLock != null && !wifiLock.isHeld()) {
            wifiLock.acquire();
        }
    }

    private void idle() {
        if (wifiLock != null && wifiLock.isHeld()) {
            wifiLock.release();
        }
    }

    private void report() {
        events.onPlayerState(gen, isPlaying() || (wantPlay && !prepared), prepared, duration(), position());
    }

    // ---- audio focus ---------------------------------------------------------------------

    private void takeFocus() {
        if (hasFocus) {
            return;
        }
        if (focus == null) {
            focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                    .setAudioAttributes(new AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_MEDIA)
                            .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                            .build())
                    .setOnAudioFocusChangeListener(this, handler)
                    .setWillPauseWhenDucked(false)
                    .build();
        }
        hasFocus = audio.requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
        duck = 1f;
    }

    private void dropFocus() {
        if (focus != null) {
            audio.abandonAudioFocusRequest(focus);
        }
        hasFocus = false;
    }

    @Override
    public void onAudioFocusChange(int change) {
        switch (change) {
            case AudioManager.AUDIOFOCUS_GAIN:
                hasFocus = true;
                duck = 1f;
                if (next != null && nextPrepared) {
                    next.setVolume(1f, 1f);
                }
                if (mp != null && prepared) {
                    mp.setVolume(1f, 1f);
                    if (pausedForFocus) {
                        pausedForFocus = false;
                        wantPlay = true;
                        mp.start();
                        report();
                    }
                }
                break;
            case AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK:
                duck = 0.2f;
                if (next != null && nextPrepared) {
                    next.setVolume(duck, duck);
                }
                if (mp != null && prepared) {
                    mp.setVolume(duck, duck);
                }
                break;
            case AudioManager.AUDIOFOCUS_LOSS_TRANSIENT:
                // Someone talks to XiaoAi: pause, carry on after.
                if (mp != null && prepared && mp.isPlaying()) {
                    mp.pause();
                    pausedForFocus = true;
                    report();
                }
                break;
            case AudioManager.AUDIOFOCUS_LOSS:
                // Another player has the speaker now (XiaoAi's music, a phone over Bluetooth, AirPlay).
                hasFocus = false;
                pausedForFocus = false;
                if (mp != null && prepared && mp.isPlaying()) {
                    mp.pause();
                }
                wantPlay = false;
                report();
                idle();
                events.onFocusLost();
                break;
            default:
                break;
        }
    }
}
