package com.lx04.aicompanion;

import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioTrack;

import java.util.HashMap;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Tiny synthesized UI sounds (no audio files in the APK). Each sound is a few hundred samples
 * rendered once into a static AudioTrack and replayed, so a tap costs no allocation and almost
 * no CPU. All work happens on one background thread.
 */
final class Sfx {
    static final String TICK = "tick";
    static final String POP = "pop";
    static final String BOOP = "boop";
    static final String SPARKLE = "sparkle";
    static final String DIZZY = "dizzy";
    static final String PURR = "purr";
    static final String LAND = "land";
    static final String WAKE = "wake";

    private static final int RATE = 16000;
    private static final int MAX_TRACKS = 14;
    private static Sfx instance;

    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private final Map<String, AudioTrack> tracks = new HashMap<>();
    private final Map<String, Long> lastPlayed = new HashMap<>();
    private volatile boolean released;

    static synchronized Sfx get() {
        if (instance == null) {
            instance = new Sfx();
        }
        return instance;
    }

    static synchronized void shutdown() {
        if (instance != null) {
            instance.release();
            instance = null;
        }
    }

    /** {@code pitch} scales the sound (characters have their own voice); volume is 0–100. */
    void play(final String kind, final float pitch, final int volume) {
        if (released || volume <= 0) {
            return;
        }
        try {
            worker.execute(new Runnable() {
                @Override
                public void run() {
                    playNow(kind, pitch, volume);
                }
            });
        } catch (Exception ignored) {
        }
    }

    private void playNow(String kind, float pitch, int volume) {
        if (released) {
            return;
        }
        String key = kind + "@" + Math.round(pitch * 100f);
        long now = android.os.SystemClock.uptimeMillis();
        Long last = lastPlayed.get(key);
        // Rapid repeats (fast scrubbing, hammering a character) would only buzz.
        if (last != null && now - last < 45L) {
            return;
        }
        lastPlayed.put(key, now);
        try {
            AudioTrack t = tracks.get(key);
            if (t == null) {
                if (tracks.size() >= MAX_TRACKS) {
                    for (AudioTrack old : tracks.values()) {
                        old.release();
                    }
                    tracks.clear();
                }
                short[] pcm = render(kind, pitch);
                t = new AudioTrack.Builder()
                        .setAudioAttributes(new AudioAttributes.Builder()
                                // The speaker's one volume (XiaoAi's media volume, the buttons on
                                // top) governs taps too, like everything else it plays.
                                .setUsage(AudioAttributes.USAGE_MEDIA)
                                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                                .build())
                        .setAudioFormat(new AudioFormat.Builder()
                                .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                                .setSampleRate(RATE)
                                .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
                                .build())
                        .setBufferSizeInBytes(pcm.length * 2)
                        .setTransferMode(AudioTrack.MODE_STATIC)
                        .build();
                // MODE_STATIC starts in STATE_NO_STATIC_DATA until the first successful write.
                boolean ready = false;
                try {
                    ready = t.getState() != AudioTrack.STATE_UNINITIALIZED
                            && t.write(pcm, 0, pcm.length) == pcm.length
                            && t.getState() == AudioTrack.STATE_INITIALIZED;
                } finally {
                    if (!ready) {
                        t.release();
                    }
                }
                if (!ready) {
                    return;
                }
                tracks.put(key, t);
            } else {
                t.stop();
                t.reloadStaticData();
            }
            // The level itself follows the speaker's volume; the Mac's sound setting (which pages
            // pass at 55 %) only trims it, −9 dB at 0 to full at 55 %. Taps then sit about as loud
            // as the music's average, a little under its peaks (squaring used to put them ~20 dB under).
            float g = Motion.clamp(volume / 55f, 0f, 1f);
            t.setVolume((float) Math.pow(10.0, -9.0 * (1.0 - g) / 20.0));
            t.play();
        } catch (Exception ignored) {
            // Audio is a nicety; never let it break the UI.
        }
    }

    private void release() {
        released = true;
        worker.execute(new Runnable() {
            @Override
            public void run() {
                for (AudioTrack t : tracks.values()) {
                    try {
                        t.release();
                    } catch (Exception ignored) {
                    }
                }
                tracks.clear();
            }
        });
        worker.shutdown();
    }

    // ---- synthesis --------------------------------------------------------------------------

    private static short[] render(String kind, float pitch) {
        if (TICK.equals(kind)) {
            return tone(22, 2400f * pitch, 2400f * pitch, 0.22f, 9f, 0f, 0f);
        } else if (POP.equals(kind)) {
            return tone(80, 880f * pitch, 520f * pitch, 0.30f, 6f, 0f, 0f);
        } else if (BOOP.equals(kind)) {
            return tone(120, 520f * pitch, 820f * pitch, 0.34f, 4.5f, 0f, 0f);
        } else if (SPARKLE.equals(kind)) {
            short[] a = tone(110, 1568f * pitch, 1568f * pitch, 0.22f, 5f, 0f, 0f);
            short[] b = tone(180, 2093f * pitch, 2093f * pitch, 0.22f, 4f, 0f, 0f);
            return concat(a, b, RATE * 70 / 1000);
        } else if (DIZZY.equals(kind)) {
            return tone(460, 700f * pitch, 300f * pitch, 0.26f, 2.2f, 9f, 0.08f);
        } else if (PURR.equals(kind)) {
            return tone(240, 150f * pitch, 140f * pitch, 0.36f, 1.6f, 24f, 0.7f);
        } else if (LAND.equals(kind)) {
            return tone(110, 160f * pitch, 70f * pitch, 0.5f, 5f, 0f, 0f);
        } else if (WAKE.equals(kind)) {
            return tone(160, 420f * pitch, 1100f * pitch, 0.28f, 3.5f, 0f, 0f);
        }
        return tone(60, 1000f, 1000f, 0.2f, 6f, 0f, 0f);
    }

    /**
     * A sine glide from {@code f0} to {@code f1} with a short attack, exponential decay
     * ({@code decay} per duration) and optional tremolo ({@code tremHz}, depth {@code trem}).
     */
    private static short[] tone(int ms, float f0, float f1, float gain, float decay, float tremHz, float trem) {
        int n = RATE * ms / 1000;
        short[] out = new short[n];
        double phase = 0;
        int attack = RATE * 4 / 1000;
        for (int i = 0; i < n; i++) {
            float t = i / (float) n;
            double f = f0 + (f1 - f0) * t;
            phase += 2 * Math.PI * f / RATE;
            double env = i < attack ? i / (double) attack : Math.exp(-decay * t);
            if (trem > 0f) {
                env *= 1 - trem * 0.5 * (1 + Math.sin(2 * Math.PI * tremHz * i / RATE));
            }
            double w = Math.sin(phase) + 0.15 * Math.sin(2 * phase);
            out[i] = (short) Math.round(Math.tanh(w * env * gain) * 32767.0);
        }
        return out;
    }

    private static short[] concat(short[] a, short[] b, int offset) {
        short[] out = new short[Math.max(a.length, offset + b.length)];
        for (int i = 0; i < a.length; i++) {
            out[i] = a[i];
        }
        for (int i = 0; i < b.length; i++) {
            int v = out[offset + i] + b[i];
            out[offset + i] = (short) Math.max(-32768, Math.min(32767, v));
        }
        return out;
    }
}
