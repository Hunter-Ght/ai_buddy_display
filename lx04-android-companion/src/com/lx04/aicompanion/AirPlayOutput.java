package com.lx04.aicompanion;

import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioTrack;
import android.util.Log;

/**
 * The speaker end of AirPlay: 48 kHz 16-bit stereo PCM from Shairport Sync into an AudioTrack,
 * without a click.
 *
 * <p>Shairport releases each frame a fixed time ({@link #LEAD_MS}) before it must be heard, paced
 * by the sender's clock. The speaker's DAC runs on its own crystal, so the two drift apart. Instead
 * of inserting or dropping whole frames (Shairport's "basic" interpolation, heard as faint ticks),
 * the stream is resampled here by a ratio a few hundred ppm from 1, steered so the AudioTrack
 * always holds the same amount: latency stays constant and the waveform stays continuous. At a
 * ratio of exactly 1 the samples pass through untouched.
 *
 * <p>The track starts only once it holds {@link #TARGET_MS} of sound, and after an underrun it
 * pauses and fills up again rather than stuttering.
 */
final class AirPlayOutput {
    static final int RATE = 48000;
    /** How long before it is heard Shairport hands over a frame (its desired buffer length). */
    static final int LEAD_MS = 300;
    /** Largest correction: ±0.25 %, about 4 cents, far below hearing. */
    private static final double MAX_PPM = 2500.0;

    private final String tag;
    private AudioTrack track;
    private float volume = 1f;
    private boolean started;
    private long written;
    private int targetFrames;
    private int lowFrames;
    private double queueEma = -1;
    private double integral;
    private double step = 1.0;
    private long lastAdjustNs;
    private int underruns;

    // Resampler state: the last three input frames before the current chunk (cubic needs 4).
    private final float[] histL = new float[3];
    private final float[] histR = new float[3];
    /** Read position into [history + chunk], in input frames, minus the history length. */
    private double phase;
    private float[] inL = new float[0];
    private float[] inR = new float[0];
    private short[] out = new short[0];

    AirPlayOutput(String tag) {
        this.tag = tag;
    }

    boolean isOpen() {
        return track != null;
    }

    synchronized void setVolume(float v) {
        volume = v;
        if (track != null) {
            track.setVolume(v);
        }
    }

    /** Plays {@code frames} stereo frames of little-endian S16 from {@code pcm}. Audio thread. */
    void write(byte[] pcm, int frames) {
        AudioTrack t = track;
        if (t == null) {
            t = open();
            if (t == null) {
                return;
            }
        }
        int n = resample(pcm, frames);
        int off = 0;
        while (off < n * 2) {
            int w = t.write(out, off, n * 2 - off);
            if (w <= 0) {
                break;
            }
            off += w;
        }
        written += off / 2;
        steer(t);
    }

    /** Fills {@link #out} with the chunk resampled by {@link #step}; returns output frames. */
    private int resample(byte[] pcm, int frames) {
        int total = frames + 3;
        if (inL.length < total) {
            inL = new float[total];
            inR = new float[total];
        }
        System.arraycopy(histL, 0, inL, 0, 3);
        System.arraycopy(histR, 0, inR, 0, 3);
        for (int i = 0; i < frames; i++) {
            int b = i * 4;
            inL[3 + i] = (short) ((pcm[b] & 0xFF) | (pcm[b + 1] << 8));
            inR[3 + i] = (short) ((pcm[b + 2] & 0xFF) | (pcm[b + 3] << 8));
        }
        int maxOut = (int) (frames / step) + 4;
        if (out.length < maxOut * 2) {
            out = new short[maxOut * 2];
        }
        // Output frame k reads input position p = 1 + phase (between frames 1 and 2 of the
        // window x[i-1..i+2]); the window must stay inside [0, total).
        int n = 0;
        double p = phase;
        boolean unity = step == 1.0 && phase == 0.0;
        while (true) {
            int i = (int) Math.floor(p) + 1;
            if (i + 2 >= total) {
                break;
            }
            float f = (float) (p - Math.floor(p));
            if (unity) {
                out[n * 2] = (short) inL[i];
                out[n * 2 + 1] = (short) inR[i];
            } else {
                out[n * 2] = clip(hermite(inL[i - 1], inL[i], inL[i + 1], inL[i + 2], f));
                out[n * 2 + 1] = clip(hermite(inR[i - 1], inR[i], inR[i + 1], inR[i + 2], f));
            }
            n++;
            p += step;
        }
        // Keep the last three input frames; carry the position over.
        System.arraycopy(inL, total - 3, histL, 0, 3);
        System.arraycopy(inR, total - 3, histR, 0, 3);
        phase = p - frames;
        if (Math.abs(phase) < 1e-9) {
            phase = 0.0;
        }
        return n;
    }

    private static float hermite(float xm1, float x0, float x1, float x2, float t) {
        float c = (x1 - xm1) * 0.5f;
        float v = x0 - x1;
        float w = c + v;
        float a = w + v + (x2 - x0) * 0.5f;
        float b = w + a;
        return ((a * t - b) * t + c) * t + x0;
    }

    private static short clip(float v) {
        return (short) (v > 32767f ? 32767 : v < -32768f ? -32768 : Math.round(v));
    }

    /** Start when full enough; pause on underrun; nudge the ratio to hold the target. */
    private void steer(AudioTrack t) {
        long head = t.getPlaybackHeadPosition() & 0xFFFFFFFFL;
        long queued = written - head;
        if (!started) {
            if (queued >= targetFrames) {
                t.play();
                started = true;
                queueEma = queued;
                lastAdjustNs = System.nanoTime();
            }
            return;
        }
        if (queued < lowFrames) {
            // Ran dry (the sender paused, or the network stalled): stop cleanly and refill.
            t.pause();
            started = false;
            underruns++;
            return;
        }
        long now = System.nanoTime();
        double dt = Math.min(0.2, (now - lastAdjustNs) / 1e9);
        lastAdjustNs = now;
        // The mixer takes ~21 ms bursts: smooth over about two seconds.
        queueEma += (queued - queueEma) * Math.min(1.0, dt / 2.0);
        double error = queueEma - targetFrames; // frames; positive = too much queued
        integral = Math.max(-MAX_PPM / 0.02, Math.min(MAX_PPM / 0.02, integral + error * dt));
        // Halve an error in ~10 s; the integral learns the crystals' steady difference.
        double ppm = error * 2.0 + integral * 0.02;
        ppm = Math.max(-MAX_PPM, Math.min(MAX_PPM, ppm));
        step = 1.0 + ppm * 1e-6;
    }

    private synchronized AudioTrack open() {
        if (track != null) {
            return track;
        }
        int lead = RATE * LEAD_MS / 1000;
        int min = AudioTrack.getMinBufferSize(RATE, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_16BIT);
        try {
            AudioTrack t = new AudioTrack.Builder()
                    .setAudioAttributes(new AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_MEDIA)
                            .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                            .build())
                    .setAudioFormat(new AudioFormat.Builder()
                            .setSampleRate(RATE)
                            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                            .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO)
                            .build())
                    // Twice the lead: bursts from the network never block the reader.
                    .setBufferSizeInBytes(Math.max(min * 2, lead * 4 * 2))
                    .setTransferMode(AudioTrack.MODE_STREAM)
                    .build();
            t.setVolume(volume);
            // What sits below the track (mixer, HAL, DAC) also counts towards the lead.
            int below = 85;
            try {
                int ms = (Integer) AudioTrack.class.getMethod("getLatency").invoke(t);
                below = Math.max(20, ms - t.getBufferSizeInFrames() * 1000 / RATE);
            } catch (Exception ignored) {
            }
            targetFrames = Math.max(RATE / 20, lead - below * RATE / 1000);
            lowFrames = RATE / 100;
            written = 0L;
            started = false;
            queueEma = -1;
            integral = 0;
            step = 1.0;
            phase = 0.0;
            java.util.Arrays.fill(histL, 0f);
            java.util.Arrays.fill(histR, 0f);
            track = t;
            Log.i(tag, "output open: target " + targetFrames * 1000 / RATE + " ms queued, "
                    + below + " ms below the track");
            return t;
        } catch (RuntimeException e) {
            Log.e(tag, "AudioTrack failed", e);
            return null;
        }
    }

    synchronized void close() {
        if (track != null) {
            Log.i(tag, String.format(java.util.Locale.US, "output closed: drift %.0f ppm, %d underruns",
                    (step - 1.0) * 1e6, underruns));
            try {
                track.pause();
                track.flush();
                track.release();
            } catch (RuntimeException ignored) {
            }
            track = null;
        }
    }
}
