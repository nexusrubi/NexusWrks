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
    /** Reference videos for the Animator (src/videoref.rs). Frames are written as
     *  JPEGs (f0000.jpg...) plus info.json into outDir; errors go to error.txt. */
    static String nexusVideoOut = null;

    public void nexusPickVideo(String outDir, String unused) {
        nexusVideoOut = outDir;
        try {
            final Intent pick = new Intent(Intent.ACTION_GET_CONTENT);
            pick.setType("video/*");
            pick.addCategory(Intent.CATEGORY_OPENABLE);
            runOnUiThread(new Runnable() {
                public void run() {
                    try {
                        startActivityForResult(Intent.createChooser(pick, "Pick a video to animate from"), 7701);
                    } catch (Throwable e) {
                        nexusVideoFail("no video picker on this phone");
                    }
                }
            });
        } catch (Throwable e) {
            nexusVideoFail("couldn't open the video picker");
        }
    }

    static void nexusWrite(String path, String text) {
        try {
            java.io.FileOutputStream f = new java.io.FileOutputStream(path);
            f.write(text.getBytes("UTF-8"));
            f.close();
        } catch (Throwable e) {
        }
    }

    static void nexusVideoFail(String why) {
        if (nexusVideoOut != null) {
            nexusWrite(nexusVideoOut + "/error.txt", why);
        }
    }

    /** Reads frames of a video (a file path or content:// uri) on a background thread. */
    public void nexusVideoFrames(final String src, final String outDir) {
        final android.content.Context ctx = this;
        new Thread(new Runnable() {
            public void run() {
                android.media.MediaMetadataRetriever r = new android.media.MediaMetadataRetriever();
                try {
                    new java.io.File(outDir).mkdirs();
                    if (src.startsWith("content://")) {
                        r.setDataSource(ctx, android.net.Uri.parse(src));
                    } else {
                        r.setDataSource(src);
                    }
                    String d = r.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_DURATION);
                    long ms = d == null ? 0 : Long.parseLong(d);
                    if (ms <= 0) {
                        nexusWrite(outDir + "/error.txt", "that file has no video in it");
                        return;
                    }
                    float fps = 12f;
                    long use = Math.min(ms, 20000);
                    int count = (int) Math.max(1, Math.floor(use / 1000.0 * fps));
                    int w = 0, h = 0, n = 0;
                    for (int i = 0; i < count; i++) {
                        long us = (long) (i * 1000000.0 / fps);
                        android.graphics.Bitmap b = null;
                        if (Build.VERSION.SDK_INT >= 27) {
                            b = r.getScaledFrameAtTime(us, android.media.MediaMetadataRetriever.OPTION_CLOSEST, 480, 480);
                        } else {
                            b = r.getFrameAtTime(us, android.media.MediaMetadataRetriever.OPTION_CLOSEST);
                            if (b != null && Math.max(b.getWidth(), b.getHeight()) > 480) {
                                float k = 480f / Math.max(b.getWidth(), b.getHeight());
                                b = android.graphics.Bitmap.createScaledBitmap(b, Math.max(1, (int) (b.getWidth() * k)), Math.max(1, (int) (b.getHeight() * k)), true);
                            }
                        }
                        if (b == null) {
                            continue;
                        }
                        w = b.getWidth();
                        h = b.getHeight();
                        java.io.FileOutputStream f = new java.io.FileOutputStream(outDir + String.format(java.util.Locale.US, "/f%04d.jpg", n));
                        b.compress(android.graphics.Bitmap.CompressFormat.JPEG, 80, f);
                        f.close();
                        b.recycle();
                        n++;
                        nexusWrite(outDir + "/progress.txt", "" + (100 * (i + 1) / count));
                    }
                    if (n == 0) {
                        nexusWrite(outDir + "/error.txt", "couldn't read any frames from that video");
                        return;
                    }
                    nexusWrite(outDir + "/info.json", "{\"fps\":" + (fps * n / count) + ",\"count\":" + n + ",\"w\":" + w + ",\"h\":" + h + "}");
                } catch (Throwable e) {
                    nexusWrite(outDir + "/error.txt", "couldn't read that video (" + e.getClass().getSimpleName() + ")");
                } finally {
                    try {
                        r.release();
                    } catch (Throwable e) {
                    }
                }
            }
        }).start();
    }
//% END

//% MAIN_ACTIVITY_ON_CREATE
//% END

//% MAIN_ACTIVITY_ON_RESUME
//% END

//% MAIN_ACTIVITY_ON_PAUSE
//% END

//% MAIN_ACTIVITY_ON_ACTIVITY_RESULT
        if (requestCode == 7701 && nexusVideoOut != null) {
            if (resultCode == RESULT_OK && data != null && data.getData() != null) {
                nexusVideoFrames(data.getData().toString(), nexusVideoOut);
            } else {
                nexusWrite(nexusVideoOut + "/cancel.txt", "cancelled");
            }
        }
//% END
