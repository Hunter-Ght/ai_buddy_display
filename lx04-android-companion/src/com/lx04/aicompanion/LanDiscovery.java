package com.lx04.aicompanion;

import android.content.Context;
import android.net.wifi.WifiManager;
import android.os.SystemClock;
import android.util.Log;

import org.json.JSONObject;

import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.Iterator;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/**
 * UDP LAN discovery service on port 47892.
 * Listens for Mac "lx04_host" announcements and broadcasts "lx04_discover" every 4s while disconnected.
 */
public final class LanDiscovery {
    private static final String TAG = "LX04LanDiscovery";
    public static final int DISCOVERY_PORT = 47892;
    public static final int DEFAULT_HTTP_PORT = 47891;
    private static final long STALE_TIMEOUT_MS = 15000L;
    private static final long BROADCAST_INTERVAL_MS = 4000L;

    public static final class DiscoveredHost {
        public final String hostId;
        public final String hostName;
        public final String ip;
        public final int port;
        public final String version;
        public final long lastSeenElapsedMs;

        public DiscoveredHost(String hostId, String hostName, String ip, int port, String version, long lastSeenElapsedMs) {
            this.hostId = hostId;
            this.hostName = hostName;
            this.ip = ip;
            this.port = port;
            this.version = version;
            this.lastSeenElapsedMs = lastSeenElapsedMs;
        }
    }

    public interface Listener {
        void onHostsUpdated(List<DiscoveredHost> hosts);
    }

    private final Context appContext;
    private final PrefsStore prefs;
    private final Listener listener;
    private final ConcurrentHashMap<String, DiscoveredHost> hostMap = new ConcurrentHashMap<>();

    private volatile boolean running = false;
    private volatile boolean connected = false;
    private volatile DatagramSocket activeSocket = null;
    private Thread workerThread = null;
    private WifiManager.MulticastLock multicastLock = null;

    public LanDiscovery(Context context, PrefsStore prefs, Listener listener) {
        this.appContext = context.getApplicationContext();
        this.prefs = prefs;
        this.listener = listener;
    }

    public void setConnected(boolean connected) {
        this.connected = connected;
    }

    public synchronized void start() {
        if (running) {
            return;
        }
        running = true;
        acquireMulticastLock();
        workerThread = new Thread(new Runnable() {
            @Override
            public void run() {
                runLoop();
            }
        }, "lx04-udp-discovery");
        workerThread.setDaemon(true);
        workerThread.start();
    }

    public synchronized void stop() {
        running = false;
        DatagramSocket sock = activeSocket;
        activeSocket = null;
        if (sock != null) {
            try {
                sock.close();
            } catch (Exception ignored) {
            }
        }
        if (workerThread != null) {
            workerThread.interrupt();
            workerThread = null;
        }
        releaseMulticastLock();
    }

    public List<DiscoveredHost> getHosts() {
        pruneStaleHosts(false);
        List<DiscoveredHost> list = new ArrayList<>(hostMap.values());
        Collections.sort(list, new Comparator<DiscoveredHost>() {
            @Override
            public int compare(DiscoveredHost a, DiscoveredHost b) {
                int c = a.hostName.compareToIgnoreCase(b.hostName);
                return c != 0 ? c : a.ip.compareTo(b.ip);
            }
        });
        return list;
    }

    public DiscoveredHost findByHostId(String hostId) {
        if (hostId == null || hostId.isEmpty()) {
            return null;
        }
        pruneStaleHosts(false);
        return hostMap.get(hostId);
    }

    private void runLoop() {
        byte[] rxBuf = new byte[2048];
        long lastBroadcastMs = 0L;

        while (running) {
            DatagramSocket socket = null;
            try {
                socket = new DatagramSocket(null);
                socket.setReuseAddress(true);
                socket.setBroadcast(true);
                socket.setSoTimeout(1000);
                socket.bind(new InetSocketAddress(DISCOVERY_PORT));
                activeSocket = socket;

                while (running) {
                    long now = SystemClock.elapsedRealtime();
                    if (!connected && (now - lastBroadcastMs >= BROADCAST_INTERVAL_MS)) {
                        sendDiscoverBroadcast(socket);
                        lastBroadcastMs = now;
                    }

                    DatagramPacket packet = new DatagramPacket(rxBuf, rxBuf.length);
                    try {
                        socket.receive(packet);
                        handlePacket(packet);
                    } catch (SocketTimeoutException ignored) {
                        // Normal 1s wakeup for pruning & periodic broadcast
                    }

                    pruneStaleHosts(true);
                }
            } catch (Exception e) {
                if (running) {
                    Log.w(TAG, "UDP discovery socket error, retrying: " + e.getMessage());
                    sleepQuietly(2500L);
                }
            } finally {
                activeSocket = null;
                if (socket != null) {
                    try {
                        socket.close();
                    } catch (Exception ignored) {
                    }
                }
            }
        }
    }

    private void handlePacket(DatagramPacket packet) {
        try {
            String raw = new String(packet.getData(), packet.getOffset(), packet.getLength(), StandardCharsets.UTF_8).trim();
            if (!raw.startsWith("{")) {
                return;
            }
            JSONObject obj = new JSONObject(raw);
            String type = obj.optString("type", "");
            if (!"lx04_host".equals(type)) {
                return;
            }

            String senderIp = packet.getAddress() != null ? packet.getAddress().getHostAddress() : "";
            String jsonIp = obj.optString("ip", "").trim();
            String ip = (senderIp != null && !senderIp.isEmpty()) ? senderIp : jsonIp;
            if (ip.isEmpty() || "127.0.0.1".equals(ip) || "0.0.0.0".equals(ip)) {
                return;
            }

            String hostId = obj.optString("host_id", "").trim();
            if (hostId.isEmpty()) {
                hostId = ip;
            }
            String hostName = obj.optString("host_name", "").trim();
            if (hostName.isEmpty()) {
                hostName = "Mac (" + ip + ")";
            }
            int port = obj.optInt("port", DEFAULT_HTTP_PORT);
            if (port <= 0 || port > 65535) {
                port = DEFAULT_HTTP_PORT;
            }
            String version = obj.optString("version", "2.0.0");

            long now = SystemClock.elapsedRealtime();
            DiscoveredHost prev = hostMap.get(hostId);
            DiscoveredHost updated = new DiscoveredHost(hostId, hostName, ip, port, version, now);
            hostMap.put(hostId, updated);

            boolean changed = prev == null
                    || !prev.ip.equals(updated.ip)
                    || !prev.hostName.equals(updated.hostName)
                    || prev.port != updated.port;
            if (changed) {
                notifyListener();
            }
        } catch (Exception ignored) {
        }
    }

    private void sendDiscoverBroadcast(DatagramSocket socket) {
        try {
            String localIp = NetworkUtils.getLocalIpv4(appContext);
            JSONObject payload = new JSONObject();
            payload.put("type", "lx04_discover");
            payload.put("protocol", 2);
            payload.put("device_id", prefs.getDeviceId());
            payload.put("model", NetworkUtils.getDeviceModel());
            payload.put("app_version", SyncClient.APP_VERSION);
            payload.put("ip", localIp);
            payload.put("gift_sealed", prefs.isGiftSealed());

            byte[] data = payload.toString().getBytes(StandardCharsets.UTF_8);
            List<InetAddress> targets = NetworkUtils.getBroadcastAddresses();
            for (InetAddress target : targets) {
                try {
                    DatagramPacket pkt = new DatagramPacket(data, data.length, target, DISCOVERY_PORT);
                    socket.send(pkt);
                } catch (Exception ignored) {
                }
            }
        } catch (Exception ignored) {
        }
    }

    private void pruneStaleHosts(boolean notify) {
        long now = SystemClock.elapsedRealtime();
        boolean removedAny = false;
        Iterator<Map.Entry<String, DiscoveredHost>> it = hostMap.entrySet().iterator();
        while (it.hasNext()) {
            Map.Entry<String, DiscoveredHost> entry = it.next();
            if (now - entry.getValue().lastSeenElapsedMs > STALE_TIMEOUT_MS) {
                it.remove();
                removedAny = true;
            }
        }
        if (removedAny && notify) {
            notifyListener();
        }
    }

    private void notifyListener() {
        if (listener != null) {
            try {
                listener.onHostsUpdated(getHosts());
            } catch (Exception ignored) {
            }
        }
    }

    private void acquireMulticastLock() {
        try {
            WifiManager wm = (WifiManager) appContext.getSystemService(Context.WIFI_SERVICE);
            if (wm != null) {
                multicastLock = wm.createMulticastLock("lx04-discovery-lock");
                multicastLock.setReferenceCounted(false);
                multicastLock.acquire();
            }
        } catch (Exception ignored) {
        }
    }

    private void releaseMulticastLock() {
        try {
            if (multicastLock != null && multicastLock.isHeld()) {
                multicastLock.release();
            }
        } catch (Exception ignored) {
        }
        multicastLock = null;
    }

    private static void sleepQuietly(long ms) {
        try {
            Thread.sleep(ms);
        } catch (InterruptedException ie) {
            Thread.currentThread().interrupt();
        }
    }
}
