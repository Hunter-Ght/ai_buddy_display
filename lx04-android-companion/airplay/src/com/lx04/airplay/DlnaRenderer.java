package com.lx04.airplay;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.media.AudioManager;
import android.net.wifi.WifiManager;
import android.os.SystemClock;
import android.util.Log;
import android.util.Xml;

import org.xmlpull.v1.XmlPullParser;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.HttpURLConnection;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.MulticastSocket;
import java.net.NetworkInterface;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.SocketException;
import java.net.SocketTimeoutException;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Date;
import java.util.Enumeration;
import java.util.HashMap;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Random;
import java.util.TimeZone;
import java.util.concurrent.Callable;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.FutureTask;
import java.util.concurrent.TimeUnit;

/**
 * A DLNA / UPnP MediaRenderer: the speaker shows up in the 投放 lists of 网易云音乐, QQ 音乐,
 * 酷狗, Bilibili and the like on the same Wi-Fi, and plays what they send (audio).
 *
 * <ul>
 * <li>SSDP (UDP 239.255.255.250:1900): answers searches, announces itself every 45 s;</li>
 * <li>HTTP on {@link #PORT}: the descriptions, the SOAP actions of AVTransport, RenderingControl
 *     and ConnectionManager, and GENA event subscriptions (LastChange);</li>
 * <li>{@link DlnaPlayer} plays; the state goes to {@link AirPlay} as source {@link AirPlay#DLNA}.</li>
 * </ul>
 *
 * <p>Control points don't all follow the book. Handled on purpose (网易云 does all of these):
 * a new track comes as SetAVTransportURI without Play (the play intent carries over); Seek(0)
 * just before SetAVTransportURI; bursts of track changes (only the last one plays); after a track
 * ends the URI stays, so Play starts it again instead of failing; a finished stream's end is
 * ignored once a newer one was loaded.
 */
final class DlnaRenderer implements DlnaPlayer.Events {
    private static final String TAG = "LX04Dlna";
    static final int PORT = 49494;
    private static final String SSDP_ADDR = "239.255.255.250";
    private static final int SSDP_PORT = 1900;
    private static final String SERVER = "Android/8.1 UPnP/1.0 LX04/1.0";
    private static final int MAX_AGE = 1800;
    /** A paused cast stays on screen this long; a stopped one a few seconds (a Stop between tracks). */
    private static final long PAUSED_SESSION_MS = 5 * 60_000L;
    private static final long STOPPED_SESSION_MS = 6000L;

    private final Context context;
    private final String udn;
    private volatile String name;
    private final DlnaPlayer player;
    private final AudioManager audio;
    private final ExecutorService http = Executors.newFixedThreadPool(6);
    private final ExecutorService eventsOut = Executors.newSingleThreadExecutor();
    private final Random rnd = new Random();
    private volatile boolean running;
    private ServerSocket server;
    private MulticastSocket ssdp;
    private int port;
    private volatile InetAddress ip;
    private WifiManager.MulticastLock multicastLock;

    // ---- transport state: player thread only --------------------------------------------
    private String uri = "";
    private String meta = "";
    private String nextUri = "";
    private String nextMeta = "";
    /** NO_MEDIA_PRESENT, STOPPED, PLAYING, TRANSITIONING, PAUSED_PLAYBACK */
    private String state = "NO_MEDIA_PRESENT";
    private String status = "OK";
    /** The control point wants sound (set by Play, cleared by Pause / Stop / our own pause). */
    private boolean playIntent;
    private int loadedGen = -1;
    private long durationMs;
    private long lastActiveAt;
    private boolean sessionVolumeSeen;
    private final AirPlay.NowPlaying np = new AirPlay.NowPlaying();
    private String artUrl = "";
    private String userAgent = "";

    // ---- events (GENA) ----------------------------------------------------------------
    private static final class Sub {
        final String sid;
        final String service;
        final List<String> callbacks;
        long expiresAt;
        int seq;

        Sub(String sid, String service, List<String> callbacks, long expiresAt) {
            this.sid = sid;
            this.service = service;
            this.callbacks = callbacks;
            this.expiresAt = expiresAt;
        }
    }

    private final Map<String, Sub> subs = Collections.synchronizedMap(new LinkedHashMap<String, Sub>());

    DlnaRenderer(Context context, String name, String udn) {
        this.context = context.getApplicationContext();
        this.name = name;
        this.udn = udn;
        this.audio = (AudioManager) this.context.getSystemService(Context.AUDIO_SERVICE);
        this.player = new DlnaPlayer(this.context, this);
        np.source = AirPlay.DLNA;
        np.canSkip = false;
        np.canControl = true;
    }

    // ---- lifecycle ------------------------------------------------------------------------

    void start() {
        if (running) {
            return;
        }
        running = true;
        WifiManager wm = (WifiManager) context.getSystemService(Context.WIFI_SERVICE);
        if (wm != null) {
            multicastLock = wm.createMulticastLock("lx04:dlna");
            multicastLock.setReferenceCounted(false);
            multicastLock.acquire();
        }
        AirPlay.setRemote(AirPlay.DLNA, new AirPlay.Remote() {
            @Override
            public void command(final String cmd) {
                player.handler.post(new Runnable() {
                    @Override
                    public void run() {
                        localCommand(cmd);
                    }
                });
            }
        });
        context.registerReceiver(volumeReceiver, new IntentFilter("android.media.VOLUME_CHANGED_ACTION"));
        thread("dlna-http", new Runnable() {
            @Override
            public void run() {
                serve();
            }
        });
        thread("dlna-ssdp", new Runnable() {
            @Override
            public void run() {
                ssdpLoop();
            }
        });
        player.handler.postDelayed(tick, 2000L);
    }

    void stop() {
        if (!running) {
            return;
        }
        running = false;
        AirPlay.setRemote(AirPlay.DLNA, null);
        try {
            context.unregisterReceiver(volumeReceiver);
        } catch (IllegalArgumentException ignored) {
        }
        final InetAddress a = ip;
        final MulticastSocket s = ssdp;
        thread("dlna-bye", new Runnable() {
            @Override
            public void run() {
                if (a != null && s != null) {
                    announce(s, a, "ssdp:byebye");
                }
                closeQuietly(s);
            }
        });
        try {
            if (server != null) {
                server.close();
            }
        } catch (IOException ignored) {
        }
        http.shutdownNow();
        eventsOut.shutdownNow();
        player.handler.removeCallbacks(tick);
        player.quit();
        if (multicastLock != null && multicastLock.isHeld()) {
            multicastLock.release();
        }
    }

    void setName(String n) {
        name = n;
    }

    private static void thread(String name, Runnable r) {
        Thread t = new Thread(r, name);
        t.setDaemon(true);
        t.start();
    }

    private static void closeQuietly(java.io.Closeable c) {
        if (c != null) {
            try {
                c.close();
            } catch (IOException ignored) {
            }
        }
    }

    // ---- network ---------------------------------------------------------------------------

    /** The Wi-Fi IPv4 address (wlan0 first), or null. */
    static InetAddress wifiAddress() {
        InetAddress fallback = null;
        try {
            Enumeration<NetworkInterface> ifs = NetworkInterface.getNetworkInterfaces();
            while (ifs != null && ifs.hasMoreElements()) {
                NetworkInterface ni = ifs.nextElement();
                if (!ni.isUp() || ni.isLoopback()) {
                    continue;
                }
                for (Enumeration<InetAddress> as = ni.getInetAddresses(); as.hasMoreElements(); ) {
                    InetAddress a = as.nextElement();
                    if (a instanceof Inet4Address) {
                        if (ni.getName().startsWith("wlan")) {
                            return a;
                        }
                        if (fallback == null && !ni.getName().startsWith("p2p")) {
                            fallback = a;
                        }
                    }
                }
            }
        } catch (SocketException ignored) {
        }
        return fallback;
    }

    private String location(InetAddress a) {
        return "http://" + a.getHostAddress() + ":" + port + "/dlna/desc.xml";
    }

    private String[][] targets() {
        // {NT/ST, USN}
        return new String[][]{
                {"upnp:rootdevice", udn + "::upnp:rootdevice"},
                {udn, udn},
                {DlnaXml.DEVICE, udn + "::" + DlnaXml.DEVICE},
                {DlnaXml.AVT, udn + "::" + DlnaXml.AVT},
                {DlnaXml.RCS, udn + "::" + DlnaXml.RCS},
                {DlnaXml.CMS, udn + "::" + DlnaXml.CMS},
        };
    }

    private void ssdpLoop() {
        InetAddress group;
        try {
            group = InetAddress.getByName(SSDP_ADDR);
        } catch (IOException e) {
            return;
        }
        byte[] buf = new byte[2048];
        long nextAlive = 0L;
        int burst = 3;
        while (running) {
            InetAddress now = wifiAddress();
            if (now == null || port == 0) {
                sleep(3000L);
                continue;
            }
            if (ssdp == null || !now.equals(ip)) {
                closeQuietly(ssdp);
                ssdp = null;
                try {
                    MulticastSocket s = new MulticastSocket(null);
                    s.setReuseAddress(true);
                    s.bind(new InetSocketAddress(SSDP_PORT));
                    NetworkInterface ni = NetworkInterface.getByInetAddress(now);
                    if (ni != null) {
                        s.setNetworkInterface(ni);
                        s.joinGroup(new InetSocketAddress(group, SSDP_PORT), ni);
                    } else {
                        s.joinGroup(group);
                    }
                    s.setTimeToLive(4);
                    s.setSoTimeout(1000);
                    ssdp = s;
                    ip = now;
                    nextAlive = 0L;
                    burst = 3;
                    Log.i(TAG, "DLNA renderer at " + location(now));
                } catch (IOException e) {
                    Log.w(TAG, "SSDP socket: " + e);
                    sleep(5000L);
                    continue;
                }
            }
            long t = SystemClock.elapsedRealtime();
            if (t >= nextAlive) {
                announce(ssdp, now, "ssdp:alive");
                burst = Math.max(0, burst - 1);
                nextAlive = t + (burst > 0 ? 2000L : 45000L);
            }
            try {
                DatagramPacket p = new DatagramPacket(buf, buf.length);
                ssdp.receive(p);
                String msg = new String(p.getData(), 0, p.getLength(), StandardCharsets.UTF_8);
                if (msg.startsWith("M-SEARCH")) {
                    answerSearch(msg, p.getAddress(), p.getPort(), now);
                }
            } catch (SocketTimeoutException ignored) {
                // time to announce, or to look at the address again
            } catch (IOException e) {
                if (running) {
                    Log.w(TAG, "SSDP: " + e);
                    closeQuietly(ssdp);
                    ssdp = null;
                    sleep(1000L);
                }
            }
        }
        closeQuietly(ssdp);
    }

    private static void sleep(long ms) {
        try {
            Thread.sleep(ms);
        } catch (InterruptedException ignored) {
        }
    }

    private void answerSearch(String msg, InetAddress from, int fromPort, InetAddress me) {
        Map<String, String> h = headers(msg);
        if (!"\"ssdp:discover\"".equals(h.get("man"))) {
            return;
        }
        String st = h.get("st");
        if (st == null) {
            return;
        }
        List<String[]> out = new ArrayList<>();
        for (String[] t : targets()) {
            if ("ssdp:all".equals(st) || st.equals(t[0])) {
                out.add(t);
            }
        }
        if (out.isEmpty()) {
            return;
        }
        int mx = 1;
        try {
            mx = Math.max(1, Math.min(3, Integer.parseInt(h.containsKey("mx") ? h.get("mx").trim() : "1")));
        } catch (NumberFormatException ignored) {
        }
        final long delay = rnd.nextInt(Math.min(1000, mx * 300));
        try (DatagramSocket s = new DatagramSocket()) {
            sleep(delay);
            for (String[] t : out) {
                String r = "HTTP/1.1 200 OK\r\n"
                        + "CACHE-CONTROL: max-age=" + MAX_AGE + "\r\n"
                        + "DATE: " + httpDate() + "\r\n"
                        + "EXT:\r\n"
                        + "LOCATION: " + location(me) + "\r\n"
                        + "SERVER: " + SERVER + "\r\n"
                        + "ST: " + t[0] + "\r\n"
                        + "USN: " + t[1] + "\r\n"
                        + "Content-Length: 0\r\n\r\n";
                byte[] b = r.getBytes(StandardCharsets.UTF_8);
                s.send(new DatagramPacket(b, b.length, from, fromPort));
            }
        } catch (IOException e) {
            Log.w(TAG, "SSDP reply: " + e);
        }
    }

    private void announce(MulticastSocket s, InetAddress me, String nts) {
        try {
            InetAddress group = InetAddress.getByName(SSDP_ADDR);
            for (String[] t : targets()) {
                StringBuilder m = new StringBuilder("NOTIFY * HTTP/1.1\r\n")
                        .append("HOST: ").append(SSDP_ADDR).append(':').append(SSDP_PORT).append("\r\n");
                if ("ssdp:alive".equals(nts)) {
                    m.append("CACHE-CONTROL: max-age=").append(MAX_AGE).append("\r\n")
                            .append("LOCATION: ").append(location(me)).append("\r\n")
                            .append("SERVER: ").append(SERVER).append("\r\n");
                }
                m.append("NT: ").append(t[0]).append("\r\n")
                        .append("NTS: ").append(nts).append("\r\n")
                        .append("USN: ").append(t[1]).append("\r\n\r\n");
                byte[] b = m.toString().getBytes(StandardCharsets.UTF_8);
                s.send(new DatagramPacket(b, b.length, group, SSDP_PORT));
            }
        } catch (IOException e) {
            Log.w(TAG, "SSDP notify: " + e);
        }
    }

    private static String httpDate() {
        SimpleDateFormat f = new SimpleDateFormat("EEE, dd MMM yyyy HH:mm:ss 'GMT'", Locale.US);
        f.setTimeZone(TimeZone.getTimeZone("GMT"));
        return f.format(new Date());
    }

    /** Lower-cased header names of an HTTP-like message. */
    private static Map<String, String> headers(String msg) {
        Map<String, String> h = new HashMap<>();
        String[] lines = msg.split("\r?\n");
        for (int i = 1; i < lines.length; i++) {
            int c = lines[i].indexOf(':');
            if (c > 0) {
                h.put(lines[i].substring(0, c).trim().toLowerCase(Locale.ROOT), lines[i].substring(c + 1).trim());
            }
        }
        return h;
    }

    // ---- HTTP ---------------------------------------------------------------------------------

    private void serve() {
        ServerSocket ss = null;
        for (int p : new int[]{PORT, 0}) {
            try {
                ss = new ServerSocket();
                ss.setReuseAddress(true);
                ss.bind(new InetSocketAddress(p));
                break;
            } catch (IOException e) {
                closeQuietly(ss);
                ss = null;
            }
        }
        if (ss == null) {
            Log.e(TAG, "no HTTP port for DLNA");
            return;
        }
        server = ss;
        port = ss.getLocalPort();
        while (running) {
            try {
                final Socket c = ss.accept();
                http.execute(new Runnable() {
                    @Override
                    public void run() {
                        handle(c);
                    }
                });
            } catch (IOException e) {
                if (!running) {
                    break;
                }
            } catch (java.util.concurrent.RejectedExecutionException e) {
                break;
            }
        }
    }

    private void handle(Socket c) {
        try {
            c.setSoTimeout(10000);
            InputStream in = c.getInputStream();
            ByteArrayOutputStream head = new ByteArrayOutputStream();
            int b, state = 0;
            while ((b = in.read()) >= 0) {
                head.write(b);
                // \r\n\r\n
                state = (b == '\r' && (state == 0 || state == 2)) ? state + 1
                        : (b == '\n' && (state == 1 || state == 3)) ? state + 1 : 0;
                if (state == 4 || head.size() > 16384) {
                    break;
                }
            }
            String headText = new String(head.toByteArray(), StandardCharsets.UTF_8);
            int sp1 = headText.indexOf(' ');
            int sp2 = headText.indexOf(' ', sp1 + 1);
            if (sp1 <= 0 || sp2 <= sp1) {
                return;
            }
            String method = headText.substring(0, sp1);
            String path = headText.substring(sp1 + 1, sp2);
            int q = path.indexOf('?');
            if (q >= 0) {
                path = path.substring(0, q);
            }
            Map<String, String> h = headers(headText);
            int len = 0;
            try {
                len = Integer.parseInt(h.containsKey("content-length") ? h.get("content-length") : "0");
            } catch (NumberFormatException ignored) {
            }
            byte[] body = new byte[Math.max(0, Math.min(len, 1 << 20))];
            int off = 0;
            while (off < body.length) {
                int n = in.read(body, off, body.length - off);
                if (n < 0) {
                    break;
                }
                off += n;
            }
            OutputStream out = c.getOutputStream();
            route(method, path, h, new String(body, 0, off, StandardCharsets.UTF_8), out,
                    c.getInetAddress());
            out.flush();
        } catch (IOException ignored) {
        } finally {
            closeQuietly(c);
        }
    }

    private void route(String method, String path, Map<String, String> h, String body, OutputStream out,
                       InetAddress from) throws IOException {
        if ("GET".equals(method) || "HEAD".equals(method)) {
            String xml = null;
            switch (path) {
                case "/dlna/desc.xml":
                case "/description.xml":
                    xml = DlnaXml.device(name, udn);
                    break;
                case "/dlna/AVTransport.xml":
                    xml = DlnaXml.AVT_SCPD;
                    break;
                case "/dlna/RenderingControl.xml":
                    xml = DlnaXml.RCS_SCPD;
                    break;
                case "/dlna/ConnectionManager.xml":
                    xml = DlnaXml.CMS_SCPD;
                    break;
                default:
                    break;
            }
            if (xml == null) {
                respond(out, "404 Not Found", null, "", null);
            } else {
                respond(out, "200 OK", "text/xml; charset=\"utf-8\"", "GET".equals(method) ? xml : "", null);
            }
            return;
        }
        String service = path.startsWith("/dlna/AVTransport/") ? DlnaXml.AVT
                : path.startsWith("/dlna/RenderingControl/") ? DlnaXml.RCS
                : path.startsWith("/dlna/ConnectionManager/") ? DlnaXml.CMS : null;
        if (service == null) {
            respond(out, "404 Not Found", null, "", null);
            return;
        }
        if ("POST".equals(method) && path.endsWith("/control")) {
            soap(service, h, body, out);
        } else if ("SUBSCRIBE".equals(method)) {
            subscribe(service, h, out);
        } else if ("UNSUBSCRIBE".equals(method)) {
            String sid = h.get("sid");
            if (sid != null) {
                subs.remove(sid);
            }
            respond(out, "200 OK", null, "", null);
        } else {
            respond(out, "405 Method Not Allowed", null, "", null);
        }
    }

    private static void respond(OutputStream out, String status, String type, String body, Map<String, String> extra)
            throws IOException {
        byte[] b = body.getBytes(StandardCharsets.UTF_8);
        StringBuilder s = new StringBuilder("HTTP/1.1 ").append(status).append("\r\n");
        if (type != null) {
            s.append("Content-Type: ").append(type).append("\r\n");
        }
        s.append("Content-Length: ").append(b.length).append("\r\n")
                .append("Server: ").append(SERVER).append("\r\n")
                .append("Date: ").append(httpDate()).append("\r\n")
                .append("EXT:\r\n")
                .append("Connection: close\r\n");
        if (extra != null) {
            for (Map.Entry<String, String> e : extra.entrySet()) {
                s.append(e.getKey()).append(": ").append(e.getValue()).append("\r\n");
            }
        }
        s.append("\r\n");
        out.write(s.toString().getBytes(StandardCharsets.UTF_8));
        out.write(b);
    }

    // ---- SOAP -----------------------------------------------------------------------------

    /** An action's name and its arguments (already unescaped). */
    private static Map<String, String> parseSoap(String body, String[] actionOut) {
        Map<String, String> args = new HashMap<>();
        try {
            XmlPullParser p = Xml.newPullParser();
            p.setFeature(XmlPullParser.FEATURE_PROCESS_NAMESPACES, true);
            p.setInput(new java.io.StringReader(body));
            int depth = -1; // depth of the action element
            String arg = null;
            StringBuilder text = new StringBuilder();
            boolean inBody = false;
            for (int ev = p.getEventType(); ev != XmlPullParser.END_DOCUMENT; ev = p.next()) {
                if (ev == XmlPullParser.START_TAG) {
                    if (!inBody) {
                        if ("Body".equals(p.getName())) {
                            inBody = true;
                        }
                    } else if (depth < 0) {
                        depth = p.getDepth();
                        actionOut[0] = p.getName();
                    } else if (p.getDepth() == depth + 1) {
                        arg = p.getName();
                        text.setLength(0);
                    }
                } else if (ev == XmlPullParser.TEXT || ev == XmlPullParser.ENTITY_REF) {
                    if (arg != null) {
                        text.append(p.getText());
                    }
                } else if (ev == XmlPullParser.END_TAG) {
                    if (arg != null && p.getDepth() == depth + 1) {
                        args.put(arg, text.toString());
                        arg = null;
                    }
                }
            }
        } catch (Exception e) {
            Log.w(TAG, "bad SOAP: " + e);
        }
        return args;
    }

    private void soap(String service, Map<String, String> h, String body, OutputStream out) throws IOException {
        String[] actionHolder = new String[1];
        final Map<String, String> args = parseSoap(body, actionHolder);
        String action = actionHolder[0];
        if (action == null) {
            String sa = h.get("soapaction");
            if (sa != null) {
                int hash = sa.indexOf('#');
                action = sa.replace("\"", "").substring(hash + 1);
            }
        }
        if (action == null) {
            fault(out, 401, "Invalid Action");
            return;
        }
        final String ua = h.containsKey("user-agent") ? h.get("user-agent") : "";
        final String act = action;
        final String svc = service;
        Object result;
        try {
            result = onPlayer(new Callable<Object>() {
                @Override
                public Object call() {
                    return act(svc, act, args, ua);
                }
            });
        } catch (Exception e) {
            Log.w(TAG, action + " failed: " + e);
            fault(out, 501, "Action Failed");
            return;
        }
        if (result instanceof Integer) {
            fault(out, (Integer) result, "Error");
            return;
        }
        @SuppressWarnings("unchecked")
        Map<String, String> outArgs = (Map<String, String>) result;
        StringBuilder x = new StringBuilder("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
                + "<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" "
                + "s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body>"
                + "<u:").append(action).append("Response xmlns:u=\"").append(service).append("\">");
        for (Map.Entry<String, String> e : outArgs.entrySet()) {
            x.append('<').append(e.getKey()).append('>').append(DlnaXml.esc(e.getValue()))
                    .append("</").append(e.getKey()).append('>');
        }
        x.append("</u:").append(action).append("Response></s:Body></s:Envelope>");
        respond(out, "200 OK", "text/xml; charset=\"utf-8\"", x.toString(), null);
    }

    private static void fault(OutputStream out, int code, String desc) throws IOException {
        String x = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
                + "<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" "
                + "s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><s:Fault>"
                + "<faultcode>s:Client</faultcode><faultstring>UPnPError</faultstring><detail>"
                + "<UPnPError xmlns=\"urn:schemas-upnp-org:control-1-0\"><errorCode>" + code
                + "</errorCode><errorDescription>" + desc + "</errorDescription></UPnPError>"
                + "</detail></s:Fault></s:Body></s:Envelope>";
        respond(out, "500 Internal Server Error", "text/xml; charset=\"utf-8\"", x, null);
    }

    private Object onPlayer(Callable<Object> c) throws Exception {
        FutureTask<Object> f = new FutureTask<>(c);
        player.handler.post(f);
        return f.get(5, TimeUnit.SECONDS);
    }

    /** Player thread. Returns the out arguments, or an Integer UPnP error code. */
    private Object act(String service, String action, Map<String, String> a, String ua) {
        Map<String, String> o = new LinkedHashMap<>();
        if (DlnaXml.AVT.equals(service)) {
            switch (action) {
                case "SetAVTransportURI": {
                    String u = val(a, "CurrentURI").trim();
                    if (u.isEmpty()) {
                        return 716;
                    }
                    userAgent = ua;
                    if (u.equals(uri) && SystemClock.elapsedRealtime() - advancedAt < 15000L
                            && player.hasStream()) {
                        // Some apps confirm the track that just took over gaplessly: keep it going.
                        Log.i(TAG, "SetAVTransportURI repeats the track already playing");
                        return o;
                    }
                    setUri(u, val(a, "CurrentURIMetaData"));
                    return o;
                }
                case "SetNextAVTransportURI":
                    nextUri = val(a, "NextURI").trim();
                    nextMeta = val(a, "NextURIMetaData");
                    Log.i(TAG, "SetNextAVTransportURI from " + appName(ua) + ": " + nextUri);
                    armNext();
                    return o;
                case "Play":
                    if (uri.isEmpty()) {
                        return 701;
                    }
                    if (!ua.isEmpty()) {
                        userAgent = ua;
                    }
                    play();
                    return o;
                case "Pause":
                    pause();
                    return o;
                case "Stop":
                    stopTransport();
                    return o;
                case "Seek": {
                    String unit = val(a, "Unit");
                    if ("REL_TIME".equals(unit) || "ABS_TIME".equals(unit)) {
                        long ms = parseTime(val(a, "Target"));
                        if (ms < 0L) {
                            return 711;
                        }
                        player.seek(ms);
                        lastActiveAt = SystemClock.elapsedRealtime();
                        publish();
                        changed();
                    }
                    return o;
                }
                case "Next":
                case "Previous":
                case "SetPlayMode":
                    return o;
                case "GetTransportInfo":
                    o.put("CurrentTransportState", state);
                    o.put("CurrentTransportStatus", status);
                    o.put("CurrentSpeed", "1");
                    return o;
                case "GetPositionInfo": {
                    boolean has = !uri.isEmpty();
                    o.put("Track", has ? "1" : "0");
                    o.put("TrackDuration", fmtTime(duration()));
                    o.put("TrackMetaData", meta.isEmpty() ? "NOT_IMPLEMENTED" : meta);
                    o.put("TrackURI", uri);
                    String rel = fmtTime(position());
                    o.put("RelTime", rel);
                    o.put("AbsTime", rel);
                    o.put("RelCount", "2147483647");
                    o.put("AbsCount", "2147483647");
                    return o;
                }
                case "GetMediaInfo":
                    o.put("NrTracks", uri.isEmpty() ? "0" : "1");
                    o.put("MediaDuration", fmtTime(duration()));
                    o.put("CurrentURI", uri);
                    o.put("CurrentURIMetaData", meta);
                    o.put("NextURI", nextUri);
                    o.put("NextURIMetaData", nextMeta);
                    o.put("PlayMedium", uri.isEmpty() ? "NONE" : "NETWORK");
                    o.put("RecordMedium", "NOT_IMPLEMENTED");
                    o.put("WriteStatus", "NOT_IMPLEMENTED");
                    return o;
                case "GetDeviceCapabilities":
                    o.put("PlayMedia", "NETWORK");
                    o.put("RecMedia", "NOT_IMPLEMENTED");
                    o.put("RecQualityModes", "NOT_IMPLEMENTED");
                    return o;
                case "GetTransportSettings":
                    o.put("PlayMode", "NORMAL");
                    o.put("RecQualityMode", "NOT_IMPLEMENTED");
                    return o;
                case "GetCurrentTransportActions":
                    o.put("Actions", actions());
                    return o;
                default:
                    return 401;
            }
        } else if (DlnaXml.RCS.equals(service)) {
            switch (action) {
                case "GetVolume":
                    o.put("CurrentVolume", String.valueOf(volume()));
                    return o;
                case "SetVolume": {
                    int v;
                    try {
                        v = Integer.parseInt(val(a, "DesiredVolume").trim());
                    } catch (NumberFormatException e) {
                        return 402;
                    }
                    setVolume(v);
                    return o;
                }
                case "GetMute":
                    o.put("CurrentMute", muted() ? "1" : "0");
                    return o;
                case "SetMute": {
                    String m = val(a, "DesiredMute").trim();
                    boolean on = "1".equals(m) || "true".equalsIgnoreCase(m);
                    audio.adjustStreamVolume(AudioManager.STREAM_MUSIC,
                            on ? AudioManager.ADJUST_MUTE : AudioManager.ADJUST_UNMUTE, 0);
                    return o;
                }
                case "ListPresets":
                    o.put("CurrentPresetNameList", "FactoryDefaults");
                    return o;
                case "SelectPreset":
                    return o;
                default:
                    return 401;
            }
        } else {
            switch (action) {
                case "GetProtocolInfo":
                    o.put("Source", "");
                    o.put("Sink", DlnaXml.SINK);
                    return o;
                case "GetCurrentConnectionIDs":
                    o.put("ConnectionIDs", "0");
                    return o;
                case "GetCurrentConnectionInfo":
                    o.put("RcsID", "0");
                    o.put("AVTransportID", "0");
                    o.put("ProtocolInfo", "");
                    o.put("PeerConnectionManager", "");
                    o.put("PeerConnectionID", "-1");
                    o.put("Direction", "Input");
                    o.put("Status", "OK");
                    return o;
                default:
                    return 401;
            }
        }
    }

    private static String val(Map<String, String> a, String k) {
        String v = a.get(k);
        return v == null ? "" : v;
    }

    // ---- transport (player thread) --------------------------------------------------------

    private void setUri(String u, String m) {
        boolean newSession = !np.session;
        uri = u;
        meta = m == null ? "" : m;
        nextUri = "";
        nextMeta = "";
        status = "OK";
        if (newSession) {
            sessionVolumeSeen = false;
        }
        readMeta(meta);
        durationMs = metaDuration(meta);
        // 网易云 changes track with SetAVTransportURI alone: keep playing if we were.
        loadedGen = player.load(u, playIntent);
        state = playIntent ? "TRANSITIONING" : "STOPPED";
        lastActiveAt = SystemClock.elapsedRealtime();
        np.positionMs = 0L;
        np.positionAt = SystemClock.elapsedRealtime();
        Log.i(TAG, "SetAVTransportURI (" + (playIntent ? "plays" : "waits") + "): " + np.title + " / " + u);
        publish();
        changed();
    }

    private void play() {
        playIntent = true;
        lastActiveAt = SystemClock.elapsedRealtime();
        if (!player.hasStream()) {
            loadedGen = player.load(uri, true); // stopped or finished: start again
            state = "TRANSITIONING";
        } else {
            player.play();
            state = player.isPlaying() ? "PLAYING" : "TRANSITIONING";
        }
        publish();
        changed();
    }

    private void pause() {
        playIntent = false;
        player.pause();
        if (!uri.isEmpty()) {
            state = "PAUSED_PLAYBACK";
        }
        lastActiveAt = SystemClock.elapsedRealtime();
        publish();
        changed();
    }

    private void stopTransport() {
        playIntent = false;
        player.release();
        state = uri.isEmpty() ? "NO_MEDIA_PRESENT" : "STOPPED";
        lastActiveAt = SystemClock.elapsedRealtime();
        np.positionMs = 0L;
        np.positionAt = SystemClock.elapsedRealtime();
        publish();
        changed();
    }

    /** The screen's buttons. */
    private void localCommand(String cmd) {
        if (uri.isEmpty()) {
            return;
        }
        switch (cmd) {
            case "play":
                play();
                break;
            case "pause":
                pause();
                break;
            case "playpause":
                if ("PLAYING".equals(state) || "TRANSITIONING".equals(state)) {
                    pause();
                } else {
                    play();
                }
                break;
            default:
                break; // next / previous: the phone keeps the queue
        }
    }

    private long position() {
        return player.position();
    }

    private long duration() {
        long d = player.duration();
        return d > 0L ? d : durationMs;
    }

    private String actions() {
        if (uri.isEmpty()) {
            return "";
        }
        if ("PLAYING".equals(state) || "TRANSITIONING".equals(state)) {
            return "Pause,Stop,Seek";
        }
        return "Play,Stop,Seek";
    }

    @Override
    public void onPlayerState(int gen, boolean playing, boolean prepared, long dur, long pos) {
        if (gen != loadedGen) {
            return;
        }
        if (playing) {
            state = prepared ? "PLAYING" : "TRANSITIONING";
            lastActiveAt = SystemClock.elapsedRealtime();
        } else if ("PLAYING".equals(state) || "TRANSITIONING".equals(state) && prepared) {
            state = "PAUSED_PLAYBACK"; // paused here, or for XiaoAi talking
        }
        if (dur > 0L) {
            durationMs = dur;
        }
        np.positionMs = pos;
        np.positionAt = SystemClock.elapsedRealtime();
        publish();
        changed();
    }

    @Override
    public void onCompleted(int gen) {
        if (gen != loadedGen) {
            return; // the end of an older stream
        }
        if (!nextUri.isEmpty()) {
            String u = nextUri, m = nextMeta;
            playIntent = true;
            setUri(u, m);
            return;
        }
        // Keep the URI: Play starts it again (网易云 sends Play after the end for repeat-one).
        playIntent = false;
        player.release();
        state = "STOPPED";
        lastActiveAt = SystemClock.elapsedRealtime();
        np.positionMs = 0L;
        np.positionAt = SystemClock.elapsedRealtime();
        publish();
        changed();
    }

    /** How long before the end the next track starts buffering (so it is ready, but not held for minutes). */
    private static final long PRELOAD_LEAD_MS = 25000L;

    /** Player thread. Buffers the queued next track once the current one is near its end. */
    private void armNext() {
        if (nextUri.isEmpty()) {
            if (player.preloaded() != null) {
                player.preload(null);
            }
            return;
        }
        if (nextUri.equals(player.preloaded()) || !player.hasStream()) {
            return;
        }
        long d = player.duration();
        if (d <= 0L || d - player.position() <= PRELOAD_LEAD_MS) {
            player.preload(nextUri);
        }
    }

    private long advancedAt;

    @Override
    public void onAdvanced(int gen, boolean ready) {
        advancedAt = SystemClock.elapsedRealtime();
        uri = nextUri;
        meta = nextMeta;
        nextUri = "";
        nextMeta = "";
        loadedGen = gen;
        status = "OK";
        playIntent = true;
        readMeta(meta);
        durationMs = metaDuration(meta);
        state = ready ? "PLAYING" : "TRANSITIONING";
        lastActiveAt = SystemClock.elapsedRealtime();
        np.positionMs = 0L;
        np.positionAt = SystemClock.elapsedRealtime();
        Log.i(TAG, "next track (" + (ready ? "gapless" : "still buffering") + "): " + np.title);
        publish();
        changed();
    }

    @Override
    public void onError(int gen, String what) {
        if (gen != loadedGen) {
            return;
        }
        playIntent = false;
        player.release();
        state = "STOPPED";
        status = "ERROR_OCCURRED";
        publish();
        changed();
    }

    @Override
    public void onFocusLost() {
        playIntent = false;
        if (!uri.isEmpty()) {
            state = "PAUSED_PLAYBACK";
        }
        publish();
        changed();
    }

    private final Runnable tick = new Runnable() {
        @Override
        public void run() {
            if (np.session && !np.playing) {
                publish(); // a paused or stopped cast times out
            }
            armNext();
            expireSubs();
            if (running) {
                player.handler.postDelayed(this, 3000L);
            }
        }
    };

    // ---- what the screen shows ------------------------------------------------------------

    private void publish() {
        long now = SystemClock.elapsedRealtime();
        boolean playing = "PLAYING".equals(state) || "TRANSITIONING".equals(state) && playIntent;
        boolean session;
        if (uri.isEmpty()) {
            session = false;
        } else if (playing) {
            session = true;
        } else if ("PAUSED_PLAYBACK".equals(state) || "TRANSITIONING".equals(state)) {
            session = now - lastActiveAt < PAUSED_SESSION_MS;
        } else {
            session = now - lastActiveAt < STOPPED_SESSION_MS;
        }
        if (np.session && !session) {
            np.endedAt = now;
        } else if (session) {
            np.endedAt = 0L;
        }
        if (playing && !np.playing) {
            np.positionMs = position();
            np.positionAt = now;
        } else if (!playing && np.playing) {
            np.positionMs = np.positionNow();
            np.positionAt = now;
        }
        np.session = session;
        np.playing = playing;
        np.durationMs = duration();
        np.sender = appName(userAgent);
        AirPlay.update(AirPlay.DLNA, np.copy());
    }

    /** The casting app, from its User-Agent. */
    static String appName(String ua) {
        String u = ua == null ? "" : ua.toLowerCase(Locale.ROOT);
        if (u.contains("netease") || u.contains("cloudmusic") || u.contains("orpheus")) {
            return "网易云音乐";
        }
        if (u.contains("qqmusic") || u.contains("qplay")) {
            return "QQ 音乐";
        }
        if (u.contains("kugou")) {
            return "酷狗音乐";
        }
        if (u.contains("kuwo")) {
            return "酷我音乐";
        }
        if (u.contains("bili")) {
            return "哔哩哔哩";
        }
        if (u.contains("ximalaya")) {
            return "喜马拉雅";
        }
        return "手机";
    }

    private void readMeta(String didl) {
        String title = "", artist = "", album = "", art = "";
        if (didl != null && didl.contains("<")) {
            try {
                XmlPullParser p = Xml.newPullParser();
                p.setInput(new java.io.StringReader(didl));
                String tag = null;
                for (int ev = p.getEventType(); ev != XmlPullParser.END_DOCUMENT; ev = p.next()) {
                    if (ev == XmlPullParser.START_TAG) {
                        String n = p.getName();
                        int c = n.indexOf(':');
                        tag = c >= 0 ? n.substring(c + 1) : n;
                    } else if (ev == XmlPullParser.TEXT && tag != null) {
                        String t = p.getText().trim();
                        if (t.isEmpty()) {
                            continue;
                        }
                        switch (tag) {
                            case "title":
                                if (title.isEmpty()) {
                                    title = t;
                                }
                                break;
                            case "artist":
                                if (artist.isEmpty()) {
                                    artist = t;
                                }
                                break;
                            case "creator":
                                if (artist.isEmpty()) {
                                    artist = t;
                                }
                                break;
                            case "album":
                                if (album.isEmpty()) {
                                    album = t;
                                }
                                break;
                            case "albumArtURI":
                                if (art.isEmpty()) {
                                    art = t;
                                }
                                break;
                            default:
                                break;
                        }
                    } else if (ev == XmlPullParser.END_TAG) {
                        tag = null;
                    }
                }
            } catch (Exception e) {
                Log.w(TAG, "metadata: " + e);
            }
        }
        boolean newTitle = !title.equals(np.title);
        np.title = title;
        np.artist = artist;
        np.album = album;
        if (art.isEmpty() && newTitle) {
            np.artVersion++; // no cover: the sleeve shows the title's first character
        }
        if (!art.equals(artUrl)) {
            artUrl = art;
            np.art = null;
            np.artColor = 0;
            np.artVersion++;
            if (!art.isEmpty()) {
                fetchArt(art);
            }
        }
    }

    /** The res@duration of the metadata ("0:03:45.000"), or 0. */
    private static long metaDuration(String didl) {
        if (didl == null) {
            return 0L;
        }
        java.util.regex.Matcher m = java.util.regex.Pattern.compile("duration=\"([0-9:.]+)\"").matcher(didl);
        return m.find() ? Math.max(0L, parseTime(m.group(1))) : 0L;
    }

    private void fetchArt(final String url) {
        thread("dlna-art", new Runnable() {
            @Override
            public void run() {
                final Bitmap[] art = {null};
                final int[] color = {0};
                HttpURLConnection c = null;
                try {
                    c = (HttpURLConnection) new URL(url).openConnection();
                    c.setConnectTimeout(5000);
                    c.setReadTimeout(8000);
                    c.setInstanceFollowRedirects(true);
                    byte[] d = readAll(c.getInputStream(), 4 << 20);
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
                        Bitmap sq = Bitmap.createBitmap(raw, (raw.getWidth() - side) / 2,
                                (raw.getHeight() - side) / 2, side, side);
                        art[0] = side > 320 ? Bitmap.createScaledBitmap(sq, 320, 320, true) : sq;
                        color[0] = Bitmap.createScaledBitmap(art[0], 1, 1, true).getPixel(0, 0) | 0xFF000000;
                    }
                } catch (Exception e) {
                    Log.w(TAG, "cover art: " + e);
                } finally {
                    if (c != null) {
                        c.disconnect();
                    }
                }
                if (art[0] == null) {
                    return;
                }
                player.handler.post(new Runnable() {
                    @Override
                    public void run() {
                        if (url.equals(artUrl)) {
                            np.art = art[0];
                            np.artColor = color[0];
                            np.artVersion++;
                            publish();
                        }
                    }
                });
            }
        });
    }

    private static byte[] readAll(InputStream in, int max) throws IOException {
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        byte[] b = new byte[16384];
        int n;
        while ((n = in.read(b)) >= 0) {
            o.write(b, 0, n);
            if (o.size() > max) {
                throw new IOException("too big");
            }
        }
        in.close();
        return o.toByteArray();
    }

    static long parseTime(String s) {
        if (s == null) {
            return -1L;
        }
        s = s.trim();
        if (s.isEmpty()) {
            return -1L;
        }
        try {
            String[] p = s.split(":");
            double secs = 0;
            for (String x : p) {
                secs = secs * 60 + Double.parseDouble(x);
            }
            return Math.round(secs * 1000);
        } catch (NumberFormatException e) {
            return -1L;
        }
    }

    static String fmtTime(long ms) {
        long s = Math.max(0L, ms) / 1000L;
        return String.format(Locale.US, "%d:%02d:%02d", s / 3600, (s / 60) % 60, s % 60);
    }

    // ---- volume ---------------------------------------------------------------------------

    private int volume() {
        int max = Math.max(1, audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC));
        return Math.round(audio.getStreamVolume(AudioManager.STREAM_MUSIC) * 100f / max);
    }

    private boolean muted() {
        try {
            return audio.isStreamMute(AudioManager.STREAM_MUSIC);
        } catch (RuntimeException e) {
            return false;
        }
    }

    /** A cast's first volume is capped at 30 % (some apps send their own 100 % on connect). */
    private void setVolume(int v) {
        v = Math.max(0, Math.min(100, v));
        if (!sessionVolumeSeen) {
            sessionVolumeSeen = true;
            v = Math.min(v, 30);
        }
        int max = audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC);
        int idx = Math.round(v * max / 100f);
        if (v > 0 && idx == 0) {
            idx = 1;
        }
        audio.setStreamVolume(AudioManager.STREAM_MUSIC, idx, 0);
    }

    private final BroadcastReceiver volumeReceiver = new BroadcastReceiver() {
        @Override
        public void onReceive(Context c, Intent i) {
            if (i.getIntExtra("android.media.EXTRA_VOLUME_STREAM_TYPE", -1) == AudioManager.STREAM_MUSIC
                    && !subs.isEmpty()) {
                notifyService(DlnaXml.RCS);
            }
        }
    };

    // ---- GENA eventing ----------------------------------------------------------------------

    private void subscribe(String service, Map<String, String> h, OutputStream out) throws IOException {
        String sid = h.get("sid");
        long timeout = 1800;
        String t = h.get("timeout");
        if (t != null && t.toLowerCase(Locale.ROOT).startsWith("second-")) {
            try {
                timeout = Math.max(60, Math.min(7200, Long.parseLong(t.substring(7).trim())));
            } catch (NumberFormatException ignored) {
            }
        }
        long expires = SystemClock.elapsedRealtime() + timeout * 1000L;
        Map<String, String> extra = new LinkedHashMap<>();
        if (sid != null) {
            Sub s = subs.get(sid);
            if (s == null) {
                respond(out, "412 Precondition Failed", null, "", null);
                return;
            }
            s.expiresAt = expires;
        } else {
            String cb = h.get("callback");
            if (cb == null) {
                respond(out, "412 Precondition Failed", null, "", null);
                return;
            }
            List<String> urls = new ArrayList<>();
            java.util.regex.Matcher m = java.util.regex.Pattern.compile("<([^>]+)>").matcher(cb);
            while (m.find()) {
                urls.add(m.group(1));
            }
            if (urls.isEmpty()) {
                respond(out, "412 Precondition Failed", null, "", null);
                return;
            }
            sid = "uuid:" + java.util.UUID.randomUUID();
            final Sub s = new Sub(sid, service, urls, expires);
            subs.put(sid, s);
            // The initial event, after the response is out.
            eventsOut.execute(new Runnable() {
                @Override
                public void run() {
                    sleep(200L);
                    sendEvent(s);
                }
            });
        }
        extra.put("SID", sid);
        extra.put("TIMEOUT", "Second-" + timeout);
        respond(out, "200 OK", null, "", extra);
    }

    private void expireSubs() {
        long now = SystemClock.elapsedRealtime();
        synchronized (subs) {
            for (Iterator<Sub> it = subs.values().iterator(); it.hasNext(); ) {
                if (it.next().expiresAt < now) {
                    it.remove();
                }
            }
        }
    }

    /** The transport changed: tell AVTransport subscribers. */
    private void changed() {
        if (!subs.isEmpty()) {
            notifyService(DlnaXml.AVT);
        }
    }

    private void notifyService(final String service) {
        final List<Sub> to = new ArrayList<>();
        synchronized (subs) {
            for (Sub s : subs.values()) {
                if (s.service.equals(service)) {
                    to.add(s);
                }
            }
        }
        if (to.isEmpty()) {
            return;
        }
        try {
            eventsOut.execute(new Runnable() {
                @Override
                public void run() {
                    for (Sub s : to) {
                        sendEvent(s);
                    }
                }
            });
        } catch (java.util.concurrent.RejectedExecutionException ignored) {
        }
    }

    /** Events thread. */
    private void sendEvent(Sub s) {
        String props;
        try {
            props = (String) onPlayer(eventProps(s.service));
        } catch (Exception e) {
            return;
        }
        String body = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
                + "<e:propertyset xmlns:e=\"urn:schemas-upnp-org:event-1-0\">" + props + "</e:propertyset>";
        byte[] b = body.getBytes(StandardCharsets.UTF_8);
        int seq;
        synchronized (s) {
            seq = s.seq++;
        }
        for (String cb : s.callbacks) {
            // Raw HTTP: HttpURLConnection has no NOTIFY method.
            Socket sock = new Socket();
            try {
                URL u = new URL(cb);
                int p = u.getPort() > 0 ? u.getPort() : 80;
                sock.connect(new InetSocketAddress(u.getHost(), p), 3000);
                sock.setSoTimeout(3000);
                String path = u.getFile().isEmpty() ? "/" : u.getFile();
                String head = "NOTIFY " + path + " HTTP/1.1\r\n"
                        + "HOST: " + u.getHost() + ":" + p + "\r\n"
                        + "CONTENT-TYPE: text/xml; charset=\"utf-8\"\r\n"
                        + "NT: upnp:event\r\n"
                        + "NTS: upnp:propchange\r\n"
                        + "SID: " + s.sid + "\r\n"
                        + "SEQ: " + seq + "\r\n"
                        + "CONTENT-LENGTH: " + b.length + "\r\n"
                        + "Connection: close\r\n\r\n";
                OutputStream o = sock.getOutputStream();
                o.write(head.getBytes(StandardCharsets.UTF_8));
                o.write(b);
                o.flush();
                byte[] r = new byte[12];
                int n = sock.getInputStream().read(r);
                if (n >= 12 && new String(r, 0, 12, StandardCharsets.US_ASCII).contains(" 2")) {
                    return;
                }
            } catch (Exception e) {
                // try the next callback
            } finally {
                closeQuietly(sock);
            }
        }
    }

    private Callable<Object> eventProps(final String service) {
        return new Callable<Object>() {
            @Override
            public Object call() {
                if (DlnaXml.CMS.equals(service)) {
                    return "<e:property><SourceProtocolInfo></SourceProtocolInfo></e:property>"
                            + "<e:property><SinkProtocolInfo>" + DlnaXml.esc(DlnaXml.SINK) + "</SinkProtocolInfo></e:property>"
                            + "<e:property><CurrentConnectionIDs>0</CurrentConnectionIDs></e:property>";
                }
                String ev;
                if (DlnaXml.RCS.equals(service)) {
                    ev = "<Event xmlns=\"urn:schemas-upnp-org:metadata-1-0/RCS/\"><InstanceID val=\"0\">"
                            + "<Volume channel=\"Master\" val=\"" + volume() + "\"/>"
                            + "<Mute channel=\"Master\" val=\"" + (muted() ? 1 : 0) + "\"/>"
                            + "</InstanceID></Event>";
                } else {
                    ev = "<Event xmlns=\"urn:schemas-upnp-org:metadata-1-0/AVT/\"><InstanceID val=\"0\">"
                            + "<TransportState val=\"" + state + "\"/>"
                            + "<TransportStatus val=\"" + status + "\"/>"
                            + "<TransportPlaySpeed val=\"1\"/>"
                            + "<NumberOfTracks val=\"" + (uri.isEmpty() ? 0 : 1) + "\"/>"
                            + "<CurrentTrack val=\"" + (uri.isEmpty() ? 0 : 1) + "\"/>"
                            + "<AVTransportURI val=\"" + DlnaXml.esc(uri) + "\"/>"
                            + "<CurrentTrackURI val=\"" + DlnaXml.esc(uri) + "\"/>"
                            + "<CurrentTrackDuration val=\"" + fmtTime(duration()) + "\"/>"
                            + "<CurrentMediaDuration val=\"" + fmtTime(duration()) + "\"/>"
                            + "<CurrentTransportActions val=\"" + actions() + "\"/>"
                            + "<PlaybackStorageMedium val=\"" + (uri.isEmpty() ? "NONE" : "NETWORK") + "\"/>"
                            + "</InstanceID></Event>";
                }
                return "<e:property><LastChange>" + DlnaXml.esc(ev) + "</LastChange></e:property>";
            }
        };
    }
}
