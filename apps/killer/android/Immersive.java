package dev.killer;

import android.app.Activity;
import android.os.Build;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;

/**
 * Hides or shows the phone's status and navigation bars for the game. NativeActivity runs
 * the game on its own thread, but the bars may only change on the UI thread, so the change
 * is posted there as this Runnable. Loaded from memory by the Rust side (platform.rs).
 */
public final class Immersive implements Runnable {
    private final Activity activity;
    private final boolean on;

    private Immersive(Activity activity, boolean on) {
        this.activity = activity;
        this.on = on;
    }

    public static void set(Activity activity, boolean on) {
        activity.runOnUiThread(new Immersive(activity, on));
    }

    @Override
    public void run() {
        Window window = activity.getWindow();
        if (window == null) {
            return;
        }
        if (Build.VERSION.SDK_INT >= 28) {
            WindowManager.LayoutParams params = window.getAttributes();
            params.layoutInDisplayCutoutMode = on
                    ? WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
                    : WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_DEFAULT;
            window.setAttributes(params);
        }
        if (Build.VERSION.SDK_INT >= 30) {
            window.setDecorFitsSystemWindows(!on);
            WindowInsetsController controller = window.getInsetsController();
            if (controller != null) {
                if (on) {
                    controller.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                    controller.hide(WindowInsets.Type.systemBars());
                } else {
                    controller.show(WindowInsets.Type.systemBars());
                }
            }
        } else {
            int flags = on
                    ? View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                            | View.SYSTEM_UI_FLAG_FULLSCREEN
                            | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                            | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                            | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                            | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                    : 0;
            window.getDecorView().setSystemUiVisibility(flags);
        }
    }
}
