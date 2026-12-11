package com.lx04.aicompanion;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.util.Log;

/**
 * Auto-launches LX04 AI Companion on speaker boot when autostart is enabled
 * or when a sealed Gift Card is awaiting unboxing.
 */
public final class BootReceiver extends BroadcastReceiver {
    private static final String TAG = "LX04BootReceiver";

    @Override
    public void onReceive(Context context, Intent intent) {
        if (intent == null || intent.getAction() == null) {
            return;
        }
        String action = intent.getAction();
        if (Intent.ACTION_BOOT_COMPLETED.equals(action)
                || "android.intent.action.QUICKBOOT_POWERON".equals(action)
                || "com.htc.intent.action.QUICKBOOT_POWERON".equals(action)) {
            // AirPlay works without the screen app (it also starts itself at boot once it has run).
            AirPlayLink.start(context);
            PrefsStore prefs = new PrefsStore(context);
            if (XiaomiSetup.inProgress(context)) {
                // The owner is signing in to Xiaomi: leave its setup on screen.
                Log.i(TAG, "Xiaomi setup in progress: not covering it");
            } else if (prefs.isAutostartEnabled() || prefs.isGiftSealed()) {
                Log.i(TAG, "Launching MainActivity on boot (autostart="
                        + prefs.isAutostartEnabled() + ", giftSealed=" + prefs.isGiftSealed() + ")");
                try {
                    Intent launch = new Intent(context, MainActivity.class);
                    launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP);
                    context.startActivity(launch);
                } catch (Exception e) {
                    Log.w(TAG, "Failed to launch MainActivity on boot", e);
                }
            }
        }
    }
}
