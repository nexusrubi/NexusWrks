package TARGET_PACKAGE_NAME;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;

/**
 * Background AI building: a foreground service (with its notification) that keeps
 * NexusWorks running while an AI app builds and the user is in another app.
 * The building itself happens in the native code (src/background.rs).
 */
public class NexusBuildService extends Service {
    static final String CHANNEL = "nexus_ai";
    static final int ID = 7101;
    static final int DONE_ID = 7102;
    static boolean running = false;
    private PowerManager.WakeLock lock;

    static void channel(Context c) {
        if (Build.VERSION.SDK_INT >= 26) {
            NotificationManager m = (NotificationManager) c.getSystemService(Context.NOTIFICATION_SERVICE);
            if (m != null && m.getNotificationChannel(CHANNEL) == null) {
                NotificationChannel ch = new NotificationChannel(CHANNEL, "AI building", NotificationManager.IMPORTANCE_LOW);
                ch.setDescription("Shows while an AI app builds in NexusWorks, and when it finishes");
                m.createNotificationChannel(ch);
            }
        }
    }

    @SuppressWarnings("deprecation")
    static Notification make(Context c, String title, String text, boolean ongoing) {
        channel(c);
        Notification.Builder b = Build.VERSION.SDK_INT >= 26 ? new Notification.Builder(c, CHANNEL) : new Notification.Builder(c);
        b.setContentTitle(title).setContentText(text).setSmallIcon(c.getApplicationInfo().icon).setOngoing(ongoing).setAutoCancel(!ongoing);
        b.setStyle(new Notification.BigTextStyle().bigText(text));
        Intent open = c.getPackageManager().getLaunchIntentForPackage(c.getPackageName());
        if (open != null) {
            open.setFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
            int flags = PendingIntent.FLAG_UPDATE_CURRENT;
            if (Build.VERSION.SDK_INT >= 23) flags |= PendingIntent.FLAG_IMMUTABLE;
            b.setContentIntent(PendingIntent.getActivity(c, 0, open, flags));
        }
        return b.build();
    }

    /** New text for the running service's notification. */
    static void update(Context c, String text) {
        if (!running) return;
        NotificationManager m = (NotificationManager) c.getSystemService(Context.NOTIFICATION_SERVICE);
        if (m != null) m.notify(ID, make(c, "NexusWorks AI", text, true));
    }

    /** A notification that stays after the service ends ("title\nbody"). */
    static void notifyOnce(Context c, String titleAndBody) {
        String title = titleAndBody, body = "";
        int nl = titleAndBody.indexOf('\n');
        if (nl >= 0) {
            title = titleAndBody.substring(0, nl);
            body = titleAndBody.substring(nl + 1);
        }
        NotificationManager m = (NotificationManager) c.getSystemService(Context.NOTIFICATION_SERVICE);
        if (m != null) m.notify(DONE_ID, make(c, title, body, false));
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String text = intent != null ? intent.getStringExtra("text") : null;
        if (text == null) text = "AI link ready";
        startForeground(ID, make(this, "NexusWorks AI", text, true));
        running = true;
        try {
            if (lock == null) {
                PowerManager pm = (PowerManager) getSystemService(Context.POWER_SERVICE);
                lock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "NexusWorks:AI");
                lock.setReferenceCounted(false);
            }
            // Renewed while the AI keeps working; released when the service stops.
            lock.acquire(30 * 60 * 1000L);
        } catch (Throwable e) {
        }
        return START_NOT_STICKY;
    }

    @Override
    public void onDestroy() {
        running = false;
        try {
            if (lock != null && lock.isHeld()) lock.release();
        } catch (Throwable e) {
        }
        stopForeground(true);
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
