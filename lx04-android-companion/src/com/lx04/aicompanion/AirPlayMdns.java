package com.lx04.aicompanion;

import android.content.Context;
import android.net.nsd.NsdManager;
import android.net.nsd.NsdServiceInfo;
import android.util.Log;

import java.net.HttpURLConnection;
import java.net.InetAddress;
import java.net.URL;
import java.util.HashMap;
import java.util.Map;

/**
 * Bonjour for the AirPlay receiver, through Android's own mDNS responder:
 * publishes the services Shairport Sync hands over ("svrg" metadata), and finds the sender's
 * DACP remote-control port for classic AirPlay sessions.
 */
final class AirPlayMdns {
    private static final String TAG = AirPlayService.TAG;

    private final NsdManager nsd;
    /** Service type → its live registration. */
    private final Map<String, NsdManager.RegistrationListener> registered = new HashMap<>();

    private NsdManager.DiscoveryListener dacpDiscovery;
    private String dacpWanted = "";
    private InetAddress dacpHost;
    private int dacpPort;
    private String dacpFor = "";
    private String pendingCommand;
    private String pendingRemote;
    private boolean resolving;

    AirPlayMdns(Context context) {
        nsd = (NsdManager) context.getApplicationContext().getSystemService(Context.NSD_SERVICE);
    }

    /** One "svrg" payload: service=, name=, port=, then txt= lines. Replaces that type's record. */
    synchronized void register(String payload) {
        String type = null, name = null;
        int port = 0;
        NsdServiceInfo info = new NsdServiceInfo();
        for (String line : payload.split("\n")) {
            int eq = line.indexOf('=');
            if (eq <= 0) {
                continue;
            }
            String k = line.substring(0, eq), v = line.substring(eq + 1);
            if ("service".equals(k)) {
                type = v;
            } else if ("name".equals(k)) {
                name = v;
            } else if ("port".equals(k)) {
                port = Integer.parseInt(v.trim());
            } else if ("txt".equals(k)) {
                int e2 = v.indexOf('=');
                try {
                    if (e2 > 0) {
                        info.setAttribute(v.substring(0, e2), v.substring(e2 + 1));
                    } else {
                        info.setAttribute(v, (String) null);
                    }
                } catch (IllegalArgumentException ex) {
                    Log.w(TAG, "TXT record skipped: " + v);
                }
            }
        }
        if (type == null || name == null || port <= 0) {
            return;
        }
        unregister(type);
        info.setServiceName(name);
        info.setServiceType(type);
        info.setPort(port);
        final String t = type;
        NsdManager.RegistrationListener l = new NsdManager.RegistrationListener() {
            @Override
            public void onServiceRegistered(NsdServiceInfo s) {
                Log.i(TAG, "advertising " + s.getServiceName() + " (" + t + ")");
            }

            @Override
            public void onRegistrationFailed(NsdServiceInfo s, int err) {
                Log.w(TAG, "advertising " + t + " failed: " + err);
                synchronized (AirPlayMdns.this) {
                    if (registered.get(t) == this) {
                        registered.remove(t);
                    }
                }
            }

            @Override
            public void onServiceUnregistered(NsdServiceInfo s) {
            }

            @Override
            public void onUnregistrationFailed(NsdServiceInfo s, int err) {
            }
        };
        registered.put(type, l);
        nsd.registerService(info, NsdManager.PROTOCOL_DNS_SD, l);
    }

    private void unregister(String type) {
        NsdManager.RegistrationListener old = registered.remove(type);
        if (old != null) {
            try {
                nsd.unregisterService(old);
            } catch (IllegalArgumentException ignored) {
            }
        }
    }

    synchronized void unregisterAll() {
        for (String t : registered.keySet().toArray(new String[0])) {
            unregister(t);
        }
        stopDacpDiscovery();
    }

    // ---- DACP (classic AirPlay remote control) -------------------------------------------

    /** Sends {@code cmd} ("playpause", "nextitem"…) to the sender of a classic session. */
    synchronized void dacp(String dacpId, String activeRemote, String clientIp, String cmd) {
        if (dacpId.isEmpty() || activeRemote.isEmpty()) {
            return;
        }
        if (dacpId.equals(dacpFor) && dacpHost != null) {
            fire(dacpHost, dacpPort, activeRemote, cmd);
            return;
        }
        pendingCommand = cmd;
        pendingRemote = activeRemote;
        dacpWanted = dacpId;
        startDacpDiscovery();
    }

    private void startDacpDiscovery() {
        if (dacpDiscovery != null) {
            return;
        }
        dacpDiscovery = new NsdManager.DiscoveryListener() {
            @Override
            public void onStartDiscoveryFailed(String t, int err) {
                synchronized (AirPlayMdns.this) {
                    dacpDiscovery = null;
                }
            }

            @Override
            public void onStopDiscoveryFailed(String t, int err) {
            }

            @Override
            public void onDiscoveryStarted(String t) {
            }

            @Override
            public void onDiscoveryStopped(String t) {
            }

            @Override
            public void onServiceFound(NsdServiceInfo s) {
                resolveIfWanted(s);
            }

            @Override
            public void onServiceLost(NsdServiceInfo s) {
            }
        };
        nsd.discoverServices("_dacp._tcp", NsdManager.PROTOCOL_DNS_SD, dacpDiscovery);
    }

    private synchronized void stopDacpDiscovery() {
        if (dacpDiscovery != null) {
            try {
                nsd.stopServiceDiscovery(dacpDiscovery);
            } catch (IllegalArgumentException ignored) {
            }
            dacpDiscovery = null;
        }
    }

    private synchronized void resolveIfWanted(NsdServiceInfo s) {
        if (resolving || !s.getServiceName().equalsIgnoreCase("iTunes_Ctrl_" + dacpWanted)) {
            return;
        }
        resolving = true;
        final String id = dacpWanted;
        nsd.resolveService(s, new NsdManager.ResolveListener() {
            @Override
            public void onResolveFailed(NsdServiceInfo info, int err) {
                synchronized (AirPlayMdns.this) {
                    resolving = false;
                }
            }

            @Override
            public void onServiceResolved(NsdServiceInfo info) {
                String cmd, remote;
                synchronized (AirPlayMdns.this) {
                    resolving = false;
                    dacpHost = info.getHost();
                    dacpPort = info.getPort();
                    dacpFor = id;
                    cmd = pendingCommand;
                    remote = pendingRemote;
                    pendingCommand = null;
                }
                stopDacpDiscovery();
                if (cmd != null) {
                    fire(info.getHost(), info.getPort(), remote, cmd);
                }
            }
        });
    }

    private static void fire(final InetAddress host, final int port, final String remote, final String cmd) {
        new Thread(new Runnable() {
            @Override
            public void run() {
                HttpURLConnection c = null;
                try {
                    String h = host.getHostAddress();
                    if (h.contains(":")) {
                        int pct = h.indexOf('%');
                        h = "[" + (pct > 0 ? h.substring(0, pct) : h) + "]";
                    }
                    URL u = new URL("http://" + h + ":" + port + "/ctrl-int/1/" + cmd);
                    c = (HttpURLConnection) u.openConnection();
                    c.setConnectTimeout(2000);
                    c.setReadTimeout(2000);
                    c.setRequestProperty("Active-Remote", remote);
                    int code = c.getResponseCode();
                    Log.i(TAG, "DACP " + cmd + " → " + code);
                } catch (Exception e) {
                    Log.w(TAG, "DACP " + cmd + " failed: " + e);
                } finally {
                    if (c != null) {
                        c.disconnect();
                    }
                }
            }
        }, "airplay-dacp").start();
    }
}
