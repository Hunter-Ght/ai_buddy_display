package com.lx04.airplay;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.util.Log;

/** The speaker is an AirPlay speaker from boot, screen app or not. */
public final class BootReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        try {
            context.startForegroundService(new Intent(context, AirPlayService.class));
        } catch (RuntimeException e) {
            Log.w(AirPlayService.TAG, "could not start the AirPlay receiver", e);
        }
    }
}
