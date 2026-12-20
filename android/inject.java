//% IMPORTS
import android.os.Build;
import android.content.Intent;
//% END

//% MAIN_ACTIVITY_BODY
    /** Opens Android's share menu for an exported file (src/share.rs), so it can be
     *  saved to Files / Drive or sent to Discord etc. A content:// uri (MediaStore,
     *  Android 10+) or a file path (older Android). */
    public void nexusShare(String uriOrPath, String mime) {
        try {
            android.net.Uri u;
            if (uriOrPath.startsWith("content://")) {
                u = android.net.Uri.parse(uriOrPath);
            } else {
                // Android 7-9: allow a file:// uri for this share.
                android.os.StrictMode.setVmPolicy(new android.os.StrictMode.VmPolicy.Builder().build());
                u = android.net.Uri.fromFile(new java.io.File(uriOrPath));
            }
            Intent send = new Intent(Intent.ACTION_SEND);
            send.setType(mime);
            send.putExtra(Intent.EXTRA_STREAM, u);
            send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            final Intent chooser = Intent.createChooser(send, "Save or send your file");
            chooser.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            runOnUiThread(new Runnable() {
                public void run() {
                    try {
                        startActivity(chooser);
                    } catch (Throwable e) {
                    }
                }
            });
        } catch (Throwable e) {
        }
    }

    /** Background AI building (src/background.rs): 0 stop the service, 1 start it,
     *  2 one-off notification ("title\nbody"), 3 update the service's text. */
    public void nexusBackground(String text, int mode) {
        try {
            if (mode == 1) {
                Intent i = new Intent(this, NexusBuildService.class);
                i.putExtra("text", text);
                if (Build.VERSION.SDK_INT >= 26) {
                    startForegroundService(i);
                } else {
                    startService(i);
                }
            } else if (mode == 0) {
                stopService(new Intent(this, NexusBuildService.class));
            } else if (mode == 2) {
                NexusBuildService.notifyOnce(this, text);
            } else if (mode == 3) {
                NexusBuildService.update(this, text);
            }
        } catch (Throwable e) {
            // Never let a notification problem take the app down.
        }
    }
//% END

//% MAIN_ACTIVITY_ON_CREATE
//% END

//% MAIN_ACTIVITY_ON_RESUME
//% END

//% MAIN_ACTIVITY_ON_PAUSE
//% END

//% MAIN_ACTIVITY_ON_ACTIVITY_RESULT
//% END
