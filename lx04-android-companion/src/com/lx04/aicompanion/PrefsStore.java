package com.lx04.aicompanion;

import android.content.Context;
import android.content.SharedPreferences;
import android.provider.Settings;

import java.io.File;
import java.util.UUID;

/**
 * Lightweight SharedPreferences persistence for LX04 AI Companion.
 */
public final class PrefsStore {
    private static final String PREFS_NAME = "lx04_companion_prefs";

    private static final String KEY_DEVICE_ID = "device_id";
    private static final String KEY_PAIRED_HOST_ID = "paired_host_id";
    private static final String KEY_PAIRED_HOST_NAME = "paired_host_name";
    private static final String KEY_LAST_HOST_IP = "last_host_ip";
    private static final String KEY_LAST_HOST_PORT = "last_host_port";
    private static final String KEY_MANUAL_HOST_IP = "manual_host_ip";
    private static final String KEY_BRIGHTNESS = "brightness";
    private static final String KEY_NIGHT_DIM = "night_dim";
    private static final String KEY_STANDBY_MODE = "standby_mode";
    private static final String KEY_KEEP_AWAKE = "keep_awake";
    private static final String KEY_AUTOSTART = "autostart_enabled";
    private static final String KEY_GIFT_SEALED = "gift_sealed";
    private static final String KEY_GIFT_TITLE = "gift_title";
    private static final String KEY_GIFT_SIGNATURE = "gift_signature";
    private static final String KEY_GIFT_AUDIO_EXT = "gift_audio_ext";
    private static final String KEY_GIFT_AUDIO_VOLUME = "gift_audio_volume";
    private static final String KEY_GIFT_OPENED_AT = "gift_opened_at";

    public static final String GIFT_CARD_FILENAME = "gift_card.png";
    private static final String[] GIFT_AUDIO_EXTS = {"mp3", "m4a", "ogg", "wav"};

    private final SharedPreferences prefs;
    private final Context appContext;

    public PrefsStore(Context context) {
        this.appContext = context.getApplicationContext();
        this.prefs = appContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
    }

    public synchronized String getDeviceId() {
        String id = prefs.getString(KEY_DEVICE_ID, null);
        if (id != null && !id.isEmpty()) {
            return id;
        }
        String raw = null;
        try {
            raw = Settings.Secure.getString(appContext.getContentResolver(), Settings.Secure.ANDROID_ID);
        } catch (Exception ignored) {
        }
        if (raw == null || raw.trim().isEmpty() || "9774d56d682e549c".equals(raw)) {
            raw = UUID.randomUUID().toString().replace("-", "");
        }
        String clean = raw.replaceAll("[^a-zA-Z0-9]", "");
        if (clean.length() > 10) {
            clean = clean.substring(0, 10);
        }
        id = "lx04-" + clean.toLowerCase();
        prefs.edit().putString(KEY_DEVICE_ID, id).apply();
        return id;
    }

    public String getPairedHostId() {
        return prefs.getString(KEY_PAIRED_HOST_ID, "");
    }

    public String getPairedHostName() {
        return prefs.getString(KEY_PAIRED_HOST_NAME, "");
    }

    public String getLastHostIp() {
        return prefs.getString(KEY_LAST_HOST_IP, "");
    }

    public int getLastHostPort() {
        int port = prefs.getInt(KEY_LAST_HOST_PORT, 0);
        return (port > 0 && port <= 65535) ? port : SyncClient.DEFAULT_PORT;
    }

    public String getManualHostIp() {
        return prefs.getString(KEY_MANUAL_HOST_IP, "");
    }

    public void setPairedHost(String hostId, String hostName, String hostIp, int hostPort) {
        SharedPreferences.Editor ed = prefs.edit();
        if (hostId != null && !hostId.isEmpty()) {
            ed.putString(KEY_PAIRED_HOST_ID, hostId);
        }
        if (hostName != null && !hostName.isEmpty()) {
            ed.putString(KEY_PAIRED_HOST_NAME, hostName);
        }
        if (hostIp != null && !hostIp.isEmpty() && !"127.0.0.1".equals(hostIp)) {
            ed.putString(KEY_LAST_HOST_IP, hostIp);
            if (hostPort > 0 && hostPort <= 65535) {
                ed.putInt(KEY_LAST_HOST_PORT, hostPort);
            }
        }
        ed.apply();
    }

    public void setManualHostIp(String ip) {
        prefs.edit().putString(KEY_MANUAL_HOST_IP, ip == null ? "" : ip.trim()).apply();
    }

    // ---- The Mac this speaker serves over Bluetooth ----
    // Bluetooth is bound to the most recent Mac that connected over USB or Wi-Fi (a deliberate
    // link): plug the speaker into a new Mac (say, a friend's) and Bluetooth moves to that Mac.
    // A colleague's Mac nearby can't take the speaker.
    private static final String KEY_TRUSTED_HOSTS = "trusted_hosts";
    private static final int MAX_TRUSTED_HOSTS = 1;

    public synchronized boolean isTrustedHost(String hostId) {
        if (hostId == null || hostId.isEmpty()) {
            return false;
        }
        for (String h : prefs.getString(KEY_TRUSTED_HOSTS, "").split(",")) {
            if (h.equals(hostId)) {
                return true;
            }
        }
        return false;
    }

    public synchronized void addTrustedHost(String hostId) {
        if (hostId == null || hostId.isEmpty() || hostId.contains(",")) {
            return;
        }
        StringBuilder sb = new StringBuilder(hostId);
        int n = 1;
        for (String h : prefs.getString(KEY_TRUSTED_HOSTS, "").split(",")) {
            if (!h.isEmpty() && !h.equals(hostId) && n < MAX_TRUSTED_HOSTS) {
                sb.append(',').append(h);
                n++;
            }
        }
        String next = sb.toString();
        if (!next.equals(prefs.getString(KEY_TRUSTED_HOSTS, ""))) {
            prefs.edit().putString(KEY_TRUSTED_HOSTS, next).apply();
        }
    }

    public synchronized int trustedHostCount() {
        int n = 0;
        for (String h : prefs.getString(KEY_TRUSTED_HOSTS, "").split(",")) {
            if (!h.isEmpty()) {
                n++;
            }
        }
        return n;
    }

    public void clearPairing() {
        prefs.edit()
                .remove(KEY_TRUSTED_HOSTS)
                .remove(KEY_PAIRED_HOST_ID)
                .remove(KEY_PAIRED_HOST_NAME)
                .remove(KEY_LAST_HOST_IP)
                .remove(KEY_LAST_HOST_PORT)
                .remove(KEY_MANUAL_HOST_IP)
                .apply();
    }

    public int getBrightness() {
        int val = prefs.getInt(KEY_BRIGHTNESS, 85);
        return Math.max(5, Math.min(100, val));
    }

    public void setBrightness(int brightness) {
        int clamped = Math.max(5, Math.min(100, brightness));
        prefs.edit().putInt(KEY_BRIGHTNESS, clamped).apply();
    }

    public boolean isNightDim() {
        return prefs.getBoolean(KEY_NIGHT_DIM, false);
    }

    public void setNightDim(boolean nightDim) {
        prefs.edit().putBoolean(KEY_NIGHT_DIM, nightDim).apply();
    }

    /** Buddy picked on the speaker while no computer was connected (sent on next connect). */
    public String getOfflineBuddy() {
        return prefs.getString("offline_buddy", null);
    }

    public void setOfflineBuddy(String id) {
        if (id == null || id.isEmpty()) {
            prefs.edit().remove("offline_buddy").apply();
        } else {
            prefs.edit().putString("offline_buddy", id).apply();
        }
    }

    public String getStandbyMode() {
        return prefs.getString(KEY_STANDBY_MODE, "clock");
    }

    public void setStandbyMode(String mode) {
        if (mode != null && !mode.isEmpty()) {
            prefs.edit().putString(KEY_STANDBY_MODE, mode).apply();
        }
    }

    public boolean isKeepAwake() {
        return prefs.getBoolean(KEY_KEEP_AWAKE, true);
    }

    public void setKeepAwake(boolean keepAwake) {
        prefs.edit().putBoolean(KEY_KEEP_AWAKE, keepAwake).apply();
    }

    public boolean isAutostartEnabled() {
        return prefs.getBoolean(KEY_AUTOSTART, true);
    }

    public void setAutostartEnabled(boolean enabled) {
        prefs.edit().putBoolean(KEY_AUTOSTART, enabled).apply();
    }

    public boolean isGiftSealed() {
        return prefs.getBoolean(KEY_GIFT_SEALED, false);
    }

    public void setGiftSealed(boolean sealed) {
        prefs.edit().putBoolean(KEY_GIFT_SEALED, sealed).apply();
    }

    public String getGiftTitle() {
        return prefs.getString(KEY_GIFT_TITLE, "");
    }

    public String getGiftSignature() {
        return prefs.getString(KEY_GIFT_SIGNATURE, "");
    }

    public void setGiftSealedMetadata(boolean sealed, String title, String signature) {
        prefs.edit()
                .putBoolean(KEY_GIFT_SEALED, sealed)
                .remove(KEY_GIFT_OPENED_AT)
                .putString(KEY_GIFT_TITLE, title == null ? "" : title)
                .putString(KEY_GIFT_SIGNATURE, signature == null ? "" : signature)
                .apply();
    }

    public File getGiftCardFile() {
        return new File(appContext.getFilesDir(), GIFT_CARD_FILENAME);
    }

    public boolean hasGiftCardFile() {
        File f = getGiftCardFile();
        return f.exists() && f.length() > 0;
    }

    public int getGiftAudioVolume() {
        int val = prefs.getInt(KEY_GIFT_AUDIO_VOLUME, 55);
        return Math.max(0, Math.min(100, val));
    }

    public String getGiftAudioExt() {
        String ext = prefs.getString(KEY_GIFT_AUDIO_EXT, "mp3");
        if (ext == null || ext.trim().isEmpty()) {
            return "mp3";
        }
        return ext.trim().toLowerCase();
    }

    public void setGiftAudioMetadata(String ext, int volume) {
        String cleanExt = (ext == null || ext.trim().isEmpty()) ? "mp3" : ext.trim().toLowerCase();
        int clamped = Math.max(0, Math.min(100, volume));
        prefs.edit()
                .putString(KEY_GIFT_AUDIO_EXT, cleanExt)
                .putInt(KEY_GIFT_AUDIO_VOLUME, clamped)
                .apply();
    }

    public File getGiftAudioFileForExt(String ext) {
        String cleanExt = (ext == null || ext.trim().isEmpty()) ? "mp3" : ext.trim().toLowerCase();
        return new File(appContext.getFilesDir(), "gift_audio." + cleanExt);
    }

    public File getGiftAudioFile() {
        return getGiftAudioFileForExt(getGiftAudioExt());
    }

    public boolean hasGiftAudioFile() {
        File f = getGiftAudioFile();
        return f.exists() && f.length() > 0;
    }

    /** Throwaway audio used only by a live rehearsal; never touches the sealed gift's files. */
    public File getRehearsalAudioFileForExt(String ext) {
        String cleanExt = (ext == null || ext.trim().isEmpty()) ? "mp3" : ext.trim().toLowerCase();
        return new File(appContext.getCacheDir(), "rehearsal_audio." + cleanExt);
    }

    public void clearRehearsalAudioFiles() {
        for (String ext : GIFT_AUDIO_EXTS) {
            File f = new File(appContext.getCacheDir(), "rehearsal_audio." + ext);
            if (f.exists()) {
                //noinspection ResultOfMethodCallIgnored
                f.delete();
            }
        }
    }

    /** Animated parts of the sealed gift card (see GiftLayers); absent for single-picture cards. */
    public File getGiftLayersFile() {
        return new File(appContext.getFilesDir(), "gift_layers.bin");
    }

    /** Animated parts for a live rehearsal; never touches the sealed gift's. */
    public File getRehearsalLayersFile() {
        return new File(appContext.getCacheDir(), "rehearsal_layers.bin");
    }

    /** When the sealed present was first unwrapped (wall clock ms), or 0. */
    public long getGiftOpenedAt() {
        return prefs.getLong(KEY_GIFT_OPENED_AT, 0L);
    }

    public void setGiftOpenedAt(long ms) {
        prefs.edit().putLong(KEY_GIFT_OPENED_AT, ms).apply();
    }

    public void clearGiftAudioFiles() {
        for (String ext : GIFT_AUDIO_EXTS) {
            File f = new File(appContext.getFilesDir(), "gift_audio." + ext);
            if (f.exists()) {
                //noinspection ResultOfMethodCallIgnored
                f.delete();
            }
        }
    }
}
