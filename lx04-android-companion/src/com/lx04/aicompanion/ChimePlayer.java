package com.lx04.aicompanion;

import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioTrack;
import android.util.Log;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.ThreadFactory;

/**
 * Pure-Android AudioTrack chime synthesizer (16kHz mono PCM16).
 * Generates warm harmonic tones with smooth attack/decay envelopes without external assets.
 */
public final class ChimePlayer {
    private static final String TAG = "LX04ChimePlayer";
    private static final int SAMPLE_RATE = 16000;

    private final ExecutorService executor;
    private volatile boolean released = false;

    public ChimePlayer() {
        this.executor = Executors.newSingleThreadExecutor(new ThreadFactory() {
            @Override
            public Thread newThread(Runnable r) {
                Thread t = new Thread(r, "lx04-chime");
                t.setDaemon(true);
                return t;
            }
        });
    }

    public void play(final String kind, final int volumePercent) {
        if (released || volumePercent <= 0) {
            return;
        }
        final String safeKind = kind == null ? "done" : kind.trim().toLowerCase();
        final int clampedVol = Math.max(0, Math.min(100, volumePercent));
        try {
            executor.execute(new Runnable() {
                @Override
                public void run() {
                    if (released) {
                        return;
                    }
                    playSync(safeKind, clampedVol);
                }
            });
        } catch (Exception ignored) {
        }
    }

    public void release() {
        released = true;
        executor.shutdownNow();
    }

    private void playSync(String kind, int volumePercent) {
        short[] pcm;
        double gain = (volumePercent / 100.0) * 0.45;

        if ("waiting".equals(kind)) {
            // E5 -> pause -> E5 gentle double chime
            pcm = renderNotes(540, gain, new Note[]{
                    new Note(659.25, 0, 210, 1.0),
                    new Note(659.25, 270, 250, 0.92)
            });
        } else if ("error".equals(kind)) {
            // G4 -> D4 soft descend
            pcm = renderNotes(520, gain, new Note[]{
                    new Note(392.00, 0, 220, 0.95),
                    new Note(293.66, 175, 320, 0.90)
            });
        } else if ("gift".equals(kind)) {
            // C5 -> E5 -> G5 -> C6 warm harp arpeggio
            pcm = renderNotes(980, gain, new Note[]{
                    new Note(523.25, 0, 420, 0.85),
                    new Note(659.25, 130, 440, 0.90),
                    new Note(783.99, 260, 480, 0.95),
                    new Note(1046.50, 400, 560, 1.00)
            });
        } else {
            // "done" default: C5 -> E5 -> G5 warm triad
            pcm = renderNotes(640, gain, new Note[]{
                    new Note(523.25, 0, 280, 0.88),
                    new Note(659.25, 115, 310, 0.94),
                    new Note(783.99, 230, 390, 1.00)
            });
        }

        AudioTrack track = null;
        try {
            int byteLen = pcm.length * 2;
            track = new AudioTrack.Builder()
                    .setAudioAttributes(new AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_NOTIFICATION_EVENT)
                            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                            .build())
                    .setAudioFormat(new AudioFormat.Builder()
                            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                            .setSampleRate(SAMPLE_RATE)
                            .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
                            .build())
                    .setBufferSizeInBytes(byteLen)
                    .setTransferMode(AudioTrack.MODE_STATIC)
                    .build();

            if (track.getState() != AudioTrack.STATE_INITIALIZED) {
                return;
            }
            track.write(pcm, 0, pcm.length);
            track.play();

            long durationMs = (pcm.length * 1000L) / SAMPLE_RATE;
            Thread.sleep(durationMs + 70L);
        } catch (InterruptedException ie) {
            Thread.currentThread().interrupt();
        } catch (Exception e) {
            Log.w(TAG, "AudioTrack chime error: " + e.getMessage());
        } finally {
            if (track != null) {
                try {
                    track.stop();
                } catch (Exception ignored) {
                }
                try {
                    track.release();
                } catch (Exception ignored) {
                }
            }
        }
    }

    private static short[] renderNotes(int totalMs, double masterGain, Note[] notes) {
        int totalSamples = (SAMPLE_RATE * totalMs) / 1000;
        double[] mix = new double[totalSamples];

        for (Note n : notes) {
            int startSample = (SAMPLE_RATE * n.startMs) / 1000;
            int durSamples = (SAMPLE_RATE * n.durationMs) / 1000;
            int attackSamples = Math.max(1, (SAMPLE_RATE * 10) / 1000); // 10ms soft attack
            double omega = 2.0 * Math.PI * n.freqHz / SAMPLE_RATE;

            for (int i = 0; i < durSamples; i++) {
                int idx = startSample + i;
                if (idx >= totalSamples) {
                    break;
                }
                double env;
                if (i < attackSamples) {
                    env = (double) i / (double) attackSamples;
                } else {
                    double progress = (double) (i - attackSamples) / (double) Math.max(1, durSamples - attackSamples);
                    env = Math.exp(-4.2 * progress);
                }
                // Warm bell/harp timbre: fundamental + gentle 2nd & 3rd harmonics
                double wave = Math.sin(omega * i)
                        + 0.18 * Math.sin(2.0 * omega * i)
                        + 0.05 * Math.sin(3.0 * omega * i);
                mix[idx] += wave * env * n.weight * masterGain;
            }
        }

        short[] pcm = new short[totalSamples];
        for (int i = 0; i < totalSamples; i++) {
            double s = Math.tanh(mix[i]); // soft clipping prevents harsh distortion
            int v = (int) Math.round(s * 32767.0);
            if (v > 32767) v = 32767;
            if (v < -32768) v = -32768;
            pcm[i] = (short) v;
        }
        return pcm;
    }

    private static final class Note {
        final double freqHz;
        final int startMs;
        final int durationMs;
        final double weight;

        Note(double freqHz, int startMs, int durationMs, double weight) {
            this.freqHz = freqHz;
            this.startMs = startMs;
            this.durationMs = durationMs;
            this.weight = weight;
        }
    }
}
