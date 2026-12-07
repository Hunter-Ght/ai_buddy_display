package com.lx04.aicompanion;

import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;

/**
 * Runs one shell command as root through the speaker's own adbd on 127.0.0.1:5555.
 *
 * The LX04 ROM is a userdebug build whose adbd runs as root and listens on TCP without key
 * authentication, so the app can reach a root shell the same way a computer on the LAN does.
 * Used for one thing only: starting NQPTP, AirPlay 2's clock, which must bind UDP ports 319/320.
 * Returns null when adbd is not reachable or asks for a key (a secured ROM): AirPlay then simply
 * stays classic.
 */
final class RootShell {
    private static final int A_CNXN = 0x4e584e43;
    private static final int A_AUTH = 0x48545541;
    private static final int A_OPEN = 0x4e45504f;
    private static final int A_OKAY = 0x59414b4f;
    private static final int A_CLSE = 0x45534c43;
    private static final int A_WRTE = 0x45545257;
    private static final int VERSION = 0x01000000;
    private static final int MAX_DATA = 4096;
    /** Printed after the command: a background child can keep adbd's terminal (and so the stream) open. */
    private static final String END = "@@lx04-end@@";

    private RootShell() {
    }

    /** Output of {@code cmd}, or null if no root shell could be had. Blocking; call off the UI thread. */
    static String run(String cmd, int timeoutMs) {
        Socket s = new Socket();
        try {
            s.connect(new InetSocketAddress("127.0.0.1", 5555), 1500);
            s.setSoTimeout(timeoutMs);
            DataInputStream in = new DataInputStream(s.getInputStream());
            OutputStream out = s.getOutputStream();
            send(out, A_CNXN, VERSION, MAX_DATA, "host::\0".getBytes(StandardCharsets.US_ASCII));
            int[] h = new int[6];
            byte[] data = read(in, h);
            if (h[0] != A_CNXN) {
                return null; // A_AUTH: keys required, not ours to have
            }
            send(out, A_OPEN, 1, 0, ("shell:" + cmd + "; echo " + END + "\0").getBytes(StandardCharsets.UTF_8));
            ByteArrayOutputStream result = new ByteArrayOutputStream();
            int remote = 0;
            while (true) {
                data = read(in, h);
                if (h[0] == A_OKAY) {
                    remote = h[1];
                } else if (h[0] == A_WRTE) {
                    result.write(data);
                    send(out, A_OKAY, 1, h[1], null);
                    String sofar = new String(result.toByteArray(), StandardCharsets.UTF_8);
                    int end = sofar.indexOf(END);
                    if (end >= 0) {
                        send(out, A_CLSE, 1, remote, null);
                        return sofar.substring(0, end).replace("\r", "");
                    }
                } else if (h[0] == A_CLSE) {
                    if (remote != 0) {
                        send(out, A_CLSE, 1, remote, null);
                    }
                    break;
                }
            }
            return new String(result.toByteArray(), StandardCharsets.UTF_8);
        } catch (IOException e) {
            return null;
        } finally {
            try {
                s.close();
            } catch (IOException ignored) {
            }
        }
    }

    private static void send(OutputStream out, int cmd, int a0, int a1, byte[] data) throws IOException {
        int len = data == null ? 0 : data.length;
        int sum = 0;
        for (int i = 0; i < len; i++) {
            sum += data[i] & 0xFF;
        }
        ByteBuffer b = ByteBuffer.allocate(24 + len).order(ByteOrder.LITTLE_ENDIAN);
        b.putInt(cmd).putInt(a0).putInt(a1).putInt(len).putInt(sum).putInt(~cmd);
        if (len > 0) {
            b.put(data);
        }
        out.write(b.array());
        out.flush();
    }

    private static byte[] read(DataInputStream in, int[] h) throws IOException {
        byte[] head = new byte[24];
        in.readFully(head);
        ByteBuffer b = ByteBuffer.wrap(head).order(ByteOrder.LITTLE_ENDIAN);
        for (int i = 0; i < 6; i++) {
            h[i] = b.getInt();
        }
        int len = h[3];
        if (len < 0 || len > 1024 * 1024) {
            throw new IOException("bad adb packet");
        }
        byte[] data = new byte[len];
        in.readFully(data);
        return data;
    }
}
