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
 * <p>The resampler is a 16-tap Kaiser-windowed sinc, its coefficients interpolated between 128
 * phases. A short cubic would do the arithmetic too, but its treble response depends on where
 * between two samples it reads: with the crystals ~1000 ppm apart that position sweeps every
 * ~20 ms, so cymbals came out up to 3 dB duller in a 48 Hz flutter. This one is flat (within
 * 0.1 dB) to 16 kHz at every position.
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

    // Resampler: TAPS-point windowed sinc; output at position i + f reads x[i-HALF+1 .. i+HALF].
    private static final int TAPS = 16;
    private static final int HALF = TAPS / 2;
    private static final int HIST = TAPS - 1;
    private static final int PHASES = 128;
    /** Coefficients for phase j (f = j / PHASES) at [j * TAPS ..), j = 0..PHASES. */
    private static final float[] COEF = kaiserSinc(0.9, 7.0);
    /** The last {@link #HIST} input frames before the current chunk. */
    private final float[] histL = new float[HIST];
    private final float[] histR = new float[HIST];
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
        int total = frames + HIST;
        if (inL.length < total) {
            inL = new float[total];
            inR = new float[total];
        }
        System.arraycopy(histL, 0, inL, 0, HIST);
        System.arraycopy(histR, 0, inR, 0, HIST);
        for (int i = 0; i < frames; i++) {
            int b = i * 4;
            inL[HIST + i] = (short) ((pcm[b] & 0xFF) | (pcm[b + 1] << 8));
            inR[HIST + i] = (short) ((pcm[b + 2] & 0xFF) | (pcm[b + 3] << 8));
        }
        int maxOut = (int) (frames / step) + 4;
        if (out.length < maxOut * 2) {
            out = new short[maxOut * 2];
        }
        final float[] l = inL, r = inR, coef = COEF;
        final short[] o = out;
        int n = 0;
        double p = phase;
        boolean unity = step == 1.0 && phase == 0.0;
        while (true) {
            double fl = Math.floor(p);
            int i = (int) fl + HALF - 1;
            if (i + HALF >= total) {
                break;
            }
            if (unity) {
                o[n * 2] = (short) l[i];
                o[n * 2 + 1] = (short) r[i];
            } else {
                double ph = (p - fl) * PHASES;
                int j = (int) ph;
                float g = (float) (ph - j);
                int c0 = j * TAPS, c1 = c0 + TAPS, x = i - HALF + 1;
                float sl = 0f, sr = 0f;
                for (int k = 0; k < TAPS; k++) {
                    float c = coef[c0 + k] + g * (coef[c1 + k] - coef[c0 + k]);
                    sl += c * l[x + k];
                    sr += c * r[x + k];
                }
                o[n * 2] = clip(sl);
                o[n * 2 + 1] = clip(sr);
            }
            n++;
            p += step;
        }
        System.arraycopy(l, total - HIST, histL, 0, HIST);
        System.arraycopy(r, total - HIST, histR, 0, HIST);
        phase = p - frames;
        if (Math.abs(phase) < 1e-9) {
            phase = 0.0;
        }
        return n;
    }

    /** Low-pass at {@code cutoff} x Nyquist, Kaiser window {@code beta}, each phase at unity gain. */
    private static float[] kaiserSinc(double cutoff, double beta) {
        float[] t = new float[(PHASES + 1) * TAPS];
        double norm = bessel0(beta);
        for (int j = 0; j <= PHASES; j++) {
            double f = (double) j / PHASES, sum = 0;
            double[] c = new double[TAPS];
            for (int k = 0; k < TAPS; k++) {
                double d = (k - HALF + 1) - f;
                double x = d / HALF;
                double w = Math.abs(x) <= 1 ? bessel0(beta * Math.sqrt(1 - x * x)) / norm : 0;
                double s = d == 0 ? cutoff : Math.sin(Math.PI * cutoff * d) / (Math.PI * d);
                c[k] = s * w;
                sum += c[k];
            }
            for (int k = 0; k < TAPS; k++) {
                t[j * TAPS + k] = (float) (c[k] / sum);
            }
        }
        return t;
    }

    private static double bessel0(double x) {
        double s = 1, term = 1;
        for (int k = 1; k < 30; k++) {
            term *= (x / (2 * k)) * (x / (2 * k));
            s += term;
        }
        return s;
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
