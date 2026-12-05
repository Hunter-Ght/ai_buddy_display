package com.lx04.aicompanion;

import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothGatt;
import android.bluetooth.BluetoothGattCharacteristic;
import android.bluetooth.BluetoothGattDescriptor;
import android.bluetooth.BluetoothGattServer;
import android.bluetooth.BluetoothGattServerCallback;
import android.bluetooth.BluetoothGattService;
import android.bluetooth.BluetoothManager;
import android.bluetooth.BluetoothProfile;
import android.bluetooth.le.AdvertiseCallback;
import android.bluetooth.le.AdvertiseData;
import android.bluetooth.le.AdvertiseSettings;
import android.bluetooth.le.BluetoothLeAdvertiser;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.os.ParcelUuid;
import android.util.Log;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.util.Arrays;
import java.util.HashMap;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;

/**
 * Bluetooth LE link to the Mac app, as a plain TCP tunnel.
 *
 * <p>The speaker advertises a GATT service; the Mac app connects to it. On the speaker,
 * {@link SyncClient} talks HTTP to {@code 127.0.0.1:}{@link #PROXY_PORT} exactly as it does over
 * USB; every socket accepted there becomes a numbered stream whose bytes travel over BLE and come
 * out of a TCP connection to the Mac's sync server. Neither side's sync logic changes.
 *
 * <p>Frames (both directions) are {@code [stream][kind][payload…]}, at most ATT MTU − 3 bytes:
 * OPEN (speaker→Mac), DATA, CLOSE, and MTU (stream 0, payload = MTU as u16) so the Mac knows how
 * large its writes may be. Notifications go out one at a time, each waiting for
 * {@code onNotificationSent}; the Mac writes with response, so both directions are paced.
 */
final class BleLink {
    private static final String TAG = "LX04Ble";
    static final int PROXY_PORT = 47893;

    static final UUID SERVICE = UUID.fromString("4c583034-0001-4a2e-8d1f-6c78626c6500");
    /** Mac → speaker (write). */
    static final UUID RX = UUID.fromString("4c583034-0002-4a2e-8d1f-6c78626c6500");
    /** Speaker → Mac (notify). */
    static final UUID TX = UUID.fromString("4c583034-0003-4a2e-8d1f-6c78626c6500");
    private static final UUID CCCD = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb");

    static final int OPEN = 1;
    static final int DATA = 2;
    static final int CLOSE = 3;
    static final int MTU = 4;

    enum State {
        /** This speaker's Bluetooth can't advertise (or has no Bluetooth). */
        UNSUPPORTED,
        /** Bluetooth is switched off and could not be switched on. */
        OFF,
        STARTING,
        ADVERTISING,
        /** A Mac is connected and listening. */
        LINKED
    }

    interface Listener {
        void onBleStateChanged(State state);
    }

    private final Context context;
    private final Listener listener;
    private volatile State state = State.STARTING;
    private volatile String failure = "";

    private BluetoothManager manager;
    private BluetoothAdapter adapter;
    private BluetoothGattServer server;
    private BluetoothGattCharacteristic txChar;
    private BluetoothLeAdvertiser advertiser;
    private volatile BluetoothDevice central;
    private volatile boolean subscribed;
    private volatile int mtu = 23;
    private volatile boolean running;

    private ServerSocket proxy;
    private final Map<Integer, Socket> streams = new HashMap<>();
    private int nextStream = 1;
    private final LinkedBlockingQueue<byte[]> outbox = new LinkedBlockingQueue<>();
    private final Semaphore sent = new Semaphore(0);
    private boolean receiverRegistered;

    /** Company id for "no company" (test use); carries this speaker's pairing tag. */
    static final int TAG_COMPANY_ID = 0xFFFF;
    private volatile byte[] pairingTag;
    private volatile long rejectedAt;

    BleLink(Context context, Listener listener) {
        this.context = context.getApplicationContext();
        this.listener = listener;
    }

    /**
     * Advertised so a Mac can tell its own speaker from a colleague's before connecting: the Mac
     * learned this speaker's device id over USB / Wi-Fi and computes the same tag.
     * FNV-1a 64 of {@code "lx04-ble:" + deviceId}, big-endian (same as the Mac's ble_bridge).
     */
    static byte[] pairingTag(String deviceId) {
        long h = 0xcbf29ce484222325L;
        byte[] in;
        try {
            in = ("lx04-ble:" + deviceId).getBytes("UTF-8");
        } catch (java.io.UnsupportedEncodingException e) {
            in = new byte[0];
        }
        for (byte b : in) {
            h ^= (b & 0xff);
            h *= 0x100000001b3L;
        }
        byte[] out = new byte[8];
        for (int i = 7; i >= 0; i--) {
            out[i] = (byte) (h & 0xff);
            h >>>= 8;
        }
        return out;
    }

    void setDeviceId(String deviceId) {
        pairingTag = pairingTag(deviceId == null ? "" : deviceId);
    }

    /** The connected Mac never paired over USB / Wi-Fi: let it go so the right one can connect. */
    void dropUntrusted() {
        BluetoothDevice dev = central;
        BluetoothGattServer srv = server;
        rejectedAt = System.currentTimeMillis();
        Log.w(TAG, "dropping a Mac that never paired over USB / Wi-Fi");
        if (dev != null && srv != null) {
            try {
                srv.cancelConnection(dev);
            } catch (Exception ignored) {
            }
        }
    }

    State state() {
        return state;
    }

    /** A Mac is connected and subscribed: the proxy port leads somewhere. */
    boolean isLinked() {
        return state == State.LINKED;
    }

    /** One line for the settings drawer. */
    String describe() {
        switch (state) {
            case UNSUPPORTED:
                return "蓝牙：这台音箱不支持被电脑连接" + (failure.isEmpty() ? "" : "（" + failure + "）");
            case OFF:
                return "蓝牙：已关闭，无法打开";
            case ADVERTISING:
                if (System.currentTimeMillis() - rejectedAt < 10L * 60L * 1000L) {
                    return "蓝牙：拒绝了一台别的 Mac（蓝牙只连最近一次用 USB 或 Wi-Fi 连上的那台）";
                }
                return "蓝牙：等待 Mac 连接（只连最近一次用 USB 或 Wi-Fi 连上的那台）";
            case LINKED:
                return "蓝牙：已与 Mac 连上 · MTU " + mtu;
            default:
                return "蓝牙：正在准备…";
        }
    }

    synchronized void start() {
        if (running) {
            return;
        }
        running = true;
        manager = (BluetoothManager) context.getSystemService(Context.BLUETOOTH_SERVICE);
        adapter = manager == null ? null : manager.getAdapter();
        if (adapter == null) {
            fail("没有蓝牙");
            return;
        }
        startProxy();
        new Thread(this::sendLoop, "lx04-ble-tx").start();
        if (!adapter.isEnabled()) {
            // Switch it on once; the receiver brings the service up when it is ready.
            registerStateReceiver();
            try {
                if (!adapter.enable()) {
                    setState(State.OFF);
                }
            } catch (SecurityException e) {
                setState(State.OFF);
            }
            return;
        }
        bringUp();
    }

    synchronized void stop() {
        running = false;
        tearDown();
        if (receiverRegistered) {
            try {
                context.unregisterReceiver(stateReceiver);
            } catch (Exception ignored) {
            }
            receiverRegistered = false;
        }
        try {
            if (proxy != null) {
                proxy.close();
            }
        } catch (IOException ignored) {
        }
        outbox.offer(new byte[0]); // wakes the sender so it can exit
    }

    private void fail(String why) {
        failure = why;
        Log.w(TAG, "BLE unavailable: " + why);
        setState(State.UNSUPPORTED);
    }

    private void setState(State s) {
        if (state != s) {
            state = s;
            if (listener != null) {
                listener.onBleStateChanged(s);
            }
        }
    }

    private void registerStateReceiver() {
        if (receiverRegistered) {
            return;
        }
        context.registerReceiver(stateReceiver, new IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED));
        receiverRegistered = true;
    }

    private final BroadcastReceiver stateReceiver = new BroadcastReceiver() {
        @Override
        public void onReceive(Context c, Intent intent) {
            int st = intent.getIntExtra(BluetoothAdapter.EXTRA_STATE, BluetoothAdapter.ERROR);
            if (st == BluetoothAdapter.STATE_ON && running) {
                bringUp();
            } else if (st == BluetoothAdapter.STATE_OFF) {
                tearDown();
                setState(State.OFF);
            }
        }
    };

    private synchronized void bringUp() {
        if (!running || server != null) {
            return;
        }
        registerStateReceiver();
        advertiser = adapter.getBluetoothLeAdvertiser();
        if (advertiser == null || !adapter.isMultipleAdvertisementSupported()) {
            fail("芯片不支持 BLE 广播");
            return;
        }
        try {
            server = manager.openGattServer(context, gattCallback);
        } catch (SecurityException e) {
            server = null;
        }
        if (server == null) {
            fail("无法开启 GATT 服务");
            return;
        }
        BluetoothGattService svc = new BluetoothGattService(SERVICE, BluetoothGattService.SERVICE_TYPE_PRIMARY);
        BluetoothGattCharacteristic rx = new BluetoothGattCharacteristic(RX,
                BluetoothGattCharacteristic.PROPERTY_WRITE | BluetoothGattCharacteristic.PROPERTY_WRITE_NO_RESPONSE,
                BluetoothGattCharacteristic.PERMISSION_WRITE);
        txChar = new BluetoothGattCharacteristic(TX,
                BluetoothGattCharacteristic.PROPERTY_NOTIFY | BluetoothGattCharacteristic.PROPERTY_READ,
                BluetoothGattCharacteristic.PERMISSION_READ);
        txChar.addDescriptor(new BluetoothGattDescriptor(CCCD,
                BluetoothGattDescriptor.PERMISSION_READ | BluetoothGattDescriptor.PERMISSION_WRITE));
        svc.addCharacteristic(rx);
        svc.addCharacteristic(txChar);
        // Advertising starts in onServiceAdded, once the service is really there.
        if (!server.addService(svc)) {
            fail("无法添加蓝牙服务");
        }
    }

    private synchronized void tearDown() {
        stopAdvertising();
        closeAllStreams();
        central = null;
        subscribed = false;
        if (server != null) {
            try {
                server.close();
            } catch (Exception ignored) {
            }
            server = null;
        }
    }

    private void startAdvertising() {
        BluetoothLeAdvertiser adv = advertiser;
        if (adv == null || !running) {
            return;
        }
        AdvertiseSettings settings = new AdvertiseSettings.Builder()
                .setAdvertiseMode(AdvertiseSettings.ADVERTISE_MODE_LOW_LATENCY)
                .setTxPowerLevel(AdvertiseSettings.ADVERTISE_TX_POWER_MEDIUM)
                .setConnectable(true)
                .setTimeout(0)
                .build();
        AdvertiseData data = new AdvertiseData.Builder()
                .setIncludeDeviceName(false)
                .addServiceUuid(new ParcelUuid(SERVICE))
                .build();
        // The 128-bit service id fills most of the advert, so the pairing tag rides in the scan
        // response (Macs scan actively and see both).
        AdvertiseData.Builder resp = new AdvertiseData.Builder().setIncludeDeviceName(false);
        byte[] tag = pairingTag;
        if (tag != null) {
            resp.addManufacturerData(TAG_COMPANY_ID, tag);
        }
        try {
            adv.startAdvertising(settings, data, resp.build(), advertiseCallback);
        } catch (Exception e) {
            fail("广播失败：" + e.getMessage());
        }
    }

    private void stopAdvertising() {
        BluetoothLeAdvertiser adv = advertiser;
        if (adv != null) {
            try {
                adv.stopAdvertising(advertiseCallback);
            } catch (Exception ignored) {
            }
        }
    }

    private final AdvertiseCallback advertiseCallback = new AdvertiseCallback() {
        @Override
        public void onStartSuccess(AdvertiseSettings settingsInEffect) {
            if (state != State.LINKED) {
                setState(State.ADVERTISING);
            }
        }

        @Override
        public void onStartFailure(int errorCode) {
            if (errorCode == ADVERTISE_FAILED_ALREADY_STARTED) {
                return;
            }
            fail("广播失败（错误 " + errorCode + "）");
        }
    };

    private final BluetoothGattServerCallback gattCallback = new BluetoothGattServerCallback() {
        @Override
        public void onServiceAdded(int status, BluetoothGattService service) {
            if (status == BluetoothGatt.GATT_SUCCESS) {
                startAdvertising();
            } else {
                fail("蓝牙服务添加失败（" + status + "）");
            }
        }

        @Override
        public void onConnectionStateChange(BluetoothDevice device, int status, int newState) {
            if (newState == BluetoothProfile.STATE_CONNECTED) {
                if (central != null && !central.equals(device)) {
                    // One Mac at a time.
                    if (server != null) {
                        server.cancelConnection(device);
                    }
                    return;
                }
                central = device;
                mtu = 23;
            } else if (newState == BluetoothProfile.STATE_DISCONNECTED && device.equals(central)) {
                central = null;
                subscribed = false;
                closeAllStreams();
                outbox.clear();
                setState(State.ADVERTISING);
                // Many stacks stop advertising once connected; make sure the Mac can find us again.
                stopAdvertising();
                startAdvertising();
            }
        }

        @Override
        public void onMtuChanged(BluetoothDevice device, int newMtu) {
            mtu = Math.max(23, Math.min(newMtu, 517));
            if (subscribed) {
                sendMtu();
            }
        }

        @Override
        public void onDescriptorWriteRequest(BluetoothDevice device, int requestId,
                                             BluetoothGattDescriptor descriptor, boolean preparedWrite,
                                             boolean responseNeeded, int offset, byte[] value) {
            if (CCCD.equals(descriptor.getUuid())) {
                boolean on = value != null && value.length > 0 && (value[0] & 0x01) != 0;
                subscribed = on && device.equals(central);
                if (subscribed) {
                    sendMtu();
                    setState(State.LINKED);
                } else if (device.equals(central)) {
                    closeAllStreams();
                    setState(State.ADVERTISING);
                }
            }
            if (responseNeeded && server != null) {
                server.sendResponse(device, requestId, BluetoothGatt.GATT_SUCCESS, offset, value);
            }
        }

        @Override
        public void onCharacteristicReadRequest(BluetoothDevice device, int requestId, int offset,
                                                BluetoothGattCharacteristic characteristic) {
            if (server != null) {
                server.sendResponse(device, requestId, BluetoothGatt.GATT_SUCCESS, 0, new byte[0]);
            }
        }

        @Override
        public void onCharacteristicWriteRequest(BluetoothDevice device, int requestId,
                                                 BluetoothGattCharacteristic characteristic,
                                                 boolean preparedWrite, boolean responseNeeded,
                                                 int offset, byte[] value) {
            if (RX.equals(characteristic.getUuid()) && device.equals(central) && !preparedWrite) {
                onFrame(value);
            }
            if (responseNeeded && server != null) {
                server.sendResponse(device, requestId, BluetoothGatt.GATT_SUCCESS, offset, null);
            }
        }

        @Override
        public void onNotificationSent(BluetoothDevice device, int status) {
            sent.release();
        }
    };

    // ---- frames -------------------------------------------------------------------------------

    private void sendMtu() {
        outbox.offer(new byte[]{0, MTU, (byte) (mtu >> 8), (byte) mtu});
    }

    /** Payload bytes one frame can carry right now. */
    private int payloadMax() {
        return Math.max(1, mtu - 3 - 2);
    }

    private void onFrame(byte[] f) {
        if (f == null || f.length < 2) {
            return;
        }
        int id = f[0] & 0xFF;
        int kind = f[1] & 0xFF;
        Socket s;
        synchronized (streams) {
            s = streams.get(id);
        }
        if (s == null) {
            return;
        }
        if (kind == DATA) {
            try {
                OutputStream out = s.getOutputStream();
                out.write(f, 2, f.length - 2);
                out.flush();
            } catch (IOException e) {
                closeStream(id, true);
            }
        } else if (kind == CLOSE) {
            // The Mac side finished sending: half-close so the client reads to the end, and let
            // the reader thread close the socket once the client is done with it.
            try {
                s.shutdownOutput();
            } catch (IOException e) {
                closeStream(id, false);
            }
        }
    }

    private void sendLoop() {
        while (running) {
            byte[] f;
            try {
                f = outbox.take();
            } catch (InterruptedException e) {
                return;
            }
            if (f.length == 0) {
                continue;
            }
            BluetoothDevice dev = central;
            BluetoothGattServer srv = server;
            BluetoothGattCharacteristic tx = txChar;
            if (dev == null || srv == null || tx == null || !subscribed) {
                continue;
            }
            sent.drainPermits();
            boolean ok;
            try {
                tx.setValue(f);
                ok = srv.notifyCharacteristicChanged(dev, tx, false);
            } catch (Exception e) {
                ok = false;
            }
            if (!ok) {
                // Stack busy: give it a moment and try once more.
                try {
                    Thread.sleep(15L);
                    tx.setValue(f);
                    ok = srv.notifyCharacteristicChanged(dev, tx, false);
                } catch (Exception e) {
                    ok = false;
                }
            }
            if (ok) {
                try {
                    sent.tryAcquire(1500L, TimeUnit.MILLISECONDS);
                } catch (InterruptedException e) {
                    return;
                }
            }
        }
    }

    // ---- local proxy --------------------------------------------------------------------------

    private void startProxy() {
        Thread t = new Thread(new Runnable() {
            @Override
            public void run() {
                try {
                    proxy = new ServerSocket(PROXY_PORT, 8, InetAddress.getByName("127.0.0.1"));
                } catch (IOException e) {
                    Log.w(TAG, "proxy port busy: " + e.getMessage());
                    return;
                }
                while (running) {
                    Socket s;
                    try {
                        s = proxy.accept();
                    } catch (IOException e) {
                        if (!running) {
                            return;
                        }
                        continue;
                    }
                    if (!isLinked()) {
                        try {
                            s.close();
                        } catch (IOException ignored) {
                        }
                        continue;
                    }
                    openStream(s);
                }
            }
        }, "lx04-ble-proxy");
        t.setDaemon(true);
        t.start();
    }

    private void openStream(final Socket s) {
        final int id;
        synchronized (streams) {
            int tries = 0;
            while (streams.containsKey(nextStream) && tries++ < 255) {
                nextStream = nextStream % 255 + 1;
            }
            if (streams.containsKey(nextStream)) {
                try {
                    s.close();
                } catch (IOException ignored) {
                }
                return;
            }
            id = nextStream;
            nextStream = nextStream % 255 + 1;
            streams.put(id, s);
        }
        try {
            s.setTcpNoDelay(true);
        } catch (IOException ignored) {
        }
        outbox.offer(new byte[]{(byte) id, OPEN});
        Thread reader = new Thread(new Runnable() {
            @Override
            public void run() {
                byte[] buf = new byte[512];
                try {
                    InputStream in = s.getInputStream();
                    while (running) {
                        int n = in.read(buf, 0, Math.min(buf.length, payloadMax()));
                        if (n < 0) {
                            break;
                        }
                        byte[] f = new byte[n + 2];
                        f[0] = (byte) id;
                        f[1] = DATA;
                        System.arraycopy(buf, 0, f, 2, n);
                        outbox.offer(f);
                    }
                } catch (IOException ignored) {
                }
                closeStream(id, true);
            }
        }, "lx04-ble-s" + id);
        reader.setDaemon(true);
        reader.start();
    }

    private void closeStream(int id, boolean tellMac) {
        Socket s;
        synchronized (streams) {
            s = streams.remove(id);
        }
        if (s == null) {
            return;
        }
        if (tellMac) {
            outbox.offer(new byte[]{(byte) id, CLOSE});
        }
        try {
            s.close();
        } catch (IOException ignored) {
        }
    }

    private void closeAllStreams() {
        Integer[] ids;
        synchronized (streams) {
            ids = streams.keySet().toArray(new Integer[0]);
        }
        for (Integer id : ids) {
            closeStream(id, false);
        }
    }

    static byte[] frame(int id, int kind, byte[] payload, int off, int len) {
        byte[] f = new byte[len + 2];
        f[0] = (byte) id;
        f[1] = (byte) kind;
        System.arraycopy(payload, off, f, 2, len);
        return f;
    }

    @Override
    public String toString() {
        return "BleLink{" + state + ", mtu=" + mtu + ", streams=" + Arrays.toString(streams.keySet().toArray()) + "}";
    }
}
