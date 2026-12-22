package io.github.jmazyar.tableman;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;

import java.io.File;

/**
 * Keeps TableMan running while the app is in the background or the screen is off. Android shows
 * its notification for as long as it runs. The server lives as long as the app's process: Stop
 * ends both.
 */
public final class ServerService extends Service {
    private static final String CHANNEL = "server";

    /** Why TableMan could not start, or null. */
    static volatile String error;
    static volatile boolean started;

    private PowerManager.WakeLock wake;
    private WifiManager.WifiLock wifi;
    private WifiManager.MulticastLock multicast;

    /** The data folder: inside the app's own storage, removed with the app. */
    static File dataFolder(Context context) {
        File outside = context.getExternalFilesDir(null);
        File base = outside != null ? outside : context.getFilesDir();
        File folder = new File(base, "tableman-data");
        folder.mkdirs();
        return folder;
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        showNotification();
        if (!started) {
            started = true;
            keepAwake();
            String folder = dataFolder(this).getAbsolutePath();
            new Thread(() -> {
                String problem = Native.start(folder);
                error = problem.isEmpty() ? null : problem;
            }, "tableman-start").start();
        }
        return START_STICKY;
    }

    private void showNotification() {
        NotificationManager manager = getSystemService(NotificationManager.class);
        manager.createNotificationChannel(new NotificationChannel(CHANNEL, "TableMan is running", NotificationManager.IMPORTANCE_LOW));
        PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE);
        Notification notification = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.stat_sys_upload_done)
                .setContentTitle("TableMan is running")
                .setContentText("Tablets and phones can connect. Tap to see the address.")
                .setContentIntent(open)
                .setOngoing(true)
                .build();
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(1, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
        } else {
            startForeground(1, notification);
        }
    }

    /** Serving with the screen off: the processor, Wi-Fi and the tableman.local announcements stay on. */
    private void keepAwake() {
        PowerManager power = getSystemService(PowerManager.class);
        wake = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "TableMan:server");
        wake.acquire();
        WifiManager manager = (WifiManager) getApplicationContext().getSystemService(Context.WIFI_SERVICE);
        if (manager != null) {
            int mode = Build.VERSION.SDK_INT >= 29 ? WifiManager.WIFI_MODE_FULL_LOW_LATENCY : WifiManager.WIFI_MODE_FULL_HIGH_PERF;
            wifi = manager.createWifiLock(mode, "TableMan:server");
            wifi.acquire();
            multicast = manager.createMulticastLock("TableMan:local-address");
            multicast.acquire();
        }
    }

    @Override
    public void onDestroy() {
        if (wake != null && wake.isHeld()) wake.release();
        if (wifi != null && wifi.isHeld()) wifi.release();
        if (multicast != null && multicast.isHeld()) multicast.release();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
