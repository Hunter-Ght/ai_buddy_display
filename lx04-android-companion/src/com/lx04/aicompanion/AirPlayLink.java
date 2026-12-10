package com.lx04.aicompanion;

import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.ServiceConnection;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.os.Bundle;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.Message;
import android.os.Messenger;
import android.os.RemoteException;
import android.util.Log;

/**
 * The AirPlay receiver runs in its own package, {@code com.lx04.airplay}: told 「退下」, XiaoAi
 * force-stops the app on screen (this one), and the music has to survive that. This link starts
 * it, mirrors what it plays into {@link AirPlay} and hands it the screen's remote commands. After
 * a force stop the companion comes back, links again and gets the current state at once.
 */
final class AirPlayLink {
    private static final String TAG = "LX04AirPlayLink";
    static final String PACKAGE = "com.lx04.airplay";
    private static final ComponentName SERVICE = new ComponentName(PACKAGE, PACKAGE + ".AirPlayService");

    // The receiver's protocol (AirPlayService.MSG_*).
    private static final int MSG_REGISTER = 1;
    private static final int MSG_COMMAND = 3;
    private static final int MSG_STATE = 4;

    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static Context app;
    private static Messenger service;
    private static boolean bound;

    private static final Messenger INCOMING = new Messenger(new Handler(Looper.getMainLooper()) {
        @Override
        public void handleMessage(Message m) {
            if (m.what == MSG_STATE) {
                onState(m.getData());
            }
        }
    });

    private AirPlayLink() {
    }

    static void start(Context context) {
        start(context, null);
    }

    /** Starts the receiver if it is installed (extras are settings for it) and follows it. */
    static void start(Context context, Bundle extras) {
        app = context.getApplicationContext();
        Intent i = new Intent().setComponent(SERVICE);
        // Its identity from when AirPlay lived here, taken over on its first start: the iPhone
        // keeps seeing the same speaker.
        SharedPreferences old = app.getSharedPreferences("airplay", Context.MODE_PRIVATE);
        if (old.contains("device_id")) {
            i.putExtra("device_id", old.getLong("device_id", 0L));
        }
        if (old.contains("name")) {
            i.putExtra("name", old.getString("name", null));
        }
        if (old.contains("airplay2")) {
            i.putExtra("airplay2", old.getBoolean("airplay2", true));
        }
        if (extras != null) {
            i.putExtras(extras);
        }
        try {
            app.startForegroundService(i);
        } catch (RuntimeException e) {
            Log.w(TAG, "AirPlay receiver not available: " + e);
        }
        bind();
    }

    private static void bind() {
        if (bound) {
            return;
        }
        try {
            bound = app.bindService(new Intent().setComponent(SERVICE), CONNECTION, Context.BIND_AUTO_CREATE);
        } catch (RuntimeException e) {
            bound = false;
        }
        if (!bound) {
            // Not installed yet (or installing): look again later.
            MAIN.postDelayed(new Runnable() {
                @Override
                public void run() {
                    bind();
                }
            }, 30000L);
        }
    }

    private static final ServiceConnection CONNECTION = new ServiceConnection() {
        @Override
        public void onServiceConnected(ComponentName name, IBinder binder) {
            service = new Messenger(binder);
            Message m = Message.obtain(null, MSG_REGISTER);
            m.replyTo = INCOMING;
            try {
                service.send(m);
            } catch (RemoteException e) {
                service = null;
                return;
            }
            AirPlay.setRemote(new AirPlay.Remote() {
                @Override
                public void command(String cmd) {
                    send(cmd);
                }
            });
            for (java.util.Map.Entry<String, Boolean> e : SETTINGS.entrySet()) {
                send(e.getKey() + (e.getValue() ? " on" : " off"));
            }
        }

        @Override
        public void onBindingDied(ComponentName name) {
            // The receiver was updated or reinstalled: this binding is dead for good.
            onServiceDisconnected(name);
            try {
                app.unbindService(this);
            } catch (RuntimeException ignored) {
            }
            bound = false;
            MAIN.postDelayed(new Runnable() {
                @Override
                public void run() {
                    start(app);
                }
            }, 2000L);
        }

        @Override
        public void onServiceDisconnected(ComponentName name) {
            // The receiver died; the binding brings it back and reconnects by itself.
            service = null;
            AirPlay.setRemote(null);
            AirPlay.NowPlaying n = AirPlay.now().copy();
            if (n.session) {
                n.session = false;
                n.playing = false;
                n.endedAt = android.os.SystemClock.elapsedRealtime();
                AirPlay.publish(n);
            }
        }
    };

    /** Receiver switches as last set by the Mac ("bt_always", "dlna"), sent again on every link. */
    private static final java.util.Map<String, Boolean> SETTINGS = new java.util.LinkedHashMap<>();

    /** Main thread. */
    static void setting(final String name, final boolean on) {
        MAIN.post(new Runnable() {
            @Override
            public void run() {
                Boolean was = SETTINGS.put(name, on);
                if (was == null || was != on) {
                    send(name + (on ? " on" : " off"));
                }
            }
        });
    }

    private static void send(String cmd) {
        Messenger s = service;
        if (s == null) {
            return;
        }
        Message m = Message.obtain(null, MSG_COMMAND);
        Bundle b = new Bundle();
        b.putString("cmd", cmd);
        m.setData(b);
        try {
            s.send(m);
        } catch (RemoteException e) {
            Log.w(TAG, "command lost: " + cmd);
        }
    }

    private static void onState(Bundle b) {
        b.setClassLoader(Bitmap.class.getClassLoader());
        AirPlay.NowPlaying prev = AirPlay.now();
        AirPlay.NowPlaying n = new AirPlay.NowPlaying();
        n.source = b.getString("source", "airplay");
        n.canSkip = b.getBoolean("canSkip", true);
        n.session = b.getBoolean("session");
        n.playing = b.getBoolean("playing");
        n.title = b.getString("title", "");
        n.artist = b.getString("artist", "");
        n.album = b.getString("album", "");
        n.artVersion = b.getInt("artVersion");
        n.artColor = b.getInt("artColor");
        // The art crosses over only when it changes.
        n.art = b.getBoolean("hasArt") ? (Bitmap) b.getParcelable("art")
                : prev.artVersion == n.artVersion ? prev.art : null;
        n.durationMs = b.getLong("durationMs");
        n.positionMs = b.getLong("positionMs");
        n.positionAt = b.getLong("positionAt");
        n.sender = b.getString("sender", "");
        n.airplay2 = b.getBoolean("airplay2");
        n.canControl = b.getBoolean("canControl");
        n.volume = b.getFloat("volume", 1f);
        n.endedAt = b.getLong("endedAt");
        AirPlay.publish(n);
    }
}
