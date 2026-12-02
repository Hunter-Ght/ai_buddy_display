package com.lx04.aicompanion;

import android.app.ActivityManager;
import android.content.Context;
import android.net.wifi.WifiInfo;
import android.net.wifi.WifiManager;
import android.os.Build;

import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.InterfaceAddress;
import java.net.NetworkInterface;
import java.net.URLEncoder;
import java.util.ArrayList;
import java.util.Enumeration;
import java.util.List;

/**
 * Pure-Android network & device diagnostics helpers for LX04.
 */
public final class NetworkUtils {
    private NetworkUtils() {
    }

    public static String getDeviceModel() {
        String model = Build.MODEL;
        if (model == null || model.trim().isEmpty()) {
            return "LX04";
        }
        return model.trim();
    }

    @SuppressWarnings("deprecation")
    public static String getLocalIpv4(Context context) {
        // First try active non-loopback IPv4 from network interfaces (prefers wlan0/eth0)
        String fallback = null;
        try {
            Enumeration<NetworkInterface> ifaces = NetworkInterface.getNetworkInterfaces();
            while (ifaces != null && ifaces.hasMoreElements()) {
                NetworkInterface nif = ifaces.nextElement();
                if (!nif.isUp() || nif.isLoopback() || nif.isVirtual()) {
                    continue;
                }
                String name = nif.getName() == null ? "" : nif.getName().toLowerCase();
                Enumeration<InetAddress> addrs = nif.getInetAddresses();
                while (addrs.hasMoreElements()) {
                    InetAddress addr = addrs.nextElement();
                    if (addr instanceof Inet4Address && !addr.isLoopbackAddress()) {
                        String ip = addr.getHostAddress();
                        if (ip == null || ip.startsWith("169.254.")) {
                            continue;
                        }
                        if (name.startsWith("wlan") || name.startsWith("eth")) {
                            return ip;
                        }
                        if (fallback == null) {
                            fallback = ip;
                        }
                    }
                }
            }
        } catch (Exception ignored) {
        }
        if (fallback != null) {
            return fallback;
        }
        // Fallback to WifiManager ipAddress
        try {
            WifiManager wm = (WifiManager) context.getApplicationContext().getSystemService(Context.WIFI_SERVICE);
            if (wm != null) {
                WifiInfo info = wm.getConnectionInfo();
                if (info != null) {
                    int ipInt = info.getIpAddress();
                    if (ipInt != 0) {
                        return (ipInt & 0xff) + "."
                                + ((ipInt >> 8) & 0xff) + "."
                                + ((ipInt >> 16) & 0xff) + "."
                                + ((ipInt >> 24) & 0xff);
                    }
                }
            }
        } catch (Exception ignored) {
        }
        return "";
    }

    public static List<InetAddress> getBroadcastAddresses() {
        List<InetAddress> list = new ArrayList<>();
        try {
            Enumeration<NetworkInterface> ifaces = NetworkInterface.getNetworkInterfaces();
            while (ifaces != null && ifaces.hasMoreElements()) {
                NetworkInterface nif = ifaces.nextElement();
                if (!nif.isUp() || nif.isLoopback()) {
                    continue;
                }
                for (InterfaceAddress ia : nif.getInterfaceAddresses()) {
                    InetAddress bcast = ia.getBroadcast();
                    if (bcast instanceof Inet4Address && !list.contains(bcast)) {
                        list.add(bcast);
                    }
                }
            }
        } catch (Exception ignored) {
        }
        try {
            InetAddress global = InetAddress.getByName("255.255.255.255");
            if (!list.contains(global)) {
                list.add(global);
            }
        } catch (Exception ignored) {
        }
        return list;
    }

    @SuppressWarnings("deprecation")
    public static int getWifiRssi(Context context) {
        try {
            WifiManager wm = (WifiManager) context.getApplicationContext().getSystemService(Context.WIFI_SERVICE);
            if (wm != null) {
                WifiInfo info = wm.getConnectionInfo();
                if (info != null) {
                    int rssi = info.getRssi();
                    if (rssi > -127 && rssi < 0) {
                        return rssi;
                    }
                }
            }
        } catch (Exception ignored) {
        }
        return 0;
    }

    public static int getFreeRamMb(Context context) {
        try {
            ActivityManager am = (ActivityManager) context.getApplicationContext().getSystemService(Context.ACTIVITY_SERVICE);
            if (am != null) {
                ActivityManager.MemoryInfo mi = new ActivityManager.MemoryInfo();
                am.getMemoryInfo(mi);
                return (int) (mi.availMem / (1024L * 1024L));
            }
        } catch (Exception ignored) {
        }
        return 0;
    }

    public static String urlEncode(String s) {
        if (s == null) {
            return "";
        }
        try {
            return URLEncoder.encode(s, "UTF-8");
        } catch (Exception e) {
            return s;
        }
    }

    public static boolean isValidHostInput(String raw) {
        if (raw == null) {
            return false;
        }
        String s = raw.trim();
        if (s.isEmpty() || s.length() > 128) {
            return false;
        }
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            boolean ok = (c >= '0' && c <= '9')
                    || (c >= 'a' && c <= 'z')
                    || (c >= 'A' && c <= 'Z')
                    || c == '.' || c == '-' || c == ':';
            if (!ok) {
                return false;
            }
        }
        return true;
    }
}
