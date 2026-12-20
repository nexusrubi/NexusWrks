//% IMPORTS
import android.os.Build;
import android.content.Intent;
//% END

//% MAIN_ACTIVITY_BODY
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
