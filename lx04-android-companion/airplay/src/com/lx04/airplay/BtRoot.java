package com.lx04.airplay;

import android.bluetooth.BluetoothAdapter;
import android.os.Looper;

import java.lang.reflect.Method;

/**
 * Run as root through {@code app_process} (see {@link BtSink#setScanMode}): Bluetooth calls an app
 * may not make itself. Root passes Bluetooth's privilege checks.
 *
 * <pre>CLASSPATH=&lt;this apk&gt; app_process /system/bin com.lx04.airplay.BtRoot scan 21</pre>
 */
public final class BtRoot {
    private BtRoot() {
    }

    public static void main(String[] args) throws Exception {
        Looper.prepareMainLooper();
        BluetoothAdapter ad = BluetoothAdapter.getDefaultAdapter();
        if (ad == null) {
            System.out.println("no-adapter");
            return;
        }
        if (args.length >= 2 && "scan".equals(args[0])) {
            int mode = Integer.parseInt(args[1]);
            Method m = BluetoothAdapter.class.getMethod("setScanMode", int.class);
            Object ok = m.invoke(ad, mode);
            System.out.println("scan " + ok + " now=" + ad.getScanMode());
        } else {
            System.out.println("state=" + ad.getState() + " scan=" + ad.getScanMode());
        }
    }
}
