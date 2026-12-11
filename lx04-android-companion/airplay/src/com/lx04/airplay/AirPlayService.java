package com.lx04.airplay;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.IBinder;
import android.os.Process;
import android.os.SystemClock;
import android.provider.Settings;
import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;
import android.text.TextUtils;
import android.util.Base64;
import android.util.Log;

import java.io.BufferedReader;
import java.io.File;
import java.io.FileDescriptor;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * AirPlay receiver: the speaker shows up in the AirPlay list of iPhones and Macs.
 *
 * Shairport Sync (built static for armv7, packed as libshairport.so) runs as a child process:
 * <ul>
 * <li>stdout: the decoded, already volume-scaled 44.1 kHz stereo PCM, played here through an
 *     AudioTrack (so audio focus works with XiaoAi);</li>
 * <li>metadata FIFO: track info, cover art, play state, and the mDNS services to advertise,
 *     which {@link AirPlayMdns} publishes with Android's own responder;</li>
 * <li>stdin: remote-control commands for AirPlay 2 senders (classic senders go over DACP).</li>
 * </ul>
 * AirPlay 2 also needs NQPTP (libnqptp.so) running as root for its clock; it is started through
 * {@link RootShell} and, when that is not possible, the receiver stays classic AirPlay.
 */
public final class AirPlayService extends Service implements AudioManager.OnAudioFocusChangeListener {
    static final String TAG = "LX04AirPlay";
    private static final String PREFS = "airplay";
    private static final int NOTIFICATION_ID = 7000;
    /** Output rate: the speaker's mixer runs at 48 kHz, so nothing is resampled twice. */
    private static final int RATE = AirPlayOutput.RATE;
    /** AirPlay's RTP clock (progress metadata). */
    private static final int RTP_RATE = 44100;
    /** Bytes per read: 960 stereo 16-bit frames, 20 ms. */
    private static final int CHUNK = 3840;
    /** A session whose sound stopped this long ago counts as paused. */
    private static final long SILENT_PAUSED_MS = 1500L;
    /** Release the speaker this long after the last sound. */
    private static final long RELEASE_AFTER_MS = 15000L;

    private HandlerThread workerThread;
    private WifiGuard wifiGuard;
    private Handler worker;
    private volatile boolean stopping;
    private java.lang.Process engine;
    private OutputStream engineIn;
    private int restartDelayMs = 1000;
    private File workDir;
    private File fifo;
    private FileDescriptor fifoFd;
    private AirPlayMdns mdns;
    /** The speaker as a Bluetooth speaker for phones (keeps it connectable, shows what plays). */
    private BtSink bt;
    /** The speaker in the 投放 (DLNA) lists of music apps. */
    private DlnaRenderer dlna;

    private AudioManager audioManager;
    private AudioFocusRequest focusRequest;
    private boolean hasFocus;
    private boolean pausedForFocus;
    private final AirPlayOutput output = new AirPlayOutput(TAG);
    private volatile long lastSoundAt;
    private volatile long lastDataAt;
    private WifiManager.WifiLock wifiLock;

    /** Guarded by {@code this}: the snapshot under construction. */
    private final AirPlay.NowPlaying np = new AirPlay.NowPlaying();
    private String dacpId = "";
    private String activeRemote = "";
    private String clientIp = "";

    // ---- the companion app (another package: XiaoAi force-stops whatever app is on screen
    // when told 「退下」, and the music must not go with it) --------------------------------

    /** Client → service: register {@code replyTo} for state. */
    static final int MSG_REGISTER = 1;
    static final int MSG_UNREGISTER = 2;
    /** Client → service: {@code data.cmd} for the sender ("next", "pause", ...). */
    static final int MSG_COMMAND = 3;
    /** Service → client: the now-playing state ({@link #toBundle}). */
    static final int MSG_STATE = 4;

    /** Main thread only. */
    private final java.util.ArrayList<android.os.Messenger> clients = new java.util.ArrayList<>();
    /** The art version each client already holds (art crosses only when it changes). */
    private final java.util.ArrayList<Integer> clientArt = new java.util.ArrayList<>();

    private final android.os.Messenger messenger = new android.os.Messenger(
            new Handler(android.os.Looper.getMainLooper()) {
                @Override
                public void handleMessage(android.os.Message m) {
                    switch (m.what) {
                        case MSG_REGISTER:
                            if (m.replyTo != null && !clients.contains(m.replyTo)) {
                                clients.add(m.replyTo);
                                clientArt.add(-1);
                                sendState(clients.size() - 1, AirPlay.now());
                                watchCompanion(m.replyTo);
                            }
                            break;
                        case MSG_UNREGISTER: {
                            int i = clients.indexOf(m.replyTo);
                            if (i >= 0) {
                                clients.remove(i);
                                clientArt.remove(i);
                            }
                            break;
                        }
                        case MSG_COMMAND: {
                            String cmd = m.getData().getString("cmd");
                            if (cmd != null && !setting(cmd)) {
                                AirPlay.command(cmd);
                            }
                            break;
                        }
                        default:
                            super.handleMessage(m);
                    }
                }
            });

    private final AirPlay.Listener forward = new AirPlay.Listener() {
        @Override
        public void onNowPlaying(AirPlay.NowPlaying np) {
            for (int i = clients.size() - 1; i >= 0; i--) {
                sendState(i, np);
            }
        }
    };

    // ---- bringing the companion back -------------------------------------------------------

    private static final android.content.ComponentName COMPANION = new android.content.ComponentName(
            "com.lx04.aicompanion", "com.lx04.aicompanion.MainActivity");
    private final java.util.ArrayDeque<Long> relaunches = new java.util.ArrayDeque<>();
    /** This time round, the companion was started from here. Main thread. */
    private boolean broughtBack;

    /**
     * 「退下」 force-stops the companion and XiaoAi goes to its own home or lock screen: the speaker
     * screen is the companion, so put it back (twice, in case XiaoAi's screen lands after ours).
     */
    private void watchCompanion(final android.os.Messenger client) {
        try {
            client.getBinder().linkToDeath(new IBinder.DeathRecipient() {
                @Override
                public void binderDied() {
                    Handler main = new Handler(android.os.Looper.getMainLooper());
                    main.post(new Runnable() {
                        @Override
                        public void run() {
                            int i = clients.indexOf(client);
                            if (i >= 0) {
                                clients.remove(i);
                                clientArt.remove(i);
                            }
                            broughtBack = false;
                        }
                    });
                    main.postDelayed(relaunchCompanion, 2500L);
                    main.postDelayed(relaunchCompanion, 7000L);
                }
            }, 0);
        } catch (android.os.RemoteException e) {
            // already gone
        }
    }

    private final Runnable relaunchCompanion = new Runnable() {
        @Override
        public void run() {
            if (stopping || (!clients.isEmpty() && !broughtBack)) {
                return; // it came back by itself (the second call re-fronts one we started)
            }
            if (xiaomiSetupOnScreen()) {
                return; // the owner is signing in to Xiaomi (登录小米账号): leave its setup alone
            }
            long now = SystemClock.elapsedRealtime();
            while (!relaunches.isEmpty() && now - relaunches.peekFirst() > 60000L) {
                relaunches.pollFirst();
            }
            if (relaunches.size() >= 4) {
                return; // it keeps dying: leave it
            }
            relaunches.addLast(now);
            broughtBack = true;
            try {
                startActivity(new Intent().setComponent(COMPANION)
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                Log.i(TAG, "companion stopped: brought it back");
            } catch (RuntimeException e) {
                Log.w(TAG, "could not bring the companion back: " + e);
            }
        }
    };

    /**
     * Xiaomi's first-boot setup is running: it marks itself done with secure "initialized" = 1
     * and then turns its home screen off (same test as the companion's XiaomiSetup).
     */
    private boolean xiaomiSetupOnScreen() {
        if (android.provider.Settings.Secure.getInt(getContentResolver(), "initialized", 0) == 1) {
            return false;
        }
        try {
            return getPackageManager().getComponentEnabledSetting(new android.content.ComponentName(
                    "com.xiaomi.mico.provision", "com.xiaomi.mico.provision.DefaultActivity"))
                    != android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DISABLED;
        } catch (RuntimeException e) {
            return false;
        }
    }

    private void sendState(int i, AirPlay.NowPlaying np) {
        boolean withArt = clientArt.get(i) != np.artVersion;
        android.os.Message m = android.os.Message.obtain(null, MSG_STATE);
        m.setData(toBundle(np, withArt));
        try {
            clients.get(i).send(m);
            if (withArt) {
                clientArt.set(i, np.artVersion);
            }
        } catch (android.os.RemoteException e) {
            clients.remove(i); // the companion died (or was force-stopped): it registers again
            clientArt.remove(i);
        }
    }

    static android.os.Bundle toBundle(AirPlay.NowPlaying n, boolean withArt) {
        android.os.Bundle b = new android.os.Bundle();
        b.putString("source", n.source);
        b.putBoolean("canSkip", n.canSkip);
        b.putBoolean("session", n.session);
        b.putBoolean("playing", n.playing);
        b.putString("title", n.title);
        b.putString("artist", n.artist);
        b.putString("album", n.album);
        b.putInt("artVersion", n.artVersion);
        b.putInt("artColor", n.artColor);
        b.putBoolean("hasArt", withArt);
        if (withArt) {
            b.putParcelable("art", n.art);
        }
        b.putLong("durationMs", n.durationMs);
        b.putLong("positionMs", n.positionMs);
        b.putLong("positionAt", n.positionAt); // elapsedRealtime: the same clock in every process
        b.putString("sender", n.sender);
        b.putBoolean("airplay2", n.airplay2);
        b.putBoolean("canControl", n.canControl);
        b.putFloat("volume", n.volume);
        b.putLong("endedAt", n.endedAt);
        return b;
    }

    @Override
    public IBinder onBind(Intent intent) {
        return messenger.getBinder();
    }

    @Override
    public void onCreate() {
        super.onCreate();
        startForeground(NOTIFICATION_ID, buildNotification());
        audioManager = (AudioManager) getSystemService(AUDIO_SERVICE);
        WifiManager wm = (WifiManager) getApplicationContext().getSystemService(WIFI_SERVICE);
        if (wm != null) {
            wifiLock = wm.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "lx04:airplay");
            wifiLock.setReferenceCounted(false);
        }
        workDir = new File(getFilesDir(), "airplay");
        mdns = new AirPlayMdns(this);
        workerThread = new HandlerThread("airplay");
        workerThread.start();
        worker = new Handler(workerThread.getLooper());
        AirPlay.setRemote(AirPlay.AIRPLAY, new AirPlay.Remote() {
            @Override
            public void command(final String cmd) {
                worker.post(new Runnable() {
                    @Override
                    public void run() {
                        sendCommand(cmd);
                    }
                });
            }
        });
        AirPlay.addListener(forward);
        SharedPreferences prefs = getSharedPreferences(PREFS, MODE_PRIVATE);
        bt = new BtSink(this, worker, prefs);
        bt.start();
        // Phones find the speaker over Wi-Fi only: keep it from getting stuck off the network.
        wifiGuard = new WifiGuard(this);
        wifiGuard.start();
        if (prefs.getBoolean("dlna", true)) {
            startDlna();
        }
        worker.post(startEngine);
        worker.postDelayed(tick, 500L);
        registerReceiver(volumeReceiver, new android.content.IntentFilter("android.media.VOLUME_CHANGED_ACTION"));
    }

    private void startDlna() {
        if (dlna != null) {
            return;
        }
        SharedPreferences p = getSharedPreferences(PREFS, MODE_PRIVATE);
        String udn = p.getString("dlna_udn", null);
        if (udn == null) {
            udn = "uuid:" + java.util.UUID.randomUUID();
            p.edit().putString("dlna_udn", udn).apply();
        }
        dlna = new DlnaRenderer(this, serviceName(), udn);
        dlna.start();
    }

    /**
     * Switches the companion (or `am startservice --es setting ...`) can flip:
     * "bt_always on|off" (keep the speaker connectable for paired phones), "dlna on|off".
     * Returns false for anything else (a playback command).
     */
    private boolean setting(String cmd) {
        String[] p = cmd.trim().split("\\s+");
        if (p.length != 2 || !(p[1].equals("on") || p[1].equals("off"))) {
            return false;
        }
        boolean on = p[1].equals("on");
        switch (p[0]) {
            case "bt_always":
                bt.setKeepConnectable(on);
                return true;
            case "dlna":
                getSharedPreferences(PREFS, MODE_PRIVATE).edit().putBoolean("dlna", on).apply();
                if (on) {
                    startDlna();
                } else if (dlna != null) {
                    dlna.stop();
                    dlna = null;
                }
                return true;
            default:
                return false;
        }
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent != null) {
            adopt(intent);
        }
        return START_STICKY;
    }

    /**
     * Settings handed over by the companion: on first start the identity AirPlay had when it
     * lived in the companion (so the iPhone sees the same speaker, pairings and name), and the
     * debug log verbosity (`--ei airplay_log N` on the companion), which restarts the engine.
     */
    private void adopt(Intent intent) {
        SharedPreferences p = getSharedPreferences(PREFS, MODE_PRIVATE);
        SharedPreferences.Editor e = p.edit();
        if (!p.contains("device_id") && intent.getLongExtra("device_id", 0L) != 0L) {
            e.putLong("device_id", intent.getLongExtra("device_id", 0L));
        }
        if (!p.contains("name") && intent.hasExtra("name")) {
            e.putString("name", intent.getStringExtra("name"));
        }
        if (!p.contains("airplay2") && intent.hasExtra("airplay2")) {
            e.putBoolean("airplay2", intent.getBooleanExtra("airplay2", true));
        }
        boolean restart = false;
        if (intent.hasExtra("setting")) {
            final String cmd = intent.getStringExtra("setting");
            new Handler(android.os.Looper.getMainLooper()).post(new Runnable() {
                @Override
                public void run() {
                    setting(cmd);
                }
            });
        }
        if (intent.hasExtra("log_verbosity")) {
            int v = intent.getIntExtra("log_verbosity", 0);
            restart = v != p.getInt("log_verbosity", 0);
            e.putInt("log_verbosity", v);
        }
        e.commit();
        if (restart) {
            worker.post(new Runnable() {
                @Override
                public void run() {
                    killEngine();
                    scheduleRestart();
                }
            });
        }
    }

    @Override
    public void onDestroy() {
        stopping = true;
        AirPlay.removeListener(forward);
        AirPlay.setRemote(AirPlay.AIRPLAY, null);
        bt.stop();
        if (wifiGuard != null) {
            wifiGuard.stop();
        }
        if (dlna != null) {
            dlna.stop();
            dlna = null;
        }
        try {
            unregisterReceiver(volumeReceiver);
        } catch (IllegalArgumentException ignored) {
        }
        worker.removeCallbacksAndMessages(null);
        worker.post(new Runnable() {
            @Override
            public void run() {
                killEngine();
                releaseTrack();
                mdns.unregisterAll();
                workerThread.quitSafely();
            }
        });
        super.onDestroy();
    }

    private Notification buildNotification() {
        Notification.Builder b;
        if (Build.VERSION.SDK_INT >= 26) {
            NotificationManager nm = (NotificationManager) getSystemService(NOTIFICATION_SERVICE);
            NotificationChannel ch = new NotificationChannel("airplay", "AirPlay", NotificationManager.IMPORTANCE_MIN);
            nm.createNotificationChannel(ch);
            b = new Notification.Builder(this, "airplay");
        } else {
            b = new Notification.Builder(this);
        }
        return b.setSmallIcon(android.R.drawable.ic_media_play)
                .setContentTitle("AirPlay / 蓝牙 / 投放 接收已开启")
                .setOngoing(true)
                .build();
    }

    // ---- engine ---------------------------------------------------------------------------

    private String serviceName() {
        SharedPreferences p = getSharedPreferences(PREFS, MODE_PRIVATE);
        String name = p.getString("name", null);
        if (TextUtils.isEmpty(name)) {
            name = Settings.Global.getString(getContentResolver(), "device_name");
        }
        if (TextUtils.isEmpty(name) || name.startsWith("LX04") || name.equals(Build.MODEL)) {
            name = "小爱音箱";
        }
        return name.replace("\"", "").replace("\\", "");
    }

    /** 48-bit AirPlay device id, random once per install, kept (pairings and names stick to it). */
    private long deviceId() {
        SharedPreferences p = getSharedPreferences(PREFS, MODE_PRIVATE);
        long id = p.getLong("device_id", 0L);
        if (id == 0L) {
            byte[] b = new byte[6];
            new SecureRandom().nextBytes(b);
            b[0] = (byte) ((b[0] & 0xFE) | 0x02); // locally administered, unicast
            for (byte x : b) {
                id = (id << 8) | (x & 0xFF);
            }
            p.edit().putLong("device_id", id).apply();
        }
        return id;
    }

    private final Runnable startEngine = new Runnable() {
        @Override
        public void run() {
            if (stopping) {
                return;
            }
            try {
                launch();
                restartDelayMs = 1000;
            } catch (Exception e) {
                Log.e(TAG, "AirPlay engine failed to start", e);
                scheduleRestart();
            }
        }
    };

    private void scheduleRestart() {
        if (stopping) {
            return;
        }
        worker.removeCallbacks(startEngine);
        worker.postDelayed(startEngine, restartDelayMs);
        restartDelayMs = Math.min(30000, restartDelayMs * 2);
    }

    private void launch() throws IOException, ErrnoException {
        String libDir = getApplicationInfo().nativeLibraryDir;
        File bin = new File(libDir, "libshairport.so");
        if (!bin.canExecute()) {
            throw new IOException("missing " + bin);
        }
        File clockDir = new File(workDir, "clock");
        if (!clockDir.isDirectory() && !clockDir.mkdirs()) {
            throw new IOException("cannot create " + clockDir);
        }
        // NQPTP runs as root; Shairport only reads the clock file it writes here.
        Os.chmod(workDir.getAbsolutePath(), 0711);
        Os.chmod(clockDir.getAbsolutePath(), 0711);
        boolean clock = startClock(new File(libDir, "libnqptp.so"), clockDir);

        openFifo();
        File conf = new File(workDir, "shairport.conf");
        writeConfig(conf, clock);

        ProcessBuilder pb = new ProcessBuilder(bin.getAbsolutePath(), "-c", conf.getAbsolutePath());
        pb.directory(workDir);
        pb.environment().put("NQPTP_SHM_DIR", clockDir.getAbsolutePath());
        mdns.unregisterAll();
        final java.lang.Process p = pb.start();
        engine = p;
        engineIn = p.getOutputStream();
        Log.i(TAG, "AirPlay engine started" + (clock ? " (AirPlay 2 clock running)" : " (classic only)"));
        startThread("airplay-audio", new Runnable() {
            @Override
            public void run() {
                Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO);
                pumpAudio(p.getInputStream());
            }
        });
        startThread("airplay-log", new Runnable() {
            @Override
            public void run() {
                pumpLog(p.getErrorStream());
            }
        });
        startThread("airplay-wait", new Runnable() {
            @Override
            public void run() {
                int code = -1;
                try {
                    code = p.waitFor();
                } catch (InterruptedException ignored) {
                }
                Log.w(TAG, "AirPlay engine exited (" + code + ")");
                worker.post(new Runnable() {
                    @Override
                    public void run() {
                        if (engine == p) {
                            engine = null;
                            engineIn = null;
                            mdns.unregisterAll();
                            endSession();
                            scheduleRestart();
                        }
                    }
                });
            }
        });
    }

    private void killEngine() {
        java.lang.Process p = engine;
        engine = null;
        engineIn = null;
        if (p != null) {
            p.destroyForcibly(); // SIGKILL: Shairport's own SIGTERM cleanup can hang
        }
    }

    private static void startThread(String name, Runnable r) {
        Thread t = new Thread(r, name);
        t.setDaemon(true);
        t.start();
    }

    /**
     * Starts NQPTP as root unless it already runs. Returns whether AirPlay 2 can be offered.
     * The clock file appears when Shairport first talks to NQPTP, so only the process is checked.
     */
    private boolean startClock(File nqptp, File clockDir) {
        if (!getSharedPreferences(PREFS, MODE_PRIVATE).getBoolean("airplay2", true) || !nqptp.exists()) {
            return false;
        }
        // The clock file must belong to the app, SELinux categories included: one NQPTP (root)
        // creates itself is unreadable here. Prepare it, then NQPTP opens it as it is. A file left
        // from before (wrong owner) means a stale NQPTP: restart it on a fresh file.
        String d = "'" + clockDir.getAbsolutePath() + "'";
        int uid = android.os.Process.myUid();
        String cmd = "d=" + d + "; f=$d/nqptp; u=" + uid + "; "
                // One left running for another directory (AirPlay lived in the companion before):
                + "p=$(pidof libnqptp.so); if [ -n \"$p\" ] && ! grep -qaF \"NQPTP_SHM_DIR=$d\" "
                + "/proc/$p/environ; then kill $p; sleep 0.2; fi; "
                + "if [ -e $f ] && [ \"$(stat -c %u $f)\" != \"$u\" ]; then "
                + "p=$(pidof libnqptp.so); [ -n \"$p\" ] && kill $p; sleep 0.2; rm -f $f; fi; "
                + "if [ ! -e $f ]; then : > $f; chown $u:$u $f; chmod 666 $f; "
                + "chcon $(ls -dZ $d | cut -d' ' -f1) $f; fi; "
                // adbd hangs up on the shell when this call ends: NQPTP must ignore that.
                + "trap '' HUP; pidof libnqptp.so >/dev/null || (cd / && NQPTP_SHM_DIR=$d setsid '"
                + nqptp.getAbsolutePath() + "' </dev/null >/dev/null 2>&1 &); sleep 0.3; pidof libnqptp.so";
        String out = RootShell.run(cmd, 5000);
        boolean up = out != null && out.trim().matches("[0-9 ]+");
        if (!up) {
            Log.i(TAG, "NQPTP not available (" + (out == null ? "no root shell" : out.trim()) + ")");
            return false;
        }
        // Have NQPTP fill in the clock file now ("T" on its control port, as Shairport would):
        // Shairport maps it at start and gives up on one that is still empty.
        File f = new File(clockDir, "nqptp");
        try {
            java.net.DatagramSocket ds = new java.net.DatagramSocket();
            byte[] t = "/nqptp T".getBytes(StandardCharsets.US_ASCII);
            ds.send(new java.net.DatagramPacket(t, t.length, java.net.InetAddress.getByName("127.0.0.1"), 9000));
            ds.close();
        } catch (IOException e) {
            Log.w(TAG, "NQPTP control port", e);
        }
        for (int i = 0; i < 20 && f.length() < 16; i++) {
            SystemClock.sleep(50);
        }
        if (f.length() < 16) {
            Log.w(TAG, "NQPTP did not set up its clock file; classic AirPlay only");
            return false;
        }
        return true;
    }

    private void writeConfig(File conf, boolean airplay2) throws IOException {
        String name = serviceName();
        StringBuilder c = new StringBuilder();
        c.append("general = {\n");
        c.append("  name = \"").append(name).append("\";\n");
        c.append("  service_type = \"").append(airplay2 ? "auto" : "classic").append("\";\n");
        c.append("  output_backend = \"stdout\";\n");
        c.append("  mdns_backend = \"metadata\";\n");
        c.append("  interpolation = \"basic\";\n");
        // Volume is the speaker's own (hardware, full 16 bits): the sender's slider moves it.
        c.append("  ignore_volume_control = \"yes\";\n");
        // Each frame leaves Shairport this long before it must be heard (AirPlayOutput keeps it so).
        c.append(String.format(Locale.US, "  audio_backend_buffer_desired_length_in_seconds = %.3f;\n",
                AirPlayOutput.LEAD_MS / 1000f));
        c.append(String.format(Locale.US, "  airplay_device_id = 0x%012XL;\n", deviceId()));
        c.append("  default_airplay_volume = -22.5;\n"); // a quarter, as FIRST_VOLUME
        c.append("};\n");
        // 16-bit stereo at the mixer's 48 kHz (AirPlay 2 builds default to S32).
        c.append("stdout = {\n");
        c.append("  output_format = \"S16_LE\";\n");
        c.append("  output_rate = 48000;\n");
        c.append("};\n");
        c.append("sessioncontrol = {\n");
        c.append("  allow_session_interruption = \"yes\";\n");
        c.append("};\n");
        c.append("metadata = {\n");
        c.append("  enabled = \"yes\";\n");
        c.append("  include_cover_art = \"yes\";\n");
        c.append("  pipe_name = \"").append(fifo.getAbsolutePath()).append("\";\n");
        c.append("};\n");
        int verbosity = getSharedPreferences(PREFS, MODE_PRIVATE).getInt("log_verbosity", 0);
        c.append("diagnostics = {\n  log_verbosity = ").append(verbosity).append(";\n");
        if (verbosity > 0) {
            c.append("  statistics = \"yes\";\n");
        }
        c.append("};\n");
        FileOutputStream out = new FileOutputStream(conf);
        try {
            out.write(c.toString().getBytes(StandardCharsets.UTF_8));
        } finally {
            out.close();
        }
    }

    private void pumpLog(InputStream err) {
        try {
            BufferedReader r = new BufferedReader(new InputStreamReader(err, StandardCharsets.UTF_8));
            String line;
            while ((line = r.readLine()) != null) {
                Log.i("Shairport", line);
            }
        } catch (IOException ignored) {
        }
    }

    private void sendCommand(String cmd) {
        AirPlay.NowPlaying cur = AirPlay.of(AirPlay.AIRPLAY);
        if (!cur.session) {
            return;
        }
        if (cur.airplay2) {
            OutputStream in = engineIn;
            if (in == null) {
                return;
            }
            try {
                in.write((cmd + "\n").getBytes(StandardCharsets.US_ASCII));
                in.flush();
            } catch (IOException e) {
                Log.w(TAG, "remote command failed", e);
            }
        } else {
            String dacp;
            switch (cmd) {
                case "next":
                    dacp = "nextitem";
                    break;
                case "previous":
                    dacp = "previtem";
                    break;
                default:
                    dacp = cmd;
                    break;
            }
            String id, remote, ip;
            synchronized (this) {
                id = dacpId;
                remote = activeRemote;
                ip = clientIp;
            }
            mdns.dacp(id, remote, ip, dacp);
        }
    }

    // ---- audio ----------------------------------------------------------------------------

    private void pumpAudio(InputStream pcm) {
        byte[] buf = new byte[CHUNK];
        int have = 0;
        try {
            while (true) {
                int n = pcm.read(buf, have, buf.length - have);
                if (n < 0) {
                    break;
                }
                have += n;
                int whole = have & ~3; // whole stereo frames only
                if (whole == 0) {
                    continue;
                }
                play(buf, whole);
                if (whole < have) {
                    System.arraycopy(buf, whole, buf, 0, have - whole);
                }
                have -= whole;
            }
        } catch (IOException ignored) {
        }
    }

    private void play(byte[] buf, int len) {
        boolean sound = false;
        for (int i = 0; i < len; i += 16) {
            if (buf[i] != 0 || buf[i + 1] != 0) {
                sound = true;
                break;
            }
        }
        long now = SystemClock.elapsedRealtime();
        lastDataAt = now;
        if (sound) {
            boolean wasSilent = now - lastSoundAt > SILENT_PAUSED_MS;
            lastSoundAt = now;
            if (wasSilent) {
                worker.post(soundStarted);
            }
        }
        output.write(buf, len / 4);
    }

    private void releaseTrack() {
        output.close();
    }

    private void setDuck(float v) {
        output.setVolume(v);
    }

    private final Runnable soundStarted = new Runnable() {
        @Override
        public void run() {
            takeFocus();
            if (wifiLock != null && !wifiLock.isHeld()) {
                wifiLock.acquire();
            }
            synchronized (AirPlayService.this) {
                if (!np.playing) {
                    np.positionAt = SystemClock.elapsedRealtime(); // the clock runs from here
                }
                np.playing = true;
                np.session = true;
                np.endedAt = 0L;
            }
            publish();
        }
    };

    /** Half-second housekeeping: paused / finished sessions, releasing the speaker. */
    private final Runnable tick = new Runnable() {
        @Override
        public void run() {
            long now = SystemClock.elapsedRealtime();
            long quiet = now - lastSoundAt;
            boolean changed = false;
            synchronized (AirPlayService.this) {
                if (np.playing && quiet > SILENT_PAUSED_MS) {
                    np.positionMs = np.positionNow();
                    np.positionAt = now;
                    np.playing = false;
                    changed = true;
                }
            }
            if (now - lastDataAt > RELEASE_AFTER_MS && output.isOpen()) {
                releaseTrack();
            }
            if (quiet > RELEASE_AFTER_MS && hasFocus && !pausedForFocus) {
                dropFocus();
            }
            if (quiet > RELEASE_AFTER_MS && wifiLock != null && wifiLock.isHeld()) {
                wifiLock.release();
            }
            if (changed) {
                publish();
            }
            worker.postDelayed(this, 500L);
        }
    };

    private void takeFocus() {
        if (hasFocus) {
            return;
        }
        if (focusRequest == null) {
            focusRequest = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                    .setAudioAttributes(new AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_MEDIA)
                            .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                            .build())
                    .setOnAudioFocusChangeListener(this, worker)
                    .setWillPauseWhenDucked(false)
                    .build();
        }
        hasFocus = audioManager.requestAudioFocus(focusRequest) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
        pausedForFocus = false;
        setDuck(1f);
    }

    private void dropFocus() {
        if (focusRequest != null) {
            audioManager.abandonAudioFocusRequest(focusRequest);
        }
        hasFocus = false;
        pausedForFocus = false;
    }

    /** XiaoAi (or anything else) wants the speaker: get out of its way, come back after. */
    @Override
    public void onAudioFocusChange(int change) {
        switch (change) {
            case AudioManager.AUDIOFOCUS_GAIN:
                hasFocus = true;
                setDuck(1f);
                if (pausedForFocus) {
                    pausedForFocus = false;
                    sendCommand("play");
                }
                break;
            case AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK:
                setDuck(0.2f);
                break;
            case AudioManager.AUDIOFOCUS_LOSS_TRANSIENT:
                // Someone talks to XiaoAi: silence now, pause the sender so nothing is missed.
                setDuck(0f);
                if (AirPlay.of(AirPlay.AIRPLAY).playing) {
                    pausedForFocus = true;
                    sendCommand("pause");
                }
                break;
            case AudioManager.AUDIOFOCUS_LOSS:
                // XiaoAi plays its own music now: stop ours for good.
                setDuck(0f);
                hasFocus = false;
                pausedForFocus = false;
                sendCommand("pause");
                break;
            default:
                break;
        }
        Log.i(TAG, "audio focus " + change);
    }

    // ---- volume: the sender's slider is the speaker's volume, both ways --------------------

    private int lastSetIndex = -1;
    private long lastSetAt;
    /** A volume came from this session's sender already (the first one is capped). */
    private boolean volumeSeen;

    /**
     * The iPhone / Mac slider moved (0..1): set the speaker's media volume to match, on the same
     * scale XiaoAi uses for its own music (STREAM_MUSIC, 20 steps; full slider = XiaoAi's 100 %).
     * A session's first volume is capped at a quarter (5 of 20 steps), so connecting never blasts;
     * the slider is moved back to match. A quieter slider is kept as it is.
     */
    /** Where a new session's volume starts at most: a quarter of the slider. */
    private static final float FIRST_VOLUME = 0.25f;

    private void applySenderVolume(float v, boolean first) {
        int max = audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC);
        int idx = Math.round(v * max);
        if (v > 0f && idx == 0) {
            idx = 1;
        }
        if (first) {
            int cap = Math.max(1, Math.round(max * FIRST_VOLUME));
            if (idx > cap) {
                idx = cap;
                final float db = -30f + 30f * idx / Math.max(1, max);
                worker.postDelayed(new Runnable() {
                    @Override
                    public void run() {
                        sendCommand(AirPlay.of(AirPlay.AIRPLAY).airplay2 ? String.format(Locale.US, "volume %.2f", db)
                                : String.format(Locale.US, "setproperty?dmcp.device-volume=%.6f", db));
                    }
                }, 300L);
            }
        }
        lastSetIndex = idx;
        lastSetAt = SystemClock.elapsedRealtime();
        if (audioManager.getStreamVolume(AudioManager.STREAM_MUSIC) != idx) {
            audioManager.setStreamVolume(AudioManager.STREAM_MUSIC, idx, 0);
        }
    }

    /** The speaker's own volume keys (or XiaoAi) changed it: tell the sender's slider. */
    private final android.content.BroadcastReceiver volumeReceiver = new android.content.BroadcastReceiver() {
        @Override
        public void onReceive(Context c, Intent i) {
            if (i.getIntExtra("android.media.EXTRA_VOLUME_STREAM_TYPE", -1) != AudioManager.STREAM_MUSIC) {
                return;
            }
            int idx = i.getIntExtra("android.media.EXTRA_VOLUME_STREAM_VALUE", -1);
            if (idx < 0 || !AirPlay.of(AirPlay.AIRPLAY).session) {
                return;
            }
            if (idx == lastSetIndex && SystemClock.elapsedRealtime() - lastSetAt < 3000L) {
                return; // our own change, echoed
            }
            lastSetIndex = idx;
            lastSetAt = SystemClock.elapsedRealtime();
            int max = Math.max(1, audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC));
            final float db = idx == 0 ? -144f : -30f + 30f * idx / max;
            worker.post(new Runnable() {
                @Override
                public void run() {
                    if (AirPlay.of(AirPlay.AIRPLAY).airplay2) {
                        sendCommand(String.format(Locale.US, "volume %.2f", db));
                    } else {
                        sendCommand(String.format(Locale.US, "setproperty?dmcp.device-volume=%.6f", db));
                    }
                }
            });
        }
    };

    // ---- metadata -------------------------------------------------------------------------

    private void openFifo() throws ErrnoException {
        if (fifoFd != null) {
            return; // the reader stays across engine restarts
        }
        fifo = new File(workDir, "metadata");
        String path = fifo.getAbsolutePath();
        if (fifo.exists()) {
            fifo.delete();
        }
        Os.mkfifo(path, 0600);
        // O_RDWR: never blocks on open and never sees EOF when the engine restarts.
        fifoFd = Os.open(path, OsConstants.O_RDWR, 0);
        final FileInputStream in = new FileInputStream(fifoFd);
        startThread("airplay-meta", new Runnable() {
            @Override
            public void run() {
                readMetadata(in);
            }
        });
    }

    private void readMetadata(InputStream in) {
        BufferedReader r = new BufferedReader(new InputStreamReader(in, StandardCharsets.US_ASCII), 16384);
        try {
            String line;
            StringBuilder item = new StringBuilder();
            while ((line = r.readLine()) != null) {
                item.append(line);
                if (line.endsWith("</item>")) {
                    try {
                        handleItem(item.toString());
                    } catch (RuntimeException e) {
                        Log.w(TAG, "metadata item", e);
                    }
                    item.setLength(0);
                } else if (item.length() > 8 * 1024 * 1024) {
                    item.setLength(0); // garbage: resynchronise on the next item
                }
            }
        } catch (IOException e) {
            Log.w(TAG, "metadata pipe closed", e);
        }
    }

    private static String between(String s, String a, String b) {
        int i = s.indexOf(a);
        if (i < 0) {
            return null;
        }
        i += a.length();
        int j = s.indexOf(b, i);
        return j < 0 ? null : s.substring(i, j);
    }

    private void handleItem(String item) {
        String type = between(item, "<type>", "</type>");
        String code = between(item, "<code>", "</code>");
        if (type == null || code == null) {
            return;
        }
        String b64 = between(item, "<data encoding=\"base64\">", "</data>");
        byte[] data = b64 == null ? new byte[0] : Base64.decode(b64.trim(), Base64.DEFAULT);
        String t = fourcc(type);
        String c = fourcc(code);
        if (Log.isLoggable(TAG, Log.DEBUG) && !"PICT".equals(c)) {
            Log.d(TAG, "meta " + t + "/" + c + " " + (data.length < 120 ? str(data) : data.length + " bytes"));
        }
        if ("core".equals(t)) {
            onCore(c, data);
        } else if ("ssnc".equals(t)) {
            onSsnc(c, data);
        }
    }

    private static String fourcc(String hex) {
        long v = Long.parseLong(hex.trim(), 16);
        char[] ch = new char[4];
        for (int i = 0; i < 4; i++) {
            ch[i] = (char) ((v >> (24 - 8 * i)) & 0xFF);
        }
        return new String(ch);
    }

    private static String str(byte[] d) {
        return new String(d, StandardCharsets.UTF_8).trim();
    }

    private void onCore(String code, byte[] d) {
        boolean changed = true;
        synchronized (this) {
            switch (code) {
                case "minm":
                    np.title = str(d);
                    break;
                case "asar":
                    np.artist = str(d);
                    break;
                case "asal":
                    np.album = str(d);
                    break;
                case "astm":
                    if (d.length == 4) {
                        long ms = ((d[0] & 0xFFL) << 24) | ((d[1] & 0xFFL) << 16) | ((d[2] & 0xFFL) << 8) | (d[3] & 0xFFL);
                        if (ms > 0) {
                            np.durationMs = ms;
                        }
                    }
                    break;
                default:
                    changed = false;
                    break;
            }
        }
        if (changed) {
            publishSoon();
        }
    }

    private void onSsnc(String code, byte[] d) {
        switch (code) {
            case "svrg":
                mdns.register(str(d));
                return;
            case "pbeg":
                synchronized (this) {
                    if (!np.session) {
                        clearTrack();
                    }
                    np.session = true;
                    np.endedAt = 0L;
                }
                break;
            case "pend":
                endSession();
                return;
            case "pfls":
            case "paus":
                synchronized (this) {
                    np.positionMs = np.positionNow();
                    np.positionAt = SystemClock.elapsedRealtime();
                    np.playing = false;
                }
                break;
            case "prsm":
                break;
            case "prgr": {
                // "start/current/end" RTP frames at 44.1 kHz.
                String[] p = str(d).split("/");
                if (p.length == 3) {
                    long start = Long.parseLong(p[0].trim());
                    long cur = Long.parseLong(p[1].trim());
                    long end = Long.parseLong(p[2].trim());
                    long dur = ((end - start) & 0xFFFFFFFFL) * 1000L / RTP_RATE;
                    long pos = ((cur - start) & 0xFFFFFFFFL) * 1000L / RTP_RATE;
                    synchronized (this) {
                        if (dur > 0 && dur < 24L * 3600L * 1000L) {
                            np.durationMs = dur;
                        }
                        np.positionMs = Math.min(pos, Math.max(dur, 0L));
                        np.positionAt = SystemClock.elapsedRealtime();
                    }
                }
                break;
            }
            case "PICT": {
                // Some apps (NetEase Cloud Music) resend the same cover with every lyric line.
                java.util.zip.CRC32 crc = new java.util.zip.CRC32();
                crc.update(d, 0, d.length);
                long sum = crc.getValue() ^ ((long) d.length << 32);
                if (sum == artSum) {
                    return;
                }
                artSum = sum;
                setArt(d);
                break;
            }
            case "aelp": {
                // AirPlay 2 elapsed time "ms/rate×1000" (our engine patch; AirPlay 2 sends no prgr).
                String[] p = str(d).split("/");
                if (p.length == 2) {
                    try {
                        long ms = Long.parseLong(p[0].trim());
                        int rate = Integer.parseInt(p[1].trim());
                        synchronized (this) {
                            np.positionMs = Math.max(0L, ms);
                            np.positionAt = SystemClock.elapsedRealtime();
                            np.playing = rate > 0;
                            np.session = true;
                        }
                    } catch (NumberFormatException ignored) {
                    }
                }
                break;
            }
            case "snam":
                synchronized (this) {
                    np.sender = str(d);
                }
                break;
            case "styp":
                synchronized (this) {
                    np.airplay2 = !"Classic".equalsIgnoreCase(str(d));
                    np.canControl = np.airplay2 || !dacpId.isEmpty();
                }
                break;
            case "daid":
                synchronized (this) {
                    dacpId = str(d);
                    np.canControl = np.airplay2 || !dacpId.isEmpty();
                }
                break;
            case "acre":
                synchronized (this) {
                    activeRemote = str(d);
                }
                return;
            case "clip":
                synchronized (this) {
                    clientIp = str(d);
                }
                return;
            case "pvol": {
                String[] p = str(d).split(",");
                if (p.length > 0) {
                    try {
                        float db = Float.parseFloat(p[0].trim());
                        float v = db <= -144f ? 0f : Math.max(0f, Math.min(1f, (db + 30f) / 30f));
                        synchronized (this) {
                            np.volume = v;
                        }
                        boolean first;
                        synchronized (this) {
                            first = !volumeSeen;
                            volumeSeen = true;
                        }
                        applySenderVolume(v, first);
                    } catch (NumberFormatException ignored) {
                    }
                }
                break;
            }
            default:
                return;
        }
        publishSoon();
    }

    private long artSum;

    private void clearTrack() {
        artSum = 0L;
        np.title = "";
        np.artist = "";
        np.album = "";
        np.art = null;
        np.artColor = 0;
        np.artVersion++;
        np.durationMs = 0L;
        np.positionMs = 0L;
        np.positionAt = 0L;
    }

    private void endSession() {
        synchronized (this) {
            if (!np.session) {
                return;
            }
            np.positionMs = np.positionNow();
            np.session = false;
            np.playing = false;
            np.endedAt = SystemClock.elapsedRealtime();
            volumeSeen = false;
            dacpId = "";
            activeRemote = "";
        }
        publish();
    }

    private void setArt(byte[] d) {
        Bitmap art = null;
        int color = 0;
        if (d.length > 16) {
            BitmapFactory.Options o = new BitmapFactory.Options();
            o.inJustDecodeBounds = true;
            BitmapFactory.decodeByteArray(d, 0, d.length, o);
            int sample = 1;
            while (Math.max(o.outWidth, o.outHeight) / (sample * 2) >= 320) {
                sample *= 2;
            }
            o = new BitmapFactory.Options();
            o.inSampleSize = sample;
            Bitmap raw = BitmapFactory.decodeByteArray(d, 0, d.length, o);
            if (raw != null) {
                int side = Math.min(raw.getWidth(), raw.getHeight());
                Bitmap sq = Bitmap.createBitmap(raw, (raw.getWidth() - side) / 2, (raw.getHeight() - side) / 2, side, side);
                art = side > 320 ? Bitmap.createScaledBitmap(sq, 320, 320, true) : sq;
                Bitmap one = Bitmap.createScaledBitmap(art, 1, 1, true);
                color = one.getPixel(0, 0) | 0xFF000000;
            }
        }
        synchronized (this) {
            np.art = art;
            np.artColor = color;
            np.artVersion++;
        }
    }

    // Metadata arrives in bursts (mdst … mden): publish once per burst.
    private final Runnable publishNow = new Runnable() {
        @Override
        public void run() {
            publish();
        }
    };

    private void publishSoon() {
        worker.removeCallbacks(publishNow);
        worker.postDelayed(publishNow, 80L);
    }

    private void publish() {
        AirPlay.NowPlaying snap;
        synchronized (this) {
            snap = np.copy();
        }
        AirPlay.update(AirPlay.AIRPLAY, snap);
    }

    /** Debug / tests: the TXT lines of the services last handed to mDNS. */
    static List<String> splitLines(String s) {
        List<String> out = new ArrayList<>();
        for (String l : s.split("\n")) {
            if (!l.isEmpty()) {
                out.add(l);
            }
        }
        return out;
    }
}
