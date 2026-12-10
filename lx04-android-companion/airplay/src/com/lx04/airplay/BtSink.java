package com.lx04.airplay;

import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothProfile;
import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.SharedPreferences;
import android.media.MediaMetadata;
import android.media.browse.MediaBrowser;
import android.media.session.MediaController;
import android.media.session.PlaybackState;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.util.Log;

import java.util.List;

/**
 * The speaker as a Bluetooth speaker for phones: pick it in the phone's control centre (OPPO's
 * 媒体输出 / iPhone's AirPlay-and-Bluetooth list) and any app plays here.
 *
 * <p>The ROM already does the receiving: Android's A2DP sink plays the audio and its AVRCP
 * controller exposes the phone's track and buttons as a media session
 * ({@code A2dpMediaBrowserService}). This class
 * <ul>
 * <li>keeps the speaker connectable: XiaoAi's launcher makes it invisible and unreachable
 *     (scan mode NONE) at boot and 15 minutes after its Bluetooth button was pressed, so a paired
 *     phone could not come back. Unless told otherwise ({@code bt_always} = false) it is put back
 *     to CONNECTABLE: paired phones connect any time, strangers don't see it. Pairing a new phone
 *     stays XiaoAi's: its Bluetooth button (or 「打开蓝牙」) makes it visible for 15 minutes;</li>
 * <li>follows the phone's playback into {@link AirPlay} (source {@link AirPlay#BLUETOOTH}), so the
 *     正在播放 screen shows it, and sends the screen's buttons back to the phone.</li>
 * </ul>
 */
final class BtSink {
    private static final String TAG = "LX04Bt";

    // Hidden in the SDK (BluetoothProfile / BluetoothA2dpSink).
    private static final int PROFILE_A2DP_SINK = 11;
    private static final String SINK_CONNECTION = "android.bluetooth.a2dp-sink.profile.action.CONNECTION_STATE_CHANGED";
    private static final String SINK_PLAYING = "android.bluetooth.a2dp-sink.profile.action.PLAYING_STATE_CHANGED";
    private static final int SINK_STATE_PLAYING = 10;
    private static final ComponentName BROWSER = new ComponentName("com.android.bluetooth",
            "com.android.bluetooth.a2dpsink.mbs.A2dpMediaBrowserService");

    /** A paused phone stays on screen this long, then the page goes away (it stays connected). */
    private static final long PAUSED_SESSION_MS = 5 * 60_000L;
    /** XiaoAi sets NONE, then sometimes again right after: settle before putting it back. */
    private static final long FIX_DELAY_MS = 1500L;

    private final Context context;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Handler worker;
    private final SharedPreferences prefs;
    private final BluetoothAdapter adapter = BluetoothAdapter.getDefaultAdapter();

    private BluetoothProfile sinkProxy;
    private MediaBrowser browser;
    private MediaController controller;

    // Main thread.
    private BluetoothDevice device;
    private boolean streaming;
    private int pbState = PlaybackState.STATE_NONE;
    private long lastPlayingAt;
    private boolean everPlayed;
    private final AirPlay.NowPlaying np = new AirPlay.NowPlaying();
    private long lastFixAt;
    private int fixFailures;
    private boolean started;

    BtSink(Context context, Handler worker, SharedPreferences prefs) {
        this.context = context.getApplicationContext();
        this.worker = worker;
        this.prefs = prefs;
        np.source = AirPlay.BLUETOOTH;
        np.canSkip = true;
    }

    /** Main thread. */
    void start() {
        if (adapter == null || started) {
            return;
        }
        started = true;
        IntentFilter f = new IntentFilter();
        f.addAction(BluetoothAdapter.ACTION_SCAN_MODE_CHANGED);
        f.addAction(BluetoothAdapter.ACTION_STATE_CHANGED);
        f.addAction(SINK_CONNECTION);
        f.addAction(SINK_PLAYING);
        f.addAction(BluetoothDevice.ACTION_NAME_CHANGED);
        context.registerReceiver(receiver, f);
        AirPlay.setRemote(AirPlay.BLUETOOTH, new AirPlay.Remote() {
            @Override
            public void command(final String cmd) {
                main.post(new Runnable() {
                    @Override
                    public void run() {
                        control(cmd);
                    }
                });
            }
        });
        try {
            adapter.getProfileProxy(context, proxyListener, PROFILE_A2DP_SINK);
        } catch (RuntimeException e) {
            Log.w(TAG, "no A2DP sink: " + e);
        }
        connectBrowser();
        main.postDelayed(tick, 5000L);
        checkScanMode();
    }

    /** Main thread. */
    void stop() {
        if (!started) {
            return;
        }
        started = false;
        main.removeCallbacksAndMessages(null);
        try {
            context.unregisterReceiver(receiver);
        } catch (IllegalArgumentException ignored) {
        }
        AirPlay.setRemote(AirPlay.BLUETOOTH, null);
        if (controller != null) {
            controller.unregisterCallback(controllerCallback);
            controller = null;
        }
        if (browser != null) {
            browser.disconnect();
            browser = null;
        }
        if (sinkProxy != null) {
            adapter.closeProfileProxy(PROFILE_A2DP_SINK, sinkProxy);
            sinkProxy = null;
        }
    }

    boolean keepConnectable() {
        return prefs.getBoolean("bt_always", true);
    }

    /** The Mac's switch: keep the speaker connectable for paired phones, or leave it to XiaoAi. */
    void setKeepConnectable(boolean on) {
        prefs.edit().putBoolean("bt_always", on).apply();
        main.post(new Runnable() {
            @Override
            public void run() {
                fixFailures = 0;
                checkScanMode();
            }
        });
    }

    // ---- connectable -------------------------------------------------------------------------

    private void checkScanMode() {
        main.removeCallbacks(fixScanMode);
        if (keepConnectable() && adapter.isEnabled()
                && adapter.getScanMode() == BluetoothAdapter.SCAN_MODE_NONE) {
            main.postDelayed(fixScanMode, FIX_DELAY_MS);
        }
    }

    private final Runnable fixScanMode = new Runnable() {
        @Override
        public void run() {
            if (!keepConnectable() || !adapter.isEnabled()
                    || adapter.getScanMode() != BluetoothAdapter.SCAN_MODE_NONE) {
                return;
            }
            long now = SystemClock.elapsedRealtime();
            // Something keeps undoing it (or root is gone): back off instead of fighting.
            long gap = fixFailures == 0 ? 0L : Math.min(10 * 60_000L, 15_000L << Math.min(5, fixFailures));
            if (now - lastFixAt < gap) {
                main.postDelayed(this, gap - (now - lastFixAt));
                return;
            }
            lastFixAt = now;
            worker.post(new Runnable() {
                @Override
                public void run() {
                    final boolean ok = setScanMode(BluetoothAdapter.SCAN_MODE_CONNECTABLE);
                    main.post(new Runnable() {
                        @Override
                        public void run() {
                            fixFailures = ok ? 0 : fixFailures + 1;
                            if (!ok) {
                                main.postDelayed(fixScanMode, 1000L);
                            }
                        }
                    });
                }
            });
        }
    };

    /** Worker thread (blocks ~1 s for app_process). */
    private boolean setScanMode(int mode) {
        String apk = context.getApplicationInfo().sourceDir;
        String out = RootShell.run("CLASSPATH=" + apk + " app_process /system/bin " + BtRoot.class.getName()
                + " scan " + mode + " 2>&1", 20000);
        boolean ok = out != null && out.contains("scan true");
        Log.i(TAG, "scan mode -> " + mode + ": " + (out == null ? "no root shell" : out.trim()));
        return ok;
    }

    // ---- the phone ---------------------------------------------------------------------------

    private final BroadcastReceiver receiver = new BroadcastReceiver() {
        @Override
        public void onReceive(Context c, Intent i) {
            String a = i.getAction();
            if (a == null) {
                return;
            }
            switch (a) {
                case BluetoothAdapter.ACTION_SCAN_MODE_CHANGED:
                case BluetoothAdapter.ACTION_STATE_CHANGED:
                    checkScanMode();
                    break;
                case SINK_CONNECTION: {
                    BluetoothDevice d = i.getParcelableExtra(BluetoothDevice.EXTRA_DEVICE);
                    int st = i.getIntExtra(BluetoothProfile.EXTRA_STATE, -1);
                    if (st == BluetoothProfile.STATE_CONNECTED) {
                        onConnected(d);
                    } else if (st == BluetoothProfile.STATE_DISCONNECTED && d != null && d.equals(device)) {
                        onDisconnected();
                    }
                    break;
                }
                case SINK_PLAYING: {
                    BluetoothDevice d = i.getParcelableExtra(BluetoothDevice.EXTRA_DEVICE);
                    if (d != null && device == null) {
                        onConnected(d);
                    }
                    streaming = i.getIntExtra(BluetoothProfile.EXTRA_STATE, -1) == SINK_STATE_PLAYING;
                    Log.i(TAG, "streaming " + streaming);
                    refresh();
                    break;
                }
                case BluetoothDevice.ACTION_NAME_CHANGED: {
                    BluetoothDevice d = i.getParcelableExtra(BluetoothDevice.EXTRA_DEVICE);
                    if (d != null && d.equals(device)) {
                        refresh();
                    }
                    break;
                }
                default:
                    break;
            }
        }
    };

    private final BluetoothProfile.ServiceListener proxyListener = new BluetoothProfile.ServiceListener() {
        @Override
        public void onServiceConnected(int profile, BluetoothProfile proxy) {
            sinkProxy = proxy;
            List<BluetoothDevice> ds = proxy.getConnectedDevices();
            if (ds != null && !ds.isEmpty()) {
                onConnected(ds.get(0));
                streaming = isPlaying(proxy, ds.get(0));
                refresh();
            }
        }

        @Override
        public void onServiceDisconnected(int profile) {
            sinkProxy = null;
        }
    };

    private static boolean isPlaying(BluetoothProfile proxy, BluetoothDevice d) {
        try {
            Object r = proxy.getClass().getMethod("isA2dpPlaying", BluetoothDevice.class).invoke(proxy, d);
            return Boolean.TRUE.equals(r);
        } catch (ReflectiveOperationException | RuntimeException e) {
            return false;
        }
    }

    private void onConnected(BluetoothDevice d) {
        if (d == null || d.equals(device)) {
            return;
        }
        Log.i(TAG, "phone connected: " + d.getName());
        device = d;
        everPlayed = false;
        lastPlayingAt = 0L;
        np.endedAt = 0L;
        connectBrowser();
        refresh();
    }

    private void onDisconnected() {
        Log.i(TAG, "phone disconnected");
        device = null;
        streaming = false;
        pbState = PlaybackState.STATE_NONE;
        refresh();
    }

    private void connectBrowser() {
        if (browser != null) {
            if (browser.isConnected() && controller == null) {
                adoptSession();
            }
            return;
        }
        try {
            browser = new MediaBrowser(context, BROWSER, browserCallback, null);
            browser.connect();
        } catch (RuntimeException e) {
            Log.w(TAG, "no Bluetooth media session: " + e);
            browser = null;
        }
    }

    private final MediaBrowser.ConnectionCallback browserCallback = new MediaBrowser.ConnectionCallback() {
        @Override
        public void onConnected() {
            adoptSession();
        }

        @Override
        public void onConnectionSuspended() {
            dropSession();
            browser = null;
            main.postDelayed(new Runnable() {
                @Override
                public void run() {
                    connectBrowser();
                }
            }, 5000L);
        }

        @Override
        public void onConnectionFailed() {
            Log.w(TAG, "Bluetooth media session refused");
            browser = null;
            main.postDelayed(new Runnable() {
                @Override
                public void run() {
                    connectBrowser();
                }
            }, 30000L);
        }
    };

    private void adoptSession() {
        dropSession();
        try {
            controller = new MediaController(context, browser.getSessionToken());
        } catch (RuntimeException e) {
            Log.w(TAG, "media session: " + e);
            return;
        }
        controller.registerCallback(controllerCallback, main);
        readMetadata(controller.getMetadata());
        PlaybackState ps = controller.getPlaybackState();
        readPlayback(ps);
        refresh();
    }

    private void dropSession() {
        if (controller != null) {
            controller.unregisterCallback(controllerCallback);
            controller = null;
        }
    }

    private final MediaController.Callback controllerCallback = new MediaController.Callback() {
        @Override
        public void onMetadataChanged(MediaMetadata m) {
            readMetadata(m);
            refresh();
        }

        @Override
        public void onPlaybackStateChanged(PlaybackState s) {
            readPlayback(s);
            refresh();
        }

        @Override
        public void onSessionDestroyed() {
            dropSession();
        }
    };

    private void readMetadata(MediaMetadata m) {
        String title = "", artist = "", album = "";
        long dur = 0L;
        if (m != null) {
            title = str(m.getString(MediaMetadata.METADATA_KEY_TITLE));
            artist = str(m.getString(MediaMetadata.METADATA_KEY_ARTIST));
            album = str(m.getString(MediaMetadata.METADATA_KEY_ALBUM));
            dur = Math.max(0L, m.getLong(MediaMetadata.METADATA_KEY_DURATION));
        }
        if (!title.equals(np.title)) {
            np.artVersion++; // no cover over Bluetooth: the sleeve shows the title's first character
        }
        np.title = title;
        np.artist = artist;
        np.album = album;
        np.durationMs = dur;
    }

    private void readPlayback(PlaybackState s) {
        if (s == null) {
            pbState = PlaybackState.STATE_NONE;
            return;
        }
        pbState = s.getState();
        if (s.getPosition() >= 0L) {
            np.positionMs = s.getPosition();
            np.positionAt = s.getLastPositionUpdateTime() > 0L ? s.getLastPositionUpdateTime()
                    : SystemClock.elapsedRealtime();
        }
    }

    private static String str(String s) {
        return s == null ? "" : s.trim();
    }

    private void control(String cmd) {
        MediaController c = controller;
        if (c == null) {
            return;
        }
        MediaController.TransportControls t = c.getTransportControls();
        switch (cmd) {
            case "play":
                t.play();
                break;
            case "pause":
                t.pause();
                break;
            case "playpause":
                if (np.playing) {
                    t.pause();
                } else {
                    t.play();
                }
                break;
            case "next":
                t.skipToNext();
                break;
            case "previous":
                t.skipToPrevious();
                break;
            default:
                break;
        }
    }

    /** Recomputes the state from what is known and publishes it. Main thread. */
    private void refresh() {
        boolean connected = device != null;
        // The audio stream is the truth about sound; the phone's own state wins when it says paused
        // (some phones keep the stream open for a few seconds after pausing).
        boolean paused = pbState == PlaybackState.STATE_PAUSED || pbState == PlaybackState.STATE_STOPPED;
        boolean playing = connected && streaming && !paused;
        long now = SystemClock.elapsedRealtime();
        if (playing) {
            everPlayed = true;
            lastPlayingAt = now;
        }
        boolean session = connected && everPlayed && (playing || now - lastPlayingAt < PAUSED_SESSION_MS);
        if (np.session && !session) {
            np.endedAt = now;
        } else if (session) {
            np.endedAt = 0L;
        }
        if (np.playing != playing && np.positionAt != 0L && pbState == PlaybackState.STATE_NONE) {
            // No position from the phone: count from here.
            np.positionMs = np.positionNow();
            np.positionAt = now;
        }
        np.session = session;
        np.playing = playing;
        np.canControl = controller != null && connected;
        String name = connected ? device.getName() : null;
        np.sender = name == null ? (connected ? "手机" : np.sender) : name;
        AirPlay.update(AirPlay.BLUETOOTH, np.copy());
    }

    private final Runnable tick = new Runnable() {
        @Override
        public void run() {
            if (np.session && !np.playing) {
                refresh(); // the paused page times out
            }
            main.postDelayed(this, 5000L);
        }
    };
}
