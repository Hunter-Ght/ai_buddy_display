package com.lx04.aicompanion;

import android.content.ComponentName;
import android.content.Context;
import android.content.pm.PackageManager;
import android.provider.Settings;

/**
 * The Xiaomi first-boot setup (terms, Wi-Fi, then "scan with the Xiaomi app to add this speaker").
 *
 * <p>A speaker given as a present should not stop at that screen: the Mac's one-click setup marks
 * it as done when nobody is signed in yet (see lx04_adb.rs), so the speaker starts straight into
 * this app. Whoever owns it can still sign in later: {@link #startSignIn} puts the setup back
 * exactly as on a new speaker, and Xiaomi's own flow takes it from there.
 */
final class XiaomiSetup {
    private static final String PROVISION = "com.xiaomi.mico.provision/.DefaultActivity";

    private XiaomiSetup() {
    }

    /**
     * Xiaomi's setup is on screen (or about to be): this app should not cover it. The setup marks
     * itself done with secure "initialized" = 1 and then turns its home screen off; it sets
     * device_provisioned already when it starts, so that one says nothing.
     */
    static boolean inProgress(Context context) {
        if (Settings.Secure.getInt(context.getContentResolver(), "initialized", 0) == 1) {
            return false;
        }
        try {
            int state = context.getPackageManager().getComponentEnabledSetting(
                    ComponentName.unflattenFromString(PROVISION));
            return state != PackageManager.COMPONENT_ENABLED_STATE_DISABLED;
        } catch (RuntimeException e) {
            return false; // no Xiaomi setup on this ROM
        }
    }

    /** True / false whether a Xiaomi account is on the speaker, null if that cannot be told. Blocking. */
    static Boolean signedIn() {
        String out = RootShell.run("dumpsys account | grep -c 'Account {name=.*type=com.xiaomi}'", 4000);
        if (out == null) {
            return null;
        }
        try {
            return Integer.parseInt(out.trim()) > 0;
        } catch (NumberFormatException e) {
            return null;
        }
    }

    /** Brings Xiaomi's setup back up, as on a new speaker. False without a root shell. Blocking. */
    static boolean startSignIn() {
        String out = RootShell.run("settings delete secure initialized; "
                + "settings put global device_provisioned 0; "
                + "settings put secure user_setup_complete 0; "
                + "pm enable " + PROVISION + " >/dev/null; "
                + "am start -a android.intent.action.MAIN -c android.intent.category.HOME >/dev/null; "
                + "echo ok", 10000);
        return out != null && out.contains("ok");
    }
}
