package com.lx04.aicompanion;

import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioManager;
import android.media.MediaPlayer;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;

import java.io.File;

/**
 * Offline Gift Unboxing Audio Player for Xiaomi XiaoAi LX04 (Android 8.1, API 27).
 *
 * Features:
 * - Delayed start (default 800ms) so screen illuminates cleanly before sound awakens
 * - Hardware STREAM_MUSIC volume calibration (prevents muted or overly loud surprise)
 * - Soft 240ms player-level gain ramp to avoid audio HAL clicks/pops
 * - Smooth 600ms fade-out on unboxing or manual mute
 * - Strict one-shot lifecycle with immediate MediaPlayer release on completion
 */
public final class GiftAudioPlayer {
    private static final String TAG = "LX04GiftAudio";

    public interface StateListener {
        void onAudioPlayingChanged(boolean playing);
    }

    private final Context appContext;
    private final Handler mainHandler = new Handler(Looper.getMainLooper());

    private MediaPlayer player;
    private StateListener stateListener;
    private Runnable pendingStartTask;
    private Runnable activeFadeTask;
    private boolean playingOrPending = false;
    private boolean released = false;
    private int generation = 0;

    public GiftAudioPlayer(Context context) {
        this.appContext = context.getApplicationContext();
    }

    public boolean isPlayingOrPending() {
        return playingOrPending;
    }

    public void playDelayed(final File audioFile, final int volumePercent, final long delayMs,
                            final StateListener listener) {
        if (released) {
            return;
        }
        stopImmediately();
        if (audioFile == null || !audioFile.exists() || audioFile.length() <= 0 || volumePercent <= 0) {
            notifyState(listener, false);
            return;
        }

        stateListener = listener;
        playingOrPending = true;
        final int myGen = ++generation;
        notifyState(listener, true);

        pendingStartTask = new Runnable() {
            @Override
            public void run() {
                pendingStartTask = null;
                if (released || myGen != generation) {
                    return;
                }
                startPlaybackInternal(audioFile, volumePercent, myGen);
            }
        };
        if (delayMs > 0L) {
            mainHandler.postDelayed(pendingStartTask, delayMs);
        } else {
            mainHandler.post(pendingStartTask);
        }
    }

    public void fadeOutAndStop(final long fadeMs) {
        cancelPendingAndFade();
        final MediaPlayer mp = player;
        if (mp == null) {
            if (playingOrPending) {
                playingOrPending = false;
                notifyState(stateListener, false);
            }
            return;
        }

        final int myGen = ++generation;
        final long duration = Math.max(120L, fadeMs);
        final int steps = Math.max(4, (int) (duration / 30L));
        final long stepDelay = duration / steps;

        final Runnable[] stepRunner = new Runnable[1];
        final int[] idx = {0};
        stepRunner[0] = new Runnable() {
            @Override
            public void run() {
                if (myGen != generation || player != mp) {
                    return;
                }
                idx[0]++;
                float frac = 1f - ((float) idx[0] / (float) steps);
                if (frac <= 0.01f) {
                    activeFadeTask = null;
                    releasePlayerInternal(mp);
                    playingOrPending = false;
                    notifyState(stateListener, false);
                    return;
                }
                float gain = frac * frac;
                try {
                    mp.setVolume(gain, gain);
                } catch (Exception ignored) {
                }
                activeFadeTask = stepRunner[0];
                mainHandler.postDelayed(stepRunner[0], stepDelay);
            }
        };
        activeFadeTask = stepRunner[0];
        mainHandler.post(stepRunner[0]);
    }

    public void stopImmediately() {
        generation++;
        cancelPendingAndFade();
        MediaPlayer mp = player;
        player = null;
        releasePlayerInternal(mp);
        if (playingOrPending) {
            playingOrPending = false;
            notifyState(stateListener, false);
        }
    }

    public void release() {
        released = true;
        stopImmediately();
        stateListener = null;
    }

    private void startPlaybackInternal(final File audioFile, final int volumePercent, final int myGen) {
        calibrateHardwareVolume(volumePercent);

        MediaPlayer mp = new MediaPlayer();
        try {
            mp.setAudioAttributes(new AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                    .build());
            mp.setDataSource(audioFile.getAbsolutePath());
            mp.setLooping(false);
            mp.setVolume(0.05f, 0.05f);
            mp.setOnCompletionListener(new MediaPlayer.OnCompletionListener() {
                @Override
                public void onCompletion(MediaPlayer completed) {
                    if (myGen != generation) {
                        releasePlayerInternal(completed);
                        return;
                    }
                    if (player == completed) {
                        player = null;
                    }
                    releasePlayerInternal(completed);
                    playingOrPending = false;
                    notifyState(stateListener, false);
                }
            });
            mp.setOnErrorListener(new MediaPlayer.OnErrorListener() {
                @Override
                public boolean onError(MediaPlayer broken, int what, int extra) {
                    Log.w(TAG, "MediaPlayer error what=" + what + " extra=" + extra);
                    if (player == broken) {
                        player = null;
                    }
                    releasePlayerInternal(broken);
                    playingOrPending = false;
                    notifyState(stateListener, false);
                    return true;
                }
            });
            mp.prepare();
            if (released || myGen != generation) {
                releasePlayerInternal(mp);
                return;
            }
            player = mp;
            mp.start();
            rampInPlayerGain(mp, myGen);
        } catch (Exception e) {
            Log.w(TAG, "Failed playing gift audio: " + e.getMessage());
            releasePlayerInternal(mp);
            if (player == mp) {
                player = null;
            }
            playingOrPending = false;
            notifyState(stateListener, false);
        }
    }

    private void rampInPlayerGain(final MediaPlayer mp, final int myGen) {
        final int steps = 8;
        final long stepMs = 30L;
        final int[] idx = {0};
        final Runnable[] runner = new Runnable[1];
        runner[0] = new Runnable() {
            @Override
            public void run() {
                if (released || myGen != generation || player != mp) {
                    return;
                }
                idx[0]++;
                float frac = Math.min(1f, (float) idx[0] / (float) steps);
                float gain = 0.05f + 0.95f * (frac * frac);
                try {
                    mp.setVolume(gain, gain);
                } catch (Exception ignored) {
                }
                if (idx[0] < steps) {
                    activeFadeTask = runner[0];
                    mainHandler.postDelayed(runner[0], stepMs);
                } else {
                    activeFadeTask = null;
                }
            }
        };
        activeFadeTask = runner[0];
        mainHandler.postDelayed(runner[0], stepMs);
    }

    private void calibrateHardwareVolume(int volumePercent) {
        try {
            AudioManager am = (AudioManager) appContext.getSystemService(Context.AUDIO_SERVICE);
            if (am == null) {
                return;
            }
            int max = am.getStreamMaxVolume(AudioManager.STREAM_MUSIC);
            if (max <= 0) {
                return;
            }
            int clamped = Math.max(5, Math.min(100, volumePercent));
            int target = Math.max(1, Math.min(max, Math.round(max * (clamped / 100f))));
            am.setStreamVolume(AudioManager.STREAM_MUSIC, target, 0);
        } catch (Exception e) {
            Log.d(TAG, "Volume calibration skipped: " + e.getMessage());
        }
    }

    private void cancelPendingAndFade() {
        if (pendingStartTask != null) {
            mainHandler.removeCallbacks(pendingStartTask);
            pendingStartTask = null;
        }
        if (activeFadeTask != null) {
            mainHandler.removeCallbacks(activeFadeTask);
            activeFadeTask = null;
        }
    }

    private void releasePlayerInternal(MediaPlayer mp) {
        if (mp == null) {
            return;
        }
        try {
            if (mp.isPlaying()) {
                mp.stop();
            }
        } catch (Exception ignored) {
        }
        try {
            mp.reset();
        } catch (Exception ignored) {
        }
        try {
            mp.release();
        } catch (Exception ignored) {
        }
    }

    private void notifyState(final StateListener listener, final boolean playing) {
        if (listener == null) {
            return;
        }
        if (Looper.myLooper() == Looper.getMainLooper()) {
            listener.onAudioPlayingChanged(playing);
        } else {
            mainHandler.post(new Runnable() {
                @Override
                public void run() {
                    listener.onAudioPlayingChanged(playing);
                }
            });
        }
    }
}
