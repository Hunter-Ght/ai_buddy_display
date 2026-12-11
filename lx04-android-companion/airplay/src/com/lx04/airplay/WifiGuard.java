package com.lx04.airplay;

import android.content.Context;
import android.net.wifi.SupplicantState;
import android.net.wifi.WifiInfo;
import android.net.wifi.WifiManager;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.SystemClock;
import android.util.Log;

/**
 * Keeps the speaker on Wi-Fi. Its Wi-Fi stack can get stuck after the router rejects a few
 * association attempts: wpa_supplicant keeps backing off and never gets back on, though the
 * router is right there (seen: ASSOC-REJECT status 65522 four times, then "temp-disabled" for
 * good). Phones then can't find it for AirPlay or DLNA, while everything over USB looks fine.
 * Turning Wi-Fi off and on clears it at once.
 *
 * <p>So: Wi-Fi on but not connected for {@link #FIRST_MS}, toggle it (as root, through the
 * local adbd); still not connected, try again after 6, 12, then every 30 minutes. Wi-Fi turned
 * off on purpose is left alone, and a working connection resets everything.
 */
final class WifiGuard {
    private static final String TAG = "LX04Wifi";
    private static final long CHECK_MS = 30_000L;
    private static final long FIRST_MS = 3 * 60_000L;
    private static final long MAX_MS = 30 * 60_000L;

    private final WifiManager wifi;
    private final HandlerThread thread = new HandlerThread("wifi-guard");
    private final Handler handler;
    private long downSince = -1L;
    private long nextKickAt = -1L;
    private long wait = FIRST_MS;
    private volatile boolean running;

    WifiGuard(Context context) {
        wifi = (WifiManager) context.getApplicationContext().getSystemService(Context.WIFI_SERVICE);
        thread.start();
        handler = new Handler(thread.getLooper());
    }

    void start() {
        running = true;
        handler.postDelayed(check, CHECK_MS);
    }

    void stop() {
        running = false;
        handler.removeCallbacksAndMessages(null);
        thread.quitSafely();
    }

    private boolean connected() {
        WifiInfo info = wifi.getConnectionInfo();
        return info != null && info.getSupplicantState() == SupplicantState.COMPLETED && info.getIpAddress() != 0;
    }

    private final Runnable check = new Runnable() {
        @Override
        public void run() {
            if (!running) {
                return;
            }
            try {
                step();
            } catch (RuntimeException e) {
                Log.w(TAG, "check failed: " + e);
            }
            handler.postDelayed(this, CHECK_MS);
        }
    };

    private void step() {
        long now = SystemClock.elapsedRealtime();
        if (wifi == null || !wifi.isWifiEnabled() || connected()) {
            if (downSince >= 0L && wifi != null && wifi.isWifiEnabled()) {
                Log.i(TAG, "back on Wi-Fi after " + (now - downSince) / 1000L + " s");
            }
            downSince = -1L;
            nextKickAt = -1L;
            wait = FIRST_MS;
            return;
        }
        if (downSince < 0L) {
            downSince = now;
            nextKickAt = now + FIRST_MS;
            return;
        }
        if (now < nextKickAt) {
            return;
        }
        Log.i(TAG, "Wi-Fi on but not connected for " + (now - downSince) / 1000L + " s: restarting it");
        String out = RootShell.run("svc wifi disable; sleep 2; svc wifi enable; echo ok", 15_000);
        if (out == null) {
            // No root shell: the app may at least ask for a reconnect.
            wifi.reconnect();
        }
        wait = Math.min(MAX_MS, wait * 2L);
        nextKickAt = now + wait;
    }
}
