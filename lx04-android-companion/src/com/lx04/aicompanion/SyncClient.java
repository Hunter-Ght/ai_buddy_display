package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.os.SystemClock;
import android.util.Log;

import org.json.JSONObject;

import java.io.BufferedInputStream;
import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.ThreadFactory;
import java.util.concurrent.TimeUnit;

/**
 * Protocol v2 HTTP Sync + NDJSON Events client for LX04 AI Companion.
 * Handles USB-first -> Paired Wi-Fi -> Auto-pair single LAN Mac priority loop,
 * RGB_565 frame fetching, persistent Gift Unboxing sealing, and action/heartbeat posting.
 */
public final class SyncClient {
    private static final String TAG = "LX04SyncClient";
    public static final String APP_VERSION = "2.6.0";
    public static final int DEFAULT_PORT = 47891;

    private static final int USB_HELLO_CONNECT_TIMEOUT_MS = 800;
    private static final int USB_HELLO_READ_TIMEOUT_MS = 1800;
    private static final int WIFI_HELLO_CONNECT_TIMEOUT_MS = 1500;
    private static final int WIFI_HELLO_READ_TIMEOUT_MS = 2500;
    private static final int EVENTS_CONNECT_TIMEOUT_MS = 3000;
    private static final int EVENTS_READ_TIMEOUT_MS = 25000;
    private static final int FRAME_CONNECT_TIMEOUT_MS = 2500;
    private static final int FRAME_READ_TIMEOUT_MS = 6000;
    private static final int ACTION_TIMEOUT_MS = 3000;
    private static final int MAX_IMAGE_BYTES = 4 * 1024 * 1024; // 4MB OOM guard
    private static final int MAX_AUDIO_BYTES = 6 * 1024 * 1024; // 6MB offline audio guard
    private static final long HEARTBEAT_INTERVAL_SEC = 45L;

    public enum ConnectionState {
        STANDBY,
        CONNECTING,
        CONNECTED,
        SLEEPING
    }

    public interface Listener {
        void onStateChanged(ConnectionState state, String transport, String hostName, String hostIp);
        void onFrameBitmap(long seq, Bitmap bitmap, String page, String theme);
        void onConfigChanged(int brightness, boolean nightDim, String standbyMode, boolean keepAwake);
        void onGiftSealed(String title, String signature, Bitmap giftBitmap, boolean hasAudio);
        void onGiftRehearse(String title, String signature, Bitmap giftBitmap, File rehearsalAudio, int volume);
        void onGiftCleared();
        void onSleep(String reason);
        void onChime(String kind, int volume);

        /** The Mac preview was turned to a scene page: show the same page. */
        void onPage(String key);

        /**
         * A new layered scene. {@code hero}/{@code gallery} are freshly downloaded pictures, or
         * null when unchanged since the previous scene (keep showing the current one).
         */
        void onScene(Scene scene, Bitmap hero, Bitmap gallery);
    }

    private static final class HostTarget {
        final String ip;
        final int port;
        final String transport;
        final String hostId;
        final String hostName;
        final boolean persistPairing;
        final boolean isManual;

        HostTarget(String ip, int port, String transport, String hostId, String hostName,
                   boolean persistPairing, boolean isManual) {
            this.ip = ip;
            this.port = port > 0 ? port : DEFAULT_PORT;
            this.transport = transport;
            this.hostId = hostId == null ? "" : hostId;
            this.hostName = hostName == null ? "" : hostName;
            this.persistPairing = persistPairing;
            this.isManual = isManual;
        }
    }

    private final Context appContext;
    private final PrefsStore prefs;
    private final LanDiscovery lanDiscovery;
    private final Listener listener;

    private final Object wakeLockObj = new Object();
    private final ExecutorService actionExecutor;
    private final ScheduledExecutorService heartbeatScheduler;

    private volatile boolean running = false;
    private volatile boolean connected = false;
    private volatile String activeHostIp = "";
    private volatile int activeHostPort = DEFAULT_PORT;
    private volatile String activeTransport = "";
    private volatile String activeHostName = "";
    private volatile long lastRenderedSeq = 0L;

    private volatile HostTarget explicitTarget = null;
    /** Set once the host sends layered scenes; flat frames are then ignored. */
    private volatile boolean sceneMode = false;
    private volatile String heroHash = "";
    private volatile String galleryHash = "";
    private volatile String assetBase = "";
    /** Art revision already fully fetched to disk on this connection. */
    private volatile String prefetchedRev = "";
    private volatile BleLink ble;
    private final AssetStore assets;
    private volatile HttpURLConnection activeEventsConn = null;
    private volatile boolean sleepRequested = false;

    private Thread loopThread = null;
    private ScheduledFuture<?> heartbeatTask = null;

    public SyncClient(Context context, PrefsStore prefs, LanDiscovery lanDiscovery, Listener listener) {
        this.appContext = context.getApplicationContext();
        this.prefs = prefs;
        this.lanDiscovery = lanDiscovery;
        this.listener = listener;
        this.assets = new AssetStore(appContext);
        this.assets.setFetcher(new AssetStore.Fetcher() {
            @Override
            public byte[] fetch(String name) {
                String base = assetBase;
                if (base.isEmpty()) {
                    return null;
                }
                return downloadBytes(base + "/lx04/asset/" + name, MAX_IMAGE_BYTES);
            }
        });

        this.actionExecutor = Executors.newSingleThreadExecutor(new ThreadFactory() {
            @Override
            public Thread newThread(Runnable r) {
                Thread t = new Thread(r, "lx04-action");
                t.setDaemon(true);
                return t;
            }
        });
        this.heartbeatScheduler = Executors.newSingleThreadScheduledExecutor(new ThreadFactory() {
            @Override
            public Thread newThread(Runnable r) {
                Thread t = new Thread(r, "lx04-heartbeat");
                t.setDaemon(true);
                return t;
            }
        });
    }

    public synchronized void start() {
        if (running) {
            return;
        }
        running = true;
        loopThread = new Thread(new Runnable() {
            @Override
            public void run() {
                syncLoop();
            }
        }, "lx04-sync-loop");
        loopThread.setDaemon(true);
        loopThread.start();
    }

    public synchronized void stop() {
        running = false;
        stopHeartbeat();
        abortActiveEventsStream();
        wakeUpLoop();
        if (loopThread != null) {
            loopThread.interrupt();
            loopThread = null;
        }
        actionExecutor.shutdownNow();
        heartbeatScheduler.shutdownNow();
    }

    public void notifyDiscoveryUpdated() {
        if (!connected) {
            wakeUpLoop();
        }
    }

    public void connectToHost(String ip, int port, String hostId, String hostName, boolean isManual) {
        if (ip == null || ip.trim().isEmpty()) {
            return;
        }
        String cleanIp = ip.trim();
        int parsedPort = port > 0 ? port : DEFAULT_PORT;
        // Support "ip:port" manual input gracefully
        int colon = cleanIp.lastIndexOf(':');
        if (colon > 0 && colon < cleanIp.length() - 1) {
            try {
                parsedPort = Integer.parseInt(cleanIp.substring(colon + 1));
                cleanIp = cleanIp.substring(0, colon);
            } catch (NumberFormatException ignored) {
            }
        }
        String transport = "127.0.0.1".equals(cleanIp) ? "usb" : "wifi";
        if (isManual && !"127.0.0.1".equals(cleanIp)) {
            prefs.setManualHostIp(cleanIp);
        }
        explicitTarget = new HostTarget(cleanIp, parsedPort, transport, hostId, hostName, true, isManual);
        abortActiveEventsStream();
        wakeUpLoop();
    }

    public void unpairAndDisconnect() {
        prefs.clearPairing();
        explicitTarget = null;
        lastRenderedSeq = 0L;
        abortActiveEventsStream();
        wakeUpLoop();
    }

    public void requestImmediateFrameRefresh() {
        if (!connected) {
            return;
        }
        final String host = activeHostIp;
        final int port = activeHostPort;
        if (host == null || host.isEmpty()) {
            return;
        }
        try {
            actionExecutor.execute(new Runnable() {
                @Override
                public void run() {
                    if (!running || !connected) {
                        return;
                    }
                    fetchAndDeliverFrame(host, port, Math.max(0L, lastRenderedSeq), "", "");
                }
            });
        } catch (Exception ignored) {
        }
    }

    /** Forget which scene pictures the UI holds, so the next scene re-sends them. */
    public void resetSceneCache() {
        heroHash = "";
        galleryHash = "";
    }

    void setBleLink(BleLink link) {
        ble = link;
    }

    /** Connected over Bluetooth: small data only, no pictures. */
    boolean isBle() {
        return connected && "ble".equals(activeTransport);
    }

    public AssetStore assets() {
        return assets;
    }

    public boolean isConnected() {
        return connected;
    }

    public String getActiveTransport() {
        return activeTransport;
    }

    public String getActiveHostName() {
        return activeHostName;
    }

    public String getActiveHostIp() {
        return activeHostIp;
    }

    interface ActionResult {
        void onResult(boolean sent);
    }

    public void sendAction(String action, Integer value) {
        sendAction(action, value, null);
    }

    void sendAction(String action, Integer value, ActionResult result) {
        final String host = activeHostIp;
        final int port = activeHostPort;
        if (action == null || action.isEmpty() || !connected || host == null || host.isEmpty()) {
            if (result != null) {
                result.onResult(false);
            }
            return;
        }
        try {
            actionExecutor.execute(() -> {
                boolean sent = postActionSync(host, port, action, value);
                if (result != null) {
                    result.onResult(sent);
                }
            });
        } catch (java.util.concurrent.RejectedExecutionException e) {
            if (result != null) {
                result.onResult(false);
            }
        }
    }

    private void syncLoop() {
        while (running) {
            sleepRequested = false;
            HostTarget target = selectCandidateAndConnect();
            if (target == null) {
                if (connected) {
                    markDisconnected(ConnectionState.STANDBY);
                }
                waitInterruptibly(2000L);
                continue;
            }

            // Stream events until disconnect, sleep, error, or explicit switch
            runEventsStream(target);

            stopHeartbeat();
            if (sleepRequested) {
                markDisconnected(ConnectionState.SLEEPING);
                waitInterruptibly(4000L);
            } else {
                markDisconnected(ConnectionState.STANDBY);
                waitInterruptibly(1500L);
            }
        }
    }

    private HostTarget selectCandidateAndConnect() {
        // 0. Explicit user-requested target (tapped Mac card or entered manual IP)
        HostTarget manual = explicitTarget;
        if (manual != null) {
            explicitTarget = null;
            if (tryHelloAndActivate(manual)) {
                return manual;
            }
        }

        // 1. Priority 1 (Company USB): http://127.0.0.1:47891
        HostTarget usbTarget = new HostTarget("127.0.0.1", DEFAULT_PORT, "usb", "", "USB 直连 Mac", false, false);
        if (tryHelloAndActivate(usbTarget)) {
            return usbTarget;
        }

        // 2. Priority 2 (Home Wi-Fi Paired): lookup paired_host_id in LanDiscovery -> last_host_ip -> manual_host_ip
        String pairedId = prefs.getPairedHostId();
        String pairedName = prefs.getPairedHostName();
        if (pairedId != null && !pairedId.isEmpty()) {
            LanDiscovery.DiscoveredHost found = lanDiscovery.findByHostId(pairedId);
            if (found != null) {
                HostTarget t = new HostTarget(found.ip, found.port, "wifi", found.hostId, found.hostName, true, false);
                if (tryHelloAndActivate(t)) {
                    return t;
                }
            }
            String lastIp = prefs.getLastHostIp();
            if (lastIp != null && !lastIp.isEmpty() && (found == null || !lastIp.equals(found.ip))) {
                HostTarget t = new HostTarget(lastIp, prefs.getLastHostPort(), "wifi", pairedId, pairedName, true, false);
                if (tryHelloAndActivate(t)) {
                    return t;
                }
            }
        }

        String manualIp = prefs.getManualHostIp();
        if (manualIp != null && !manualIp.isEmpty()) {
            HostTarget t = new HostTarget(manualIp, DEFAULT_PORT, "wifi", pairedId, pairedName, true, true);
            if (tryHelloAndActivate(t)) {
                return t;
            }
        }

        // 3. Bluetooth: a Mac connected to this speaker over BLE (slower, so after USB / Wi-Fi).
        BleLink link = ble;
        if (link != null && link.isLinked()) {
            HostTarget t = new HostTarget("127.0.0.1", BleLink.PROXY_PORT, "ble", "", "蓝牙连接的 Mac", false, false);
            if (tryHelloAndActivate(t)) {
                return t;
            }
        }

        // 4. Priority 4 (Auto-pair single Mac on LAN): ONLY if unpaired AND NOT sealed Gift Card
        if ((pairedId == null || pairedId.isEmpty()) && !prefs.isGiftSealed()) {
            List<LanDiscovery.DiscoveredHost> hosts = lanDiscovery.getHosts();
            if (hosts.size() == 1) {
                LanDiscovery.DiscoveredHost solo = hosts.get(0);
                HostTarget t = new HostTarget(solo.ip, solo.port, "wifi", solo.hostId, solo.hostName, true, false);
                if (tryHelloAndActivate(t)) {
                    return t;
                }
            }
        }

        return null;
    }

    private boolean tryHelloAndActivate(HostTarget target) {
        if (!running) {
            return false;
        }
        boolean isUsb = "usb".equals(target.transport);
        boolean isBle = "ble".equals(target.transport);
        int connectTimeout = isUsb ? USB_HELLO_CONNECT_TIMEOUT_MS : WIFI_HELLO_CONNECT_TIMEOUT_MS;
        int readTimeout = isBle ? 9000 : isUsb ? USB_HELLO_READ_TIMEOUT_MS : WIFI_HELLO_READ_TIMEOUT_MS;

        String localIp = NetworkUtils.getLocalIpv4(appContext);
        String urlStr = "http://" + target.ip + ":" + target.port + "/lx04/hello"
                + "?device_id=" + NetworkUtils.urlEncode(prefs.getDeviceId())
                + "&model=" + NetworkUtils.urlEncode(NetworkUtils.getDeviceModel())
                + "&app_version=" + NetworkUtils.urlEncode(APP_VERSION)
                + "&transport=" + NetworkUtils.urlEncode(target.transport)
                + "&screen=800x480"
                + "&ip=" + NetworkUtils.urlEncode(localIp)
                + "&gift_sealed=" + (prefs.isGiftSealed() ? "1" : "0");

        HttpURLConnection conn = null;
        try {
            conn = (HttpURLConnection) new URL(urlStr).openConnection();
            conn.setRequestMethod("GET");
            conn.setConnectTimeout(connectTimeout);
            conn.setReadTimeout(readTimeout);
            conn.setUseCaches(false);
            conn.setRequestProperty("Accept", "application/json");
            conn.setRequestProperty("Connection", "close");

            int code = conn.getResponseCode();
            if (code != 200) {
                return false;
            }
            String body = readStreamToString(conn.getInputStream(), 65536);
            JSONObject obj = new JSONObject(body);

            String hostId = obj.optString("host_id", target.hostId);
            String hostName = obj.optString("host_name",
                    target.hostName.isEmpty() ? target.ip : target.hostName);
            long frameSeq = obj.optLong("frame_seq", 0L);
            int brightness = obj.optInt("brightness", prefs.getBrightness());
            boolean nightDim = obj.optBoolean("night_dim", prefs.isNightDim());
            String standbyMode = obj.optString("standby_mode", prefs.getStandbyMode());
            String page = obj.optString("page", "");
            String theme = obj.optString("theme", "");
            boolean hostGiftSealed = obj.optBoolean("gift_sealed", false);

            if (isBle) {
                // Bluetooth only serves Macs that once connected over USB or Wi-Fi.
                if (!prefs.isTrustedHost(hostId)) {
                    BleLink link = ble;
                    if (link != null) {
                        link.dropUntrusted();
                    }
                    return false;
                }
            } else if (!hostId.isEmpty()) {
                // USB / Wi-Fi: this Mac is now the one Bluetooth is bound to.
                prefs.addTrustedHost(hostId);
            }

            if (target.persistPairing && !"usb".equals(target.transport)) {
                prefs.setPairedHost(hostId, hostName, target.ip, target.port);
            }

            prefs.setBrightness(brightness);
            prefs.setNightDim(nightDim);
            prefs.setStandbyMode(standbyMode);

            activeHostIp = target.ip;
            activeHostPort = target.port;
            activeTransport = target.transport;
            activeHostName = hostName;
            connected = true;
            lanDiscovery.setConnected(true);

            listener.onConfigChanged(brightness, nightDim, standbyMode, prefs.isKeepAwake());
            listener.onStateChanged(ConnectionState.CONNECTED, activeTransport, activeHostName, activeHostIp);
            startHeartbeat();

            if (hostGiftSealed && !prefs.hasGiftCardFile()) {
                boolean hasAudio = obj.optBoolean("gift_has_audio", false);
                String audioExt = obj.optString("gift_audio_ext", "mp3");
                int audioVol = obj.optInt("gift_audio_volume", prefs.getGiftAudioVolume());
                String giftTitle = obj.optString("gift_title", "");
                String giftSignature = obj.optString("gift_signature", "");
                boolean hasLayers = obj.optBoolean("gift_has_layers", false);
                handleGiftSeal(target,
                        giftTitle.isEmpty() ? prefs.getGiftTitle() : giftTitle,
                        giftSignature.isEmpty() ? prefs.getGiftSignature() : giftSignature,
                        hasLayers,
                        hasAudio, audioExt, audioVol);
            } else if (!prefs.isGiftSealed() && frameSeq > 0L) {
                fetchAndDeliverFrame(target.ip, target.port, frameSeq, page, theme);
            }
            return true;
        } catch (Exception e) {
            return false;
        } finally {
            if (conn != null) {
                conn.disconnect();
            }
        }
    }

    private void runEventsStream(HostTarget target) {
        String localIp = NetworkUtils.getLocalIpv4(appContext);
        String urlStr = "http://" + target.ip + ":" + target.port + "/lx04/events"
                + "?device_id=" + NetworkUtils.urlEncode(prefs.getDeviceId())
                + "&last_seq=" + lastRenderedSeq
                + "&transport=" + NetworkUtils.urlEncode(target.transport)
                + "&model=" + NetworkUtils.urlEncode(NetworkUtils.getDeviceModel())
                + "&app_version=" + NetworkUtils.urlEncode(APP_VERSION)
                + "&ip=" + NetworkUtils.urlEncode(localIp);

        HttpURLConnection conn = null;
        BufferedReader reader = null;
        try {
            conn = (HttpURLConnection) new URL(urlStr).openConnection();
            conn.setRequestMethod("GET");
            conn.setConnectTimeout(EVENTS_CONNECT_TIMEOUT_MS);
            conn.setReadTimeout(EVENTS_READ_TIMEOUT_MS);
            conn.setUseCaches(false);
            conn.setRequestProperty("Accept", "application/x-ndjson, application/json");
            activeEventsConn = conn;

            int code = conn.getResponseCode();
            if (code != 200) {
                Log.w(TAG, "Events endpoint returned HTTP " + code);
                return;
            }

            reader = new BufferedReader(new InputStreamReader(conn.getInputStream(), StandardCharsets.UTF_8), 4096);
            String line;
            while (running && (line = reader.readLine()) != null) {
                String trimmed = line.trim();
                if (trimmed.isEmpty()) {
                    continue;
                }
                if (trimmed.startsWith("data:")) {
                    trimmed = trimmed.substring(5).trim();
                }
                if (!trimmed.startsWith("{")) {
                    continue;
                }
                handleEventLine(target, trimmed);
                if (sleepRequested) {
                    break;
                }
            }
        } catch (Exception e) {
            if (running && !sleepRequested) {
                Log.d(TAG, "Events stream ended: " + e.getMessage());
            }
        } finally {
            activeEventsConn = null;
            if (reader != null) {
                try {
                    reader.close();
                } catch (Exception ignored) {
                }
            }
            if (conn != null) {
                conn.disconnect();
            }
        }
    }

    private void handleEventLine(HostTarget target, String jsonLine) {
        try {
            JSONObject ev = new JSONObject(jsonLine);
            String type = ev.optString("type", "");

            if ("frame".equals(type)) {
                long seq = ev.optLong("seq", 0L);
                String page = ev.optString("page", "");
                String theme = ev.optString("theme", "");
                if (!prefs.isGiftSealed() && !sceneMode) {
                    fetchAndDeliverFrame(target.ip, target.port, seq, page, theme);
                }
            } else if ("scene".equals(type)) {
                if (!prefs.isGiftSealed()) {
                    fetchAndDeliverScene(target);
                }
            } else if ("page".equals(type)) {
                String key = ev.optString("key", "");
                if (!key.isEmpty() && !prefs.isGiftSealed()) {
                    listener.onPage(key);
                }
            } else if ("chime".equals(type)) {
                String kind = ev.optString("kind", "done");
                int volume = ev.optInt("volume", 75);
                listener.onChime(kind, volume);
            } else if ("config".equals(type)) {
                int brightness = ev.optInt("brightness", prefs.getBrightness());
                boolean nightDim = ev.optBoolean("night_dim", prefs.isNightDim());
                String standbyMode = ev.optString("standby_mode", prefs.getStandbyMode());
                boolean keepAwake = ev.optBoolean("keep_awake", prefs.isKeepAwake());
                prefs.setBrightness(brightness);
                prefs.setNightDim(nightDim);
                prefs.setStandbyMode(standbyMode);
                prefs.setKeepAwake(keepAwake);
                listener.onConfigChanged(brightness, nightDim, standbyMode, keepAwake);
                // Receiver switches (the Mac's 手机蓝牙放歌 / 手机投放): for the receiver package.
                if (ev.has("bt_speaker")) {
                    AirPlayLink.setting("bt_always", ev.optBoolean("bt_speaker", true));
                }
                if (ev.has("dlna")) {
                    AirPlayLink.setting("dlna", ev.optBoolean("dlna", true));
                }
            } else if ("gift_seal".equals(type)) {
                String title = ev.optString("title", "");
                String signature = ev.optString("signature", "");
                boolean hasAudio = ev.optBoolean("has_audio", false);
                String audioExt = ev.optString("audio_ext", "mp3");
                int audioVol = ev.optInt("audio_volume", 55);
                handleGiftSeal(target, title, signature, ev.optBoolean("has_layers", false), hasAudio, audioExt, audioVol);
            } else if ("gift_rehearse".equals(type)) {
                String title = ev.optString("title", "");
                String signature = ev.optString("signature", "");
                boolean hasAudio = ev.optBoolean("has_audio", false);
                String audioExt = ev.optString("audio_ext", "mp3");
                int audioVol = ev.optInt("audio_volume", 55);
                handleGiftRehearse(target, title, signature, ev.optBoolean("has_layers", false), hasAudio, audioExt, audioVol);
            } else if ("gift_clear".equals(type)) {
                prefs.setGiftSealed(false);
                listener.onGiftCleared();
                fetchAndDeliverFrame(target.ip, target.port, 0L, "", "");
            } else if ("sleep".equals(type)) {
                String reason = ev.optString("reason", "mac_sleep");
                sleepRequested = true;
                listener.onSleep(reason);
            } else if ("ping".equals(type)) {
                long pingSeq = ev.optLong("frame_seq", 0L);
                if (!prefs.isGiftSealed() && !sceneMode && pingSeq > lastRenderedSeq) {
                    fetchAndDeliverFrame(target.ip, target.port, pingSeq, "", "");
                }
            }
        } catch (Exception e) {
            Log.w(TAG, "Malformed event line ignored: " + e.getMessage());
        }
    }

    private void handleGiftSeal(HostTarget target, String title, String signature, boolean hasLayers,
                                boolean hasAudio, String audioExt, int audioVolume) {
        byte[] pngBytes = downloadBytes("http://" + target.ip + ":" + target.port + "/lx04/gift", MAX_IMAGE_BYTES);
        Bitmap giftBmp = null;
        if (pngBytes != null && pngBytes.length > 0) {
            if (writeFileAtomically(prefs.getGiftCardFile(), pngBytes)) {
                giftBmp = decodeRgb565(pngBytes);
            }
        }
        syncGiftLayers(target, hasLayers, prefs.getGiftLayersFile());
        boolean audioSaved = syncGiftAudioFromHost(target, hasAudio, audioExt, audioVolume);

        assetBase = "http://" + target.ip + ":" + target.port;
        keepSceneForGift();

        // Persist gift metadata & CLEAR sender's pairing so friend's speaker won't look for sender's Mac!
        prefs.setGiftSealedMetadata(true, title, signature);
        prefs.clearPairing();

        listener.onChime("gift", 60);
        listener.onGiftSealed(title, signature, giftBmp, audioSaved);
    }

    private void handleGiftRehearse(HostTarget target, String title, String signature, boolean hasLayers,
                                    boolean hasAudio, String audioExt, int audioVolume) {
        syncGiftLayers(target, hasLayers, prefs.getRehearsalLayersFile());
        // Rehearsal is a preview only: keep the card in memory and the audio in cache so it can
        // never overwrite a sealed gift (gift_card.png / gift_audio.*) that "重温开箱贺卡" replays.
        byte[] pngBytes = downloadBytes("http://" + target.ip + ":" + target.port + "/lx04/gift", MAX_IMAGE_BYTES);
        Bitmap giftBmp = (pngBytes != null && pngBytes.length > 0) ? decodeRgb565(pngBytes) : null;

        prefs.clearRehearsalAudioFiles();
        File rehearsalAudio = null;
        if (hasAudio && audioVolume > 0) {
            String cleanExt = (audioExt == null || audioExt.trim().isEmpty()) ? "mp3" : audioExt.trim().toLowerCase();
            byte[] audioBytes = downloadBytes(
                    "http://" + target.ip + ":" + target.port + "/lx04/gift_audio",
                    MAX_AUDIO_BYTES
            );
            if (audioBytes != null && audioBytes.length > 0) {
                File dest = prefs.getRehearsalAudioFileForExt(cleanExt);
                if (writeFileAtomically(dest, audioBytes)) {
                    rehearsalAudio = dest;
                }
            }
        }
        // Do NOT lock gift_sealed or clear pairing during live rehearsal!
        listener.onGiftRehearse(title, signature, giftBmp, rehearsalAudio, audioVolume);
    }

    /** Fetches the card's animated parts into {@code dest}, or removes stale ones. */
    private void syncGiftLayers(HostTarget target, boolean hasLayers, File dest) {
        byte[] bytes = hasLayers
                ? downloadBytes("http://" + target.ip + ":" + target.port + "/lx04/gift_layers", MAX_IMAGE_BYTES)
                : null;
        if (bytes == null || bytes.length == 0 || !writeFileAtomically(dest, bytes)) {
            //noinspection ResultOfMethodCallIgnored
            dest.delete();
        }
    }

    private boolean syncGiftAudioFromHost(HostTarget target, boolean hasAudio, String audioExt, int audioVolume) {
        String cleanExt = (audioExt == null || audioExt.trim().isEmpty()) ? "mp3" : audioExt.trim().toLowerCase();
        if (!hasAudio || audioVolume <= 0) {
            prefs.clearGiftAudioFiles();
            prefs.setGiftAudioMetadata(cleanExt, 0);
            return false;
        }
        byte[] audioBytes = downloadBytes(
                "http://" + target.ip + ":" + target.port + "/lx04/gift_audio",
                MAX_AUDIO_BYTES
        );
        if (audioBytes != null && audioBytes.length > 0) {
            prefs.clearGiftAudioFiles();
            File dest = prefs.getGiftAudioFileForExt(cleanExt);
            if (writeFileAtomically(dest, audioBytes)) {
                prefs.setGiftAudioMetadata(cleanExt, audioVolume);
                return true;
            }
        }
        return prefs.hasGiftAudioFile();
    }

    private void fetchAndDeliverFrame(String ip, int port, long seq, String page, String theme) {
        if (port == BleLink.PROXY_PORT) {
            return; // whole-screen pictures are too big for Bluetooth; scenes cover it
        }
        String urlStr = "http://" + ip + ":" + port + "/lx04/frame" + (seq > 0L ? ("?seq=" + seq) : "");
        byte[] data = downloadBytes(urlStr, MAX_IMAGE_BYTES);
        if (data == null || data.length == 0) {
            return;
        }
        Bitmap bmp = decodeRgb565(data);
        if (bmp == null) {
            return;
        }
        if (seq > 0L) {
            lastRenderedSeq = seq;
        }
        listener.onFrameBitmap(seq, bmp, page, theme);
    }

    /**
     * Fetches the layered scene, downloads only pictures whose hash changed, makes sure the
     * art for the characters on screen is cached and decoded, then hands it to the UI.
     */
    private void fetchAndDeliverScene(HostTarget target) {
        String base = "http://" + target.ip + ":" + target.port;
        assetBase = base;
        byte[] body = downloadBytes(base + "/lx04/scene", 512 * 1024);
        if (body == null || body.length == 0) {
            return;
        }
        Scene scene;
        try {
            scene = Scene.parse(new String(body, StandardCharsets.UTF_8), SystemClock.elapsedRealtime());
        } catch (Exception e) {
            Log.w(TAG, "Bad scene: " + e.getMessage());
            return;
        }
        sceneMode = true;
        assets.setRevision(scene.assetRev);
        boolean viaBle = "ble".equals(target.transport);
        if (viaBle) {
            // Bluetooth carries the small stuff only: the speaker draws the focus card itself
            // instead of downloading the Mac's pictures.
            scene.heroKind = "focus";
            scene.heroCharacter = null;
            scene.layerHashes.clear();
            scene.pages.remove("gallery");
        }
        // Kept on the speaker so the buddy (and the last known Today / Quota) can stay on
        // screen when no computer is connected, even after a reboot.
        writeFileAtomically(lastSceneFile(), body);

        Bitmap hero = null;
        String hh = scene.layerHashes.get("hero");
        if (hh != null && !hh.equals(heroHash)) {
            hero = decodeRgb565(downloadBytes(base + "/lx04/layer/hero", MAX_IMAGE_BYTES));
            if (hero != null) {
                heroHash = hh;
            }
        }
        Bitmap gallery = null;
        String gh = scene.layerHashes.get("gallery");
        if (gh != null && !gh.equals(galleryHash)) {
            gallery = decodeRgb565(downloadBytes(base + "/lx04/layer/gallery", MAX_IMAGE_BYTES));
            if (gallery != null) {
                galleryHash = gh;
            }
        }

        // Make the sprites (and blink patches) for what is on screen ready before showing it,
        // so a character never pops in late. Other states load lazily in the background.
        if (scene.heroCharacter != null) {
            warm(scene.characters.get(scene.heroCharacter.id), scene.heroCharacter.state);
        }
        warm(scene.characters.get(scene.companion), scene.status.state);
        listener.onScene(scene, hero, gallery);
        // Put every buddy's art on disk once per art revision, so all of them still work offline.
        if (!viaBle && !scene.assetRev.equals(prefetchedRev)) {
            prefetchedRev = scene.assetRev;
            java.util.List<String> all = new java.util.ArrayList<>();
            for (Scene.CharacterDef d : scene.characters.values()) {
                all.addAll(Scene.assetsFor(d));
            }
            assets.prefetch(all);
        }
    }

    File lastSceneFile() {
        return new File(appContext.getFilesDir(), "last_scene.json");
    }

    /** The last scene the speaker got from a computer, or null. */
    String readLastScene() {
        File f = lastSceneFile();
        if (!f.isFile()) {
            return null;
        }
        java.io.FileInputStream in = null;
        try {
            in = new java.io.FileInputStream(f);
            return readStreamToString(in, 512 * 1024);
        } catch (Exception e) {
            return null;
        } finally {
            if (in != null) {
                try {
                    in.close();
                } catch (IOException ignored) {
                }
            }
        }
    }

    /**
     * Before a gift leaves: strip the sender's jobs, Today, quotas and status from the kept scene,
     * and make sure every buddy's art is on disk, so the friend's speaker has its buddies offline.
     */
    private void keepSceneForGift() {
        String body = readLastScene();
        if (body == null) {
            return;
        }
        try {
            JSONObject root = new JSONObject(body);
            JSONObject o = root.optJSONObject("scene");
            if (o == null) {
                return;
            }
            for (String k : new String[]{"jobs", "today", "quotas", "status", "character"}) {
                o.remove(k);
            }
            root.remove("layers");
            writeFileAtomically(lastSceneFile(), root.toString().getBytes(StandardCharsets.UTF_8));
            Scene scene = Scene.parse(root.toString(), SystemClock.elapsedRealtime());
            assets.setRevision(scene.assetRev);
            for (Scene.CharacterDef d : scene.characters.values()) {
                for (String f : Scene.assetsFor(d)) {
                    assets.ensureFile(f);
                }
            }
        } catch (Exception e) {
            Log.w(TAG, "Could not keep the buddy for the gift: " + e.getMessage());
        }
    }

    private void warm(Scene.CharacterDef def, String state) {
        if (def == null) {
            return;
        }
        String sprite = def.spriteFor(state);
        if (sprite != null) {
            assets.loadBlocking(sprite);
            java.util.List<Scene.BlinkPatch> patches = def.blink.get(sprite);
            if (patches != null) {
                for (Scene.BlinkPatch p : patches) {
                    assets.loadBlocking(p.file);
                }
            }
        }
        for (String f : Scene.assetsFor(def)) {
            assets.request(f);
        }
    }

    private byte[] downloadBytes(String urlStr, int maxBytes) {
        HttpURLConnection conn = null;
        InputStream in = null;
        try {
            conn = (HttpURLConnection) new URL(urlStr).openConnection();
            conn.setRequestMethod("GET");
            conn.setConnectTimeout(FRAME_CONNECT_TIMEOUT_MS);
            conn.setReadTimeout(Math.max(FRAME_READ_TIMEOUT_MS, 10000));
            conn.setUseCaches(false);
            conn.setRequestProperty("Connection", "close");

            if (conn.getResponseCode() != 200) {
                return null;
            }
            in = new BufferedInputStream(conn.getInputStream(), 8192);
            ByteArrayOutputStream out = new ByteArrayOutputStream(32768);
            byte[] buf = new byte[8192];
            int total = 0;
            int n;
            while ((n = in.read(buf)) != -1) {
                total += n;
                if (total > maxBytes) {
                    Log.w(TAG, "Payload exceeded " + maxBytes + " byte safety limit, aborting");
                    return null;
                }
                out.write(buf, 0, n);
            }
            return out.toByteArray();
        } catch (Exception e) {
            Log.d(TAG, "Download failed (" + urlStr + "): " + e.getMessage());
            return null;
        } finally {
            if (in != null) {
                try {
                    in.close();
                } catch (Exception ignored) {
                }
            }
            if (conn != null) {
                conn.disconnect();
            }
        }
    }

    private boolean postActionSync(String host, int port, String action, Integer value) {
        HttpURLConnection conn = null;
        try {
            JSONObject payload = new JSONObject();
            payload.put("device_id", prefs.getDeviceId());
            payload.put("action", action);
            if (value != null) {
                payload.put("value", value.intValue());
            } else if ("heartbeat".equals(action)) {
                payload.put("value", prefs.getBrightness());
            }
            payload.put("wifi_rssi", NetworkUtils.getWifiRssi(appContext));
            payload.put("ip", NetworkUtils.getLocalIpv4(appContext));
            payload.put("free_ram_mb", NetworkUtils.getFreeRamMb(appContext));

            byte[] bytes = payload.toString().getBytes(StandardCharsets.UTF_8);

            conn = (HttpURLConnection) new URL("http://" + host + ":" + port + "/lx04/action").openConnection();
            conn.setRequestMethod("POST");
            conn.setDoOutput(true);
            conn.setConnectTimeout(ACTION_TIMEOUT_MS);
            conn.setReadTimeout(ACTION_TIMEOUT_MS);
            conn.setUseCaches(false);
            conn.setFixedLengthStreamingMode(bytes.length);
            conn.setRequestProperty("Content-Type", "application/json; charset=utf-8");
            conn.setRequestProperty("Connection", "close");

            OutputStream os = conn.getOutputStream();
            os.write(bytes);
            os.flush();
            os.close();

            int code = conn.getResponseCode();
            return code >= 200 && code < 300;
        } catch (Exception e) {
            Log.d(TAG, "Action post failed (" + action + "): " + e.getMessage());
            return false;
        } finally {
            if (conn != null) {
                conn.disconnect();
            }
        }
    }

    private void startHeartbeat() {
        stopHeartbeat();
        try {
            heartbeatTask = heartbeatScheduler.scheduleAtFixedRate(new Runnable() {
                @Override
                public void run() {
                    if (running && connected) {
                        sendAction("heartbeat", prefs.getBrightness());
                        if ("ble".equals(activeTransport) && fasterLinkAvailable()) {
                            // USB or Wi-Fi came back: drop Bluetooth and reconnect the fast way.
                            abortActiveEventsStream();
                        }
                    }
                }
            }, HEARTBEAT_INTERVAL_SEC, HEARTBEAT_INTERVAL_SEC, TimeUnit.SECONDS);
        } catch (Exception ignored) {
        }
    }

    /** Quick check whether USB or the paired Wi-Fi Mac answers (used while on Bluetooth). */
    private boolean fasterLinkAvailable() {
        if (probeHealth("127.0.0.1", DEFAULT_PORT)) {
            return true;
        }
        String lastIp = prefs.getLastHostIp();
        return lastIp != null && !lastIp.isEmpty() && probeHealth(lastIp, prefs.getLastHostPort());
    }

    private boolean probeHealth(String ip, int port) {
        HttpURLConnection conn = null;
        try {
            conn = (HttpURLConnection) new URL("http://" + ip + ":" + port + "/lx04/health").openConnection();
            conn.setConnectTimeout(600);
            conn.setReadTimeout(1200);
            conn.setUseCaches(false);
            conn.setRequestProperty("Connection", "close");
            return conn.getResponseCode() == 200;
        } catch (Exception e) {
            return false;
        } finally {
            if (conn != null) {
                conn.disconnect();
            }
        }
    }

    private void stopHeartbeat() {
        ScheduledFuture<?> task = heartbeatTask;
        heartbeatTask = null;
        if (task != null) {
            task.cancel(false);
        }
    }

    private void markDisconnected(ConnectionState newState) {
        connected = false;
        prefetchedRev = "";
        sceneMode = false;
        heroHash = "";
        galleryHash = "";
        activeHostIp = "";
        activeTransport = "";
        activeHostName = "";
        lanDiscovery.setConnected(false);
        listener.onStateChanged(newState, "", "", "");
    }

    private void abortActiveEventsStream() {
        HttpURLConnection conn = activeEventsConn;
        activeEventsConn = null;
        if (conn != null) {
            try {
                conn.disconnect();
            } catch (Exception ignored) {
            }
        }
    }

    private void wakeUpLoop() {
        synchronized (wakeLockObj) {
            wakeLockObj.notifyAll();
        }
    }

    private void waitInterruptibly(long ms) {
        synchronized (wakeLockObj) {
            if (!running) {
                return;
            }
            long end = SystemClock.elapsedRealtime() + ms;
            while (running && explicitTarget == null) {
                long rem = end - SystemClock.elapsedRealtime();
                if (rem <= 0L) {
                    break;
                }
                try {
                    wakeLockObj.wait(rem);
                } catch (InterruptedException ie) {
                    Thread.currentThread().interrupt();
                    break;
                }
            }
        }
    }

    public static Bitmap decodeRgb565(byte[] data) {
        if (data == null || data.length == 0) {
            return null;
        }
        try {
            BitmapFactory.Options opts = new BitmapFactory.Options();
            opts.inPreferredConfig = Bitmap.Config.RGB_565;
            opts.inMutable = false;
            return BitmapFactory.decodeByteArray(data, 0, data.length, opts);
        } catch (OutOfMemoryError oom) {
            Log.e(TAG, "OOM decoding frame bitmap", oom);
            return null;
        } catch (Exception e) {
            return null;
        }
    }

    public static Bitmap decodeRgb565File(File file) {
        if (file == null || !file.exists() || file.length() <= 0) {
            return null;
        }
        try {
            BitmapFactory.Options opts = new BitmapFactory.Options();
            opts.inPreferredConfig = Bitmap.Config.RGB_565;
            opts.inMutable = false;
            return BitmapFactory.decodeFile(file.getAbsolutePath(), opts);
        } catch (OutOfMemoryError oom) {
            Log.e(TAG, "OOM decoding file bitmap", oom);
            return null;
        } catch (Exception e) {
            return null;
        }
    }

    private static boolean writeFileAtomically(File target, byte[] bytes) {
        File tmp = new File(target.getParentFile(), target.getName() + ".tmp");
        FileOutputStream fos = null;
        try {
            fos = new FileOutputStream(tmp);
            fos.write(bytes);
            fos.getFD().sync();
            fos.close();
            fos = null;
            if (target.exists() && !target.delete()) {
                // On Android renameTo overwrites in same dir, continue
            }
            return tmp.renameTo(target);
        } catch (Exception e) {
            Log.w(TAG, "Failed saving gift card atomically: " + e.getMessage());
            return false;
        } finally {
            if (fos != null) {
                try {
                    fos.close();
                } catch (Exception ignored) {
                }
            }
        }
    }

    private static String readStreamToString(InputStream in, int maxBytes) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream(1024);
        byte[] buf = new byte[2048];
        int total = 0;
        int n;
        while ((n = in.read(buf)) != -1) {
            total += n;
            if (total > maxBytes) {
                throw new IOException("Response too large");
            }
            out.write(buf, 0, n);
        }
        return new String(out.toByteArray(), StandardCharsets.UTF_8);
    }
}
